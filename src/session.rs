use crate::delay::DelayFunction;
use crate::error::SessionError;
use crate::exit::ExitCondition;
use contingency::types::{MetaValue, Outcome};
use contingency::{from_spec, ResponseEvent as ScheduleResponse, Schedule};
use serde_json::Value;
use session_recorder::{
    ReinforcerEndEvent, ReinforcerStartEvent, ResponseEvent, SessionEvent, SessionState,
    StateChangeEvent,
};
use std::collections::{BTreeMap, VecDeque};

/// Operandum name the schedule sees where no other is given.
const MAIN: &str = "main";

/// State, exit condition and reinforcer bookkeeping of one session.
///
/// Times are seconds and never go back. A `Concurrent` spec gets one operandum
/// per component, numbered from 0 in the order its `components` are written;
/// any other spec has a single operandum.
///
/// Responses made while a reinforcer is delivered are recorded but not given
/// to the schedule.
///
/// The session may start at any clock reading. The schedule is stepped with the
/// seconds since [`Session::start`], because schedules such as FI, VI and RI
/// time their first interval from 0; the events keep the times passed in.
pub struct Session {
    state: SessionState,
    schedule: Box<dyn Schedule>,
    exit: Option<ExitCondition>,
    delay: DelayFunction,
    /// Events not taken yet.
    pending: VecDeque<SessionEvent>,
    first_event_time: Option<f64>,
    start_time: Option<f64>,
    finish_time: Option<f64>,
    reinforcement_count: u64,
    /// Responses seen by the schedule so far, as a session total.
    total_responses: u64,
    /// Highest total passed in while a reinforcer was delivered.
    total_during_access: u64,
    last_response_time: f64,
    /// Component names of a `Concurrent` spec; `None` for any other spec.
    components: Option<Vec<String>>,
    component_responses: Vec<u64>,
    pending_operandum: Option<usize>,
    last_reinforced_operandum: Option<usize>,
    /// Operandum name that the schedule sees when there is only one.
    sole_operandum: String,
    /// How a trial ended at a step since this was last taken.
    trial_outcome: Option<String>,
}

impl Session {
    /// A session on the schedule that `spec` (`{"type": ..., "params": ...}`)
    /// describes.
    pub fn new(spec: &Value, exit: Option<ExitCondition>) -> Result<Self, SessionError> {
        if let Some(ExitCondition::TimeLimit(limit)) = exit {
            if limit.is_nan() {
                return Err(SessionError::Config(
                    "the time limit is not a number".into(),
                ));
            }
        }
        if let Some(ExitCondition::TrialCount(_)) = exit {
            return Err(SessionError::Config(
                "only a session of trials (run_trials) ends after a number of trials".into(),
            ));
        }
        let schedule = from_spec(spec)?;
        let components = concurrent_components(spec);
        let n = components.as_ref().map_or(0, Vec::len);
        Ok(Session {
            state: SessionState::Idle,
            schedule,
            exit,
            delay: DelayFunction::default(),
            pending: VecDeque::new(),
            first_event_time: None,
            start_time: None,
            finish_time: None,
            reinforcement_count: 0,
            total_responses: 0,
            total_during_access: 0,
            last_response_time: 0.0,
            components,
            component_responses: vec![0; n],
            pending_operandum: None,
            last_reinforced_operandum: None,
            sole_operandum: MAIN.to_string(),
            trial_outcome: None,
        })
    }

    /// Current state.
    pub fn state(&self) -> SessionState {
        self.state
    }

    /// When the session started.
    pub fn start_time(&self) -> Option<f64> {
        self.start_time
    }

    /// When the session finished.
    pub(crate) fn finish_time(&self) -> Option<f64> {
        self.finish_time
    }

    /// When the session ends.
    pub fn exit_condition(&self) -> Option<ExitCondition> {
        self.exit
    }

    /// Reinforcers started so far.
    pub fn reinforcement_count(&self) -> u64 {
        self.reinforcement_count
    }

    /// Whether the spec is `Concurrent`.
    pub fn is_concurrent(&self) -> bool {
        self.components.is_some()
    }

