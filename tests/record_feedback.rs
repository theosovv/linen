mod common;

#[path = "../test-support/reference/record.rs"]
mod record_reference;

use common::{assert_reset_repeats, vm_values};
use linen::bytecode::{
    BytecodeVerifyError, FeedbackOperand, GroupOperand, Instruction, Operand, StateId,
};
use linen::ir::{IrVerifyError, LazyRegion, Node, NodeId, NodeOp, StateGroupId, ValueType};
use linen::module::ModuleSourceSet;
use linen::vm::{Vm, VmConfig, VmCreateError, VmRuntimeError};
use linen::{
    CompileConfig, ErrorCode, OptimizationLevel, RenderConfig, RenderError, check, compile_modules,
    compile_with_config, create_vm, render,
};
use record_reference::{NaiveGroup, Primitive};

#[test]
fn spec_4_8_9_record_feedback_returns_output_and_commits_only_next() {
    let source = r#"
type State = { value: Sig64 };
let result = feedback(previous: State, State { value: 0 }) {
  let next = previous.value + 1;
  step(previous.value + 100, State { value: next })
};
let out = narrow(result);
render 1ms;
"#;
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let program = compile_with_config(
            "record-feedback.ln",
            source,
            CompileConfig {
                optimization,
                ..CompileConfig::default()
            },
            RenderConfig {
                block_size: 3,
                ..RenderConfig::default()
            },
        )
        .expect("valid render config")
        .result
        .expect("record feedback must compile");
        let values = vm_values(&program);
        assert_eq!(values.len(), 48);
        for (index, value) in values.into_iter().enumerate() {
            assert_eq!(value, 100.0 + index as f32, "sample {index}");
        }
    }
}

#[test]
fn spec_4_8_9_source_rbj_compiles_and_matches_native_baseline() {
    let mut expected = Vec::new();
    let mut history = [0.0; 4];
    for _ in 0..48 {
        expected.push(
            record_reference::biquad_sample(&mut history, 0.5, 480.0, 0.707, 48_000).unwrap(),
        );
    }
    let mut sources = ModuleSourceSet::new(
        "main.ln",
        "use \"stdlib/filters.ln\" as filters; let out = filters.biquad_lowpass(0.5, 480, 0.707); render 1ms;",
    )
    .unwrap();
    sources
        .add_module(
            "stdlib/constants.ln",
            include_str!("../stdlib/constants.ln"),
        )
        .unwrap();
    sources
        .add_module("stdlib/filters.ln", include_str!("../stdlib/filters.ln"))
        .unwrap();
    let source = compile_modules(
        &sources,
        CompileConfig::default(),
        RenderConfig {
            block_size: 3,
            ..RenderConfig::default()
        },
    )
    .expect("valid render config")
    .result
    .expect("source RBJ must compile");
    assert_eq!(vm_values(&source), expected);
}

fn compile_record(
    source: &str,
    optimization: OptimizationLevel,
    block_size: usize,
) -> linen::CompiledProgram {
    compile_with_config(
        "record-feedback.ln",
        source,
        CompileConfig {
            optimization,
            ..CompileConfig::default()
        },
        RenderConfig {
            block_size,
            ..RenderConfig::default()
        },
    )
    .expect("valid render config")
    .result
    .expect("record feedback source must compile")
}

fn assert_static_error(source: &str, code: ErrorCode, needle: &str, primary: &str) {
    let outcome = check(source);
    let diagnostic = outcome
        .result
        .expect_err("invalid record feedback must fail");
    assert_eq!(diagnostic.code(), code, "source: {source}");
    assert_eq!(diagnostic.primary().span().source().index(), 0);
    let needle_start = source
        .find(needle)
        .unwrap_or_else(|| panic!("missing expected primary {needle:?} in {source}"));
    let relative = needle
        .find(primary)
        .unwrap_or_else(|| panic!("{primary:?} is not inside {needle:?}"));
    let start = needle_start + relative;
    assert_eq!(
        (
            diagnostic.primary().span().start(),
            diagnostic.primary().span().end()
        ),
        (start, start + primary.len()),
        "source: {source}"
    );
}

fn generated_record_source(fields: usize) -> String {
    let mut source = String::from("type State = {");
    for field in 0..fields {
        source.push_str(&format!("f{field}: Sig64,"));
    }
    source.push_str("}; let out = narrow(feedback(previous: State, State {");
    for field in 0..fields {
        source.push_str(&format!("f{field}: 0,"));
    }
    source.push_str("}) { step(previous.f0 + 100, State {");
    for field in 0..fields {
        source.push_str(&format!("f{field}: previous.f{field} + {},", field + 1));
    }
    source.push_str("}) }); render 1ms;");
    source
}

