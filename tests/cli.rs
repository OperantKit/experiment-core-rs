//! The `operant-rs` command against the logs that `operant run` wrote
//! (`tests/fixtures/okl/`; `scripts/regen_okl_fixtures.sh` has the commands).
//! The command runs with an empty environment, so nothing but the binary is
//! used.

#![cfg(feature = "cli")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A fresh directory for one test.
fn dir(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn operant(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_operant-rs"))
        .args(args)
        .env_clear()
        .output()
        .unwrap()
}

fn run(output: &Path, args: &[&str]) -> Output {
    let mut all = vec!["run", "--output", output.to_str().unwrap()];
    all.extend(args);
    operant(&all)
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).unwrap()
}

fn assert_fails(out: &Output, code: i32, message: &str) {
    assert_eq!(out.status.code(), Some(code), "{}", stderr(out));
    assert!(stderr(out).contains(message), "{}", stderr(out));
    assert!(out.stdout.is_empty());
}

/// The log of the command equals the fixture, byte for byte.
fn check(name: &str, args: &[&str]) {
    let log = dir(name).join("log.txt");
    let out = run(&log, args);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(out.stdout.is_empty() && out.stderr.is_empty());
    let fixture = format!(
        "{}/tests/fixtures/okl/{name}.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    let (got, want) = (
        std::fs::read_to_string(&log).unwrap(),
        std::fs::read_to_string(fixture).unwrap(),
    );
    for (i, (g, w)) in got.lines().zip(want.lines()).enumerate() {
        assert_eq!(g, w, "{name}: line {}", i + 1);
    }
    assert_eq!(got, want, "{name}");
}

#[rustfmt::skip]
#[test]
fn writes_the_logs_of_operant_run() {
    check("fr3", &["--schedule", "FR3", "--exit-reinforcers", "5",
        "--virtual-rate-hz", "5.0", "--seed", "1"]);
    check("vi30", &["--schedule", r#"VI 30-s @algorithm("fleshler-hoffman", seed=7)"#,
        "--exit-time", "600", "--virtual-rate-hz", "1.0", "--seed", "2"]);
    check("conc", &["--schedule",
        r#"Conc(VI 30-s, VI 60-s, COD=2-s) @algorithm("fleshler-hoffman", seed=3)"#,
        "--exit-time", "600", "--virtual-rate-hz", "0.5", "--seed", "4"]);
    check("fttick", &["--schedule", "FT 0.3-s", "--exit-reinforcers", "4",
        "--virtual-rate-hz", "1.0", "--seed", "11"]);
    check("fi10", &["--schedule", "FI 10-s", "--exit-reinforcers", "10",
        "--virtual-rate-hz", "2.0", "--seed", "5"]);
    check("vr5", &["--schedule", r#"VR 5 @algorithm("fleshler-hoffman", seed=9)"#,
        "--exit-reinforcers", "20", "--virtual-rate-hz", "3.0", "--seed", "10"]);
    check("ext", &["--schedule", "EXT", "--exit-time", "60",
        "--virtual-rate-hz", "1.0", "--seed", "6"]);
    check("ft", &["--schedule", "FT 5-s", "--exit-reinforcers", "3",
        "--virtual-rate-hz", "0.2", "--seed", "8"]);
}

/// The default rate and seed, a quoted name, a longer reinforcer, and a
/// ceiling that cuts the session before its exit condition.
#[rustfmt::skip]
#[test]
fn cut() {
    check("cut", &["--schedule", r#"VI 10-s @algorithm("fleshler-hoffman", seed=4)"#,
        "--exit-reinforcers", "50", "--name", r#"cut "short""#,
        "--reinforcer-duration", "2", "--max-duration", "40",
        "--backend", "virtual", "--poll-interval", "0.01"]);
}

/// A program of several lines, read from a file. Its last newline is not part
/// of the program, as with `--schedule "$(cat FILE)"`, and its line ends may
/// be CRLF.
#[rustfmt::skip]
#[test]
fn lines() {
    let program = "@algorithm(\"fleshler-hoffman\", seed=5)\nLH = 2-s\nConc(VI 10-s, FR 5, COD=1-s)\n";
    let file = dir("lines_source").join("program.txt");
    for text in [program.to_string(), program.replace('\n', "\r\n")] {
        std::fs::write(&file, text).unwrap();
        check("lines", &["--schedule-file", file.to_str().unwrap(),
            "--exit-time", "60", "--virtual-rate-hz", "2", "--seed", "3"]);
    }
}

