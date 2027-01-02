# Compared with the Python packages

:jp: [日本語版](../ja/python-parity.md)

## What is the same

The logs in `tests/fixtures/okl` are the reference, and this crate writes them
(`UPDATE_FIXTURES=1 cargo test --features dsl`). The tests of
[operantkit-cli](https://github.com/OperantKit/operantkit-cli) run the same sessions in
Python and compare the logs, without the `version.` lines of the header:

- ten sessions of `operantkit run` (FR, seeded VI twice, concurrent VI VI and VI FR with a
  changeover delay, FT twice, FI, seeded VR, EXT), which are also in
  [`operantkit`](https://github.com/OperantKit/operantkit);
- two runs of several phases (a VI and two EXT phases; three concurrent phases), and
  a session with phases without a schedule around it;
- five sessions driven by hand with ticks, also while a reinforcer is delivered.

For sessions of trials it is the other way round. The logs in `tests/fixtures/okl/trials` were
written by operantkit-cli, and the tests of this crate compare its logs with them:

- ten sessions of `operantkit run`, which are also in `operantkit`: seven of matching-to-sample
  and three of Go/NoGo;
- three sessions of matching-to-sample with settings that the DSL does not have (a sample
  period with a retention interval, a retention interval alone, a choice without a limit).

The logarithm of the response times and the exponential of the potency come from
the platform's math library, so the last digit can depend on the CPU. The reference
logs come from macOS on arm64, where Python has to give the same bytes; elsewhere
its numbers may differ in the last digits. A build for x86_64 reproduces all
thirty-one logs too, but in other sessions a potency below 1 can differ from them in
its last digit. In WebAssembly the crate uses its own logarithm, rounded to the
nearest double; the ten logs of `operantkit run` without trials come out the same. Of 600 random
sessions compared with `operantkit` on macOS, 597 were the same and 3 differed in
the last digit of some numbers; of 300 random sessions of trials, 285 were the same
and 15 differed in the last digit.

## Where it differs

| Case | Python | This crate |
|---|---|---|
| Schedule | an object, or a DSL text in `operantkit-py run` | a spec, or a DSL text in `operantkit run` |
| Subjects | several models | the Poisson responder, and the one of trials |
| A timeout after an error in a trial, such as `incorrect=FT 5-s` | `operantkit-py run` fails at the first error | the timeout runs before the ITI |
| A `MatchingToSample` with `observing_response` and the virtual subject | the session does not end | an error |
| A response rate that is not above 0 | accepted by `VirtualSubject` | an error |
| Seeds | any integer | unsigned 64-bit |
| Serial backend, `--decision` | in `operantkit-py run` | not included |
| `let` bindings | an error in `operantkit-py run` | accepted |
| Some programs that contingency-dsl-rs rejects, for example `FRCO=0` or `Interpolate` without `count` | accepted by `operantkit-py run` | an error |
| Some programs that contingency-dsl-py rejects, for example `@species(x)` without quotes | an error | accepted |
| A seed of `@algorithm` above 2^53 | rounded to a float | exact, up to 64 bits signed |
| Option values that are not finite or are negative where that has no meaning, except for `--max-duration`, which both take as it is | some are accepted, some fail in the session | an error |
| Abbreviated options, an option given twice | accepted | an error |
| `begin_phase` with a sink that has no phases | the sink gets the events only | does not compile |
| A session that fails at a response | the response is not in the log | it is the last line |
| Rates, momentum and the observation snapshot | on `Session` | not included |

Similarity between contexts, renewal indices and devices are not included. Python has no
counterpart of `run_trials_on`. With the responses of the reference logs of trials as its script,
and a clock that stops at each of them, it writes the same lines after the header; a host that
looks every 1/1024 s writes the same lines with times later by less than that.

## Tests

```bash
cargo test --features dsl
scripts/test_wasm.sh        # the npm package in Node

# the sample page in Chromium
scripts/build_npm.sh web && cd wasm && npm ci && npx playwright install chromium && npm run test:page
```
