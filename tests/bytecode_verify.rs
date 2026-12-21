mod common;

use linen::bytecode::{
    AudioRegister, BinaryOp, Bytecode, BytecodeVerifyError, Instruction, Operand, OutputLayout,
    PredicateRegister, ScalarRegister, StateId, UnaryMathOp, WideRegister, codegen, verify,
    verify_origins,
};
use linen::ir::NodeOrigin;
use linen::{
    CompileConfig, ModuleCompileOutcome, OptimizationLevel, RenderConfig, RenderConfigError,
    SourceMap, SourceSpan,
};

fn compile(source: &str, config: RenderConfig) -> Result<ModuleCompileOutcome, RenderConfigError> {
    Ok(common::compile_with_stdlib(source, config))
}

fn compile_with_config(
    logical_name: &str,
    source: &str,
    config: CompileConfig,
    render_config: RenderConfig,
) -> Result<ModuleCompileOutcome, RenderConfigError> {
    Ok(common::compile_with_stdlib_config(
        logical_name,
        source,
        config,
        render_config,
    ))
}

fn context() -> (SourceMap, SourceSpan) {
    let mut sources = SourceMap::new();
    let source = sources.add_source("bytecode.ln", "0");
    let span = SourceSpan::new(source, 0, 1).expect("the test span is valid");
    (sources, span)
}

fn origin(span: SourceSpan) -> NodeOrigin {
    NodeOrigin::new(span)
}

fn compiled_output_origin(program: &linen::CompiledProgram) -> NodeOrigin {
    let span = program
        .typed
        .bindings()
        .iter()
        .find(|binding| binding.id == program.typed.output)
        .expect("compiled output must have a binding")
        .value
        .span;

    NodeOrigin::new(span)
}

fn constant_program(span: SourceSpan) -> Bytecode {
    Bytecode {
        instructions: vec![
            Instruction::ConstScalar {
                dst: ScalarRegister::new(0),
                value: 0.25,
            },
            Instruction::Lift {
                dst: AudioRegister::new(0),
                src: ScalarRegister::new(0),
            },
            Instruction::SetOutput {
                src: AudioRegister::new(0),
            },
        ],
        scalar_register_count: 1,
        audio_register_count: 2,
        wide_register_count: 0,
        word_register_count: 0,
        predicate_register_count: 0,
        state_count: 0,
        stores: Vec::new(),
        sequences: Vec::new(),
        events: Vec::new(),
        event_loops: Vec::new(),
        emit_payloads: Vec::new(),
        event_memory_bytes: 0,
        output: OutputLayout::Mono(AudioRegister::new(1)),
        control_source_count: 0,
        control_origins: Vec::new(),
        debug_origins: Some(vec![origin(span), origin(span), origin(span)]),
    }
}

fn state_program(span: SourceSpan) -> Bytecode {
    Bytecode {
        instructions: vec![
            Instruction::ConstScalar {
                dst: ScalarRegister::new(0),
                value: 480.0,
            },
            Instruction::Lift {
                dst: AudioRegister::new(0),
                src: ScalarRegister::new(0),
            },
            Instruction::Phase {
                dst: WideRegister::new(0),
                freq: Operand::Audio(AudioRegister::new(0)),
                state: StateId::new(0),
            },
            Instruction::NarrowToAudio {
                dst: AudioRegister::new(1),
                src: WideRegister::new(0),
            },
            Instruction::SetOutput {
                src: AudioRegister::new(1),
            },
        ],
        scalar_register_count: 1,
        audio_register_count: 3,
        wide_register_count: 1,
        word_register_count: 0,
        predicate_register_count: 0,
        state_count: 1,
        stores: Vec::new(),
        sequences: Vec::new(),
        events: Vec::new(),
        event_loops: Vec::new(),
        emit_payloads: Vec::new(),
        event_memory_bytes: 0,
        output: OutputLayout::Mono(AudioRegister::new(2)),
        control_source_count: 0,
        control_origins: Vec::new(),
        debug_origins: Some(vec![origin(span); 5]),
    }
}

