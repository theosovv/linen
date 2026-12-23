mod common;

use linen::bytecode::StateId;
use linen::ir::{NodeOrigin, StateGroupId};
use linen::kernel::{
    BlockId, FrameKernel, FrameKernelIr, KernelBlock, KernelCreateError, KernelGroupField,
    KernelMemoryRequirements, KernelOp, KernelOperation, KernelOutput, KernelResources,
    KernelVerifyError, OperationId, ScalarType, ScalarValue, StateDescriptor, ValueCounts, ValueId,
    resources, verify, verify_origins,
};
use linen::vm::VmConfig;
use linen::{RenderConfig, SourceMap, SourceSpan};

fn operation(index: usize, kind: KernelOp) -> KernelOperation {
    KernelOperation {
        id: OperationId::new(index),
        kind,
    }
}

fn basic_ir() -> FrameKernelIr {
    let value = ValueId::new(0, ScalarType::F32);
    FrameKernelIr {
        value_counts: ValueCounts {
            f32_values: 1,
            ..ValueCounts::default()
        },
        entry: BlockId::new(0),
        blocks: vec![KernelBlock {
            operations: vec![
                operation(
                    0,
                    KernelOp::Const {
                        dst: value,
                        value: ScalarValue::F32(0.25),
                    },
                ),
                operation(1, KernelOp::SetOutput { src: value }),
            ],
            output: None,
        }],
        states: Vec::new(),
        stores: Vec::new(),
        sequences: Vec::new(),
        events: Vec::new(),
        event_loops: Vec::new(),
        emit_payloads: Vec::new(),
        event_memory_bytes: 0,
        output: KernelOutput::Mono,
        source_instruction_count: 2,
        source_instructions: vec![0, 1],
        origins: None,
    }
}

fn lazy_ir() -> FrameKernelIr {
    let condition = ValueId::new(0, ScalarType::Bool);
    let external = ValueId::new(0, ScalarType::F32);
    let result = ValueId::new(1, ScalarType::F32);
    let when_true = ValueId::new(2, ScalarType::F32);
    let when_false = ValueId::new(3, ScalarType::F32);
    FrameKernelIr {
        value_counts: ValueCounts {
            f32_values: 4,
            bool_values: 1,
            ..ValueCounts::default()
        },
        entry: BlockId::new(0),
        blocks: vec![
            KernelBlock {
                operations: vec![
                    operation(
                        0,
                        KernelOp::Const {
                            dst: condition,
                            value: ScalarValue::Bool(true),
                        },
                    ),
                    operation(
                        1,
                        KernelOp::Const {
                            dst: external,
                            value: ScalarValue::F32(2.0),
                        },
                    ),
                    operation(
                        2,
                        KernelOp::LazySelect {
                            condition,
                            dst: result,
                            when_true: BlockId::new(1),
                            when_false: BlockId::new(2),
                        },
                    ),
                    operation(5, KernelOp::SetOutput { src: result }),
                ],
                output: None,
            },
            KernelBlock {
                operations: vec![operation(
                    3,
                    KernelOp::Const {
                        dst: when_true,
                        value: ScalarValue::F32(3.0),
                    },
                )],
                output: Some(when_true),
            },
            KernelBlock {
                operations: vec![operation(
                    4,
                    KernelOp::Const {
                        dst: when_false,
                        value: ScalarValue::F32(4.0),
                    },
                )],
                output: Some(when_false),
            },
        ],
        states: Vec::new(),
        stores: Vec::new(),
        sequences: Vec::new(),
        events: Vec::new(),
        event_loops: Vec::new(),
        emit_payloads: Vec::new(),
        event_memory_bytes: 0,
        output: KernelOutput::Mono,
        source_instruction_count: 6,
        source_instructions: (0..6).collect(),
        origins: None,
    }
}

fn group_ir(with_commit: bool) -> FrameKernelIr {
    let read = ValueId::new(0, ScalarType::F32);
    let write = ValueId::new(1, ScalarType::F32);
    let state = StateId::new(0);
    let group = StateGroupId::new(0);
    let mut operations = vec![
        operation(
            0,
            KernelOp::FeedbackGroupRead {
                group,
                field: 0,
                dst: read,
                state,
            },
        ),
        operation(
            1,
            KernelOp::FeedbackGroupWrite {
                group,
                field: 0,
                dst: write,
                value: read,
                state,
            },
        ),
    ];
    if with_commit {
        operations.push(operation(
            2,
            KernelOp::FeedbackGroupCommit {
                group,
                fields: vec![KernelGroupField {
                    state,
                    value: write,
                }],
                outputs: vec![write],
            },
        ));
    }
    let output_index = operations.len();
    operations.push(operation(output_index, KernelOp::SetOutput { src: write }));
    FrameKernelIr {
        value_counts: ValueCounts {
            f32_values: 2,
            ..ValueCounts::default()
        },
        entry: BlockId::new(0),
        blocks: vec![KernelBlock {
            operations,
            output: None,
        }],
        states: vec![StateDescriptor::Feedback {
            initial: ScalarValue::F32(1.0),
        }],
        stores: Vec::new(),
        sequences: Vec::new(),
        events: Vec::new(),
        event_loops: Vec::new(),
        emit_payloads: Vec::new(),
        event_memory_bytes: 0,
        output: KernelOutput::Mono,
        source_instruction_count: output_index + 1,
        source_instructions: (0..=output_index).collect(),
        origins: None,
    }
}

