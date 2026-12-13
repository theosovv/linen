mod common;

#[path = "../test-support/reference/kernel_generator.rs"]
mod kernel_generator;

use linen::kernel::{FrameKernel, FrameKernelIr, KernelRuntimeError, verify_origins};
use linen::vm::{Vm, VmConfig, VmRuntimeError};
use linen::{CompileConfig, OptimizationLevel, RenderConfig, compile_with_config};

const PARTITIONS: [usize; 8] = [1, 3, 64, 7, 5, 2, 16, 31];

fn config(block_size: usize) -> VmConfig {
    VmConfig {
        block_size,
        ..VmConfig::default()
    }
}

fn render_vm(program: &linen::CompiledProgram) -> (Vec<f32>, Option<VmRuntimeError>) {
    let frames_total = program.typed.render.render_samples as usize;
    let mut vm = Vm::new(&program.bytecode, config(64)).unwrap();
    let mut output = Vec::with_capacity(frames_total);
    let mut scratch = [0.0; 64];
    let mut index = 0;
    while output.len() < frames_total {
        let frames = PARTITIONS[index % PARTITIONS.len()].min(frames_total - output.len());
        if let Err(error) = vm.render_into(&mut scratch[..frames]) {
            return (output, Some(error));
        }
        output.extend_from_slice(&scratch[..frames]);
        index += 1;
    }
    (output, None)
}

fn render_kernel(
    program: &linen::CompiledProgram,
) -> (Vec<f32>, Option<KernelRuntimeError>, FrameKernelIr) {
    let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
    let mut kernel = FrameKernel::new(&ir, config(64)).unwrap();
    let frames_total = program.typed.render.render_samples as usize;
    let mut output = Vec::with_capacity(frames_total);
    let mut scratch = [0.0; 64];
    let mut index = 0;
    while output.len() < frames_total {
        let frames = PARTITIONS[index % PARTITIONS.len()].min(frames_total - output.len());
        if let Err(error) = kernel.render_into(&mut scratch[..frames]) {
            return (output, Some(error), ir);
        }
        output.extend_from_slice(&scratch[..frames]);
        index += 1;
    }
    (output, None, ir)
}

#[test]
fn spec_8_4_generated_all_width_programs_match_vm_and_preserve_origins() {
    for seed in 0..32 {
        let source = kernel_generator::program(seed);
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            let outcome = compile_with_config(
                "generated-kernel.ln",
                &source,
                CompileConfig {
                    optimization,
                    ..CompileConfig::default()
                },
                RenderConfig {
                    block_size: 64,
                    ..RenderConfig::default()
                },
            )
            .unwrap();
            let program = outcome.result.unwrap_or_else(|error| {
                panic!("generated seed {seed}/{optimization:?} must compile: {error}\n{source}")
            });
            let (expected, expected_error) = render_vm(&program);
            let (actual, actual_error, ir) = render_kernel(&program);
            verify_origins(&ir, &outcome.sources).unwrap();
            assert_eq!(
                actual_error.map(|error| linen::kernel::map_runtime_error(&ir, error)),
                expected_error,
                "seed {seed}/{optimization:?}\n{source}"
            );
            common::assert_bitwise(&actual, &expected);
        }
    }
}

#[test]
fn spec_4_8_7_u64_wrapping_shift_and_narrow_vectors_are_independent() {
    let source = concat!(
        "let wrapped = 0x0000000000000000 - 0x0000000000000001; ",
        "let shifted = 0x0000000000000001 << 0x0000000000000041; ",
        "let logical = 0x8000000000000000 >> 0x000000000000003F; ",
        "let out = narrow_u64(wrapped) * 0 + narrow_u64(shifted) + narrow_u64(logical); ",
        "render 1ms;"
    );
    let program = linen::compile(
        source,
        RenderConfig {
            block_size: 64,
            ..RenderConfig::default()
        },
    )
    .unwrap()
    .result
    .unwrap();
    let (values, error, _) = render_kernel(&program);
    assert_eq!(error, None);
    assert_eq!(values, vec![3.0; 48]);
    assert_eq!(values, render_vm(&program).0);
}
