#!/usr/bin/env python3
"""Writes the logs tests/fixtures/okl/trials/trials_*.txt with the Python packages.

    write_trial_logs.py

They are sessions of matching-to-sample with settings that the DSL does not have.
Needs the package operantkit-cli, and macOS on arm64: elsewhere the last digits of
a number can differ. The tests of this crate compare its logs with these. The other
logs there are copies of those of the repository operantkit.
"""

from __future__ import annotations

from pathlib import Path

from contingency.schedules.trial_based import MatchingToSample, TrialType
from experiment_core import ReinforcementCountExit, TimeLimitExit
from experiment_io.hw.backends.trial_subject import TrialSubject
from experiment_io.hw.backends.virtual import ManualClock
from operantkit_cli.trials import TRIAL_CODEBOOK, phase_durations, run_trials
from session_recorder import OklSink

LOGS = Path(__file__).resolve().parent.parent / "tests/fixtures/okl/trials"


def write(name, schedule, params, subject, *, exit_condition=None, max_trials=None) -> None:
    """`params` are those of `schedule` that time its phases, as a spec names them."""
    log = LOGS / f"{name}.txt"
    log.unlink(missing_ok=True)  # a sink writes to no file that has content
    sink = OklSink(log)
    sink.write_header(
        session_name=name,
        clock_type="ManualClock",
        session_start=0.0,
        metadata={"decision": "host"},
        codebook=TRIAL_CODEBOOK,
    )
    run_trials(
        schedule,
        phase_durations({"type": "MatchingToSample", "params": params}),
        subject=subject,
        clock=ManualClock(),
        sink=sink,
        name=name,
        exit_condition=exit_condition,
        max_trials=max_trials,
        reinforcer_duration=0.5,
        max_duration=None,
        max_steps=1_000_000,
    )
    print("wrote", name)


def main() -> None:
    times = {"sample_duration": 2.0, "retention_interval": 3.0, "choice_timeout": 5.0, "iti": 6.0}
    types = [TrialType(color, color, ("red", "green")) for color in ("red", "green")]
    write(
        "trials_delayed",
        MatchingToSample(2, trial_types=types, seed=3, **times),
        times,
        TrialSubject(accuracy=0.7, rate_hz=1.0, seed=1),
        max_trials=10,
    )
    write(
        "trials_unlimited",
        MatchingToSample(3, sample_duration=1.5, choice_timeout=None, iti=4.0, seed=4),
        {"sample_duration": 1.5, "unlimited_choice": True, "iti": 4.0},
        TrialSubject(accuracy=0.7, rate_hz=0.1, seed=2),
        exit_condition=TimeLimitExit(limit=120.0),
    )
    times = {"retention_interval": 2.5, "choice_timeout": 5.0, "iti": 4.0}
    write(
        "trials_retention",
        MatchingToSample(2, seed=5, **times),
        times,
        TrialSubject(accuracy=1.0, rate_hz=1.0, seed=3),
        exit_condition=ReinforcementCountExit(count=4),
    )


if __name__ == "__main__":
    main()
