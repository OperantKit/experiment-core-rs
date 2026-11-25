# Sources of the logs in this directory

Written by the Python `operant run` command (operantkit-cli, virtual subject).
The commands are in `scripts/regen_okl_fixtures.sh`, which writes the files
again and fails if one changes. The subjects are simulated with fixed seeds; no
recorded data is used.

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
