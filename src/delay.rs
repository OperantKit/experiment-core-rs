/// Discounts the strength of a reinforcer by its delay from the response that
/// produced it: `exp(-k * delay)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DelayFunction {
    /// Decay rate per second.
    pub base_k: f64,
    /// Factor on the rate when a stimulus fills the delay.
    pub signal_factor: f64,
    /// Factor on the rate for one individual.
    pub individual_sensitivity: f64,
}

impl Default for DelayFunction {
    fn default() -> Self {
        DelayFunction {
            base_k: 0.5,
            signal_factor: 0.5,
            individual_sensitivity: 1.0,
        }
    }
}

impl DelayFunction {
    /// Strength after `delay` seconds, within 0 and 1.
    pub fn potency(&self, delay: f64, signaled: bool) -> f64 {
        let mut k = self.base_k * self.individual_sensitivity;
        if signaled {
            k *= self.signal_factor;
        }
        (-k * delay).exp().clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn potency_falls_with_delay_and_less_when_signaled() {
        let f = DelayFunction::default();
        assert_eq!(f.potency(0.0, false), 1.0);
        assert_eq!(f.potency(0.5, false), 0.7788007830714049);
        assert_eq!(f.potency(1.0, true), 0.7788007830714049);
        assert_eq!(f.potency(-1.0, false), 1.0);
    }
}