    /// Number of operanda: the components of a `Concurrent` spec, else 1.
    pub fn operandum_count(&self) -> usize {
        self.components.as_ref().map_or(1, Vec::len)
    }

    /// The operandum of the reinforcer being delivered.
    pub fn last_reinforced_operandum(&self) -> Option<usize> {
        self.last_reinforced_operandum
    }

    /// Name the operandum of the next responses, when there is only one.
    pub(crate) fn name_operandum(&mut self, name: &str) {
        self.sole_operandum = name.to_string();
    }

    /// How a trial ended, if one did since the last call.
    pub(crate) fn take_trial_outcome(&mut self) -> Option<String> {
        self.trial_outcome.take()
    }

    /// Until just before this time the schedule only waits, unless a response
    /// comes; see [`Schedule::wake`].
    pub(crate) fn schedule_wakes(&self) -> f64 {
        self.start_time.unwrap_or(0.0) + self.schedule.wake().time
    }

    /// What the schedule shows of its state; see [`Schedule::state`].
    pub(crate) fn schedule_state(&self) -> BTreeMap<String, MetaValue> {
        self.schedule.state()
    }

    /// The oldest event not taken yet, left in place.
    pub(crate) fn next_event(&self) -> Option<&SessionEvent> {
        self.pending.front()
    }

    /// The oldest event not taken yet.
    pub fn take_event(&mut self) -> Option<SessionEvent> {
        self.pending.pop_front()
    }

    /// Begin. Does nothing unless the session is idle.
    pub fn start(&mut self, timestamp: f64) {
        if self.state == SessionState::Idle {
            self.start_time = Some(timestamp);
            self.transition(SessionState::Running, timestamp);
        }
    }

    /// Put a response in the record. The schedule is not stepped; see
    /// [`Session::update`] and [`Session::update_on`].
    pub fn record_response(&mut self, event: ResponseEvent) {
        self.push(event.timestamp, event.into());
    }

    /// Put a response made outside the session in the record. No time limit
    /// counts from it.
    pub(crate) fn record_outside(&mut self, event: ResponseEvent) {
        self.pending.push_back(event.into());
    }

    /// Count a response on `operandum` (concurrent only) and advance.
    pub fn update_on(&mut self, operandum: usize, timestamp: f64) -> Result<(), SessionError> {
        self.check_operandum(operandum)?;
        self.component_responses[operandum] += 1;
        self.pending_operandum = Some(operandum);
        let total = self.component_responses.iter().sum();
        self.update(timestamp, total)
    }

    /// Advance to `timestamp`, by when `total_responses` responses were made.
    /// With no new response it is a time tick.
    pub fn update(&mut self, timestamp: f64, total_responses: u64) -> Result<(), SessionError> {
        if self.state == SessionState::Reinforcing {
            self.pending_operandum = None;
            self.total_during_access = self.total_during_access.max(total_responses);
            return Ok(());
        }
        if self.state != SessionState::Running {
            return Ok(());
        }
        // The exit condition comes before the schedule.
        if self.exit_met(timestamp) {
            self.transition(SessionState::Finished, timestamp);
            return Ok(());
        }

        let is_new_response = total_responses > self.total_responses;
        self.total_responses = total_responses;
        if is_new_response {
            self.last_response_time = timestamp;
        }
        let operandum = self.pending_operandum.take();
        let start = self.start_time.expect("a running session has started");
        let elapsed = timestamp - start;
        let event = is_new_response.then(|| ScheduleResponse {
            time: elapsed,
            operandum: self.operandum_name(operandum).to_string(),
        });
        let outcome = self.schedule.step(elapsed, event.as_ref())?;
        if let Some(MetaValue::Str(ended)) = outcome.meta.get("trial_outcome") {
            self.trial_outcome = Some(ended.clone());
        }
        if !outcome.reinforced {
            return Ok(());
        }
        if self.is_concurrent() {
            // Time can complete a component after a response on another
            // operandum.
            if let Some(i) = self.producing_operandum(&outcome) {
                self.start_reinforcement(timestamp, Some(i));
            }
        } else {
            self.start_reinforcement(timestamp, None);
        }
        Ok(())
    }

