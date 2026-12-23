//! The logs in `tests/fixtures/okl/` were written in Python: those of one phase by
//! the `operant run` command, those of several phases by
//! `scripts/phases_reference.py`.
//! `scripts/regen_okl_fixtures.sh` has the commands. Each test runs the same
//! sessions here and compares the bytes.

use experiment_core::{run_phases, run_session, ExitCondition, Phase, RunOptions, SubjectConfig};
use serde_json::{json, Value};
use session_recorder::Value as Meta;

struct Case {
    name: &'static str,
    dsl: &'static str,
    spec: Value,
    exit: ExitCondition,
    rate_hz: f64,
    seed: u64,
}

fn options(dsl: &str) -> RunOptions {
    RunOptions {
        meta: vec![
            ("dsl".to_string(), Meta::Str(dsl.to_string())),
            ("decision".to_string(), Meta::Str("host".to_string())),
        ],
        ..RunOptions::default()
    }
}

fn check(case: Case) {
    let mut out = Vec::new();
    let subject = SubjectConfig {
        rate_hz: case.rate_hz,
        seed: case.seed,
    };
    run_session(
        &case.spec,
        case.exit,
        &subject,
        &options(case.dsl),
        &mut out,
    )
    .unwrap();
    compare(case.name, out);
}

fn compare(name: &str, out: Vec<u8>) {
    let path = format!(
        "{}/tests/fixtures/okl/{name}.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    let expected = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    if out == expected {
        return;
    }
    let (got, want) = (
        String::from_utf8(out).unwrap(),
        String::from_utf8(expected).unwrap(),
    );
    for (i, (g, w)) in got.lines().zip(want.lines()).enumerate() {
        assert_eq!(g, w, "{name}: line {}", i + 1);
    }
    panic!(
        "{name}: {} lines here, {} in the fixture",
        got.lines().count(),
        want.lines().count()
    );
}

#[test]
fn fr3() {
    check(Case {
        name: "fr3",
        dsl: "FR3",
        spec: json!({"type": "FR", "params": {"n": 3}}),
        exit: ExitCondition::ReinforcementCount(5),
        rate_hz: 5.0,
        seed: 1,
    });
}

#[test]
fn vi30() {
    check(Case {
        name: "vi30",
        dsl: r#"VI 30-s @algorithm("fleshler-hoffman", seed=7)"#,
        spec: json!({"type": "VI", "params": {"mean_interval": 30.0, "seed": 7}}),
        exit: ExitCondition::TimeLimit(600.0),
        rate_hz: 1.0,
        seed: 2,
    });
}

#[test]
fn conc() {
    check(Case {
        name: "conc",
        dsl: r#"Conc(VI 30-s, VI 60-s, COD=2-s) @algorithm("fleshler-hoffman", seed=3)"#,
        spec: json!({"type": "Concurrent", "params": {
            "components": {
                "c0": {"type": "VI", "params": {"mean_interval": 30.0, "seed": 3}},
                "c1": {"type": "VI", "params": {"mean_interval": 60.0, "seed": 4}},
            },
            "cod": 2.0,
            "frco": 0,
        }}),
        exit: ExitCondition::TimeLimit(600.0),
        rate_hz: 0.5,
        seed: 4,
    });
}

/// A reinforcer that becomes due during access is delivered when access ends,
/// away from the last response, so its potency is below 1.
#[test]
fn fttick() {
    check(Case {
        name: "fttick",
        dsl: "FT 0.3-s",
        spec: json!({"type": "FT", "params": {"interval": 0.3}}),
        exit: ExitCondition::ReinforcementCount(4),
        rate_hz: 1.0,
        seed: 11,
    });
}

#[test]
fn fi10() {
    check(Case {
        name: "fi10",
        dsl: "FI 10-s",
        spec: json!({"type": "FI", "params": {"interval": 10.0}}),
        exit: ExitCondition::ReinforcementCount(10),
        rate_hz: 2.0,
        seed: 5,
    });
}

