# experiment-core-rs

:jp: [日本語版 README](README.ja.md)

**A runtime for sessions of reinforcement, independent of Python.**

It carries the decisions of a schedule, a simulated subject, the delivery of reinforcers, and the record through one session. One implementation is provided as a Rust library and an npm package in WebAssembly. The command [`operantkit`](https://github.com/OperantKit/operantkit) is built on it.

```bash
operantkit run --schedule "FI 60-s" --output fi60.txt --exit-reinforcers 5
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
| **Reference records** | The sessions in `tests/fixtures/okl` are the reference for other implementations. The Python command `operantkit-py` is tested against them. Those of trials, in `trials/`, were written by `operantkit-py`, and this crate is tested against them. |
| **Habituation kept apart** | Responses in a phase without a schedule, before or after the session, are recorded but not passed to the schedule. |
| **Isolated delivery** | Responses during a reinforcer are recorded but not passed to the schedule. |
| **Independence of origin** | The decisions of the schedule do not depend on the value at which the clock starts. |
| **Preserved records** | A file that has content is not overwritten. When an argument or the schedule is wrong, nothing is written. |
| **Memory safety** | The crate forbids `unsafe`. |

[Comparison with Python](docs/en/python-parity.md) · [How a session goes](docs/en/library.md#how-a-session-goes)

## Embedding

| Target | Route |
|---|---|
| Rust | `run_session` runs one session, `run_phases` runs several phases with their stimuli, and `run_trials` runs matching-to-sample and Go/NoGo. `SessionRunner` and `run_trials_on` take responses from outside. [Library](docs/en/library.md) |
| Node.js, browsers | The npm package runs the same session. Responses can also come from a person. [JavaScript](docs/en/javascript.md) |

## Scope

- No device is opened here. `run_trials_on` runs trials on an apparatus that is behind the interface of [experiment-io](https://github.com/OperantKit/experiment-io). Sessions on real apparatus are the work of [operantkit-cli](https://github.com/OperantKit/operantkit-cli), the command `operantkit-py`.
- The simulated subject responds at a constant average rate, or is correct on a set proportion of trials, and does not learn. The record shows the working of the schedule and does not predict the behavior of an animal.
- `--seed` of the command is the seed of the subject. VI, VR, and VT values and the order of trials change from run to run unless `@algorithm` in the expression fixes their seed. The record keeps the seed that was used.

## Position

| Layer | Package |
|---|---|
| Parsing expressions | [contingency-dsl-rs](https://github.com/OperantKit/contingency-dsl-rs) |
| Deciding reinforcement | [contingency-rs](https://github.com/OperantKit/contingency-rs) |
| Command | [operantkit](https://github.com/OperantKit/operantkit) |
| **Running sessions** | **experiment-core-rs** |
| The interface of an apparatus | [experiment-io](https://github.com/OperantKit/experiment-io) |
| Recording | [session-recorder-rs](https://github.com/OperantKit/session-recorder-rs) |
| Analysis | [session-analyzer](https://github.com/OperantKit/session-analyzer) |

## Verification

```bash
cargo test --features dsl
```

[Tests of the npm package and the browser page](docs/en/python-parity.md#tests)

MIT License. [LICENSE](LICENSE)