#[test]
fn spec_4_8_9_independent_naive_group_rejects_failed_commit_without_prefix() {
    let initial = vec![Primitive::F64(1.0), Primitive::F64(2.0)];
    let mut group = NaiveGroup::new(initial.clone());
    group
        .commit(&[Primitive::F64(10.0)], &initial)
        .expect("finite commit must succeed");
    assert_eq!(group.current(), initial);
    let before = group.current().to_vec();
    assert!(
        group
            .commit(
                &[Primitive::F64(20.0)],
                &[Primitive::F64(30.0), Primitive::F64(f64::NAN)],
            )
            .is_err()
    );
    assert_eq!(group.current(), before);
    group.reset();
    assert_eq!(group.current(), initial);
}

#[test]
fn spec_4_8_9_static_state_step_and_initial_diagnostics_have_exact_spans() {
    for (source, code, needle, primary) in [
        (
            "type Empty = {}; let out = feedback(p: Empty, Empty {}) { step(1, Empty {}) }; render 1ms;",
            ErrorCode::TypeMismatch,
            "Empty, Empty",
            "Empty",
        ),
        (
            "type Bad = { flag: Bool }; let out = feedback(p: Bad, Bad { flag: true }) { step(true, Bad { flag: true }) }; render 1ms;",
            ErrorCode::TypeMismatch,
            "Bool",
            "Bool",
        ),
        (
            "type S = { v: Sig64 }; let x = phase(1); let out = feedback(p: S, S { v: x }) { step(p.v, S { v: p.v }) }; render 1ms;",
            ErrorCode::TypeMismatch,
            "v: x",
            "x",
        ),
        (
            "type S = { v: Sig64 }; let zero = S { v: 0 }; let out = narrow(feedback(p: S, zero) { step(p.v, S { v: p.v }) }); render 1ms;",
            ErrorCode::TypeMismatch,
            "zero) {",
            "zero",
        ),
        (
            "type S = { v: Sig64 }; let out = narrow(feedback(p: S, S { v: 0 }) { p.v }); render 1ms;",
            ErrorCode::TypeMismatch,
            "p.v });",
            "p.v",
        ),
        (
            "type S = { v: Sig64 }; let out = narrow(feedback(p: S, S { v: 0 }) { step(1, S { v: p.v }) }); render 1ms;",
            ErrorCode::TypeMismatch,
            "1, S",
            "1",
        ),
        (
            "type S = { v: Sig64 }; let out = narrow(feedback(p: S, S { v: 0 }) { step(p.v, p.v) }); render 1ms;",
            ErrorCode::TypeMismatch,
            "p.v) });",
            "p.v",
        ),
        (
            "type O = { bad: Float, good: Sig64 }; type S = { v: Sig64 }; let out = narrow(feedback(p: S, S { v: 0 }) { step(O { bad: 1, good: p.v }, S { v: p.v }) }); render 1ms;",
            ErrorCode::TypeMismatch,
            "O { bad: 1, good: p.v }",
            "O { bad: 1, good: p.v }",
        ),
        (
            "type S = { v: Sig }; let out = feedback(p: S, S { v: 1e300 }) { step(p.v, S { v: p.v }) }; render 1ms;",
            ErrorCode::InvalidFloat,
            "1e300",
            "1e300",
        ),
    ] {
        assert_static_error(source, code, needle, primary);
    }

    check(
        "type O = {}; type S = { v: Sig64 }; let out = narrow(feedback(p: S, S { v: 0 }) { step(O {}, S { v: p.v }) }); render 1ms;",
    )
    .result
    .expect_err("empty structured output must be rejected");
}

