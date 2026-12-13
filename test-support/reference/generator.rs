#![allow(dead_code)]

use crate::reference::native::{Oscillator, OscillatorKind, pan};

pub fn program(seed: u64) -> String {
    let mut rng = FixedRng::new(seed);
    let constant = float_expr(&mut rng, 2);
    let output = signal_expr(&mut rng, 3);

    format!(
        "use \"stdlib/oscillators.ln\" as oscillators;\nlet constant = {constant};\nlet wave = oscillators.sine(constant);\nlet out = {output};\nrender 1ms;\n"
    )
}

struct FixedRng(u64);

impl FixedRng {
    fn new(seed: u64) -> Self {
        Self(seed ^ 0x9e37_79b9_7f4a_7c15)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, upper: u64) -> u64 {
        self.next() % upper
    }
}

fn float_expr(rng: &mut FixedRng, depth: usize) -> String {
    if depth == 0 || rng.below(3) == 0 {
        return (rng.below(17) as i64 - 8).to_string();
    }

    let left = float_expr(rng, depth - 1);
    let right = float_expr(rng, depth - 1);
    match rng.below(4) {
        0 => format!("({left} + {right})"),
        1 => format!("({left} - {right})"),
        2 => format!("({left} * {right})"),
        _ => format!("({left} / {})", rng.below(4) + 1),
    }
}

fn signal_expr(rng: &mut FixedRng, depth: usize) -> String {
    if depth == 0 || rng.below(4) == 0 {
        return match rng.below(3) {
            0 => "wave".into(),
            1 => "oscillators.sine(constant)".into(),
            _ => format!("oscillators.sine({})", float_expr(rng, 1)),
        };
    }

    let left = signal_expr(rng, depth - 1);
    let right = signal_expr(rng, depth - 1);
    match rng.below(3) {
        0 => format!("({left} + {right})"),
        1 => format!("({left} - {right})"),
        _ => format!("({left} * {right})"),
    }
}

pub fn function_program(seed: u64) -> String {
    let mut rng = FixedRng::new(seed);
    let base = 120 + rng.below(9) * 20;
    let frequency = 240 + rng.below(9) * 30;
    let gain = 1 + rng.below(4);
    let calls = 1 + rng.below(4) as usize;
    let mut value = format!("oscillators.sine({frequency})");
    for index in 0..calls {
        value = format!("{value} |> helper({})", index % 3 + 1);
    }

    format!(
        "use \"stdlib/oscillators.ln\" as oscillators;\nlet base = {base};\nlet helper = (x: Sig, gain: Sig): Sig => {{\n  let captured = oscillators.sine(base);\n  let mixed = x * gain + captured * 0.25;\n  {{\n    let local = mixed * 0.5;\n    local\n  }}\n}};\nlet initial_gain = {gain};\nlet first = helper(oscillators.sine(base), initial_gain);\nlet out = first + {value};\nrender 1ms;\n"
    )
}

pub fn stage5_mono_program(seed: u64) -> String {
    let mut rng = FixedRng::new(seed);
    let frequency = 80 + rng.below(9) * 20;
    let balance = rng.below(5);
    let waveform = match rng.below(4) {
        0 => format!("oscillators.phasor({frequency})"),
        1 => format!("oscillators.saw({frequency})"),
        2 => format!("oscillators.square({frequency})"),
        _ => format!("oscillators.triangle({frequency})"),
    };
    let second = match rng.below(3) {
        0 => format!("oscillators.saw({frequency})"),
        1 => format!("oscillators.triangle({frequency})"),
        _ => format!("oscillators.phasor({frequency})"),
    };

    format!(
        "use \"stdlib/oscillators.ln\" as oscillators;\nuse \"stdlib/mixing.ln\" as mixing;\nlet mixed = mixing.mix({waveform}, {second}, 0.{balance});\nlet out = mixing.gain(mixed, 0.1);\nrender 1ms;\n"
    )
}

pub fn stage5_stereo_program(seed: u64) -> String {
    let mut rng = FixedRng::new(seed);
    let frequency = 120 + rng.below(8) * 30;
    let position = rng.below(5);
    format!(
        "use \"stdlib/oscillators.ln\" as oscillators;\nuse \"stdlib/mixing.ln\" as mixing;\nlet wave = mixing.mix(oscillators.saw({frequency}), oscillators.triangle({frequency}), 0.25);\nlet out = mixing.pan(mixing.gain(wave, 0.1), -0.{position});\nrender 1ms;\n"
    )
}

pub fn stage5_noise_program(seed: u64) -> String {
    format!(
        "use \"stdlib/random.ln\" as random;\nuse \"stdlib/mixing.ln\" as mixing;\nlet left = random.noise({seed});\nlet right = random.noise({});\nlet out = stereo(mixing.gain(left, 0.1), mixing.gain(right, 0.1));\nrender 1ms;\n",
        seed + 1
    )
}

