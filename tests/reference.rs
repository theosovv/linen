mod common;
#[path = "../test-support/reference/mod.rs"]
mod reference;

use linen::{RenderConfig, render_offline};
use reference::native::Sine;

fn assert_close(actual: f32, expected: f32, sample_index: usize) {
    let tolerance = 2e-5 + 2e-5 * expected.abs();
    assert!(
        (actual - expected).abs() <= tolerance,
        "sample {sample_index}: actual {actual}, expected {expected}, tolerance {tolerance}"
    );
}

fn compile_program(source: &str) -> linen::CompiledProgram {
    common::compile_with_stdlib(source, Default::default())
        .result
        .expect("the source should compile")
}

#[test]
fn adr_0009_reference_matches_analytic_quarter_period_and_gain() {
    let mut reference = Sine::new();
    for index in 0..=100 {
        let actual = reference.next_sample(480.0, 48_000).unwrap() * 0.1;
        let expected = match index {
            0 | 50 | 100 => Some(0.0),
            25 => Some(0.1),
            75 => Some(-0.1),
            _ => None,
        };
        if let Some(expected) = expected {
            assert_close(actual, expected, index as usize);
        }
    }
}

#[test]
fn adr_0006_reference_reset_repeats_state() {
    let mut reference = Sine::new();
    let first: Vec<f32> = (0..100)
        .map(|_| reference.next_sample(440.0, 48_000).unwrap())
        .collect();

    reference.reset();
    for (index, expected) in first.into_iter().enumerate() {
        let actual = reference.next_sample(440.0, 48_000).unwrap();
        assert_eq!(actual.to_bits(), expected.to_bits(), "sample {index}");
    }
}

#[test]
fn adr_0009_reference_matches_production_without_sharing_dsp() {
    let program = compile_program(
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(480) * 0.1; render 1ms;",
    );
    let mut production = linen::create_vm(&program).expect("production VM must be created");
    let mut production_samples = vec![0.0; program.typed.render.render_samples as usize];
    production
        .render_into(&mut production_samples)
        .expect("production samples should be finite");
    let mut reference = Sine::new();

    for (index, actual) in production_samples.iter().enumerate() {
        let expected = reference.next_sample(480.0, 48_000).unwrap() * 0.1;
        assert_close(*actual, expected, index);
    }
}

#[test]
fn spec_9_stage7d_offline_engine_matches_independent_reference_pcm() {
    let outcome = common::compile_executable_with_stdlib(
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(480) * 0.1; render 1ms;",
        RenderConfig {
            block_size: 3,
            ..RenderConfig::default()
        },
    );
    let program = outcome
        .result
        .expect("the reference comparison source must compile");
    let mut engine = program.create_engine(Default::default()).unwrap();
    let mut wav = Vec::new();
    render_offline(&mut engine, &mut wav, 600).expect("offline Engine rendering must succeed");
    let mut reference = Sine::new();

    for frame in 0..48 {
        let expected = reference.next_sample(480.0, 48_000).unwrap() * 0.1;
        let expected_pcm = (expected.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        let offset = 44 + frame * 2;
        let actual_pcm = i16::from_le_bytes([wav[offset], wav[offset + 1]]);
        assert_eq!(actual_pcm, expected_pcm, "frame {frame}");
    }
}
