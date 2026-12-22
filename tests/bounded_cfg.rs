mod common;

#[path = "../test-support/reference/event/layout.rs"]
mod independent_layout;

use linen::ir::NodeOp;
use linen::kernel::{FrameKernel, FrameKernelIr};
use linen::vm::{VmConfig, VmRuntimeError};
use linen::{CompileConfig, ErrorCode, RenderConfig, create_vm};

fn compile(source: &str) -> linen::CompiledProgram {
    common::compile_with_stdlib(
        source,
        RenderConfig {
            sample_rate: 8_000,
            block_size: 2,
            ..RenderConfig::default()
        },
    )
    .result
    .expect("bounded CFG source must compile")
}

fn safe_values(program: &linen::CompiledProgram) -> Vec<f32> {
    let ir = FrameKernelIr::lower(&program.bytecode).expect("kernel lowering must succeed");
    let mut kernel = FrameKernel::new(
        &ir,
        VmConfig {
            sample_rate: program.config.sample_rate,
            block_size: program.config.block_size,
            max_delay_buffer_bytes: program.config.max_delay_buffer_bytes,
            max_vm_memory_bytes: program.config.max_vm_memory_bytes,
            max_event_memory_bytes: program.config.max_event_memory_bytes,
        },
    )
    .expect("kernel creation must succeed");
    let frames = program.typed.render.render_samples as usize;
    let channels = program.bytecode.output.channels();
    let mut result = Vec::with_capacity(frames * channels);
    let mut block = vec![0.0; program.config.block_size * channels];
    while result.len() < frames * channels {
        let remaining = frames - result.len() / channels;
        let count = remaining.min(program.config.block_size);
        let length = count * channels;
        kernel
            .render_into(&mut block[..length])
            .map_err(|error| kernel.map_runtime_error(error))
            .expect("safe kernel render must succeed");
        result.extend_from_slice(&block[..length]);
    }
    result
}

#[test]
fn spec_4_11_fold_seq_accumulates_in_ascending_order_on_vm_and_safe_kernel() {
    let program = compile(
        "let values: Seq<Sig, 3> = [0.1, 0.2, 0.3];\nlet sum: Sig = fold_seq(values, 0.0, (state, element) => state + element);\nlet out = sum;\nrender 0.375ms;",
    );
    let expected = [0.6, 0.6, 0.6];
    assert_eq!(common::vm_values(&program), expected);
    assert_eq!(safe_values(&program), expected);
}

#[test]
fn spec_4_11_each_seq_applies_store_effects_in_ascending_order() {
    let program = compile(
        "let values: Seq<Sig, 3> = [0.1, 0.2, 0.3];\nlet bank: Store<Sig, 1> = store_from_seq([0.0]);\nlet effects = each_seq(values, (element) => store_set(bank, u64(0), element));\nlet out = store_get(bank, u64(0));\nrender 0.375ms;",
    );
    let expected = [0.3, 0.3, 0.3];
    assert_eq!(common::vm_values(&program), expected);
    assert_eq!(safe_values(&program), expected);
}

#[test]
fn spec_4_11_read_only_fold_rejects_store_mutation_with_exact_span() {
    let source = "let values: Seq<Sig, 1> = [0.1];\nlet bank: Store<Sig, 1> = store_from_seq([0.0]);\nlet sum: Sig = fold_seq(values, 0.0, (state, element) => store_set(bank, u64(0), element));\nlet out = sum;\nrender 1ms;";
    let error = common::compile_with_stdlib(source, RenderConfig::default())
        .result
        .expect_err("mutating fold must be rejected")
        .as_diagnostic()
        .expect("source diagnostic")
        .clone();
    assert_eq!(error.code(), ErrorCode::InvalidEventUsage);
    common::assert_primary(
        source,
        &error,
        "fold_seq(values, 0.0, (state, element) => store_set(bank, u64(0), element))",
    );
}

