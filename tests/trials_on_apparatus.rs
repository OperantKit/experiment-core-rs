//! Sessions of trials on an apparatus whose responses come from a script.
#![cfg(feature = "dsl")]

use experiment_core::{
    run_trials_on, spec_from_program, ExitCondition, RunOptions, SessionError, StimulusOutput,
    TrialSetup,
};
use experiment_io::{
    Apparatus, ApparatusEvent, ApparatusInfo, Clock, ManualClock, Operation, OutputCommand,
    PortError, ResponseSample, ScriptedApparatus,
};
use serde_json::{json, Value};
use session_recorder::{read_str, OnUnknown, Value as Meta};
use std::collections::VecDeque;
use ExitCondition::{ReinforcementCount, TimeLimit, TrialCount};

/// The sessions of a virtual subject in `tests/fixtures/okl/trials`, with what their
/// logs do not say.
fn references() -> Vec<Reference> {
    let types = json!([
        {"sample": "red", "correct": "red", "comparisons": ["red", "green"]},
        {"sample": "green", "correct": "green", "comparisons": ["red", "green"]},
    ]);
    let matching = |params: Value| Some(json!({"type": "MatchingToSample", "params": params}));
    let delayed = matching(
        json!({"n_comparisons": 2, "sample_duration": 2.0, "retention_interval": 3.0,
        "choice_timeout": 5.0, "iti": 6.0, "trial_types": types, "seed": 3}),
    );
    let unlimited = matching(json!({"n_comparisons": 3, "sample_duration": 1.5,
        "unlimited_choice": true, "iti": 4.0, "seed": 4}));
    let retention = matching(json!({"n_comparisons": 2, "retention_interval": 2.5,
        "choice_timeout": 5.0, "iti": 4.0, "seed": 5}));
    [
        ("mts", None, TrialCount(12)),
        ("mts_correct", None, ReinforcementCount(4)),
        ("mts_wrong", None, TrialCount(8)),
        ("mts_choice", None, TimeLimit(60.0)),
        ("mts_correction", None, TrialCount(15)),
        ("mts_outcomes", None, TrialCount(10)),
        ("mts_cut", None, ReinforcementCount(50)),
        ("gonogo", None, TrialCount(12)),
        ("gonogo_correct", None, ReinforcementCount(4)),
        ("gonogo_wrong", None, TimeLimit(60.0)),
        ("trials_delayed", delayed, TrialCount(10)),
        ("trials_unlimited", unlimited, TimeLimit(120.0)),
        ("trials_retention", retention, ReinforcementCount(4)),
    ]
    .into_iter()
    .map(|(name, spec, exit)| Reference::read(name, spec, exit))
    .collect()
}

struct Reference {
    name: &'static str,
    spec: Value,
    exit: ExitCondition,
    options: RunOptions,
    rows: Vec<String>,
}

impl Reference {
    /// Without `spec` the log has the program.
    fn read(name: &'static str, spec: Option<Value>, exit: ExitCondition) -> Self {
        let path = format!(
            "{}/tests/fixtures/okl/trials/{name}.txt",
            env!("CARGO_MANIFEST_DIR")
        );
        let log = std::fs::read_to_string(path).unwrap();
        let meta = read_str(&log, OnUnknown::Error).unwrap().meta.metadata;
        let spec = spec.unwrap_or_else(|| {
            let dsl = meta.iter().find(|(key, _)| key == "dsl");
            let Some((_, Meta::Str(program))) = dsl else {
                panic!("{name} has no program");
            };
            spec_from_program(program, None).unwrap().0
        });
        let options = RunOptions {
            reinforcer_duration: if name == "mts_outcomes" { 5.0 } else { 0.5 },
            max_duration: (name == "mts_cut").then_some(40.0),
            ..RunOptions::default()
        };
        Reference {
            name,
            spec,
            exit,
            options,
            rows: rows(&log),
        }
    }

    /// An apparatus on which the responses of the log happen again.
    fn apparatus(&self) -> ScriptedApparatus {
        let keys = self.spec["params"]["n_comparisons"].as_u64().unwrap_or(1);
        let script = self.rows.iter().filter_map(|row| {
            let columns: Vec<_> = row.split('\t').collect();
            let time = columns[0].parse().unwrap();
            let key = columns.get(3).and_then(|n| n.parse().ok()).unwrap_or(0);
            (columns[1] == "response").then(|| (time, press(key)))
        });
        let info = ApparatusInfo {
            inputs: (0..keys).map(|i| format!("key{i}")).collect(),
            outputs: self.setup().1,
        };
        ScriptedApparatus::new(info, script.collect())
    }

