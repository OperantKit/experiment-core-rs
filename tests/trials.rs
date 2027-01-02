//! Sessions of matching-to-sample and Go/NoGo with a simulated subject.

mod common;

use common::compare_trials;
use experiment_core::{
    run_phases, run_trials, ExitCondition, Phase, RunOptions, Session, SessionError, SubjectConfig,
    TrialSubject, TrialSubjectConfig,
};
use serde_json::{json, Value};
use session_recorder::Value as Meta;

fn options(name: &str) -> RunOptions {
    RunOptions {
        session_name: name.to_string(),
        meta: vec![("decision".to_string(), Meta::Str("host".to_string()))],
        ..RunOptions::default()
    }
}

fn subject(accuracy: f64, rate_hz: f64, seed: u64) -> TrialSubjectConfig {
    TrialSubjectConfig {
        accuracy,
        rate_hz,
        seed,
    }
}

fn log(
    spec: &Value,
    exit: ExitCondition,
    subject: &TrialSubjectConfig,
    options: &RunOptions,
) -> String {
    let mut out = Vec::new();
    run_trials(spec, exit, subject, options, &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

/// The lines after the header, without those of the types in `without`.
fn rows(log: &str, without: &[&str]) -> Vec<String> {
    let body = log.split_once("# ---\n").unwrap().1;
    body.lines()
        .filter(|line| !without.contains(&line.split('\t').nth(1).unwrap()))
        .map(str::to_string)
        .collect()
}

fn matching(params: Value) -> Value {
    json!({"type": "MatchingToSample", "params": params})
}

fn check(name: &str, params: Value, exit: ExitCondition, subject: &TrialSubjectConfig) {
    let log = log(&matching(params), exit, subject, &options(name));
    compare_trials(name, log.as_bytes());
}

/// The sample goes off before the comparisons come on.
#[test]
fn a_sample_period_and_a_retention_interval() {
    let types = json!([
        {"sample": "red", "correct": "red", "comparisons": ["red", "green"]},
        {"sample": "green", "correct": "green", "comparisons": ["red", "green"]},
    ]);
    check(
        "trials_delayed",
        json!({"n_comparisons": 2, "sample_duration": 2.0, "retention_interval": 3.0,
               "choice_timeout": 5.0, "iti": 6.0, "trial_types": types, "seed": 3}),
        ExitCondition::TrialCount(10),
        &subject(0.7, 1.0, 1),
    );
}

/// The comparisons stay on until a choice, however late it is.
#[test]
fn a_choice_without_a_limit() {
    check(
        "trials_unlimited",
        json!({"n_comparisons": 3, "sample_duration": 1.5, "unlimited_choice": true,
               "iti": 4.0, "seed": 4}),
        ExitCondition::TimeLimit(120.0),
        &subject(0.7, 0.1, 2),
    );
}

/// A trial that begins with the retention interval shows no sample.
#[test]
fn a_retention_interval_without_a_sample() {
    check(
        "trials_retention",
        json!({"n_comparisons": 2, "retention_interval": 2.5, "choice_timeout": 5.0,
               "iti": 4.0, "seed": 5}),
        ExitCondition::ReinforcementCount(4),
        &subject(1.0, 1.0, 3),
    );
}

/// A parameter that the spec leaves out has the value that the schedule gives
/// it, so the phases end when the schedule ends them.
#[test]
fn what_a_spec_leaves_out_is_what_the_schedule_takes() {
    let short = [
        matching(json!({"n_comparisons": 2, "seed": 1})),
        json!({"type": "GoNoGo", "params": {"seed": 1}}),
    ];
    let full = [
        matching(
            json!({"n_comparisons": 2, "seed": 1, "sample_duration": 0.0,
                        "retention_interval": 0.0, "choice_timeout": 5.0, "iti": 1.0}),
        ),
        json!({"type": "GoNoGo", "params": {"seed": 1, "response_window": 5.0, "iti": 5.0}}),
    ];
    for (short, full) in short.iter().zip(&full) {
        let run = |spec| {
            let exit = ExitCondition::TrialCount(20);
            log(spec, exit, &subject(0.5, 0.2, 3), &options("s"))
        };
        assert_eq!(run(short), run(full));
    }
}

/// An error can be followed by a timeout, and the ITI by its end.
#[test]
fn the_timeout_of_an_error_comes_before_the_iti() {
    let spec = matching(
        json!({"n_comparisons": 2, "iti": 4.0, "incorrect_duration": 3.0,
                               "seed": 1}),
    );
    let exit = ExitCondition::TrialCount(3);
    let times = |log: &str, kind: &str| -> Vec<f64> {
        rows(log, &[])
            .iter()
            .map(|row| row.split('\t').collect::<Vec<_>>())
            .filter(|row| row[1] == kind)
            .map(|row| row[0].parse().unwrap())
            .collect()
    };
    for (accuracy, between) in [(0.0, 7.0), (1.0, 4.0)] {
        let log = log(&spec, exit, &subject(accuracy, 1.0, 2), &options("s"));
        let (starts, ends) = (times(&log, "trial_start"), times(&log, "trial_end"));
        for (end, start) in ends.iter().zip(&starts[1..]) {
            assert!((start - end - between).abs() < 1e-6, "{end} {start}");
        }
    }

    // A miss and a false alarm have timeouts of their own.
    let spec = json!({"type": "GoNoGo", "params": {"response_window": 2.0, "iti": 4.0,
        "miss_duration": 1.0, "false_alarm_duration": 2.7, "seed": 4}});
    let exit = ExitCondition::TrialCount(12);
    let log = log(&spec, exit, &subject(0.0, 1.0, 2), &options("s"));
    let (starts, ends) = (times(&log, "trial_start"), times(&log, "trial_end"));
    let mut seen = [0, 0];
    for (i, row) in rows(&log, &[])
        .iter()
        .filter(|row| row.contains("\ttrial_end\t"))
        .take(starts.len() - 1)
        .enumerate()
    {
        let false_alarm = row.contains("false_alarm");
        seen[usize::from(false_alarm)] += 1;
        let between = if false_alarm { 6.7 } else { 5.0 };
        assert!((starts[i + 1] - ends[i] - between).abs() < 1e-6, "{row}");
    }
    assert!(seen[0] > 0 && seen[1] > 0, "{seen:?}");
}

/// The ceiling falls on the start of a trial: what begins there is in the log,
/// and nothing after it.
#[test]
fn a_ceiling_at_the_end_of_a_trial() {
    let spec = json!({"type": "GoNoGo", "params": {"response_window": 3.0, "iti": 4.0, "seed": 1}});
    let run = RunOptions {
        max_duration: Some(7.0),
        ..options("s")
    };
    // The first trial is a Go trial without a response.
    let log = log(
        &spec,
        ExitCondition::TrialCount(50),
        &subject(0.0, 1.0, 1),
        &run,
    );
    let rows = rows(&log, &[]);
    assert!(rows.contains(&"3.0\ttrial_end\t1\tfalse\tincorrect\t-".to_string()));
    assert!(
        rows[rows.len() - 2].starts_with("7.0\ttrial_start\t2\t"),
        "{rows:?}"
    );
    assert!(
        rows[rows.len() - 1].starts_with("7.0\tstimulus_on\t"),
        "{rows:?}"
    );
}

#[test]
fn a_session_that_cannot_end_stops_at_the_step_limit() {
    let spec = matching(json!({"n_comparisons": 3, "iti": 5.0, "seed": 1}));
    let run = RunOptions {
        max_steps: 200,
        ..options("s")
    };
    let exit = ExitCondition::ReinforcementCount(1);
    let mut out = Vec::new();
    let error = run_trials(&spec, exit, &subject(0.0, 1.0, 1), &run, &mut out).unwrap_err();
    assert!(matches!(
        error,
        SessionError::NotFinished { max_steps: 200 }
    ));
    assert!(out.ends_with(b"\n"));
}

/// Nothing is written when an argument is wrong.
#[test]
fn what_cannot_run_is_refused_before_the_log() {
    let good = || json!({"n_comparisons": 3, "iti": 5.0});
    let trials = ExitCondition::TrialCount;
    let long = RunOptions {
        reinforcer_duration: 6.0,
        ..options("s")
    };
    let mut observing = good();
    observing["observing_response"] = json!(true);
    let cases = [
        (
            json!({"type": "FR", "params": {"n": 3}}),
            trials(3),
            subject(1.0, 1.0, 0),
            options("s"),
            "MatchingToSample",
        ),
        (
            matching(good()),
            trials(0),
            subject(1.0, 1.0, 0),
            options("s"),
            "at least 1",
        ),
        (
            matching(good()),
            trials(3),
            subject(1.5, 1.0, 0),
            options("s"),
            "from 0 to 1",
        ),
        (
            matching(good()),
            trials(3),
            subject(f64::NAN, 1.0, 0),
            options("s"),
            "from 0 to 1",
        ),
        (
            matching(good()),
            trials(3),
            subject(1.0, 0.0, 0),
            options("s"),
            "above 0",
        ),
        (
            matching(good()),
            trials(3),
            subject(1.0, 1.0, 0),
            long,
            "ITI",
        ),
        (
            matching(observing),
            trials(3),
            subject(1.0, 1.0, 0),
            options("s"),
            "sample",
        ),
    ];
    for (spec, exit, subject, options, message) in cases {
        let mut out = Vec::new();
        let error = run_trials(&spec, exit, &subject, &options, &mut out).unwrap_err();
        assert!(error.to_string().contains(message), "{error}");
        assert!(out.is_empty(), "{message}");
    }
}

/// Only a session of trials has trials to count.
#[test]
fn a_number_of_trials_ends_no_other_session() {
    let exit = ExitCondition::TrialCount(3);
    let fr = json!({"type": "FR", "params": {"n": 3}});
    for spec in [fr.clone(), matching(json!({"n_comparisons": 2}))] {
        let error = Session::new(&spec, Some(exit)).err().unwrap();
        assert!(error.to_string().contains("run_trials"), "{error}");
    }
    let phase = Phase {
        label: "a".into(),
        context: None,
        stimuli: vec![],
        spec: fr,
        exit,
    };
    let subject = SubjectConfig {
        rate_hz: 1.0,
        seed: 0,
    };
    let mut out = Vec::new();
    assert!(run_phases(&[phase], &subject, &RunOptions::default(), &mut out).is_err());
    assert!(out.is_empty());
}

/// The draws of `TrialSubject(accuracy=0.6, rate_hz=0.5, seed=7)` of the Python
/// package experiment-io. The last digit of a latency depends on the math library
/// of the platform.
#[test]
fn the_subject_draws_what_the_python_one_draws() {
    let mut subject = TrialSubject::new(&subject(0.6, 0.5, 7)).unwrap();
    let choices: Vec<_> = (0..12).map(|i| subject.choose(4, i % 4)).collect();
    assert_eq!(choices, CHOICES);
    let responds: Vec<_> = (0..8).map(|i| subject.responds(i % 2 == 0)).collect();
    assert_eq!(responds, RESPONDS);
    let close =
        |got: f64, want: f64| assert!((got / want - 1.0).abs() < 1e-14, "{got}, not {want}");
    for want in LATENCIES_WITHIN_2 {
        close(subject.latency(2.0), want);
    }
    for want in LATENCIES {
        close(subject.latency(f64::INFINITY), want);
    }
}

const CHOICES: [usize; 12] = [0, 1, 0, 0, 0, 1, 2, 3, 0, 1, 2, 3];
const RESPONDS: [bool; 8] = [false, false, true, true, false, false, true, true];
const LATENCIES_WITHIN_2: [f64; 5] = [
    0.05977620532384001,
    1.5646369569446763,
    0.4043987984685104,
    0.19123098140658887,
    0.1547534690263906,
];
const LATENCIES: [f64; 5] = [
    0.7377316869644952,
    3.3870129832623834,
    0.39867432095578265,
    1.7426355147883654,
    2.0372753022137546,
];
