//! Sessions from contingency-dsl text: the seeds and versions in the header.
#![cfg(feature = "dsl")]

mod common;

use common::compare;
use experiment_core::{run_program, ExitCondition, ProgramOptions, SubjectConfig};
use session_recorder::{read_str, OnUnknown, Provenance};

fn run(program: &str, schedule_seed: Option<u64>) -> (String, Provenance) {
    let options = ProgramOptions {
        exit: ExitCondition::ReinforcementCount(6),
        subject: SubjectConfig {
            rate_hz: 1.0,
            seed: 5,
        },
        accuracy: None,
        session_name: "session".into(),
        reinforcer_duration: 0.5,
        max_steps: None,
        max_duration: None,
        schedule_seed,
        versions: vec![("some-command".into(), "1.2.3".into())],
    };
    let mut log = Vec::new();
    run_program(program, &options, &mut log).unwrap();
    let log = String::from_utf8(log).unwrap();
    let header = read_str(&log, OnUnknown::Error).unwrap().meta;
    let body = log.split("# ---\n").nth(1).unwrap().to_string();
    (body, Provenance::from_metadata(&header.metadata))
}

#[test]
fn a_session_whose_text_has_no_seed_can_be_drawn_again() {
    let text = "Conc(VI 10-s, VI 10-s, COD=1-s)";
    let (first, origin) = run(text, None);
    let seed = origin
        .schedule_seed
        .expect("the values were left to chance");
    let written = format!("@algorithm(\"fleshler-hoffman\", seed={seed})\n{text}");
    let (again, origin) = run(&written, None);
    assert_eq!(first, again);
    assert_eq!(origin.schedule_seed, None);
    assert_eq!(first, run(text, Some(seed as u64)).0);
}

#[test]
fn each_session_draws_its_own_seed() {
    let seed = || run("VI 10-s", None).1.schedule_seed;
    assert_ne!(seed(), seed());
}

#[test]
fn a_schedule_without_draws_has_no_seed() {
    let (_, origin) = run("FR 3", None);
    assert_eq!(
        origin,
        Provenance {
            versions: vec![("some-command".into(), "1.2.3".into())],
            seed: Some(5),
            schedule_seed: None,
        }
    );
}

/// The logs of `operantkit run` that `reference_logs.rs` does not write.
#[test]
fn reference_logs() {
    let mut options = ProgramOptions {
        exit: ExitCondition::ReinforcementCount(50),
        subject: SubjectConfig {
            rate_hz: 1.0,
            seed: 0,
        },
        accuracy: None,
        session_name: "cut \"short\"".into(),
        reinforcer_duration: 2.0,
        max_steps: None,
        max_duration: Some(40.0),
        schedule_seed: None,
        versions: vec![],
    };
    let mut log = Vec::new();
    let text = "VI 10-s @algorithm(\"fleshler-hoffman\", seed=4)";
    run_program(text, &options, &mut log).unwrap();
    compare("cut", &log);

    options.exit = ExitCondition::TimeLimit(60.0);
    options.subject = SubjectConfig {
        rate_hz: 2.0,
        seed: 3,
    };
    options.session_name = "session".into();
    options.reinforcer_duration = 0.5;
    options.max_duration = None;
    let mut log = Vec::new();
    let text = "@algorithm(\"fleshler-hoffman\", seed=5)\nLH = 2-s\nConc(VI 10-s, FR 5, COD=1-s)";
    run_program(text, &options, &mut log).unwrap();
    compare("lines", &log);
}
