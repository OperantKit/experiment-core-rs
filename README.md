# experiment-core-rs

:jp: [日本語版 README](README.ja.md)

Runs one reinforcement session in Rust: the session's states, its exit
condition, a virtual subject, and an OKL v1 log of everything that happened.

The schedule comes as a spec and runs on
[contingency-rs](https://github.com/OperantKit/contingency-rs); the log is
written by [session-recorder-rs](https://github.com/OperantKit/session-recorder-rs).
With the same spec, subject, seed and platform, the log is the one that the
Python `operant run` command of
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

## What it shares with the Python packages

Checked by the tests: for eight sessions (FR, seeded VI, concurrent VI VI with a changeover
delay, FT twice, FI, seeded VR, EXT) the log equals, byte for byte, the one that
`operant run` wrote. `scripts/regen_okl_fixtures.sh` writes those files again
with the installed Python command and fails if one changes.

The logarithm of the response times and the exponential of the potency come from
the platform's math library, so the last digit can depend on the CPU. The Python
logs come from macOS on arm64. A build for x86_64 reproduces the eight logs too,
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

Phases, stimuli and real apparatus are not included.

## Tests

```bash
cargo test
```

## License

MIT. See [LICENSE](LICENSE).
