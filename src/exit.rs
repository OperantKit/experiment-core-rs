/// When a session ends. Times are seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ExitCondition {
    /// After this many reinforcers.
    ReinforcementCount(u64),
    /// After this much time from the first event of the session.
    TimeLimit(f64),
    /// After this many trials and the reinforcer of the last one. Only for
    /// sessions of trials: [`run_trials`](crate::run_trials) and the like.
    TrialCount(u64),
}

impl ExitCondition {
    /// What the log of a phase says ended it.
    pub(crate) fn ended_by(self) -> &'static str {
        match self {
            ExitCondition::ReinforcementCount(_) => "reinforcers",
            ExitCondition::TimeLimit(_) => "time",
            ExitCondition::TrialCount(_) => "trials",
        }
    }
}