#[test]
fn spec_4_8_9_generated_flat_states_cover_sizes_and_exact_resource_limits() {
    for fields in [1, 2, 4, 32] {
        let source = generated_record_source(fields);
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            let program = compile_record(&source, optimization, 3);
            let reads = program
                .bytecode
                .instructions
                .iter()
                .filter(|instruction| matches!(instruction, Instruction::FeedbackGroupRead { .. }))
                .count();
            let writes = program
                .bytecode
                .instructions
                .iter()
                .filter(|instruction| matches!(instruction, Instruction::FeedbackGroupWrite { .. }))
                .count();
            assert_eq!(
                (reads, writes, program.bytecode.state_count),
                (fields, fields, fields)
            );
            assert_eq!(
                program
                    .ir
                    .nodes
                    .iter()
                    .filter(|node| node.result_type == ValueType::Unit)
                    .count(),
                1
            );
            for node in &program.ir.nodes {
                let descriptor = node.op.descriptor(node.result_type);
                match &node.op {
                    NodeOp::FeedbackGroupRead { .. } => {
                        assert_eq!(descriptor.capability, linen::sema::RuntimeCapability::Delay);
                        assert_eq!(descriptor.resources.wide_registers, 1);
                        assert_eq!(descriptor.resources.state_slots, 1);
                        assert_eq!(descriptor.resources.state_bytes, size_of::<f64>());
                    }
                    NodeOp::FeedbackGroupWrite { .. } => {
                        assert_eq!(descriptor.resources.wide_registers, 1);
                        assert_eq!(descriptor.resources.state_slots, 0);
                    }
                    NodeOp::FeedbackGroupCommit { .. } => {
                        assert_eq!(descriptor.resources.state_slots, 0);
                        assert_eq!(descriptor.resources.wide_registers, 0);
                    }
                    _ => {}
                }
            }

            let config = VmConfig {
                block_size: 3,
                max_vm_memory_bytes: 0,
                ..VmConfig::default()
            };
            let error = Vm::new(&program.bytecode, config).unwrap_err();
            let VmCreateError::VmMemoryLimit {
                requested,
                limit: 0,
            } = error
            else {
                panic!("zero budget must report required memory: {error:?}");
            };
            Vm::new(
                &program.bytecode,
                VmConfig {
                    max_vm_memory_bytes: requested,
                    ..config
                },
            )
            .expect("exact resource budget must be accepted");
            assert!(
                Vm::new(
                    &program.bytecode,
                    VmConfig {
                        max_vm_memory_bytes: requested - 1,
                        ..config
                    },
                )
                .is_err(),
                "one byte below the required budget must fail"
            );

            let values = vm_values(&program);
            for (frame, value) in values.into_iter().enumerate() {
                assert_eq!(value, 100.0 + frame as f32);
            }
        }
    }
}

#[test]
fn spec_4_8_9_mixed_state_and_structured_bool_outputs_match_naive_vectors() {
    let source = r#"
type State = { wide: Sig64, word: U64, small: Sig };
type Nested = { wide: Sig64 };
type Output = { left: Sig, right: Sig, flag: Bool, nested: Nested };
let result = feedback(previous: State, State { wide: 0, word: 0x0, small: 0 }) {
  step(Output {
    left: narrow(previous.wide),
    right: narrow_u64(previous.word),
    flag: previous.small >= 2,
    nested: Nested { wide: previous.wide + 100 },
  }, State {
    wide: previous.wide + 1,
    word: previous.word * 0x2 + 0x1,
    small: previous.small + 1,
  })
};
let nested = result.nested;
let out = select32(result.flag, result.left, result.right) + narrow(nested.wide);
render 1ms;
"#;
    let expected: Vec<f32> = (0..48)
        .map(|frame| {
            let wide = frame as f64;
            let word = if frame == 0 { 0 } else { (1_u64 << frame) - 1 };
            let selected = if frame >= 2 { wide as f32 } else { word as f32 };
            selected + (wide + 100.0) as f32
        })
        .collect();
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        for block_size in [1, 3, 64, 128, 256] {
            let program = compile_record(source, optimization, block_size);
            assert_eq!(
                vm_values(&program),
                expected,
                "{optimization:?}/{block_size}"
            );
        }
        let program = compile_record(source, optimization, 3);
        assert_reset_repeats(&program, &expected);
        let mut stripped = program.clone();
        stripped.bytecode.strip_debug_info();
        assert_eq!(vm_values(&stripped), expected);
    }
}

#[test]
fn spec_4_8_9_stereo_output_materializes_two_channels_without_persistent_output() {
    let source = r#"
type State = { value: Sig64 };
let out = feedback(previous: State, State { value: 0 }) {
  step(stereo(narrow(previous.value), narrow(previous.value + 100)), State {
    value: previous.value + 1,
  })
};
render 1ms;
"#;
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let program = compile_record(source, optimization, 5);
        assert_eq!(program.bytecode.state_count, 1);
        let values = vm_values(&program);
        assert_eq!(values.len(), 96);
        for frame in 0..48 {
            assert_eq!(values[frame * 2], frame as f32);
            assert_eq!(values[frame * 2 + 1], 100.0 + frame as f32);
        }
    }
}