#[test]
fn spec_5_20_verifier_accepts_explicit_ssa_lazy_and_group_artifacts() {
    for ir in [basic_ir(), lazy_ir(), group_ir(true)] {
        verify(&ir).expect("valid manual kernel must verify");
        FrameKernel::new(&ir, VmConfig::default()).expect("valid kernel must create state");
    }
    assert_eq!(
        resources(&basic_ir()).unwrap(),
        KernelResources {
            values: basic_ir().value_counts,
            state_slots: 0,
            state_bytes: 0,
            delay_buffer_frames: 0,
            operations: 2,
            blocks: 1,
        }
    );
}

#[test]
fn spec_5_20_malformed_values_constants_and_outputs_are_rejected() {
    let unknown = ValueId::new(9, ScalarType::F32);
    let mut ir = basic_ir();
    ir.blocks[0].operations[1].kind = KernelOp::SetOutput { src: unknown };
    assert!(matches!(
        verify(&ir),
        Err(KernelVerifyError::UnknownValue { value, .. }) if value == unknown
    ));

    let mut ir = basic_ir();
    ir.blocks[0].operations.remove(0);
    ir.blocks[0].operations[0].id = OperationId::new(0);
    ir.source_instructions = vec![0];
    ir.source_instruction_count = 1;
    assert!(matches!(
        verify(&ir),
        Err(KernelVerifyError::UninitializedValue { .. })
    ));

    let mut ir = basic_ir();
    let value = ValueId::new(0, ScalarType::F32);
    ir.blocks[0].operations.insert(
        1,
        operation(
            1,
            KernelOp::Const {
                dst: value,
                value: ScalarValue::F32(0.5),
            },
        ),
    );
    ir.blocks[0].operations[2].id = OperationId::new(2);
    ir.source_instruction_count = 3;
    ir.source_instructions = vec![0, 1, 2];
    assert!(matches!(
        verify(&ir),
        Err(KernelVerifyError::DuplicateValue { .. })
    ));

    let mut ir = basic_ir();
    ir.blocks[0].operations[0].kind = KernelOp::Const {
        dst: value,
        value: ScalarValue::F32(f32::NAN),
    };
    assert!(matches!(
        verify(&ir),
        Err(KernelVerifyError::NonFiniteConstant { .. })
    ));

    let mut ir = basic_ir();
    ir.blocks[0].operations.pop();
    ir.source_instructions = vec![0];
    ir.source_instruction_count = 1;
    assert_eq!(verify(&ir), Err(KernelVerifyError::MissingOutput));
}

#[test]
fn spec_5_20_malformed_lazy_control_flow_and_scope_are_rejected() {
    let mut ir = lazy_ir();
    ir.blocks[0].operations[2].kind = KernelOp::LazySelect {
        condition: ValueId::new(0, ScalarType::Bool),
        dst: ValueId::new(1, ScalarType::F32),
        when_true: BlockId::new(99),
        when_false: BlockId::new(2),
    };
    assert!(matches!(
        verify(&ir),
        Err(KernelVerifyError::UnknownBlock { .. })
    ));

    let mut ir = lazy_ir();
    ir.blocks[0].operations[3].kind = KernelOp::SetOutput {
        src: ValueId::new(2, ScalarType::F32),
    };
    assert!(matches!(
        verify(&ir),
        Err(KernelVerifyError::UninitializedValue { .. })
    ));

    let mut ir = lazy_ir();
    ir.blocks[1].operations[0].kind = KernelOp::EnsureFinite {
        dst: ValueId::new(2, ScalarType::F32),
        src: ValueId::new(0, ScalarType::F32),
    };
    assert!(matches!(
        verify(&ir),
        Err(KernelVerifyError::InvalidLazyBlock { .. })
    ));

    let mut ir = lazy_ir();
    ir.blocks[0].operations[2].kind = KernelOp::LazySelect {
        condition: ValueId::new(0, ScalarType::Bool),
        dst: ValueId::new(1, ScalarType::F32),
        when_true: BlockId::new(1),
        when_false: BlockId::new(1),
    };
    assert!(matches!(
        verify(&ir),
        Err(KernelVerifyError::InvalidControlFlow { .. })
    ));
}

