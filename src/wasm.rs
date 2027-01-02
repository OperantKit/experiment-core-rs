//! The npm package: sessions from contingency-dsl text in JavaScript.

use crate::exit::ExitCondition;
use crate::program::{program_meta, run_program, spec_from_program, ProgramOptions};
use crate::runner::SessionRunner;
use crate::session::Session as Core;
use crate::virtual_subject::SubjectConfig;
use js_sys::{Array, JsString, Object};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{Map, Number, Value};
use session_recorder::{OklWriter, Provenance, SessionMeta, SessionState};
use std::cell::RefCell;
use std::fmt::Display;
use std::io::{self, Write};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

#[wasm_bindgen(typescript_custom_section)]
const OPTIONS: &str = r#"
/** When a session ends. Give one of the two at most. */
export interface ExitOptions {
  /** End after this many reinforcers. */
  exitReinforcers?: number;
  /** End after this many seconds of session time. */
  exitTime?: number;
}

/** Options of `runVirtual`, which needs one of the exits. */
export interface VirtualOptions extends ExitOptions {
  /** Session name in the header of the log. Default `"session"`. */
  name?: string;
  /** Mean responses per second of the subject on each operandum. Default 1. */
  rateHz?: number;
  /** Seed of the subject: a whole number from 0 to 2^53 - 1. Default 0. */
  seed?: number;
  /** Seconds that a reinforcer lasts. Default 0.5. */
  reinforcerDuration?: number;
  /** Give up after this many steps. */
  maxSteps?: number;
  /** Stop after this many seconds, finished or not. */
  maxDuration?: number;
}

/** Options of `Session`. Without an exit it goes on until you stop. */
export interface SessionOptions extends ExitOptions {
  /** Session name in the header of the log. Default `"session"`. */
  name?: string;
  /** Name of your clock in the header of the log. Default `"ManualClock"`. */
  clock?: string;
}
"#;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
struct VirtualOptions {
    exit_reinforcers: Option<u64>,
    exit_time: Option<f64>,
    name: String,
    rate_hz: f64,
    seed: u64,
    reinforcer_duration: f64,
    max_steps: Option<u64>,
    max_duration: Option<f64>,
}

