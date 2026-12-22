mod common;

#[path = "../test-support/reference/event/layout.rs"]
mod layout;

use std::panic::{AssertUnwindSafe, catch_unwind};

use linen::bytecode::{self, GroupOperand, Instruction, WordRegister};
use linen::ir::{NodeOp, ValueType};
use linen::kernel::{FrameKernel, FrameKernelIr, KernelOp};
use linen::render::runtime_error_diagnostic;
use linen::vm::{Vm, VmConfig, VmRuntimeError};
use linen::{ErrorCode, EventConfig, EventLoopDescriptor, EventScalarType, RenderConfig};

fn render_until_error_vm(program: &linen::CompiledProgram) -> (VmRuntimeError, linen::Diagnostic) {
    let config = VmConfig {
        sample_rate: program.config.sample_rate,
        block_size: program.config.block_size,
        ..VmConfig::default()
    };
    let mut vm = Vm::new(&program.bytecode, config).unwrap();
    let mut block = vec![0.0_f32; program.config.block_size];
    for _ in 0..1000 {
        if let Err(error) = vm.render_into(&mut block) {
            let diagnostic =
                runtime_error_diagnostic(program, error).expect("source event diagnostic");
            return (error, diagnostic);
        }
    }
    panic!("expected VM runtime error within 1000 blocks");
}

fn render_until_error_safe(
    program: &linen::CompiledProgram,
) -> (VmRuntimeError, linen::Diagnostic) {
    let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
    let mut kernel = FrameKernel::new(
        &ir,
        VmConfig {
            sample_rate: program.config.sample_rate,
            block_size: program.config.block_size,
            ..VmConfig::default()
        },
    )
    .unwrap();
    let mut block = vec![0.0_f32; program.config.block_size];
    for _ in 0..1000 {
        if let Err(error) = kernel.render_into(&mut block) {
            let mapped = kernel.map_runtime_error(error);
            let diagnostic =
                runtime_error_diagnostic(program, mapped).expect("source event diagnostic");
            return (mapped, diagnostic);
        }
    }
    panic!("expected safe kernel runtime error within 1000 blocks");
}

#[test]
fn spec_4_11_source_event_diagnostics_match_exactly_between_vm_and_safe_kernel() {
    let cases: [(&str, &str, bool); 5] = [
        (
            r#"
event output bus: Events<Sig, 2>;
let values: Seq<Sig, 3> = [1.0, 2.0, 3.0];
let effects = each_seq(values, (element) => emit(bus, element));
let out: Sig = fold_events(bus, 0.0, (state, occurrence) => state + occurrence.payload);
render 0.25ms;
"#,
            "emit(bus, element)",
            false,
        ),
        (
            r#"
let s = scheduler<Sig, 1>();
let values: Seq<Sig, 2> = [1.0, 2.0];
let sum: Sig = fold_seq(values, 0.0, (a, b) => a + b);
let first = schedule(s, u64(4), sum);
let second = schedule(s, u64(5), sum);
let out = sum;
render 0.25ms;
"#,
            "schedule(s, u64(5), sum)",
            false,
        ),
        (
            r#"
event output bus: Events<Sig, 1>;
let wrap = (target: Events<Sig, 1>, v: Sig): ScheduleResult => emit(target, v);
let first = wrap(bus, 1.0);
let second = wrap(bus, 2.0);
let out: Sig = fold_events(bus, 0.0, (state, occurrence) => state + occurrence.payload);
render 0.25ms;
"#,
            "emit(target, v)",
            true,
        ),
        (
            r#"
let values: Seq<Sig, 2> = [1.0, 2.0];
let tick = feedback(previous: U64, u64(0)) { previous + u64(1) };
let idx = tick + u64(1);
let bad = seq_get(values, idx);
let out = bad;
render 0.25ms;
"#,
            "seq_get(values, idx)",
            false,
        ),
        (
            r#"
type Choice = | A { v: Sig } | B { v: Sig };
event output bus: Events<Sig, 1>;
let pick = A { v: 1.0 };
let first = emit(bus, 1.0);
let picked: Sig = match pick { | A { v } => { let e = emit(bus, v); v } | B { v } => v };
let out = picked;
render 0.25ms;
"#,
            "emit(bus, v)",
            false,
        ),
    ];

    for (index, (source, expected_primary, expect_secondary)) in cases.into_iter().enumerate() {
        let config = RenderConfig {
            block_size: 8,
            ..RenderConfig::default()
        };
        let program = linen::compile(source, config).unwrap().result.unwrap();
        let (vm_raw, vm_diag) = render_until_error_vm(&program);
        let (safe_raw, safe_diag) = render_until_error_safe(&program);
        assert_eq!(vm_raw, safe_raw, "case {index} raw runtime error parity");
        assert_eq!(vm_diag, safe_diag, "case {index} full Diagnostic parity");
        let span = vm_diag.primary().span();
        assert_eq!(span.source().index(), 0);
        assert_eq!(&source[span.start()..span.end()], expected_primary);
        assert_eq!(
            !vm_diag.secondary().is_empty(),
            expect_secondary,
            "case {index} secondary inline chain expectation"
        );
    }
}

