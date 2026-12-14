mod common;
#[path = "../test-support/reference/generator.rs"]
mod generator;
#[path = "../test-support/reference/mod.rs"]
mod reference;

use linen::bytecode::StateId;
use linen::vm::{VmConfig, VmRuntimeError};
use linen::{CompiledProgram, RenderConfig, create_vm};
use reference::native::Sine;

fn compile_program(source: &str, block_size: usize) -> CompiledProgram {
    common::compile_with_stdlib(
        source,
        RenderConfig {
            block_size,
            ..RenderConfig::default()
        },
    )
    .result
    .expect("the differential source should compile")
}

fn vm_samples(program: &CompiledProgram) -> Result<Vec<f32>, VmRuntimeError> {
    let mut vm = create_vm(program).expect("compiled bytecode must create a VM");
    let sample_count = program.typed.render.render_samples as usize;
    let mut samples = Vec::with_capacity(sample_count);
    let mut scratch = vec![0.0; program.config.block_size];

    while samples.len() < sample_count {
        let length = scratch.len().min(sample_count - samples.len());
        vm.render_into(&mut scratch[..length])?;
        samples.extend_from_slice(&scratch[..length]);
    }

    Ok(samples)
}

fn assert_close(actual: f32, expected: f32, sample_index: usize) {
    let tolerance = 2e-5 + 2e-5 * expected.abs();
    assert!(
        (actual - expected).abs() <= tolerance,
        "sample {sample_index}: actual {actual}, expected {expected}, tolerance {tolerance}"
    );
}

fn compare_at_block_size(source: &str, block_size: usize, expected: &[f32]) {
    let program = compile_program(source, block_size);
    let actual = vm_samples(&program).expect("VM differential render must succeed");
    assert_eq!(actual.len(), expected.len());
    for (index, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        assert_close(*actual, *expected, index);
    }
}

fn static_reference(index: usize, frames: usize) -> Vec<f32> {
    match index {
        0 => vec![0.0; frames],
        1 => {
            let mut sine = Sine::new();
            (0..frames)
                .map(|_| -sine.next_sample(480.0, 48_000).unwrap() * 0.1)
                .collect()
        }
        2 => {
            let mut sine = Sine::new();
            (0..frames)
                .map(|_| sine.next_sample(480.0, 48_000).unwrap() * 0.3)
                .collect()
        }
        3 => {
            let mut modulator = Sine::new();
            let mut carrier = Sine::new();
            (0..frames)
                .map(|_| {
                    let modulator = modulator.next_sample(10.0, 48_000).unwrap();
                    carrier
                        .next_sample(440.0 + f64::from(modulator * 20.0), 48_000)
                        .unwrap()
                        * 0.1
                })
                .collect()
        }
        _ => panic!("unknown static reference"),
    }
}

#[test]
fn spec_7_5_static_corpus_matches_reference_at_every_required_block_size() {
    let corpus = [
        "let out = 0; render 1ms;",
        "use \"stdlib/oscillators.ln\" as oscillators; let out = -oscillators.sine(480) * 0.1; render 1ms;",
        include_str!("../fixtures/valid/stage-03-shared-sine.ln"),
        include_str!("../fixtures/valid/stage-03-block-partitions.ln"),
    ];

    for (index, source) in corpus.into_iter().enumerate() {
        let frames = match index {
            0 | 1 => 48,
            2 => 240_000,
            3 => 1_440_000,
            _ => unreachable!(),
        };
        let expected = static_reference(index, frames);
        for block_size in [1, 3, 64, 128, 256] {
            compare_at_block_size(source, block_size, &expected);
        }
    }
}

#[test]
fn spec_7_5_generated_corpus_matches_independent_reference() {
    for seed in 0..16 {
        let source = generator::program(seed);
        let expected = generator::program_reference(seed, 48);
        compare_at_block_size(&source, 1 + seed as usize % 17, &expected);
    }
}

#[test]
fn spec_7_5_vm_preserves_reference_parity_after_naive_removal() {
    let program = compile_program(include_str!("../fixtures/valid/stage-03-shared-sine.ln"), 3);
    let actual = vm_samples(&program).expect("VM render must succeed");
    let expected = static_reference(2, 240_000);

    for (index, (actual, expected)) in actual.iter().zip(&expected).enumerate() {
        assert_close(*actual, *expected, index);
    }
}

