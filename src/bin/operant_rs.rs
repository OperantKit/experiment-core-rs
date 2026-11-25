//! `operant-rs run`: a session from contingency-dsl text to an OKL v1 log.

use clap::{Args, Parser, Subcommand, ValueEnum};
use contingency::dsl::{check_annotations, spec_from_dsl_str};
use experiment_core::{run_session, ExitCondition, RunOptions, Session, SubjectConfig};
use serde_json::Value;
use session_recorder::Value as Meta;
use std::fmt::Display;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Steps allowed with `--exit-reinforcers` when `--max-steps` is not given. It
/// ends a schedule that never delivers a reinforcer (for example EXT).
const REINFORCER_EXIT_MAX_STEPS: u64 = 1_000_000;

/// Exit status for a wrong argument; clap uses the same.
const USAGE: u8 = 2;
/// Exit status for a session that failed after its log was opened.
const FAILED: u8 = 1;

/// Run an OperantKit session of a contingency-dsl schedule with a virtual
/// subject.
#[derive(Parser)]
#[command(name = "operant-rs")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run a session and write an OKL v1 log.
    Run(RunArgs),
}

#[derive(Args)]
#[command(group = clap::ArgGroup::new("source").required(true))]
#[command(group = clap::ArgGroup::new("exit").required(true))]
struct RunArgs {
    /// contingency-dsl source, e.g. "FR3" or "Conc(VI30s, VI60s)".
    #[arg(long, value_name = "DSL", group = "source", allow_hyphen_values = true)]
    schedule: Option<String>,

    /// File with contingency-dsl source, with LF or CRLF line ends. Newlines at
    /// its end are dropped.
    #[arg(long, value_name = "FILE", group = "source")]
    schedule_file: Option<PathBuf>,

    /// OKL v1 output path (.txt; parents created on demand). An existing file
    /// must be empty.
    #[arg(long, value_name = "PATH")]
    output: PathBuf,

    /// Session name written to the header.
    #[arg(long, default_value = "session", allow_hyphen_values = true)]
    name: String,

    /// Stop after N reinforcers have been delivered.
    #[arg(long, value_name = "N", group = "exit")]
    exit_reinforcers: Option<u64>,

    /// Stop after SECONDS of session time have elapsed.
    #[arg(long, value_name = "SECONDS", group = "exit")]
    exit_time: Option<f64>,

    /// Where responses come from.
    #[arg(long, value_enum, default_value_t = Backend::Virtual)]
    backend: Backend,

    /// Poisson response rate of the virtual subject (Hz).
    #[arg(
        long,
        value_name = "HZ",
        default_value_t = 1.0,
        allow_negative_numbers = true
    )]
    virtual_rate_hz: f64,

    /// RNG seed for the virtual subject only. Seed VI/VR/VT schedule values with
    /// the DSL annotation @algorithm(seed=...).
    #[arg(long, default_value_t = 0)]
    seed: u64,

    /// Seconds the reinforcer is held active per delivery.
    #[arg(
        long,
        value_name = "SECONDS",
        default_value_t = 0.5,
        allow_negative_numbers = true
    )]
    reinforcer_duration: f64,

    /// Accepted as in `operant run`; the virtual subject leaves no idle time to
    /// wait in.
    #[arg(
        long,
        value_name = "SECONDS",
        default_value_t = 0.001,
        allow_negative_numbers = true
    )]
    poll_interval: f64,

    /// Cap on session-loop steps (one per response or reinforcer delivery).
    /// Default: derived from --exit-time, or 1,000,000 with --exit-reinforcers.
    #[arg(long, value_name = "N")]
    max_steps: Option<u64>,

    /// Stop after SECONDS on the session clock, finished or not.
    #[arg(long, value_name = "SECONDS", allow_negative_numbers = true)]
    max_duration: Option<f64>,
}

#[derive(Clone, Copy, ValueEnum)]
enum Backend {
    /// A seeded Poisson subject on a simulated clock.
    Virtual,
}

/// The log file, opened at the first write, so that a wrong argument leaves
/// the path alone.
struct LogFile<'a> {
    path: &'a Path,
    file: Option<BufWriter<File>>,
}

impl LogFile<'_> {
    fn open(&self) -> io::Result<File> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.path)?;
        if file.metadata()?.len() > 0 {
            return Err(io::Error::other(
                "the file is not empty; write to a fresh path",
            ));
        }
        Ok(file)
    }
}