#[test]
fn spec_4_11_runtime_match_executes_only_selected_arm() {
    let program = compile(
        "type Choice = | A { value: Sig } | B { value: Sig };\nlet choices: Seq<Choice, 2> = [A { value: 0.1 }, B { value: 0.2 }];\nlet selected = seq_get(choices, u64(1));\nlet result = match selected { | A { value } => value | B { value } => value };\nlet out = result;\nrender 0.375ms;",
    );
    let expected = [0.2, 0.2, 0.2];
    assert_eq!(common::vm_values(&program), expected);
    assert_eq!(safe_values(&program), expected);
}

#[test]
fn spec_4_11_runtime_match_skips_wrong_arm_checked_failure() {
    let program = compile(
        "type Choice = | A { value: Sig } | B { value: Sig };\nlet choices: Seq<Choice, 2> = [A { value: 0.25 }, B { value: 0.2 }];\nlet selected = seq_get(choices, u64(0));\nlet result = match selected { | A { value } => value | B { value } => select32(ensure(false), value, 0.0) };\nlet out = result;\nrender 0.125ms;",
    );
    assert_eq!(common::vm_values(&program), [0.25]);
    assert_eq!(safe_values(&program), [0.25]);
}

#[test]
fn spec_4_11_runtime_match_preserves_selected_arm_error_origin() {
    let source = "type Choice = | A { value: Sig } | B { value: Sig };\nlet choices: Seq<Choice, 1> = [B { value: 0.2 }];\nlet selected = seq_get(choices, u64(0));\nlet result = match selected { | A { value } => value | B { value } => select32(ensure(false), value, 0.0) };\nlet out = result;\nrender 0.125ms;";
    let program = compile(source);
    let mut vm = create_vm(&program).expect("VM creation must succeed");
    let error = vm
        .render_into(&mut [0.0])
        .expect_err("selected arm must fail");
    let VmRuntimeError::CheckFailed {
        instruction: _,
        sample_index,
    } = error
    else {
        panic!("expected selected-arm check failure, got {error:?}");
    };
    assert_eq!(sample_index, 0);
    let diagnostic = linen::render::runtime_error_diagnostic(&program, error)
        .expect("selected arm origin must be retained");
    assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
    common::assert_primary(source, &diagnostic, "ensure(false)");
}

#[test]
fn spec_4_11_option_runtime_match_supports_none_and_some_patterns() {
    let program = compile(
        "let values: Seq<Option<Sig>, 2> = [None, Some(0.4)];\nlet selected = seq_get(values, u64(1));\nlet result = match selected { | None => 0.0 | Some(value) => value };\nlet out = result;\nrender 0.125ms;",
    );
    assert_eq!(common::vm_values(&program), [0.4]);
    assert_eq!(safe_values(&program), [0.4]);

    let skipped = compile(
        "let values: Seq<Option<Sig>, 1> = [None];\nlet selected = seq_get(values, u64(0));\nlet result = match selected { | None => 0.25 | Some(value) => select32(ensure(false), value, 0.0) };\nlet out = result;\nrender 0.125ms;",
    );
    assert_eq!(common::vm_values(&skipped), [0.25]);
    assert_eq!(safe_values(&skipped), [0.25]);
}

#[test]
fn spec_4_11_nested_runtime_patterns_bind_only_the_selected_payload() {
    let program = compile(
        "type Choice = | A { value: Sig } | B { value: Sig };\ntype Outer = | Wrap { choice: Choice } | Empty;\nlet values: Seq<Outer, 2> = [Empty, Wrap { choice: A { value: 0.35 } }];\nlet selected = seq_get(values, u64(1));\nlet result = match selected { | Wrap { choice: A { value } } => value | Wrap { choice: B { value } } => select32(ensure(false), value, 0.0) | Empty => 0.0 };\nlet out = result;\nrender 0.125ms;",
    );
    assert_eq!(common::vm_values(&program), [0.35]);
    assert_eq!(safe_values(&program), [0.35]);
}

