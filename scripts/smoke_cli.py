#!/usr/bin/env python3
"""Runs the `operant-rs` of a packed archive as someone who downloaded it.

    smoke_cli.py ARCHIVE [--exact]

Unpacks the archive, checks what is in it, runs `--help` and `run --help`, and
runs sessions whose logs are in tests/fixtures/okl/. The logs were written on
macOS on arm64. With --exact a log must be that file byte for byte; without it
the last digits of a number may differ, as the logarithm and the exponential
come from the platform.
"""

from __future__ import annotations

import math
import re
import subprocess
import sys
import tarfile
import tempfile
import zipfile
from pathlib import Path

FIXTURES = Path(__file__).resolve().parent.parent / "tests/fixtures/okl"
FILES = {
    "LICENSE",
    "README.md",
    "README.ja.md",
    "RUST-STANDARD-LIBRARY-COPYRIGHT.html",
    "THIRD-PARTY-LICENSES.txt",
}
# The commands are in scripts/regen_okl_fixtures.sh.
CASES = {
    "fr3": ["--schedule", "FR3", "--exit-reinforcers", "5", "--virtual-rate-hz", "5.0", "--seed", "1"],
    "vi30": [
        "--schedule", 'VI 30-s @algorithm("fleshler-hoffman", seed=7)',
        "--exit-time", "600", "--virtual-rate-hz", "1.0", "--seed", "2",
    ],
    "conc": [
        "--schedule", 'Conc(VI 30-s, VI 60-s, COD=2-s) @algorithm("fleshler-hoffman", seed=3)',
        "--exit-time", "600", "--virtual-rate-hz", "0.5", "--seed", "4",
    ],
    # Potencies below 1.
    "fttick": ["--schedule", "FT 0.3-s", "--exit-reinforcers", "4", "--virtual-rate-hz", "1.0", "--seed", "11"],
}  # fmt: skip


def unpack(archive: Path, into: Path) -> Path:
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as z:
            z.extractall(into)
    else:
        with tarfile.open(archive) as t:
            t.extractall(into)
    (directory,) = into.iterdir()
    return directory


def same(got: str, want: str) -> bool:
    if got == want:
        return True
    try:
        # Only times and potencies have a point; the other columns are exact.
        # A number is written as Python's repr, whatever its last digits are.
        return (
            "." in want
            and repr(float(got)) == got
            and math.isclose(float(got), float(want), rel_tol=1e-12)
        )
    except ValueError:
        return False


def difference(got: bytes, want: bytes, exact: bool) -> str | None:
    if exact or got == want:
        return None if got == want else "the bytes differ"
    if b"\r" in got:
        return "has a carriage return"
    a, b = got.decode("utf-8").split("\n"), want.decode("utf-8").split("\n")
    if len(a) != len(b):
        return f"{len(a)} lines, not {len(b)}"
    for number, (x, y) in enumerate(zip(a, b), 1):
        xs, ys = x.split("\t"), y.split("\t")
        if len(xs) != len(ys) or not all(map(same, xs, ys)):
            return f"line {number}: {x!r}, not {y!r}"
    return None


def check_notices(directory: Path) -> None:
    text = (directory / "THIRD-PARTY-LICENSES.txt").read_text("utf-8")
    for crate in ("clap", "contingency", "contingency-dsl", "serde_json", "session-recorder"):
        if not re.search(rf"^{crate} \d\S*: \S", text, re.M):
            sys.exit(f"{crate} is not in THIRD-PARTY-LICENSES.txt")
    if "Permission is hereby granted" not in text:
        sys.exit("THIRD-PARTY-LICENSES.txt has no license text")
    if (directory / "RUST-STANDARD-LIBRARY-COPYRIGHT.html").stat().st_size < 10_000:
        sys.exit("RUST-STANDARD-LIBRARY-COPYRIGHT.html is too short")


def main() -> None:
    args = sys.argv[1:]
    exact = "--exact" in args
    (archive,) = [a for a in args if a != "--exact"]
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as temporary:
        directory = unpack(Path(archive), Path(temporary) / "unpacked")
        (binary,) = directory.glob("operant-rs*")
        names = {f.name for f in directory.iterdir()}
        if names != FILES | {binary.name}:
            sys.exit(f"the archive holds {sorted(names)}")
        check_notices(directory)
        # On Windows the C runtime has to be linked in, not a DLL the user may lack.
        if binary.suffix == ".exe" and b"vcruntime140" in binary.read_bytes().lower():
            sys.exit("the command needs VCRUNTIME140.dll")

        for help_args in (["--help"], ["run", "--help"]):
            shown = subprocess.run([binary, *help_args], check=True, capture_output=True).stdout
            if b"operant-rs" not in shown:
                sys.exit(f"{help_args}: {shown!r}")
            print("ok", *help_args)

        for name, options in CASES.items():
            log = Path(temporary) / f"{name}.txt"
            subprocess.run([binary, "run", "--output", log, *options], check=True)
            found = difference(log.read_bytes(), (FIXTURES / f"{name}.txt").read_bytes(), exact)
            if found:
                sys.exit(f"{name}: {found}")
            equal = log.read_bytes() == (FIXTURES / f"{name}.txt").read_bytes()
            print("ok", name, "same bytes" if equal else "last digits differ")


if __name__ == "__main__":
    main()
