# experiment-core-rs

:jp: [日本語版 README](README.ja.md)

Runs reinforcement sessions in Rust: the states of a session, its exit
condition, a virtual subject, phases with their stimuli, and an OKL v1 log of
everything that happened. The command `operant-rs` runs a session from
[contingency-dsl](https://github.com/OperantKit/contingency-dsl) text, without
Python.

The schedule comes as a spec and runs on
[contingency-rs](https://github.com/OperantKit/contingency-rs); the log is
written by [session-recorder-rs](https://github.com/OperantKit/session-recorder-rs).
With the same spec, subject, seed and platform, the log of a session is the one
that the Python `operant run` command of
[operantkit-cli](https://github.com/OperantKit/operantkit-cli) writes.

## Run a session without Python

The [latest release](https://github.com/OperantKit/experiment-core-rs/releases/latest)
holds the command `operant-rs` and the npm package `operantkit-experiment`. They
need neither Python nor Rust.

| System | File |
|---|---|
| Linux x86_64, glibc 2.35 or later | `operant-rs-x86_64-unknown-linux-gnu.tar.gz` |
| macOS on Apple silicon | `operant-rs-aarch64-apple-darwin.tar.gz` |
| macOS on Intel | `operant-rs-x86_64-apple-darwin.tar.gz` |
| Windows x86_64 | `operant-rs-x86_64-pc-windows-msvc.zip` |

On macOS and Linux, with the name of your file, run a fixed-interval 30-s
schedule on the virtual subject until 5 reinforcers:

```bash
NAME=operant-rs-aarch64-apple-darwin
curl -LO https://github.com/OperantKit/experiment-core-rs/releases/latest/download/$NAME.tar.gz
tar xzf $NAME.tar.gz
cd $NAME
./operant-rs run --schedule "FI30s" --output fi30.txt --exit-reinforcers 5
tail -n 1 fi30.txt
# 154.56400194973696	state_change	RUNNING	FINISHED
```

On Windows, in PowerShell:

```powershell
curl.exe -LO https://github.com/OperantKit/experiment-core-rs/releases/latest/download/operant-rs-x86_64-pc-windows-msvc.zip
tar -xf operant-rs-x86_64-pc-windows-msvc.zip
cd operant-rs-x86_64-pc-windows-msvc
.\operant-rs.exe run --schedule "FI30s" --output fi30.txt --exit-reinforcers 5
Get-Content fi30.txt -Tail 1
```

The log is the one that `operant run` of the Python packages writes. On Linux and
Windows its last digits can differ. The commands are not signed: macOS and
Windows may stop a file that a browser downloaded.

In Node.js:

```bash
npm init -y
npm install https://github.com/OperantKit/experiment-core-rs/releases/latest/download/operantkit-experiment-nodejs.tgz
```

```js
// fi30.mjs
import { writeFileSync } from "node:fs";
import { runVirtual } from "operantkit-experiment";

writeFileSync("fi30.txt", runVirtual("FI30s", { exitReinforcers: 5 }));
```

`node fi30.mjs` writes the same log. In a browser, unpack
`operantkit-experiment-web.tgz` (`tar xzf` makes the directory `package`), put
this page next to it and open it over HTTP, since browsers load no modules from
`file:` pages:

```html
<!doctype html>
<meta charset="utf-8">
<pre></pre>
<script type="module">
  import init, { runVirtual } from "./package/operantkit_experiment.js";
  await init();
  document.querySelector("pre").textContent = runVirtual("FI30s", { exitReinforcers: 5 });
</script>
```

[The `operant-rs` command](#the-operant-rs-command) and
[In JavaScript](#in-javascript) have the options.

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

## The `operant-rs` command

```bash
cargo install --git https://github.com/OperantKit/experiment-core-rs --features cli
operant-rs run --schedule "FR3" --exit-reinforcers 5 --virtual-rate-hz 5.0 --seed 1 \
    --output fr3.txt
```

`run` takes the options that `operant run` has for its virtual subject and
writes the same log: `--schedule`, `--output`, `--name`, `--exit-reinforcers` or
`--exit-time`, `--virtual-rate-hz`, `--seed`, `--reinforcer-duration`,
`--max-steps`, `--max-duration` and `--poll-interval` (no effect). `--schedule-file`
reads the schedule from a file (LF or CRLF line ends) instead. `operant-rs run --help` has the defaults.

The schedule is one contingency-dsl program, with `let` bindings and
declarations if it has them; declarations alone are an error. Its VI, VR and VT values are random unless
`@algorithm(seed=...)` seeds them; `--seed` seeds the subject only.

Exit status: 0 when the session ended, also by `--max-duration`; 1 when it did
not end within the steps or the log could not be written (a file that is not
empty is never written to); 2 when an argument or the schedule is wrong, in
which case no log is written.

## In JavaScript

The npm package `operantkit-experiment` is this crate as WebAssembly. It is in the
releases, not on npm. To build it, use
[wasm-pack](https://drager.github.io/wasm-pack/) and Node:

```bash
scripts/build_npm.sh web        # or bundler, nodejs; into pkg/
```

`runVirtual` runs a session on the virtual subject and returns the log that
`operant-rs run` writes:

```js
import init, { runVirtual, Session } from "./pkg/operantkit_experiment.js";
await init(); // only for the target web

const log = runVirtual("FR3", { exitReinforcers: 5, rateHz: 5, seed: 1 });
```

Its other options are `exitTime`, `name`, `reinforcerDuration`, `maxSteps` and
`maxDuration`. A `Session` is driven by your own responses and clock (seconds):

```js
const session = new Session("FR 2", { exitReinforcers: 10, clock: "performance.now" });
session.start(0);
session.respond(0.8);            // on a concurrent schedule: respond(time, operandum)
session.respond(1.4);
session.state;                   // "REINFORCING"
session.endReinforcement(2.4);
session.tick(3);                 // for what is due by time alone, and for exitTime
session.log;                     // the OKL v1 log so far
```

`start` lets the schedule see the start as a tick, so its intervals count from
there; `runVirtual` sends no ticks. Wrong schedules, options and times are
errors, and so is a response when the session is not running. The options are
checked by name. The engine's own classes (`Schedule`, `ResponseEvent`,
`Outcome`, `Reinforcer`) are exported along with the two above.

[`wasm/examples/index.html`](wasm/examples/index.html) is a page that runs a
schedule and has a button for each operandum. After `scripts/build_npm.sh web`,
serve this directory over HTTP and open it.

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

Checked by the tests: for ten sessions (FR, seeded VI twice, concurrent VI VI and VI FR with a
changeover delay, FT twice, FI, seeded VR, EXT) the log equals, byte for byte, the one that
`operant run` wrote; `operant-rs` writes all ten, the library eight. `scripts/regen_okl_fixtures.sh` writes those files again
with the installed Python command and fails if one changes.

No Python command runs phases, so `scripts/phases_reference.py` puts the public
parts of the Python packages together; its logs of two runs (a VI and two EXT
phases; three concurrent phases) are compared in the same way.

The virtual subject sends no ticks, so `scripts/ticks_reference.py` drives three
sessions by hand (FR, FT, concurrent FR FR) with ticks while a reinforcer is
delivered. They leave the time and the potency of its start event as they are, in
the log and in the events kept in memory, in Python and here.

The logarithm of the response times and the exponential of the potency come from
the platform's math library, so the last digit can depend on the CPU. The Python
logs come from macOS on arm64. A build for x86_64 reproduces all fifteen logs too,
but in other sessions a potency below 1 can differ from them in its last digit.
In WebAssembly the crate uses its own logarithm, rounded to the nearest double;
the ten logs of `operant run` come out the same. Of 600 random sessions compared
with `operant-rs` on macOS, 597 were the same and 3 differed in the last digit of
some numbers.

## Where it differs

| Case | Python | This crate |
|---|---|---|
| Schedule | an object, or a DSL text in `operant run` | a spec, or a DSL text in `operant-rs run` |
| Subjects | several models | the Poisson responder |
| A response rate that is not above 0 | accepted by `VirtualSubject` | an error |
| Seeds | any integer | unsigned 64-bit |
| Serial backend, `--decision` | in `operant run` | not included |
| `let` bindings | an error in `operant run` | accepted |
| Some programs that contingency-dsl-rs rejects, for example `FRCO=0` or `Interpolate` without `count` | accepted by `operant run` | an error |
| Some programs that contingency-dsl-py rejects, for example `@species(x)` without quotes | an error | accepted |
| A seed of `@algorithm` above 2^53 | rounded to a float | exact, up to 64 bits signed |
| Option values that are not finite or are negative where that has no meaning, except for `--max-duration`, which both take as it is | some are accepted, some fail in the session | an error |
| Abbreviated options, an option given twice | accepted | an error |
| A session that fails at a response | the response is not in the log | it is the last line |
| Rates, momentum and the observation snapshot | on `Session` | not included |

Similarity between contexts, renewal indices and real apparatus are not included.

## Tests

```bash
cargo test
cargo test --features cli   # also the operant-rs command
scripts/test_wasm.sh        # the npm package in Node, against operant-rs

# the sample page in Chromium
scripts/build_npm.sh web && cd wasm && npm ci && npx playwright install chromium && npm run test:page
```

## License

MIT. See [LICENSE](LICENSE).