#[test]
fn spec_4_11_fold_threads_structured_accumulator_without_repeating_body() {
    let program = compile(
        "type Pair = { left: Sig, right: Sig };\nlet values: Seq<Sig, 3> = [0.1, 0.2, 0.3];\nlet initial = Pair { left: 0.0, right: 0.0 };\nlet result: Pair = fold_seq(values, initial, (state, element) => Pair { left: state.left + element, right: state.right + element * 2 });\nlet out = result.left + result.right;\nrender 0.125ms;",
    );
    let left = 0.1f32 + 0.2 + 0.3;
    let right = 0.2f32 + 0.4 + 0.6;
    let expected = [left + right];
    assert_eq!(common::vm_values(&program), expected);
    assert_eq!(safe_values(&program), expected);
}

#[test]
fn spec_4_11_empty_loops_return_initial_and_skip_effectful_body() {
    let program = compile(
        "let values: Seq<Sig, 0> = [];\nlet result: Sig = fold_seq(values, 0.4, (state, element) => state + element);\nlet effects = each_seq(values, (element) => select32(ensure(false), element, 0.0));\nlet out = result;\nrender 0.125ms;",
    );
    assert_eq!(common::vm_values(&program), [0.4]);
    assert_eq!(safe_values(&program), [0.4]);
    let expected = independent_layout::seq_live_bytes(&independent_layout::LayoutType::Sig, 0)
        .unwrap()
        + independent_layout::event_loop_bytes(
            &independent_layout::LayoutType::Sig,
            0,
            independent_layout::Layout::new(4, 4),
            4,
        )
        .unwrap();
    assert_eq!(program.ir.event_memory_bytes, expected);
}

#[test]
fn spec_4_11_nested_loops_preserve_capture_and_accumulator_order() {
    let program = compile(
        "let outer: Seq<Sig, 2> = [1.0, 2.0];\nlet inner: Seq<Sig, 2> = [0.1, 0.2];\nlet result: Sig = fold_seq(outer, 0.0, (state, element) => { let subtotal: Sig = fold_seq(inner, 0.0, (nested, item) => nested + item); state + element + subtotal });\nlet out = result;\nrender 0.125ms;",
    );
    let expected = [3.6];
    assert_eq!(common::vm_values(&program), expected);
    assert_eq!(safe_values(&program), expected);
}

#[test]
fn spec_4_11_event_loops_use_current_batch_contract_before_host_dispatch() {
    let program = compile(
        "event input notes: Events<Sig, 2>;\nlet result: Sig = fold_events(notes, 0.4, (state, occurrence) => state + occurrence.payload);\nlet effects = each_events(notes, (occurrence) => select32(ensure(false), occurrence.payload, 0.0));\nlet out = result;\nrender 0.125ms;",
    );
    assert_eq!(common::vm_values(&program), [0.4]);
    assert_eq!(safe_values(&program), [0.4]);
}

#[test]
fn spec_4_11_stateful_loop_call_site_advances_once_per_iteration() {
    let source = "let values: Seq<Sig, 3> = [800.0, 800.0, 800.0];\nlet bank: Store<Sig, 1> = store_from_seq([0.0]);\nlet effects = each_seq(values, (element) => store_set(bank, u64(0), narrow(phase(element))));\nlet out = store_get(bank, u64(0));\nrender 0.375ms;";
    let expected = [0.2, 0.5, 0.8];
    for block_size in [1, 2, 3, 64, 256] {
        let program = common::compile_with_stdlib(
            source,
            RenderConfig {
                sample_rate: 8_000,
                block_size,
                ..RenderConfig::default()
            },
        )
        .result
        .expect("stateful loop must compile");
        assert_eq!(
            common::vm_values(&program),
            expected,
            "block size {block_size}"
        );
        assert_eq!(
            safe_values(&program),
            expected,
            "safe block size {block_size}"
        );
    }
}