/// The session clock can overflow; that is not a ceiling.
#[rustfmt::skip]
#[test]
fn a_clock_that_overflows_does_not_stop_the_session() {
    let log = dir("overflow").join("log.txt");
    let args = ["--schedule", "FR3", "--exit-reinforcers", "3", "--reinforcer-duration", "1.5e308"];
    let out = run(&log, &args);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = std::fs::read_to_string(&log).unwrap();
    assert!(text.ends_with("inf	state_change	RUNNING	FINISHED
"), "{text}");
}

/// `EXT` in any position is a schedule.
#[test]
fn extinction_is_a_schedule() {
    let log = dir("extinction").join("log.txt");
    for schedule in [
        "EXT",
        "LH = 2-s\nEXT",
        "let a = EXT\na",
        "EXT @species(\"rat\")",
    ] {
        let _ = std::fs::remove_file(&log);
        let out = run(&log, &["--schedule", schedule, "--exit-time", "3"]);
        assert!(out.status.success(), "{schedule}: {}", stderr(&out));
    }
}

#[test]
fn parent_directories_are_created() {
    let log = dir("parents").join("a/b/log.txt");
    let out = run(&log, &["--schedule", "FR1", "--exit-reinforcers", "1"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(log.exists());
}

/// Exit status 2, and the log of an earlier run stays.
#[rustfmt::skip]
#[test]
fn wrong_arguments_leave_the_log_alone() {
    let log = dir("wrong").join("log.txt");
    std::fs::write(&log, "earlier").unwrap();
    for (args, message) in [
        (vec!["--schedule", "FR("], "error: line 1"),
        (vec!["--schedule", ""], "error: "),
        (vec!["--schedule", "Pctl(latency, 50)"], "no spec form"),
        (vec!["--schedule", "FR0"], "error: "),
        (vec!["--schedule", "LH = 2-s"], "no schedule"),
        (vec!["--schedule", "let a = EXT"], "no schedule"),
        (vec!["--schedule", "@algorithm(\"fleshler-hoffman\", seed=5)"], "no schedule"),
        (vec!["--schedule", "VI 10-s @algoritm(seed=3)"], "unknown annotation '@algoritm'"),
        (vec!["--schedule-file", "/nonexistent/x.txt"], "/nonexistent/x.txt"),
        (vec!["--schedule", "FR1", "--virtual-rate-hz", "0"], "rate"),
        (vec!["--schedule", "FR1", "--reinforcer-duration", "-1"], "duration"),
        (vec!["--schedule", "FR1", "--backend", "serial"], "serial"),
        (vec!["--schedule", "FR1", "--schedule-file", "x"], "--schedule-file"),
        (vec!["--schedule", "FR1", "--exit-time", "5"], "--exit-time"),
        (vec![], "--schedule"),
    ] {
        let mut all = args;
        all.extend(["--exit-reinforcers", "1"]);
        assert_fails(&run(&log, &all), 2, message);
    }
    for (exit, message) in [
        (vec![], "--exit-reinforcers"),
        (vec!["--exit-reinforcers", "0"], "--exit-reinforcers must be >= 1"),
        (vec!["--exit-time", "0"], "--exit-time must be"),
        (vec!["--exit-time", "nan"], "--exit-time must be"),
        (vec!["--exit-time", "inf"], "--exit-time must be"),
    ] {
        let mut all = vec!["--schedule", "FR1"];
        all.extend(exit);
        assert_fails(&run(&log, &all), 2, message);
    }
    assert_eq!(std::fs::read_to_string(&log).unwrap(), "earlier");
}

/// Exit status 1; what happened until then is in the log.
#[rustfmt::skip]
#[test]
fn a_session_that_does_not_finish() {
    let log = dir("unfinished").join("log.txt");
    let args = ["--schedule", "EXT", "--exit-reinforcers", "1", "--max-steps", "5"];
    assert_fails(&run(&log, &args), 1, "did not finish within 5 steps");
    let text = std::fs::read_to_string(&log).unwrap();
    assert_eq!(text.matches("\tresponse\t").count(), 5);
    assert!(!text.contains("FINISHED"));
}

/// Exit status 1, as the Python command does.
#[test]
fn an_existing_log_is_not_overwritten() {
    let log = dir("existing").join("log.txt");
    std::fs::write(&log, "earlier").unwrap();
    let out = run(&log, &["--schedule", "FR1", "--exit-reinforcers", "1"]);
    assert_fails(&out, 1, "is not empty");
    assert_eq!(std::fs::read_to_string(&log).unwrap(), "earlier");

    std::fs::write(&log, "").unwrap();
    let out = run(&log, &["--schedule", "FR1", "--exit-reinforcers", "1"]);
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn a_log_that_cannot_be_written() {
    let path = dir("unwritable");
    let out = run(&path, &["--schedule", "FR1", "--exit-reinforcers", "1"]);
    assert_fails(&out, 1, path.to_str().unwrap());
}

/// With `--exit-time` the step limit follows from the rate, so a session that
/// takes more than a million steps still ends by time.
#[rustfmt::skip]
#[test]
fn the_step_limit_follows_the_exit_time() {
    let log = dir("long").join("log.txt");
    let args = ["--schedule", "EXT", "--exit-time", "11000", "--virtual-rate-hz", "100"];
    let out = run(&log, &args);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = std::fs::read_to_string(&log).unwrap();
    assert!(text.ends_with("state_change\tRUNNING\tFINISHED\n"));
}

#[test]
fn help() {
    let out = operant(&["run", "--help"]);
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    for option in [
        "--schedule",
        "--output",
        "--exit-reinforcers",
        "--max-duration",
    ] {
        assert!(text.contains(option), "{text}");
    }
}
