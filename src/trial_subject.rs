use crate::error::SessionError;
use crate::virtual_subject::check_rate;
use contingency::helpers::py_random::PyRandom;

/// How the virtual subject of a session of trials responds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrialSubjectConfig {
    /// Probability of being correct on a trial, from 0 to 1.
    pub accuracy: f64,
    /// Rate of the exponential distribution of the latencies, per second.
    pub rate_hz: f64,
    /// Seed of its draws.
    pub seed: u64,
}

/// A subject that is correct on a set proportion of trials.
///
/// Each trial is correct with the same probability, independently of the
/// others: there is no learning, no preference for a position and no effect of
/// the stimuli or of the retention interval. The same seed gives the same draws
/// as the `TrialSubject` of the Python package experiment-io.
pub struct TrialSubject {
    accuracy: f64,
    rate_hz: f64,
    rng: PyRandom,
}

impl TrialSubject {
    /// An error if the accuracy is not from 0 to 1, or the rate not finite and
    /// above 0.
    pub fn new(config: &TrialSubjectConfig) -> Result<Self, SessionError> {
        if !(0.0..=1.0).contains(&config.accuracy) {
            return Err(SessionError::Config(format!(
                "the accuracy of the subject must be from 0 to 1, got {}",
                config.accuracy
            )));
        }
        check_rate(config.rate_hz)?;
        Ok(TrialSubject {
            accuracy: config.accuracy,
            rate_hz: config.rate_hz,
            rng: PyRandom::from_seed(config.seed),
        })
    }

    /// The comparison chosen among `comparisons`, at least 2, of which
    /// `correct` is the correct one. On an error each of the others is equally
    /// likely.
    pub fn choose(&mut self, comparisons: usize, correct: usize) -> usize {
        if self.is_correct() {
            return correct;
        }
        let other = self.rng.randbelow(comparisons as u64 - 1) as usize;
        other + usize::from(other >= correct)
    }

    /// Whether it responds on a Go trial, or on a NoGo trial. Responding is
    /// correct on the one and withholding on the other.
    pub fn responds(&mut self, go: bool) -> bool {
        self.is_correct() == go
    }

    /// The time to a response. The distribution is cut at `window`, which can
    /// be infinite, so no response is lost to the end of the trial and the
    /// accuracy stays the proportion correct.
    pub fn latency(&mut self, window: f64) -> f64 {
        let reach = -(-self.rate_hz * window).exp_m1();
        loop {
            let t = -(-self.rng.random() * reach).ln_1p() / self.rate_hz;
            if 0.0 < t && t < window {
                return t;
            }
        }
    }

    fn is_correct(&mut self) -> bool {
        self.rng.random() < self.accuracy
    }
}