impl Default for VirtualOptions {
    fn default() -> Self {
        VirtualOptions {
            exit_reinforcers: None,
            exit_time: None,
            name: "session".into(),
            rate_hz: 1.0,
            seed: 0,
            reinforcer_duration: 0.5,
            max_steps: None,
            max_duration: None,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
struct SessionOptions {
    exit_reinforcers: Option<u64>,
    exit_time: Option<f64>,
    name: String,
    clock: String,
}

impl Default for SessionOptions {
    fn default() -> Self {
        SessionOptions {
            exit_reinforcers: None,
            exit_time: None,
            name: "session".into(),
            clock: "ManualClock".into(),
        }
    }
}

fn error(message: impl Display) -> JsError {
    JsError::new(&message.to_string())
}

/// The options in a plain object of numbers and strings. `JSON.stringify` would
/// drop what it does not know and turn `NaN` into `null`.
fn options<T: DeserializeOwned + Default>(value: Option<&JsValue>) -> Result<T, JsError> {
    let Some(value) = value.filter(|v| !v.is_undefined()) else {
        return Ok(T::default());
    };
    let Some(object) = value
        .dyn_ref::<Object>()
        .filter(|o| !Array::is_array(o) && o.to_string() == "[object Object]")
    else {
        return Err(error("options: expected a plain object"));
    };
    let mut map = Map::new();
    for entry in Object::entries(object).iter() {
        let entry = Array::from(&entry);
        let (key, value) = (String::from(JsString::from(entry.get(0))), entry.get(1));
        let item = if value.is_undefined() {
            continue;
        } else if let Some(text) = value.as_string() {
            Value::String(text)
        } else if let Some(number) = value.as_f64().and_then(number) {
            Value::Number(number)
        } else {
            return Err(error(format!(
                "options: {key} must be a finite number or a string"
            )));
        };
        map.insert(key, item);
    }
    serde_json::from_value(Value::Object(map)).map_err(|e| error(format!("options: {e}")))
}

/// A JavaScript number; a whole one that is exact reads as an integer.
fn number(value: f64) -> Option<Number> {
    const EXACT: f64 = 9_007_199_254_740_991.0;
    if value.fract() == 0.0 && (0.0..=EXACT).contains(&value) {
        return Some(Number::from(value as u64));
    }
    Number::from_f64(value)
}

fn time(value: &JsValue) -> Result<f64, JsError> {
    value
        .as_f64()
        .filter(|t| t.is_finite())
        .ok_or_else(|| error("the time must be a finite number"))
}

fn schedule_text(value: &JsValue) -> Result<String, JsError> {
    value
        .as_string()
        .ok_or_else(|| error("the schedule must be a string"))
}

fn exit(reinforcers: Option<u64>, time: Option<f64>) -> Result<Option<ExitCondition>, JsError> {
    match (reinforcers, time) {
        (Some(_), Some(_)) => Err(error("give exitReinforcers or exitTime, not both")),
        (Some(0), None) => Err(error("exitReinforcers must be at least 1")),
        (None, Some(t)) if t <= 0.0 => Err(error("exitTime must be above 0")),
        (Some(n), None) => Ok(Some(ExitCondition::ReinforcementCount(n))),
        (None, Some(t)) => Ok(Some(ExitCondition::TimeLimit(t))),
        (None, None) => Ok(None),
    }
}

/// Run a session of a contingency-dsl schedule on a virtual subject and return
/// its OKL v1 log: the one `operantkit run` writes, except that the last digit
/// of a time or a potency can differ (see docs/en/python-parity.md).
#[wasm_bindgen(js_name = "runVirtual")]
pub fn run_virtual(
    #[wasm_bindgen(unchecked_param_type = "string")] schedule: &JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "VirtualOptions")] options: Option<JsValue>,
) -> Result<String, JsError> {
    let schedule = schedule_text(schedule)?;
    let o: VirtualOptions = self::options(options.as_ref())?;
    let exit = exit(o.exit_reinforcers, o.exit_time)?
        .ok_or_else(|| error("give exitReinforcers or exitTime"))?;
    let run = ProgramOptions {
        exit,
        subject: SubjectConfig {
            rate_hz: o.rate_hz,
            seed: o.seed,
        },
        accuracy: None,
        session_name: o.name,
        reinforcer_duration: o.reinforcer_duration,
        max_steps: o.max_steps,
        max_duration: o.max_duration,
        schedule_seed: None,
        versions: Vec::new(),
    };
    let mut log = Vec::new();
    run_program(&schedule, &run, &mut log).map_err(error)?;
    String::from_utf8(log).map_err(error)
}

/// A log that grows while a writer holds it.
#[derive(Clone, Default)]
struct SharedLog(Rc<RefCell<Vec<u8>>>);

impl Write for SharedLog {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A session of a contingency-dsl schedule that you drive: you tell it when
/// responses happen and when reinforcers end.
///
/// Times are seconds and never go back. The session keeps no clock of its own,
/// so a schedule that delivers by time alone, and a time limit, act only at the
/// next call: call `tick` often enough for them. A session goes on after an
/// error.
#[wasm_bindgen]
pub struct Session {
    /// What `start` needs; taken by it.
    unstarted: Option<(Core, SessionMeta)>,
    runner: Option<SessionRunner<OklWriter<SharedLog>>>,
    log: SharedLog,
    concurrent: bool,
    operandum_count: usize,
    last_time: f64,
}

#[wasm_bindgen]
impl Session {
    /// A session that has not started.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "string")] schedule: &JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "SessionOptions")] options: Option<JsValue>,
    ) -> Result<Session, JsError> {
        let schedule = schedule_text(schedule)?;
        let o: SessionOptions = self::options(options.as_ref())?;
        let exit = exit(o.exit_reinforcers, o.exit_time)?;
        let (spec, schedule_seed) = spec_from_program(&schedule, None).map_err(error)?;
        let core = Core::new(&spec, exit).map_err(error)?;
        let mut meta = SessionMeta::new(o.name, o.clock, 0.0);
        let origin = Provenance {
            schedule_seed,
            ..Provenance::default()
        };
        meta.metadata = program_meta(&schedule, &origin);
        Ok(Session {
            concurrent: core.is_concurrent(),
            operandum_count: core.operandum_count(),
            unstarted: Some((core, meta)),
            runner: None,
            log: SharedLog::default(),
            last_time: f64::NEG_INFINITY,
        })
    }

    /// Begin the session at `time`. The schedule sees the start as a tick, so
    /// its intervals count from here.
    pub fn start(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "number")] time: &JsValue,
    ) -> Result<(), JsError> {
        let time = self::time(time)?;
        let (core, mut meta) = self
            .unstarted
            .take()
            .ok_or_else(|| error("the session has started"))?;
        meta.timestamp = time;
        let mut writer = OklWriter::new(self.log.clone());
        writer.write_header(&meta).map_err(error)?;
        let runner = self
            .runner
            .insert(SessionRunner::from_session(core, writer));
        self.last_time = time;
        runner
            .start(time)
            .and_then(|()| runner.handle_tick(time))
            .map_err(error)
    }

    /// Record a response at `time`. `operandum` is the number of the component
    /// of a concurrent schedule, from 0; leave it out otherwise.
    pub fn respond(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "number")] time: &JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "number")] operandum: Option<JsValue>,
    ) -> Result<(), JsError> {
        let operandum = self.operandum(operandum.as_ref())?;
        let concurrent = self.concurrent;
        let (runner, time) = self.running(time)?;
        let result = if concurrent {
            runner.handle_response_on(operandum, time, None)
        } else {
            runner.handle_response(time, None)
        };
        result.map_err(error)
    }

    /// Let the time pass to `time`.
    pub fn tick(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "number")] time: &JsValue,
    ) -> Result<(), JsError> {
        let (runner, time) = self.running(time)?;
        runner.handle_tick(time).map_err(error)
    }

    /// End the reinforcer being delivered at `time`.
    #[wasm_bindgen(js_name = "endReinforcement")]
    pub fn end_reinforcement(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "number")] time: &JsValue,
    ) -> Result<(), JsError> {
        if self.state_now() != SessionState::Reinforcing {
            return Err(error("there is no reinforcer to end"));
        }
        let (runner, time) = self.running(time)?;
        runner.end_reinforcement(time).map_err(error)
    }

    /// `"IDLE"`, `"RUNNING"`, `"REINFORCING"` or `"FINISHED"`.
    #[wasm_bindgen(getter)]
    pub fn state(&self) -> String {
        self.state_now().name().to_string()
    }

    /// Reinforcers started so far.
    #[wasm_bindgen(getter, js_name = "reinforcementCount")]
    pub fn reinforcement_count(&self) -> f64 {
        self.runner
            .as_ref()
            .map_or(0.0, |r| r.reinforcement_count() as f64)
    }

    /// Number of operanda.
    #[wasm_bindgen(getter, js_name = "operandumCount")]
    pub fn operandum_count(&self) -> usize {
        self.operandum_count
    }

    /// The OKL v1 log so far; empty before the start.
    #[wasm_bindgen(getter)]
    pub fn log(&self) -> Result<String, JsError> {
        String::from_utf8(self.log.0.borrow().clone()).map_err(error)
    }

    fn state_now(&self) -> SessionState {
        match &self.runner {
            None => SessionState::Idle,
            Some(r) if r.is_finished() => SessionState::Finished,
            Some(r) if r.is_reinforcing() => SessionState::Reinforcing,
            Some(_) => SessionState::Running,
        }
    }

    /// The operandum that a response names.
    fn operandum(&self, value: Option<&JsValue>) -> Result<usize, JsError> {
        let Some(value) = value.filter(|v| !v.is_undefined()) else {
            if self.concurrent {
                return Err(error("a concurrent schedule needs an operandum"));
            }
            return Ok(0);
        };
        let count = self.operandum_count;
        match value.as_f64() {
            Some(n) if n.fract() == 0.0 && n >= 0.0 && n < count as f64 => Ok(n as usize),
            Some(n) => Err(error(format!(
                "operandum {n} is not a whole number from 0 to {}",
                count - 1
            ))),
            None => Err(error("the operandum must be a number")),
        }
    }

    /// The runner of a session that can go on at `time`, which becomes the
    /// last time.
    fn running(
        &mut self,
        time: &JsValue,
    ) -> Result<(&mut SessionRunner<OklWriter<SharedLog>>, f64), JsError> {
        let time = self::time(time)?;
        if time < self.last_time {
            return Err(error(format!(
                "the time {time} is before {}, the last one given",
                self.last_time
            )));
        }
        match &mut self.runner {
            Some(runner) if !runner.is_finished() => {
                self.last_time = time;
                Ok((runner, time))
            }
            _ => Err(error("the session is not running")),
        }
    }
}
