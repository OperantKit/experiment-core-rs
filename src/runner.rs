use crate::error::SessionError;
use crate::exit::ExitCondition;
use crate::phase_sink::PhaseSink;
use crate::session::Session;
use serde_json::Value;
use session_recorder::{EventSink, OklError, PhaseContext, ResponseEvent, SessionState};

/// One phase of a recording, as kept in [`SessionRunner::phases`].
#[derive(Clone, Debug, PartialEq)]
pub struct PhaseSpan {
    /// Its label in the log.
    pub label: String,
    /// When it began.
    pub start_time: f64,
    /// When it ended; `None` while it is open.
    pub end_time: Option<f64>,
    /// What ended it; `None` while it is open.
    pub ended_by: Option<String>,
    /// Responses recorded during the phase.
    pub responses: u64,
}

/// The phase that the session belongs to.
struct SessionPhase<S> {
    /// Its place in the list of phases.
    index: usize,
    /// [`PhaseSink::write_phase_exit`] of the sink. Kept here so that sinks
    /// without phases can be used where no phase is begun.
    write_exit: fn(&mut S, f64, &str, &str) -> Result<(), OklError>,
}

/// Drives a [`Session`] from any source of responses and hands every event to
/// a sink. Responses are numbered from 1.
///
/// Responses can also be recorded outside the schedule, in phases such as a
/// habituation period: see [`SessionRunner::begin_phase`]. They are counted in
/// [`SessionRunner::phases`] only; the numbers run on through both.
///
/// Outside a phase, a response or a tick before the start is an error, and a
/// response after the session has finished is neither recorded nor counted.
pub struct SessionRunner<S: EventSink> {
    session: Session,
    sink: S,
    total_responses: u64,
    last_response_id: i64,
    /// Every phase so far; the last one may still be open.
    phases: Vec<PhaseSpan>,
    session_phase: Option<SessionPhase<S>>,
}

impl<S: EventSink> SessionRunner<S> {
    /// A runner for a new session; see [`Session::new`].
    pub fn new(spec: &Value, exit: Option<ExitCondition>, sink: S) -> Result<Self, SessionError> {
        Ok(Self::from_session(Session::new(spec, exit)?, sink))
    }

    /// A runner for a session that has not been started.
    pub fn from_session(session: Session, sink: S) -> Self {
        SessionRunner {
            session,
            sink,
            total_responses: 0,
            last_response_id: 0,
            phases: Vec::new(),
            session_phase: None,
        }
    }

    /// Begin the session. An error if it has already started, or while a phase
    /// begun with [`SessionRunner::begin_phase`] is open.
    pub fn start(&mut self, timestamp: f64) -> Result<(), SessionError> {
        self.check_can_start()?;
        self.session.start(timestamp);
        self.sync()
    }

    /// Record a response; on a concurrent schedule it goes to operandum 0.
    ///
    /// `timestamp` is session time. `device_time` is the apparatus's own stamp,
    /// kept for the record only. Under a time limit, a response at or after the
    /// limit is not recorded: it ends the session at its time.
    ///
    /// In a phase begun with [`SessionRunner::begin_phase`] the response is only
    /// recorded. Outside such a phase, one before the start is an error, and one
    /// after the session has finished is ignored.
    pub fn handle_response(
        &mut self,
        timestamp: f64,
        device_time: Option<f64>,
    ) -> Result<(), SessionError> {
        let operandum = self.session.is_concurrent().then_some(0);
        self.respond("handle_response", operandum, timestamp, device_time)
    }

    /// Record a response on one operandum (concurrent only). See
    /// [`SessionRunner::handle_response`]. An operandum that the schedule does
    /// not have is always an error, and nothing is recorded or counted.
    pub fn handle_response_on(
        &mut self,
        operandum: usize,
        timestamp: f64,
        device_time: Option<f64>,
    ) -> Result<(), SessionError> {
        self.session.check_operandum(operandum)?;
        self.respond(
            "handle_response_on",
            Some(operandum),
            timestamp,
            device_time,
        )
    }

    /// Advance without a response. Schedules that reinforce by time alone, and
    /// time limits, need ticks to act between responses. A tick does nothing in
    /// a phase without a schedule or after the session has finished; before the
    /// start and outside a phase it is an error.
    pub fn handle_tick(&mut self, timestamp: f64) -> Result<(), SessionError> {
        if self.open_phase().is_none() {
            self.check_started("handle_tick")?;
        }
        let result = self.session.update(timestamp, self.total_responses);
        self.sync()?;
        result
    }

