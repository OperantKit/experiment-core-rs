//! Sessions of discrete trials: matching-to-sample and Go/NoGo.
//!
//! The schedule decides what each trial is, when its phases end and how it is
//! scored. This module follows it, and writes the trials and their stimuli.

use crate::drive::{check_duration, session_meta, RunOptions};
use crate::error::SessionError;
use crate::exit::ExitCondition;
use crate::runner::SessionRunner;
use crate::session::Session;
use crate::trial_subject::{TrialSubject, TrialSubjectConfig};
use contingency::types::MetaValue;
use serde_json::Value;
use session_recorder::format::{canonical_codebook, Codebook, Field, FieldType};
use session_recorder::{
    EventSink, OklError, OklWriter, SessionEvent, SessionMeta, SessionState, StateChangeEvent,
    Value as LogValue,
};
use std::collections::BTreeMap;
use std::io::Write;

const MATCHING: &str = "MatchingToSample";
const GO_NO_GO: &str = "GoNoGo";

/// Whether `spec` is a schedule of trials, and not one that contains it.
#[cfg(feature = "dsl")]
pub(crate) fn is_trial_schedule(spec: &Value) -> bool {
    matches!(spec["type"].as_str(), Some(MATCHING | GO_NO_GO))
}

/// Whether there is a matching-to-sample schedule anywhere in `spec`.
#[cfg(feature = "dsl")]
pub(crate) fn contains_matching(spec: &Value) -> bool {
    match spec {
        Value::Object(map) => {
            map.get("type").is_some_and(|t| t == MATCHING) || map.values().any(contains_matching)
        }
        Value::Array(items) => items.iter().any(contains_matching),
        _ => false,
    }
}

/// Run one session of trials on a virtual subject and write its OKL v1 log to
/// `out`.
///
/// `spec` is a `MatchingToSample` or `GoNoGo` schedule. The log has the trials
/// (`trial_start`, `trial_end`) and the stimuli (`stimulus_on`, `stimulus_off`)
/// besides the responses and the reinforcers; see "Sessions of trials" in
/// `docs/en/library.md`.
///
/// Nothing is written if an argument is wrong; a log cut short by a later error
/// stays readable.
pub fn run_trials<W: Write>(
    spec: &Value,
    exit: ExitCondition,
    subject: &TrialSubjectConfig,
    options: &RunOptions,
    out: W,
) -> Result<(), SessionError> {
    let mut subject = TrialSubject::new(subject)?;
    let plan = Plan::new(spec, exit, options)?;
    if plan.procedure.is_observing() {
        return Err(SessionError::Config(
            "the virtual subject makes no response to the sample, which observing_response \
             waits for"
                .into(),
        ));
    }
    let mut now: f64 = 0.0;
    let start = now;
    let mut trials = Trials::new(plan, session_meta(options, start), (), out)?;
    let limit = trials.limit;
    // When the subject responds in this phase, and on which operandum.
    let mut response = None;
    if trials.start(start)? {
        response = respond_in(&mut subject, &trials, now);
    }
    let mut steps = 0;
    while !trials.is_finished() {
        if options.max_duration.is_some_and(|max| now - start >= max) {
            break;
        }
        let new_phase = if trials.is_reinforcing() {
            now += options.reinforcer_duration;
            trials.end_reinforcement(now)?
        } else if trials.all_ended() {
            trials.finish(now)?;
            break;
        } else if steps >= options.max_steps {
            return Err(SessionError::NotFinished {
                max_steps: options.max_steps,
            });
        } else {
            // Whichever comes first: the response, the end of the phase or the
            // time limit.
            let end = trials.phase_end.min(limit);
            match response.take_if(|(at, _)| *at < end) {
                Some((at, operandum)) => {
                    now = now.max(at);
                    trials.respond(operandum, now, None)?
                }
                None => {
                    now = now.max(end);
                    let mut new_phase = trials.tick(now)?;
                    // A choice includes its last instant. It ends at the first
                    // time after it, so the clock goes on by the smallest steps
                    // that make a difference.
                    let mut step = ulp(now);
                    while !new_phase && !trials.is_finished() {
                        now += step;
                        step *= 2.0;
                        new_phase = trials.tick(now)?;
                    }
                    new_phase
                }
            }
        };
        if new_phase {
            response = respond_in(&mut subject, &trials, now);
        }
        steps += 1;
    }
    Ok(())
}

