mod common;
#[path = "../test-support/reference/mod.rs"]
mod reference;

use common::{builtin, lift, number, typed_program};
use linen::bytecode::{
    AudioRegister, Bytecode, BytecodeVerifyError, Instruction, Operand, OutputLayout,
    ScalarRegister, StateId,
};
use linen::dsp::Delay;
use linen::sema::{BuiltinId, RuntimeCapability, Statefulness, Type, builtin_by_name};
use linen::vm::{Vm, VmConfig, VmCreateError};
use linen::{ErrorCode, ModuleCompileOutcome, RenderConfig, RenderConfigError, check};

fn compile(source: &str, config: RenderConfig) -> Result<ModuleCompileOutcome, RenderConfigError> {
    Ok(common::compile_with_stdlib(source, config))
}
use reference::ReferenceInterpreter;

fn delay_bytecode(frames: usize) -> Bytecode {
    Bytecode {
        instructions: vec![
            Instruction::ConstScalar {
                dst: ScalarRegister::new(0),
                value: 1.0,
            },
            Instruction::Lift {
                dst: AudioRegister::new(0),
                src: ScalarRegister::new(0),
            },
            Instruction::Delay {
                dst: AudioRegister::new(1),
                input: Operand::Audio(AudioRegister::new(0)),
                frames,
                state: StateId::new(0),
            },
            Instruction::SetOutput {
                src: AudioRegister::new(1),
            },
        ],
        scalar_register_count: 1,
        audio_register_count: 3,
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
        output: OutputLayout::Mono(AudioRegister::new(2)),
        control_source_count: 0,
        control_origins: Vec::new(),
        debug_origins: None,
    }
}

#[test]
fn adr_0008_delay_descriptor_and_default_memory_budget_are_explicit() {
    let descriptor = builtin_by_name("delay").unwrap();
    assert_eq!(descriptor.id, BuiltinId::DELAY);
    assert_eq!(descriptor.signature.parameters, [Type::Sig, Type::Float]);
    assert_eq!(descriptor.signature.result, Type::Sig);
    assert_eq!(descriptor.statefulness, Statefulness::Stateful);
    assert_eq!(descriptor.capability, RuntimeCapability::Delay);
    assert_eq!(descriptor.resources.audio_registers, 1);
    assert_eq!(descriptor.resources.state_slots, 1);
    assert_eq!(
        RenderConfig::default().max_delay_buffer_bytes,
        64 * 1024 * 1024
    );
    assert_eq!(VmConfig::default().max_delay_buffer_bytes, 64 * 1024 * 1024);
}

#[test]
fn adr_0008_reference_delay_is_a_zeroed_exact_frame_shift() {
    let seconds = 2.0 / 48_000.0;
    let program = typed_program(
        builtin(
            BuiltinId::DELAY,
            vec![lift(number(1.0)), number(seconds)],
            Type::Sig,
        ),
        8,
    );
    let mut reference = ReferenceInterpreter::new(&program);
    let expected = [0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0];
    for (index, expected) in expected.into_iter().enumerate() {
        assert_eq!(
            reference.next_sample(index as u64, 48_000).unwrap(),
            expected
        );
    }

    reference.reset();
    assert_eq!(reference.next_sample(0, 48_000).unwrap(), 0.0);
    assert_eq!(reference.next_sample(1, 48_000).unwrap(), 0.0);
    assert_eq!(reference.next_sample(2, 48_000).unwrap(), 1.0);
}

#[test]
fn adr_0008_production_delay_wraps_and_rejects_nonfinite_input_without_commit() {
    let mut delay = Delay::new(3);
    let inputs = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    let expected = [0.0, 0.0, 0.0, 1.0, 2.0, 3.0];
    for (index, (input, expected)) in inputs.into_iter().zip(expected).enumerate() {
        assert_eq!(
            delay.next_sample(input).unwrap(),
            expected,
            "sample {index}"
        );
        assert_eq!(delay.cursor(), (index + 1) % 3);
    }

    let cursor = delay.cursor();
    assert!(delay.next_sample(f32::NAN).is_err());
    assert_eq!(delay.cursor(), cursor);
    assert_eq!(delay.next_sample(7.0).unwrap(), 4.0);
    delay.reset();
    assert_eq!(delay.cursor(), 0);
    assert_eq!(delay.next_sample(8.0).unwrap(), 0.0);
}