pub fn stage5d_polyblep_program(seed: u64) -> String {
    let mut rng = FixedRng::new(seed);
    let saw_frequency = 700 + rng.below(12) * 110;
    let square_frequency = 500 + rng.below(10) * 130;
    let balance = rng.below(5);

    format!(
        "use \"stdlib/oscillators.ln\" as oscillators;\nuse \"stdlib/mixing.ln\" as mixing;\nlet saw = oscillators.saw_polyblep({saw_frequency});\nlet square = oscillators.square_polyblep({square_frequency});\nlet out = mixing.gain(mixing.mix(saw, square, 0.{balance}), 0.1);\nrender 1ms;\n"
    )
}

pub fn stage6_program(seed: u64) -> String {
    let mut rng = FixedRng::new(seed);
    let frequency = 180 + rng.below(9) * 40;
    let cutoff = 800 + rng.below(8) * 500;
    let body = match rng.below(4) {
        0 => format!(
            "let input = oscillators.sine({frequency}) * 0.1;\nlet out = filters.one_pole_lowpass(input, {cutoff});\n"
        ),
        1 => format!(
            "let input = oscillators.square({frequency}) * 0.1;\nlet out = filters.biquad_lowpass(input, {cutoff}, 0.75);\n"
        ),
        2 => {
            let frames = 1 + rng.below(5);
            format!(
                "let input = oscillators.triangle({frequency}) * 0.1;\nlet out = delay(input, {frames} / 48000);\n"
            )
        }
        _ => format!(
            "let input = oscillators.sine({frequency}) * 0.1;\nlet out = feedback(previous, 0) {{ input + previous * 0.25 }};\n"
        ),
    };
    format!(
        "use \"stdlib/oscillators.ln\" as oscillators;\nuse \"stdlib/filters.ln\" as filters;\n{body}render 1ms;\n"
    )
}

pub fn stage6_function_program(seed: u64) -> String {
    let body = match seed % 3 {
        0 => {
            "let make = (input: Sig): Sig => filters.one_pole_lowpass(input, 1200);\nlet first = make(oscillators.sine(440));\nlet second = make(oscillators.sine(880));\nlet out = first * 0.1 + second * 0.05;\n"
        }
        1 => {
            "let make = (input: Sig): Sig => delay(input, 2 / 48000);\nlet first = make(oscillators.sine(440));\nlet second = make(oscillators.sine(880));\nlet out = first * 0.1 + second * 0.05;\n"
        }
        _ => {
            "let make = (input: Sig): Sig => feedback(previous, 0) { input + previous * 0.25 };\nlet first = make(oscillators.sine(440));\nlet second = make(oscillators.sine(880));\nlet out = first * 0.1 + second * 0.05;\n"
        }
    };
    format!(
        "use \"stdlib/oscillators.ln\" as oscillators;\nuse \"stdlib/filters.ln\" as filters;\n{body}render 1ms;\n"
    )
}

pub fn stage5_mono_reference(seed: u64, frames: usize) -> Vec<f32> {
    let mut rng = FixedRng::new(seed);
    let frequency = (80 + rng.below(9) * 20) as f64;
    let balance = format!("0.{}", rng.below(5)).parse::<f32>().unwrap();
    let first_kind = match rng.below(4) {
        0 => OscillatorKind::Phasor,
        1 => OscillatorKind::Saw,
        2 => OscillatorKind::Square,
        _ => OscillatorKind::Triangle,
    };
    let second_kind = match rng.below(3) {
        0 => OscillatorKind::Saw,
        1 => OscillatorKind::Triangle,
        _ => OscillatorKind::Phasor,
    };
    let mut first = Oscillator::new(first_kind);
    let mut second = Oscillator::new(second_kind);
    (0..frames)
        .map(|_| {
            let first = first.next_sample(frequency, 48_000).unwrap();
            let second = second.next_sample(frequency, 48_000).unwrap();
            (first * (1.0 - balance) + second * balance) * 0.1
        })
        .collect()
}

pub fn stage5_stereo_reference(seed: u64, frames: usize) -> Vec<[f32; 2]> {
    let mut rng = FixedRng::new(seed);
    let frequency = (120 + rng.below(8) * 30) as f64;
    let position = format!("-0.{}", rng.below(5)).parse::<f32>().unwrap();
    let mut saw = Oscillator::new(OscillatorKind::Saw);
    let mut triangle = Oscillator::new(OscillatorKind::Triangle);
    (0..frames)
        .map(|_| {
            let left = saw.next_sample(frequency, 48_000).unwrap();
            let right = triangle.next_sample(frequency, 48_000).unwrap();
            let wave = (left * 0.75 + right * 0.25) * 0.1;
            pan(wave, position).unwrap()
        })
        .collect()
}