#[test]
fn spec_4_11_mutation_limit_e4011_diagnostic_matches_vm_and_safe() {
    let source = r#"
event output bus: Events<Sig, 2>;
let bank: Store<Sig, 1> = store_from_seq([0.0]);
let first = emit(bus, 1.0);
let a = store_set(bank, u64(0), 1.0);
let b = store_set(bank, u64(0), 2.0);
let out: Sig = store_get(bank, u64(0)) + 0.0;
render 0.25ms;
"#;
    let outcome = linen::compile(source, RenderConfig::default()).unwrap();
    let program = outcome.result.unwrap();
    let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
    let event_config = EventConfig {
        max_event_mutations_per_frame: 1,
        ..EventConfig::default()
    };
    let vm_config = VmConfig {
        block_size: 8,
        ..VmConfig::default()
    };
    let mut vm = Vm::new_with_event_config(&program.bytecode, vm_config, &event_config).unwrap();
    let mut kernel = FrameKernel::new_with_event_config(&ir, vm_config, &event_config).unwrap();
    let vm_err = vm.render_into(&mut [0.0_f32; 8]).unwrap_err();
    let safe_err = kernel
        .render_into(&mut [0.0_f32; 8])
        .map_err(|error| kernel.map_runtime_error(error))
        .unwrap_err();
    assert_eq!(vm_err, safe_err);
    let vm_diag = runtime_error_diagnostic(&program, vm_err).unwrap();
    let safe_diag = runtime_error_diagnostic(&program, safe_err).unwrap();
    assert_eq!(vm_diag, safe_diag);
    assert_eq!(vm_diag.code(), ErrorCode::MutationLimit);
    assert_eq!(vm_diag.sample_index(), Some(0));
    common::assert_primary(source, &vm_diag, "store_set(bank, u64(0), 1.0)");
}

fn two_loop_program() -> linen::CompiledProgram {
    let source = r#"
event stream a: Events<Sig, 2>;
event stream b: Events<Sig, 2>;
let sum_a: Sig = fold_events(a, 0.0, (state, occurrence) => state + occurrence.payload);
let sum_b: Sig = fold_events(b, 0.0, (state, occurrence) => state + occurrence.payload);
let out = sum_a + sum_b;
render 1ms;
"#;
    linen::compile(source, RenderConfig::default())
        .unwrap()
        .result
        .unwrap()
}