#[test]
fn adr_0008_bytecode_rejects_zero_frames_and_vm_checks_total_delay_bytes() {
    let invalid = delay_bytecode(0);
    assert_eq!(
        linen::bytecode::verify(&invalid),
        Err(BytecodeVerifyError::InvalidDelayFrames { instruction: 2 })
    );

    let bytecode = delay_bytecode(2);
    Vm::new(
        &bytecode,
        VmConfig {
            max_delay_buffer_bytes: 8,
            ..VmConfig::default()
        },
    )
    .expect("eight bytes exactly fit two f32 frames");

    for limit in [0, 7] {
        let error = Vm::new(
            &bytecode,
            VmConfig {
                max_delay_buffer_bytes: limit,
                ..VmConfig::default()
            },
        )
        .expect_err("the delay exceeds its configured byte budget");
        assert_eq!(
            error,
            VmCreateError::DelayMemoryLimit {
                requested: 8,
                limit,
            }
        );
    }
}

#[test]
fn regression_stage_06_bytecode_rejects_individual_and_total_delay_size_overflow() {
    assert_eq!(
        linen::bytecode::verify(&delay_bytecode(usize::MAX)),
        Err(BytecodeVerifyError::DelayBufferSizeOverflow { instruction: 2 })
    );

    let frames = usize::MAX / size_of::<f32>();
    let mut total = delay_bytecode(frames);
    total.instructions.pop();
    total.instructions.extend([
        Instruction::Delay {
            dst: AudioRegister::new(2),
            input: Operand::Audio(AudioRegister::new(0)),
            frames,
            state: StateId::new(1),
        },
        Instruction::SetOutput {
            src: AudioRegister::new(2),
        },
    ]);
    total.audio_register_count = 4;
    total.state_count = 2;
    total.output = OutputLayout::Mono(AudioRegister::new(3));

    assert_eq!(
        linen::bytecode::verify(&total),
        Err(BytecodeVerifyError::DelayBufferSizeOverflow { instruction: 3 })
    );
}

#[test]
fn adr_0008_delay_seconds_have_exact_codes_and_primary_spans() {
    for (seconds, code) in [
        ("0", ErrorCode::InvalidDelay),
        ("-0.001", ErrorCode::InvalidDelay),
        ("0.0000001", ErrorCode::InvalidDelay),
        ("1e999", ErrorCode::InvalidFloat),
        ("1e308", ErrorCode::RenderOverflow),
    ] {
        let source = format!("let out = delay(1, {seconds}); render 1ms;");
        let outcome = compile(&source, RenderConfig::default()).unwrap();
        let diagnostic = outcome.result.unwrap_err().as_diagnostic().unwrap().clone();
        assert_eq!(diagnostic.code(), code, "seconds: {seconds}");
        let start = source.find(seconds).unwrap();
        assert_eq!(
            (
                diagnostic.primary().span().start(),
                diagnostic.primary().span().end()
            ),
            (start, start + seconds.len())
        );
    }
}

#[test]
fn adr_0008_compile_checks_total_delay_budget_in_canonical_order() {
    let source = "let first = delay(0, 0.0001); let second = delay(0, 0.0001); let out = first + second; render 1ms;";
    compile(
        source,
        RenderConfig {
            max_delay_buffer_bytes: 40,
            ..RenderConfig::default()
        },
    )
    .unwrap()
    .result
    .expect("two buffers exactly within the budget must compile");

    let outcome = compile(
        source,
        RenderConfig {
            max_delay_buffer_bytes: 39,
            ..RenderConfig::default()
        },
    )
    .unwrap();
    let diagnostic = outcome.result.unwrap_err().as_diagnostic().unwrap().clone();
    assert_eq!(diagnostic.code(), ErrorCode::DelayMemoryLimit);
    let second = source.rfind("0.0001").unwrap();
    assert_eq!(
        (
            diagnostic.primary().span().start(),
            diagnostic.primary().span().end()
        ),
        (second, second + "0.0001".len())
    );
}

