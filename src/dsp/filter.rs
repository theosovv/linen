use core::f64;
use std::{error::Error, fmt};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OnePoleLowpass {
    history: f64,
}

impl OnePoleLowpass {
    pub const fn new() -> Self {
        Self { history: 0.0 }
    }

    pub const fn history(&self) -> f64 {
        self.history
    }

    pub fn reset(&mut self) {
        self.history = 0.0;
    }

    pub fn next_sample(
        &mut self,
        input: f32,
        cutoff: f32,
        sample_rate: u32,
    ) -> Result<f32, NonFiniteState> {
        if !input.is_finite() || !cutoff.is_finite() {
            return Err(NonFiniteState);
        }

        let input = f64::from(input);
        let cutoff = f64::from(cutoff);
        let sample_rate = f64::from(sample_rate);
        let nyquist = sample_rate / 2.0;
        let (output, next_history) = if cutoff <= 0.0 {
            (0.0, 0.0)
        } else if cutoff >= nyquist {
            (input, 0.0)
        } else {
            let coefficient = 1.0 - (-2.0 * f64::consts::PI * cutoff / sample_rate).exp();
            let output = self.history + coefficient * (input - self.history);

            (output, output)
        };

        let sample = output as f32;

        if !output.is_finite() || !next_history.is_finite() || !sample.is_finite() {
            return Err(NonFiniteState);
        }

        self.history = next_history;

        Ok(sample)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BiquadLowpass {
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

impl BiquadLowpass {
    pub const fn new() -> Self {
        Self {
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    pub const fn history(&self) -> [f64; 4] {
        [self.x1, self.x2, self.y1, self.y2]
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    pub fn next_sample(
        &mut self,
        input: f32,
        cutoff: f32,
        q: f32,
        sample_rate: u32,
    ) -> Result<f32, NonFiniteState> {
        if !input.is_finite() || !cutoff.is_finite() || !q.is_finite() {
            return Err(NonFiniteState);
        }

        let input = f64::from(input);
        let cutoff = f64::from(cutoff);
        let q = f64::from(q).max(f64::from(f32::EPSILON));
        let sample_rate = f64::from(sample_rate);
        let nyquist = sample_rate / 2.0;
        let (output, next_history) = if cutoff <= 0.0 {
            (0.0, [0.0, 0.0, 0.0, 0.0])
        } else if cutoff >= nyquist {
            (input, [0.0, 0.0, 0.0, 0.0])
        } else {
            let w0 = 2.0 * f64::consts::PI * cutoff / sample_rate;
            let alpha = w0.sin() / (2.0 * q);
            let cos_w0 = w0.cos();
            let a0 = 1.0 + alpha;
            let b0 = ((1.0 - cos_w0) / 2.0) / a0;
            let b1 = (1.0 - cos_w0) / a0;
            let b2 = b0;
            let a1 = (-2.0 * cos_w0) / a0;
            let a2 = (1.0 - alpha) / a0;
            let output = b0 * input + b1 * self.x1 + b2 * self.x2 - a1 * self.y1 - a2 * self.y2;
            let next_history = [input, self.x1, output, self.y1];

            (output, next_history)
        };

        let sample = output as f32;

        if !output.is_finite()
            || !sample.is_finite()
            || next_history.iter().any(|value| !value.is_finite())
        {
            return Err(NonFiniteState);
        }

        *self = Self {
            x1: next_history[0],
            x2: next_history[1],
            y1: next_history[2],
            y2: next_history[3],
        };

        Ok(sample)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NonFiniteState;

impl fmt::Display for NonFiniteState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("audio input, parameter, or state must be finite")
    }
}

impl Error for NonFiniteState {}
