# experiment-core-rs

:jp: [日本語版 README](README.ja.md)

Runs reinforcement sessions in Rust: the states of a session, its exit
condition, a virtual subject, phases with their stimuli, and an OKL v1 log of
everything that happened.

The schedule comes as a spec and runs on
[contingency-rs](https://github.com/OperantKit/contingency-rs); the log is
written by [session-recorder-rs](https://github.com/OperantKit/session-recorder-rs).
With the same spec, subject, seed and platform, the log of a session is the one
that the Python `operant run` command of
[operantkit-cli](https://github.com/OperantKit/operantkit-cli) writes.

## Use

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

To respond from something other than the virtual subject, drive a
`SessionRunner` yourself: `start`, then `handle_response` (or
`handle_response_on`), `handle_tick` and `end_reinforcement`. It hands every
event to any `session_recorder::EventSink`.

## How a session goes

- The exit condition is checked before the schedule is stepped.
- Under a time limit, a response at or after the limit is not recorded; it ends
  the session at its time. A reinforcer being delivered is not cut short.
- Responses during a reinforcer are recorded but not given to the schedule.
- When a reinforcer ends, the exit condition and the schedule are evaluated at
  once, so another reinforcer can start at that moment.
- A `Concurrent` spec has one operandum per component, numbered from 0 in the
  order the components are written. Any other spec has one operandum.

The virtual subject makes no response during a reinforcer, and `run_virtual`
sends no time ticks. A reinforcer that is due by time alone (FT, VT) therefore
starts at the next response, or when the reinforcer before it ends. This is
what `operant run` does with its virtual subject.

## How phases go

- Each phase is a new session: the schedule starts fresh, responses and
  reinforcers are numbered from 1, and a time limit counts from the start of the
  phase.
- The virtual subject and the clock go on from phase to phase. All phases
  therefore need the same operanda: no phase is `Concurrent`, or all are, with
  the same number of components.
- The records of a phase are `phase_enter` with the name of the context,
  `stimulus_on` for each stimulus, the session, `stimulus_off` for each stimulus
  in the same order, and `phase_exit`.
- A stimulus is on for the whole phase. Stimuli that follow responses or
  reinforcers are not included, nor are `component_change` records.

## What it shares with the Python packages

Checked by the tests: for eight sessions (FR, seeded VI, concurrent VI VI with a changeover
delay, FT twice, FI, seeded VR, EXT) the log equals, byte for byte, the one that
`operant run` wrote. `scripts/regen_okl_fixtures.sh` writes those files again
with the installed Python command and fails if one changes.

No Python command runs phases, so `scripts/phases_reference.py` puts the public
parts of the Python packages together; its logs of two runs (a VI and two EXT
phases; three concurrent phases) are compared in the same way.

The logarithm of the response times and the exponential of the potency come from
the platform's math library, so the last digit can depend on the CPU. The Python
logs come from macOS on arm64. A build for x86_64 reproduces all ten logs too,
but in other sessions a potency below 1 can differ from them in its last digit.

## Where it differs

| Case | Python | This crate |
|---|---|---|
| Schedule | an object, or a DSL text in `operant run` | a spec |
| Subjects | several models | the Poisson responder |
| A response rate that is not above 0 | accepted by `VirtualSubject` | an error |
| Seeds | any integer | unsigned 64-bit |
| A tick while a reinforcer is delivered | may restamp the start event kept in memory, not the line already logged | no effect |
| Rates, momentum and the observation snapshot | on `Session` | not included |

Similarity between contexts, renewal indices and real apparatus are not included.

## Tests

```bash
cargo test
```

## License

MIT. See [LICENSE](LICENSE).