/// What the subject does in the phase that begins at `now`.
fn respond_in<W: Write, S: Stage>(
    subject: &mut TrialSubject,
    trials: &Trials<W, S>,
    now: f64,
) -> Option<(f64, Operandum)> {
    let trial = trials.trial.as_ref()?;
    let operandum = match (trial.phase.as_str(), trials.procedure.comparisons) {
        ("choice", Some(comparisons)) => {
            let correct = comparison(&trial.correct)?;
            Operandum::Comparison(subject.choose(comparisons, correct))
        }
        ("go" | "nogo", None) => {
            if !subject.responds(trial.phase == "go") {
                return None;
            }
            Operandum::Main
        }
        _ => return None,
    };
    let window = trials.procedure.duration(&trial.phase, None);
    Some((now + subject.latency(window), operandum))
}

/// The distance from `x`, which is not negative, to the next number.
fn ulp(x: f64) -> f64 {
    f64::from_bits(x.to_bits() + 1) - x
}

/// Where a response of a session of trials is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Operandum {
    /// The comparison at this position, from 0.
    Comparison(usize),
    Sample,
    /// The one operandum of Go/NoGo.
    Main,
}

impl Operandum {
    /// The name that the schedule knows it by.
    pub(crate) fn name(self) -> String {
        match self {
            Operandum::Comparison(i) => format!("choice_{i}"),
            Operandum::Sample => "sample".to_string(),
            Operandum::Main => "main".to_string(),
        }
    }

    /// Its number in the log. Only comparisons have one.
    fn number(self) -> Option<i64> {
        match self {
            Operandum::Comparison(i) => Some(i as i64),
            Operandum::Sample | Operandum::Main => None,
        }
    }
}

/// The position in the name of a comparison.
fn comparison(name: &str) -> Option<usize> {
    name.strip_prefix("choice_")?.parse().ok()
}

/// What the spec of a schedule says about its trials.
pub(crate) struct Procedure {
    params: Value,
    /// How many comparisons there are; `None` in Go/NoGo.
    pub(crate) comparisons: Option<usize>,
}

impl Procedure {
    fn new(spec: &Value) -> Result<Self, SessionError> {
        let params = spec["params"].clone();
        let comparisons = match spec["type"].as_str() {
            Some(MATCHING) => Some(params["n_comparisons"].as_u64().unwrap_or(0) as usize),
            Some(GO_NO_GO) => None,
            _ => {
                return Err(SessionError::Config(
                    "a session of trials needs a MatchingToSample or GoNoGo schedule".into(),
                ))
            }
        };
        Ok(Procedure {
            params,
            comparisons,
        })
    }

    /// The time under `key`, or what the schedule takes without it.
    fn time(&self, key: &str, default: f64) -> f64 {
        self.params[key].as_f64().unwrap_or(default)
    }

    fn flag(&self, key: &str) -> bool {
        self.params[key].as_bool().unwrap_or(false)
    }

    fn iti(&self) -> f64 {
        self.time("iti", if self.comparisons.is_some() { 1.0 } else { 5.0 })
    }

    /// How long `phase` lasts at most. `outcome` is that of the last trial that
    /// ended, on which the time after it depends.
    fn duration(&self, phase: &str, outcome: Option<&str>) -> f64 {
        match phase {
            "sample" if self.is_observing() => f64::INFINITY,
            "sample" => self.time("sample_duration", 0.0),
            "retention" => self.time("retention_interval", 0.0),
            "choice" if self.flag("unlimited_choice") => f64::INFINITY,
            "choice" => self.time("choice_timeout", 5.0),
            "go" | "nogo" => self.time("response_window", 5.0),
            "consequence" => {
                let key = match (self.comparisons, outcome) {
                    (Some(_), Some("correct")) => "consequence_duration",
                    (Some(_), _) => "incorrect_duration",
                    (None, Some("false_alarm")) => "false_alarm_duration",
                    (None, _) => "miss_duration",
                };
                self.time(key, 0.0)
            }
            _ => self.iti(),
        }
    }

