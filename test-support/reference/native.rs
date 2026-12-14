#![allow(dead_code)]

use std::{error::Error, f64::consts::PI, fmt};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sine {
    phase: f64,
}

impl Sine {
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
    ) -> Result<f32, NonFiniteFrequency> {
        if !frequency.is_finite() {
            return Err(NonFiniteFrequency);
        }
        let sample = f64::sin((2.0 * PI) * self.phase);
        self.phase = (self.phase + frequency / (sample_rate as f64)).rem_euclid(1.0);
        Ok(sample as f32)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Phasor {
    phase: f64,
}

impl Phasor {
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
    ) -> Result<f32, NonFiniteFrequency> {
        if !frequency.is_finite() {
            return Err(NonFiniteFrequency);
        }
        let sample = self.phase as f32;
        self.phase = (self.phase + frequency / f64::from(sample_rate)).rem_euclid(1.0);
        Ok(sample)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saw {
    phase: f64,
}

impl Saw {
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
    ) -> Result<f32, NonFiniteFrequency> {
        if !frequency.is_finite() {
            return Err(NonFiniteFrequency);
        }
        let sample = (2.0 * self.phase - 1.0) as f32;
        self.phase = (self.phase + frequency / f64::from(sample_rate)).rem_euclid(1.0);
        Ok(sample)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Square {
    phase: f64,
}

impl Square {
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
    ) -> Result<f32, NonFiniteFrequency> {
        if !frequency.is_finite() {
            return Err(NonFiniteFrequency);
        }
        let sample = if self.phase < 0.5 { 1.0_f32 } else { -1.0_f32 };
        self.phase = (self.phase + frequency / f64::from(sample_rate)).rem_euclid(1.0);
        Ok(sample)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Triangle {
    phase: f64,
}

impl Triangle {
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
    ) -> Result<f32, NonFiniteFrequency> {
        if !frequency.is_finite() {
            return Err(NonFiniteFrequency);
        }
        let sample = if self.phase < 0.5 {
            (4.0 * self.phase - 1.0) as f32
        } else {
            (3.0 - 4.0 * self.phase) as f32
        };
        self.phase = (self.phase + frequency / f64::from(sample_rate)).rem_euclid(1.0);
        Ok(sample)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SawPolyblep {
    phase: f64,
}

impl SawPolyblep {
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
    ) -> Result<f32, NonFiniteFrequency> {
        if !frequency.is_finite() {
            return Err(NonFiniteFrequency);
        }
        let phase_step = frequency / sample_rate as f64;
        let t = self.phase;
        let sample = 2.0 * t - 1.0 - poly_blep(t, phase_step.abs());
        self.phase = (self.phase + phase_step).rem_euclid(1.0);
        Ok(sample as f32)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SquarePolyblep {
    phase: f64,
}

impl SquarePolyblep {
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
    ) -> Result<f32, NonFiniteFrequency> {
        if !frequency.is_finite() {
            return Err(NonFiniteFrequency);
        }
        let phase_step = frequency / sample_rate as f64;
        let dt = phase_step.abs();
        let t = self.phase;
        let naive = if t < 0.5 { 1.0 } else { -1.0 };
        let shifted = if t < 0.5 { t + 0.5 } else { t - 0.5 };
        let sample = naive + poly_blep(t, dt) - poly_blep(shifted, dt);
        self.phase = (self.phase + phase_step).rem_euclid(1.0);
        Ok(sample as f32)
    }
}

fn poly_blep(t: f64, dt: f64) -> f64 {
    if dt == 0.0 || dt > 0.5 {
        0.0
    } else if t < dt {
        let x = t / dt;
        2.0 * x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + 2.0 * x + 1.0
    } else {
        0.0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Noise {
    initial_seed: u64,
    state: u64,
}

impl Noise {
    pub const fn new(seed: u64) -> Self {
        Self {
            initial_seed: seed,
            state: seed,
        }
    }

    pub const fn initial_seed(&self) -> u64 {
        self.initial_seed
    }

    pub const fn state(&self) -> u64 {
        self.state
    }

    pub fn reset(&mut self) {
        self.state = self.initial_seed;
    }

    pub fn next_sample(&mut self) -> f32 {
        self.state = self.state.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^= z >> 31;
        (z >> 40) as f32 / 8_388_608.0 - 1.0
    }
}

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
            let coefficient = 1.0 - (-2.0 * PI * cutoff / sample_rate).exp();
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
            (0.0, [0.0; 4])
        } else if cutoff >= nyquist {
            (input, [0.0; 4])
        } else {
            let w0 = 2.0 * PI * cutoff / sample_rate;
            let alpha = w0.sin() / (2.0 * q);
            let cos_w0 = w0.cos();
            let a0 = 1.0 + alpha;
            let b0 = ((1.0 - cos_w0) / 2.0) / a0;
            let b1 = (1.0 - cos_w0) / a0;
            let b2 = b0;
            let a1 = (-2.0 * cos_w0) / a0;
            let a2 = (1.0 - alpha) / a0;
            let output = b0 * input + b1 * self.x1 + b2 * self.x2 - a1 * self.y1 - a2 * self.y2;
            (output, [input, self.x1, output, self.y1])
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
pub struct NonFiniteFrequency;

impl fmt::Display for NonFiniteFrequency {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("oscillator frequency must be finite")
    }
}

impl Error for NonFiniteFrequency {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NonFinitePosition;

impl fmt::Display for NonFinitePosition {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("pan position must be finite")
    }
}

impl Error for NonFinitePosition {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NonFiniteState;

impl fmt::Display for NonFiniteState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("audio input, parameter, or state must be finite")
    }
}

impl Error for NonFiniteState {}

pub fn pan(input: f32, position: f32) -> Result<[f32; 2], NonFinitePosition> {
    if !position.is_finite() {
        return Err(NonFinitePosition);
    }
    let p = position.clamp(-1.0, 1.0);
    let angle = (p + 1.0) * PI as f32 / 4.0;
    let left = input * f32::cos(angle);
    let right = input * f32::sin(angle);
    Ok([left, right])
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OscillatorKind {
    Sine,
    Phasor,
    Saw,
    Square,
    Triangle,
    SawPolyblep,
    SquarePolyblep,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Oscillator {
    Sine(Sine),
    Phasor(Phasor),
    Saw(Saw),
    Square(Square),
    Triangle(Triangle),
    SawPolyblep(SawPolyblep),
    SquarePolyblep(SquarePolyblep),
}

impl Oscillator {
    pub const fn new(kind: OscillatorKind) -> Self {
        match kind {
            OscillatorKind::Sine => Self::Sine(Sine::new()),
            OscillatorKind::Phasor => Self::Phasor(Phasor::new()),
            OscillatorKind::Saw => Self::Saw(Saw::new()),
            OscillatorKind::Square => Self::Square(Square::new()),
            OscillatorKind::Triangle => Self::Triangle(Triangle::new()),
            OscillatorKind::SawPolyblep => Self::SawPolyblep(SawPolyblep::new()),
            OscillatorKind::SquarePolyblep => Self::SquarePolyblep(SquarePolyblep::new()),
        }
    }

    pub fn next_sample(
        &mut self,
        frequency: f64,
        sample_rate: u32,
    ) -> Result<f32, NonFiniteFrequency> {
        match self {
            Self::Sine(state) => state.next_sample(frequency, sample_rate),
            Self::Phasor(state) => state.next_sample(frequency, sample_rate),
            Self::Saw(state) => state.next_sample(frequency, sample_rate),
            Self::Square(state) => state.next_sample(frequency, sample_rate),
            Self::Triangle(state) => state.next_sample(frequency, sample_rate),
            Self::SawPolyblep(state) => state.next_sample(frequency, sample_rate),
            Self::SquarePolyblep(state) => state.next_sample(frequency, sample_rate),
        }
    }

    pub const fn phase(&self) -> f64 {
        match self {
            Self::Sine(state) => state.phase(),
            Self::Phasor(state) => state.phase(),
            Self::Saw(state) => state.phase(),
            Self::Square(state) => state.phase(),
            Self::Triangle(state) => state.phase(),
            Self::SawPolyblep(state) => state.phase(),
            Self::SquarePolyblep(state) => state.phase(),
        }
    }

    pub fn reset(&mut self) {
        match self {
            Self::Sine(state) => state.reset(),
            Self::Phasor(state) => state.reset(),
            Self::Saw(state) => state.reset(),
            Self::Square(state) => state.reset(),
            Self::Triangle(state) => state.reset(),
            Self::SawPolyblep(state) => state.reset(),
            Self::SquarePolyblep(state) => state.reset(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReferenceDelay {
    buffer: Vec<f32>,
    cursor: usize,
}

impl ReferenceDelay {
    pub fn new(frames: usize) -> Self {
        Self {
            buffer: vec![0.0; frames],
            cursor: 0,
        }
    }

    pub fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.cursor = 0;
    }

    pub fn next_sample(&mut self, input: f32) -> f32 {
        let output = self.buffer[self.cursor];
        self.buffer[self.cursor] = input;
        self.cursor = (self.cursor + 1) % self.buffer.len();
        output
    }
}