impl Write for LogFile<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.file.is_none() {
            let file = self
                .open()
                .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", self.path.display())))?;
            self.file = Some(BufWriter::new(file));
        }
        self.file.as_mut().expect("opened above").write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.as_mut().map_or(Ok(()), BufWriter::flush)
    }
}

type Failure = (u8, String);

fn usage(message: impl Display) -> Failure {
    (USAGE, message.to_string())
}

fn source(args: &RunArgs) -> Result<String, Failure> {
    if let Some(path) = &args.schedule_file {
        let text =
            fs::read_to_string(path).map_err(|e| usage(format!("{}: {e}", path.display())))?;
        return Ok(text
            .replace("\r\n", "\n")
            .trim_end_matches('\n')
            .to_string());
    }
    Ok(args.schedule.clone().expect("clap requires one of the two"))
}

/// The spec of the schedule in `dsl`.
fn spec(dsl: &str) -> Result<Value, Failure> {
    check_annotations(dsl).map_err(usage)?;
    let spec = spec_from_dsl_str(dsl).map_err(usage)?;
    // Text with declarations but no schedule reads as EXT. Only such text takes
    // a schedule after it.
    if spec_from_dsl_str(&format!("{dsl}\nEXT")).is_ok() {
        return Err(usage("the program has no schedule"));
    }
    Ok(spec)
}

fn exit_condition(args: &RunArgs) -> Result<ExitCondition, Failure> {
    if let Some(n) = args.exit_reinforcers {
        if n < 1 {
            return Err(usage("--exit-reinforcers must be >= 1"));
        }
        return Ok(ExitCondition::ReinforcementCount(n));
    }
    let seconds = args.exit_time.expect("clap requires one of the two");
    if !(seconds.is_finite() && seconds > 0.0) {
        return Err(usage("--exit-time must be finite and > 0"));
    }
    Ok(ExitCondition::TimeLimit(seconds))
}

/// Each response takes a step and each reinforcer one more, so a session takes
/// at most two steps per response. With a time limit the number of responses is
/// Poisson; the cap is ten standard deviations above its mean.
fn max_steps(args: &RunArgs, exit: ExitCondition, operanda: usize) -> u64 {
    match (args.max_steps, exit) {
        (Some(n), _) => n,
        (None, ExitCondition::ReinforcementCount(_)) => REINFORCER_EXIT_MAX_STEPS,
        (None, ExitCondition::TimeLimit(seconds)) => {
            let mean = args.virtual_rate_hz.max(0.0) * operanda as f64 * seconds;
            // The cast saturates.
            ((mean + 10.0 * mean.sqrt() + 100.0).ceil() as u64).saturating_mul(2)
        }
    }
}

fn run(args: &RunArgs) -> Result<(), Failure> {
    let dsl = source(args)?;
    let spec = spec(&dsl)?;
    let exit = exit_condition(args)?;
    let operanda = Session::new(&spec, Some(exit))
        .map_err(usage)?
        .operandum_count();
    let options = RunOptions {
        session_name: args.name.clone(),
        reinforcer_duration: args.reinforcer_duration,
        max_steps: max_steps(args, exit, operanda),
        max_duration: args.max_duration,
        meta: vec![
            ("dsl".to_string(), Meta::Str(dsl)),
            ("decision".to_string(), Meta::Str("host".to_string())),
        ],
    };
    let subject = SubjectConfig {
        rate_hz: args.virtual_rate_hz,
        seed: args.seed,
    };
    let mut log = LogFile {
        path: &args.output,
        file: None,
    };
    let result = run_session(&spec, exit, &subject, &options, &mut log);
    let flushed = log.flush();
    match result {
        Err(e @ experiment_core::SessionError::Log(_)) => Err((FAILED, e.to_string())),
        Err(e) if log.file.is_none() => Err(usage(e)),
        Err(e) => Err((FAILED, e.to_string())),
        Ok(()) => flushed.map_err(|e| (FAILED, format!("{}: {e}", args.output.display()))),
    }
}

fn main() -> ExitCode {
    let Command::Run(args) = Cli::parse().command;
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err((status, message)) => {
            eprintln!("operant-rs: error: {message}");
            ExitCode::from(status)
        }
    }
}