    /// Whether a response to the sample presents the comparisons.
    pub(crate) fn is_observing(&self) -> bool {
        self.flag("observing_response")
    }

    /// The phase in which a trial begins; `None` in Go/NoGo, where it depends on
    /// the trial.
    fn first_phase(&self) -> Option<&'static str> {
        self.comparisons?;
        Some(if self.duration("sample", None) > 0.0 {
            "sample"
        } else if self.duration("retention", None) > 0.0 {
            "retention"
        } else {
            "choice"
        })
    }

    /// The trial types, baseline before probe; empty if the schedule draws only
    /// the position of the correct comparison.
    pub(crate) fn trial_types(&self) -> impl Iterator<Item = &Value> {
        ["trial_types", "probe_trial_types"]
            .into_iter()
            .filter_map(|key| self.params[key].as_array())
            .flatten()
    }

    /// Whether a comparison of a trial type can come at any position.
    pub(crate) fn shuffles_positions(&self) -> bool {
        self.params["shuffle_positions"].as_bool().unwrap_or(true)
    }
}

/// Where the schedule is.
pub(crate) struct Trial {
    /// From 0.
    index: u64,
    phase: String,
    /// The correct comparison, `go` or `nogo`.
    correct: String,
    /// The sample of the trial type, if there are trial types.
    pub(crate) sample: Option<String>,
    /// The comparisons of the trial type by position; empty without trial types.
    pub(crate) comparisons: Vec<String>,
}

impl Trial {
    fn of(procedure: &Procedure, mut state: BTreeMap<String, MetaValue>) -> Self {
        let correct = match (
            state.remove("correct_operandum"),
            state.get("current_is_go"),
        ) {
            (Some(MetaValue::Str(name)), _) => name,
            (_, Some(MetaValue::Bool(true))) => "go".to_string(),
            _ => "nogo".to_string(),
        };
        let sample = match state.get("current_type_index") {
            Some(MetaValue::Int(i)) => procedure
                .trial_types()
                .nth(*i as usize)
                .and_then(|t| t["sample"].as_str())
                .map(str::to_string),
            _ => None,
        };
        Trial {
            index: match state.get("trial_index") {
                Some(MetaValue::Int(i)) => *i as u64,
                _ => 0,
            },
            phase: match state.remove("phase") {
                Some(MetaValue::Str(phase)) => phase,
                _ => String::new(),
            },
            correct,
            sample,
            comparisons: match state.remove("current_positions") {
                Some(MetaValue::StrList(names)) => names,
                _ => Vec::new(),
            },
        }
    }
}

/// A session of trials that can run.
pub(crate) struct Plan {
    pub(crate) procedure: Procedure,
    session: Session,
    max_trials: Option<u64>,
    /// Seconds from the start to the time limit.
    limit: f64,
}

impl Plan {
    pub(crate) fn new(
        spec: &Value,
        exit: ExitCondition,
        options: &RunOptions,
    ) -> Result<Self, SessionError> {
        let config = |message: String| Err(SessionError::Config(message));
        check_duration(options.reinforcer_duration)?;
        let procedure = Procedure::new(spec)?;
        let (exit, max_trials) = match exit {
            ExitCondition::TrialCount(0) => {
                return config("the number of trials must be at least 1".into())
            }
            ExitCondition::TrialCount(n) => (None, Some(n)),
            other => (Some(other), None),
        };
        let session = Session::new(spec, exit)?;
        let (access, iti) = (options.reinforcer_duration, procedure.iti());
        if access > iti {
            return config(format!(
                "a reinforcer of {access} s is longer than the ITI ({iti} s), which starts at the \
                 end of the trial: the next trial would begin while the reinforcer is delivered"
            ));
        }
        Ok(Plan {
            procedure,
            session,
            max_trials,
            limit: match exit {
                Some(ExitCondition::TimeLimit(seconds)) => seconds,
                _ => f64::INFINITY,
            },
        })
    }
}

/// What happens to the subject besides what the log says.
pub(crate) trait Stage {
    /// Switch a stimulus of the log on or off.
    fn stimulus(&mut self, stimulus: &str, on: bool, trial: &Trial) -> Result<(), SessionError>;

    /// Deliver a reinforcer.
    fn reinforcer(&mut self) -> Result<(), SessionError>;
}