#[test]
fn adr_0005_codegen_has_explicit_register_state_output_and_origin_layout() {
    let outcome = compile_with_config(
        "input.ln",
        "let out = sin32(480) * 0.1; render 1ms;",
        CompileConfig {
            optimization: OptimizationLevel::None,
            ..CompileConfig::default()
        },
        RenderConfig::default(),
    )
    .expect("the default config is valid");
    let program = outcome.result.as_ref().expect("the source should compile");
    let bytecode = &program.bytecode;

    assert_eq!(
        bytecode.instructions,
        vec![
            Instruction::ConstScalar {
                dst: ScalarRegister::new(0),
                value: 480.0,
            },
            Instruction::Lift {
                dst: AudioRegister::new(0),
                src: ScalarRegister::new(0),
            },
            Instruction::UnaryAudioMath {
                op: UnaryMathOp::Sin,
                dst: AudioRegister::new(1),
                src: Operand::Audio(AudioRegister::new(0)),
            },
            Instruction::ConstScalar {
                dst: ScalarRegister::new(1),
                value: 0.1,
            },
            Instruction::Lift {
                dst: AudioRegister::new(2),
                src: ScalarRegister::new(1),
            },
            Instruction::BinaryAudio {
                op: BinaryOp::Multiply,
                dst: AudioRegister::new(3),
                lhs: Operand::Audio(AudioRegister::new(1)),
                rhs: Operand::Audio(AudioRegister::new(2)),
            },
            Instruction::SetOutput {
                src: AudioRegister::new(3),
            },
        ]
    );
    assert_eq!(bytecode.scalar_register_count, 2);
    assert_eq!(bytecode.audio_register_count, 5);
    assert_eq!(bytecode.state_count, 0);
    assert_eq!(bytecode.output, OutputLayout::Mono(AudioRegister::new(4)));
    assert_eq!(bytecode.debug_origins.as_ref().map(Vec::len), Some(7));
    verify(bytecode).expect("codegen must produce structurally valid bytecode");
    verify_origins(bytecode, &outcome.sources).expect("codegen origins must be valid");
    assert_eq!(
        *bytecode,
        codegen(&program.ir, compiled_output_origin(program))
    );
}

#[test]
fn adr_0005_set_output_origin_is_the_full_out_value_for_aliases() {
    let outcome = compile(
        include_str!("../fixtures/regression/stage-03-set-output-origin.ln"),
        RenderConfig::default(),
    )
    .expect("the default config is valid");
    let program = outcome.result.as_ref().expect("the source should compile");
    let output_origin = compiled_output_origin(program);
    assert_eq!(
        (
            output_origin.primary.source().index(),
            output_origin.primary.start(),
            output_origin.primary.end()
        ),
        (
            0,
            include_str!("../fixtures/regression/stage-03-set-output-origin.ln")
                .rfind("wave")
                .unwrap(),
            include_str!("../fixtures/regression/stage-03-set-output-origin.ln")
                .rfind("wave")
                .unwrap()
                + 4,
        )
    );

    let set_output_origin = program
        .bytecode
        .debug_origins
        .as_ref()
        .and_then(|origins| origins.last())
        .expect("SetOutput must retain an origin");
    assert_eq!(*set_output_origin, output_origin);
    verify_origins(&program.bytecode, &outcome.sources)
        .expect("the full output origin must remain source-aware");
}

#[test]
fn spec_5_7_verifier_accepts_manually_built_valid_bytecode() {
    let (sources, span) = context();
    let bytecode = constant_program(span);
    verify(&bytecode).expect("the manual bytecode is structurally valid");
    verify_origins(&bytecode, &sources).expect("the manual origins are valid");

    let mut stripped = bytecode.clone();
    stripped.strip_debug_info();
    verify(&stripped).expect("stripped bytecode remains structurally valid");
    verify_origins(&stripped, &sources).expect("missing origins are explicitly allowed");
}

#[test]
fn spec_5_7_verifier_rejects_unknown_register_indices() {
    let (_, span) = context();
    let mut scalar = constant_program(span);
    scalar.instructions[1] = Instruction::Lift {
        dst: AudioRegister::new(0),
        src: ScalarRegister::new(1),
    };
    assert_eq!(
        verify(&scalar),
        Err(BytecodeVerifyError::UnknownScalarRegister {
            instruction: 1,
            register: ScalarRegister::new(1),
        })
    );

    let mut audio = constant_program(span);
    audio.instructions[2] = Instruction::SetOutput {
        src: AudioRegister::new(2),
    };
    assert_eq!(
        verify(&audio),
        Err(BytecodeVerifyError::UnknownAudioRegister {
            instruction: 2,
            register: AudioRegister::new(2),
        })
    );
}

