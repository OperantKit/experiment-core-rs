//! What the runner and the virtual drive do at the edges of a session.

use experiment_core::{
    run_session, ExitCondition, ManualClock, RunOptions, SessionError, SessionRunner,
    SubjectConfig, VirtualOperanda,
};
use serde_json::{json, Value};
use session_recorder::{EventSink, OklError, SessionEvent};

/// Keeps the events, spelled as `type@time` with their numbers.
#[derive(Default)]
struct Trace(Vec<String>);

impl EventSink for Trace {
    fn emit(&mut self, event: &SessionEvent) -> Result<(), OklError> {
        self.0.push(match event {
            SessionEvent::Response(e) => format!("R{}{}@{}", e.id, op(e.operandum), e.timestamp),
            SessionEvent::ReinforcerStart(e) => {
                format!("S{}{}@{}", e.id, op(e.operandum), e.timestamp)
            }
            SessionEvent::ReinforcerEnd(e) => {
                format!("E{}{}@{}", e.id, op(e.operandum), e.timestamp)
            }
            SessionEvent::StateChange(e) => format!("{}@{}", e.to_state.name(), e.timestamp),
            other => panic!("{other:?}"),
        });
        Ok(())
    }
}

fn op(operandum: Option<i64>) -> String {
    operandum.map(|o| format!("/{o}")).unwrap_or_default()
}

fn runner(spec: Value, exit: ExitCondition) -> SessionRunner<Trace> {
    SessionRunner::new(&spec, Some(exit), Trace::default()).unwrap()
}

fn fr(n: u32) -> Value {
    json!({"type": "FR", "params": {"n": n}})
}

fn conc(a: Value, b: Value) -> Value {
    json!({"type": "Concurrent", "params": {"components": {"zeta": a, "alpha": b}}})
}

#[test]
fn a_response_at_the_time_limit_is_not_recorded() {
    let mut r = runner(fr(5), ExitCondition::TimeLimit(10.0));
    r.start(1.0).unwrap();
    r.handle_response(10.9, None).unwrap();
    r.handle_response(11.0, None).unwrap();
    assert!(r.is_finished());
    r.handle_response(12.0, None).unwrap();
    assert_eq!(r.sink().0, ["RUNNING@1", "R1@10.9", "FINISHED@11"]);
}

#[test]
fn responses_during_access_are_recorded_but_not_counted() {
    let mut r = runner(fr(2), ExitCondition::ReinforcementCount(2));
    r.start(0.0).unwrap();
    for t in [1.0, 2.0, 2.1, 2.2] {
        r.handle_response(t, None).unwrap();
    }
    r.end_reinforcement(2.5).unwrap();
    r.handle_response(3.0, None).unwrap();
    assert!(!r.is_reinforcing());
    r.handle_response(4.0, None).unwrap();
    assert!(r.is_reinforcing());
    r.end_reinforcement(4.5).unwrap();
    assert!(r.is_finished());
    assert_eq!(
        r.sink().0,
        [
            "RUNNING@0",
            "R1@1",
            "R2@2",
            "S1@2",
            "REINFORCING@2",
            "R3@2.1",
            "R4@2.2",
            "E1@2.5",
            "RUNNING@2.5",
            "R5@3",
            "R6@4",
            "S2@4",
            "REINFORCING@4",
            "E2@4.5",
            "RUNNING@4.5",
            "FINISHED@4.5"
        ]
    );
}

#[test]
fn a_tick_reinforces_a_time_schedule_without_a_response() {
    let spec = json!({"type": "FT", "params": {"interval": 5.0}});
    let mut r = runner(spec, ExitCondition::ReinforcementCount(1));
    r.start(0.0).unwrap();
    // The interval runs from the first step of the schedule.
    r.handle_tick(0.0).unwrap();
    r.handle_tick(4.0).unwrap();
    r.handle_tick(5.0).unwrap();
    assert_eq!(r.sink().0, ["RUNNING@0", "S1@5", "REINFORCING@5"]);
}

#[test]
fn concurrent_operanda_follow_the_key_order_of_the_spec() {
    // "zeta" comes first in the spec, so it is operandum 0.
    let mut r = runner(conc(fr(3), fr(1)), ExitCondition::ReinforcementCount(1));
    assert_eq!(r.operandum_count(), 2);
    r.start(0.0).unwrap();
    r.handle_response_on(0, 1.0, None).unwrap();
    assert!(!r.is_reinforcing());
    r.handle_response_on(1, 2.0, None).unwrap();
    r.end_reinforcement(2.5).unwrap();
    assert_eq!(
        r.sink().0,
        [
            "RUNNING@0",
            "R1/0@1",
            "R2/1@2",
            "S1/1@2",
            "REINFORCING@2",
            "E1/1@2.5",
            "RUNNING@2.5",
            "FINISHED@2.5"
        ]
    );
}

#[test]
fn a_response_without_an_operandum_goes_to_the_first_one() {
    let mut r = runner(conc(fr(1), fr(1)), ExitCondition::ReinforcementCount(1));
    r.start(0.0).unwrap();
    r.handle_response(1.0, None).unwrap();
    assert_eq!(
        r.sink().0,
        ["RUNNING@0", "R1/0@1", "S1/0@1", "REINFORCING@1"]
    );
}