/// For the virtual subject, which needs to see nothing.
impl Stage for () {
    fn stimulus(&mut self, _: &str, _: bool, _: &Trial) -> Result<(), SessionError> {
        Ok(())
    }

    fn reinforcer(&mut self) -> Result<(), SessionError> {
        Ok(())
    }
}

/// Keeps the events of a step until the trial is written around them.
struct Events(Vec<SessionEvent>);

impl EventSink for Events {
    fn emit(&mut self, event: &SessionEvent) -> Result<(), OklError> {
        self.0.push(event.clone());
        Ok(())
    }
}

/// One session of trials. Each call is a step of the session; `true` means that
/// a phase has begun.
pub(crate) struct Trials<W: Write, S: Stage> {
    runner: SessionRunner<Events>,
    log: OklWriter<W>,
    pub(crate) stage: S,
    procedure: Procedure,
    max_trials: Option<u64>,
    /// When the time limit is; infinite without one.
    pub(crate) limit: f64,
    /// Where the schedule was after the last step.
    trial: Option<Trial>,
    /// When the phase ends at the latest.
    pub(crate) phase_end: f64,
    /// The stimuli that are on.
    shown: &'static [&'static str],
    /// The operandum of the response of this step.
    response: Option<Operandum>,
    /// How the last trial ended.
    outcome: Option<String>,
    /// Trials that ended.
    ended: u64,
}

impl<W: Write, S: Stage> Trials<W, S> {
    /// Writes the header.
    pub(crate) fn new(
        plan: Plan,
        meta: SessionMeta,
        stage: S,
        out: W,
    ) -> Result<Self, SessionError> {
        let mut log = OklWriter::new(out);
        log.write_header_with_codebook(&meta, &codebook())?;
        Ok(Trials {
            runner: SessionRunner::from_session(plan.session, Events(Vec::new())),
            log,
            stage,
            procedure: plan.procedure,
            max_trials: plan.max_trials,
            limit: meta.timestamp + plan.limit,
            trial: None,
            phase_end: f64::INFINITY,
            shown: &[],
            response: None,
            outcome: None,
            ended: 0,
        })
    }

    /// Begin the session and its first trial.
    pub(crate) fn start(&mut self, now: f64) -> Result<bool, SessionError> {
        self.runner.start(now)?;
        self.write_events(now)?;
        self.tick(now)
    }

    /// Let the time pass to `now`.
    pub(crate) fn tick(&mut self, now: f64) -> Result<bool, SessionError> {
        let result = self.runner.handle_tick(now);
        self.follow(now, result)
    }

    /// The last time up to `now` at which the phase that `now` may end is still
    /// on. The session has come to `last`.
    pub(crate) fn within_phase(&mut self, last: f64, now: f64) -> f64 {
        let end = self.runner.session_mut().schedule_wakes();
        if self.is_reinforcing() || !end.is_finite() {
            return now;
        }
        now.min(end.max(last))
    }

    pub(crate) fn respond(
        &mut self,
        operandum: Operandum,
        now: f64,
        device_time: Option<f64>,
    ) -> Result<bool, SessionError> {
        self.runner.session_mut().name_operandum(&operandum.name());
        self.response = Some(operandum);
        let result = self.runner.handle_response(now, device_time);
        let new_phase = self.follow(now, result);
        self.response = None;
        new_phase
    }

    pub(crate) fn end_reinforcement(&mut self, now: f64) -> Result<bool, SessionError> {
        let result = self.runner.end_reinforcement(now);
        self.follow(now, result)
    }

    pub(crate) fn is_finished(&self) -> bool {
        self.runner.is_finished()
    }

    pub(crate) fn is_reinforcing(&self) -> bool {
        self.runner.is_reinforcing()
    }

    /// Whether the session has had all its trials.
    pub(crate) fn all_ended(&self) -> bool {
        self.max_trials.is_some_and(|max| self.ended >= max)
    }

    /// End a session that has had all its trials.
    pub(crate) fn finish(&mut self, now: f64) -> Result<(), SessionError> {
        let event = StateChangeEvent {
            from_state: SessionState::Running,
            to_state: SessionState::Finished,
            timestamp: now,
        };
        Ok(self.log.emit(&event.into())?)
    }

