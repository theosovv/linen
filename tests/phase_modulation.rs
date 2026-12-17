mod common;

#[allow(dead_code)]
#[path = "../test-support/reference/envelope.rs"]
mod envelope_reference;
#[path = "../test-support/reference/native.rs"]
mod native_reference;
#[path = "../test-support/reference/pm.rs"]
mod pm_reference;

use std::sync::Arc;

use linen::bytecode::Instruction;
use linen::kernel::{
    FrameKernel, FrameKernelIr, KernelCreateError, KernelMemoryRequirements, resources,
};
use linen::vm::{VmConfig, VmRuntimeError};
use linen::{
    CompileConfig, Engine, EngineConfig, ErrorCode, ModuleCompileOutcome, ModuleError,
    OptimizationLevel, RealtimeCallback, RenderConfig, RenderError, create_vm, render,
};
use pm_reference::{PmPair, PmParameter, PmSine};

const SAMPLE_RATE: u32 = 8192;
const STATIONARY_PAIR: &str = include_str!("../fixtures/valid/stage-08b/stationary-pair.ln");
const MODULATOR_ENVELOPE: &str = include_str!("../fixtures/valid/stage-08b/modulator-envelope.ln");
const OPERATOR_FEEDBACK: &str = include_str!("../fixtures/valid/stage-08b/operator-feedback.ln");

fn render_config(block_size: usize) -> RenderConfig {
    RenderConfig {
        sample_rate: SAMPLE_RATE,
        block_size,
        ..RenderConfig::default()
    }
}

fn compile_outcome(
    source: &str,
    optimization: OptimizationLevel,
    block_size: usize,
) -> ModuleCompileOutcome {
    common::compile_with_stdlib_config(
        "main.ln",
        source,
        CompileConfig {
            optimization,
            ..CompileConfig::default()
        },
        render_config(block_size),
    )
}

fn compile_source(
    source: &str,
    optimization: OptimizationLevel,
    block_size: usize,
) -> linen::CompiledProgram {
    compile_outcome(source, optimization, block_size)
        .result
        .expect("the 8B source must compile")
}

fn expected_stationary(frames: usize) -> Vec<f32> {
    let mut pair = PmPair::new();
    (0..frames)
        .map(|_| pair.next_sample(512.0, 1024.0, 1.5, SAMPLE_RATE))
        .collect()
}

fn expected_envelope(frames: usize) -> Vec<f32> {
    let mut adsr = envelope_reference::Adsr::new();
    let mut modulator = native_reference::Sine::new();
    let mut carrier = PmSine::new();
    (0..frames)
        .map(|frame| {
            let index = adsr
                .next_sample(
                    frame % 4096 < 1024,
                    envelope_reference::Parameters {
                        attack: 0.03125,
                        decay: 0.0625,
                        sustain: 0.5,
                        release: 0.03125,
                    },
                    SAMPLE_RATE,
                )
                .unwrap()
                * 2.0;
            let modulation = modulator.next_sample(1024.0, SAMPLE_RATE).unwrap();
            carrier
                .next_sample(512.0, index, modulation, SAMPLE_RATE)
                .unwrap()
        })
        .collect()
}

fn expected_feedback(frames: usize) -> Vec<f32> {
    let mut modulator = native_reference::Sine::new();
    let mut carrier = PmSine::new();
    let mut previous = 0.0;
    (0..frames)
        .map(|_| {
            let modulation = modulator.next_sample(1024.0, SAMPLE_RATE).unwrap() + previous * 0.25;
            let output = carrier
                .next_sample(512.0, 1.5, modulation, SAMPLE_RATE)
                .unwrap();
            previous = output;
            output
        })
        .collect()
}

fn variable_partition_values(program: &linen::CompiledProgram, partitions: &[usize]) -> Vec<f32> {
    let frames = program.typed.render.render_samples as usize;
    let mut vm = create_vm(program).expect("verified PM bytecode must create a VM");
    let mut block = vec![0.0; program.config.block_size];
    let mut output = Vec::with_capacity(frames);
    let mut frame = 0;
    let mut partition = 0;

    vm.render_into(&mut []).expect("an empty block is a no-op");
    while frame < frames {
        let length = partitions[partition % partitions.len()]
            .min(program.config.block_size)
            .min(frames - frame);
        vm.render_into(&mut block[..length])
            .expect("the variable-partition PM render must succeed");
        output.extend_from_slice(&block[..length]);
        frame += length;
        partition += 1;
    }
    output
}

fn render_engine(engine: &mut Engine<'_>, frames: usize) -> Vec<f32> {
    let mut output = vec![0.0; frames];
    for chunk in output.chunks_mut(128) {
        engine.render_into(chunk).unwrap();
    }
    output
}