#[test]
fn spec_4_8_9_fresh_shared_and_independent_engines_preserve_group_state() {
    let source = r#"
type State = { value: Sig64 };
let make = (start: Sig): Sig64 => feedback(previous: State, State { value: 0 }) {
  step(previous.value + wide(start), State { value: previous.value + 1 })
};
let shared = make(10);
let first = make(10);
let second = make(10);
let out = narrow(shared + shared + first + second);
render 1ms;
"#;
    let expected: Vec<f32> = (0..48).map(|frame| (10 + frame) as f32 * 4.0).collect();
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let program = compile_record(source, optimization, 3);
        assert_eq!(vm_values(&program), expected);
        assert_reset_repeats(&program, &expected);
    }

    let executable = linen::compile_executable(source, RenderConfig::default())
        .expect("valid render config")
        .result
        .expect("executable record feedback must compile");
    let mut first = executable
        .create_engine(linen::EngineConfig {
            block_size: 2,
            ..linen::EngineConfig::default()
        })
        .unwrap();
    let mut second = executable
        .create_engine(linen::EngineConfig::default())
        .unwrap();
    let mut first_values = vec![0.0; 8];
    let mut second_values = vec![0.0; 8];
    for block in first_values.chunks_mut(2) {
        first.render_into(block).unwrap();
    }
    second.render_into(&mut second_values).unwrap();
    assert_eq!(first_values, expected[..8]);
    assert_eq!(second_values, expected[..8]);
}

#[test]
fn spec_4_8_9_last_failed_field_preserves_error_origin_poison_and_reset() {
    let source = r#"
type State = { a: Sig64, b: Sig64, c: Sig64, d: Sig64 };
let zero = narrow(phase(0));
let invalid = wide(1 / zero);
let result = feedback(previous: State, State { a: 0, b: 0, c: 0, d: 0 }) {
  step(previous.a, State {
    a: previous.a + 1,
    b: previous.b + 2,
    c: previous.c + 3,
    d: select64(previous.d >= 2, invalid, previous.d + 1),
  })
};
let out = narrow(result);
render 1ms;
"#;
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let program = compile_record(source, optimization, 2);
        let last_state = program
            .bytecode
            .instructions
            .iter()
            .find_map(|instruction| match instruction {
                Instruction::FeedbackGroupWrite {
                    field: 3, state, ..
                } => Some(*state),
                _ => None,
            })
            .expect("the fourth field must have a group write");
        let mut vm = create_vm(&program).unwrap();
        let mut block = [0.0; 2];
        vm.render_into(&mut block).unwrap();
        assert_eq!(block, [0.0, 1.0]);
        assert_eq!(
            vm.render_into(&mut block),
            Err(VmRuntimeError::NonFiniteState {
                instruction: program
                    .bytecode
                    .instructions
                    .iter()
                    .position(|instruction| matches!(
                        instruction,
                        Instruction::FeedbackGroupCommit { .. }
                    ))
                    .unwrap(),
                state: last_state,
                sample_index: 2,
            })
        );
        assert_eq!(vm.render_into(&mut []), Err(VmRuntimeError::Poisoned));
        vm.reset();
        for (frame, expected) in [0.0, 1.0].into_iter().enumerate() {
            let mut sample = [9.0];
            vm.render_into(&mut sample).unwrap();
            assert_eq!(sample, [expected], "frame {frame}");
        }
        assert_eq!(
            vm.render_into(&mut [0.0]),
            Err(VmRuntimeError::NonFiniteState {
                instruction: program
                    .bytecode
                    .instructions
                    .iter()
                    .position(|instruction| matches!(
                        instruction,
                        Instruction::FeedbackGroupCommit { .. }
                    ))
                    .unwrap(),
                state: last_state,
                sample_index: 2,
            })
        );

        let error = render(&program, &mut Vec::new()).expect_err("the last field must fail");
        let RenderError::Diagnostic(diagnostic) = error else {
            panic!("record feedback error must retain a source diagnostic");
        };
        assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
        assert_eq!(diagnostic.sample_index(), Some(2));
        let needle = "step(previous.a, State {\n    a: previous.a + 1,\n    b: previous.b + 2,\n    c: previous.c + 3,\n    d: select64(previous.d >= 2, invalid, previous.d + 1),\n  })";
        let start = source.find(needle).unwrap();
        assert_eq!(
            (
                diagnostic.primary().span().start(),
                diagnostic.primary().span().end()
            ),
            (start, start + needle.len())
        );
    }
}

