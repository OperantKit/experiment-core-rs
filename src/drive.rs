use crate::error::SessionError;
use crate::exit::ExitCondition;
use crate::runner::SessionRunner;
use crate::session::Session;
use crate::virtual_subject::{ManualClock, MultiVirtualSubject, SubjectConfig, VirtualSubject};
use serde_json::Value;
use session_recorder::{EventSink, OklWriter, SessionMeta, Value as MetaValue};
use std::io::Write;

/// The operanda that a virtual subject works on. Polling one moves the clock
/// to the next response.
pub struct VirtualOperanda(Inner);

enum Inner {
    One(Box<VirtualSubject>),
    Many {
        subject: MultiVirtualSubject,
        count: usize,
        /// Drawn, but on another operandum than the one polled.
        pending: Option<(usize, f64)>,
    },
}

impl VirtualOperanda {
    /// The operandum of a single schedule.
    pub fn single(config: &SubjectConfig) -> Result<Self, SessionError> {
        let subject = VirtualSubject::new(config.rate_hz, config.seed)?;
        Ok(VirtualOperanda(Inner::One(Box::new(subject))))
    }

    /// The `count` operanda of a concurrent schedule.
    pub fn concurrent(config: &SubjectConfig, count: usize) -> Result<Self, SessionError> {
        Ok(VirtualOperanda(Inner::Many {
            subject: MultiVirtualSubject::new(config, count)?,
            count,
            pending: None,
        }))
    }

    /// The operanda that fit a session.
    pub fn for_session(config: &SubjectConfig, session: &Session) -> Result<Self, SessionError> {
        if session.is_concurrent() {
            Self::concurrent(config, session.operandum_count())
        } else {
            Self::single(config)
        }
    }

    /// How many there are.
    pub fn count(&self) -> usize {
        match &self.0 {
            Inner::One(_) => 1,
            Inner::Many { count, .. } => *count,
        }
    }

    /// The time of a response on `operandum`, if the next response is there.
    fn poll(&mut self, operandum: usize, clock: &mut ManualClock) -> Option<f64> {
        match &mut self.0 {
            Inner::One(subject) => Some(clock.advance(subject.next_irt())),
            Inner::Many {
                subject, pending, ..
            } => {
                let (on, time) = *pending.get_or_insert_with(|| {
                    let (on, delta) = subject.next_event();
                    (on, clock.advance(delta))
                });
                if on != operandum {
                    return None;
                }
                *pending = None;
                Some(time)
            }
        }
    }

    fn freeze_for_reinforcer(&mut self, duration: f64) {
        if let Inner::Many { subject, .. } = &mut self.0 {
            subject.freeze_for_reinforcer(duration);
        }
    }
}

/// Run a started session on a virtual subject until it finishes.
///
/// Each step either waits out one reinforcer or polls the operanda in order.
/// The subject makes no response during a reinforcer. There are no time ticks:
/// a reinforcer that is due by time alone starts at the next response, or when
/// the reinforcer before it ends.
pub fn run_virtual<S: EventSink>(
    runner: &mut SessionRunner<S>,
    operanda: &mut VirtualOperanda,
    clock: &mut ManualClock,
    reinforcer_duration: f64,
    max_steps: u64,
) -> Result<(), SessionError> {
    run_until(
        runner,
        operanda,
        clock,
        reinforcer_duration,
        max_steps,
        None,
    )
}