    /// Write what the last step did to the trial.
    fn follow(&mut self, now: f64, step: Result<(), SessionError>) -> Result<bool, SessionError> {
        self.write_events(now)?;
        step?;
        self.end_trial(now)?;
        if self.runner.is_finished() {
            return Ok(false);
        }
        let state = self.runner.session_mut().schedule_state();
        let trial = Trial::of(&self.procedure, state);
        let before = self.trial.as_ref().map(|t| (t.index, t.phase.as_str()));
        if before == Some((trial.index, trial.phase.as_str())) {
            return Ok(false);
        }
        let is_new = before.map(|(index, _)| index) != Some(trial.index);
        if is_new {
            let next = before.map_or(0, |(index, _)| index + 1);
            let first = self.procedure.first_phase().unwrap_or(&trial.correct);
            if trial.index != next || trial.phase != first {
                return Err(SessionError::State(format!(
                    "trial {} was over, or its first phase, before the session came to it at {now}",
                    next + 1
                )));
            }
        }
        self.phase_end = now
            + self
                .procedure
                .duration(&trial.phase, self.outcome.as_deref());
        if is_new {
            let columns = [
                ("trial", Some(LogValue::Int(trial.index as i64 + 1))),
                ("correct", Some(LogValue::Str(trial.correct.clone()))),
            ];
            write_custom(&mut self.log, now, "trial_start", columns)?;
        }
        let stimuli: &[&str] = match trial.phase.as_str() {
            "sample" => &["sample"],
            // Without a sample period the sample comes on with the comparisons.
            "choice" if is_new => &["sample", "comparisons"],
            // A response to the sample leaves it on.
            "choice" if self.procedure.is_observing() && self.shown == ["sample"] => {
                &["sample", "comparisons"]
            }
            "choice" => &["comparisons"],
            "go" => &["go"],
            "nogo" => &["nogo"],
            _ => &[],
        };
        self.trial = Some(trial);
        self.show(stimuli, now)?;
        Ok(true)
    }

    /// Write the events of a step. The session hands over a response and the
    /// reinforcer it produced together; the end of the trial goes between them.
    fn write_events(&mut self, now: f64) -> Result<(), SessionError> {
        for mut event in std::mem::take(&mut self.runner.sink_mut().0) {
            if let SessionEvent::Response(response) = &mut event {
                response.operandum = self.response.and_then(Operandum::number);
            } else {
                self.end_trial(now)?;
            }
            if let SessionEvent::ReinforcerStart(_) = event {
                self.stage.reinforcer()?;
            }
            self.log.emit(&event)?;
        }
        Ok(())
    }

    /// Write the end of the trial, if the last step ended one.
    fn end_trial(&mut self, now: f64) -> Result<(), SessionError> {
        let Some(outcome) = self.runner.session_mut().take_trial_outcome() else {
            return Ok(());
        };
        let choice = match self.response {
            Some(operandum @ Operandum::Comparison(_)) => Some(operandum.name()),
            _ => None,
        };
        self.show(&[], now)?;
        let columns = [
            ("trial", Some(LogValue::Int(self.ended as i64 + 1))),
            // A miss is "incorrect", a withheld response "correct_withhold".
            (
                "is_correct",
                Some(LogValue::Bool(outcome.starts_with("correct"))),
            ),
            ("outcome", Some(LogValue::Str(outcome.clone()))),
            ("choice", choice.map(LogValue::Str)),
        ];
        write_custom(&mut self.log, now, "trial_end", columns)?;
        self.outcome = Some(outcome);
        self.ended += 1;
        Ok(())
    }

    /// Take off what is not in `stimuli` and put on what is new.
    fn show(&mut self, stimuli: &'static [&'static str], now: f64) -> Result<(), SessionError> {
        let Some(trial) = &self.trial else {
            return Ok(());
        };
        for stimulus in self.shown.iter().filter(|s| !stimuli.contains(s)) {
            self.stage.stimulus(stimulus, false, trial)?;
            self.log.write_stimulus_off(now, stimulus)?;
        }
        for stimulus in stimuli.iter().filter(|s| !self.shown.contains(s)) {
            self.stage.stimulus(stimulus, true, trial)?;
            self.log.write_stimulus_on(now, stimulus)?;
        }
        self.shown = stimuli;
        Ok(())
    }
}

