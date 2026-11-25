use crate::drive::{run_session, RunOptions};
use crate::error::SessionError;
use crate::exit::ExitCondition;
use crate::session::Session;
use crate::virtual_subject::SubjectConfig;
use contingency::dsl::{check_annotations, spec_from_dsl_str, BridgeError};
use serde_json::Value;
use session_recorder::Value as MetaValue;
use std::io::Write;

/// Steps allowed when a session ends by reinforcers and no limit is given. It
/// ends a schedule that never delivers a reinforcer (for example EXT).
const REINFORCER_EXIT_MAX_STEPS: u64 = 1_000_000;

/// Settings of [`run_program`].
#[derive(Clone, Debug, PartialEq)]
pub struct ProgramOptions {
    /// When the session ends.
    pub exit: ExitCondition,
    /// How the virtual subject responds.
    pub subject: SubjectConfig,
    /// Name in the header of the log.
    pub session_name: String,
    /// Duration of a reinforcer in seconds.
    pub reinforcer_duration: f64,
    /// Give up after this many steps. Without it the limit follows from the
    /// exit condition and the response rate.
    pub max_steps: Option<u64>,
    /// Stop the run this many seconds after its start; see
    /// [`RunOptions::max_duration`].
    pub max_duration: Option<f64>,
}

/// The schedule spec of a contingency-dsl program.
///
/// The program needs a schedule: declarations alone are an error. So are
/// annotations that no extension defines.
pub fn spec_from_program(program: &str) -> Result<Value, SessionError> {
    let config = |e: BridgeError| SessionError::Config(e.to_string());
    check_annotations(program).map_err(config)?;
    let spec = spec_from_dsl_str(program).map_err(config)?;
    // Text with declarations but no schedule reads as EXT. Only such text takes
    // a schedule after it.
    if spec_from_dsl_str(&format!("{program}\nEXT")).is_ok() {
        return Err(SessionError::Config("the program has no schedule".into()));
    }
    Ok(spec)
}

/// The header's `meta:` section of a session that runs `program`.
pub fn program_meta(program: &str) -> Vec<(String, MetaValue)> {
    vec![
        ("dsl".to_string(), MetaValue::Str(program.to_string())),
        ("decision".to_string(), MetaValue::Str("host".to_string())),
    ]
}

/// Run one session of a contingency-dsl program on a virtual subject and write
/// its OKL v1 log to `out`; see [`run_session`].
pub fn run_program<W: Write>(
    program: &str,
    options: &ProgramOptions,
    out: W,
) -> Result<(), SessionError> {
    let spec = spec_from_program(program)?;
    let operanda = Session::new(&spec, Some(options.exit))?.operandum_count();
    let run = RunOptions {
        session_name: options.session_name.clone(),
        reinforcer_duration: options.reinforcer_duration,
        max_steps: options
            .max_steps
            .unwrap_or_else(|| step_limit(options, operanda)),
        max_duration: options.max_duration,
        meta: program_meta(program),
    };
    run_session(&spec, options.exit, &options.subject, &run, out)
}

/// Each response takes a step and each reinforcer one more, so a session takes
/// at most two steps per response. With a time limit the number of responses is
/// Poisson; the cap is ten standard deviations above its mean.
fn step_limit(options: &ProgramOptions, operanda: usize) -> u64 {
    match options.exit {
        ExitCondition::ReinforcementCount(_) => REINFORCER_EXIT_MAX_STEPS,
        ExitCondition::TimeLimit(seconds) => {
            let mean = options.subject.rate_hz.max(0.0) * operanda as f64 * seconds;
            // The cast saturates.
            ((mean + 10.0 * mean.sqrt() + 100.0).ceil() as u64).saturating_mul(2)
        }
    }
}