/// [`run_virtual`] that stops, finished or not, at the first step from
/// `ceiling` on.
pub(crate) fn run_until<S: EventSink>(
    runner: &mut SessionRunner<S>,
    operanda: &mut VirtualOperanda,
    clock: &mut ManualClock,
    reinforcer_duration: f64,
    max_steps: u64,
    ceiling: Option<f64>,
) -> Result<(), SessionError> {
    check_duration(reinforcer_duration)?;
    let concurrent = runner.is_concurrent();
    let mut steps = 0;
    while !runner.is_finished() && steps < max_steps {
        steps += 1;
        if ceiling.is_some_and(|at| clock.now() >= at) {
            break;
        }
        if runner.is_reinforcing() {
            clock.advance(reinforcer_duration);
            operanda.freeze_for_reinforcer(reinforcer_duration);
            runner.end_reinforcement(clock.now())?;
            continue;
        }
        for operandum in 0..operanda.count() {
            if let Some(device_time) = operanda.poll(operandum, clock) {
                let now = clock.now();
                if concurrent {
                    runner.handle_response_on(operandum, now, Some(device_time))?;
                } else {
                    runner.handle_response(now, Some(device_time))?;
                }
            }
            if runner.is_reinforcing() || runner.is_finished() {
                break;
            }
        }
    }
    if steps >= max_steps && !runner.is_finished() {
        return Err(SessionError::NotFinished { max_steps });
    }
    Ok(())
}

/// Settings of [`run_session`] and [`run_phases`](crate::run_phases).
#[derive(Clone, Debug, PartialEq)]
pub struct RunOptions {
    /// Name in the header of the log.
    pub session_name: String,
    /// Duration of a reinforcer in seconds.
    pub reinforcer_duration: f64,
    /// Give up after this many steps (in a phase).
    pub max_steps: u64,
    /// Stop the run at the first step from this many seconds after its start
    /// on. The log then ends there, without `FINISHED`.
    pub max_duration: Option<f64>,
    /// The header's `meta:` section, in this order.
    pub meta: Vec<(String, MetaValue)>,
}

impl Default for RunOptions {
    /// Name `session`, 0.5 s, 1,000,000 steps, no ceiling, no meta.
    fn default() -> Self {
        RunOptions {
            session_name: "session".to_string(),
            reinforcer_duration: 0.5,
            max_steps: 1_000_000,
            max_duration: None,
            meta: Vec::new(),
        }
    }
}

/// Run one session on a virtual subject and write its OKL v1 log to `out`.
///
/// The log is written as the session goes, so `out` is worth buffering. Nothing
/// is written if an argument is wrong; a log cut short by a later error stays
/// readable.
pub fn run_session<W: Write>(
    spec: &Value,
    exit: ExitCondition,
    subject: &SubjectConfig,
    options: &RunOptions,
    out: W,
) -> Result<(), SessionError> {
    check_duration(options.reinforcer_duration)?;
    let session = Session::new(spec, Some(exit))?;
    let mut operanda = VirtualOperanda::for_session(subject, &session)?;
    let mut clock = ManualClock::default();
    let start = clock.now();
    let log = write_header(options, start, out)?;

    let mut runner = SessionRunner::from_session(session, log);
    runner.start(start)?;
    run_until(
        &mut runner,
        &mut operanda,
        &mut clock,
        options.reinforcer_duration,
        options.max_steps,
        ceiling(options, start),
    )
}

/// The clock time at which a run that began at `start` stops.
pub(crate) fn ceiling(options: &RunOptions, start: f64) -> Option<f64> {
    options.max_duration.map(|seconds| start + seconds)
}

/// A log whose header is written.
pub(crate) fn write_header<W: Write>(
    options: &RunOptions,
    start: f64,
    out: W,
) -> Result<OklWriter<W>, SessionError> {
    let mut log = OklWriter::new(out);
    log.write_header(&session_meta(options, start))?;
    Ok(log)
}

/// The header of a session on a clock that is moved by hand.
pub(crate) fn session_meta(options: &RunOptions, start: f64) -> SessionMeta {
    let mut meta = SessionMeta::new(options.session_name.as_str(), "ManualClock", start);
    meta.metadata = options.meta.clone();
    meta
}

pub(crate) fn check_duration(seconds: f64) -> Result<(), SessionError> {
    if seconds.is_finite() && seconds >= 0.0 {
        return Ok(());
    }
    Err(SessionError::Config(format!(
        "the reinforcer duration must be finite and at least 0, got {seconds}"
    )))
}