#[test]
fn spec_4_10_reference_stationary_pair_matches_direct_formula_and_reset() {
    let mut pair = PmPair::new();
    let mut recurrent = Vec::new();
    for frame in 0..1024 {
        let actual = pair.next_sample(512.0, 1024.0, 1.5, SAMPLE_RATE);
        let expected = pm_reference::stationary_sample(frame, 512.0, 1024.0, 1.5, SAMPLE_RATE);
        assert_eq!(actual.to_bits(), expected.to_bits(), "frame {frame}");
        recurrent.push(actual);
    }
    assert_eq!(recurrent[0].to_bits(), 0.0_f32.to_bits());
    assert_eq!(recurrent[4].to_bits(), 1.0_f32.to_bits());
    assert_eq!(recurrent[12].to_bits(), (-1.0_f32).to_bits());
    assert_eq!(recurrent[16].to_bits(), 0.0_f32.to_bits());
    assert_eq!(pair.carrier_phase(), 0.0);
    assert_eq!(pair.modulator_phase(), 0.0);

    pair.reset();
    for expected in recurrent.into_iter().take(32) {
        assert_eq!(
            pair.next_sample(512.0, 1024.0, 1.5, SAMPLE_RATE).to_bits(),
            expected.to_bits()
        );
    }
}

#[test]
fn spec_4_10_reference_validates_in_signature_order_without_phase_update() {
    let mut pm = PmSine::new();
    pm.next_sample(512.0, 1.5, 0.25, SAMPLE_RATE).unwrap();
    let before = pm.phase();
    let invalid = [
        (f32::NAN, 0.0, 0.0, PmParameter::Frequency),
        (f32::INFINITY, 0.0, 0.0, PmParameter::Frequency),
        (0.0, f32::NAN, 0.0, PmParameter::Index),
        (0.0, f32::NEG_INFINITY, 0.0, PmParameter::Index),
        (0.0, 0.0, f32::NAN, PmParameter::Modulation),
        (0.0, 0.0, f32::INFINITY, PmParameter::Modulation),
    ];
    for (frequency, index, modulation, parameter) in invalid {
        let error = pm
            .next_sample(frequency, index, modulation, SAMPLE_RATE)
            .unwrap_err();
        assert_eq!(error.parameter, parameter);
        assert_eq!(pm.phase().to_bits(), before.to_bits());
    }

    let error = pm
        .next_sample(f32::NAN, f32::NAN, f32::NAN, SAMPLE_RATE)
        .unwrap_err();
    assert_eq!(error.parameter, PmParameter::Frequency);
    let error = pm
        .next_sample(512.0, f32::NAN, f32::NAN, SAMPLE_RATE)
        .unwrap_err();
    assert_eq!(error.parameter, PmParameter::Index);
    assert_eq!(pm.phase().to_bits(), before.to_bits());

    pm.reset();
    for (frequency, index, modulation) in [
        (-512.0, -1.5, -0.5),
        (0.0, f32::MAX, f32::MAX),
        (16_384.0, f32::MIN, f32::MAX),
    ] {
        let output = pm
            .next_sample(frequency, index, modulation, SAMPLE_RATE)
            .unwrap();
        assert!(output.is_finite());
        assert!((0.0..1.0).contains(&pm.phase()));
    }
    pm.reset();
    assert_eq!(pm.phase().to_bits(), 0.0_f64.to_bits());
}

#[test]
fn spec_4_10_reference_envelope_and_feedback_have_independent_recurrences() {
    let envelope = expected_envelope(8192);
    assert!(envelope.iter().all(|sample| sample.is_finite()));
    assert_ne!(envelope[1].to_bits(), envelope[1025].to_bits());

    let feedback = expected_feedback(32);
    assert_eq!(feedback[0].to_bits(), 0.0_f32.to_bits());
    let first_modulation = ((2.0 * std::f64::consts::PI) * 0.125).sin() as f32;
    let first = ((2.0 * std::f64::consts::PI) * (1.0 / 16.0) + 1.5 * f64::from(first_modulation))
        .sin() as f32;
    assert_eq!(feedback[1].to_bits(), first.to_bits());
    let second_modulation = 1.0_f32 + first * 0.25;
    let second =
        ((2.0 * std::f64::consts::PI) * 0.125 + 1.5 * f64::from(second_modulation)).sin() as f32;
    assert_eq!(feedback[2].to_bits(), second.to_bits());

    let repeated = expected_feedback(32);
    common::assert_bitwise(&feedback, &repeated);
}

