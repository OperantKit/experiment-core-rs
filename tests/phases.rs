use experiment_core::{
    run_phases, run_session, ExitCondition, Phase, RunOptions, SessionError, SubjectConfig,
};
use serde_json::{json, Value};
use session_recorder::{read_str, OnUnknown, PhaseKind, SessionEvent};

const SUBJECT: SubjectConfig = SubjectConfig {
    rate_hz: 1.0,
    seed: 1,
};

fn fr(n: u64) -> Value {
    json!({"type": "FR", "params": {"n": n}})
}

fn conc(n: usize) -> Value {
    let components: serde_json::Map<_, _> = (0..n).map(|i| (format!("c{i}"), fr(1))).collect();
    json!({"type": "Concurrent", "params": {"components": components, "cod": 0.0, "frco": 0}})
}

fn phase(label: &str, spec: Value, exit: ExitCondition) -> Phase {
    Phase {
        label: label.into(),
        context: None,
        stimuli: vec![],
        spec,
        exit,
    }
}

fn run(
    phases: &[Phase],
    subject: &SubjectConfig,
    options: &RunOptions,
) -> (String, Result<(), SessionError>) {
    let mut out = Vec::new();
    let result = run_phases(phases, subject, options, &mut out);
    (String::from_utf8(out).unwrap(), result)
}

#[test]
fn numbers_start_at_1_in_each_phase() {
    let exit = ExitCondition::ReinforcementCount(2);
    let (log, result) = run(
        &[phase("a", fr(2), exit), phase("b", fr(2), exit)],
        &SUBJECT,
        &RunOptions::default(),
    );
    result.unwrap();
    let log = read_str(&log, OnUnknown::Error).unwrap();
    let ids: Vec<_> = log
        .events
        .iter()
        .filter_map(|e| match e {
            SessionEvent::Response(r) => Some(r.id),
            _ => None,
        })
        .collect();
    assert_eq!(ids, [1, 2, 3, 4, 1, 2, 3, 4]);
    let markers: Vec<_> = log
        .phase_markers
        .iter()
        .map(|m| (m.kind, m.label.as_str()))
        .collect();
    assert_eq!(
        markers,
        [
            (PhaseKind::Enter, "a"),
            (PhaseKind::Exit, "a"),
            (PhaseKind::Enter, "b"),
            (PhaseKind::Exit, "b"),
        ]
    );
}

#[test]
fn a_time_limit_counts_from_the_start_of_its_phase() {
    let limit = ExitCondition::TimeLimit(50.0);
    let ext = || json!({"type": "EXT", "params": {}});
    let (log, result) = run(
        &[phase("a", ext(), limit), phase("b", ext(), limit)],
        &SUBJECT,
        &RunOptions::default(),
    );
    result.unwrap();
    let log = read_str(&log, OnUnknown::Error).unwrap();
    let times: Vec<_> = log.phase_markers.iter().map(|m| m.timestamp).collect();
    assert_eq!(times[1], times[2]);
    assert!(times[1] >= 50.0);
    assert!(times[3] - times[2] >= 50.0);
}

/// Only the markers are added to the log of a session.
#[test]
fn one_phase_is_one_session() {
    let exit = ExitCondition::ReinforcementCount(3);
    let options = RunOptions::default();
    let mut session = Vec::new();
    run_session(&fr(4), exit, &SUBJECT, &options, &mut session).unwrap();
    let (log, result) = run(&[phase("only", fr(4), exit)], &SUBJECT, &options);
    result.unwrap();
    let kept: String = log
        .split_inclusive('\n')
        .filter(|l| !(l.contains("\tphase_enter\t") || l.contains("\tphase_exit\t")))
        .collect();
    assert_eq!(kept, String::from_utf8(session).unwrap());
}

#[test]
fn the_step_limit_is_per_phase_and_the_log_stays_readable() {
    let exit = ExitCondition::ReinforcementCount(1);
    let options = RunOptions {
        max_steps: 10,
        ..RunOptions::default()
    };
    let within = phase("a", fr(8), exit);
    let (_, result) = run(&[within.clone(), within.clone()], &SUBJECT, &options);
    result.unwrap();

    let ext = json!({"type": "EXT", "params": {}});
    let mut never = phase("b", ext, exit);
    never.stimuli = vec!["houselight".into()];
    let (log, result) = run(&[within, never], &SUBJECT, &options);
    assert!(matches!(
        result,
        Err(SessionError::NotFinished { max_steps: 10 })
    ));
    let log = read_str(&log, OnUnknown::Error).unwrap();
    let last = log.phase_markers.last().unwrap();
    assert_eq!((last.kind, last.label.as_str()), (PhaseKind::Enter, "b"));
}

#[test]
fn a_bad_input_writes_nothing() {
    let exit = ExitCondition::ReinforcementCount(1);
    let good = || phase("a", fr(1), exit);
    let fails = |phases: &[Phase], subject: &SubjectConfig, options: &RunOptions| {
        let (log, result) = run(phases, subject, options);
        assert_eq!(log, "");
        result.unwrap_err()
    };
    let opts = RunOptions::default();

    assert!(matches!(
        fails(&[], &SUBJECT, &opts),
        SessionError::Config(_)
    ));
    // The later phases are checked before the first one starts.
    let unknown = phase("b", json!({"type": "Nope"}), exit);
    assert!(matches!(
        fails(&[good(), unknown], &SUBJECT, &opts),
        SessionError::Schedule(_)
    ));
    let nan = phase("b", fr(1), ExitCondition::TimeLimit(f64::NAN));
    assert!(matches!(
        fails(&[good(), nan], &SUBJECT, &opts),
        SessionError::Config(_)
    ));
    let subject = SubjectConfig {
        rate_hz: 0.0,
        seed: 1,
    };
    assert!(matches!(
        fails(&[good()], &subject, &opts),
        SessionError::Config(_)
    ));
    let bad = RunOptions {
        reinforcer_duration: -1.0,
        ..RunOptions::default()
    };
    assert!(matches!(
        fails(&[good()], &SUBJECT, &bad),
        SessionError::Config(_)
    ));
}

/// The subject goes on from phase to phase, so it cannot change its operanda.
#[test]
fn the_phases_share_their_operanda() {
    let exit = ExitCondition::ReinforcementCount(1);
    for (a, b) in [(fr(1), conc(2)), (conc(2), fr(1)), (conc(2), conc(3))] {
        let (log, result) = run(
            &[phase("a", a, exit), phase("b", b, exit)],
            &SUBJECT,
            &RunOptions::default(),
        );
        assert_eq!(log, "");
        let error = result.unwrap_err();
        assert!(matches!(error, SessionError::Config(_)));
        assert!(error.to_string().contains("\"b\""), "{error}");
    }
}

/// The ceiling counts from the start of the run, not of a phase.
#[test]
fn the_ceiling_ends_the_log_within_a_phase() {
    let options = RunOptions {
        max_duration: Some(15.0),
        ..RunOptions::default()
    };
    let exit = ExitCondition::TimeLimit(10.0);
    let phases = ["a", "b", "c"].map(|label| phase(label, fr(2), exit));
    let (log, result) = run(&phases, &SUBJECT, &options);
    result.unwrap();
    let log = read_str(&log, OnUnknown::Error).unwrap();
    let markers: Vec<_> = log
        .phase_markers
        .iter()
        .map(|m| (m.kind, m.label.as_str()))
        .collect();
    assert_eq!(
        markers,
        [
            (PhaseKind::Enter, "a"),
            (PhaseKind::Exit, "a"),
            (PhaseKind::Enter, "b"),
        ]
    );
}
