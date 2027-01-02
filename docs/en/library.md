# As a Rust library

:jp: [日本語版](../ja/library.md)

The crate is named `experiment-core`:

```toml
[dependencies]
experiment-core = { git = "https://github.com/OperantKit/experiment-core-rs" }
serde_json = { version = "1", features = ["preserve_order"] }
```

Run FR 3 for five reinforcers with a subject that responds five times a second
on average:

```rust,no_run
use experiment_core::{run_session, ExitCondition, RunOptions, SubjectConfig};
use serde_json::json;
use std::{fs::File, io::BufWriter};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    run_session(
        &json!({"type": "FR", "params": {"n": 3}}),
        ExitCondition::ReinforcementCount(5),
        &SubjectConfig { rate_hz: 5.0, seed: 1 },
        &RunOptions::default(),
        BufWriter::new(File::create("fr3.txt")?),
    )?;
    Ok(())
}
```

Run several phases into one log, with the stimuli that are on during each:

```rust,no_run
use experiment_core::{run_phases, ExitCondition, Phase, RunOptions, SubjectConfig};
use serde_json::json;
use std::{fs::File, io::BufWriter};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let phases = [
        Phase {
            label: "acquisition".into(),
            context: Some("A".into()),
            stimuli: vec!["houselight".into()],
            spec: json!({"type": "VI", "params": {"mean_interval": 10.0, "seed": 7}}),
            exit: ExitCondition::ReinforcementCount(5),
        },
        Phase {
            label: "extinction".into(),
            context: Some("B".into()),
            stimuli: vec![],
            spec: json!({"type": "EXT", "params": {}}),
            exit: ExitCondition::TimeLimit(60.0),
        },
    ];
    run_phases(
        &phases,
        &SubjectConfig { rate_hz: 1.0, seed: 2 },
        &RunOptions::default(),
        BufWriter::new(File::create("phases.txt")?),
    )?;
    Ok(())
}
```

Run ten trials of matching-to-sample with a subject that is correct on 80 % of
them:

```rust,no_run
use experiment_core::{run_trials, ExitCondition, RunOptions, TrialSubjectConfig};
use serde_json::json;
use std::{fs::File, io::BufWriter};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    run_trials(
        &json!({"type": "MatchingToSample", "params": {
            "n_comparisons": 3, "sample_duration": 2.0, "retention_interval": 1.0,
            "choice_timeout": 5.0, "iti": 5.0, "seed": 1,
        }}),
        ExitCondition::TrialCount(10),
        &TrialSubjectConfig { accuracy: 0.8, rate_hz: 1.0, seed: 1 },
        &RunOptions::default(),
        BufWriter::new(File::create("matching.txt")?),
    )?;
    Ok(())
}
```

To respond from something other than the virtual subject, drive a
`SessionRunner` yourself: `start`, then `handle_response` (or
`handle_response_on`), `handle_tick` and `end_reinforcement`. It hands every
event to any `session_recorder::EventSink`.

A `SessionRunner` can also record responses without a schedule, such as those of
a habituation period, before the session or after it. The person running the
session, or your code, ends such a phase:

```rust
use experiment_core::{ExitCondition, SessionError, SessionRunner};
use serde_json::json;
use session_recorder::{MemorySink, PhaseContext, SessionMeta};

fn main() -> Result<(), SessionError> {
    let mut log = MemorySink::new(Vec::new());
    log.write_header(&SessionMeta::new("day 1", "ManualClock", 0.0))?;
    let fr2 = json!({"type": "FR", "params": {"n": 2}});
    let exit = Some(ExitCondition::ReinforcementCount(1));
    let mut runner = SessionRunner::new(&fr2, exit, log)?;

    runner.begin_phase("habituation", 0.0, &PhaseContext::default())?;
    runner.handle_response(12.5, None)?; // recorded, but no part of FR 2
    runner.end_phase(60.0, "experimenter")?;

    runner.start_as_phase("training", 60.0, &PhaseContext::default())?;
    runner.handle_response(61.0, None)?;
    runner.handle_response(62.0, None)?;
    runner.end_reinforcement(65.0)?;

    let habituation = &runner.phases()[0];
    assert_eq!((habituation.responses, runner.total_responses()), (1, 2));
    let log = runner.into_sink().into_string();
    assert!(log.contains("60.0\tphase_exit\thabituation\texperimenter\n"));
    assert!(log.ends_with("65.0\tphase_exit\ttraining\treinforcers\n"));
    Ok(())
}
```