#[test]
fn spec_4_10_unqualified_pm_sine_remains_unknown_function() {
    let source = "let out = pm_sine(512, 1, 0.25); render 0.03125s;";
    let outcome = common::check_with_stdlib(source);
    let ModuleError::Diagnostic(diagnostic) = outcome.result.expect_err("unqualified PM must fail")
    else {
        panic!("unqualified PM must produce a source diagnostic");
    };
    assert_eq!(diagnostic.code(), ErrorCode::UnknownFunction);
    let start = source.find("pm_sine").unwrap();
    let span = diagnostic.primary().span();
    assert_eq!(span.source().index(), 0);
    assert_eq!((span.start(), span.end()), (start, start + "pm_sine".len()));
}

#[test]
fn spec_4_10_pm_sine_rejects_invalid_types_and_arity_with_exact_spans() {
    for (source, code, needle) in [
        (
            "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.pm_sine(512, 1); render 0.03125s;",
            ErrorCode::InvalidArity,
            "oscillators.pm_sine",
        ),
        (
            "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.pm_sine(512, 1, true); render 0.03125s;",
            ErrorCode::TypeMismatch,
            "true",
        ),
    ] {
        let outcome = common::check_with_stdlib(source);
        let ModuleError::Diagnostic(diagnostic) =
            outcome.result.expect_err("invalid PM call must fail")
        else {
            panic!("invalid PM call must produce a source diagnostic");
        };
        assert_eq!(diagnostic.code(), code);
        let start = source.find(needle).unwrap();
        let span = diagnostic.primary().span();
        assert_eq!(span.source().index(), 0);
        assert_eq!((span.start(), span.end()), (start, start + needle.len()));
    }
}

#[test]
fn spec_4_10_pm_sine_matches_reference_across_finite_domain() {
    let maximum = "340282346638528859811704183484516925440";
    let cases = [
        ("0", "0", "0.25", 0.0, 0.0, 0.25),
        ("512", "1.5", "0.25", 512.0, 1.5, 0.25),
        ("-512", "-1.5", "-0.5", -512.0, -1.5, -0.5),
        ("8192", maximum, maximum, 8192.0, f32::MAX, f32::MAX),
        ("16384", "-1.5", maximum, 16_384.0, -1.5, f32::MAX),
    ];
    for (frequency, index, modulation, numeric_frequency, numeric_index, numeric_modulation) in
        cases
    {
        let source = format!(
            "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.pm_sine({frequency}, {index}, {modulation}); render 0.03125s;"
        );
        let program = compile_source(&source, OptimizationLevel::Baseline, 128);
        let actual = common::vm_values(&program);
        let mut pm = PmSine::new();
        let expected: Vec<f32> = (0..256)
            .map(|_| {
                pm.next_sample(
                    numeric_frequency,
                    numeric_index,
                    numeric_modulation,
                    SAMPLE_RATE,
                )
                .unwrap()
            })
            .collect();
        common::assert_bitwise(&actual, &expected);
    }

    let pm_program = compile_source(
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.pm_sine(512, 0, oscillators.sine(1024)); render 0.03125s;",
        OptimizationLevel::Baseline,
        128,
    );
    let sine_program = compile_source(
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(512); render 0.03125s;",
        OptimizationLevel::Baseline,
        128,
    );
    common::assert_bitwise(
        &common::vm_values(&pm_program),
        &common::vm_values(&sine_program),
    );
}

#[test]
fn spec_9_stage8b_stationary_pair_matches_analytic_partitions_reset_and_debug() {
    let expected = expected_stationary(1024);
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        for block_size in [1, 3, 64, 128, 256] {
            let program = compile_source(STATIONARY_PAIR, optimization, block_size);
            let actual = common::vm_values(&program);
            common::assert_bitwise(&actual, &expected);
            assert_eq!(
                variable_partition_values(&program, &[1, 7, 2, 16, 3]),
                expected,
                "variable partitions with maximum block size {block_size}"
            );
        }
    }

    let program = compile_source(STATIONARY_PAIR, OptimizationLevel::Baseline, 128);
    common::assert_reset_repeats(&program, &expected);
    let mut stripped = program.clone();
    stripped.bytecode.strip_debug_info();
    common::assert_bitwise(&common::vm_values(&stripped), &expected);
}

#[test]
fn spec_9_stage8b_modulator_envelope_matches_independent_oracle() {
    let expected = expected_envelope(8192);
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        for block_size in [1, 3, 128] {
            let program = compile_source(MODULATOR_ENVELOPE, optimization, block_size);
            common::assert_bitwise(&common::vm_values(&program), &expected);
            assert_eq!(
                variable_partition_values(&program, &[3, 1, 16, 2, 7]),
                expected
            );
        }
    }
    let program = compile_source(MODULATOR_ENVELOPE, OptimizationLevel::Baseline, 128);
    common::assert_reset_repeats(&program, &expected);
}