#[test]
fn adr_0008_delay_runtime_error_uses_full_call_and_absolute_frame() {
    let source = "use \"stdlib/oscillators.ln\" as oscillators; let zero = oscillators.sine(0); let invalid = zero / zero; let out = delay(invalid, 0.001); render 1ms;";
    let program = compile(source, RenderConfig::default())
        .unwrap()
        .result
        .expect("nonfinite runtime input is valid at compile time");
    let error = linen::render(&program, &mut Vec::new()).expect_err("delay must reject its input");
    let linen::render::RenderError::Diagnostic(diagnostic) = error else {
        panic!("runtime error must be localized");
    };
    assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(0));
    let call = source.find("delay(invalid, 0.001)").unwrap();
    assert_eq!(
        (
            diagnostic.primary().span().start(),
            diagnostic.primary().span().end()
        ),
        (call, call + "delay(invalid, 0.001)".len())
    );
}

#[test]
fn adr_0008_delay_rounds_half_frames_away_from_zero() {
    let source = "let out = delay(0, 2.5 / 48000); render 1ms;";
    let program = compile(source, RenderConfig::default())
        .unwrap()
        .result
        .expect("a half-frame rounds up to three frames");
    let delay = program
        .ir
        .nodes
        .iter()
        .find(|node| matches!(node.op, linen::ir::NodeOp::Delay { .. }))
        .unwrap();
    let linen::ir::NodeOp::Delay { frames, .. } = delay.op else {
        unreachable!();
    };
    assert_eq!(frames, 3);
}

#[test]
fn adr_0008_delay_seconds_are_checked_in_unused_functions_and_per_call() {
    let unused = "let unused = (input: Sig): Sig => delay(input, 0); let out = 0; render 1ms;";
    assert_eq!(
        check(unused).result.unwrap_err().code(),
        ErrorCode::InvalidDelay
    );

    let source = "let make = (input: Sig, seconds: Float): Sig => delay(input, seconds); let out = make(0, 0); render 1ms;";
    let outcome = compile(source, RenderConfig::default()).unwrap();
    let diagnostic = outcome.result.unwrap_err().as_diagnostic().unwrap().clone();
    assert_eq!(diagnostic.code(), ErrorCode::InvalidDelay);
    let seconds = source.find("seconds);").unwrap();
    assert_eq!(
        (
            diagnostic.primary().span().start(),
            diagnostic.primary().span().end()
        ),
        (seconds, seconds + "seconds".len())
    );
    assert_eq!(diagnostic.secondary().len(), 1);
    assert_eq!(
        diagnostic.secondary()[0].span().start(),
        source.find("make(0, 0)").unwrap()
    );
}

#[test]
fn adr_0008_delay_uses_selected_sample_rate_while_check_uses_48000() {
    let source = "let out = delay(0, 1 / 24000); render 1ms;";
    check(source)
        .result
        .expect("check uses 48000 Hz, where the delay rounds to two frames");
    let program = compile(source, RenderConfig::default())
        .unwrap()
        .result
        .expect("two frames fit the default configuration");
    assert!(
        program
            .ir
            .nodes
            .iter()
            .any(|node| { matches!(node.op, linen::ir::NodeOp::Delay { frames: 2, .. }) })
    );

    let outcome = compile(
        source,
        RenderConfig {
            sample_rate: 8_000,
            ..RenderConfig::default()
        },
    )
    .unwrap();
    let diagnostic = outcome.result.unwrap_err().as_diagnostic().unwrap().clone();
    assert_eq!(diagnostic.code(), ErrorCode::InvalidDelay);
    let seconds = "1 / 24000";
    let start = source.find(seconds).unwrap();
    assert_eq!(
        (
            diagnostic.primary().span().start(),
            diagnostic.primary().span().end(),
        ),
        (start, start + seconds.len())
    );
}

#[test]
fn adr_0008_check_does_not_apply_the_protective_delay_budget() {
    let source = "let out = delay(0, 1); render 1ms;";
    check(source)
        .result
        .expect("check validates intrinsic delay frames without the memory budget");
    let outcome = compile(
        source,
        RenderConfig {
            max_delay_buffer_bytes: 0,
            ..RenderConfig::default()
        },
    )
    .unwrap();
    let diagnostic = outcome.result.unwrap_err().as_diagnostic().unwrap().clone();
    assert_eq!(diagnostic.code(), ErrorCode::DelayMemoryLimit);
    let start = source.find("1);").unwrap();
    assert_eq!(
        (
            diagnostic.primary().span().start(),
            diagnostic.primary().span().end(),
        ),
        (start, start + 1)
    );
}