#[test]
fn spec_5_20_malformed_group_protocol_is_rejected_before_creation() {
    let ir = group_ir(false);
    assert_eq!(
        verify(&ir),
        Err(KernelVerifyError::MissingGroupCommit {
            group: StateGroupId::new(0)
        })
    );
    assert!(matches!(
        FrameKernel::new(&ir, VmConfig::default()),
        Err(KernelCreateError::InvalidKernel(
            KernelVerifyError::MissingGroupCommit { .. }
        ))
    ));

    let mut ir = group_ir(true);
    ir.blocks[0].operations[2].kind = KernelOp::FeedbackGroupCommit {
        group: StateGroupId::new(0),
        fields: Vec::new(),
        outputs: vec![ValueId::new(1, ScalarType::F32)],
    };
    assert!(matches!(
        verify(&ir),
        Err(KernelVerifyError::InvalidGroup { .. })
    ));
}

#[test]
fn spec_5_20_origin_verifier_checks_source_and_utf8_boundaries() {
    let mut sources = SourceMap::new();
    let source = sources.add_source("kernel.ln", "aé");
    let mut ir = basic_ir();
    ir.origins = Some(vec![
        NodeOrigin::new(SourceSpan::new(source, 0, 1).unwrap()),
        NodeOrigin::new(SourceSpan::new(source, 0, 3).unwrap()),
    ]);
    verify_origins(&ir, &sources).expect("valid origins must verify");

    ir.origins.as_mut().unwrap()[1] = NodeOrigin::new(SourceSpan::new(source, 0, 2).unwrap());
    assert!(matches!(
        verify_origins(&ir, &sources),
        Err(KernelVerifyError::InvalidOrigin {
            operation: OperationId { .. }
        })
    ));
    assert!(matches!(
        verify_origins(&basic_ir_with_origins(source), &SourceMap::new()),
        Err(KernelVerifyError::InvalidOrigin { .. })
    ));
}

fn basic_ir_with_origins(source: linen::SourceId) -> FrameKernelIr {
    let mut ir = basic_ir();
    ir.origins = Some(vec![
        NodeOrigin::new(SourceSpan::empty(source, 0)),
        NodeOrigin::new(SourceSpan::empty(source, 0)),
    ]);
    ir
}

#[test]
fn spec_10_2_kernel_resource_budget_is_exact_and_checked() {
    let program = linen::compile(
        "let out = delay(feedback(previous, 0) { previous + 1 }, 0.001); render 1ms;",
        RenderConfig::default(),
    )
    .unwrap()
    .result
    .unwrap();
    let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
    let config = VmConfig::default();
    let required = KernelMemoryRequirements::for_ir(&ir, config).unwrap();
    assert!(required.working_bytes > 0);
    assert_eq!(required.delay_bytes, 48 * size_of::<f32>());

    FrameKernel::new(
        &ir,
        VmConfig {
            max_vm_memory_bytes: required.working_bytes,
            max_delay_buffer_bytes: required.delay_bytes,
            ..config
        },
    )
    .expect("exact budgets must succeed");
    assert!(matches!(
        FrameKernel::new(
            &ir,
            VmConfig {
                max_vm_memory_bytes: required.working_bytes - 1,
                ..config
            }
        ),
        Err(KernelCreateError::KernelMemoryLimit { requested, limit })
            if requested == required.working_bytes && limit == required.working_bytes - 1
    ));
    assert!(matches!(
        FrameKernel::new(
            &ir,
            VmConfig {
                max_delay_buffer_bytes: required.delay_bytes - 1,
                ..config
            }
        ),
        Err(KernelCreateError::DelayMemoryLimit { requested, limit })
            if requested == required.delay_bytes && limit == required.delay_bytes - 1
    ));

    let mut ir = basic_ir();
    ir.value_counts.f32_values = usize::MAX;
    assert_eq!(verify(&ir), Err(KernelVerifyError::ResourceOverflow));
}

