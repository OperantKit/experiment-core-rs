use crate::drive::{ceiling, check_duration, run_until, write_header, RunOptions, VirtualOperanda};
use crate::error::SessionError;
use crate::exit::ExitCondition;
use crate::runner::SessionRunner;
use crate::session::Session;
use crate::virtual_subject::{ManualClock, SubjectConfig};
use serde_json::Value;
use session_recorder::PhaseContext;
use std::io::Write;

/// One phase of an experiment.
#[derive(Clone, Debug, PartialEq)]
pub struct Phase {
    /// Its label in the log.
    pub label: String,
    /// Name of the context it takes place in.
    pub context: Option<String>,
    /// Stimuli that are on from its start to its end.
    pub stimuli: Vec<String>,
    /// The schedule; see [`Session::new`].
    pub spec: Value,
    /// When it ends. A time limit counts from the start of the phase.
    pub exit: ExitCondition,
}

/// Run phases one after another on a virtual subject and write them to `out` as
/// one OKL v1 log.
///
/// Each phase is a new session: responses and reinforcers are numbered from 1
/// and the schedule starts fresh. The subject and the clock go on, so all
/// phases need the same operanda: none of them `Concurrent`, or all of them
/// with the same number of components. `options.max_steps` is per phase;
/// `options.max_duration` counts from the start of the first.
///
/// The records of a phase are `phase_enter`, `stimulus_on` for each stimulus,
/// the session, `stimulus_off` for each stimulus in the same order, and
/// `phase_exit` with what ended it. Nothing is written if an argument is wrong; a log cut short by
/// a later error stays readable and ends within its phase.
pub fn run_phases<W: Write>(
    phases: &[Phase],
    subject: &SubjectConfig,
    options: &RunOptions,
    out: W,
) -> Result<(), SessionError> {
    check_duration(options.reinforcer_duration)?;
    let sessions = sessions(phases)?;
    let first = sessions
        .first()
        .ok_or_else(|| SessionError::Config("there are no phases".into()))?;
    let mut operanda = VirtualOperanda::for_session(subject, first)?;
    let mut clock = ManualClock::default();
    let ceiling = ceiling(options, clock.now());
    let mut log = write_header(options, clock.now(), out)?;

    for (phase, session) in phases.iter().zip(sessions) {
        let start = clock.now();
        let context = PhaseContext {
            name: phase.context.clone(),
            ..PhaseContext::default()
        };
        log.write_phase_enter(start, &phase.label, &context)?;
        for stimulus in &phase.stimuli {
            log.write_stimulus_on(start, stimulus)?;
        }
        let mut runner = SessionRunner::from_session(session, log);
        runner.start(start)?;
        run_until(
            &mut runner,
            &mut operanda,
            &mut clock,
            options.reinforcer_duration,
            options.max_steps,
            ceiling,
        )?;
        if !runner.is_finished() {
            return Ok(());
        }
        log = runner.into_sink();
        let end = clock.now();
        for stimulus in &phase.stimuli {
            log.write_stimulus_off(end, stimulus)?;
        }
        log.write_phase_exit_ended_by(end, &phase.label, phase.exit.ended_by())?;
    }
    Ok(())
}

/// A session per phase, all with the operanda of the first.
fn sessions(phases: &[Phase]) -> Result<Vec<Session>, SessionError> {
    let operanda = |s: &Session| (s.is_concurrent(), s.operandum_count());
    let mut sessions: Vec<Session> = Vec::with_capacity(phases.len());
    for phase in phases {
        let session = Session::new(&phase.spec, Some(phase.exit))?;
        if sessions
            .first()
            .is_some_and(|first| operanda(first) != operanda(&session))
        {
            return Err(SessionError::Config(format!(
                "phase {:?} has other operanda than the first phase",
                phase.label
            )));
        }
        sessions.push(session);
    }
    Ok(sessions)
}