#[derive(Clone, Copy)]
enum ReferenceBinary {
    Add,
    Subtract,
    Multiply,
}

enum SignalModel {
    Wave,
    Sine {
        frequency: f64,
        state: Oscillator,
    },
    Binary {
        op: ReferenceBinary,
        left: Box<SignalModel>,
        right: Box<SignalModel>,
    },
    Helper {
        input: Box<SignalModel>,
        gain: f32,
        base: f64,
        captured: Oscillator,
    },
}

impl SignalModel {
    fn sine(frequency: f64) -> Self {
        Self::Sine {
            frequency,
            state: Oscillator::new(OscillatorKind::Sine),
        }
    }

    fn helper(input: Self, gain: f32, base: f64) -> Self {
        Self::Helper {
            input: Box::new(input),
            gain,
            base,
            captured: Oscillator::new(OscillatorKind::Sine),
        }
    }

    fn binary(op: ReferenceBinary, left: Self, right: Self) -> Self {
        Self::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        }
    }

    fn next_sample(&mut self, wave: f32) -> f32 {
        match self {
            Self::Wave => wave,
            Self::Sine { frequency, state } => state.next_sample(*frequency, 48_000).unwrap(),
            Self::Binary { op, left, right } => {
                let left = left.next_sample(wave);
                let right = right.next_sample(wave);
                match op {
                    ReferenceBinary::Add => left + right,
                    ReferenceBinary::Subtract => left - right,
                    ReferenceBinary::Multiply => left * right,
                }
            }
            Self::Helper {
                input,
                gain,
                base,
                captured,
            } => {
                let input = input.next_sample(wave);
                let captured = captured.next_sample(*base, 48_000).unwrap();
                (input * *gain + captured * 0.25) * 0.5
            }
        }
    }
}

fn float_model(rng: &mut FixedRng, depth: usize) -> f64 {
    if depth == 0 || rng.below(3) == 0 {
        return (rng.below(17) as i64 - 8) as f64;
    }
    let left = float_model(rng, depth - 1);
    let right = float_model(rng, depth - 1);
    match rng.below(4) {
        0 => left + right,
        1 => left - right,
        2 => left * right,
        _ => left / (rng.below(4) + 1) as f64,
    }
}

fn signal_model(rng: &mut FixedRng, depth: usize, constant: f64) -> SignalModel {
    if depth == 0 || rng.below(4) == 0 {
        return match rng.below(3) {
            0 => SignalModel::Wave,
            1 => SignalModel::sine(constant),
            _ => SignalModel::sine(float_model(rng, 1)),
        };
    }
    let left = signal_model(rng, depth - 1, constant);
    let right = signal_model(rng, depth - 1, constant);
    let op = match rng.below(3) {
        0 => ReferenceBinary::Add,
        1 => ReferenceBinary::Subtract,
        _ => ReferenceBinary::Multiply,
    };
    SignalModel::binary(op, left, right)
}

pub fn program_reference(seed: u64, frames: usize) -> Vec<f32> {
    let mut rng = FixedRng::new(seed);
    let constant = float_model(&mut rng, 2);
    let mut output = signal_model(&mut rng, 3, constant);
    let mut wave = Oscillator::new(OscillatorKind::Sine);
    (0..frames)
        .map(|_| {
            let wave_sample = wave.next_sample(constant, 48_000).unwrap();
            output.next_sample(wave_sample)
        })
        .collect()
}

pub fn function_program_reference(seed: u64, frames: usize) -> Vec<f32> {
    let mut rng = FixedRng::new(seed);
    let base = (120 + rng.below(9) * 20) as f64;
    let frequency = (240 + rng.below(9) * 30) as f64;
    let initial_gain = (1 + rng.below(4)) as f32;
    let calls = 1 + rng.below(4) as usize;
    let first = SignalModel::helper(SignalModel::sine(base), initial_gain, base);
    let value = SignalModel::sine(frequency);
    let mut output = SignalModel::binary(ReferenceBinary::Add, first, value);
    for index in 0..calls {
        output = SignalModel::helper(output, (index % 3 + 1) as f32, base);
    }
    (0..frames).map(|_| output.next_sample(0.0)).collect()
}

