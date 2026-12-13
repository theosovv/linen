#![allow(dead_code)]

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Primitive {
    F32(f32),
    F64(f64),
    U64(u64),
}

impl Primitive {
    fn is_valid(self) -> bool {
        match self {
            Self::F32(value) => value.is_finite(),
            Self::F64(value) => value.is_finite(),
            Self::U64(_) => true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct NaiveGroup {
    initial: Vec<Primitive>,
    current: Vec<Primitive>,
}

impl NaiveGroup {
    pub fn new(initial: Vec<Primitive>) -> Self {
        Self {
            current: initial.clone(),
            initial,
        }
    }

    pub fn current(&self) -> &[Primitive] {
        &self.current
    }

    pub fn reset(&mut self) {
        self.current.clone_from(&self.initial);
    }

    pub fn commit(&mut self, outputs: &[Primitive], next: &[Primitive]) -> Result<(), ()> {
        if outputs.iter().any(|value| !value.is_valid())
            || next.iter().any(|value| !value.is_valid())
            || next.len() != self.current.len()
        {
            return Err(());
        }
        for (current, next) in self.current.iter_mut().zip(next.iter().copied()) {
            *current = next;
        }
        Ok(())
    }
}

pub fn biquad_sample(
    history: &mut [f64; 4],
    input: f32,
    cutoff: f32,
    q: f32,
    sample_rate: u32,
) -> Result<f32, ()> {
    if !input.is_finite() || !cutoff.is_finite() || !q.is_finite() {
        return Err(());
    }

    let input64 = f64::from(input);
    let cutoff64 = f64::from(cutoff);
    let q64 = f64::from(q).max(f64::from(f32::EPSILON));
    let rate = f64::from(sample_rate);
    let nyquist = rate / 2.0;
    let [x1, x2, y1, y2] = *history;
    let (output, next) = if cutoff64 <= 0.0 {
        (0.0, [0.0; 4])
    } else if cutoff64 >= nyquist {
        (input64, [0.0; 4])
    } else {
        let w0 = 2.0 * std::f64::consts::PI * cutoff64 / rate;
        let alpha = w0.sin() / (2.0 * q64);
        let cos_w0 = w0.cos();
        let a0 = 1.0 + alpha;
        let b0 = (1.0 - cos_w0) / 2.0 / a0;
        let b1 = (1.0 - cos_w0) / a0;
        let b2 = b0;
        let a1 = -2.0 * cos_w0 / a0;
        let a2 = (1.0 - alpha) / a0;
        let output = b0 * input64 + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        (output, [input64, x1, output, y1])
    };
    let sample = output as f32;
    if !output.is_finite() || !sample.is_finite() || next.iter().any(|value| !value.is_finite()) {
        return Err(());
    }

    *history = next;
    Ok(sample)
}
