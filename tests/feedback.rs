mod common;
#[path = "../test-support/reference/mod.rs"]
mod reference;

use common::{lift, number, span, typed_program};
use linen::bytecode::{
    AudioRegister, Bytecode, BytecodeVerifyError, Instruction, OutputLayout, ScalarRegister,
    StateId,
};
use linen::dsp::Feedback;
use linen::ir::{Graph, IrVerifyError, Node, NodeId, NodeOp, NodeOrigin, ValueType};
use linen::sema::{BindingId, RuntimeCapability, TypedExpr, TypedExprKind};
use linen::syntax::{BinaryOp, ExprKind, Identifier};
use linen::vm::{Vm, VmConfig, VmRuntimeError};
use linen::{
    ErrorCode, ModuleCompileOutcome, RenderConfig, RenderConfigError, SourceMap, SourceSpan, check,
};

fn compile(source: &str, config: RenderConfig) -> Result<ModuleCompileOutcome, RenderConfigError> {
    Ok(common::compile_with_stdlib(source, config))
}
use reference::ReferenceInterpreter;

fn typed_feedback(initial: f64, frames: u64) -> linen::sema::TypedProgram {
    let id = BindingId::new(1);
    let previous = TypedExpr {
        kind: TypedExprKind::Identifier {
            id,
            identifier: Identifier::new("previous", span()),
        },
        ty: linen::sema::Type::Sig,
        span: span(),
    };
    let body = TypedExpr {
        kind: TypedExprKind::Binary {
            operator: BinaryOp::Add,
            left: Box::new(previous),
            right: Box::new(lift(number(1.0))),
        },
        ty: linen::sema::Type::Sig,
        span: span(),
    };
    typed_program(
        TypedExpr {
            kind: TypedExprKind::Feedback {
                id,
                name: Identifier::new("previous", span()),
                initial: Box::new(number(initial)),
                body: Box::new(body),
            },
            ty: linen::sema::Type::Sig,
            span: span(),
        },
        frames,
    )
}

fn feedback_bytecode(initial: f32) -> Bytecode {
    Bytecode {
        instructions: vec![
            Instruction::ConstScalar {
                dst: ScalarRegister::new(0),
                value: 1.0,
            },
            Instruction::FeedbackRead {
                dst: AudioRegister::new(0),
                initial,
                state: StateId::new(0),
            },
            Instruction::BinaryAudio {
                op: linen::bytecode::BinaryOp::Add,
                dst: AudioRegister::new(1),
                lhs: linen::bytecode::Operand::Audio(AudioRegister::new(0)),
                rhs: linen::bytecode::Operand::Scalar(ScalarRegister::new(0)),
            },
            Instruction::FeedbackWrite {
                dst: AudioRegister::new(2),
                value: linen::bytecode::Operand::Audio(AudioRegister::new(1)),
                state: StateId::new(0),
            },
            Instruction::SetOutput {
                src: AudioRegister::new(2),
            },
        ],
        scalar_register_count: 1,
        audio_register_count: 4,
        wide_register_count: 0,
        word_register_count: 0,
        predicate_register_count: 0,
        state_count: 1,
        stores: Vec::new(),
        sequences: Vec::new(),
        events: Vec::new(),
        event_loops: Vec::new(),
        emit_payloads: Vec::new(),
        event_memory_bytes: 0,
        output: OutputLayout::Mono(AudioRegister::new(3)),
        control_source_count: 0,
        control_origins: Vec::new(),
        debug_origins: None,
    }
}

fn feedback_graph(span: SourceSpan) -> Graph {
    let nodes = vec![
        Node {
            id: NodeId::new(0),
            op: NodeOp::ConstFloat(2.0),
            result_type: ValueType::Float,
            origin: NodeOrigin::new(span),
        },
        Node {
            id: NodeId::new(1),
            op: NodeOp::FeedbackRead {
                initial: NodeId::new(0),
            },
            result_type: ValueType::Sig,
            origin: NodeOrigin::new(span),
        },
        Node {
            id: NodeId::new(2),
            op: NodeOp::FeedbackWrite {
                state: NodeId::new(1),
                value: NodeId::new(1),
            },
            result_type: ValueType::Sig,
            origin: NodeOrigin::new(span),
        },
    ];
    Graph {
        nodes,
        roots: vec![NodeId::new(2)],
        output: NodeId::new(2),
        render_samples: 48,
        stores: Vec::new(),
        sequences: Vec::new(),
        events: Vec::new(),
        event_memory_bytes: 0,
    }
}