#[test]
fn spec_4_8_9_ir_verifier_rejects_partial_out_of_order_and_missing_group_protocols() {
    let source = generated_record_source(2);
    let valid = compile_record(&source, OptimizationLevel::Baseline, 3);
    let mut sources = linen::SourceMap::new();
    sources.add_source("record-feedback.ln", &source);
    let (commit_index, group) = valid
        .ir
        .nodes
        .iter()
        .enumerate()
        .find_map(|(index, node)| match node.op {
            NodeOp::FeedbackGroupCommit { group, .. } => Some((index, group)),
            _ => None,
        })
        .unwrap();
    let commit_id = valid.ir.nodes[commit_index].id;

    let mut missing_write = valid.ir.clone();
    let NodeOp::FeedbackGroupCommit { fields, .. } = &mut missing_write.nodes[commit_index].op
    else {
        panic!("commit index must remain valid");
    };
    fields.pop();
    assert_eq!(
        linen::ir::verify(&missing_write, &sources),
        Err(IrVerifyError::InvalidFeedbackGroup {
            node: commit_id,
            group,
        })
    );

    let mut reordered = valid.ir.clone();
    let NodeOp::FeedbackGroupCommit { fields, .. } = &mut reordered.nodes[commit_index].op else {
        panic!("commit index must remain valid");
    };
    fields.swap(0, 1);
    assert_eq!(
        linen::ir::verify(&reordered, &sources),
        Err(IrVerifyError::InvalidFeedbackGroup {
            node: commit_id,
            group,
        })
    );

    let mut reordered_writes = valid.ir.clone();
    let writes: Vec<_> = reordered_writes
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            matches!(node.op, NodeOp::FeedbackGroupWrite { .. }).then_some(index)
        })
        .collect();
    assert_eq!(writes.len(), 2);
    let first_write = reordered_writes.nodes[writes[0]].op.clone();
    let second_write = reordered_writes.nodes[writes[1]].op.clone();
    reordered_writes.nodes[writes[0]].op = second_write;
    reordered_writes.nodes[writes[1]].op = first_write;
    let NodeOp::FeedbackGroupCommit { fields, .. } = &mut reordered_writes.nodes[commit_index].op
    else {
        panic!("commit index must remain valid");
    };
    fields.swap(0, 1);
    assert_eq!(
        linen::ir::verify(&reordered_writes, &sources),
        Err(IrVerifyError::InvalidFeedbackGroup {
            node: commit_id,
            group,
        })
    );

    let mut wrong_output = valid.ir.clone();
    let float_output = wrong_output
        .nodes
        .iter()
        .find(|node| node.result_type == ValueType::Float)
        .unwrap()
        .id;
    let NodeOp::FeedbackGroupCommit { outputs, .. } = &mut wrong_output.nodes[commit_index].op
    else {
        panic!("commit index must remain valid");
    };
    *outputs = vec![float_output];
    assert_eq!(
        linen::ir::verify(&wrong_output, &sources),
        Err(IrVerifyError::InvalidFeedbackGroup {
            node: commit_id,
            group,
        })
    );

    let mut wrong_group = valid.ir.clone();
    let wrong_node = wrong_group
        .nodes
        .iter()
        .find(|node| matches!(node.op, NodeOp::FeedbackGroupWrite { .. }))
        .unwrap()
        .id;
    for node in &mut wrong_group.nodes {
        if let NodeOp::FeedbackGroupWrite { group, .. } = &mut node.op {
            *group = StateGroupId::new(99);
            break;
        }
    }
    assert_eq!(
        linen::ir::verify(&wrong_group, &sources),
        Err(IrVerifyError::InvalidFeedbackGroup {
            node: wrong_node,
            group: StateGroupId::new(99),
        })
    );

    let mut duplicate_commit = valid.ir.clone();
    let duplicate_id = linen::ir::NodeId::new(duplicate_commit.nodes.len());
    let mut duplicate = duplicate_commit.nodes[commit_index].clone();
    duplicate.id = duplicate_id;
    duplicate_commit.nodes.push(duplicate);
    duplicate_commit.roots.push(duplicate_id);
    assert_eq!(
        linen::ir::verify(&duplicate_commit, &sources),
        Err(IrVerifyError::InvalidFeedbackGroup {
            node: duplicate_id,
            group,
        })
    );

    let mut missing_commit = valid.ir.clone();
    missing_commit.nodes[commit_index].op = NodeOp::ConstBool(true);
    missing_commit.nodes[commit_index].result_type = ValueType::Bool;
    assert_eq!(
        linen::ir::verify(&missing_commit, &sources),
        Err(IrVerifyError::MissingFeedbackGroupCommit { group })
    );
}

