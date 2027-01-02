use contingency::ContingencyError;
use session_recorder::OklError;
use std::fmt;

/// What can go wrong while setting up or running a session.
#[derive(Debug)]
#[non_exhaustive]
pub enum SessionError {
    /// A setting is out of range.
    Config(String),
    /// The schedule spec is malformed, or the schedule rejected a step.
    Schedule(ContingencyError),
    /// A response names an operandum that the session does not have.
    Operandum(String),
    /// A call that does not fit the state of the session or its phases.
    State(String),
    /// The apparatus did not do what was asked, or reported something that the
    /// session cannot record.
    Apparatus(String),
    /// The log could not be written.
    Log(OklError),
    /// The exit condition was not met within the step limit.
    NotFinished {
        /// The limit.
        max_steps: u64,
    },
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SessionError::Config(m)
            | SessionError::Operandum(m)
            | SessionError::State(m)
            | SessionError::Apparatus(m) => f.write_str(m),
            SessionError::Schedule(e) => write!(f, "{e}"),
            SessionError::Log(e) => write!(f, "{e}"),
            SessionError::NotFinished { max_steps } => {
                write!(f, "the session did not finish within {max_steps} steps")
            }
        }
    }
}

impl std::error::Error for SessionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SessionError::Schedule(e) => Some(e),
            SessionError::Log(e) => Some(e),
            _ => None,
        }
    }
}

impl From<ContingencyError> for SessionError {
    fn from(e: ContingencyError) -> Self {
        SessionError::Schedule(e)
    }
}

impl From<OklError> for SessionError {
    fn from(e: OklError) -> Self {
        SessionError::Log(e)
    }
}