#[test]
fn adr_0008_reference_feedback_uses_previous_body_and_explicit_initial() {
    let program = typed_feedback(2.0, 8);
    let mut reference = ReferenceInterpreter::new(&program);
    for index in 0..8 {
        assert_eq!(
            reference.next_sample(index, 48_000).unwrap(),
            (index + 3) as f32
        );
    }
    reference.reset();
    assert_eq!(reference.next_sample(0, 48_000).unwrap(), 3.0);
}

#[test]
fn adr_0008_feedback_parser_builds_scoped_expression_with_exact_spans() {
    let source = "let out = feedback(previous, 0) { previous * 0.5 + 1 }; render 1ms;";
    let mut sources = SourceMap::new();
    let source_id = sources.add_source("feedback.ln", source);
    let program = linen::syntax::parse(source, source_id).unwrap();
    let binding = &program.bindings()[0];
    let ExprKind::Feedback {
        name,
        initial,
        body,
        ..
    } = &binding.value.kind
    else {
        panic!("expected feedback expression");
    };
    assert_eq!(name.name, "previous");
    assert_eq!(name.span, SourceSpan::new(source_id, 19, 27).unwrap());
    assert!(matches!(initial.kind, ExprKind::Number(0.0)));
    assert!(matches!(body.kind, ExprKind::Block { .. }));
    assert_eq!(binding.value.span.start(), source.find("feedback").unwrap());
    assert_eq!(binding.value.span.end(), source.find("; render").unwrap());
}

#[test]
fn adr_0008_feedback_semantics_check_initial_scope_and_body() {
    check("let out = feedback(previous, 0) { previous + 1 }; render 1ms;")
        .result
        .expect("valid feedback must type-check");

    for (source, code) in [
        (
            "let input = ensure_finite32(1); let out = feedback(previous, input) { previous }; render 1ms;",
            ErrorCode::TypeMismatch,
        ),
        (
            "let out = feedback(previous, 0) { previous }; let leaked = previous; render 1ms;",
            ErrorCode::UnknownName,
        ),
        (
            "let out = feedback(previous, 0) { let previous = 1; previous }; render 1ms;",
            ErrorCode::DuplicateBinding,
        ),
    ] {
        assert_eq!(check(source).result.unwrap_err().code(), code);
    }
}

#[test]
fn regression_stage_06_feedback_initial_error_precedes_body_errors() {
    for (source, initial) in [
        (
            include_str!("../fixtures/regression/stage-06-feedback-initial-error-order.ln"),
            "1e39",
        ),
        (
            "let make = (): Float => 1e39; let out = feedback(previous, make()) { missing }; render 1ms;",
            "make()",
        ),
        (
            "let out = { let initial = 1e39; feedback(previous, initial) { missing } }; render 1ms;",
            "initial",
        ),
    ] {
        let diagnostic = check(source).result.unwrap_err();
        assert_eq!(diagnostic.code(), ErrorCode::InvalidFloat);
        let start = source.rfind(initial).unwrap();
        assert_eq!(
            (
                diagnostic.primary().span().source().index(),
                diagnostic.primary().span().start(),
                diagnostic.primary().span().end(),
            ),
            (0, start, start + initial.len())
        );
    }
}

#[test]
fn adr_0008_parameter_dependent_feedback_initial_keeps_per_call_origin() {
    let source = "let make = (input: Sig, initial: Float): Sig => feedback(previous, initial) { input + previous }; let out = make(0, 1e39); render 1ms;";
    let outcome = compile(source, RenderConfig::default()).unwrap();
    let diagnostic = outcome.result.unwrap_err().as_diagnostic().unwrap().clone();
    assert_eq!(diagnostic.code(), ErrorCode::InvalidFloat);
    let initial = "initial)";
    let initial_start = source.find(initial).unwrap();
    assert_eq!(
        (
            diagnostic.primary().span().start(),
            diagnostic.primary().span().end(),
        ),
        (initial_start, initial_start + "initial".len())
    );
    let call = "make(0, 1e39)";
    let call_start = source.find(call).unwrap();
    assert_eq!(diagnostic.secondary().len(), 1);
    assert_eq!(
        (
            diagnostic.secondary()[0].span().start(),
            diagnostic.secondary()[0].span().end(),
        ),
        (call_start, call_start + call.len())
    );
}