#[test]
fn spec_4_8_9_bytecode_verifier_rejects_partial_out_of_order_and_missing_group_protocols() {
    let valid = compile_record(&generated_record_source(2), OptimizationLevel::Baseline, 3);
    let commit_index = valid
        .bytecode
        .instructions
        .iter()
        .position(|instruction| matches!(instruction, Instruction::FeedbackGroupCommit { .. }))
        .unwrap();
    let Instruction::FeedbackGroupCommit { group, .. } = valid.bytecode.instructions[commit_index]
    else {
        panic!("commit index must remain valid");
    };

    let mut missing_write = valid.bytecode.clone();
    missing_write.strip_debug_info();
    let Instruction::FeedbackGroupCommit { fields, .. } =
        &mut missing_write.instructions[commit_index]
    else {
        panic!("commit index must remain valid");
    };
    fields.pop();
    assert_eq!(
        linen::bytecode::verify(&missing_write),
        Err(BytecodeVerifyError::InvalidFeedbackGroup {
            instruction: commit_index,
            group,
        })
    );

    let mut reordered = valid.bytecode.clone();
    reordered.strip_debug_info();
    let Instruction::FeedbackGroupCommit { fields, .. } = &mut reordered.instructions[commit_index]
    else {
        panic!("commit index must remain valid");
    };
    fields.swap(0, 1);
    assert_eq!(
        linen::bytecode::verify(&reordered),
        Err(BytecodeVerifyError::InvalidFeedbackGroup {
            instruction: commit_index,
            group,
        })
    );

    let mut reordered_writes = valid.bytecode.clone();
    reordered_writes.strip_debug_info();
    let writes: Vec<_> = reordered_writes
        .instructions
        .iter()
        .enumerate()
        .filter_map(|(index, instruction)| {
            matches!(instruction, Instruction::FeedbackGroupWrite { .. }).then_some(index)
        })
        .collect();
    assert_eq!(writes.len(), 2);
    reordered_writes.instructions.swap(writes[0], writes[1]);
    assert_eq!(
        linen::bytecode::verify(&reordered_writes),
        Err(BytecodeVerifyError::InvalidFeedbackGroup {
            instruction: writes[0],
            group,
        })
    );

    let mut missing_output = valid.bytecode.clone();
    missing_output.strip_debug_info();
    let Instruction::FeedbackGroupCommit { outputs, .. } =
        &mut missing_output.instructions[commit_index]
    else {
        panic!("commit index must remain valid");
    };
    outputs.clear();
    assert_eq!(
        linen::bytecode::verify(&missing_output),
        Err(BytecodeVerifyError::InvalidFeedbackGroup {
            instruction: commit_index,
            group,
        })
    );

    let mut early_commit = valid.bytecode.clone();
    early_commit.strip_debug_info();
    let commit = early_commit.instructions.remove(commit_index);
    let first_write = early_commit
        .instructions
        .iter()
        .position(|instruction| matches!(instruction, Instruction::FeedbackGroupWrite { .. }))
        .unwrap();
    early_commit.instructions.insert(first_write, commit);
    assert_eq!(
        linen::bytecode::verify(&early_commit),
        Err(BytecodeVerifyError::InvalidFeedbackGroup {
            instruction: first_write,
            group,
        })
    );

    let mut duplicate_write = valid.bytecode.clone();
    duplicate_write.strip_debug_info();
    let first_group_write = duplicate_write
        .instructions
        .iter()
        .find(|instruction| matches!(instruction, Instruction::FeedbackGroupWrite { .. }))
        .unwrap()
        .clone();
    duplicate_write
        .instructions
        .insert(commit_index, first_group_write);
    assert_eq!(
        linen::bytecode::verify(&duplicate_write),
        Err(BytecodeVerifyError::InvalidFeedbackGroup {
            instruction: commit_index,
            group,
        })
    );

    let mut duplicate_commit = valid.bytecode.clone();
    duplicate_commit.strip_debug_info();
    let commit = duplicate_commit.instructions[commit_index].clone();
    duplicate_commit
        .instructions
        .insert(commit_index + 1, commit);
    assert_eq!(
        linen::bytecode::verify(&duplicate_commit),
        Err(BytecodeVerifyError::InvalidFeedbackGroup {
            instruction: commit_index + 1,
            group,
        })
    );

    let mut invalid_state = valid.bytecode.clone();
    invalid_state.strip_debug_info();
    let write_index = invalid_state
        .instructions
        .iter()
        .position(|instruction| matches!(instruction, Instruction::FeedbackGroupWrite { .. }))
        .unwrap();
    let Instruction::FeedbackGroupWrite { state, .. } =
        &mut invalid_state.instructions[write_index]
    else {
        panic!("write index must remain valid");
    };
    *state = StateId::new(usize::MAX);
    assert_eq!(
        linen::bytecode::verify(&invalid_state),
        Err(BytecodeVerifyError::InvalidFeedbackGroup {
            instruction: write_index,
            group,
        })
    );

    let mut noncontiguous = valid.bytecode.clone();
    noncontiguous.strip_debug_info();
    for instruction in &mut noncontiguous.instructions {
        match instruction {
            Instruction::FeedbackGroupRead { group, .. }
            | Instruction::FeedbackGroupWrite { group, .. }
            | Instruction::FeedbackGroupCommit { group, .. } => *group = StateGroupId::new(1),
            _ => {}
        }
    }
    assert_eq!(
        linen::bytecode::verify(&noncontiguous),
        Err(BytecodeVerifyError::InvalidFeedbackGroup {
            instruction: commit_index,
            group: StateGroupId::new(1),
        })
    );

    let mut missing_commit = valid.bytecode.clone();
    missing_commit.strip_debug_info();
    missing_commit.instructions.remove(commit_index);
    assert_eq!(
        linen::bytecode::verify(&missing_commit),
        Err(BytecodeVerifyError::MissingFeedbackGroupCommit { group })
    );
}

