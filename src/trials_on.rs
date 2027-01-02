//! Sessions of trials on an apparatus.

use crate::drive::RunOptions;
use crate::error::SessionError;
use crate::exit::ExitCondition;
use crate::trials::{Operandum, Plan, Procedure, Stage, Trial, Trials};
use experiment_io::{
    Apparatus, ApparatusEvent, ApparatusInfo, Clock, OutputCommand, PortError, ResponseSample,
};
use serde_json::Value;
use session_recorder::{SessionMeta, Value as LogValue};
use std::io::Write;

/// What the inputs and outputs of an apparatus are in a session of trials.
///
/// A place is where something of a trial is: `sample`, `choice_0`, `choice_1`
/// and so on for the comparisons, and in Go/NoGo `main` for the operandum and
/// `go` and `nogo` for the two stimuli.
#[derive(Clone, Debug, PartialEq)]
pub struct TrialSetup {
    /// The input and the place of each operandum. Every input has a place.
    ///
    /// Without it the inputs are `choice_0`, `choice_1` and so on in their order,
    /// or `main` in Go/NoGo. A schedule that waits for a response to the sample
    /// (`observing_response`) needs it.
    pub inputs: Option<Vec<(String, String)>>,
    /// The output of each stimulus at each place. One that the schedule can show
    /// must not be missing.
    pub stimuli: Vec<StimulusOutput>,
    /// The output that delivers the reinforcer.
    pub reinforcer: String,
    /// Kind of the clock, for the header of the log.
    pub clock_type: String,
    /// The longest time between two looks at the apparatus, in seconds.
    pub poll_interval: f64,
}

/// The output that shows one stimulus at one place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StimulusOutput {
    /// The place; see [`TrialSetup`].
    pub place: String,
    /// The name of the stimulus in the trial types of the schedule; `None` if the
    /// schedule has none, and in Go/NoGo.
    pub stimulus: Option<String>,
    /// The output.
    pub output: String,
}

/// Run one session of trials on an apparatus and write its OKL v1 log to `out`.
///
/// `spec` is a `MatchingToSample` or `GoNoGo` schedule. The log is that of
/// [`run_trials`](crate::run_trials), with the tables of `setup` in its header.
/// Its times are those of `clock`, at which a response was read and a stimulus
/// was commanded. See "On an apparatus" in `docs/en/library.md`.
///
/// The session stops with an error at anything from the apparatus that is no
/// response, such as a link that failed, and at a command that was not carried
/// out. The outputs of the stimuli are switched off and the apparatus is closed
/// at the end, also after an error. `max_steps` of `options` is not used.
///
/// Nothing is written and the apparatus is not opened if an argument is wrong.
pub fn run_trials_on<W: Write>(
    spec: &Value,
    exit: ExitCondition,
    apparatus: &mut dyn Apparatus,
    clock: &mut dyn Clock,
    setup: &TrialSetup,
    options: &RunOptions,
    out: W,
) -> Result<(), SessionError> {
    let plan = Plan::new(spec, exit, options)?;
    if !(setup.poll_interval.is_finite() && setup.poll_interval > 0.0) {
        return Err(SessionError::Config(format!(
            "the poll interval must be finite and above 0, got {}",
            setup.poll_interval
        )));
    }
    let wiring = Wiring::new(&plan.procedure, setup, apparatus.info())?;
    apparatus.open(clock).map_err(port)?;

    let start = clock.now();
    let mut meta = SessionMeta::new(
        options.session_name.as_str(),
        setup.clock_type.as_str(),
        start,
    );
    meta.metadata = options.meta.clone();
    meta.metadata.extend(wiring.table(apparatus.info()));
    let stage = Operated {
        apparatus: &mut *apparatus,
        wiring,
        access: options.reinforcer_duration,
        now: start,
        on: Vec::new(),
    };
    let result = Trials::new(plan, meta, stage, out).and_then(|mut trials| {
        let result = run(&mut trials, clock, start, setup, options);
        let off = trials.stage.all_off();
        result.and(off)
    });
    apparatus.close();
    result
}