    /// End the reinforcer being delivered and go on. The exit condition and
    /// the schedule are evaluated at once, which may start another reinforcer.
    pub fn end_reinforcement(&mut self, timestamp: f64) -> Result<(), SessionError> {
        if self.state != SessionState::Reinforcing {
            return Ok(());
        }
        let operandum = self.last_reinforced_operandum.take().map(|i| i as i64);
        let event = ReinforcerEndEvent {
            id: self.reinforcement_count as i64,
            timestamp,
            operandum,
        };
        self.push(timestamp, event.into());
        // Responses made during access stay in the total but count toward no
        // requirement.
        self.total_responses = self.total_responses.max(self.total_during_access);
        self.total_during_access = 0;
        self.transition(SessionState::Running, timestamp);
        self.update(timestamp, self.total_responses)
    }

    /// Re-evaluate the exit condition and the schedule at `timestamp` with no
    /// new response.
    pub(crate) fn reevaluate(&mut self, timestamp: f64) -> Result<(), SessionError> {
        self.update(timestamp, self.total_responses)
    }

    /// An error unless the session is concurrent and has this operandum.
    pub(crate) fn check_operandum(&self, operandum: usize) -> Result<(), SessionError> {
        match &self.components {
            None => Err(SessionError::Operandum(
                "only a Concurrent schedule has numbered operanda".into(),
            )),
            Some(names) if operandum >= names.len() => Err(SessionError::Operandum(format!(
                "operandum {operandum} is out of range (there are {})",
                names.len()
            ))),
            Some(_) => Ok(()),
        }
    }

    /// The operandum whose component produced the reinforcer.
    fn producing_operandum(&self, outcome: &Outcome) -> Option<usize> {
        let Some(MetaValue::Str(name)) = outcome.meta.get("operandum") else {
            return None;
        };
        self.components.as_ref()?.iter().position(|n| n == name)
    }

    fn operandum_name(&self, operandum: Option<usize>) -> &str {
        match (&self.components, operandum) {
            (Some(names), Some(i)) if !names[i].is_empty() => &names[i],
            (Some(_), _) => MAIN,
            (None, _) => &self.sole_operandum,
        }
    }

    fn exit_met(&self, timestamp: f64) -> bool {
        match self.exit {
            None => false,
            Some(ExitCondition::ReinforcementCount(n)) => self.reinforcement_count >= n,
            Some(ExitCondition::TimeLimit(limit)) => {
                timestamp - self.first_event_time.unwrap_or(timestamp) >= limit
            }
            // Refused by `new`.
            Some(ExitCondition::TrialCount(_)) => false,
        }
    }

    fn start_reinforcement(&mut self, timestamp: f64, operandum: Option<usize>) {
        let delay = (timestamp - self.last_response_time).max(0.0);
        self.reinforcement_count += 1;
        self.last_reinforced_operandum = operandum;
        let event = ReinforcerStartEvent {
            id: self.reinforcement_count as i64,
            timestamp,
            operandum: operandum.map(|i| i as i64),
            potency: self.delay.potency(delay, false),
        };
        self.push(timestamp, event.into());
        self.transition(SessionState::Reinforcing, timestamp);
    }

    fn transition(&mut self, to_state: SessionState, timestamp: f64) {
        let event = StateChangeEvent {
            from_state: self.state,
            to_state,
            timestamp,
        };
        self.state = to_state;
        if to_state == SessionState::Finished {
            self.finish_time = Some(timestamp);
        }
        self.push(timestamp, event.into());
    }

    fn push(&mut self, timestamp: f64, event: SessionEvent) {
        self.first_event_time.get_or_insert(timestamp);
        self.pending.push_back(event);
    }
}

fn concurrent_components(spec: &Value) -> Option<Vec<String>> {
    if spec.get("type")?.as_str()? != "Concurrent" {
        return None;
    }
    let components = spec.get("params")?.get("components")?.as_object()?;
    Some(components.keys().cloned().collect())
}
