//! A sink that spells the events, and short specs.

#![allow(dead_code)]

use experiment_core::{ExitCondition, PhaseSink, SessionRunner};
use serde_json::{json, Value};
use session_recorder::{EventSink, OklError, PhaseContext, SessionEvent};

/// Keeps the events, spelled as `type@time` with their numbers.
#[derive(Default)]
pub struct Trace(pub Vec<String>);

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

impl PhaseSink for Trace {
    fn write_phase_enter(
        &mut self,
        timestamp: f64,
        label: &str,
        _: &PhaseContext,
    ) -> Result<(), OklError> {
        self.0.push(format!("<{label}@{timestamp}"));
        Ok(())
    }

    fn write_phase_exit(
        &mut self,
        timestamp: f64,
        label: &str,
        ended_by: &str,
    ) -> Result<(), OklError> {
        self.0.push(format!(">{label}:{ended_by}@{timestamp}"));
        Ok(())
    }
}

fn op(operandum: Option<i64>) -> String {
    operandum.map(|o| format!("/{o}")).unwrap_or_default()
}

pub fn runner(spec: &Value, exit: Option<ExitCondition>) -> SessionRunner<Trace> {
    SessionRunner::new(spec, exit, Trace::default()).unwrap()
}

pub fn fr(n: u32) -> Value {
    json!({"type": "FR", "params": {"n": n}})
}

/// "zeta" is operandum 0.
pub fn conc(a: Value, b: Value) -> Value {
    json!({"type": "Concurrent", "params": {"components": {"zeta": a, "alpha": b}}})
}

/// `log` equals the reference log `name`, byte for byte. Other implementations
/// compare their logs with these. `UPDATE_FIXTURES=1 cargo test` writes them again.
pub fn compare(name: &str, log: &[u8]) {
    let path = format!(
        "{}/tests/fixtures/okl/{name}.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        std::fs::write(&path, log).unwrap();
        return;
    }
    compare_with(name, log, &path);
}

/// `log` equals the log `name` of a session of trials, byte for byte. Those logs
/// were written by the Python packages (`tests/fixtures/okl/SOURCES.md`), so
/// `UPDATE_FIXTURES` leaves them alone.
pub fn compare_trials(name: &str, log: &[u8]) {
    let path = format!(
        "{}/tests/fixtures/okl/trials/{name}.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    compare_with(name, log, &path);
}

fn compare_with(name: &str, log: &[u8], path: &str) {
    let expected = std::fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let (got, want) = (
        String::from_utf8_lossy(log),
        String::from_utf8_lossy(&expected),
    );
    for (i, (g, w)) in got.lines().zip(want.lines()).enumerate() {
        assert_eq!(g, w, "{name}: line {}", i + 1);
    }
    assert!(log == expected, "{name}: the number of lines differs");
}