#[test]
fn spec_4_11_verifiers_reject_event_read_outside_loop_or_with_foreign_control_or_index() {
    let program = two_loop_program();

    for index_value in [1_u64, 1000_u64] {
        let mut bc = program.bytecode.clone();
        bc.strip_debug_info();
        let w0 = bc.word_register_count;
        bc.word_register_count += 2;
        let pos = bc.instructions.len() - 1;
        bc.instructions.insert(
            pos,
            Instruction::ConstWord {
                dst: WordRegister::new(w0),
                value: index_value,
            },
        );
        bc.instructions.insert(
            pos + 1,
            Instruction::EventRead {
                dst: GroupOperand::Word(WordRegister::new(w0 + 1)),
                index: WordRegister::new(w0),
                control: bc.event_loops[0].control,
                leaf: 0,
            },
        );
        assert!(
            bytecode::verify(&bc).is_err(),
            "bytecode::verify must reject top-level EventRead (index={index_value})"
        );
        assert!(FrameKernelIr::lower(&bc).is_err());
    }

    // Loop A body with loop B's control and loop A's own index register: isolates control mismatch.
    let mut foreign_control = program.bytecode.clone();
    foreign_control.strip_debug_info();
    let mut loops_seen = Vec::new();
    for instruction in &foreign_control.instructions {
        if let Instruction::BoundedLoop {
            control,
            index,
            event: Some(_),
            ..
        } = instruction
        {
            loops_seen.push((*control, *index));
        }
    }
    assert!(loops_seen.len() >= 2);
    let loop_a_control = loops_seen[0].0;
    let loop_a_index = loops_seen[0].1;
    let loop_b_control = loops_seen[1].0;
    for instruction in &mut foreign_control.instructions {
        if let Instruction::BoundedLoop { control, body, .. } = instruction
            && *control == loop_a_control
        {
            let origin = body.origins[0].clone();
            let source_index = body.sources[0];
            body.instructions.push(Instruction::EventRead {
                dst: GroupOperand::Word(WordRegister::new(foreign_control.word_register_count)),
                index: loop_a_index,
                control: loop_b_control,
                leaf: 0,
            });
            foreign_control.word_register_count += 1;
            body.origins.push(origin);
            body.sources.push(source_index);
        }
    }
    assert!(
        bytecode::verify(&foreign_control).is_err(),
        "EventRead in loop A referencing loop B control must fail bytecode verify"
    );

    // Loop A body with loop A's own control but wrong index register: isolates index mismatch.
    let mut wrong_index = program.bytecode.clone();
    wrong_index.strip_debug_info();
    let wrong_word = wrong_index.word_register_count;
    wrong_index.word_register_count += 1;
    for instruction in &mut wrong_index.instructions {
        if let Instruction::BoundedLoop { control, body, .. } = instruction
            && *control == loop_a_control
        {
            let origin = body.origins[0].clone();
            let source_index = body.sources[0];
            body.instructions.push(Instruction::ConstWord {
                dst: WordRegister::new(wrong_word),
                value: 0,
            });
            body.instructions.push(Instruction::EventRead {
                dst: GroupOperand::Word(WordRegister::new(wrong_word)),
                index: WordRegister::new(wrong_word),
                control: loop_a_control,
                leaf: 0,
            });
            body.origins.push(origin.clone());
            body.origins.push(origin);
            body.sources.push(source_index);
            body.sources.push(source_index);
        }
    }
    assert!(
        bytecode::verify(&wrong_index).is_err(),
        "EventRead with non-loop index register must fail bytecode verify"
    );

    // FrameKernelIr direct mutation: change only control of loop A reads to loop B control (same leaf types).
    let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
    let mut bad_ir = ir.clone();
    let mut changed = 0;
    for block in &mut bad_ir.blocks {
        for op in &mut block.operations {
            if let KernelOp::EventRead { control, .. } = &mut op.kind
                && *control == loop_a_control
            {
                *control = loop_b_control;
                changed += 1;
            }
        }
    }
    assert!(changed > 0, "expected EventRead operations in kernel IR");
    assert!(
        linen::kernel::verify(&bad_ir).is_err(),
        "kernel::verify must reject EventRead with foreign control"
    );
    assert!(FrameKernel::new(&bad_ir, VmConfig::default()).is_err());
}

#[test]
fn spec_4_11_loop_index_register_cannot_be_overwritten_in_loop_body() {
    let program = two_loop_program();
    let mut bc = program.bytecode.clone();
    bc.strip_debug_info();
    let mut patched = false;
    for instruction in &mut bc.instructions {
        if let Instruction::BoundedLoop {
            index,
            body,
            event: Some(_),
            ..
        } = instruction
        {
            let loop_index = *index;
            // Insert ConstWord writing the loop's own index register at start of body.
            body.instructions.insert(
                0,
                Instruction::ConstWord {
                    dst: loop_index,
                    value: 0,
                },
            );
            let origin = body.origins[0].clone();
            let source_index = body.sources[0];
            body.origins.insert(0, origin);
            body.sources.insert(0, source_index);
            patched = true;
            break;
        }
    }
    assert!(patched);
    assert!(
        bytecode::verify(&bc).is_err(),
        "writing loop index register inside its body breaks snapshot index invariant"
    );
}