    /// An output for each stimulus at each place, and the names of all outputs.
    fn setup(&self) -> (TrialSetup, Vec<String>) {
        let params = &self.spec["params"];
        let mut shown = vec![];
        if let Some(n) = params["n_comparisons"].as_u64() {
            let places = std::iter::once("sample".to_string());
            for place in places.chain((0..n).map(|i| format!("choice_{i}"))) {
                if params.get("trial_types").is_some() {
                    shown.push((place.clone(), Some("red")));
                    shown.push((place, Some("green")));
                } else {
                    shown.push((place, None));
                }
            }
        } else {
            shown.push(("go".to_string(), None));
            shown.push(("nogo".to_string(), None));
        }
        let stimuli: Vec<_> = shown
            .into_iter()
            .map(|(place, stimulus)| StimulusOutput {
                output: format!("{place}_{}", stimulus.unwrap_or("light")),
                stimulus: stimulus.map(str::to_string),
                place,
            })
            .collect();
        let mut outputs: Vec<_> = stimuli.iter().map(|s| s.output.clone()).collect();
        outputs.push("feeder".to_string());
        (setup(stimuli), outputs)
    }
}

fn setup(stimuli: Vec<StimulusOutput>) -> TrialSetup {
    TrialSetup {
        inputs: None,
        stimuli,
        reinforcer: "feeder".to_string(),
        clock_type: "ManualClock".to_string(),
        poll_interval: 0.25,
    }
}

fn press(input: usize) -> ApparatusEvent {
    ApparatusEvent::Response(ResponseSample {
        input,
        device_time: None,
        seq: None,
    })
}

fn rows(log: &str) -> Vec<String> {
    let body = log.split_once("# ---\n").unwrap().1;
    body.lines().map(str::to_string).collect()
}

/// Time of a row, and the rest of it.
fn split(row: &str) -> (f64, &str) {
    let (time, rest) = row.split_once('\t').unwrap();
    (time.parse().unwrap(), rest)
}

/// A clock whose wait is over when a response arrives.
struct WokenClock {
    clock: ManualClock,
    arrivals: VecDeque<f64>,
}

impl Clock for WokenClock {
    fn now(&mut self) -> f64 {
        self.clock.now()
    }

    fn wait(&mut self, seconds: f64) {
        let before = self.clock.now();
        self.clock.wait(seconds);
        while self.arrivals.front().is_some_and(|at| *at <= before) {
            self.arrivals.pop_front();
        }
        if let Some(at) = self.arrivals.front().filter(|at| **at <= self.clock.0) {
            self.clock.0 = *at;
        }
    }
}

/// With the times of the responses known exactly, the log of the apparatus is
/// that of the virtual subject.
#[test]
fn the_responses_of_a_log_give_that_log_again() {
    for reference in references() {
        let (mut setup, _) = reference.setup();
        // No wait ends before something happens.
        setup.poll_interval = 1e9;
        let times = reference.rows.iter().map(|row| split(row));
        let mut clock = WokenClock {
            clock: ManualClock(0.0),
            arrivals: times
                .filter(|(_, rest)| rest.starts_with("response\t"))
                .map(|(time, _)| time)
                .collect(),
        };
        let mut log = Vec::new();
        run_trials_on(
            &reference.spec,
            reference.exit,
            &mut reference.apparatus(),
            &mut clock,
            &setup,
            &reference.options,
            &mut log,
        )
        .unwrap();
        let got = rows(&String::from_utf8(log).unwrap());
        assert_eq!(got, reference.rows, "{}", reference.name);
    }
}