#[test]
fn spec_4_11_optimizer_and_debug_stripping_preserve_cfg_samples() {
    let source = "type Choice = | A { value: Sig } | B { value: Sig };\nlet values: Seq<Choice, 2> = [A { value: 0.1 }, B { value: 0.2 }];\nlet selected = seq_get(values, u64(1));\nlet result = match selected { | A { value } => value | B { value } => value };\nlet summands: Seq<Sig, 1> = [0.1];\nlet sum: Sig = fold_seq(summands, result, (state, element) => state + element);\nlet out = sum;\nrender 0.125ms;";
    for optimization in [
        linen::OptimizationLevel::None,
        linen::OptimizationLevel::Baseline,
    ] {
        let mut program = common::compile_with_stdlib_config(
            "input.ln",
            source,
            CompileConfig {
                optimization,
                ..CompileConfig::default()
            },
            RenderConfig {
                sample_rate: 8_000,
                block_size: 2,
                ..RenderConfig::default()
            },
        )
        .result
        .expect("optimized CFG must compile");
        assert_eq!(common::vm_values(&program), [0.3]);
        assert_eq!(safe_values(&program), [0.3]);
        program.bytecode.strip_debug_info();
        assert_eq!(common::vm_values(&program), [0.3]);
        assert_eq!(safe_values(&program), [0.3]);
    }
}

#[test]
fn spec_4_11_loop_frame_memory_has_exact_and_over_limit_outcomes() {
    let source = "let values: Seq<Sig, 3> = [0.1, 0.2, 0.3];\nlet result: Sig = fold_seq(values, 0.0, (state, element) => state + element);\nlet out = result;\nrender 0.125ms;";
    let expected = independent_layout::seq_live_bytes(&independent_layout::LayoutType::Sig, 3)
        .unwrap()
        + independent_layout::event_loop_bytes(
            &independent_layout::LayoutType::Sig,
            0,
            independent_layout::Layout::new(4, 4),
            4,
        )
        .unwrap();
    let program = common::compile_with_stdlib(
        source,
        RenderConfig {
            sample_rate: 8_000,
            block_size: 2,
            max_event_memory_bytes: expected,
            ..RenderConfig::default()
        },
    )
    .result
    .expect("exact loop memory must compile");
    assert_eq!(program.ir.event_memory_bytes, expected);
    assert_eq!(common::vm_values(&program), [0.6]);

    let over = common::compile_with_stdlib(
        source,
        RenderConfig {
            sample_rate: 8_000,
            block_size: 2,
            max_event_memory_bytes: expected - 1,
            ..RenderConfig::default()
        },
    )
    .result
    .expect("over-limit source compiles before VM creation");
    let error = create_vm(&over).expect_err("over-limit loop memory must fail");
    assert!(matches!(
        error,
        linen::vm::VmCreateError::EventMemoryLimit {
            requested,
            limit,
        } if requested == expected && limit == expected - 1
    ));
}

#[test]
fn spec_4_11_generated_folds_match_naive_ascending_recurrence() {
    let literals = ["0.1", "0.2", "0.3", "0.4", "0.5", "0.6"];
    let values = [0.1f32, 0.2, 0.3, 0.4, 0.5, 0.6];
    for capacity in 0..=literals.len() {
        let source_values = literals[..capacity].join(", ");
        let program = compile(&format!(
            "let values: Seq<Sig, {capacity}> = [{source_values}];\nlet result: Sig = fold_seq(values, 0.25, (state, element) => state * 2 + element);\nlet out = result;\nrender 0.125ms;"
        ));
        let expected = values[..capacity]
            .iter()
            .fold(0.25f32, |state, element| state * 2.0 + element);
        assert_eq!(
            common::vm_values(&program),
            [expected],
            "capacity {capacity}"
        );
        assert_eq!(
            safe_values(&program),
            [expected],
            "safe capacity {capacity}"
        );
    }
}