#[test]
fn spec_4_11_ir_read_only_verifier_rejects_phase_with_reset() {
    let source = r#"
let p: Sig64 = phase_with_reset(false, 440.0);
let values: Seq<Sig, 1> = [1.0];
let s: Sig = fold_seq(values, 0.0, (state, element) => {
  let unused = 0.5;
  state + element
});
let out = narrow(p) + s;
render 1ms;
"#;
    let outcome = linen::compile(source, RenderConfig::default()).unwrap();
    let program = outcome.result.unwrap();
    let mut graph = program.ir.clone();
    let (reset_id, frequency_id) = graph
        .nodes
        .iter()
        .find_map(|node| match &node.op {
            NodeOp::PhaseWithReset { reset, frequency } => Some((*reset, *frequency)),
            _ => None,
        })
        .expect("phase_with_reset inputs");

    let mut patched_loop = false;
    for node in &mut graph.nodes {
        if let NodeOp::BoundedLoop {
            body, read_only, ..
        } = &mut node.op
            && *read_only
        {
            for body_node in &mut body.nodes {
                if matches!(body_node.op, NodeOp::ConstFloat(_)) {
                    body_node.op = NodeOp::PhaseWithReset {
                        reset: reset_id,
                        frequency: frequency_id,
                    };
                    body_node.result_type = ValueType::Sig64;
                    patched_loop = true;
                    break;
                }
            }
        }
    }
    assert!(patched_loop, "expected mutable loop body node to patch");
    assert!(
        linen::ir::verify(&graph, &outcome.sources).is_err(),
        "ir::verify must reject PhaseWithReset in read_only loop"
    );
}

#[test]
fn spec_4_11_metadata_cardinality_verifiers_reject_unbudgeted_descriptors() {
    let program = two_loop_program();
    let mut extra_loop = program.bytecode.clone();
    let base = extra_loop.event_loops[0].clone();
    extra_loop.event_loops.push(EventLoopDescriptor {
        control: 10_000,
        stream: base.stream,
        capacity: base.capacity,
        leaves_per_event: base.leaves_per_event,
        leaf_types: base.leaf_types.clone(),
    });
    assert!(
        bytecode::verify(&extra_loop).is_err(),
        "unreferenced extra EventLoopDescriptor allocates untracked snapshot memory"
    );

    let mut extra_emit = program.bytecode.clone();
    extra_emit.emit_payloads.push(vec![EventScalarType::Sig]);
    assert!(
        bytecode::verify(&extra_emit).is_err(),
        "extra emit_payloads entry diverges result scratch memory from instructions"
    );
}

#[test]
fn spec_4_11_event_memory_field_and_payload_layout_bytes_cannot_bypass_budget() {
    let source = r#"
event input notes: Events<Sig, 4>;
event stream s: Events<U64, 3>;
let pending = scheduler<Sig, 2>();
let out: Sig = 0.0;
render 1ms;
"#;
    let program = linen::compile(source, RenderConfig::default())
        .unwrap()
        .result
        .unwrap();
    let honest_bytes = program.bytecode.event_memory_bytes;
    assert!(honest_bytes > 0);

    let mut forged = program.bytecode.clone();
    forged.event_memory_bytes = 0;
    assert!(bytecode::verify(&forged).is_err());
    assert!(
        Vm::new(
            &forged,
            VmConfig {
                max_event_memory_bytes: 0,
                ..VmConfig::default()
            }
        )
        .is_err(),
        "Vm must reject over-limit program even when event_memory_bytes field is forged to 0"
    );
    assert!(Vm::new(&forged, VmConfig::default()).is_err());

    let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
    let mut forged_ir = ir.clone();
    forged_ir.event_memory_bytes = 0;
    assert!(linen::kernel::verify(&forged_ir).is_err());
    assert!(
        FrameKernel::new(
            &forged_ir,
            VmConfig {
                max_event_memory_bytes: 0,
                ..VmConfig::default()
            }
        )
        .is_err()
    );

    let mut altered_layout_field = program.bytecode.clone();
    for descriptor in &mut altered_layout_field.events {
        descriptor.payload_layout_bytes = 0;
    }
    assert!(bytecode::verify(&altered_layout_field).is_ok());
    assert!(
        Vm::new(
            &altered_layout_field,
            VmConfig {
                max_event_memory_bytes: honest_bytes,
                ..VmConfig::default()
            }
        )
        .is_ok(),
        "exact canonical budget must succeed regardless of informational payload_layout_bytes"
    );
    assert!(
        matches!(
            Vm::new(
                &altered_layout_field,
                VmConfig {
                    max_event_memory_bytes: honest_bytes - 1,
                    ..VmConfig::default()
                }
            ),
            Err(linen::vm::VmCreateError::EventMemoryLimit { .. })
        ),
        "over-limit canonical budget must still fail with EventMemoryLimit"
    );
}