fn run<W: Write>(
    trials: &mut Trials<W, Operated>,
    clock: &mut dyn Clock,
    start: f64,
    setup: &TrialSetup,
    options: &RunOptions,
) -> Result<(), SessionError> {
    let mut now = start;
    // When the reinforcer being delivered ends.
    let mut access_end = None;
    let mut events = Vec::new();
    trials.stage.poll(now, &mut events)?;
    for event in events.drain(..) {
        // It was made before the session, and is discarded as by `open`.
        response(event)?;
    }
    trials.start(now)?;
    loop {
        if trials.is_finished() || options.max_duration.is_some_and(|max| now - start >= max) {
            return Ok(());
        }
        if !trials.is_reinforcing() && trials.all_ended() {
            return trials.finish(now);
        }
        let due = match access_end {
            Some(end) => end,
            None if trials.is_reinforcing() => {
                *access_end.insert(now + options.reinforcer_duration)
            }
            None => trials.phase_end.min(trials.limit),
        };
        // What is due ends the wait, so that it is late by the clock only.
        let left = due - now;
        clock.wait(if left > 0.0 {
            left.min(setup.poll_interval)
        } else {
            setup.poll_interval
        });
        let mut last = now;
        now = clock.now();
        trials.stage.poll(now, &mut events)?;
        let was_reinforcing = trials.is_reinforcing();
        for event in events.drain(..) {
            let response = response(event)?;
            if !trials.is_finished() {
                // It was made before it was read, so not in the phase that
                // begins now.
                last = trials.within_phase(last, now);
                let operandum = trials.stage.wiring.inputs[response.input];
                trials.respond(operandum, last, response.device_time)?;
            }
        }
        if !was_reinforcing {
            if !trials.is_reinforcing() {
                trials.tick(now)?;
            }
        } else if now >= due {
            access_end = None;
            trials.end_reinforcement(now)?;
        }
    }
}

fn port(error: PortError) -> SessionError {
    SessionError::Apparatus(error.to_string())
}

/// The response in `event`, or an error: nothing else can be recorded here.
fn response(event: ApparatusEvent) -> Result<ResponseSample, SessionError> {
    let what = match event {
        ApparatusEvent::Response(response) => return Ok(response),
        ApparatusEvent::LinkDown { cause, .. } => format!("the link failed: {cause}"),
        ApparatusEvent::LinkUp { .. } => "the link works again after a failure".to_string(),
        ApparatusEvent::SyncPulse { .. } => "a sync pulse, which was not asked for".to_string(),
        ApparatusEvent::Fault { code, message } => format!("{code}: {message}"),
        other => format!("{other:?}, which only an apparatus that decides sends"),
    };
    Err(SessionError::Apparatus(format!(
        "the session cannot go on after this from the apparatus: {what}"
    )))
}

/// A stimulus and its place.
type Shown = (String, Option<String>);

/// A [`TrialSetup`] with the positions that the apparatus knows.
struct Wiring {
    /// What each input is.
    inputs: Vec<Operandum>,
    /// What each output shows, where it shows something.
    outputs: Vec<Option<Shown>>,
    reinforcer: usize,
    /// How many comparisons there are.
    comparisons: usize,
}

