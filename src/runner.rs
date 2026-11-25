use crate::error::SessionError;
use crate::exit::ExitCondition;
use crate::session::Session;
use serde_json::Value;
use session_recorder::{EventSink, ResponseEvent, SessionState};

/// Drives a [`Session`] from any source of responses and hands every event to
/// a sink. Responses are numbered from 1.
pub struct SessionRunner<S: EventSink> {
    session: Session,
    sink: S,
    total_responses: u64,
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
        }
    }

    /// Begin the session.
    pub fn start(&mut self, timestamp: f64) -> Result<(), SessionError> {
        self.session.start(timestamp);
        self.sync()
    }

    /// Record a response; on a concurrent schedule it goes to operandum 0.
    ///
    /// `timestamp` is session time. `device_time` is the apparatus's own stamp,
    /// kept for the record only. Under a time limit, a response at or after the
    /// limit is not recorded: it ends the session at its time.
    pub fn handle_response(
        &mut self,
        timestamp: f64,
        device_time: Option<f64>,
    ) -> Result<(), SessionError> {
        if self.session.is_concurrent() {
            return self.handle_response_on(0, timestamp, device_time);
        }
        if self.ends_by_time_limit(timestamp)? {
            return Ok(());
        }
        self.record(None, timestamp, device_time);
        let result = self.session.update(timestamp, self.total_responses);
        self.sync()?;
        result
    }

    /// Record a response on one operandum (concurrent only). See
    /// [`SessionRunner::handle_response`].
    pub fn handle_response_on(
        &mut self,
        operandum: usize,
        timestamp: f64,
        device_time: Option<f64>,
    ) -> Result<(), SessionError> {
        self.session.check_operandum(operandum)?;
        if self.ends_by_time_limit(timestamp)? {
            return Ok(());
        }
        self.record(Some(operandum), timestamp, device_time);
        let result = self.session.update_on(operandum, timestamp);
        self.sync()?;
        result
    }

    /// Advance without a response. Schedules that reinforce by time alone, and
    /// time limits, need ticks to act between responses.
    pub fn handle_tick(&mut self, timestamp: f64) -> Result<(), SessionError> {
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

    /// The sink.
    pub fn sink(&self) -> &S {
        &self.sink
    }

    /// Give the sink back.
    pub fn into_sink(self) -> S {
        self.sink
    }

    fn record(&mut self, operandum: Option<usize>, timestamp: f64, device_time: Option<f64>) {
        self.total_responses += 1;
        self.session.record_response(ResponseEvent {
            id: self.total_responses as i64,
            timestamp,
            operandum: operandum.map(|i| i as i64),
            device_time,
        });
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

    fn sync(&mut self) -> Result<(), SessionError> {
        while let Some(event) = self.session.take_event() {
            self.sink.emit(&event)?;
        }
        Ok(())
    }
}