#[test]
fn spec_4_10_operator_feedback_uses_one_sample_delayed_previous_output() {
    let expected = expected_feedback(1024);
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        for block_size in [1, 3, 64, 128] {
            let program = compile_source(OPERATOR_FEEDBACK, optimization, block_size);
            common::assert_bitwise(&common::vm_values(&program), &expected);
            assert_eq!(
                variable_partition_values(&program, &[1, 7, 2, 16, 3]),
                expected
            );
        }
    }
    let program = compile_source(OPERATOR_FEEDBACK, OptimizationLevel::Baseline, 128);
    common::assert_reset_repeats(&program, &expected);
}

fn assert_nonfinite_call(call: &str, needle: &str) {
    let source = format!(
        "use \"stdlib/oscillators.ln\" as oscillators; let invalid = narrow(0) / narrow(0); let out = {call}; render 0.125s;"
    );
    let outcome = compile_outcome(&source, OptimizationLevel::Baseline, 128);
    let program = outcome
        .result
        .as_ref()
        .expect("nonfinite PM input is valid source");
    let error = render(program, &mut Vec::new()).expect_err("nonfinite PM input must fail");
    let RenderError::Diagnostic(diagnostic) = error else {
        panic!("nonfinite PM input must retain a source diagnostic");
    };
    assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(0));
    let primary = diagnostic.primary().span();
    assert_eq!(primary.source().index(), 1);
    assert_eq!(
        outcome
            .sources
            .get(primary.source())
            .unwrap()
            .logical_name(),
        "stdlib/oscillators.ln"
    );
    let module = include_str!("../stdlib/oscillators.ln");
    let start = module.find(needle).unwrap();
    assert_eq!(
        (primary.start(), primary.end()),
        (start, start + needle.len())
    );
    let call_start = source.find(call).unwrap();
    assert!(diagnostic.secondary().iter().any(|label| {
        let span = label.span();
        span.source().index() == 0
            && span.start() == call_start
            && span.end() == call_start + call.len()
    }));
}

#[test]
fn spec_6_2_pm_nonfinite_inputs_have_exact_origins_and_signature_priority() {
    assert_nonfinite_call(
        "oscillators.pm_sine(invalid, 1, 0.25)",
        "ensure_finite32(frequency)",
    );
    assert_nonfinite_call(
        "oscillators.pm_sine(512, invalid, 0.25)",
        "ensure_finite32(index)",
    );
    assert_nonfinite_call(
        "oscillators.pm_sine(512, 1, invalid)",
        "ensure_finite32(modulation)",
    );
    assert_nonfinite_call(
        "oscillators.pm_sine(invalid, invalid, invalid)",
        "ensure_finite32(frequency)",
    );
    assert_nonfinite_call(
        "oscillators.pm_sine(512, invalid, invalid)",
        "ensure_finite32(index)",
    );
}

#[test]
fn spec_4_10_late_nonfinite_index_preserves_prefix_poison_and_reset() {
    let source = "use \"stdlib/oscillators.ln\" as oscillators; let index = 1 / (narrow(phase(1)) - 0.5); let out = oscillators.pm_sine(512, index, 0.25); render 1s;";
    let outcome = compile_outcome(source, OptimizationLevel::Baseline, 128);
    let program = outcome
        .result
        .as_ref()
        .expect("late nonfinite index is valid source");
    let error = render(program, &mut Vec::new()).expect_err("frame 4096 must fail");
    let RenderError::Diagnostic(diagnostic) = error else {
        panic!("late PM failure must retain a source diagnostic");
    };
    assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(4096));
    let primary = diagnostic.primary().span();
    assert_eq!(primary.source().index(), 1);
    let module = include_str!("../stdlib/oscillators.ln");
    let needle = "ensure_finite32(index)";
    let start = module.find(needle).unwrap();
    assert_eq!(
        (primary.start(), primary.end()),
        (start, start + needle.len())
    );

    let mut vm = create_vm(program).unwrap();
    let mut prefix = vec![0.0; 4096];
    for chunk in prefix.chunks_mut(128) {
        vm.render_into(chunk).unwrap();
    }
    assert!(vm.render_into(&mut [0.0]).is_err());
    assert_eq!(vm.render_into(&mut []), Err(VmRuntimeError::Poisoned));
    vm.reset();
    let mut repeated = vec![0.0; 4096];
    for chunk in repeated.chunks_mut(128) {
        vm.render_into(chunk).unwrap();
    }
    common::assert_bitwise(&repeated, &prefix);
}