#[test]
fn spec_4_8_9_bytecode_verifier_rejects_state_type_mismatch_before_vm() {
    let source = r#"
type State = { a: Sig64, b: Sig64 };
let out = feedback(previous: State, State { a: 0, b: 0 }) {
  step(narrow(previous.a), State { a: previous.a + 1, b: previous.b + 1 })
};
render 1ms;
"#;
    let valid = compile_record(source, OptimizationLevel::None, 3);
    let write_index = valid
        .bytecode
        .instructions
        .iter()
        .position(|instruction| matches!(instruction, Instruction::FeedbackGroupWrite { .. }))
        .unwrap();
    let audio = valid.bytecode.instructions[..write_index]
        .iter()
        .find_map(|instruction| match instruction {
            Instruction::NarrowToAudio { dst, .. } => Some(*dst),
            _ => None,
        })
        .expect("record output must provide an initialized audio register");

    let mut mismatched = valid.bytecode.clone();
    mismatched.strip_debug_info();
    let Instruction::FeedbackGroupWrite {
        group, dst, value, ..
    } = &mut mismatched.instructions[write_index]
    else {
        panic!("write index must remain valid");
    };
    let group = *group;
    *dst = GroupOperand::Audio(audio);
    *value = FeedbackOperand::Audio(Operand::Audio(audio));
    let commit_index = mismatched
        .instructions
        .iter()
        .position(|instruction| matches!(instruction, Instruction::FeedbackGroupCommit { .. }))
        .unwrap();
    let Instruction::FeedbackGroupCommit { fields, .. } =
        &mut mismatched.instructions[commit_index]
    else {
        panic!("commit index must remain valid");
    };
    fields[0].value = FeedbackOperand::Audio(Operand::Audio(audio));

    assert_eq!(
        linen::bytecode::verify(&mismatched),
        Err(BytecodeVerifyError::InvalidFeedbackGroup {
            instruction: write_index,
            group,
        })
    );
}

#[test]
fn spec_4_8_9_ir_verifier_rejects_unit_lazy_select_result() {
    let source = generated_record_source(2);
    let valid = compile_record(&source, OptimizationLevel::Baseline, 3);
    let mut sources = linen::SourceMap::new();
    sources.add_source("record-feedback.ln", &source);
    let mut invalid = valid.ir;
    let (commit, origin) = invalid
        .nodes
        .iter()
        .find_map(|node| {
            matches!(node.op, NodeOp::FeedbackGroupCommit { .. })
                .then_some((node.id, node.origin.clone()))
        })
        .unwrap();
    let condition = NodeId::new(invalid.nodes.len());
    let lazy_select = NodeId::new(condition.index() + 1);
    invalid.nodes.push(Node {
        id: condition,
        op: NodeOp::ConstBool(true),
        result_type: ValueType::Bool,
        origin: origin.clone(),
    });
    invalid.nodes.push(Node {
        id: lazy_select,
        op: NodeOp::LazySelect {
            condition,
            when_true: LazyRegion {
                nodes: Vec::new(),
                output: commit,
            },
            when_false: LazyRegion {
                nodes: Vec::new(),
                output: commit,
            },
        },
        result_type: ValueType::Unit,
        origin,
    });
    invalid.roots.push(lazy_select);

    assert_eq!(
        linen::ir::verify(&invalid, &sources),
        Err(IrVerifyError::UnsupportedStereoOperation { node: lazy_select })
    );
}