#[test]
fn spec_4_11_verifiers_reject_read_only_effect_loops_at_every_execution_boundary() {
    let source = "let values: Seq<Sig, 1> = [0.1];\nlet bank: Store<Sig, 1> = store_from_seq([0.0]);\nlet effects = each_seq(values, (element) => store_set(bank, u64(0), element));\nlet out = store_get(bank, u64(0));\nrender 0.125ms;";
    let outcome = common::compile_with_stdlib(source, RenderConfig::default());
    let program = outcome.result.expect("effectful loop must compile");
    let mut graph = program.ir.clone();
    for node in &mut graph.nodes {
        if let NodeOp::BoundedLoop { read_only, .. } = &mut node.op {
            *read_only = true;
        }
    }
    assert!(matches!(
        linen::ir::verify(&graph, &outcome.sources),
        Err(linen::ir::IrVerifyError::InvalidControl { .. })
    ));

    let mut bytecode = program.bytecode.clone();
    for instruction in &mut bytecode.instructions {
        if let linen::bytecode::Instruction::BoundedLoop { read_only, .. } = instruction {
            *read_only = true;
        }
    }
    assert!(matches!(
        linen::bytecode::verify(&bytecode),
        Err(linen::bytecode::BytecodeVerifyError::InvalidControlFlow { .. })
    ));

    let mut kernel = FrameKernelIr::lower(&program.bytecode).expect("original kernel must lower");
    for block in &mut kernel.blocks {
        for operation in &mut block.operations {
            if let linen::kernel::KernelOp::BoundedLoop { read_only, .. } = &mut operation.kind {
                *read_only = true;
            }
        }
    }
    assert!(matches!(
        linen::kernel::verify(&kernel),
        Err(linen::kernel::KernelVerifyError::InvalidControlFlow { .. })
    ));
}

#[test]
fn spec_4_11_verifiers_reject_mismatched_runtime_match_result_layouts() {
    let source = "type Choice = | A { value: Sig } | B { value: Sig };\nlet choices: Seq<Choice, 2> = [A { value: 0.1 }, B { value: 0.2 }];\nlet selected = seq_get(choices, u64(1));\nlet result = match selected { | A { value } => value | B { value } => value };\nlet out = result;\nrender 0.125ms;";
    let outcome = common::compile_with_stdlib(source, RenderConfig::default());
    let program = outcome.result.expect("runtime match must compile");
    let mut graph = program.ir.clone();
    for node in &mut graph.nodes {
        if let NodeOp::RuntimeMatch { arms, .. } = &mut node.op {
            arms[1].region.outputs.clear();
        }
    }
    assert!(matches!(
        linen::ir::verify(&graph, &outcome.sources),
        Err(linen::ir::IrVerifyError::InvalidControl { .. })
    ));

    let mut bytecode = program.bytecode.clone();
    for instruction in &mut bytecode.instructions {
        if let linen::bytecode::Instruction::RuntimeMatch { arms, .. } = instruction {
            arms[1].body.outputs.clear();
        }
    }
    assert!(matches!(
        linen::bytecode::verify(&bytecode),
        Err(linen::bytecode::BytecodeVerifyError::InvalidControlFlow { .. })
    ));

    let mut kernel = FrameKernelIr::lower(&program.bytecode).expect("original kernel must lower");
    for block in &mut kernel.blocks {
        for operation in &mut block.operations {
            if let linen::kernel::KernelOp::RuntimeMatch { arms, .. } = &mut operation.kind {
                arms[1].outputs.clear();
            }
        }
    }
    assert!(matches!(
        linen::kernel::verify(&kernel),
        Err(linen::kernel::KernelVerifyError::InvalidControlFlow { .. })
    ));
}