    /// End the reinforcer being delivered.
    pub fn end_reinforcement(&mut self, timestamp: f64) -> Result<(), SessionError> {
        let result = self.session.end_reinforcement(timestamp);
        self.sync()?;
        result
    }

    /// Whether the session is over.
    pub fn is_finished(&self) -> bool {
        self.session.state() == SessionState::Finished
    }

    /// Whether a reinforcer is being delivered.
    pub fn is_reinforcing(&self) -> bool {
        self.session.state() == SessionState::Reinforcing
    }

    /// Whether the schedule is `Concurrent`.
    pub fn is_concurrent(&self) -> bool {
        self.session.is_concurrent()
    }

    /// Number of operanda.
    pub fn operandum_count(&self) -> usize {
        self.session.operandum_count()
    }

    /// Reinforcers started so far.
    pub fn reinforcement_count(&self) -> u64 {
        self.session.reinforcement_count()
    }

    /// Responses of the session so far, without those in phases that have no
    /// schedule.
    pub fn total_responses(&self) -> u64 {
        self.total_responses
    }

    /// Every phase so far, in order; the last one may still be open.
    pub fn phases(&self) -> &[PhaseSpan] {
        &self.phases
    }

    /// The sink.
    pub fn sink(&self) -> &S {
        &self.sink
    }

    pub(crate) fn sink_mut(&mut self) -> &mut S {
        &mut self.sink
    }

    pub(crate) fn session_mut(&mut self) -> &mut Session {
        &mut self.session
    }

    /// Give the sink back.
    pub fn into_sink(self) -> S {
        self.sink
    }

    /// The open phase, if any.
    fn open_phase(&self) -> Option<&PhaseSpan> {
        self.phases.last().filter(|p| p.end_time.is_none())
    }

    /// Whether the open phase is one without a schedule.
    fn in_phase_without_schedule(&self) -> bool {
        let session_phase = self.session_phase.as_ref().map(|p| p.index);
        self.open_phase().is_some() && session_phase != Some(self.phases.len() - 1)
    }

    fn check_no_open_phase(&self) -> Result<(), SessionError> {
        match self.open_phase() {
            None => Ok(()),
            Some(phase) => Err(SessionError::State(format!(
                "phase {:?} is still open; end it first",
                phase.label
            ))),
        }
    }

    fn check_can_start(&self) -> Result<(), SessionError> {
        if self.session.state() != SessionState::Idle {
            return Err(SessionError::State(format!(
                "cannot start again: the session is {}, and a runner runs one session",
                self.session.state().name()
            )));
        }
        self.check_no_open_phase()
    }

    fn check_started(&self, call: &str) -> Result<(), SessionError> {
        if self.session.state() != SessionState::Idle {
            return Ok(());
        }
        Err(SessionError::State(format!(
            "{call} was called, but the session has not started: call start first. \
             To record responses before the session, such as during habituation, \
             begin a phase with begin_phase."
        )))
    }

    fn respond(
        &mut self,
        call: &str,
        operandum: Option<usize>,
        timestamp: f64,
        device_time: Option<f64>,
    ) -> Result<(), SessionError> {
        if self.in_phase_without_schedule() {
            let event = self.new_response(operandum, timestamp, device_time);
            self.session.record_outside(event);
            return self.sync();
        }
        self.check_started(call)?;
        if self.is_finished() {
            // An apparatus keeps reporting responses after the session.
            return self.sync();
        }
        if self.ends_by_time_limit(timestamp)? {
            return Ok(());
        }
        self.total_responses += 1;
        let event = self.new_response(operandum, timestamp, device_time);
        self.session.record_response(event);
        let result = match operandum {
            Some(operandum) => self.session.update_on(operandum, timestamp),
            None => self.session.update(timestamp, self.total_responses),
        };
        self.sync()?;
        result
    }

    /// Number a response and count it in the open phase, if any.
    fn new_response(
        &mut self,
        operandum: Option<usize>,
        timestamp: f64,
        device_time: Option<f64>,
    ) -> ResponseEvent {
        self.last_response_id += 1;
        if let Some(phase) = self.phases.last_mut().filter(|p| p.end_time.is_none()) {
            phase.responses += 1;
        }
        ResponseEvent {
            id: self.last_response_id,
            timestamp,
            operandum: operandum.map(|i| i as i64),
            device_time,
        }
    }

