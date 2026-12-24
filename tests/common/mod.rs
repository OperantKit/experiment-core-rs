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