pub fn stage5d_polyblep_reference(seed: u64, frames: usize) -> Vec<f32> {
    let mut rng = FixedRng::new(seed);
    let saw_frequency = (700 + rng.below(12) * 110) as f64;
    let square_frequency = (500 + rng.below(10) * 130) as f64;
    let balance = format!("0.{}", rng.below(5)).parse::<f32>().unwrap();
    let mut saw = Oscillator::new(OscillatorKind::SawPolyblep);
    let mut square = Oscillator::new(OscillatorKind::SquarePolyblep);
    (0..frames)
        .map(|_| {
            let saw = saw.next_sample(saw_frequency, 48_000).unwrap();
            let square = square.next_sample(square_frequency, 48_000).unwrap();
            (saw * (1.0 - balance) + square * balance) * 0.1
        })
        .collect()
}

pub fn stage6_reference(seed: u64, frames: usize) -> Vec<f32> {
    use crate::reference::native::{BiquadLowpass, OnePoleLowpass, ReferenceDelay};

    let mut rng = FixedRng::new(seed);
    let frequency = (180 + rng.below(9) * 40) as f64;
    let cutoff = (800 + rng.below(8) * 500) as f32;
    match rng.below(4) {
        0 => {
            let mut oscillator = Oscillator::new(OscillatorKind::Sine);
            let mut filter = OnePoleLowpass::new();
            (0..frames)
                .map(|_| {
                    let input = oscillator.next_sample(frequency, 48_000).unwrap() * 0.1;
                    filter.next_sample(input, cutoff, 48_000).unwrap()
                })
                .collect()
        }
        1 => {
            let mut oscillator = Oscillator::new(OscillatorKind::Square);
            let mut filter = BiquadLowpass::new();
            (0..frames)
                .map(|_| {
                    let input = oscillator.next_sample(frequency, 48_000).unwrap() * 0.1;
                    filter.next_sample(input, cutoff, 0.75, 48_000).unwrap()
                })
                .collect()
        }
        2 => {
            let delay_frames = 1 + rng.below(5) as usize;
            let mut oscillator = Oscillator::new(OscillatorKind::Triangle);
            let mut delay = ReferenceDelay::new(delay_frames);
            (0..frames)
                .map(|_| {
                    let input = oscillator.next_sample(frequency, 48_000).unwrap() * 0.1;
                    delay.next_sample(input)
                })
                .collect()
        }
        _ => {
            let mut oscillator = Oscillator::new(OscillatorKind::Sine);
            let mut previous = 0.0;
            (0..frames)
                .map(|_| {
                    let input = oscillator.next_sample(frequency, 48_000).unwrap() * 0.1;
                    let output = input + previous * 0.25;
                    previous = output;
                    output
                })
                .collect()
        }
    }
}

pub fn stage6_function_reference(seed: u64, frames: usize) -> Vec<f32> {
    use crate::reference::native::{OnePoleLowpass, ReferenceDelay};

    match seed % 3 {
        0 => {
            let mut first_oscillator = Oscillator::new(OscillatorKind::Sine);
            let mut second_oscillator = Oscillator::new(OscillatorKind::Sine);
            let mut first_filter = OnePoleLowpass::new();
            let mut second_filter = OnePoleLowpass::new();
            (0..frames)
                .map(|_| {
                    let first = first_oscillator.next_sample(440.0, 48_000).unwrap();
                    let second = second_oscillator.next_sample(880.0, 48_000).unwrap();
                    let first = first_filter.next_sample(first, 1_200.0, 48_000).unwrap();
                    let second = second_filter.next_sample(second, 1_200.0, 48_000).unwrap();
                    first * 0.1 + second * 0.05
                })
                .collect()
        }
        1 => {
            let mut first_oscillator = Oscillator::new(OscillatorKind::Sine);
            let mut second_oscillator = Oscillator::new(OscillatorKind::Sine);
            let mut first_delay = ReferenceDelay::new(2);
            let mut second_delay = ReferenceDelay::new(2);
            (0..frames)
                .map(|_| {
                    let first = first_oscillator.next_sample(440.0, 48_000).unwrap();
                    let second = second_oscillator.next_sample(880.0, 48_000).unwrap();
                    first_delay.next_sample(first) * 0.1 + second_delay.next_sample(second) * 0.05
                })
                .collect()
        }
        _ => {
            let mut first_oscillator = Oscillator::new(OscillatorKind::Sine);
            let mut second_oscillator = Oscillator::new(OscillatorKind::Sine);
            let mut first_previous = 0.0;
            let mut second_previous = 0.0;
            (0..frames)
                .map(|_| {
                    let first_input = first_oscillator.next_sample(440.0, 48_000).unwrap();
                    let second_input = second_oscillator.next_sample(880.0, 48_000).unwrap();
                    let first = first_input + first_previous * 0.25;
                    let second = second_input + second_previous * 0.25;
                    first_previous = first;
                    second_previous = second;
                    first * 0.1 + second * 0.05
                })
                .collect()
        }
    }
}
