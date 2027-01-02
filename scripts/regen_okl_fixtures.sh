#!/usr/bin/env bash
# Writes tests/fixtures/okl/ again with the Python packages and fails if a file
# changes.
#
# Needs `operantkit-py` (operantkit-cli) on PATH, or its path in OPERANTKIT_PY, and a Python
# that has its packages as `python3`, or its path in PYTHON. Compares with the
# git index, so stage or commit the fixtures first.
set -euo pipefail
cd "$(dirname "$0")/.."

command="${OPERANTKIT_PY:-operantkit-py}"
python="${PYTHON:-python3}"
if ! command -v "$command" >/dev/null; then
    echo "operantkit-py not found; put it on PATH or set OPERANTKIT_PY" >&2
    exit 1
fi
if ! "$python" -c 'import contingency, experiment_io, session_runner' 2>/dev/null; then
    echo "$python does not have the packages; set PYTHON" >&2
    exit 1
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# regen NAME RATE SEED EXIT_FLAG EXIT_VALUE SCHEDULE
regen() {
    write "$1" --schedule "$6" "$4" "$5" --virtual-rate-hz "$2" --seed "$3"
}

# write NAME OPTION...
write() {
    local name="$1"
    shift
    "$command" run "$@" --output "$work/$name.txt"
    # The versions say which software wrote the log; the comparison leaves them
    # out (OperantKitLog, spec/header.md 5.1).
    grep -v '^#   version\.' "$work/$name.txt" >"tests/fixtures/okl/$name.txt"
}

regen fr3 5.0 1 --exit-reinforcers 5 'FR3'
regen vi30 1.0 2 --exit-time 600 'VI 30-s @algorithm("fleshler-hoffman", seed=7)'
regen conc 0.5 4 --exit-time 600 'Conc(VI 30-s, VI 60-s, COD=2-s) @algorithm("fleshler-hoffman", seed=3)'
regen fttick 1.0 11 --exit-reinforcers 4 'FT 0.3-s'
regen fi10 2.0 5 --exit-reinforcers 10 'FI 10-s'
regen vr5 3.0 10 --exit-reinforcers 20 'VR 5 @algorithm("fleshler-hoffman", seed=9)'
regen ext 1.0 6 --exit-time 60 'EXT'
regen ft 0.2 8 --exit-reinforcers 3 'FT 5-s'
write cut --schedule 'VI 10-s @algorithm("fleshler-hoffman", seed=4)' --exit-reinforcers 50 \
    --name 'cut "short"' --reinforcer-duration 2 --max-duration 40 --poll-interval 0.01
regen lines 2 3 --exit-time 60 '@algorithm("fleshler-hoffman", seed=5)
LH = 2-s
Conc(VI 10-s, FR 5, COD=1-s)'

for name in phases phases_conc habituation; do
    "$python" scripts/phases_reference.py "$name" "$work/$name.txt"
    mv "$work/$name.txt" "tests/fixtures/okl/$name.txt"
done

for name in ticks_fr ticks_ft ticks_conc; do
    "$python" scripts/ticks_reference.py "$name" "$work/$name.txt"
    mv "$work/$name.txt" "tests/fixtures/okl/$name.txt"
done

untracked="$(git ls-files --others --exclude-standard -- tests/fixtures/okl)"
if [ -n "$untracked" ]; then
    echo "not in the index:" >&2
    echo "$untracked" >&2
    exit 1
fi
git diff --exit-code -- tests/fixtures/okl
echo "fixtures unchanged"
