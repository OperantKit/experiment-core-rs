//! The logs in `tests/fixtures/okl/` were written in Python: those of one phase by
//! the `operantkit-py run` command, those of several phases by
//! `scripts/phases_reference.py`.
//! `scripts/regen_okl_fixtures.sh` has the commands. Each test runs the same
//! sessions here and compares the bytes.

use experiment_core::{
    run_phases, run_session, ExitCondition, Phase, RunOptions, SessionRunner, SubjectConfig,
};
use serde_json::{json, Value};
use session_recorder::{OklWriter, PhaseContext, SessionMeta, Value as Meta};

struct Case {
    name: &'static str,
    dsl: &'static str,
    spec: Value,
    exit: ExitCondition,
    rate_hz: f64,
    seed: u64,
}

fn options(dsl: &str, seed: u64) -> RunOptions {
    RunOptions {
        meta: vec![
            ("dsl".to_string(), Meta::Str(dsl.to_string())),
            ("decision".to_string(), Meta::Str("host".to_string())),
            ("seed".to_string(), Meta::Int(seed as i64)),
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
        &options(case.dsl, case.seed),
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

/// One session with phases without a schedule around it, driven by hand.
#[test]
fn habituation() {
    let context = |name: &str, location: Option<&str>| PhaseContext {
        name: Some(name.into()),
        location: location.map(Into::into),
        ..PhaseContext::default()
    };
    let spec = json!({"type": "Concurrent", "params": {"components": {
        "c0": {"type": "FR", "params": {"n": 2}},
        "c1": {"type": "FR", "params": {"n": 3}},
    }}});
    let mut out = Vec::new();
    let mut log = OklWriter::new(&mut out);
    log.write_header(&SessionMeta::new("habituation", "ManualClock", 0.0))
        .unwrap();
    let exit = Some(ExitCondition::ReinforcementCount(2));
    let mut r = SessionRunner::new(&spec, exit, log).unwrap();

    r.begin_phase("habituation", 0.0, &context("A", Some("chamber 1")))
        .unwrap();
    r.handle_response_on(1, 12.5, Some(12.25)).unwrap();
    r.handle_response_on(0, 30.0, None).unwrap();
    r.end_phase(60.0, "experimenter").unwrap();
    r.begin_phase("lever_exposure", 60.0, &PhaseContext::default())
        .unwrap();
    r.handle_response(61.0, None).unwrap();
    r.end_phase(61.0, "responses").unwrap();
    r.start_as_phase("training", 70.0, &context("B", None))
        .unwrap();
    r.handle_tick(70.5).unwrap();
    for (operandum, time) in [(0, 71.0), (1, 72.0), (0, 73.0), (0, 73.5)] {
        r.handle_response_on(operandum, time, None).unwrap();
    }
    r.end_reinforcement(76.0).unwrap();
    r.handle_response_on(1, 77.0, None).unwrap();
    r.handle_response_on(1, 78.0, None).unwrap();
    r.end_reinforcement(81.0).unwrap();
    r.handle_response_on(0, 82.0, None).unwrap();
    r.begin_phase("post_session", 85.0, &PhaseContext::default())
        .unwrap();
    r.handle_response_on(1, 90.0, None).unwrap();
    r.end_phase(100.0, "time").unwrap();
    drop(r);
    compare("habituation", out);
}