#[test]
fn spec_7g6_source_biquad_has_four_checked_feedback_slots_and_exact_budget() {
    let outcome = common::compile_with_stdlib(
        "use \"stdlib/filters.ln\" as filters; let out = filters.biquad_lowpass(0.5, 480, 0.707); render 1ms;",
        RenderConfig::default(),
    );
    let program = outcome.result.unwrap();
    let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
    assert_eq!(ir.states.len(), 4);
    assert_eq!(resources(&ir).unwrap().state_slots, 4);
    let config = VmConfig::default();
    let required = KernelMemoryRequirements::for_ir(&ir, config).unwrap();
    FrameKernel::new(
        &ir,
        VmConfig {
            max_vm_memory_bytes: required.working_bytes,
            max_delay_buffer_bytes: required.delay_bytes,
            ..config
        },
    )
    .expect("exact legacy RBJ budget must succeed");
    assert!(matches!(
        FrameKernel::new(
            &ir,
            VmConfig {
                max_vm_memory_bytes: required.working_bytes - 1,
                ..config
            }
        ),
        Err(KernelCreateError::KernelMemoryLimit { requested, limit })
            if requested == required.working_bytes && limit == required.working_bytes - 1
    ));

    let mut malformed = ir;
    let invalid_state = StateId::new(99);
    let operation = malformed
        .blocks
        .iter_mut()
        .flat_map(|block| block.operations.iter_mut())
        .find_map(|operation| match &mut operation.kind {
            KernelOp::FeedbackGroupRead { state, .. } => Some(state),
            _ => None,
        })
        .expect("source RBJ must contain typed group writes");
    *operation = invalid_state;
    let error = verify(&malformed).unwrap_err();
    assert!(
        matches!(&error, KernelVerifyError::UnknownState { state, .. } if *state == invalid_state),
        "actual verifier error: {error:?}"
    );
}

fn ensure_ir() -> FrameKernelIr {
    let condition = ValueId::new(0, ScalarType::Bool);
    let ensured = ValueId::new(1, ScalarType::Bool);
    let audio = ValueId::new(0, ScalarType::F32);
    FrameKernelIr {
        value_counts: ValueCounts {
            f32_values: 1,
            bool_values: 2,
            ..ValueCounts::default()
        },
        entry: BlockId::new(0),
        blocks: vec![KernelBlock {
            operations: vec![
                operation(
                    0,
                    KernelOp::Const {
                        dst: condition,
                        value: ScalarValue::Bool(true),
                    },
                ),
                operation(
                    1,
                    KernelOp::Ensure {
                        dst: ensured,
                        condition,
                    },
                ),
                operation(
                    2,
                    KernelOp::Const {
                        dst: audio,
                        value: ScalarValue::F32(0.25),
                    },
                ),
                operation(3, KernelOp::SetOutput { src: audio }),
            ],
            output: None,
        }],
        states: Vec::new(),
        stores: Vec::new(),
        sequences: Vec::new(),
        events: Vec::new(),
        event_loops: Vec::new(),
        emit_payloads: Vec::new(),
        event_memory_bytes: 0,
        output: KernelOutput::Mono,
        source_instruction_count: 4,
        source_instructions: (0..4).collect(),
        origins: None,
    }
}

#[test]
fn spec_4_8_7_ensure_kernel_verifier_checks_bool_types_and_initialization() {
    let ir = ensure_ir();
    verify(&ir).unwrap();
    assert_eq!(resources(&ir).unwrap().values.bool_values, 2);

    let mut wrong_condition = ensure_ir();
    wrong_condition.blocks[0].operations[0].kind = KernelOp::Const {
        dst: ValueId::new(0, ScalarType::F32),
        value: ScalarValue::F32(1.0),
    };
    wrong_condition.blocks[0].operations[1].kind = KernelOp::Ensure {
        dst: ValueId::new(1, ScalarType::Bool),
        condition: ValueId::new(0, ScalarType::F32),
    };
    assert_eq!(
        verify(&wrong_condition),
        Err(KernelVerifyError::TypeMismatch {
            operation: OperationId::new(1),
            expected: ScalarType::Bool,
            actual: ScalarType::F32,
        })
    );

    let mut wrong_dst = ensure_ir();
    wrong_dst.blocks[0].operations[1].kind = KernelOp::Ensure {
        dst: ValueId::new(0, ScalarType::F32),
        condition: ValueId::new(0, ScalarType::Bool),
    };
    assert_eq!(
        verify(&wrong_dst),
        Err(KernelVerifyError::TypeMismatch {
            operation: OperationId::new(1),
            expected: ScalarType::Bool,
            actual: ScalarType::F32,
        })
    );

    let mut uninitialized = ensure_ir();
    uninitialized.blocks[0].operations[1].kind = KernelOp::Ensure {
        dst: ValueId::new(0, ScalarType::Bool),
        condition: ValueId::new(1, ScalarType::Bool),
    };
    assert_eq!(
        verify(&uninitialized),
        Err(KernelVerifyError::UninitializedValue {
            operation: OperationId::new(1),
            value: ValueId::new(1, ScalarType::Bool),
        })
    );
}

#[test]
fn spec_4_8_7_ensure_is_rejected_inside_lazy_pure_region() {
    let mut ir = lazy_ir();
    ir.blocks[1].operations[0].kind = KernelOp::Ensure {
        dst: ValueId::new(0, ScalarType::Bool),
        condition: ValueId::new(0, ScalarType::Bool),
    };
    assert!(matches!(
        verify(&ir),
        Err(KernelVerifyError::InvalidLazyBlock { .. })
    ));
}
