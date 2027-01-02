# Sources of the logs in this directory

Written by the tests of this crate (`UPDATE_FIXTURES=1 cargo test --features dsl`).
The tests of operantkit-cli compare the logs of the Python packages with them.
The subjects are simulated with fixed seeds; no recorded data is used.

| File | What it covers |
|---|---|
| `fr3.txt` | a ratio schedule, ending by reinforcer count |
| `vi30.txt` | a seeded VI, ending by time; responses past the limit are dropped |
| `conc.txt` | two components with a changeover delay and one responder each |
| `fttick.txt` | reinforcers that start as the previous one ends, with potency below 1 |
| `fi10.txt` | an interval schedule |
| `vr5.txt` | a seeded VR |
| `ext.txt` | no reinforcers |
| `ft.txt` | a time schedule whose reinforcers start at a response |
| `cut.txt` | default rate and seed, a quoted name, a longer reinforcer, cut by the time ceiling |
| `lines.txt` | a program of several lines with declarations; concurrent VI FR with a changeover delay |
| `phases.txt` | three phases with a context name each, two of them with a stimulus |
| `phases_conc.txt` | three concurrent phases; one responder per component goes on |
| `ticks_fr.txt` | driven by hand; ticks while a reinforcer is delivered |
| `ticks_ft.txt` | the same, with a reinforcer that starts at a tick with potency below 1 |
| `ticks_conc.txt` | the same on two operanda, with a response during a reinforcer |
| `habituation.txt` | a concurrent session as a phase, with phases without a schedule before and after it |
| `ticks_conc_delayed.txt` | time completes a component after a response on the other operandum |
| `ticks_conc_before_responses.txt` | time completes a component before any response |

## `trials/`

Sessions of trials. Here the Python packages wrote the logs, and the tests of this
crate compare its logs with them; `UPDATE_FIXTURES` leaves them alone. The logs of
`trials_*` come from `scripts/write_trial_logs.py`. The others are copies of those in
`tests/fixtures/okl/trials` of the repository operantkit, whose `cases.json` has the
arguments.

| File | What it covers |
|---|---|
| `mts.txt` | matching-to-sample, correct on about 70 % of the trials, ending by trials |
| `mts_correct.txt` | the default accuracy, ending by reinforcer count |
| `mts_wrong.txt` | no trial correct: errors over four comparisons, no reinforcers |
| `mts_choice.txt` | a short limit of the choice that cuts the latencies, ending by time within a trial |
| `mts_correction.txt` | errors repeat the trial, at most twice |
| `mts_outcomes.txt` | a schedule for each outcome; a reinforcer as long as the ITI, so the next trial begins as it ends |
| `mts_cut.txt` | trials cut by the time ceiling while a reinforcer is delivered |
| `gonogo.txt` | Go and NoGo trials, with misses and false alarms |
| `gonogo_correct.txt` | the default accuracy, ending by reinforcer count |
| `gonogo_wrong.txt` | no trial correct; false alarms on a schedule of their own |
| `trials_delayed.txt` | trial types, a sample period and a retention interval |
| `trials_unlimited.txt` | a sample period and a choice without a limit, ending by time |
| `trials_retention.txt` | a retention interval at the start of each trial |