`session-recorder` is
[session-recorder-rs](https://github.com/OperantKit/session-recorder-rs), at the
commit that this crate's `Cargo.toml` names. A sink of your own takes phases if
it implements `PhaseSink`.

## How a session goes

- The session may start at any clock reading. The log keeps the times passed in,
  and the schedule is stepped with the seconds since `start`, so an FI, VI or RI
  interval is timed from the start of the session, or of the phase.
- The exit condition is checked before the schedule is stepped.
- Under a time limit, a response at or after the limit is not recorded; it ends
  the session at its time. A reinforcer being delivered is not cut short.
- Responses during a reinforcer are recorded but not given to the schedule.
- When a reinforcer ends, the exit condition and the schedule are evaluated at
  once, so another reinforcer can start at that moment.
- With a `SessionRunner`, a response or a tick before `start` is an error, and so
  is a second `start`. A response after the session has finished is neither
  recorded nor counted. Phases without a schedule are the exception.
- A `Concurrent` spec has one operandum per component, numbered from 0 in the
  order the components are written. Any other spec has one operandum.
- A reinforcer of `Concurrent` is recorded with the operandum whose component
  produced it. Time can complete a component after a response on another
  operandum, or before any response.

The virtual subject makes no response during a reinforcer, and `run_virtual`
sends no time ticks. A reinforcer that is due by time alone (FT, VT) therefore
starts at the next response, or when the reinforcer before it ends. This is
what `operantkit-py run` does with its virtual subject.

## Sessions of trials

`run_trials` takes a `MatchingToSample` or `GoNoGo` spec. `run_program` runs the
DSL's `MTS` and `GoNoGo` in the same way.

- The log has `trial_start` with the number of the trial and what is correct on it
  (a comparison such as `choice_1`, `go` or `nogo`), and `trial_end` with whether
  the trial was correct, its outcome and the comparison chosen. The header declares
  these two types. A response to a comparison has the position of the comparison as
  its operandum.
- `stimulus_on` and `stimulus_off` name the stimuli `sample`, `comparisons`, `go` and
  `nogo`. Without a sample period the sample comes on with the comparisons.
- The virtual subject is correct on each trial with the probability `accuracy`,
  independently of the other trials. On an error in matching it chooses one of the
  other comparisons, each equally likely. Its latency is exponential and cut at the
  end of the choice, so no trial is lost to the time limit of the choice.
- `ExitCondition::TrialCount` ends the session with that trial, after its
  reinforcer. The other two conditions work as in any session.
- The ITI runs from the end of the trial, or of the timeout after an error, and
  includes the reinforcer. A reinforcer longer than the ITI is refused.
- A matching-to-sample schedule inside another schedule is refused by `run_program`:
  its choices would not reach the comparisons. So is `MTS` with a `delay`, because the
  expression does not say when the sample goes off.

### On an apparatus

`run_trials_on` runs the same session with the responses of an apparatus and a clock, both
behind the interface of [experiment-io](https://github.com/OperantKit/experiment-io)
(`&mut dyn Apparatus`, `&mut dyn Clock`). Here the apparatus is a script:

```rust
use experiment_core::{run_trials_on, ExitCondition, RunOptions, StimulusOutput, TrialSetup};
use experiment_io::{ApparatusEvent, ApparatusInfo, ManualClock, ResponseSample, ScriptedApparatus};
use serde_json::json;

fn main() -> Result<(), experiment_core::SessionError> {
    let info = ApparatusInfo {
        inputs: vec!["lever".into()],
        outputs: vec!["tone".into(), "noise".into(), "feeder".into()],
    };
    let press = ResponseSample { input: 0, device_time: None, seq: None };
    let mut apparatus = ScriptedApparatus::new(info, vec![(1.5, ApparatusEvent::Response(press))]);

    let shows = |place: &str, output: &str| StimulusOutput {
        place: place.into(),
        stimulus: None,
        output: output.into(),
    };
    let setup = TrialSetup {
        inputs: None, // the one input is the operandum
        stimuli: vec![shows("go", "tone"), shows("nogo", "noise")],
        reinforcer: "feeder".into(),
        clock_type: "ManualClock".into(),
        poll_interval: 0.001,
    };
    let mut log = Vec::new();
    run_trials_on(
        &json!({"type": "GoNoGo", "params": {"response_window": 5.0, "iti": 10.0, "seed": 3}}),
        ExitCondition::TrialCount(1),
        &mut apparatus,
        &mut ManualClock(0.0),
        &setup,
        &RunOptions::default(),
        &mut log,
    )?;
    let log = String::from_utf8(log).unwrap();
    assert!(log.contains("#   output.tone = \"go\"\n"));
    assert!(log.contains("\ttrial_end\t1\ttrue\tcorrect\t-\n"));
    Ok(())
}
```

- `inputs` says which input is which operandum (`choice_0`, `choice_1`, ..., `sample`, or `main` in
  Go/NoGo). Without it they are taken in their order. A schedule with `observing_response`, in
  which a response to the sample presents the comparisons, needs the table.
- `stimuli` has one output for each stimulus at each place, such as `left_red`. With trial types the
  stimulus is a name of theirs; without them the place alone says what comes on. `sample` and
  `comparisons` of the log are then the outputs of these places. A stimulus that the schedule can
  show and that has no output is an error before the session.
- Both tables are in the header (`input.left = "choice_0"`, `output.left_red = "choice_0 red"`), so
  the names of the inputs and outputs can have letters, digits, `_`, `.` and `-` only. Check the tables: with two inputs exchanged the session runs, and scores the wrong side as correct.
- The times are those of the clock when a response was read and a stimulus commanded, not when the
  light came on. A response is read late by up to `poll_interval`. One that is read as a phase ends
  was made before the end, so it belongs to that phase and has the last time in it.
- A response to the sample has no operandum in the log. Responses during a reinforcer, the
  retention interval and the ITI are recorded and have no effect.
- The session stops with an error when a link fails, when the apparatus reports anything else than a
  response, when a command is not carried out, and when the host was away for a whole trial. The log
  has what happened until then. At the end, also after an error, the stimuli are switched off.
  Going on after a link came back, sync pulses, and decisions by the apparatus are not included.

## How phases go

With `run_phases`:

- Each phase is a new session: the schedule starts fresh, responses and
  reinforcers are numbered from 1, and a time limit counts from the start of the
  phase.
- The virtual subject and the clock go on from phase to phase. All phases
  therefore need the same operanda: no phase is `Concurrent`, or all are, with
  the same number of components.
- The records of a phase are `phase_enter` with the name of the context,
  `stimulus_on` for each stimulus, the session, `stimulus_off` for each stimulus
  in the same order, and `phase_exit` with what ended it (`reinforcers` or
  `time`).
- A stimulus is on for the whole phase. Stimuli that follow responses or
  reinforcers are not included, nor are `component_change` records.

With a `SessionRunner`:

- A phase begun with `begin_phase` has no schedule. Its responses are recorded and
  counted in `phases()`; they count toward no response requirement, and its time
  toward no interval or time limit. It lies before the start or after the session
  has finished, and ends at `end_phase`, which takes what ended it:
  `experimenter`, `time`, `responses` or another word.
- `start_as_phase` records the session itself as a phase, which ends with it.
- One runner runs one session. Response numbers run on through its phases and
  the session.