#[test]
fn spec_4_8_9_named_static_u64_initial_values_work_and_reset() {
    for (name, initial) in [("IDLE", 0_u64), ("ONE", 1_u64)] {
        let initializer = if initial == 0 { "u64(0)" } else { "0x1" };
        let source = format!(
            "type State = {{ value: U64 }}; let {name} = {initializer}; let result = feedback(previous: State, State {{ value: {name} }}) {{ step(previous.value, State {{ value: previous.value + u64(1) }}) }}; let out = narrow_u64(result); render 1ms;"
        );
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            let program = compile_record(&source, optimization, 3);
            let expected: Vec<f32> = (0..48)
                .map(|frame| (initial + frame as u64) as f32)
                .collect();
            assert_eq!(vm_values(&program), expected);
            assert_reset_repeats(&program, &expected);
        }
    }

    let source = "type State = { value: U64 }; let GLOBAL = u64(1); let ALIAS = GLOBAL; let out = narrow_u64({ let local = ALIAS; feedback(previous: State, State { value: local }) { step(previous.value, State { value: previous.value + u64(1) }) } }); render 1ms;";
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let program = compile_record(source, optimization, 3);
        let expected: Vec<f32> = (1..=48).map(|value| value as f32).collect();
        assert_eq!(vm_values(&program), expected);
        assert_reset_repeats(&program, &expected);
    }
}

#[test]
fn spec_4_8_9_runtime_u64_initial_is_rejected_with_exact_span() {
    let arithmetic = "type State = { value: U64 }; let DYNAMIC = u64(0) + u64(0); let out = narrow_u64(feedback(previous: State, State { value: DYNAMIC }) { step(previous.value, State { value: previous.value }) }); render 1ms;";
    let direct_function = "type State = { value: U64 }; let make = (): U64 => u64(0); let out = narrow_u64(feedback(previous: State, State { value: make() }) { step(previous.value, State { value: previous.value }) }); render 1ms;";
    let named_function = "type State = { value: U64 }; let make = (): U64 => u64(0); let ZERO = make(); let out = narrow_u64(feedback(previous: State, State { value: ZERO }) { step(previous.value, State { value: previous.value }) }); render 1ms;";
    let block = "type State = { value: U64 }; let ZERO = { let INNER = u64(0); INNER }; let out = narrow_u64(feedback(previous: State, State { value: ZERO }) { step(previous.value, State { value: previous.value }) }); render 1ms;";
    let record_feedback = "type State = { value: U64 }; let DYNAMIC = feedback(previous: State, State { value: 0x0 }) { step(previous.value, State { value: previous.value }) }; let out = narrow_u64(feedback(previous: State, State { value: DYNAMIC }) { step(previous.value, State { value: previous.value }) }); render 1ms;";

    for (source, needle, primary) in [
        (arithmetic, "value: DYNAMIC", "DYNAMIC"),
        (direct_function, "value: make()", "make()"),
        (named_function, "value: ZERO", "ZERO"),
        (block, "value: ZERO", "ZERO"),
        (record_feedback, "value: DYNAMIC", "DYNAMIC"),
    ] {
        assert_static_error(source, ErrorCode::TypeMismatch, needle, primary);
    }

    let source = "let value = (): Float => 0; let FIRST = u64(value()); let SECOND = u64(value()); let out = narrow_u64(SECOND); render 1ms;";
    let outcome = compile_with_config(
        "static-u64-budget.ln",
        source,
        CompileConfig {
            functions: linen::sema::FunctionLimits {
                max_expanded_nodes: 1,
                ..linen::sema::FunctionLimits::default()
            },
            ..CompileConfig::default()
        },
        RenderConfig::default(),
    )
    .unwrap();
    let error = outcome
        .result
        .expect_err("static U64 evaluation must retain the cumulative expansion budget");
    let diagnostic = error.as_diagnostic().unwrap();
    assert_eq!(diagnostic.code(), ErrorCode::FunctionExpansionLimit);
    let start = source.rfind("value()").unwrap();
    let span = diagnostic.primary().span();
    assert_eq!(span.source().index(), 0);
    assert_eq!((span.start(), span.end()), (start, start + 7));
}
