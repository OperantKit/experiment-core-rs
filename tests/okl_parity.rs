//! The logs in `tests/fixtures/okl/` were written by the Python `operant run`
//! command; `scripts/regen_okl_fixtures.sh` has the commands. Each test runs the same
//! session here and compares the bytes.

use experiment_core::{run_session, ExitCondition, RunOptions, SubjectConfig};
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
    let path = format!(
        "{}/tests/fixtures/okl/{}.txt",
        env!("CARGO_MANIFEST_DIR"),
        case.name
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
        assert_eq!(g, w, "{}: line {}", case.name, i + 1);
    }
    panic!(
        "{}: {} lines here, {} in the fixture",
        case.name,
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
