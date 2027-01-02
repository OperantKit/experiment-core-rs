use crate::drive::{run_session, RunOptions};
use crate::error::SessionError;
use crate::exit::ExitCondition;
use crate::session::Session;
use crate::trial_subject::TrialSubjectConfig;
use crate::trials::{contains_matching, is_trial_schedule, run_trials};
use crate::virtual_subject::SubjectConfig;
use contingency::dsl::{
    check_annotations, spec_from_dsl_str, spec_from_dsl_str_seeded, BridgeError,
};
use serde_json::Value;
use session_recorder::{Provenance, Value as MetaValue};
use std::io::Write;

/// Steps allowed when a session ends by reinforcers, or is one of trials, and no
/// limit is given. It ends a schedule that never delivers a reinforcer (for
/// example EXT).
const REINFORCER_EXIT_MAX_STEPS: u64 = 1_000_000;

/// Settings of [`run_program`].
#[derive(Clone, Debug, PartialEq)]
pub struct ProgramOptions {
    /// When the session ends.
    pub exit: ExitCondition,
    /// How the virtual subject responds. In a session of trials the rate is that
    /// of the latencies; see [`TrialSubjectConfig`].
    pub subject: SubjectConfig,
    /// Probability of being correct on a trial; 1 if it is not given. An error
    /// with a schedule that has no trials.
    pub accuracy: Option<f64>,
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
    /// Seed for the values that the program gives no seed for. Without it one
    /// is drawn. The header keeps the one that was used, as `schedule_seed`.
    pub schedule_seed: Option<u64>,
    /// Name and version of the software that runs the session, for the header.
    pub versions: Vec<(String, String)>,
}

/// The schedule spec of a contingency-dsl program, and the seed of the values
/// that the program gives no seed for: `schedule_seed`, or a new one. It is
/// `None` when there are no such values.
///
/// The program needs a schedule: declarations alone are an error. So are
/// annotations that no extension defines.
pub fn spec_from_program(
    program: &str,
    schedule_seed: Option<u64>,
) -> Result<(Value, Option<i64>), SessionError> {
    let config = |e: BridgeError| SessionError::Config(e.to_string());
    check_annotations(program).map_err(config)?;
    let seed = match schedule_seed {
        Some(seed) => seed,
        None => draw_seed()?,
    };
    let (spec, taken) = spec_from_dsl_str_seeded(program, seed).map_err(config)?;
    // Text with declarations but no schedule reads as EXT. Only such text takes
    // a schedule after it.
    if spec_from_dsl_str(&format!("{program}\nEXT")).is_ok() {
        return Err(SessionError::Config("the program has no schedule".into()));
    }
    let seed = i64::try_from(seed).ok().filter(|_| taken);
    Ok((spec, seed))
}

/// 32 bits, which every reader of the log can hold exactly.
fn draw_seed() -> Result<u64, SessionError> {
    let mut bytes = [0; 4];
    getrandom::getrandom(&mut bytes)
        .map_err(|e| SessionError::Config(format!("no seed can be drawn: {e}")))?;
    Ok(u32::from_le_bytes(bytes).into())
}

/// The header's `meta:` section of a session that runs `program`.
pub fn program_meta(program: &str, origin: &Provenance) -> Vec<(String, MetaValue)> {
    let mut meta = vec![
        ("dsl".to_string(), MetaValue::Str(program.to_string())),
        ("decision".to_string(), MetaValue::Str("host".to_string())),
    ];
    meta.extend(origin.to_metadata());
    meta
}

/// Run one session of a contingency-dsl program on a virtual subject and write
/// its OKL v1 log to `out`; see [`run_session`].
///
/// A program whose schedule is `MTS` or `GoNoGo` is run as a session of trials;
/// see [`run_trials`].
pub fn run_program<W: Write>(
    program: &str,
    options: &ProgramOptions,
    out: W,
) -> Result<(), SessionError> {
    let (spec, schedule_seed) = spec_from_program(program, options.schedule_seed)?;
    let seed = i64::try_from(options.subject.seed)
        .map_err(|_| SessionError::Config("the seed of the subject is out of range".into()))?;
    let origin = Provenance {
        versions: options.versions.clone(),
        seed: Some(seed),
        schedule_seed,
    };
    if is_trial_schedule(&spec) {
        return run_trial_program(program, &spec, options, &origin, out);
    }
    check_has_no_trials(&spec, options)?;
    let operanda = Session::new(&spec, Some(options.exit))?.operandum_count();
    let run = RunOptions {
        session_name: options.session_name.clone(),
        reinforcer_duration: options.reinforcer_duration,
        max_steps: options
            .max_steps
            .unwrap_or_else(|| step_limit(options, operanda)),
        max_duration: options.max_duration,
        meta: program_meta(program, &origin),
    };
    run_session(&spec, options.exit, &options.subject, &run, out)
}

fn run_trial_program<W: Write>(
    program: &str,
    spec: &Value,
    options: &ProgramOptions,
    origin: &Provenance,
    out: W,
) -> Result<(), SessionError> {
    // `delay` is the time from the offset of the sample to the comparisons. The
    // schedule takes it for the time that the sample is on.
    if spec["params"]["sample_duration"].as_f64() > Some(0.0) {
        return Err(SessionError::Config(
            "MTS with a delay cannot be run yet: the expression does not say when the sample goes \
             off, and the schedule would keep it on during the delay"
                .into(),
        ));
    }
    let subject = TrialSubjectConfig {
        accuracy: options.accuracy.unwrap_or(1.0),
        rate_hz: options.subject.rate_hz,
        seed: options.subject.seed,
    };
    let mut meta = program_meta(program, origin);
    let accuracy = MetaValue::Float(subject.accuracy);
    meta.insert(2, ("virtual_accuracy".to_string(), accuracy));
    let run = RunOptions {
        session_name: options.session_name.clone(),
        reinforcer_duration: options.reinforcer_duration,
        // The phases can be short, so a time limit does not bound the steps.
        max_steps: options.max_steps.unwrap_or(REINFORCER_EXIT_MAX_STEPS),
        max_duration: options.max_duration,
        meta,
    };
    run_trials(spec, options.exit, &subject, &run, out)
}

/// An error if something of `options` or `spec` needs the trials to be followed.
fn check_has_no_trials(spec: &Value, options: &ProgramOptions) -> Result<(), SessionError> {
    let message = if contains_matching(spec) {
        "MTS inside another schedule cannot be run: its choices would not reach the comparisons; \
         run it on its own"
    } else if let ExitCondition::TrialCount(_) = options.exit {
        "ending after a number of trials requires an MTS or GoNoGo schedule"
    } else if options.accuracy.is_some() {
        "an accuracy of the subject requires an MTS or GoNoGo schedule"
    } else {
        return Ok(());
    };
    Err(SessionError::Config(message.into()))
}

/// Each response takes a step and each reinforcer one more, so a session takes
/// at most two steps per response. With a time limit the number of responses is
/// Poisson; the cap is ten standard deviations above its mean.
fn step_limit(options: &ProgramOptions, operanda: usize) -> u64 {
    match options.exit {
        ExitCondition::ReinforcementCount(_) | ExitCondition::TrialCount(_) => {
            REINFORCER_EXIT_MAX_STEPS
        }
        ExitCondition::TimeLimit(seconds) => {
            let mean = options.subject.rate_hz.max(0.0) * operanda as f64 * seconds;
            // The cast saturates.
            ((mean + 10.0 * mean.sqrt() + 100.0).ceil() as u64).saturating_mul(2)
        }
    }
}
