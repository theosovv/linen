#![allow(dead_code)]

use linen::kernel::{FrameKernel, FrameKernelIr};
use linen::vm::{Vm, VmConfig, VmRuntimeError};
use linen::{CompiledProgram, RenderConfig};
use linen_frame_kernel_cranelift::CompiledKernel;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Backend {
    Vm,
    Safe,
    Compiled,
}

pub fn config(program: &CompiledProgram) -> VmConfig {
    VmConfig {
        sample_rate: program.config.sample_rate,
        block_size: program.config.block_size,
        max_delay_buffer_bytes: program.config.max_delay_buffer_bytes,
        max_vm_memory_bytes: program.config.max_vm_memory_bytes,
        max_event_memory_bytes: program.config.max_event_memory_bytes,
    }
}

pub fn render(
    program: &CompiledProgram,
    backend: Backend,
    partitions: &[usize],
) -> (Vec<f32>, Option<VmRuntimeError>) {
    let channels = program.bytecode.output.channels();
    let frames_total = program.typed.render.render_samples as usize;
    let config = config(program);
    let ir = FrameKernelIr::lower(&program.bytecode).ok();
    let mut vm = (backend == Backend::Vm).then(|| Vm::new(&program.bytecode, config).unwrap());
    let mut safe =
        (backend == Backend::Safe).then(|| FrameKernel::new(ir.as_ref().unwrap(), config).unwrap());
    let mut compiled = (backend == Backend::Compiled)
        .then(|| CompiledKernel::new(ir.as_ref().unwrap(), config).unwrap());
    let mut output = Vec::with_capacity(frames_total * channels);
    let mut scratch = vec![0.0; program.config.block_size * channels];
    let mut partition = 0;
    while output.len() < frames_total * channels {
        let remaining = frames_total - output.len() / channels;
        let frames = partitions[partition % partitions.len()].min(remaining);
        let length = frames * channels;
        let result = match backend {
            Backend::Vm => vm.as_mut().unwrap().render_into(&mut scratch[..length]),
            Backend::Safe => safe
                .as_mut()
                .unwrap()
                .render_into(&mut scratch[..length])
                .map_err(|error| safe.as_ref().unwrap().map_runtime_error(error)),
            Backend::Compiled => compiled
                .as_mut()
                .unwrap()
                .render_into(&mut scratch[..length])
                .map_err(|error| compiled.as_ref().unwrap().map_runtime_error(error)),
        };
        if let Err(error) = result {
            return (output, Some(error));
        }
        output.extend_from_slice(&scratch[..length]);
        partition += 1;
    }
    (output, None)
}

pub fn assert_bitwise(actual: &[f32], expected: &[f32]) {
    assert_eq!(actual.len(), expected.len());
    for (index, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(actual.to_bits(), expected.to_bits(), "sample {index}");
    }
}

pub fn render_config(block_size: usize, sample_rate: u32) -> RenderConfig {
    RenderConfig {
        block_size,
        sample_rate,
        ..RenderConfig::default()
    }
}
