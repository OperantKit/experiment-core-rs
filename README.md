# experiment-core-rs

:jp: [日本語版 README](README.ja.md)

**A runtime for sessions of reinforcement, independent of Python.**

It carries the decisions of a schedule, a simulated subject, the delivery of reinforcers, and the record through one session. One implementation is provided as the command `operant-rs`, a Rust library, and an npm package in WebAssembly.

```bash
operant-rs run --schedule "FI 60-s" --output fi60.txt --exit-reinforcers 5
tail -n 5 fi60.txt
# 303.2835146090036	reinforcer_start	5	1.0	-
# 303.2835146090036	state_change	RUNNING	REINFORCING
# 303.7835146090036	reinforcer_end	5	-
# 303.7835146090036	state_change	REINFORCING	RUNNING
# 303.7835146090036	state_change	RUNNING	FINISHED
```

Each line states one event: its time in seconds, its kind, and its details.

## Guarantees

| Property | Statement |
|---|---|
| **Reproducibility** | A session with fixed arguments and seeds gives a record of identical bytes on the same platform. |
| **Identity with Python** | The record has the format and the numbers of `operant run` in Python, and matches the reference sessions byte for byte. On another platform, the last digit of some numbers can differ. |
| **Habituation kept apart** | Responses in a phase without a schedule, before or after the session, are recorded but not passed to the schedule. |
| **Isolated delivery** | Responses during a reinforcer are recorded but not passed to the schedule. |
| **Independence of origin** | The decisions of the schedule do not depend on the value at which the clock starts. |
| **Preserved records** | A file that has content is not overwritten. When an argument or the schedule is wrong, nothing is written. |
| **Memory safety** | The crate forbids `unsafe`. |

[Comparison with Python](docs/en/python-parity.md) · [How a session goes](docs/en/library.md#how-a-session-goes)

## Run a session without Python

The executables of the [latest release](https://github.com/OperantKit/experiment-core-rs/releases/latest) need neither Python nor Rust.

| System | File |
|---|---|
| macOS on Apple silicon | `operant-rs-aarch64-apple-darwin.tar.gz` |
| macOS on Intel | `operant-rs-x86_64-apple-darwin.tar.gz` |
| Linux x86_64, glibc 2.35 or later | `operant-rs-x86_64-unknown-linux-gnu.tar.gz` |
| Windows x86_64 | `operant-rs-x86_64-pc-windows-msvc.zip` |

On macOS and Linux, set `NAME` to the file for your system.

```bash
NAME=operant-rs-aarch64-apple-darwin
curl -LO https://github.com/OperantKit/experiment-core-rs/releases/latest/download/$NAME.tar.gz
tar xzf $NAME.tar.gz
cd $NAME
./operant-rs run --schedule "FI 60-s" --output fi60.txt --exit-reinforcers 5
```

On Windows, use PowerShell.

```powershell
curl.exe -LO https://github.com/OperantKit/experiment-core-rs/releases/latest/download/operant-rs-x86_64-pc-windows-msvc.zip
tar -xf operant-rs-x86_64-pc-windows-msvc.zip
cd operant-rs-x86_64-pc-windows-msvc
.\operant-rs.exe run --schedule "FI 60-s" --output fi60.txt --exit-reinforcers 5
```

The executables are not signed. macOS and Windows may stop a file that a browser downloaded.

[All options, and fixing VI values](docs/en/command.md)

## Embedding

| Target | Route |
|---|---|
| Rust | `run_session` runs one session, and `run_phases` runs several phases with their stimuli. `SessionRunner` takes responses from outside. [Library](docs/en/library.md) |
| Node.js, browsers | The npm package runs the same session. Responses can also come from a person. [JavaScript](docs/en/javascript.md) |

## Scope

- Devices are not handled. Sessions on real apparatus are the work of [operantkit-cli](https://github.com/OperantKit/operantkit-cli).
- The simulated subject responds at a constant average rate and does not learn. The record shows the working of the schedule and does not predict the behavior of an animal.
- `--seed` is the seed of the subject. VI, VR, and VT values change from run to run unless `@algorithm` in the expression fixes their seed.

## Position

| Layer | Package |
|---|---|
| Parsing expressions | [contingency-dsl-rs](https://github.com/OperantKit/contingency-dsl-rs) |
| Deciding reinforcement | [contingency-rs](https://github.com/OperantKit/contingency-rs) |
| **Running sessions** | **experiment-core-rs** |
| Recording | [session-recorder-rs](https://github.com/OperantKit/session-recorder-rs) |
| Analysis | [session-analyzer](https://github.com/OperantKit/session-analyzer) |

## Verification

```bash
cargo test --features cli
```

[Tests of the npm package and the browser page](docs/en/python-parity.md#tests)

MIT License. [LICENSE](LICENSE)