#[test]
fn spec_4_10_all_finite_checks_precede_phase_and_resources_are_checked() {
    let source = "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.pm_sine(512, 1.5, 0.25); render 0.03125s;";
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let program = compile_source(source, optimization, 128);
        assert_eq!(program.bytecode.state_count, 1);
        let phase = program
            .bytecode
            .instructions
            .iter()
            .position(|instruction| matches!(instruction, Instruction::Phase { .. }))
            .expect("pm_sine must contain one phase");
        let checks: Vec<usize> = program
            .bytecode
            .instructions
            .iter()
            .enumerate()
            .filter_map(|(index, instruction)| {
                matches!(instruction, Instruction::EnsureFiniteAudio { .. }).then_some(index)
            })
            .collect();
        assert_eq!(checks.len(), 3, "{optimization:?}");
        assert!(
            checks.iter().all(|index| *index < phase),
            "{optimization:?}"
        );

        let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
        assert_eq!(ir.states.len(), 1);
        assert_eq!(resources(&ir).unwrap().state_slots, 1);
        let config = VmConfig {
            sample_rate: SAMPLE_RATE,
            block_size: 128,
            ..VmConfig::default()
        };
        let required = KernelMemoryRequirements::for_ir(&ir, config).unwrap();
        FrameKernel::new(
            &ir,
            VmConfig {
                max_vm_memory_bytes: required.working_bytes,
                max_delay_buffer_bytes: required.delay_bytes,
                ..config
            },
        )
        .expect("the exact PM resource budget must succeed");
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
    }
}

#[test]
fn spec_4_10_pm_calls_have_fresh_shared_and_engine_independent_state() {
    let shared_source = "use \"stdlib/oscillators.ln\" as oscillators; let shared = oscillators.pm_sine(512, 1.5, 0.25); let out = shared + shared; render 0.03125s;";
    let fresh_source = "use \"stdlib/oscillators.ln\" as oscillators; let fresh_a = oscillators.pm_sine(512, 1.5, 0.25); let fresh_b = oscillators.pm_sine(512, 1.5, 0.25); let out = fresh_a + fresh_b; render 0.03125s;";
    let shared = compile_source(shared_source, OptimizationLevel::Baseline, 128);
    let fresh = compile_source(fresh_source, OptimizationLevel::Baseline, 128);
    assert_eq!(shared.bytecode.state_count, 1);
    assert_eq!(fresh.bytecode.state_count, 2);
    common::assert_bitwise(&common::vm_values(&shared), &common::vm_values(&fresh));

    let outcome = common::compile_executable_with_stdlib(STATIONARY_PAIR, render_config(128));
    let executable = Arc::new(
        outcome
            .result
            .expect("the executable PM source must compile"),
    );
    let expected = expected_stationary(1024);
    let mut first = executable
        .create_engine(EngineConfig::from(render_config(128)))
        .unwrap();
    let mut second = executable
        .create_engine(EngineConfig::from(render_config(128)))
        .unwrap();
    common::assert_bitwise(&render_engine(&mut first, 1024), &expected);
    common::assert_bitwise(&render_engine(&mut second, 1024), &expected);
    first.reset();
    common::assert_bitwise(&render_engine(&mut first, 1024), &expected);
}

#[test]
fn spec_7_12_pm_offline_engine_and_fake_realtime_match_independent_samples() {
    let outcome = common::compile_executable_with_stdlib(STATIONARY_PAIR, render_config(256));
    let program = Arc::new(outcome.result.expect("the realtime PM source must compile"));
    let partitions = [0, 1, 7, 2, 128, 3, 0, 256, 65];
    let frames: usize = partitions.iter().sum();
    let expected = expected_stationary(frames);

    let mut engine = program
        .create_engine(EngineConfig::from(render_config(256)))
        .unwrap();
    let mut offline = vec![0.0; frames];
    for chunk in offline.chunks_mut(256) {
        engine.render_into(chunk).unwrap();
    }
    common::assert_bitwise(&offline, &expected);

    let (mut callback, monitor) =
        RealtimeCallback::new(&program, EngineConfig::from(render_config(256))).unwrap();
    let mut actual = Vec::new();
    for frames in partitions {
        let mut block = vec![0.0; frames];
        callback.render_output(&mut block);
        assert_eq!(monitor.callback_error(), None);
        actual.extend_from_slice(&block);
    }
    common::assert_bitwise(&actual, &expected);
}