    /// Ends the session if it is running and `timestamp` is at or past the
    /// time limit; `true` when the response must be dropped. A reinforcer
    /// being delivered is not cut short.
    fn ends_by_time_limit(&mut self, timestamp: f64) -> Result<bool, SessionError> {
        let (Some(ExitCondition::TimeLimit(limit)), Some(start)) =
            (self.session.exit_condition(), self.session.start_time())
        else {
            return Ok(false);
        };
        if timestamp - start < limit {
            return Ok(false);
        }
        if self.session.state() == SessionState::Running {
            let result = self.session.reevaluate(timestamp);
            self.sync()?;
            result?;
        }
        Ok(self.is_finished())
    }

    /// Hand the new events to the sink, then close the phase of a finished
    /// session. What the sink fails to take is handed over again next time.
    fn sync(&mut self) -> Result<(), SessionError> {
        while let Some(event) = self.session.next_event() {
            self.sink.emit(event)?;
            self.session.take_event();
        }
        let (Some(phase), Some(end), Some(exit)) = (
            &self.session_phase,
            self.session.finish_time(),
            self.session.exit_condition(),
        ) else {
            return Ok(());
        };
        let span = &mut self.phases[phase.index];
        if span.end_time.is_none() {
            (phase.write_exit)(&mut self.sink, end, &span.label, exit.ended_by())?;
            span.end(end, exit.ended_by());
        }
        Ok(())
    }
}

impl<S: PhaseSink> SessionRunner<S> {
    /// Begin a phase without a schedule, such as a habituation period.
    ///
    /// Until [`SessionRunner::end_phase`], responses are recorded but the
    /// schedule does not see them: they produce no reinforcer and count toward
    /// no response requirement, and time in the phase counts toward no interval
    /// or time limit. Such a phase comes before the start or after the session
    /// has finished; for the phase of the session itself, use
    /// [`SessionRunner::start_as_phase`].
    ///
    /// An error while another phase is open or the schedule is running.
    pub fn begin_phase(
        &mut self,
        label: &str,
        timestamp: f64,
        context: &PhaseContext,
    ) -> Result<(), SessionError> {
        self.check_no_open_phase()?;
        let state = self.session.state();
        if !matches!(state, SessionState::Idle | SessionState::Finished) {
            return Err(SessionError::State(format!(
                "cannot begin phase {label:?}: the session is {}, \
                 and a phase without a schedule lies before or after it",
                state.name()
            )));
        }
        self.enter_phase(label, timestamp, context)
    }

    /// End the phase begun with [`SessionRunner::begin_phase`].
    ///
    /// `ended_by` records what ended it: `experimenter` (an operation by the
    /// person running the session), `time` or `responses` (a duration or a
    /// count that the calling code checks), or another word for any other
    /// reason. An error if no such phase is open.
    pub fn end_phase(&mut self, timestamp: f64, ended_by: &str) -> Result<(), SessionError> {
        let Some(label) = self.open_phase().map(|p| p.label.clone()) else {
            return Err(SessionError::State("no phase is open".into()));
        };
        if !self.in_phase_without_schedule() {
            return Err(SessionError::State(format!(
                "phase {label:?} ends with the session"
            )));
        }
        self.sync()?;
        self.sink.write_phase_exit(timestamp, &label, ended_by)?;
        if let Some(phase) = self.phases.last_mut() {
            phase.end(timestamp, ended_by);
        }
        Ok(())
    }

    /// [`SessionRunner::start`], with the session recorded as a phase. The phase
    /// ends when the session finishes, by `reinforcers` or `time` according to
    /// the exit condition.
    pub fn start_as_phase(
        &mut self,
        label: &str,
        timestamp: f64,
        context: &PhaseContext,
    ) -> Result<(), SessionError> {
        self.check_can_start()?;
        self.enter_phase(label, timestamp, context)?;
        self.session_phase = Some(SessionPhase {
            index: self.phases.len() - 1,
            write_exit: S::write_phase_exit,
        });
        self.session.start(timestamp);
        self.sync()
    }

    fn enter_phase(
        &mut self,
        label: &str,
        timestamp: f64,
        context: &PhaseContext,
    ) -> Result<(), SessionError> {
        self.sink.write_phase_enter(timestamp, label, context)?;
        self.phases.push(PhaseSpan {
            label: label.to_string(),
            start_time: timestamp,
            end_time: None,
            ended_by: None,
            responses: 0,
        });
        Ok(())
    }
}

impl PhaseSpan {
    fn end(&mut self, timestamp: f64, ended_by: &str) {
        self.end_time = Some(timestamp);
        self.ended_by = Some(ended_by.to_string());
    }
}
