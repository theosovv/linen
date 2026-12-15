mod common;

use common::{Backend, assert_bitwise, render, render_config};
use linen::kernel::{FrameKernel, FrameKernelIr};
use linen::module::ModuleSourceSet;
use linen::render::{quantize_pcm16, write_wav_header_with_channels};
use linen::vm::{Vm, VmConfig, VmRuntimeError};
use linen::{CompileConfig, OptimizationLevel, compile_modules};
use linen_frame_kernel_cranelift::CompiledKernel;

fn wav(values: &[f32]) -> Vec<u8> {
    let frames = values.len() / 2;
    let mut bytes = Vec::with_capacity(44 + values.len() * 2);
    write_wav_header_with_channels(&mut bytes, 48_000, frames as u64, 2).unwrap();
    for value in values {
        bytes.extend_from_slice(&quantize_pcm16(*value).unwrap().to_le_bytes());
    }
    bytes
}

#[test]
fn spec_8_1_pcm_and_pre_dispatch_block_contract_match_across_backends() {
    let mut sources = ModuleSourceSet::new(
        "main.ln",
        "use \"stdlib/mixing.ln\" as mixing; let out = mixing.pan(0.5, 0); render 4ms;",
    )
    .unwrap();
    sources
        .add_module(
            "stdlib/constants.ln",
            include_str!("../../../stdlib/constants.ln"),
        )
        .unwrap();
    sources
        .add_module(
            "stdlib/mixing.ln",
            include_str!("../../../stdlib/mixing.ln"),
        )
        .unwrap();
    let program = compile_modules(
        &sources,
        CompileConfig {
            optimization: OptimizationLevel::Baseline,
            ..CompileConfig::default()
        },
        render_config(128, 48_000),
    )
    .unwrap()
    .result
    .unwrap();
    let (expected, expected_error) = render(&program, Backend::Vm, &[128]);
    assert_eq!(expected_error, None);
    let expected_wav = wav(&expected);
    assert_eq!(expected_wav.len(), 44 + 192 * 2 * 2);
    for backend in [Backend::Safe, Backend::Compiled] {
        let (actual, error) = render(&program, backend, &[1, 3, 64, 128]);
        assert_eq!(error, None);
        assert_bitwise(&actual, &expected);
        assert_eq!(wav(&actual), expected_wav, "{backend:?}");
    }

    let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
    let config = VmConfig::default();
    let mut vm = Vm::new(&program.bytecode, config).unwrap();
    let mut safe = FrameKernel::new(&ir, config).unwrap();
    let mut compiled = CompiledKernel::new(&ir, config).unwrap();
    vm.render_into(&mut []).unwrap();
    safe.render_into(&mut []).unwrap();
    compiled.render_into(&mut []).unwrap();
    assert_eq!(vm.sample_index(), 0);
    assert_eq!(safe.sample_index(), 0);
    assert_eq!(compiled.sample_index(), 0);

    let mut oversized = [0.0; 258];
    let expected = vm.render_into(&mut oversized).unwrap_err();
    assert_eq!(
        expected,
        VmRuntimeError::BlockTooLarge {
            requested: 129,
            maximum: 128,
        }
    );
    let error = safe.render_into(&mut oversized).unwrap_err();
    assert_eq!(safe.map_runtime_error(error), expected);
    let error = compiled.render_into(&mut oversized).unwrap_err();
    assert_eq!(compiled.map_runtime_error(error), expected);

    let mut odd = [0.0; 3];
    let expected = vm.render_into(&mut odd).unwrap_err();
    assert_eq!(
        expected,
        VmRuntimeError::InvalidInterleavedBlock { length: 3 }
    );
    let error = safe.render_into(&mut odd).unwrap_err();
    assert_eq!(safe.map_runtime_error(error), expected);
    let error = compiled.render_into(&mut odd).unwrap_err();
    assert_eq!(compiled.map_runtime_error(error), expected);

    let mut expected_frames = [0.0; 4];
    let mut safe_frames = [0.0; 4];
    let mut compiled_frames = [0.0; 4];
    vm.render_into(&mut expected_frames).unwrap();
    safe.render_into(&mut safe_frames).unwrap();
    compiled.render_into(&mut compiled_frames).unwrap();
    assert_bitwise(&safe_frames, &expected_frames);
    assert_bitwise(&compiled_frames, &expected_frames);

    vm.reset();
    safe.reset();
    compiled.reset();
    let mut repeated = [0.0; 4];
    vm.render_into(&mut expected_frames).unwrap();
    compiled.render_into(&mut repeated).unwrap();
    assert_bitwise(&repeated, &expected_frames);
}
