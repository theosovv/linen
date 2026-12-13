mod common;

#[path = "../test-support/reference/record.rs"]
mod record_reference;

use common::vm_values;
use linen::bytecode::{BinaryOp, FeedbackOperand, Instruction, WideRegister};
use linen::module::ModuleSourceSet;
use linen::vm::VmRuntimeError;
use linen::{
    CompileConfig, ErrorCode, ModuleCompileOutcome, OptimizationLevel, RenderConfig, RenderError,
    compile_modules, compile_with_config, create_vm, render,
};
use record_reference::biquad_sample;

fn compile_source_outcome(
    entry: &str,
    optimization: OptimizationLevel,
    block_size: usize,
) -> ModuleCompileOutcome {
    let mut sources = ModuleSourceSet::new("main.ln", entry).unwrap();
    sources
        .add_module("stdlib/filters.ln", include_str!("../stdlib/filters.ln"))
        .unwrap();
    compile_modules(
        &sources,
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
}

fn compile_source(
    entry: &str,
    optimization: OptimizationLevel,
    block_size: usize,
) -> linen::CompiledProgram {
    compile_source_outcome(entry, optimization, block_size)
        .result
        .expect("source RBJ must compile")
}

fn compile_native(
    entry: &str,
    optimization: OptimizationLevel,
    block_size: usize,
) -> linen::CompiledProgram {
    compile_with_config(
        "main.ln",
        entry,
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
    .expect("native RBJ must compile")
}

fn source_entry(body: &str) -> String {
    format!("use \"stdlib/filters.ln\" as filters; {body}")
}

fn expected_rbj(
    frames: usize,
    input: &dyn Fn(usize) -> f32,
    cutoff: &dyn Fn(usize) -> f32,
    q: &dyn Fn(usize) -> f32,
) -> Vec<f32> {
    let mut history = [0.0; 4];
    (0..frames)
        .map(|frame| {
            biquad_sample(&mut history, input(frame), cutoff(frame), q(frame), 48_000)
                .expect("the independent RBJ vector must be finite")
        })
        .collect()
}

fn assert_source_native_and_reference(body: &str, expected: &[f32], blocks: &[usize]) {
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        for block_size in blocks {
            let source = compile_source(&source_entry(body), optimization, *block_size);
            let native = compile_native(
                &body.replace("filters.biquad_lowpass", "biquad_lowpass"),
                optimization,
                *block_size,
            );
            let source_values = vm_values(&source);
            let native_values = vm_values(&native);
            assert_eq!(
                source_values, native_values,
                "source/native {optimization:?}/{block_size}"
            );
            for (frame, (actual, expected)) in source_values.iter().zip(expected).enumerate() {
                common::assert_close(*actual, *expected, frame);
            }
        }
    }
}

fn analytic_sine(frame: usize) -> f32 {
    let phase = (480.0 * frame as f64 / 48_000.0).rem_euclid(1.0);
    (2.0 * std::f64::consts::PI * phase).sin() as f32
}

#[test]
fn spec_4_8_9_source_rbj_impulse_matches_independent_recurrence_and_native() {
    let body = "let input = select32(phasor(480) <= 0, 1, 0); let out = filters.biquad_lowpass(input, 6000, 0.707); render 1ms;";
    let expected = expected_rbj(
        48,
        &|frame| if frame == 0 { 1.0 } else { 0.0 },
        &|_| 6_000.0,
        &|_| 0.707,
    );
    assert_source_native_and_reference(body, &expected, &[1, 3, 64, 128, 256]);
}

#[test]
fn spec_4_8_9_source_rbj_high_q_long_render_matches_independent_recurrence() {
    let body =
        "let input = sine(480); let out = filters.biquad_lowpass(input, 6000, 1000); render 200ms;";
    let expected = expected_rbj(9_600, &analytic_sine, &|_| 6_000.0, &|_| 1_000.0);
    assert_source_native_and_reference(body, &expected, &[128, 256]);
    let program = compile_source(&source_entry(body), OptimizationLevel::Baseline, 128);
    let actual = vm_values(&program);
    common::assert_reset_repeats(&program, &actual);
}

#[test]
fn spec_4_8_9_source_rbj_endpoints_return_output_and_clear_next_histories() {
    let body = concat!(
        "let p = phasor(6000); let input = sine(480); ",
        "let cutoff = select32(p < 0.25, 1000, select32(p < 0.5, 0, ",
        "select32(p < 0.75, 24000, 30000))); ",
        "let out = filters.biquad_lowpass(input, cutoff, 0.707); render 1ms;"
    );
    let expected = expected_rbj(
        48,
        &analytic_sine,
        &|frame| {
            let phase = (6_000.0 * frame as f64 / 48_000.0).rem_euclid(1.0);
            if phase < 0.25 {
                1_000.0
            } else if phase < 0.5 {
                0.0
            } else if phase < 0.75 {
                24_000.0
            } else {
                30_000.0
            }
        },
        &|_| 0.707,
    );
    assert_source_native_and_reference(body, &expected, &[1, 3, 64, 128, 256]);

    for cutoff in [-100.0, 0.0] {
        let body = format!("let out = filters.biquad_lowpass(0.5, {cutoff}, 0.707); render 1ms;");
        assert_source_native_and_reference(&body, &[0.0; 48], &[3]);
    }
}

#[test]
fn spec_4_8_9_source_rbj_nonfinite_arguments_preserve_source_origins_and_reset() {
    for check in ["input", "cutoff", "q"] {
        let argument = "1 / (sine(480) + 1)";
        let (input, cutoff, q) = match check {
            "input" => (argument, "1000", "0.75"),
            "cutoff" => ("0.5", argument, "0.75"),
            _ => ("0.5", "1000", argument),
        };
        let body = format!("let out = filters.biquad_lowpass({input}, {cutoff}, {q}); render 2ms;");
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            let outcome = compile_source_outcome(&source_entry(&body), optimization, 128);
            let program = outcome
                .result
                .clone()
                .expect("nonfinite runtime is valid source");
            let error = render(&program, &mut Vec::new()).expect_err("argument must fail");
            let RenderError::Diagnostic(diagnostic) = error else {
                panic!("RBJ argument error must retain a source diagnostic");
            };
            assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
            assert_eq!(diagnostic.sample_index(), Some(75));
            let span = diagnostic.primary().span();
            let file = outcome.sources.get(span.source()).unwrap();
            assert_eq!(file.logical_name(), "stdlib/filters.ln");
            let expected_primary = format!("ensure_finite32({check})");
            assert_eq!(&file.text()[span.start()..span.end()], expected_primary);
            assert!(!diagnostic.secondary().is_empty());
            for label in diagnostic.secondary() {
                let source = outcome.sources.get(label.span().source()).unwrap();
                assert!(label.span().end() <= source.text().len());
            }

            let mut vm = create_vm(&program).unwrap();
            let mut values = vec![0.0; 75];
            vm.render_into(&mut values).unwrap();
            assert!(vm.render_into(&mut [0.0]).is_err());
            assert_eq!(vm.render_into(&mut []), Err(VmRuntimeError::Poisoned));
            vm.reset();
            let mut reset_values = vec![0.0; 75];
            vm.render_into(&mut reset_values).unwrap();
            assert_eq!(reset_values, values);
        }
    }
}