#[test]
fn adr_0008_source_feedback_matches_explicit_recurrence_and_reset() {
    let program = compile(
        "let out = feedback(previous, 2) { previous + 1 }; render 1ms;",
        RenderConfig::default(),
    )
    .unwrap()
    .result
    .expect("source feedback must compile");
    let mut vm = linen::create_vm(&program).unwrap();
    let mut first = [0.0; 6];
    vm.render_into(&mut first).unwrap();
    assert_eq!(first, [3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);

    vm.reset();
    let mut second = [0.0; 6];
    vm.render_into(&mut second).unwrap();
    assert_eq!(second, first);

    let lifted = compile(
        "let out = feedback(previous, -2) { 1 }; render 1ms;",
        RenderConfig::default(),
    )
    .unwrap()
    .result
    .expect("a Float feedback body must be lifted and a negative initial is valid");
    let mut vm = linen::create_vm(&lifted).unwrap();
    let mut samples = [0.0; 4];
    vm.render_into(&mut samples).unwrap();
    assert_eq!(samples, [1.0; 4]);
}

#[test]
fn adr_0008_feedback_runtime_error_uses_body_origin_and_absolute_frame() {
    let source = "use \"stdlib/oscillators.ln\" as oscillators; let recurse = (input: Sig): Sig => feedback(previous, 0) { input + previous }; let out = recurse(1 / (oscillators.sine(480) + 1)); render 2ms;";
    let program = compile(source, RenderConfig::default())
        .unwrap()
        .result
        .expect("a runtime feedback error is valid at compile time");
    let error = linen::render(&program, &mut Vec::new()).unwrap_err();
    let linen::render::RenderError::Diagnostic(diagnostic) = error else {
        panic!("feedback write error must be localized");
    };
    assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(75));

    let body = "input + previous";
    let body_start = source.find(body).unwrap();
    assert_eq!(
        (
            diagnostic.primary().span().start(),
            diagnostic.primary().span().end(),
        ),
        (body_start, body_start + body.len())
    );
    let call = "recurse(1 / (oscillators.sine(480) + 1))";
    let call_start = source.find(call).unwrap();
    assert_eq!(diagnostic.secondary().len(), 1);
    assert_eq!(
        (
            diagnostic.secondary()[0].span().start(),
            diagnostic.secondary()[0].span().end(),
        ),
        (call_start, call_start + call.len())
    );
}

#[test]
fn spec_7_6_long_feedback_wav_is_finite_and_block_independent() {
    let source = include_str!("../fixtures/valid/stage-06-feedback.ln");
    let first = compile(source, RenderConfig::default())
        .unwrap()
        .result
        .expect("the long feedback fixture must compile");
    let second = compile(
        source,
        RenderConfig {
            block_size: 16,
            ..RenderConfig::default()
        },
    )
    .unwrap()
    .result
    .expect("the partitioned feedback fixture must compile");
    let mut first_wav = Vec::new();
    let mut second_wav = Vec::new();
    let report = linen::render(&first, &mut first_wav).expect("the long render must succeed");
    linen::render(&second, &mut second_wav).expect("the partitioned render must succeed");

    assert_eq!(report.samples, 480_000);
    assert_eq!(first_wav.len(), 44 + 480_000 * 2);
    assert_eq!(first_wav, second_wav);
}

#[test]
fn adr_0008_feedback_lowering_builds_paired_nodes_and_shared_state() {
    let outcome = compile(
        "let out = feedback(previous, 0) { previous * 0.5 + 1 }; render 1ms;",
        RenderConfig::default(),
    )
    .unwrap();
    let program = outcome.result.expect("feedback must lower");
    let reads: Vec<_> = program
        .ir
        .nodes
        .iter()
        .filter(|node| matches!(node.op, NodeOp::FeedbackRead { .. }))
        .collect();
    let writes: Vec<_> = program
        .ir
        .nodes
        .iter()
        .filter(|node| matches!(node.op, NodeOp::FeedbackWrite { .. }))
        .collect();
    assert_eq!(reads.len(), 1);
    assert_eq!(writes.len(), 1);
    assert!(reads[0].id.index() < writes[0].id.index());
    assert_eq!(
        reads[0].op.descriptor(ValueType::Sig).resources.state_slots,
        1
    );
    assert_eq!(
        writes[0]
            .op
            .descriptor(ValueType::Sig)
            .resources
            .state_slots,
        0
    );
    assert_eq!(
        reads[0].op.descriptor(ValueType::Sig).capability,
        RuntimeCapability::Delay
    );
}