#[test]
fn spec_5_7_verifier_rejects_uninitialized_inputs() {
    let (_, span) = context();
    let mut scalar = constant_program(span);
    scalar.instructions.swap(0, 1);
    assert_eq!(
        verify(&scalar),
        Err(BytecodeVerifyError::UninitializedScalarRegister {
            instruction: 0,
            register: ScalarRegister::new(0),
        })
    );

    let audio = Bytecode {
        instructions: vec![
            Instruction::NegAudio {
                dst: AudioRegister::new(0),
                src: AudioRegister::new(0),
            },
            Instruction::SetOutput {
                src: AudioRegister::new(0),
            },
        ],
        scalar_register_count: 0,
        audio_register_count: 2,
        wide_register_count: 0,
        word_register_count: 0,
        predicate_register_count: 0,
        state_count: 0,
        stores: Vec::new(),
        sequences: Vec::new(),
        events: Vec::new(),
        event_loops: Vec::new(),
        emit_payloads: Vec::new(),
        event_memory_bytes: 0,
        output: OutputLayout::Mono(AudioRegister::new(1)),
        control_source_count: 0,
        control_origins: Vec::new(),
        debug_origins: None,
    };
    assert_eq!(
        verify(&audio),
        Err(BytecodeVerifyError::UninitializedAudioRegister {
            instruction: 0,
            register: AudioRegister::new(0),
        })
    );
}

#[test]
fn spec_5_7_verifier_rejects_nonfinite_scalar_constants() {
    let (_, span) = context();
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut bytecode = constant_program(span);
        bytecode.instructions[0] = Instruction::ConstScalar {
            dst: ScalarRegister::new(0),
            value,
        };
        assert_eq!(
            verify(&bytecode),
            Err(BytecodeVerifyError::NonFiniteConstant { instruction: 0 })
        );
    }
}

#[test]
fn spec_5_7_verifier_rejects_unknown_duplicate_and_missing_states() {
    let (_, span) = context();
    let mut unknown = state_program(span);
    unknown.instructions[2] = Instruction::Phase {
        dst: WideRegister::new(0),
        freq: Operand::Audio(AudioRegister::new(0)),
        state: StateId::new(1),
    };
    assert_eq!(
        verify(&unknown),
        Err(BytecodeVerifyError::UnknownState {
            instruction: 2,
            state: StateId::new(1),
        })
    );

    let mut duplicate = state_program(span);
    duplicate.instructions.insert(
        3,
        Instruction::Phase {
            dst: WideRegister::new(0),
            freq: Operand::Audio(AudioRegister::new(0)),
            state: StateId::new(0),
        },
    );
    assert_eq!(
        verify(&duplicate),
        Err(BytecodeVerifyError::DuplicateState {
            instruction: 3,
            state: StateId::new(0),
        })
    );

    let mut missing = state_program(span);
    missing.state_count = 2;
    assert_eq!(
        verify(&missing),
        Err(BytecodeVerifyError::MissingState(StateId::new(1)))
    );
}

#[test]
fn spec_5_7_verifier_enforces_the_dedicated_output_protocol() {
    let (_, span) = context();
    let mut missing = constant_program(span);
    missing.instructions.pop();
    assert_eq!(verify(&missing), Err(BytecodeVerifyError::MissingSetOutput));

    let mut early = constant_program(span);
    early.instructions.insert(
        2,
        Instruction::SetOutput {
            src: AudioRegister::new(0),
        },
    );
    assert_eq!(
        verify(&early),
        Err(BytecodeVerifyError::NonFinalSetOutput { instruction: 2 })
    );

    let mut out_of_range = constant_program(span);
    out_of_range.output = OutputLayout::Mono(AudioRegister::new(2));
    assert_eq!(
        verify(&out_of_range),
        Err(BytecodeVerifyError::OutputOutOfRange(AudioRegister::new(2)))
    );

    let mut written = constant_program(span);
    written.instructions.insert(
        2,
        Instruction::NegAudio {
            dst: AudioRegister::new(1),
            src: AudioRegister::new(0),
        },
    );
    assert_eq!(
        verify(&written),
        Err(BytecodeVerifyError::OutputWritten { instruction: 2 })
    );
}

#[test]
fn spec_5_7_origin_verifier_rejects_count_and_source_corruption() {
    let (sources, span) = context();
    let mut count = constant_program(span);
    count.debug_origins = Some(vec![origin(span)]);
    assert_eq!(
        verify_origins(&count, &sources),
        Err(BytecodeVerifyError::DebugOriginCount {
            instructions: 3,
            origins: 1,
        })
    );

    let mut other = SourceMap::new();
    other.add_source("zero.ln", "0");
    let unknown = other.add_source("one.ln", "1");
    let mut invalid = constant_program(span);
    invalid.debug_origins = Some(vec![origin(SourceSpan::empty(unknown, 0)); 3]);
    assert_eq!(
        verify_origins(&invalid, &sources),
        Err(BytecodeVerifyError::InvalidOrigin { instruction: 0 })
    );

    let mut unicode = SourceMap::new();
    let unicode_id = unicode.add_source("unicode.ln", "ё");
    let non_boundary = SourceSpan::new(unicode_id, 0, 1).expect("offsets are ordered");
    let mut non_utf8 = constant_program(non_boundary);
    non_utf8.debug_origins = Some(vec![origin(non_boundary); 3]);
    assert_eq!(
        verify_origins(&non_utf8, &unicode),
        Err(BytecodeVerifyError::InvalidOrigin { instruction: 0 })
    );
}