impl Wiring {
    fn new(
        procedure: &Procedure,
        setup: &TrialSetup,
        info: &ApparatusInfo,
    ) -> Result<Self, SessionError> {
        let wiring = Wiring {
            inputs: inputs(procedure, setup, info).map_err(SessionError::Config)?,
            outputs: outputs(procedure, setup, info).map_err(SessionError::Config)?,
            reinforcer: position(&info.outputs, &setup.reinforcer, "output")
                .map_err(SessionError::Config)?,
            comparisons: procedure.comparisons.unwrap_or(0),
        };
        if wiring.outputs[wiring.reinforcer].is_some() {
            return Err(SessionError::Config(format!(
                "the output {:?} cannot be both a stimulus and the reinforcer",
                setup.reinforcer
            )));
        }
        // They are keys of the header, and a log with another character in a key
        // cannot be read.
        let in_a_key = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '-');
        for name in info.inputs.iter().chain(&info.outputs) {
            if name.is_empty() || !name.chars().all(in_a_key) {
                return Err(SessionError::Config(format!(
                    "the name {name:?} of an input or output cannot be written in the log: \
                     use letters, digits, `_`, `.` and `-`"
                )));
            }
        }
        Ok(wiring)
    }

    /// The tables for the header.
    fn table(&self, info: &ApparatusInfo) -> Vec<(String, LogValue)> {
        let mut table = Vec::new();
        for (name, operandum) in info.inputs.iter().zip(&self.inputs) {
            table.push((format!("input.{name}"), LogValue::Str(operandum.name())));
        }
        for (i, (name, shown)) in info.outputs.iter().zip(&self.outputs).enumerate() {
            let what = match shown {
                Some((place, stimulus)) => shown_name(place, stimulus.as_deref()),
                None if i == self.reinforcer => "reinforcer".to_string(),
                None => continue,
            };
            table.push((format!("output.{name}"), LogValue::Str(what)));
        }
        table
    }
}

fn shown_name(place: &str, stimulus: Option<&str>) -> String {
    match stimulus {
        Some(stimulus) => format!("{place} {stimulus}"),
        None => place.to_string(),
    }
}

fn position(names: &[String], name: &str, kind: &str) -> Result<usize, String> {
    names
        .iter()
        .position(|n| n == name)
        .ok_or_else(|| format!("the apparatus has no {kind} {name:?}; it has {names:?}"))
}

fn inputs(
    procedure: &Procedure,
    setup: &TrialSetup,
    info: &ApparatusInfo,
) -> Result<Vec<Operandum>, String> {
    let needed: Vec<_> = match procedure.comparisons {
        Some(n) => (0..n).map(Operandum::Comparison).collect(),
        None => vec![Operandum::Main],
    };
    let Some(table) = &setup.inputs else {
        if procedure.is_observing() {
            return Err(
                "the schedule waits for a response to the sample: say which input is which".into(),
            );
        }
        if info.inputs.len() != needed.len() {
            return Err(format!(
                "the apparatus has {} inputs and the trials have {} operanda: say which input is \
                 which",
                info.inputs.len(),
                needed.len()
            ));
        }
        return Ok(needed);
    };
    let mut known = needed.clone();
    if procedure.comparisons.is_some() {
        known.push(Operandum::Sample);
    }
    let mut inputs = vec![None; info.inputs.len()];
    for (input, place) in table {
        let i = position(&info.inputs, input, "input")?;
        let Some(operandum) = known.iter().copied().find(|o| o.name() == *place) else {
            return Err(format!("the trials have no operandum {place:?}"));
        };
        if inputs[i].is_some() || inputs.contains(&Some(operandum)) {
            return Err(format!(
                "the input {input:?} or the operandum {place:?} is in the table twice"
            ));
        }
        inputs[i] = Some(operandum);
    }
    let used = if procedure.is_observing() {
        &known
    } else {
        &needed
    };
    if let Some(missing) = used.iter().find(|o| !inputs.contains(&Some(**o))) {
        return Err(format!("no input is {:?}", missing.name()));
    }
    let named = info.inputs.iter().zip(inputs);
    named
        .map(|(name, operandum)| operandum.ok_or_else(|| format!("nothing says what {name:?} is")))
        .collect()
}

fn outputs(
    procedure: &Procedure,
    setup: &TrialSetup,
    info: &ApparatusInfo,
) -> Result<Vec<Option<Shown>>, String> {
    let places: Vec<_> = match procedure.comparisons {
        Some(n) => std::iter::once("sample".to_string())
            .chain((0..n).map(|i| Operandum::Comparison(i).name()))
            .collect(),
        None => vec!["go".to_string(), "nogo".to_string()],
    };
    let mut outputs = vec![None; info.outputs.len()];
    for StimulusOutput {
        place,
        stimulus,
        output,
    } in &setup.stimuli
    {
        let i = position(&info.outputs, output, "output")?;
        if !places.contains(place) {
            return Err(format!("the trials show nothing at {place:?}"));
        }
        let shown = Some((place.clone(), stimulus.clone()));
        if outputs[i].is_some() || outputs.contains(&shown) {
            return Err(format!(
                "the output {output:?} or the stimulus {:?} is in the table twice",
                shown_name(place, stimulus.as_deref())
            ));
        }
        outputs[i] = shown;
    }
    for shown in can_show(procedure, &places) {
        if !outputs.contains(&Some(shown.clone())) {
            return Err(format!(
                "no output shows {:?}",
                shown_name(&shown.0, shown.1.as_deref())
            ));
        }
    }
    Ok(outputs)
}