#[test]
fn operandum_mistakes_are_errors_and_record_nothing() {
    let mut single = runner(fr(1), ExitCondition::ReinforcementCount(1));
    single.start(0.0).unwrap();
    assert!(matches!(
        single.handle_response_on(0, 1.0, None),
        Err(SessionError::Operandum(_))
    ));
    let mut two = runner(conc(fr(1), fr(1)), ExitCondition::ReinforcementCount(1));
    two.start(0.0).unwrap();
    assert!(matches!(
        two.handle_response_on(2, 1.0, None),
        Err(SessionError::Operandum(_))
    ));
    assert_eq!(two.sink().0, ["RUNNING@0"]);
}

#[test]
fn a_session_that_does_not_finish_is_an_error() {
    let opts = RunOptions {
        max_steps: 10,
        ..RunOptions::default()
    };
    let subject = SubjectConfig {
        rate_hz: 1.0,
        seed: 1,
    };
    let ext = json!({"type": "EXT", "params": {}});
    let err = run_session(
        &ext,
        ExitCondition::ReinforcementCount(1),
        &subject,
        &opts,
        Vec::new(),
    )
    .unwrap_err();
    assert!(matches!(err, SessionError::NotFinished { max_steps: 10 }));
}

#[test]
fn a_run_past_the_ceiling_stops_without_finishing() {
    let subject = SubjectConfig {
        rate_hz: 1.0,
        seed: 1,
    };
    let exit = ExitCondition::ReinforcementCount(1000);
    let log = |max_duration, max_steps| {
        let opts = RunOptions {
            max_duration,
            max_steps,
            ..RunOptions::default()
        };
        let mut out = Vec::new();
        let result = run_session(&fr(1), exit, &subject, &opts, &mut out);
        (String::from_utf8(out).unwrap(), result)
    };
    let (text, result) = log(Some(20.0), 1_000_000);
    result.unwrap();
    assert!(!text.contains("FINISHED"));
    let last: f64 = text
        .lines()
        .last()
        .and_then(|l| l.split('\t').next())
        .unwrap()
        .parse()
        .unwrap();
    assert!((20.0..40.0).contains(&last), "{last}");
    // The log is the beginning of the one without a ceiling.
    assert!(log(None, 1_000_000).0.starts_with(&text));
    // A step limit that is reached is an error whichever comes first.
    assert!(log(Some(20.0), 3).1.is_err());
    // At once: the header and the start only.
    let (text, result) = log(Some(0.0), 1_000_000);
    result.unwrap();
    assert!(text.ends_with("state_change\tIDLE\tRUNNING\n"), "{text}");
}

#[test]
fn a_bad_input_writes_nothing() {
    let good = SubjectConfig {
        rate_hz: 1.0,
        seed: 1,
    };
    let exit = ExitCondition::ReinforcementCount(1);
    let opts = RunOptions::default;
    let run = |spec: &Value, exit, subject: &SubjectConfig, opts: RunOptions| {
        let mut out = Vec::new();
        let result = run_session(spec, exit, subject, &opts, &mut out);
        assert!(out.is_empty());
        result.unwrap_err()
    };
    let unknown = json!({"type": "Nope"});
    assert!(matches!(
        run(&unknown, exit, &good, opts()),
        SessionError::Schedule(_)
    ));
    for rate_hz in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let subject = SubjectConfig { rate_hz, seed: 1 };
        assert!(matches!(
            run(&fr(1), exit, &subject, opts()),
            SessionError::Config(_)
        ));
    }
    for reinforcer_duration in [-0.1, f64::NAN] {
        let bad = RunOptions {
            reinforcer_duration,
            ..opts()
        };
        assert!(matches!(
            run(&fr(1), exit, &good, bad),
            SessionError::Config(_)
        ));
    }
    let limit = ExitCondition::TimeLimit(f64::NAN);
    assert!(matches!(
        run(&fr(1), limit, &good, opts()),
        SessionError::Config(_)
    ));
    // The second operandum's seed is `seed + 1`.
    let last = SubjectConfig {
        rate_hz: 1.0,
        seed: u64::MAX,
    };
    assert!(matches!(
        run(&conc(fr(1), fr(1)), exit, &last, opts()),
        SessionError::Config(_)
    ));
}

#[test]
fn a_drive_can_go_on_with_the_same_subject_and_clock() {
    let mut clock = ManualClock::default();
    let subject = SubjectConfig {
        rate_hz: 1.0,
        seed: 3,
    };
    let mut operanda = VirtualOperanda::single(&subject).unwrap();
    for _ in 0..2 {
        let mut r = runner(fr(2), ExitCondition::ReinforcementCount(1));
        let before = clock.now();
        r.start(before).unwrap();
        experiment_core::run_virtual(&mut r, &mut operanda, &mut clock, 0.5, 100).unwrap();
        assert!(r.is_finished());
        assert!(clock.now() > before);
    }
}

#[test]
fn numbers_in_a_spec_text_read_as_in_python() {
    // Off by one unit in the last place without `float_roundtrip`.
    let spec: Value =
        serde_json::from_str(r#"{"type": "FI", "params": {"interval": 13.370000000000001}}"#)
            .unwrap();
    assert_eq!(
        spec["params"]["interval"].as_f64().unwrap().to_bits(),
        13.370000000000001_f64.to_bits()
    );
}
