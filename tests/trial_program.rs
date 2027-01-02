//! Sessions of trials from contingency-dsl text, as `operantkit run` runs them.
#![cfg(feature = "dsl")]

mod common;

use common::compare_trials;
use experiment_core::{run_program, ExitCondition, ProgramOptions, SubjectConfig};
use ExitCondition::{ReinforcementCount, TimeLimit, TrialCount};

fn options(exit: ExitCondition, accuracy: Option<f64>, rate_hz: f64, seed: u64) -> ProgramOptions {
    ProgramOptions {
        exit,
        subject: SubjectConfig { rate_hz, seed },
        accuracy,
        session_name: "session".into(),
        reinforcer_duration: 0.5,
        max_steps: None,
        max_duration: None,
        schedule_seed: None,
        versions: vec![],
    }
}

fn seeded(expression: &str, seed: u64) -> String {
    format!("{expression} @algorithm(\"fleshler-hoffman\", seed={seed})")
}

fn check(name: &str, expression: &str, schedule_seed: u64, options: &ProgramOptions) {
    let mut log = Vec::new();
    run_program(&seeded(expression, schedule_seed), options, &mut log).unwrap();
    compare_trials(name, &log);
}

#[test]
fn matching_to_sample() {
    let crf = "MTS(comparisons=3, consequence=CRF, ITI=5-s)";
    check("mts", crf, 4, &options(TrialCount(12), Some(0.7), 1.0, 0));
    check(
        "mts_correct",
        "MTS(comparisons=2, consequence=CRF, ITI=5-s)",
        5,
        &options(ReinforcementCount(4), None, 2.0, 1),
    );
    check(
        "mts_wrong",
        "MTS(comparisons=4, consequence=CRF, ITI=3-s)",
        6,
        &options(TrialCount(8), Some(0.0), 1.0, 2),
    );
    check(
        "mts_choice",
        "MTS(comparisons=3, consequence=CRF, ITI=4-s, LH=1-s)",
        7,
        &options(TimeLimit(60.0), Some(0.7), 0.2, 3),
    );
    check(
        "mts_correction",
        "MTS(comparisons=3, consequence=CRF, ITI=2-s, correction=2)",
        8,
        &options(TrialCount(15), Some(0.3), 1.0, 4),
    );
}

/// Each outcome has a schedule of its own. The reinforcer lasts as long as the
/// ITI, so the next trial begins when it ends, also after the last one.
#[test]
fn outcomes_with_schedules() {
    let mut run = options(TrialCount(10), Some(0.5), 1.0, 5);
    run.reinforcer_duration = 5.0;
    check(
        "mts_outcomes",
        "MTS(comparisons=3, consequence=FR 2, incorrect=FR 3, ITI=5-s)",
        9,
        &run,
    );
}

#[test]
fn a_session_cut_by_the_time_ceiling() {
    let mut run = options(ReinforcementCount(50), Some(0.7), 1.0, 6);
    run.session_name = "cut trials".into();
    run.max_duration = Some(40.0);
    let crf = "MTS(comparisons=3, consequence=CRF, ITI=5-s)";
    check("mts_cut", crf, 10, &run);
}

#[test]
fn go_no_go() {
    let crf = "GoNoGo(responseWindow=5-s, consequence=CRF, ITI=10-s)";
    let run = options(TrialCount(12), Some(0.7), 1.0, 0);
    check("gonogo", crf, 4, &run);
    let run = options(ReinforcementCount(4), None, 1.0, 1);
    check("gonogo_correct", crf, 5, &run);
    check(
        "gonogo_wrong",
        "GoNoGo(responseWindow=2-s, consequence=CRF, falseAlarm=FR 2, ITI=3-s)",
        6,
        &options(TimeLimit(60.0), Some(0.0), 0.5, 2),
    );
}

/// The text says how long an error stops the trials.
#[test]
fn a_timeout_after_an_error() {
    let text = "MTS(comparisons=2, consequence=CRF, incorrect=FT 3-s, ITI=4-s)";
    let mut log = Vec::new();
    let run = options(TrialCount(2), Some(0.0), 1.0, 1);
    run_program(&seeded(text, 1), &run, &mut log).unwrap();
    let log = String::from_utf8(log).unwrap();
    let time = |kind: &str, trial: &str| -> f64 {
        let mut rows = log.lines().map(|line| line.split('\t').collect::<Vec<_>>());
        let row = rows.find(|row| row.len() > 2 && row[1] == kind && row[2] == trial);
        row.unwrap()[0].parse().unwrap()
    };
    let between = time("trial_start", "2") - time("trial_end", "1");
    assert!((between - 7.0).abs() < 1e-6, "{between}");
}

/// The order of the trials is drawn by the schedule, and the header keeps its
/// seed.
#[test]
fn trials_without_a_seed_can_be_drawn_again() {
    let text = "MTS(comparisons=3, consequence=CRF, ITI=5-s)";
    let run = |options: &ProgramOptions| {
        let mut log = Vec::new();
        run_program(text, options, &mut log).unwrap();
        String::from_utf8(log).unwrap()
    };
    let mut options = options(TrialCount(20), None, 1.0, 1);
    let first = run(&options);
    let seed = first
        .lines()
        .find_map(|line| line.strip_prefix("#   schedule_seed = "))
        .expect("the trials were left to chance");
    options.schedule_seed = Some(seed.parse().unwrap());
    assert_eq!(run(&options), first);
}

#[test]
fn what_cannot_run_is_refused_before_the_log() {
    let mts = "MTS(comparisons=3, consequence=CRF, ITI=5-s)";
    let gonogo = "GoNoGo(responseWindow=5-s, consequence=CRF, ITI=10-s)";
    let count = ReinforcementCount(3);
    let inside = format!("Mult({mts}, FR 3)");
    let cases = [
        ("FR 3", TrialCount(3), None, "MTS or GoNoGo"),
        ("FR 3", count, Some(0.5), "MTS or GoNoGo"),
        // Responses reach a GoNoGo inside another schedule, but its trials are
        // not counted.
        (
            &*format!("Mult({gonogo}, FR 3)"),
            TrialCount(3),
            None,
            "MTS or GoNoGo",
        ),
        (mts, TrialCount(0), None, "at least 1"),
        (mts, count, Some(1.5), "from 0 to 1"),
        (
            "MTS(comparisons=3, consequence=CRF, ITI=5-s, delay=4-s)",
            count,
            None,
            "when the sample goes off",
        ),
        (
            "MTS(comparisons=3, consequence=CRF, ITI=0.4-s)",
            count,
            None,
            "ITI",
        ),
        (&inside, count, None, "inside another schedule"),
        (&inside, TrialCount(3), None, "inside another schedule"),
    ];
    for (text, exit, accuracy, message) in cases {
        let mut log = Vec::new();
        let error = run_program(text, &options(exit, accuracy, 1.0, 0), &mut log).unwrap_err();
        assert!(error.to_string().contains(message), "{text}: {error}");
        assert!(log.is_empty(), "{text}");
    }
}