/// What the schedule can show: each place, with each stimulus that the trial
/// types can bring there.
fn can_show(procedure: &Procedure, places: &[String]) -> Vec<Shown> {
    let mut shown = Vec::new();
    for trial_type in procedure.trial_types() {
        let name = |stimulus: &Value| stimulus.as_str().map(str::to_string);
        shown.push((places[0].clone(), name(&trial_type["sample"])));
        let comparisons = trial_type["comparisons"].as_array().into_iter().flatten();
        for (i, stimulus) in comparisons.enumerate() {
            for (j, place) in places[1..].iter().enumerate() {
                if i == j || procedure.shuffles_positions() {
                    shown.push((place.clone(), name(stimulus)));
                }
            }
        }
    }
    if shown.is_empty() {
        shown = places.iter().map(|place| (place.clone(), None)).collect();
    }
    shown
}

/// The apparatus in a session.
struct Operated<'a> {
    apparatus: &'a mut dyn Apparatus,
    wiring: Wiring,
    /// How long a reinforcer lasts.
    access: f64,
    /// When it was last polled, which is the time of a command.
    now: f64,
    /// The outputs that are on, each with the stimulus of the log it belongs to.
    on: Vec<(String, usize)>,
}

impl Operated<'_> {
    fn poll(&mut self, now: f64, events: &mut Vec<ApparatusEvent>) -> Result<(), SessionError> {
        self.now = now;
        self.apparatus.poll(now, events).map_err(port)
    }

    fn set(&mut self, output: usize, command: OutputCommand) -> Result<(), SessionError> {
        self.apparatus
            .set_output(self.now, output, command)
            .map_err(port)
    }

    /// Switch off what is on. All outputs are tried; the first error is returned.
    fn all_off(&mut self) -> Result<(), SessionError> {
        let mut result = Ok(());
        for (_, output) in std::mem::take(&mut self.on) {
            result = result.and(self.set(output, OutputCommand::Off));
        }
        result
    }
}

impl Stage for Operated<'_> {
    fn stimulus(&mut self, stimulus: &str, on: bool, trial: &Trial) -> Result<(), SessionError> {
        if !on {
            while let Some(i) = self.on.iter().position(|(name, _)| name == stimulus) {
                self.set(self.on[i].1, OutputCommand::Off)?;
                self.on.remove(i);
            }
            return Ok(());
        }
        let shown: Vec<_> = match stimulus {
            "comparisons" => (0..self.wiring.comparisons)
                .map(|i| {
                    let name = trial.comparisons.get(i).cloned();
                    (Operandum::Comparison(i).name(), name)
                })
                .collect(),
            "sample" => vec![(stimulus.to_string(), trial.sample.clone())],
            _ => vec![(stimulus.to_string(), None)],
        };
        for shown in shown {
            let outputs = &self.wiring.outputs;
            let Some(output) = outputs.iter().position(|o| o.as_ref() == Some(&shown)) else {
                return Err(SessionError::State(format!(
                    "no output shows {:?}",
                    shown_name(&shown.0, shown.1.as_deref())
                )));
            };
            self.set(output, OutputCommand::On)?;
            self.on.push((stimulus.to_string(), output));
        }
        Ok(())
    }

    fn reinforcer(&mut self) -> Result<(), SessionError> {
        let pulse = OutputCommand::Pulse {
            seconds: self.access,
        };
        self.set(self.wiring.reinforcer, pulse)
    }
}