fn inject_nan(program: &mut linen::CompiledProgram) -> WideRegister {
    program.bytecode.strip_debug_info();
    let first = WideRegister::new(program.bytecode.wide_register_count);
    let second = WideRegister::new(first.index() + 1);
    let result = WideRegister::new(first.index() + 2);
    program.bytecode.wide_register_count += 3;
    program.bytecode.instructions.splice(
        0..0,
        [
            Instruction::ConstWide {
                dst: first,
                value: 0.0,
            },
            Instruction::ConstWide {
                dst: second,
                value: 0.0,
            },
            Instruction::BinaryWide {
                op: BinaryOp::Divide,
                dst: result,
                lhs: first,
                rhs: second,
            },
        ],
    );
    result
}

fn inject_wide_constant(program: &mut linen::CompiledProgram, value: f64) -> WideRegister {
    program.bytecode.strip_debug_info();
    let register = WideRegister::new(program.bytecode.wide_register_count);
    program.bytecode.wide_register_count += 1;
    program.bytecode.instructions.insert(
        0,
        Instruction::ConstWide {
            dst: register,
            value,
        },
    );
    register
}

fn runtime_error(program: &linen::CompiledProgram) -> VmRuntimeError {
    linen::bytecode::verify(&program.bytecode).expect("injected protocol must remain structural");
    create_vm(program)
        .unwrap()
        .render_into(&mut [0.0])
        .expect_err("injected nonfinite value must fail")
}

