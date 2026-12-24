//! Calls outside the session, and operanda that the schedule does not have.

mod common;

use common::{conc, fr, runner, Trace};
use experiment_core::{ExitCondition, SessionError, SessionRunner};
use session_recorder::PhaseContext;

type Runner = SessionRunner<Trace>;

const ONE: ExitCondition = ExitCondition::ReinforcementCount(1);

/// Everything that a rejected or ignored call must leave as it was.
fn snapshot(r: &Runner) -> impl PartialEq + std::fmt::Debug {
    (
        (r.is_finished(), r.is_reinforcing()),
        r.total_responses(),
        r.reinforcement_count(),
        r.sink().0.clone(),
        r.phases().to_vec(),
    )
}

fn state_error(result: Result<(), SessionError>) -> String {
    match result {
        Err(SessionError::State(message)) => message,
        other => panic!("{other:?}"),
    }
}

/// A runner whose session one reinforcer has ended, at 5.
fn finished(concurrent: bool) -> Runner {
    let spec = if concurrent {
        conc(fr(3), fr(5))
    } else {
        fr(3)
    };
    let mut r = runner(&spec, Some(ONE));
    r.start(0.0).unwrap();
    for t in [1.0, 2.0, 3.0] {
        r.handle_response(t, None).unwrap();
    }
    r.end_reinforcement(5.0).unwrap();
    assert!(r.is_finished());
    r
}

#[test]
fn a_call_before_start_is_an_error_that_names_start_and_begin_phase() {
    type Call = fn(&mut Runner) -> Result<(), SessionError>;
    let calls: [(&str, Call); 3] = [
        ("handle_response", |r| r.handle_response(1.0, None)),
        ("handle_response_on", |r| r.handle_response_on(1, 1.0, None)),
        ("handle_tick", |r| r.handle_tick(1.0)),
    ];
    for (name, call) in calls {
        let mut r = runner(&conc(fr(3), fr(5)), None);
        let before = snapshot(&r);
        let message = state_error(call(&mut r));
        for word in [name, "start", "begin_phase"] {
            assert!(message.contains(word), "{message}");
        }
        assert_eq!(snapshot(&r), before);
    }
}

#[test]
fn a_response_between_a_phase_and_start_is_an_error() {
    let mut r = runner(&fr(1), None);
    r.begin_phase("habituation", 0.0, &PhaseContext::default())
        .unwrap();
    r.handle_response(1.0, None).unwrap();
    r.end_phase(5.0, "experimenter").unwrap();
    let before = snapshot(&r);
    assert!(state_error(r.handle_response(6.0, None)).contains("has not started"));
    assert_eq!(snapshot(&r), before);
}

#[test]
fn a_rejected_response_does_not_reach_the_session_that_follows() {
    let mut r = runner(&fr(1), Some(ExitCondition::TimeLimit(10.0)));
    state_error(r.handle_response(1.0, None));
    r.start(5.0).unwrap();
    r.handle_tick(5.1).unwrap();
    assert!(!r.is_reinforcing());
    r.handle_tick(14.9).unwrap();
    assert!(!r.is_finished());
    r.handle_response(14.95, None).unwrap();
    assert_eq!(r.sink().0[..2], ["RUNNING@5", "R1@14.95"]);
}

#[test]
fn ticks_in_an_open_phase_are_allowed() {
    let mut r = runner(&fr(1), None);
    r.begin_phase("habituation", 0.0, &PhaseContext::default())
        .unwrap();
    let before = snapshot(&r);
    r.handle_tick(1.0).unwrap();
    assert_eq!(snapshot(&r), before);
}

#[test]
fn a_response_after_the_session_is_not_recorded() {
    let mut r = finished(false);
    let before = snapshot(&r);
    r.handle_response(6.0, None).unwrap();
    r.handle_tick(7.0).unwrap();
    assert_eq!(snapshot(&r), before);

    let mut r = finished(true);
    let before = snapshot(&r);
    r.handle_response_on(1, 6.0, None).unwrap();
    r.handle_response(7.0, None).unwrap();
    assert_eq!(snapshot(&r), before);
}

#[test]
fn a_dropped_response_uses_no_id_and_a_phase_records_again() {
    let mut r = finished(false);
    r.handle_response(6.0, None).unwrap();
    r.begin_phase("post_session", 7.0, &PhaseContext::default())
        .unwrap();
    r.handle_response(8.0, None).unwrap();
    r.end_phase(9.0, "experimenter").unwrap();
    r.handle_response(10.0, None).unwrap();
    let after = &r.sink().0[r.sink().0.len() - 3..];
    assert_eq!(
        after,
        ["<post_session@7", "R4@8", ">post_session:experimenter@9"]
    );
    assert_eq!(r.total_responses(), 3);
}

#[test]
fn a_second_start_is_an_error_in_every_state() {
    let mut r = runner(&fr(1), Some(ONE));
    let start_again = |r: &mut Runner, t: f64, state: &str| {
        let before = snapshot(r);
        assert!(state_error(r.start(t)).contains(state));
        assert_eq!(snapshot(r), before);
    };
    r.start(0.0).unwrap();
    start_again(&mut r, 0.5, "RUNNING");
    r.handle_response(1.0, None).unwrap();
    start_again(&mut r, 1.5, "REINFORCING");
    r.end_reinforcement(2.0).unwrap();
    start_again(&mut r, 2.5, "FINISHED");
}

/// The operandum is checked first, also where the response would be dropped,
/// be an error or end the session.
#[test]
fn an_operandum_out_of_range_changes_nothing() {
    let rejects = |r: &mut Runner, t: f64| {
        let before = snapshot(r);
        assert!(matches!(
            r.handle_response_on(2, t, None),
            Err(SessionError::Operandum(_))
        ));
        assert_eq!(snapshot(r), before);
    };
    let mut r = runner(&conc(fr(3), fr(5)), Some(ExitCondition::TimeLimit(10.0)));
    rejects(&mut r, 0.0);
    r.start(0.0).unwrap();
    r.handle_response_on(1, 1.0, None).unwrap();
    rejects(&mut r, 2.0);
    rejects(&mut r, 12.0);
    r.handle_response_on(0, 3.0, None).unwrap();
    assert_eq!(r.sink().0, ["RUNNING@0", "R1/1@1", "R2/0@3"]);
    rejects(&mut finished(true), 6.0);
}