#[test]
fn adr_0005_stripping_debug_info_changes_only_origins() {
    let (_, span) = context();
    let original = state_program(span);
    let mut stripped = original.clone();
    stripped.strip_debug_info();

    assert_eq!(stripped.instructions, original.instructions);
    assert_eq!(
        stripped.scalar_register_count,
        original.scalar_register_count
    );
    assert_eq!(stripped.audio_register_count, original.audio_register_count);
    assert_eq!(stripped.state_count, original.state_count);
    assert_eq!(stripped.output, original.output);
    assert_eq!(stripped.debug_origins, None);
}

#[test]
fn spec_4_8_7_ensure_codegen_uses_allocated_result_register() {
    let outcome = compile_with_config(
        "ensure.ln",
        "let validation = ensure(true); let out = select32(validation, 0.25, 0.5); render 1ms;",
        CompileConfig {
            optimization: OptimizationLevel::None,
            ..CompileConfig::default()
        },
        RenderConfig::default(),
    )
    .unwrap();
    let program = outcome.result.as_ref().unwrap();
    let (ensure_index, ensure_dst) = program
        .bytecode
        .instructions
        .iter()
        .enumerate()
        .find_map(|(index, instruction)| match instruction {
            Instruction::Ensure { dst, .. } => Some((index, *dst)),
            _ => None,
        })
        .expect("the source must contain Ensure");
    let (select_index, select_condition) = program
        .bytecode
        .instructions
        .iter()
        .enumerate()
        .find_map(|(index, instruction)| match instruction {
            Instruction::SelectAudio { condition, .. } => Some((index, *condition)),
            _ => None,
        })
        .expect("the Ensure result must feed SelectAudio");

    assert!(ensure_index < select_index);
    assert_eq!(select_condition, ensure_dst);
    assert_eq!(program.bytecode.predicate_register_count, 2);
    assert_eq!(program.bytecode.state_count, 0);
    verify(&program.bytecode).unwrap();
    verify_origins(&program.bytecode, &outcome.sources).unwrap();
}

#[test]
fn spec_4_8_7_ensure_verifier_rejects_unknown_and_uninitialized_predicates() {
    let (_, span) = context();
    let mut valid = constant_program(span);
    valid.instructions.splice(
        0..0,
        [
            Instruction::ConstPredicate {
                dst: PredicateRegister::new(0),
                value: true,
            },
            Instruction::Ensure {
                dst: PredicateRegister::new(1),
                condition: PredicateRegister::new(0),
            },
        ],
    );
    valid.predicate_register_count = 2;
    valid.debug_origins = Some(vec![origin(span); 5]);
    verify(&valid).unwrap();

    let mut unknown_condition = valid.clone();
    let Instruction::Ensure { condition, .. } = &mut unknown_condition.instructions[1] else {
        panic!("Ensure must remain at instruction 1");
    };
    *condition = PredicateRegister::new(2);
    assert_eq!(
        verify(&unknown_condition),
        Err(BytecodeVerifyError::UnknownPredicateRegister {
            instruction: 1,
            register: PredicateRegister::new(2),
        })
    );

    let mut uninitialized_condition = valid.clone();
    let Instruction::Ensure { condition, .. } = &mut uninitialized_condition.instructions[1] else {
        panic!("Ensure must remain at instruction 1");
    };
    *condition = PredicateRegister::new(1);
    assert_eq!(
        verify(&uninitialized_condition),
        Err(BytecodeVerifyError::UninitializedPredicateRegister {
            instruction: 1,
            register: PredicateRegister::new(1),
        })
    );

    let mut unknown_dst = valid;
    let Instruction::Ensure { dst, .. } = &mut unknown_dst.instructions[1] else {
        panic!("Ensure must remain at instruction 1");
    };
    *dst = PredicateRegister::new(2);
    assert_eq!(
        verify(&unknown_dst),
        Err(BytecodeVerifyError::UnknownPredicateRegister {
            instruction: 1,
            register: PredicateRegister::new(2),
        })
    );
}
