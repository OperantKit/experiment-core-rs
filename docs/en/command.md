# The `operant-rs` command

:jp: [日本語版](../ja/command.md)

```bash
cargo install --git https://github.com/OperantKit/experiment-core-rs --features cli
operant-rs run --schedule "FR 3" --exit-reinforcers 5 --virtual-rate-hz 5.0 --seed 1 \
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
