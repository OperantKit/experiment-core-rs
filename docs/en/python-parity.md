# Compared with the Python packages

:jp: [日本語版](../ja/python-parity.md)

## What is the same

Checked by the tests: for ten sessions (FR, seeded VI twice, concurrent VI VI and VI FR with a
changeover delay, FT twice, FI, seeded VR, EXT) the log equals, byte for byte, the one that
`operantkit-py run` wrote, without the `version.` lines of the header; the command [`operantkit`](https://github.com/OperantKit/operantkit) writes all ten, the library eight. `scripts/regen_okl_fixtures.sh` writes those files again
with the installed Python command and fails if one changes.

No Python command runs phases, so `scripts/phases_reference.py` puts the public
parts of the Python packages together; its logs of two runs (a VI and two EXT
phases; three concurrent phases) are compared in the same way, and so is the log
of a Python `SessionRunner` with phases without a schedule around its session.

The virtual subject sends no ticks, so `scripts/ticks_reference.py` drives three
sessions by hand (FR, FT, concurrent FR FR) with ticks while a reinforcer is
delivered. They leave the time and the potency of its start event as they are, in
the log and in the events kept in memory, in Python and here.

The logarithm of the response times and the exponential of the potency come from
the platform's math library, so the last digit can depend on the CPU. The Python
logs come from macOS on arm64. A build for x86_64 reproduces all eighteen logs too,
but in other sessions a potency below 1 can differ from them in its last digit.
In WebAssembly the crate uses its own logarithm, rounded to the nearest double;
the ten logs of `operantkit-py run` come out the same. Of 600 random sessions compared
with `operantkit` on macOS, 597 were the same and 3 differed in the last digit of
some numbers.

## Where it differs

| Case | Python | This crate |
|---|---|---|
| Schedule | an object, or a DSL text in `operantkit-py run` | a spec, or a DSL text in `operantkit run` |
| Subjects | several models | the Poisson responder |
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

Similarity between contexts, renewal indices and real apparatus are not included.

## Tests

```bash
cargo test --features dsl
scripts/test_wasm.sh        # the npm package in Node

# the sample page in Chromium
scripts/build_npm.sh web && cd wasm && npm ci && npx playwright install chromium && npm run test:page
```