#[test]
fn spec_4_11_loop_frame_budget_matches_independent_layout_formula() {
    for (capacity, source) in [
        (
            0_u64,
            "let values: Seq<Sig, 0> = [];\nlet result: Sig = fold_seq(values, 0.4, (state, element) => state + element);\nlet out = result;\nrender 0.125ms;",
        ),
        (
            3_u64,
            "let values: Seq<Sig, 3> = [0.1, 0.2, 0.3];\nlet result: Sig = fold_seq(values, 0.0, (state, element) => state + element);\nlet out = result;\nrender 0.125ms;",
        ),
    ] {
        let program = common::compile_with_stdlib(source, RenderConfig::default())
            .result
            .unwrap();
        let seq_bytes =
            layout::seq_live_bytes(&layout::LayoutType::Sig, capacity as usize).unwrap();
        let frame_bytes =
            layout::event_loop_bytes(&layout::LayoutType::Sig, 0, layout::Layout::new(4, 4), 4)
                .unwrap();
        assert_eq!(program.ir.event_memory_bytes, seq_bytes + frame_bytes);
        assert_eq!(
            program.bytecode.event_memory_bytes,
            program.ir.event_memory_bytes
        );
    }

    let base_source = "event output bus: Events<Sig, 2>;\nlet first = emit(bus, 1.0);\nlet out: Sig = 0.0;\nrender 0.125ms;";
    let loop_source = "event output bus: Events<Sig, 2>;\nlet first = emit(bus, 1.0);\nlet result: Sig = fold_events(bus, 0.0, (state, occurrence) => state + occurrence.payload);\nlet out: Sig = result;\nrender 0.125ms;";
    let base = common::compile_with_stdlib(base_source, RenderConfig::default())
        .result
        .unwrap();
    let with_loop = common::compile_with_stdlib(loop_source, RenderConfig::default())
        .result
        .unwrap();
    let expected_loop =
        layout::event_loop_bytes(&layout::LayoutType::Sig, 2, layout::Layout::new(4, 4), 4)
            .unwrap();
    assert_eq!(
        with_loop.ir.event_memory_bytes - base.ir.event_memory_bytes,
        expected_loop
    );
}

