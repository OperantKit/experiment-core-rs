//! The schedule runs on the time since the start, whatever the clock reads then.

use experiment_core::{
    run_phases, ExitCondition, Phase, RunOptions, Session, SessionRunner, SubjectConfig,
};
use serde_json::{json, Value};
use session_recorder::{read_str, EventSink, OklError, OnUnknown, PhaseKind, SessionEvent};

/// Keeps the reinforcer times.
#[derive(Default)]
struct Reinforcers(Vec<f64>);

impl EventSink for Reinforcers {
    fn emit(&mut self, event: &SessionEvent) -> Result<(), OklError> {
        if let SessionEvent::ReinforcerStart(e) = event {
            self.0.push(e.timestamp);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Input {
    Responses,
    Ticks,
}

/// Reinforcer times since the start, with a response or tick every 0.5 s. A
/// concurrent spec gets its responses on two operanda in turn.
fn reinforcers(spec: &Value, start: f64, input: Input) -> Vec<f64> {
    let exit = Some(ExitCondition::TimeLimit(120.0));
    let mut r = SessionRunner::new(spec, exit, Reinforcers::default()).unwrap();
    r.start(start).unwrap();
    for i in 1..260 {
        let now = start + 0.5 * f64::from(i);
        if input == Input::Ticks {
            r.handle_tick(now).unwrap();
        } else if r.is_concurrent() {
            r.handle_response_on(i as usize / 4 % 2, now, None).unwrap();
        } else {
            r.handle_response(now, None).unwrap();
        }
        r.end_reinforcement(now).unwrap();
    }
    r.into_sink().0.iter().map(|t| t - start).collect()
}

/// 60 s, and a value that a monotonic clock may read; both keep steps of 0.5 s
/// exact.
fn same_from_any_start(spec: &Value, input: Input) {
    let expected = reinforcers(spec, 0.0, input);
    assert!(expected.len() > 3, "{expected:?}");
    for start in [60.0, 86400.5] {
        assert_eq!(
            reinforcers(spec, start, input),
            expected,
            "{spec} from {start}"
        );
    }
}

fn fi() -> Value {
    json!({"type": "FI", "params": {"interval": 10.0}})
}

fn vi() -> Value {
    json!({"type": "VI", "params": {"mean_interval": 10.0, "seed": 3}})
}

fn ri() -> Value {
    json!({"type": "RI", "params": {"mean_interval": 10.0, "seed": 3}})
}

fn conc(left: Value) -> Value {
    json!({"type": "Concurrent", "params": {"components": {"left": left, "right": vi()}}})
}

#[test]
fn fi_does_not_depend_on_the_start_time() {
    same_from_any_start(&fi(), Input::Responses);
}

#[test]
fn vi_does_not_depend_on_the_start_time() {
    same_from_any_start(&vi(), Input::Responses);
}

#[test]
fn ri_does_not_depend_on_the_start_time() {
    same_from_any_start(&ri(), Input::Responses);
}

#[test]
fn concurrent_interval_schedules_do_not_depend_on_the_start_time() {
    for left in [fi(), vi(), ri()] {
        same_from_any_start(&conc(left), Input::Responses);
    }
}

#[test]
fn fr_and_ft_do_not_depend_on_the_start_time() {
    let fr = json!({"type": "FR", "params": {"n": 5}});
    same_from_any_start(&fr, Input::Responses);
    let ft = json!({"type": "FT", "params": {"interval": 10.0}});
    same_from_any_start(&ft, Input::Ticks);
}

#[test]
fn the_first_interval_is_timed_from_the_start() {
    let mut session = Session::new(&fi(), None).unwrap();
    session.start(60.0);
    session.update(69.5, 1).unwrap();
    assert_eq!(session.reinforcement_count(), 0);
    session.update(70.0, 2).unwrap();
    assert_eq!(session.reinforcement_count(), 1);
}

#[test]
fn an_interval_in_a_later_phase_is_timed_from_the_start_of_the_phase() {
    let phase = |label: &str, spec: Value, exit| Phase {
        label: label.into(),
        context: None,
        stimuli: vec![],
        spec,
        exit,
    };
    let ext = json!({"type": "EXT", "params": {}});
    let phases = [
        phase("habituation", ext, ExitCondition::TimeLimit(60.0)),
        phase("fi", fi(), ExitCondition::ReinforcementCount(1)),
    ];
    let subject = SubjectConfig {
        rate_hz: 1.0,
        seed: 1,
    };
    let mut out = Vec::new();
    run_phases(&phases, &subject, &RunOptions::default(), &mut out).unwrap();
    let log = read_str(std::str::from_utf8(&out).unwrap(), OnUnknown::Error).unwrap();

    let start = log
        .phase_markers
        .iter()
        .find(|m| m.kind == PhaseKind::Enter && m.label == "fi")
        .unwrap()
        .timestamp;
    let responses: Vec<_> = log
        .events
        .iter()
        .filter_map(|e| match e {
            SessionEvent::Response(r) if r.timestamp > start => Some(r.timestamp - start),
            _ => None,
        })
        .collect();
    let reinforcer = log
        .events
        .iter()
        .find_map(|e| match e {
            SessionEvent::ReinforcerStart(r) => Some(r.timestamp - start),
            _ => None,
        })
        .unwrap();
    // The first response 10 s or more into the phase.
    let due = responses.iter().find(|t| **t >= 10.0).copied();
    assert_eq!(Some(reinforcer), due, "responses at {responses:?}");
    assert!(responses[0] < 10.0);
}