#[test]
fn adr_0004_unused_binding_runtime_error_matches_reference() {
    let program = compile_program(
        include_str!("../fixtures/invalid/stage-03-unused-runtime-error.ln"),
        128,
    );
    let mut reference = Sine::new();
    reference
        .next_sample(f64::NAN, 48_000)
        .expect_err("the independent reference must reject nonfinite frequency");
    assert_eq!(reference.phase(), 0.0);

    let mut vm = create_vm(&program).expect("the runtime-error bytecode is structurally valid");
    let vm_error = vm
        .render_into(&mut [0.0; 1])
        .expect_err("VM roots must preserve the unused binding error");
    assert!(matches!(
        vm_error,
        VmRuntimeError::NonFiniteFrequency {
            state,
            sample_index: 0,
            ..
        } if state == StateId::new(1)
    ));
}

#[test]
fn adr_0005_vm_configuration_matches_direct_vm_for_differential_cases() {
    let program = compile_program(
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(480); render 1ms;",
        3,
    );
    let mut direct = linen::vm::Vm::new(
        &program.bytecode,
        VmConfig {
            sample_rate: 48_000,
            block_size: 3,
            ..VmConfig::default()
        },
    )
    .expect("direct VM should be valid");
    let mut facade = create_vm(&program).expect("facade VM should be valid");
    let mut expected = [0.0; 3];
    let mut actual = [0.0; 3];
    direct.render_into(&mut expected).expect("direct VM works");
    facade.render_into(&mut actual).expect("facade VM works");
    assert_eq!(actual, expected);
}

#[test]
fn adr_0006_reference_and_vm_reset_repeat_the_same_sequence() {
    let program = compile_program(
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(440) * 0.1; render 1ms;",
        48,
    );
    let mut reference = Sine::new();
    let first: Vec<f32> = (0..48)
        .map(|_| reference.next_sample(440.0, 48_000).unwrap() * 0.1)
        .collect();
    reference.reset();
    for (index, expected) in first.iter().enumerate() {
        let actual = reference.next_sample(440.0, 48_000).unwrap() * 0.1;
        assert_eq!(actual.to_bits(), expected.to_bits(), "sample {index}");
    }

    let mut vm = create_vm(&program).expect("the reset bytecode is valid");
    let mut first_vm = [0.0; 48];
    vm.render_into(&mut first_vm)
        .expect("first VM render works");
    vm.reset();
    let mut second_vm = [0.0; 48];
    vm.render_into(&mut second_vm)
        .expect("reset VM render works");
    for (index, (actual, expected)) in second_vm.iter().zip(&first_vm).enumerate() {
        assert_eq!(actual.to_bits(), expected.to_bits(), "sample {index}");
    }
}

#[test]
fn spec_7_5_generated_function_block_pipeline_corpus_matches_reference() {
    for seed in 0..12 {
        let source = generator::function_program(seed);
        let expected = generator::function_program_reference(seed, 48);
        compare_at_block_size(&source, 1 + seed as usize % 17, &expected);
    }
}

#[test]
fn spec_7_5_generated_polyblep_corpus_matches_independent_reference() {
    for seed in 0..16 {
        let source = generator::stage5d_polyblep_program(seed);
        let expected = generator::stage5d_polyblep_reference(seed, 48);
        compare_at_block_size(&source, 1 + seed as usize % 17, &expected);
    }
}

#[test]
fn spec_7_5_generated_stage6_corpus_matches_independent_reference() {
    for seed in 0..16 {
        let source = generator::stage6_program(seed);
        let expected = generator::stage6_reference(seed, 48);
        compare_at_block_size(&source, 1 + seed as usize % 17, &expected);
    }
}

#[test]
fn spec_7_5_stage6_function_calls_preserve_fresh_state_and_reference_parity() {
    for seed in 0..12 {
        let source = generator::stage6_function_program(seed);
        let expected = generator::stage6_function_reference(seed, 48);
        compare_at_block_size(&source, 1 + seed as usize % 17, &expected);
    }
}