#[test]
fn spec_4_11_loop_body_size_does_not_grow_with_sequence_capacity() {
    let mut body_sizes = Vec::new();
    for capacity in [1, 4, 12] {
        let values = (0..capacity)
            .map(|value| format!("{}.0", value + 1))
            .collect::<Vec<_>>()
            .join(", ");
        let program = compile(&format!(
            "let values: Seq<Sig, {capacity}> = [{values}];\nlet result: Sig = fold_seq(values, 0.0, (state, element) => state + element);\nlet out = result;\nrender 0.125ms;"
        ));
        let loop_instruction = program
            .bytecode
            .instructions
            .iter()
            .find_map(|instruction| match instruction {
                linen::bytecode::Instruction::BoundedLoop { body, .. } => Some(body),
                _ => None,
            })
            .expect("fold must lower to a bounded loop");
        body_sizes.push(loop_instruction.instructions.len());
    }
    assert_eq!(body_sizes, [2, 2, 2]);
}

#[test]
fn spec_4_11_late_fold_error_stops_iteration_and_preserves_origin() {
    let source = "let values: Seq<Sig, 2> = [0.0, 1.0];\nlet result: Sig = fold_seq(values, 0.0, (state, element) => { let checked = ensure(element == 0.0); state + element });\nlet out = result;\nrender 0.125ms;";
    let program = compile(source);
    let mut vm = create_vm(&program).expect("VM creation must succeed");
    let error = vm
        .render_into(&mut [0.0])
        .expect_err("second reducer iteration must fail");
    assert!(matches!(
        error,
        VmRuntimeError::CheckFailed {
            sample_index: 0,
            ..
        }
    ));
    let diagnostic = linen::render::runtime_error_diagnostic(&program, error)
        .expect("fold error origin must resolve");
    common::assert_primary(source, &diagnostic, "ensure(element == 0.0)");

    let ir = FrameKernelIr::lower(&program.bytecode).expect("kernel lowering must succeed");
    let mut kernel = FrameKernel::new(
        &ir,
        VmConfig {
            sample_rate: program.config.sample_rate,
            block_size: program.config.block_size,
            max_delay_buffer_bytes: program.config.max_delay_buffer_bytes,
            max_vm_memory_bytes: program.config.max_vm_memory_bytes,
            max_event_memory_bytes: program.config.max_event_memory_bytes,
        },
    )
    .expect("kernel creation must succeed");
    let error = kernel
        .render_into(&mut [0.0])
        .map_err(|error| kernel.map_runtime_error(error))
        .expect_err("safe fold iteration must fail identically");
    assert!(matches!(
        error,
        VmRuntimeError::CheckFailed {
            sample_index: 0,
            ..
        }
    ));
}

#[test]
fn spec_4_11_effectful_body_supports_fresh_store_with_static_initial() {
    let program = compile(
        "let values: Seq<Sig, 3> = [0.1, 0.2, 0.3];\nlet bank: Store<Sig, 1> = store_from_seq([0.0]);\nlet effects = each_seq(values, (element) => { let local: Store<Sig, 1> = store_from_seq([0.0]); let changed = store_set(local, u64(0), element); store_set(bank, u64(0), store_get(local, u64(0))) });\nlet out = store_get(bank, u64(0));\nrender 0.125ms;",
    );
    assert_eq!(common::vm_values(&program), [0.3]);
    assert_eq!(safe_values(&program), [0.3]);
}

#[test]
fn spec_4_11_nested_delay_counts_against_the_existing_delay_budget() {
    let source = "let values: Seq<Sig, 1> = [0.1];\nlet effects = each_seq(values, (element) => delay(element, 0.001));\nlet out = 0.0;\nrender 0.125ms;";
    let error = common::compile_with_stdlib(
        source,
        RenderConfig {
            sample_rate: 8_000,
            block_size: 2,
            max_delay_buffer_bytes: 4,
            ..RenderConfig::default()
        },
    )
    .result
    .expect_err("nested delay must exceed the configured budget")
    .as_diagnostic()
    .expect("delay budget diagnostic")
    .clone();
    assert_eq!(error.code(), ErrorCode::DelayMemoryLimit);
    common::assert_primary(source, &error, "0.001");
}
