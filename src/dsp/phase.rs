use super::NonFiniteFrequency;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Phase {
    phase: f64,
}

impl Phase {
    pub const fn new() -> Self {
        Self { phase: 0.0 }
    }

    pub const fn phase(&self) -> f64 {
        self.phase
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
    }

    pub fn next_sample(
        &mut self,
        frequency: f64,
        sample_rate: u32,
    ) -> Result<f64, NonFiniteFrequency> {
        self.next_sample_with_reset(false, frequency, sample_rate)
    }

    pub fn next_sample_with_reset(
        &mut self,
        reset: bool,
        frequency: f64,
        sample_rate: u32,
    ) -> Result<f64, NonFiniteFrequency> {
        if !frequency.is_finite() {
            return Err(NonFiniteFrequency);
        }

        let output = if reset { 0.0 } else { self.phase };
        let phase_step = frequency / f64::from(sample_rate);
        self.phase = (output + phase_step).rem_euclid(1.0);
        Ok(output)
    }
}
