#![allow(dead_code)]

#[path = "native.rs"]
pub mod native;

use linen::module::ModuleSourceSet;
use native::{BiquadLowpass, Noise, OnePoleLowpass, Oscillator, OscillatorKind};

pub const MODULES: [(&str, &str); 4] = [
    (
        "stdlib/constants.ln",
        include_str!("../../stdlib/constants.ln"),
    ),
    (
        "stdlib/oscillators.ln",
        include_str!("../../stdlib/oscillators.ln"),
    ),
    ("stdlib/filters.ln", include_str!("../../stdlib/filters.ln")),
    ("stdlib/random.ln", include_str!("../../stdlib/random.ln")),
];

pub fn source_entry() -> String {
    let mut text = String::from(concat!(
        "use \"stdlib/oscillators.ln\" as oscillators; ",
        "use \"stdlib/filters.ln\" as filters; ",
        "use \"stdlib/random.ln\" as random; "
    ));
    let (saw, square, noise, biquad, one_pole) = (
        "oscillators.saw_polyblep",
        "oscillators.square_polyblep",
        "random.noise",
        "filters.biquad_lowpass",
        "filters.one_pole_lowpass",
    );
    for index in 0..16 {
        let frequency = 240 + 17 * index;
        let seed = 42 + 7919 * index;
        let cutoff = 1200 + 31 * index;
        text.push_str(&format!(
            "let raw_{index} = 0.20 * {saw}({frequency}) + 0.10 * {square}({}) + 0.02 * {noise}({seed}); ",
            2 * frequency
        ));
        text.push_str(&format!(
            "let filtered_{index} = {one_pole}({biquad}(raw_{index}, {cutoff}, 0.707), 4000); "
        ));
    }
    text.push_str("let out = (");
    for index in 0..16 {
        if index > 0 {
            text.push_str(" + ");
        }
        text.push_str(&format!("filtered_{index}"));
    }
    text.push_str(") / 16; render 200ms;");
    text
}

pub fn sources() -> ModuleSourceSet {
    let mut sources = ModuleSourceSet::new("source_dsp_stress_16.ln", source_entry()).unwrap();
    for (path, source) in MODULES {
        sources.add_module(path, source).unwrap();
    }
    sources
}

pub fn graph_text() -> String {
    let mut text = source_entry();
    for (path, source) in MODULES {
        text.push_str(path);
        text.push_str(source);
    }
    text
}

pub fn native_samples(frames: usize) -> Vec<f32> {
    let mut chains: Vec<_> = (0..16)
        .map(|index| {
            (
                Oscillator::new(OscillatorKind::SawPolyblep),
                Oscillator::new(OscillatorKind::SquarePolyblep),
                Noise::new(42 + 7919 * index as u64),
                BiquadLowpass::new(),
                OnePoleLowpass::new(),
            )
        })
        .collect();
    let mut output = Vec::with_capacity(frames);
    for _ in 0..frames {
        let mut sum = 0.0;
        for (index, (saw, square, noise, biquad, one_pole)) in chains.iter_mut().enumerate() {
            let frequency = (240 + 17 * index) as f64;
            let raw = 0.20 * saw.next_sample(frequency, 48_000).unwrap()
                + 0.10 * square.next_sample(2.0 * frequency, 48_000).unwrap()
                + 0.02 * noise.next_sample();
            let filtered = biquad
                .next_sample(raw, (1200 + 31 * index) as f32, 0.707, 48_000)
                .unwrap();
            sum += one_pole.next_sample(filtered, 4_000.0, 48_000).unwrap();
        }
        output.push(sum / 16.0);
    }
    output
}
