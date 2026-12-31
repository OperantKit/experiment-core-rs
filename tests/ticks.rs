//! Time ticks while a reinforcer is delivered leave its start event as it is.
//! The logs `tests/fixtures/okl/ticks_*.txt` were written in Python by
//! `scripts/ticks_reference.py`, which drives the same steps by hand.

use experiment_core::{ExitCondition, Session, SessionRunner};
use serde_json::{json, Value};
use session_recorder::{EventSink, OklWriter, ResponseEvent, SessionMeta};
use Step::*;

#[derive(Clone, Copy)]
enum Step {
    Response(f64),
    ResponseOn(usize, f64),
    Tick(f64),
    /// The reinforcer ends.
    End(f64),
}

/// Runs the steps twice and compares both logs with the one in the fixture.
fn check(name: &str, spec: Value, reinforcers: u64, steps: &[Step]) {
    let path = format!(
        "{}/tests/fixtures/okl/{name}.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let exit = Some(ExitCondition::ReinforcementCount(reinforcers));

    let runner = SessionRunner::new(&spec, exit, open_log(name)).unwrap();
    assert_eq!(logged_at_once(runner, steps), expected, "{name}: logged");

    let session = Session::new(&spec, exit).unwrap();
    assert_eq!(
        kept_to_the_end(session, name, steps),
        expected,
        "{name}: kept"
    );
}

/// Each event is written before the next step.
fn logged_at_once(mut runner: SessionRunner<OklWriter<Vec<u8>>>, steps: &[Step]) -> String {
    runner.start(0.0).unwrap();
    for step in steps {
        match *step {
            Response(t) => runner.handle_response(t, None),
            ResponseOn(operandum, t) => runner.handle_response_on(operandum, t, None),
            Tick(t) => runner.handle_tick(t),
            End(t) => runner.end_reinforcement(t),
        }
        .unwrap();
    }
    text(runner.into_sink())
}

/// The events stay in the session until the last step, so a change to one that
/// is already there would show.
fn kept_to_the_end(mut session: Session, name: &str, steps: &[Step]) -> String {
    let mut total = 0;
    session.start(0.0);
    for step in steps {
        match *step {
            Response(t) => {
                total += 1;
                session.record_response(response(total, t, None));
                session.update(t, total)
            }
            ResponseOn(operandum, t) => {
                total += 1;
                session.record_response(response(total, t, Some(operandum as i64)));
                session.update_on(operandum, t)
            }
            Tick(t) => session.update(t, total),
            End(t) => session.end_reinforcement(t),
        }
        .unwrap();
    }
    let mut log = open_log(name);
    while let Some(event) = session.take_event() {
        log.emit(&event).unwrap();
    }
    text(log)
}

fn response(id: u64, timestamp: f64, operandum: Option<i64>) -> ResponseEvent {
    ResponseEvent {
        id: id as i64,
        timestamp,
        operandum,
        device_time: None,
    }
}

fn open_log(name: &str) -> OklWriter<Vec<u8>> {
    let mut log = OklWriter::new(Vec::new());
    log.write_header(&SessionMeta::new(name, "ManualClock", 0.0))
        .unwrap();
    log
}

fn text(log: OklWriter<Vec<u8>>) -> String {
    String::from_utf8(log.into_inner()).unwrap()
}

fn fr(n: u32) -> Value {
    json!({"type": "FR", "params": {"n": n}})
}

fn ft(interval: f64) -> Value {
    json!({"type": "FT", "params": {"interval": interval}})
}

#[test]
fn ticks_fr() {
    check(
        "ticks_fr",
        fr(2),
        2,
        &[
            Response(1.0),
            Response(2.0),
            Tick(2.5),
            Tick(2.9),
            End(3.0),
            Response(4.0),
            Response(5.0),
            Tick(5.5),
            End(6.0),
        ],
    );
}

/// The reinforcer starts at a tick, 2 s after the last response, so its potency
/// is below 1; later ticks do not lower it further.
#[test]
fn ticks_ft() {
    check(
        "ticks_ft",
        json!({"type": "FT", "params": {"interval": 5.0}}),
        1,
        &[
            Tick(0.0),
            Response(3.0),
            Tick(5.0),
            Tick(5.5),
            Tick(5.9),
            End(6.0),
        ],
    );
}

/// With a response on the other operandum between two ticks.
#[test]
fn ticks_conc() {
    check(
        "ticks_conc",
        json!({"type": "Concurrent", "params": {"components": {"c0": fr(2), "c1": fr(1)}}}),
        2,
        &[
            ResponseOn(0, 1.0),
            ResponseOn(1, 2.0),
            Tick(2.5),
            ResponseOn(0, 2.6),
            Tick(2.9),
            End(3.0),
            ResponseOn(0, 4.0),
            Tick(4.5),
            End(5.0),
        ],
    );
}

/// Time completes the component of `c0`, once after a response on `c1` and
/// once after one on `c0`. Both reinforcers are of `c0`.
#[test]
fn ticks_conc_delayed() {
    let delayed = json!({"type": "Tandem", "params": {"components": [fr(1), ft(5.0)]}});
    check(
        "ticks_conc_delayed",
        json!({"type": "Concurrent", "params": {"components": {"c0": delayed, "c1": fr(5)}}}),
        2,
        &[
            ResponseOn(0, 1.0),
            ResponseOn(1, 3.0),
            Tick(6.0),
            End(7.0),
            ResponseOn(0, 8.0),
            Tick(13.0),
            End(14.0),
        ],
    );
}

/// A reinforcer that comes before any response is delivered.
#[test]
fn ticks_conc_before_responses() {
    check(
        "ticks_conc_before_responses",
        json!({"type": "Concurrent", "params": {"components": {"c0": fr(5), "c1": ft(5.0)}}}),
        1,
        &[Tick(0.0), Tick(5.0), End(6.0)],
    );
}