#[test]
fn spec_4_8_9_source_rbj_output_narrow_and_each_history_failure_are_checked() {
    let body = "let out = filters.biquad_lowpass(0.5, 1000, 0.75); render 1ms;";
    let valid = compile_source(&source_entry(body), OptimizationLevel::Baseline, 128);

    let mut output = valid.clone();
    let nan = inject_nan(&mut output);
    let commit_index = output
        .bytecode
        .instructions
        .iter()
        .position(|instruction| matches!(instruction, Instruction::FeedbackGroupCommit { .. }))
        .unwrap();
    let first_state = output
        .bytecode
        .instructions
        .iter()
        .find_map(|instruction| match instruction {
            Instruction::FeedbackGroupRead { state, .. } => Some(*state),
            _ => None,
        })
        .unwrap();
    let Instruction::FeedbackGroupCommit { outputs, .. } =
        &mut output.bytecode.instructions[commit_index]
    else {
        panic!("source RBJ must contain a group commit");
    };
    *outputs = vec![FeedbackOperand::Wide(nan)];
    assert_eq!(
        runtime_error(&output),
        VmRuntimeError::NonFiniteState {
            instruction: commit_index,
            state: first_state,
            sample_index: 0,
        }
    );

    let mut wide_output = valid.clone();
    let nan = inject_nan(&mut wide_output);
    let narrow_source = wide_output
        .bytecode
        .instructions
        .iter()
        .find_map(|instruction| match instruction {
            Instruction::NarrowToAudio { src, .. } => Some(*src),
            _ => None,
        })
        .unwrap();
    let ensure_index = wide_output
        .bytecode
        .instructions
        .iter()
        .position(|instruction| matches!(instruction, Instruction::EnsureFiniteWide { dst, .. } if *dst == narrow_source))
        .unwrap();
    let Instruction::EnsureFiniteWide { src, .. } =
        &mut wide_output.bytecode.instructions[ensure_index]
    else {
        panic!("the narrow input must have an output finite check");
    };
    *src = nan;
    assert_eq!(
        runtime_error(&wide_output),
        VmRuntimeError::NonFiniteValue {
            instruction: ensure_index,
            sample_index: 0,
        }
    );

    let mut narrowed = valid.clone();
    let huge = inject_wide_constant(&mut narrowed, 1e300);
    let narrow_index = narrowed
        .bytecode
        .instructions
        .iter()
        .position(|instruction| matches!(instruction, Instruction::NarrowToAudio { .. }))
        .unwrap();
    let ensure_sample_index = narrowed
        .bytecode
        .instructions
        .iter()
        .enumerate()
        .skip(narrow_index + 1)
        .find_map(|(index, instruction)| {
            matches!(instruction, Instruction::EnsureFiniteAudio { .. }).then_some(index)
        })
        .unwrap();
    let Instruction::NarrowToAudio { src, .. } = &mut narrowed.bytecode.instructions[narrow_index]
    else {
        panic!("source RBJ must narrow its output");
    };
    *src = huge;
    assert_eq!(
        runtime_error(&narrowed),
        VmRuntimeError::NonFiniteValue {
            instruction: ensure_sample_index,
            sample_index: 0,
        }
    );

    for field_index in 0..4 {
        let mut history = valid.clone();
        let nan = inject_nan(&mut history);
        let (write_index, state) = history
            .bytecode
            .instructions
            .iter()
            .enumerate()
            .find_map(|(index, instruction)| match instruction {
                Instruction::FeedbackGroupWrite { field, state, .. } if *field == field_index => {
                    Some((index, *state))
                }
                _ => None,
            })
            .unwrap();
        let commit_index = history
            .bytecode
            .instructions
            .iter()
            .position(|instruction| matches!(instruction, Instruction::FeedbackGroupCommit { .. }))
            .unwrap();
        let Instruction::FeedbackGroupWrite { value, .. } =
            &mut history.bytecode.instructions[write_index]
        else {
            panic!("history field must have a group write");
        };
        *value = FeedbackOperand::Wide(nan);
        assert_eq!(
            runtime_error(&history),
            VmRuntimeError::NonFiniteState {
                instruction: commit_index,
                state,
                sample_index: 0,
            },
            "history field {field_index}"
        );
    }
}