#[test]
fn adr_0008_manual_feedback_bytecode_renders_recurrence_and_reset() {
    let bytecode = feedback_bytecode(2.0);
    linen::bytecode::verify(&bytecode).unwrap();
    let mut vm = Vm::new(&bytecode, VmConfig::default()).unwrap();
    let mut first = [0.0; 6];
    vm.render_into(&mut first).unwrap();
    assert_eq!(first, [3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
    vm.reset();
    let mut second = [0.0; 6];
    vm.render_into(&mut second).unwrap();
    assert_eq!(first, second);
}

#[test]
fn adr_0008_bytecode_verifier_rejects_missing_duplicate_and_misordered_feedback_writes() {
    let mut missing = feedback_bytecode(0.0);
    missing.instructions.remove(3);
    missing.instructions[3] = Instruction::SetOutput {
        src: AudioRegister::new(1),
    };
    assert_eq!(
        linen::bytecode::verify(&missing),
        Err(BytecodeVerifyError::MissingFeedbackWrite(StateId::new(0)))
    );

    let mut duplicate = feedback_bytecode(0.0);
    duplicate.instructions.insert(
        4,
        Instruction::FeedbackWrite {
            dst: AudioRegister::new(2),
            value: linen::bytecode::Operand::Audio(AudioRegister::new(1)),
            state: StateId::new(0),
        },
    );
    assert_eq!(
        linen::bytecode::verify(&duplicate),
        Err(BytecodeVerifyError::DuplicateFeedbackWrite {
            instruction: 4,
            state: StateId::new(0),
        })
    );

    let mut misordered = feedback_bytecode(0.0);
    let write = misordered.instructions.remove(3);
    misordered.instructions.insert(0, write);
    assert_eq!(
        linen::bytecode::verify(&misordered),
        Err(BytecodeVerifyError::UninitializedAudioRegister {
            instruction: 0,
            register: AudioRegister::new(1),
        })
    );
}

#[test]
fn adr_0008_ir_verifier_checks_feedback_pairing_and_delay_capability() {
    let mut sources = SourceMap::new();
    let source = sources.add_source("feedback.ln", "");
    let span = SourceSpan::empty(source, 0);
    let graph = feedback_graph(span);
    linen::ir::verify(&graph, &sources).unwrap();
    assert_eq!(
        graph.nodes[1].op.descriptor(ValueType::Sig).capability,
        RuntimeCapability::Delay
    );

    let mut missing = graph.clone();
    missing.nodes.pop();
    missing.roots = vec![NodeId::new(1)];
    missing.output = NodeId::new(1);
    assert_eq!(
        linen::ir::verify(&missing, &sources),
        Err(IrVerifyError::MissingFeedbackWrite {
            read: NodeId::new(1),
        })
    );

    let mut duplicate = graph;
    duplicate.nodes.push(Node {
        id: NodeId::new(3),
        op: NodeOp::FeedbackWrite {
            state: NodeId::new(1),
            value: NodeId::new(1),
        },
        result_type: ValueType::Sig,
        origin: NodeOrigin::new(span),
    });
    duplicate.roots = vec![NodeId::new(2), NodeId::new(3)];
    duplicate.output = NodeId::new(3);
    assert_eq!(
        linen::ir::verify(&duplicate, &sources),
        Err(IrVerifyError::DuplicateFeedbackWrite {
            node: NodeId::new(3),
            state: NodeId::new(1),
        })
    );
}

#[test]
fn adr_0008_feedback_rejects_nonfinite_write_without_changing_state() {
    let mut feedback = Feedback::new(0.25);
    assert_eq!(feedback.read(), 0.25);
    feedback.write(0.75).unwrap();
    assert_eq!(feedback.current(), 0.75);
    assert!(feedback.write(f32::NAN).is_err());
    assert_eq!(feedback.current(), 0.75);
    feedback.reset();
    assert_eq!(feedback.current(), 0.25);

    let mut bytecode = feedback_bytecode(0.0);
    bytecode.instructions[0] = Instruction::ConstScalar {
        dst: ScalarRegister::new(0),
        value: 1e300,
    };
    let mut vm = Vm::new(&bytecode, VmConfig::default()).unwrap();
    assert_eq!(
        vm.render_into(&mut [0.0; 1]),
        Err(VmRuntimeError::NonFiniteState {
            instruction: 3,
            state: StateId::new(0),
            sample_index: 0,
        })
    );
}