/// A host that looks at the apparatus at intervals reads a response late by less
/// than one of them. Everything else is the same.
#[test]
fn a_polled_apparatus_gives_the_same_trials_late_by_less_than_an_interval() {
    const INTERVAL: f64 = 1.0 / 1024.0;
    for reference in references() {
        if reference.options.max_duration.is_some() {
            // The ceiling stops a host that looks often sooner than one that
            // goes from event to event.
            continue;
        }
        let (mut setup, _) = reference.setup();
        setup.poll_interval = INTERVAL;
        let mut log = Vec::new();
        run_trials_on(
            &reference.spec,
            reference.exit,
            &mut reference.apparatus(),
            &mut ManualClock(0.0),
            &setup,
            &reference.options,
            &mut log,
        )
        .unwrap();
        let got = rows(&String::from_utf8(log).unwrap());
        assert_eq!(got.len(), reference.rows.len(), "{}", reference.name);
        for (got, want) in got.iter().zip(&reference.rows) {
            let ((t, got), (u, want)) = (split(got), split(want));
            assert_eq!(got, want, "{}", reference.name);
            assert!(
                (-1e-9..INTERVAL).contains(&(t - u)),
                "{}: {t} {u}",
                reference.name
            );
        }
    }
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

fn stimulus(place: &str, stimulus: Option<&str>, output: &str) -> StimulusOutput {
    StimulusOutput {
        place: place.to_string(),
        stimulus: stimulus.map(str::to_string),
        output: output.to_string(),
    }
}

/// A sample key between two comparison keys, each of which can be red or green.
fn three_keys() -> (ApparatusInfo, TrialSetup) {
    let info = ApparatusInfo {
        inputs: names(&["left", "center", "right"]),
        outputs: names(&[
            "left_red",
            "left_green",
            "center_red",
            "center_green",
            "right_red",
            "right_green",
            "feeder",
        ]),
    };
    let keys = [
        ("choice_0", "left"),
        ("sample", "center"),
        ("choice_1", "right"),
    ];
    let mut setup = setup(
        keys.iter()
            .flat_map(|(place, key)| {
                ["red", "green"]
                    .map(|color| stimulus(place, Some(color), &format!("{key}_{color}")))
            })
            .collect(),
    );
    setup.inputs = Some(
        keys.map(|(place, key)| (key.to_string(), place.to_string()))
            .into(),
    );
    (info, setup)
}

/// Go/NoGo with a tone and a noise.
fn one_lever() -> (ApparatusInfo, TrialSetup) {
    let info = ApparatusInfo {
        inputs: names(&["lever"]),
        outputs: names(&["tone", "noise", "feeder"]),
    };
    let stimuli = vec![
        stimulus("go", None, "tone"),
        stimulus("nogo", None, "noise"),
    ];
    (info, setup(stimuli))
}

/// The correct comparison is red, on `choice_1`.
fn red_on_the_right() -> Value {
    json!({"n_comparisons": 2, "iti": 2.0, "seed": 1, "shuffle_positions": false,
        "trial_types": [{"sample": "red", "correct": "red", "comparisons": ["green", "red"]}]})
}

fn matching(params: Value) -> Value {
    json!({"type": "MatchingToSample", "params": params})
}

struct Run {
    result: Result<(), SessionError>,
    log: String,
    /// `TIME NAME on`, `off` or `pulse SECONDS`.
    commands: Vec<String>,
}

fn run(
    spec: &Value,
    exit: ExitCondition,
    info: ApparatusInfo,
    script: Vec<(f64, ApparatusEvent)>,
    setup: &TrialSetup,
) -> Run {
    let outputs = info.outputs.clone();
    let mut apparatus = ScriptedApparatus::new(info, script);
    let mut log = Vec::new();
    let result = run_trials_on(
        spec,
        exit,
        &mut apparatus,
        &mut ManualClock(0.0),
        setup,
        &RunOptions::default(),
        &mut log,
    );
    let commands = apparatus.commands().iter().map(|c| {
        let command = match c.command {
            OutputCommand::On => "on".to_string(),
            OutputCommand::Off => "off".to_string(),
            OutputCommand::Pulse { seconds } => format!("pulse {seconds}"),
        };
        format!("{} {} {command}", c.time, outputs[c.output])
    });
    Run {
        result,
        commands: commands.collect(),
        log: String::from_utf8(log).unwrap(),
    }
}

#[test]
fn each_stimulus_goes_to_the_output_of_its_place() {
    let (info, setup) = three_keys();
    let mut params = red_on_the_right();
    params["sample_duration"] = json!(1.0);
    params["retention_interval"] = json!(0.5);
    let script = vec![(2.0, press(2)), (6.0, press(0))];
    let run = run(&matching(params), TrialCount(2), info, script, &setup);
    run.result.unwrap();
    assert_eq!(
        run.commands,
        [
            "0 center_red on",
            "1 center_red off",
            "1.5 left_green on",
            "1.5 right_red on",
            "2 left_green off",
            "2 right_red off",
            "2 feeder pulse 0.5",
            "4 center_red on",
            "5 center_red off",
            "5.5 left_green on",
            "5.5 right_red on",
            "6 left_green off",
            "6 right_red off",
        ]
    );
    let ends: Vec<_> = run
        .log
        .lines()
        .filter(|l| l.contains("\ttrial_end\t"))
        .collect();
    assert_eq!(
        ends,
        [
            "2.0\ttrial_end\t1\ttrue\tcorrect\tchoice_1",
            "6.0\ttrial_end\t2\tfalse\tincorrect\tchoice_0"
        ]
    );
}

/// The header says which input and output was what, and the roles come in the
/// order of the inputs if no table is given.
#[test]
fn the_header_has_the_tables() {
    let (info, setup) = three_keys();
    let spec = matching(red_on_the_right());
    let log = run(&spec, TrialCount(1), info, vec![(1.0, press(0))], &setup).log;
    let meta = read_str(&log, OnUnknown::Error).unwrap().meta;
    assert_eq!(meta.clock_type, "ManualClock");
    let text = |key: &str, value: &str| (key.to_string(), Meta::Str(value.to_string()));
    assert_eq!(
        meta.metadata,
        [
            text("input.left", "choice_0"),
            text("input.center", "sample"),
            text("input.right", "choice_1"),
            text("output.left_red", "choice_0 red"),
            text("output.left_green", "choice_0 green"),
            text("output.center_red", "sample red"),
            text("output.center_green", "sample green"),
            text("output.right_red", "choice_1 red"),
            text("output.right_green", "choice_1 green"),
            text("output.feeder", "reinforcer"),
        ]
    );

    let spec = json!({"type": "GoNoGo", "params": {"seed": 1}});
    let (info, setup) = one_lever();
    let log = run(&spec, TrialCount(1), info, vec![], &setup).log;
    assert_eq!(
        read_str(&log, OnUnknown::Error).unwrap().meta.metadata,
        [
            text("input.lever", "main"),
            text("output.tone", "go"),
            text("output.noise", "nogo"),
            text("output.feeder", "reinforcer"),
        ]
    );
}

/// The sample stays on until the choice. Its responses have no operandum in the
/// log, and a second one does nothing.
#[test]
fn a_response_to_the_sample_presents_the_comparisons() {
    let (info, setup) = three_keys();
    let mut params = red_on_the_right();
    params["observing_response"] = json!(true);
    params["ignore_noncomparison_responses"] = json!(true);
    let spec = matching(params);
    let script = vec![
        (0.5, press(2)), // dark
        (1.0, press(1)),
        (1.5, press(1)),
        (2.0, press(2)),
    ];
    let run_with =
        |setup: &TrialSetup| run(&spec, TrialCount(1), info.clone(), script.clone(), setup);
    let run = run_with(&setup);
    run.result.unwrap();
    assert_eq!(
        rows(&run.log)[1..12],
        [
            "0.0\ttrial_start\t1\tchoice_1",
            "0.0\tstimulus_on\tsample",
            "0.5\tresponse\t1\t1\t-",
            "1.0\tresponse\t2\t-\t-",
            "1.0\tstimulus_on\tcomparisons",
            "1.5\tresponse\t3\t-\t-",
            "2.0\tresponse\t4\t1\t-",
            "2.0\tstimulus_off\tsample",
            "2.0\tstimulus_off\tcomparisons",
            "2.0\ttrial_end\t1\ttrue\tcorrect\tchoice_1",
            "2.0\treinforcer_start\t1\t1.0\t-",
        ]
    );

    // The order of the inputs does not say which one the sample is.
    let run = run_with(&TrialSetup {
        inputs: None,
        ..setup
    });
    assert!(run.result.unwrap_err().to_string().contains("sample"));
    assert_eq!((run.log.as_str(), run.commands.len()), ("", 0));
}

/// A choice can run out of time, which the virtual subject never lets happen.
#[test]
fn a_choice_without_a_response_is_an_error() {
    let (info, setup) = three_keys();
    let mut params = red_on_the_right();
    params["choice_timeout"] = json!(3.0);
    // The second response comes after the trial, with its device time.
    let late = ApparatusEvent::Response(ResponseSample {
        input: 2,
        device_time: Some(70.5),
        seq: Some(9),
    });
    let spec = matching(params);
    let run = run(&spec, TrialCount(2), info, vec![(4.0, late)], &setup);
    run.result.unwrap();
    let rows = rows(&run.log);
    // The choice includes its last instant, so it ends at the next look.
    assert!(rows.contains(&"3.25\ttrial_end\t1\tfalse\tincorrect\t-".to_string()));
    assert!(rows.contains(&"4.0\tresponse\t1\t1\t70.5".to_string()));
    assert!(rows.contains(&"5.0\ttrial_start\t2\tchoice_1".to_string()));
}

/// Responses during a reinforcer and the ITI are in the log and do nothing.
#[test]
fn responses_between_trials_are_recorded() {
    let (info, setup) = three_keys();
    let script = vec![
        (1.0, press(2)),
        (1.25, press(0)),
        (1.5, press(0)),
        (2.0, press(2)),
        (3.5, press(2)),
    ];
    let spec = matching(red_on_the_right());
    let run = run(&spec, TrialCount(2), info, script, &setup);
    run.result.unwrap();
    let count = |kind: &str| run.log.matches(kind).count();
    assert_eq!(count("\tresponse\t"), 5);
    assert_eq!(count("\ttrue\tcorrect\tchoice_1"), 2);
    assert_eq!(count("\treinforcer_start\t"), 2);
}

/// A response was made before the time at which it is read. One that is read as
/// a phase ends belongs to that phase, and not to what comes on then.
#[test]
fn a_response_read_at_the_end_of_a_phase_was_made_in_it() {
    let (info, setup) = three_keys();
    // The ITI ends at 3.
    let script = vec![(1.0, press(2)), (2.9, press(0)), (3.9, press(2))];
    let spec = matching(red_on_the_right());
    let run = run(&spec, TrialCount(2), info, script, &setup);
    run.result.unwrap();
    let rows = rows(&run.log);
    let (time, rest) = split(rows.iter().find(|r| r.contains("\tresponse\t2\t")).unwrap());
    assert!(
        (2.9..3.0).contains(&time) && rest == "response\t2\t0\t-",
        "{time}"
    );
    assert!(rows.contains(&"3.0\ttrial_start\t2\tchoice_1".to_string()));
    assert!(rows.contains(&"4.0\ttrial_end\t2\ttrue\tcorrect\tchoice_1".to_string()));

    // The window of each trial ends at 5 from its start.
    let (info, setup) = one_lever();
    let spec = json!({"type": "GoNoGo", "params": {"seed": 1}});
    let run = self::run(&spec, TrialCount(1), info, vec![(4.9, press(0))], &setup);
    run.result.unwrap();
    assert!(
        run.log.contains("\tcorrect\t-\n") || run.log.contains("\tfalse_alarm\t-\n"),
        "{}",
        run.log
    );
}

/// The schedule does not see a response made during the reinforcer.
#[test]
fn a_response_read_at_the_end_of_a_reinforcer_was_made_during_it() {
    let (info, setup) = three_keys();
    let script = vec![(1.0, press(2)), (1.4, press(0))];
    let spec = matching(red_on_the_right());
    let run = run(&spec, TimeLimit(2.0), info, script, &setup);
    run.result.unwrap();
    let rows = rows(&run.log);
    let end = rows.iter().position(|r| r.contains("\treinforcer_end\t"));
    assert_eq!(rows[end.unwrap() - 1], "1.5\tresponse\t2\t0\t-");
}

/// What is on when the session ends goes off, which is not in the log.
#[test]
fn the_outputs_are_off_after_the_session() {
    let (info, setup) = three_keys();
    let spec = matching(red_on_the_right());
    let run = run(&spec, TimeLimit(1.0), info, vec![], &setup);
    run.result.unwrap();
    assert!(!run.log.contains("stimulus_off\t"));
    assert_eq!(
        run.commands,
        [
            "0 center_red on",
            "0 left_green on",
            "0 right_red on",
            "1 center_red off",
            "1 left_green off",
            "1 right_red off",
        ]
    );
}

/// Nothing of the link is passed over: the session ends with an error, and what
/// happened before is in the log.
#[test]
fn a_session_stops_at_what_it_cannot_record() {
    let down = |operation| ApparatusEvent::LinkDown {
        inputs: vec![0, 1, 2],
        outputs: (0..7).collect(),
        operation,
        cause: "unplugged".into(),
    };
    let fault = ApparatusEvent::Fault {
        code: "jam".into(),
        message: "the feeder is stuck".into(),
    };
    let up = ApparatusEvent::LinkUp {
        inputs: vec![0],
        outputs: vec![0],
    };
    let pulse = ApparatusEvent::SyncPulse {
        id: 1,
        device_time: 3.0,
        seq: None,
    };
    for (event, message) in [
        (down(Operation::Read), "unplugged"),
        // Seen by the first command after it.
        (down(Operation::Write), "unplugged"),
        (up, "link"),
        (fault, "the feeder is stuck"),
        (pulse, "sync pulse"),
    ] {
        let (info, setup) = three_keys();
        let script = vec![(1.0, press(0)), (3.5, event), (3.5, press(2))];
        let spec = matching(red_on_the_right());
        let run = run(&spec, TrialCount(2), info, script, &setup);
        let error = run.result.unwrap_err();
        assert!(matches!(error, SessionError::Apparatus(_)), "{error:?}");
        assert!(error.to_string().contains(message), "{error}");
        assert!(run.log.contains("\ttrial_end\t1\t"), "{error}");
        assert!(!run.log.contains("\ttrial_end\t2\t"), "{error}");
        assert!(!run.log.contains("FINISHED"), "{error}");
    }
}

/// An apparatus that counts how often it was opened and closed, and can refuse.
struct Counting {
    apparatus: ScriptedApparatus,
    opened: u32,
    closed: u32,
    refuses: bool,
}

impl Apparatus for Counting {
    fn info(&self) -> &ApparatusInfo {
        self.apparatus.info()
    }

    fn open(&mut self, clock: &mut dyn Clock) -> Result<(), PortError> {
        self.opened += 1;
        if self.refuses {
            return Err(PortError::NoReply { to: "open" });
        }
        self.apparatus.open(clock)
    }

    fn poll(&mut self, now: f64, events: &mut Vec<ApparatusEvent>) -> Result<(), PortError> {
        self.apparatus.poll(now, events)
    }

    fn set_output(
        &mut self,
        now: f64,
        output: usize,
        command: OutputCommand,
    ) -> Result<(), PortError> {
        self.apparatus.set_output(now, output, command)
    }

    fn close(&mut self) {
        self.closed += 1;
    }
}

fn count(
    setup: &TrialSetup,
    spec: &Value,
    refuses: bool,
    clock: &mut dyn Clock,
) -> (Counting, Run) {
    let apparatus = ScriptedApparatus::new(three_keys().0, vec![]);
    count_on(apparatus, setup, spec, refuses, clock)
}

fn count_on(
    apparatus: ScriptedApparatus,
    setup: &TrialSetup,
    spec: &Value,
    refuses: bool,
    clock: &mut dyn Clock,
) -> (Counting, Run) {
    let mut apparatus = Counting {
        apparatus,
        opened: 0,
        closed: 0,
        refuses,
    };
    let mut log = Vec::new();
    let options = RunOptions::default();
    let result = run_trials_on(
        spec,
        TrialCount(2),
        &mut apparatus,
        clock,
        setup,
        &options,
        &mut log,
    );
    let run = Run {
        result,
        commands: vec![],
        log: String::from_utf8(log).unwrap(),
    };
    (apparatus, run)
}

#[test]
fn an_apparatus_that_was_opened_is_closed() {
    let setup = three_keys().1;
    let spec = matching(red_on_the_right());
    let (apparatus, run) = count(&setup, &spec, false, &mut ManualClock(0.0));
    run.result.unwrap();
    assert_eq!((apparatus.opened, apparatus.closed), (1, 1));

    let (apparatus, run) = count(&setup, &spec, true, &mut ManualClock(0.0));
    assert!(matches!(run.result, Err(SessionError::Apparatus(_))));
    assert_eq!((apparatus.opened, apparatus.closed), (1, 0));
    assert_eq!(run.log, "");
}

/// What fails here is the link of the keys, so the lights can still be switched.
#[test]
fn after_an_error_the_stimuli_are_off_and_the_apparatus_is_closed() {
    let (info, setup) = three_keys();
    let outputs = info.outputs.clone();
    let script = vec![(1.0, keys_down())];
    let spec = matching(red_on_the_right());
    let apparatus = ScriptedApparatus::new(info, script);
    let (apparatus, run) = count_on(apparatus, &setup, &spec, false, &mut ManualClock(0.0));
    assert!(matches!(run.result, Err(SessionError::Apparatus(_))));
    assert_eq!((apparatus.opened, apparatus.closed), (1, 1));
    let commands: Vec<_> = apparatus
        .apparatus
        .commands()
        .iter()
        .map(|c| (c.time, outputs[c.output].as_str(), c.command))
        .collect();
    use OutputCommand::{Off, On};
    assert_eq!(
        commands,
        [
            (0.0, "center_red", On),
            (0.0, "left_green", On),
            (0.0, "right_red", On),
            (1.0, "center_red", Off),
            (1.0, "left_green", Off),
            (1.0, "right_red", Off),
        ]
    );
}

fn keys_down() -> ApparatusEvent {
    ApparatusEvent::LinkDown {
        inputs: vec![0, 1, 2],
        outputs: vec![],
        operation: Operation::Read,
        cause: "unplugged".into(),
    }
}

/// What is there at the first look happened before the first stimulus.
#[test]
fn the_first_look_comes_before_the_first_trial() {
    let (info, setup) = three_keys();
    let spec = matching(red_on_the_right());
    // The response of before the session is no choice, and is not in the log.
    let script = vec![(0.0, press(0)), (1.0, press(2))];
    let early = run(&spec, TrialCount(1), info.clone(), script, &setup);
    early.result.unwrap();
    let responses: Vec<_> = rows(&early.log)
        .into_iter()
        .filter(|row| row.contains("\tresponse\t"))
        .collect();
    assert_eq!(responses, ["1.0\tresponse\t1\t1\t-"]);

    // A link that is down then stops the session before anything is shown.
    let down = run(&spec, TrialCount(1), info, vec![(0.0, keys_down())], &setup);
    assert!(down.result.unwrap_err().to_string().contains("unplugged"));
    assert_eq!(rows(&down.log), [""; 0]);
    assert_eq!(down.commands, [""; 0]);
}

/// A tone on Go trials and a noise on NoGo trials.
#[test]
fn go_and_nogo_have_their_own_outputs() {
    let (info, setup) = one_lever();
    let spec = json!({"type": "GoNoGo", "params": {"seed": 1, "response_window": 1.0, "iti": 1.0}});
    let run = run(&spec, TrialCount(12), info, vec![], &setup);
    run.result.unwrap();
    let mut want = vec![];
    for row in rows(&run.log) {
        let columns: Vec<_> = row.split('\t').collect();
        if columns[1] == "trial_start" {
            let output = match columns[3] {
                "go" => "tone",
                "nogo" => "noise",
                other => panic!("{other}"),
            };
            let start: f64 = columns[0].parse().unwrap();
            want.push(format!("{start} {output} on"));
            want.push(format!("{} {output} off", start + 1.0));
        }
    }
    assert_eq!(run.commands, want);
    for output in ["tone", "noise"] {
        assert!(run.commands.iter().any(|c| c.contains(output)), "{output}");
    }
}

/// The colors change places from trial to trial, and the lights with them.
#[test]
fn the_lights_follow_the_positions_of_the_comparisons() {
    let (info, setup) = three_keys();
    let colors = ["red", "green"];
    let types = colors.map(|c| json!({"sample": c, "correct": c, "comparisons": colors}));
    let spec = matching(json!({"n_comparisons": 2, "iti": 1.0, "seed": 3,
        "choice_timeout": 1.0, "trial_types": types}));
    let run = run(&spec, TrialCount(16), info, vec![], &setup);
    run.result.unwrap();
    let mut seen = std::collections::BTreeSet::new();
    for row in rows(&run.log) {
        let columns: Vec<_> = row.split('\t').collect();
        if columns[1] != "trial_start" {
            continue;
        }
        let start: f64 = columns[0].parse().unwrap();
        let on = |name: &str| run.commands.contains(&format!("{start} {name} on"));
        let (sample, other) = if on("center_red") {
            ("red", "green")
        } else {
            ("green", "red")
        };
        let (correct, wrong) = match columns[3] {
            "choice_0" => ("left", "right"),
            _ => ("right", "left"),
        };
        for (key, color, lit) in [
            ("center", sample, true),
            ("center", other, false),
            (correct, sample, true),
            (correct, other, false),
            (wrong, other, true),
            (wrong, sample, false),
        ] {
            assert_eq!(on(&format!("{key}_{color}")), lit, "{row}: {key} {color}");
        }
        seen.insert((sample, correct));
    }
    assert_eq!(seen.len(), 4, "{seen:?}");
}

/// The ceiling falls on the start of a trial: what begins there is in the log,
/// and nothing after it, such as a response a moment later.
#[test]
fn a_ceiling_at_the_end_of_a_trial() {
    let (info, setup) = one_lever();
    let mut log = Vec::new();
    run_trials_on(
        &json!({"type": "GoNoGo", "params": {"seed": 1, "response_window": 3.0, "iti": 4.0}}),
        TrialCount(50),
        &mut ScriptedApparatus::new(info, vec![(7.001, press(0))]),
        &mut ManualClock(0.0),
        &setup,
        &RunOptions {
            max_duration: Some(7.0),
            ..RunOptions::default()
        },
        &mut log,
    )
    .unwrap();
    let rows = rows(&String::from_utf8(log).unwrap());
    assert!(
        rows[rows.len() - 2].starts_with("7.0\ttrial_start\t2\t"),
        "{rows:?}"
    );
    assert!(
        rows[rows.len() - 1].starts_with("7.0\tstimulus_on\t"),
        "{rows:?}"
    );
}

/// A host that was away for a whole trial has not presented it.
#[test]
fn a_trial_that_was_passed_over_is_an_error() {
    struct Jumping(ManualClock);
    impl Clock for Jumping {
        fn now(&mut self) -> f64 {
            self.0.now()
        }
        fn wait(&mut self, seconds: f64) {
            let jump = if self.0 .0 < 1.0 { 0.0 } else { 60.0 };
            self.0.wait(seconds + jump);
        }
    }
    let (info, setup) = one_lever();
    let spec = json!({"type": "GoNoGo", "params": {"seed": 1}});
    let error = run_trials_on(
        &spec,
        TrialCount(20),
        &mut ScriptedApparatus::new(info, vec![]),
        &mut Jumping(ManualClock(0.0)),
        &setup,
        &RunOptions::default(),
        Vec::new(),
    )
    .unwrap_err();
    assert!(matches!(error, SessionError::State(_)), "{error:?}");
}

/// The session can begin at any reading of the clock.
#[test]
fn a_clock_that_does_not_start_at_zero() {
    let setup = three_keys().1;
    let spec = matching(red_on_the_right());
    let times = |start: f64| -> Vec<(f64, String)> {
        let (_, run) = count(&setup, &spec, false, &mut ManualClock(start));
        run.result.unwrap();
        let rows = rows(&run.log);
        rows.iter()
            .map(|row| (split(row).0 - start, split(row).1.to_string()))
            .collect()
    };
    assert_eq!(times(4096.0), times(0.0));
}

/// Nothing is written and the apparatus is not opened.
#[test]
fn tables_that_do_not_fit_are_refused() {
    type Change = fn(&mut TrialSetup);
    let cases: [(Change, &str); 14] = [
        (|s| s.inputs = None, "3 inputs"),
        (|s| drop(s.inputs.as_mut().unwrap().remove(0)), "choice_0"),
        (|s| drop(s.inputs.as_mut().unwrap().remove(1)), "center"),
        (
            |s| s.inputs.as_mut().unwrap()[0].0 = "lever".into(),
            "lever",
        ),
        (
            |s| s.inputs.as_mut().unwrap()[0].1 = "choice_2".into(),
            "choice_2",
        ),
        (|s| s.inputs.as_mut().unwrap()[0].1 = "main".into(), "main"),
        (
            |s| s.inputs.as_mut().unwrap()[0].1 = "sample".into(),
            "sample",
        ),
        (|s| drop(s.stimuli.remove(0)), "choice_0 green"),
        (|s| s.stimuli[1].output = "lamp".into(), "lamp"),
        (|s| s.stimuli[0].output = "right_red".into(), "right_red"),
        (
            |s| s.stimuli[0].stimulus = Some("blue".into()),
            "choice_0 green",
        ),
        (
            |s| s.stimuli.push(stimulus("choice_5", None, "left_red")),
            "choice_5",
        ),
        (|s| s.reinforcer = "left_green".into(), "left_green"),
        (|s| s.poll_interval = 0.0, "poll interval"),
    ];
    let spec = matching(red_on_the_right());
    for (i, (change, message)) in cases.into_iter().enumerate() {
        let mut setup = three_keys().1;
        // Only what the trial types show is needed.
        setup.stimuli.retain(|s| {
            let shown = [
                ("sample", "red"),
                ("choice_0", "green"),
                ("choice_1", "red"),
            ];
            shown.contains(&(s.place.as_str(), s.stimulus.as_deref().unwrap()))
        });
        setup.stimuli.sort_by(|a, b| a.place.cmp(&b.place));
        change(&mut setup);
        let (apparatus, run) = count(&setup, &spec, false, &mut ManualClock(0.0));
        let error = run.result.expect_err(message);
        assert!(matches!(error, SessionError::Config(_)), "{i}: {error:?}");
        assert!(error.to_string().contains(message), "{i}: {error}");
        assert_eq!((run.log.as_str(), apparatus.opened), ("", 0), "{message}");
    }
}

/// Where the positions are shuffled, which they are if the spec does not say, each
/// comparison can come on at each place.
#[test]
fn a_shuffled_comparison_needs_an_output_at_each_place() {
    let mut params = red_on_the_right();
    params.as_object_mut().unwrap().remove("shuffle_positions");
    let spec = matching(params);
    let full = three_keys().1;
    let (_, run) = count(&full, &spec, false, &mut ManualClock(0.0));
    run.result.unwrap();
    // The spec lists red second and green first.
    for (place, color) in [("choice_0", "red"), ("choice_1", "green")] {
        let mut setup = full.clone();
        setup
            .stimuli
            .retain(|s| (s.place.as_str(), s.stimulus.as_deref()) != (place, Some(color)));
        assert_eq!(setup.stimuli.len(), 5);
        let (apparatus, run) = count(&setup, &spec, false, &mut ManualClock(0.0));
        let error = run.result.unwrap_err().to_string();
        assert!(error.contains(&format!("{place} {color}")), "{error}");
        assert_eq!((run.log.as_str(), apparatus.opened), ("", 0));
    }
}

/// The names are keys in the header, so they have to be readable there.
#[test]
fn a_name_that_cannot_be_a_key_of_the_header_is_refused() {
    let spec = json!({"type": "GoNoGo", "params": {"seed": 1}});
    for name in [
        "a=b", "a\nb", "a\rb", " a", "a ", "\ta", "", "a b", "a/b", "a:b",
    ] {
        for place in ["input", "stimulus", "reinforcer"] {
            let (mut info, mut setup) = one_lever();
            match place {
                "input" => info.inputs[0] = name.to_string(),
                "stimulus" => {
                    info.outputs[0] = name.to_string();
                    setup.stimuli[0].output = name.to_string();
                }
                _ => {
                    info.outputs[2] = name.to_string();
                    setup.reinforcer = name.to_string();
                }
            }
            let run = run(&spec, TrialCount(1), info, vec![], &setup);
            let error = run.result.expect_err(name);
            assert!(matches!(error, SessionError::Config(_)), "{error:?}");
            assert!(error.to_string().contains(&format!("{name:?}")), "{error}");
            assert_eq!((run.log.as_str(), run.commands.len()), ("", 0));
        }
    }
    // What the header can hold comes back from it.
    let (mut info, setup) = one_lever();
    info.inputs[0] = "レバー_1.left-a".to_string();
    let run = run(&spec, TrialCount(1), info, vec![], &setup);
    run.result.unwrap();
    let meta = read_str(&run.log, OnUnknown::Error).unwrap().meta.metadata;
    assert_eq!(
        meta[0],
        (
            "input.レバー_1.left-a".to_string(),
            Meta::Str("main".to_string())
        )
    );
}
