mod common;

#[path = "../test-support/reference/stress.rs"]
mod stress;

use linen::ir::NodeOp;
use linen::kernel::{FrameKernel, FrameKernelIr, resources};
use linen::module::ModuleSourceSet;
use linen::vm::{Vm, VmConfig, VmRuntimeError};
use linen::{CompileConfig, OptimizationLevel, RenderConfig, compile_modules, compile_with_config};

fn programs(optimization: OptimizationLevel) -> (linen::CompiledProgram, linen::CompiledProgram) {
    let config = CompileConfig {
        optimization,
        ..CompileConfig::default()
    };
    let render = RenderConfig::default();
    let source = compile_modules(&stress::sources(), config, render)
        .unwrap()
        .result
        .expect("source stress must compile");
    let native = compile_with_config(
        "source_dsp_stress_16_native.ln",
        &stress::native_entry(),
        config,
        render,
    )
    .unwrap()
    .result
    .expect("native stress must compile");
    (source, native)
}

fn render_vm(program: &linen::CompiledProgram) -> Vec<f32> {
    let mut vm = Vm::new(&program.bytecode, VmConfig::default()).unwrap();
    render_with(program, |output| vm.render_into(output))
}

fn render_kernel(program: &linen::CompiledProgram) -> Vec<f32> {
    let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
    let mut kernel = FrameKernel::new(&ir, VmConfig::default()).unwrap();
    render_with(program, |output| {
        kernel
            .render_into(output)
            .map_err(|error| kernel.map_runtime_error(error))
    })
}

fn render_with(
    program: &linen::CompiledProgram,
    mut render: impl FnMut(&mut [f32]) -> Result<(), VmRuntimeError>,
) -> Vec<f32> {
    let frames = program.typed.render.render_samples as usize;
    let mut output = Vec::with_capacity(frames);
    let mut scratch = [0.0; 128];
    let partitions = [128, 1, 3, 64, 7];
    let mut index = 0;
    while output.len() < frames {
        let length = partitions[index % partitions.len()].min(frames - output.len());
        render(&mut scratch[..length]).expect("stress render must succeed");
        output.extend_from_slice(&scratch[..length]);
        index += 1;
    }
    output
}

#[test]
fn spec_10_2_source_dsp_stress_16_matches_native_and_safe_vm_bitwise() {
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let (source, native) = programs(optimization);
        let native = render_vm(&native);
        let source_vm = render_vm(&source);
        let source_kernel = render_kernel(&source);
        common::assert_bitwise(&source_vm, &native);
        common::assert_bitwise(&source_kernel, &native);
        let ir = FrameKernelIr::lower(&source.bytecode).unwrap();
        assert_eq!(resources(&ir).unwrap().state_slots, 128);
    }
}

#[test]
fn spec_7g4_regression_sparse_group_ids_do_not_alias_graph_positions() {
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let mut sources = ModuleSourceSet::new(
            "main.ln",
            include_str!("../fixtures/regression/stage-07g4-sparse-group-commit.ln"),
        )
        .unwrap();
        for (path, source) in stress::MODULES {
            sources.add_module(path, source).unwrap();
        }
        let program = compile_modules(
            &sources,
            CompileConfig {
                optimization,
                ..CompileConfig::default()
            },
            RenderConfig::default(),
        )
        .unwrap()
        .result
        .expect("sparse group regression must compile");
        let mut has_sparse_reference = false;
        for node in &program.ir.nodes {
            if let NodeOp::FeedbackGroupCommit {
                fields, outputs, ..
            } = &node.op
            {
                for reference in fields.iter().chain(outputs) {
                    has_sparse_reference |= program
                        .ir
                        .nodes
                        .get(reference.index())
                        .is_none_or(|indexed| indexed.id != *reference);
                }
            }
        }
        assert!(
            has_sparse_reference,
            "regression must contain a sparse group reference in {optimization:?}"
        );
        let actual = render_kernel(&program);
        let expected = render_vm(&program);
        common::assert_bitwise(&actual, &expected);
    }
}