/// The types of a log of trials: the canonical ones, and two that the header
/// declares.
fn codebook() -> Codebook {
    let field = |name: &str, ty, optional| Field {
        name: name.to_string(),
        ty,
        optional,
    };
    let mut codebook = canonical_codebook();
    codebook.set(
        "trial_start",
        vec![
            field("trial", FieldType::Int, false),
            field("correct", FieldType::Str, true),
        ],
    );
    codebook.set(
        "trial_end",
        vec![
            field("trial", FieldType::Int, false),
            field("is_correct", FieldType::Bool, true),
            field("outcome", FieldType::Str, true),
            field("choice", FieldType::Str, true),
        ],
    );
    codebook
}

fn write_custom<W: Write, const N: usize>(
    log: &mut OklWriter<W>,
    now: f64,
    type_name: &str,
    columns: [(&str, Option<LogValue>); N],
) -> Result<(), SessionError> {
    let columns = columns.map(|(name, value)| (name.to_string(), value));
    Ok(log.write_custom(now, type_name, &columns)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The lengths that the log is timed by are read from the spec. The schedule
    /// says itself when it goes on, up to what its arithmetic can lose, and the
    /// two have to agree in every phase and after every outcome.
    #[test]
    fn every_phase_lasts_as_long_as_the_schedule_says() {
        let matching = |params: Value| json!({"type": MATCHING, "params": params});
        let go_no_go = |params: Value| json!({"type": GO_NO_GO, "params": params});
        let specs = [
            matching(json!({"n_comparisons": 2, "seed": 1})),
            matching(
                json!({"n_comparisons": 2, "seed": 1, "sample_duration": 1.3,
                "retention_interval": 2.1, "choice_timeout": 3.7, "iti": 4.9,
                "consequence_duration": 0.7, "incorrect_duration": 1.9}),
            ),
            matching(
                json!({"n_comparisons": 2, "seed": 1, "observing_response": true,
                "retention_interval": 2.1, "unlimited_choice": true, "iti": 4.9}),
            ),
            go_no_go(json!({"seed": 1})),
            go_no_go(json!({"seed": 1, "response_window": 1.3, "iti": 2.9,
                "miss_duration": 0.7, "false_alarm_duration": 1.9})),
        ];
        let options = RunOptions::default();
        for spec in specs {
            let plan = Plan::new(&spec, ExitCondition::TrialCount(40), &options).unwrap();
            let meta = session_meta(&options, 0.0);
            let mut trials = Trials::new(plan, meta, (), Vec::new()).unwrap();
            let mut now = 0.0;
            trials.start(now).unwrap();
            let mut seen = std::collections::BTreeSet::new();
            while !trials.all_ended() {
                let (end, schedule) = (
                    trials.phase_end,
                    trials.runner.session_mut().schedule_wakes(),
                );
                let trial = trials.trial.as_ref().unwrap();
                let (phase, correct) = (trial.phase.clone(), comparison(&trial.correct));
                let at = (phase.clone(), trials.outcome.clone());
                assert!(
                    end == schedule || (end - schedule).abs() < 1e-6,
                    "{spec}: {at:?} at {now} ends at {end}, or {schedule}"
                );
                seen.insert(at);
                // Right, wrong and no response in turn, where there is a choice.
                let turn = trials.ended % 3;
                let response = match (phase.as_str(), correct) {
                    ("sample", _) if end.is_infinite() => Some(Operandum::Sample),
                    ("choice", Some(i)) if turn < 2 => {
                        Some(Operandum::Comparison((i + turn as usize) % 2))
                    }
                    ("choice", Some(i)) if end.is_infinite() => Some(Operandum::Comparison(i)),
                    ("go" | "nogo", _) if turn < 2 => Some(Operandum::Main),
                    _ => None,
                };
                if let Some(operandum) = response {
                    now += 0.1;
                    trials.respond(operandum, now, None).unwrap();
                } else {
                    now = end + 1e-7;
                    trials.tick(now).unwrap();
                }
                if trials.is_reinforcing() {
                    now += options.reinforcer_duration;
                    trials.end_reinforcement(now).unwrap();
                }
            }
            assert!(seen.len() > 3, "{seen:?}");
        }
    }
}
