/// When a session ends. Times are seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ExitCondition {
    /// After this many reinforcers.
    ReinforcementCount(u64),
    /// After this much time from the first event of the session.
    TimeLimit(f64),
}
