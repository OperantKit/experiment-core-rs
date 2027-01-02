use crate::error::SessionError;
use crate::ln::ln;
use contingency::helpers::py_random::PyRandom;

/// A clock that moves only when told to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ManualClock {
    now: f64,
}

impl ManualClock {
    /// A clock that shows `now`.
    pub fn new(now: f64) -> Self {
        ManualClock { now }
    }

    /// The time it shows, in seconds.
    pub fn now(&self) -> f64 {
        self.now
    }

    /// Move it forward and return the new time.
    pub fn advance(&mut self, seconds: f64) -> f64 {
        self.now += seconds;
        self.now
    }
}

/// How the virtual subject responds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SubjectConfig {
    /// Mean responses per second on each operandum.
    pub rate_hz: f64,
    /// Seed of the first operandum; the next ones use `seed + 1`, `seed + 2`, ...
    pub seed: u64,
}

/// A Poisson responder: inter-response times are exponential with mean
/// `1 / rate_hz`. The same seed gives the same times as Python's
/// `random.Random(seed)`.
pub struct VirtualSubject {
    rate_hz: f64,
    rng: PyRandom,
}

impl VirtualSubject {
    /// `rate_hz` must be finite and above 0.
    pub fn new(rate_hz: f64, seed: u64) -> Result<Self, SessionError> {
        check_rate(rate_hz)?;
        Ok(VirtualSubject {
            rate_hz,
            rng: PyRandom::from_seed(seed),
        })
    }

    /// The next inter-response time.
    pub fn next_irt(&mut self) -> f64 {
        -ln(1.0 - self.rng.random()) / self.rate_hz
    }
}

pub(crate) fn check_rate(rate_hz: f64) -> Result<(), SessionError> {
    if rate_hz.is_finite() && rate_hz > 0.0 {
        return Ok(());
    }
    Err(SessionError::Config(format!(
        "the response rate must be finite and above 0, got {rate_hz}"
    )))
}

/// Independent responders, one per operandum.
pub struct MultiVirtualSubject {
    subjects: Vec<VirtualSubject>,
    next_times: Vec<f64>,
    elapsed: f64,
}

impl MultiVirtualSubject {
    /// One responder per operandum; `n` must be at least 1.
    pub fn new(config: &SubjectConfig, n: usize) -> Result<Self, SessionError> {
        if n == 0 {
            return Err(SessionError::Config("there are no operanda".into()));
        }
        let mut subjects = Vec::with_capacity(n);
        for i in 0..n as u64 {
            let seed = config.seed.checked_add(i).ok_or_else(|| {
                SessionError::Config("the seed of an operandum exceeds 64 bits".into())
            })?;
            subjects.push(VirtualSubject::new(config.rate_hz, seed)?);
        }
        let next_times = subjects.iter_mut().map(VirtualSubject::next_irt).collect();
        Ok(MultiVirtualSubject {
            subjects,
            next_times,
            elapsed: 0.0,
        })
    }

    /// The operandum of the next response and the time until it. At the same
    /// time the lower number comes first.
    pub fn next_event(&mut self) -> (usize, f64) {
        let mut idx = 0;
        for i in 1..self.next_times.len() {
            if self.next_times[i] < self.next_times[idx] {
                idx = i;
            }
        }
        let next = self.next_times[idx];
        // The clock gets differences, not absolute times, so that its rounding
        // is that of repeated addition.
        let delta = (next - self.elapsed).max(0.0);
        self.elapsed = next;
        self.next_times[idx] = next + self.subjects[idx].next_irt();
        (idx, delta)
    }

    /// Shift every response by the duration of a reinforcer: the subject does
    /// not respond meanwhile.
    pub fn freeze_for_reinforcer(&mut self, duration: f64) {
        self.elapsed += duration;
        for t in &mut self.next_times {
            *t += duration;
        }
    }
}