#[test]
fn vr5() {
    check(Case {
        name: "vr5",
        dsl: r#"VR 5 @algorithm("fleshler-hoffman", seed=9)"#,
        spec: json!({"type": "VR", "params": {"mean": 5.0, "seed": 9}}),
        exit: ExitCondition::ReinforcementCount(20),
        rate_hz: 3.0,
        seed: 10,
    });
}

#[test]
fn ext() {
    check(Case {
        name: "ext",
        dsl: "EXT",
        spec: json!({"type": "EXT", "params": {}}),
        exit: ExitCondition::TimeLimit(60.0),
        rate_hz: 1.0,
        seed: 6,
    });
}

#[test]
fn ft() {
    check(Case {
        name: "ft",
        dsl: "FT 5-s",
        spec: json!({"type": "FT", "params": {"interval": 5.0}}),
        exit: ExitCondition::ReinforcementCount(3),
        rate_hz: 0.2,
        seed: 8,
    });
}

fn check_phases(name: &str, session_name: &str, subject: SubjectConfig, phases: &[Phase]) {
    let options = RunOptions {
        session_name: session_name.to_string(),
        meta: vec![("decision".to_string(), Meta::Str("host".to_string()))],
        ..RunOptions::default()
    };
    let mut out = Vec::new();
    run_phases(phases, &subject, &options, &mut out).unwrap();
    compare(name, out);
}

fn vi(mean: f64, seed: u64) -> Value {
    json!({"type": "VI", "params": {"mean_interval": mean, "seed": seed}})
}

fn ext_spec() -> Value {
    json!({"type": "EXT", "params": {}})
}

fn conc_spec(c0: Value, c1: Value, cod: f64) -> Value {
    json!({"type": "Concurrent", "params": {
        "components": {"c0": c0, "c1": c1},
        "cod": cod,
        "frco": 0,
    }})
}

#[test]
fn phases() {
    let subject = SubjectConfig {
        rate_hz: 1.0,
        seed: 2,
    };
    let houselight = || vec!["houselight".to_string()];
    check_phases(
        "phases",
        "aba",
        subject,
        &[
            Phase {
                label: "acquisition".into(),
                context: Some("A".into()),
                stimuli: houselight(),
                spec: vi(10.0, 7),
                exit: ExitCondition::ReinforcementCount(5),
            },
            Phase {
                label: "extinction".into(),
                context: Some("B".into()),
                stimuli: vec![],
                spec: ext_spec(),
                exit: ExitCondition::TimeLimit(60.0),
            },
            Phase {
                label: "test".into(),
                context: Some("A".into()),
                stimuli: houselight(),
                spec: ext_spec(),
                exit: ExitCondition::TimeLimit(30.0),
            },
        ],
    );
}

/// One responder per component goes on into the next phase, and stimuli are
/// listed in order.
#[test]
fn phases_conc() {
    let subject = SubjectConfig {
        rate_hz: 0.5,
        seed: 4,
    };
    check_phases(
        "phases_conc",
        "conc_phases",
        subject,
        &[
            Phase {
                label: "baseline".into(),
                context: Some("A".into()),
                stimuli: vec!["houselight".into(), "left key red".into()],
                spec: conc_spec(vi(10.0, 3), vi(20.0, 4), 2.0),
                exit: ExitCondition::ReinforcementCount(6),
            },
            Phase {
                label: "reversal".into(),
                context: Some("A".into()),
                stimuli: vec!["houselight".into()],
                spec: conc_spec(vi(20.0, 5), vi(10.0, 6), 2.0),
                exit: ExitCondition::TimeLimit(60.0),
            },
            Phase {
                label: "extinction".into(),
                context: None,
                stimuli: vec![],
                spec: conc_spec(ext_spec(), ext_spec(), 0.0),
                exit: ExitCondition::TimeLimit(20.0),
            },
        ],
    );
}
