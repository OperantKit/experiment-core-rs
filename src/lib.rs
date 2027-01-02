//! Runs reinforcement sessions: the states of a session, its exit condition, a
//! virtual subject, phases with their stimuli, and an OKL v1 log of everything
//! that happened.
//!
//! The schedule comes as a spec and runs on `contingency`; the log is written
//! by `session_recorder`. With the same spec, subject, seed and platform the log
//! is the reference for the Python `operantkit-py run` command.
//!
//! ```
//! use experiment_core::{run_session, ExitCondition, RunOptions, SubjectConfig};
//! use serde_json::json;
//!
//! # fn main() -> Result<(), experiment_core::SessionError> {
//! let spec = json!({"type": "FR", "params": {"n": 3}});
//! let subject = SubjectConfig { rate_hz: 5.0, seed: 1 };
//! let mut log = Vec::new();
//! run_session(
//!     &spec,
//!     ExitCondition::ReinforcementCount(5),
//!     &subject,
//!     &RunOptions::default(),
//!     &mut log,
//! )?;
//! assert!(log.starts_with(b"# OKL v1\n"));
//! # Ok(())
//! # }
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[cfg(doctest)]
#[doc = include_str!("../docs/en/library.md")]
struct LibraryDoctests;

#[cfg(doctest)]
#[doc = include_str!("../docs/ja/library.md")]
struct LibraryJaDoctests;

mod delay;
mod drive;
mod error;
mod exit;
mod ln;
mod phase_sink;
mod phases;
#[cfg(feature = "dsl")]
mod program;
mod runner;
mod session;
mod trial_subject;
mod trials;
mod trials_on;
mod virtual_subject;
#[cfg(all(feature = "wasm", target_arch = "wasm32"))]
mod wasm;

pub use delay::DelayFunction;
pub use drive::{run_session, run_virtual, RunOptions, VirtualOperanda};
pub use error::SessionError;
pub use exit::ExitCondition;
pub use phase_sink::PhaseSink;
pub use phases::{run_phases, Phase};
#[cfg(feature = "dsl")]
pub use program::{program_meta, run_program, spec_from_program, ProgramOptions};
pub use runner::{PhaseSpan, SessionRunner};
pub use session::Session;
pub use trial_subject::{TrialSubject, TrialSubjectConfig};
pub use trials::run_trials;
pub use trials_on::{run_trials_on, StimulusOutput, TrialSetup};
pub use virtual_subject::{ManualClock, MultiVirtualSubject, SubjectConfig, VirtualSubject};