#[test]
fn spec_4_11_large_capacity_checkpoint_and_sum_overflow_return_e2308_without_panic() {
    let m = usize::MAX as u128;
    let fixed_one_internal_stream =
        2_u128 * 16 + 2 * u128::try_from(layout::report_bytes(4).unwrap()).unwrap() + 2_u128 * 40;

    // Single internal stream total = 2 * (24 + 32*N) + fixed == 64*N + 48 + fixed.
    let step = 64_u128;
    let const_term = 48_u128 + fixed_one_internal_stream;
    let n_batch_fit = ((m - const_term) / step) as u64;
    assert!(u128::from(n_batch_fit) * step + const_term <= m);
    assert!(u128::from(n_batch_fit + 1) * step + const_term > m);

    let n_batch_over = n_batch_fit + 1;
    for (label, source, needle, expect_ok) in [
        (
            "stream checkpoint fits",
            format!(
                "event stream s: Events<U64, {n_batch_fit:#x}>;\nlet out: Sig = 0.0;\nrender 1ms;"
            ),
            format!("{n_batch_fit:#x}"),
            true,
        ),
        (
            "stream checkpoint overflows",
            format!(
                "event stream s: Events<U64, {n_batch_over:#x}>;\nlet out: Sig = 0.0;\nrender 1ms;"
            ),
            format!("{n_batch_over:#x}"),
            false,
        ),
    ] {
        let result = catch_unwind(AssertUnwindSafe(|| {
            linen::compile(&source, RenderConfig::default())
        }));
        let outcome = result.unwrap_or_else(|_| panic!("{label} panicked inside compile()"));
        let outcome = outcome.expect("valid render config");
        if expect_ok {
            assert!(outcome.result.is_ok(), "{label} must fit usize and compile");
        } else {
            let diagnostic = outcome
                .result
                .expect_err("overflowing checkpoint must fail with E2308")
                .as_diagnostic()
                .expect("diagnostic")
                .clone();
            assert_eq!(diagnostic.code(), ErrorCode::InvalidCapacity, "{label}");
            common::assert_primary(&source, &diagnostic, &needle);
        }
    }

    for (source, needle) in [
        (
            include_str!("../fixtures/regression/stage-08c8-capacity-checkpoint-overflow.ln"),
            "0x7ffffffffffffff",
        ),
        (
            include_str!("../fixtures/regression/stage-08c8-scheduler-checkpoint-overflow.ln"),
            "0x3ffffffffffffff",
        ),
    ] {
        let result = catch_unwind(AssertUnwindSafe(|| {
            linen::compile(source, RenderConfig::default())
        }));
        let outcome = result.unwrap_or_else(|_| panic!("compile panicked for {source}"));
        let outcome = outcome.unwrap();
        let diagnostic = outcome
            .result
            .expect_err("must fail E2308")
            .as_diagnostic()
            .expect("diagnostic")
            .clone();
        assert_eq!(diagnostic.code(), ErrorCode::InvalidCapacity);
        common::assert_primary(source, &diagnostic, needle);
    }

    let mut n_two = ((m / 4) / 32) as u64;
    loop {
        let one = 2 * (24 + 32 * u128::from(n_two));
        let prev_two = 2 * (2 * (24 + 32 * u128::from(n_two - 1)));
        if one <= m && 2 * one > m && prev_two <= m {
            break;
        }
        n_two += 1;
    }
    assert!(
        24_u128 + 32 * u128::from(n_two) <= m,
        "each live batch fits usize"
    );
    let sum_source = format!(
        "event stream a: Events<U64, {n_two:#x}>;\nevent stream b: Events<U64, {n_two:#x}>;\nlet out: Sig = 0.0;\nrender 1ms;"
    );
    let needle_b = format!("{n_two:#x}");
    let result = catch_unwind(AssertUnwindSafe(|| {
        linen::compile(&sum_source, RenderConfig::default())
    }));
    let outcome = result.unwrap_or_else(|_| panic!("two-stream sum overflow panicked"));
    let diagnostic = outcome
        .unwrap()
        .result
        .expect_err("two-stream sum overflow must fail E2308")
        .as_diagnostic()
        .expect("diagnostic")
        .clone();
    assert_eq!(diagnostic.code(), ErrorCode::InvalidCapacity);
    let second_occurrence = sum_source.rfind(&needle_b).unwrap();
    assert_eq!(
        (
            diagnostic.primary().span().start(),
            diagnostic.primary().span().end()
        ),
        (second_occurrence, second_occurrence + needle_b.len()),
        "second stream capacity literal span"
    );

    let max_source =
        "event stream s: Events<U64, 0xffffffffffffffff>;\nlet out: Sig = 0.0;\nrender 1ms;";
    let max_diag = linen::compile(max_source, RenderConfig::default())
        .unwrap()
        .result
        .expect_err("u64::MAX capacity fails E2308")
        .as_diagnostic()
        .unwrap()
        .clone();
    assert_eq!(max_diag.code(), ErrorCode::InvalidCapacity);
    common::assert_primary(max_source, &max_diag, "0xffffffffffffffff");
}
