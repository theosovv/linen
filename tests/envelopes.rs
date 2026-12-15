mod common;

#[path = "../test-support/reference/envelope.rs"]
mod envelope_reference;
#[path = "../test-support/reference/native.rs"]
mod native_reference;

use std::sync::Arc;

use envelope_reference::{Adsr, EnvelopeErrorKind, Parameter, Parameters};
use linen::vm::VmRuntimeError;
use linen::{
    CompileConfig, Engine, EngineConfig, ErrorCode, ModuleCompileOutcome, OptimizationLevel,
    RenderConfig, RenderError, create_vm, render,
};

const SAMPLE_RATE: u32 = 8192;
const ONE_NOTE: &str = include_str!("../fixtures/valid/stage-08a/one-note.ln");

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
        .expect("the 8A source must compile")
}

fn one_note_gate(frame: usize) -> bool {
    frame % 4096 < 1024
}

fn one_note_parameters() -> Parameters {
    Parameters {
        attack: 0.03125,
        decay: 0.0625,
        sustain: 0.5,
        release: 0.03125,
    }
}

fn expected_one_note_samples(frames: usize) -> Vec<f32> {
    let mut adsr = Adsr::new();
    let mut carrier = native_reference::SawPolyblep::new();
    (0..frames)
        .map(|frame| {
            let envelope = adsr
                .next_sample(one_note_gate(frame), one_note_parameters(), SAMPLE_RATE)
                .unwrap();
            carrier.next_sample(440.0, SAMPLE_RATE).unwrap() * envelope * 0.2
        })
        .collect()
}

fn expected_samples(
    frames: usize,
    gate: impl Fn(usize) -> bool,
    parameters: impl Fn(usize) -> Parameters,
    sample_rate: u32,
) -> Vec<f32> {
    let mut adsr = Adsr::new();
    (0..frames)
        .map(|frame| {
            adsr.next_sample(gate(frame), parameters(frame), sample_rate)
                .expect("the independent ADSR vector must be valid")
        })
        .collect()
}

fn adsr_source(
    gate: &str,
    attack: &str,
    decay: &str,
    sustain: &str,
    release: &str,
    duration: &str,
) -> String {
    format!(
        "use \"stdlib/envelopes.ln\" as envelopes; let gate = {gate}; let out = envelopes.adsr(gate, {attack}, {decay}, {sustain}, {release}); render {duration};"
    )
}

fn assert_matches_reference(
    source: &str,
    frames: usize,
    gate: impl Fn(usize) -> bool,
    parameters: impl Fn(usize) -> Parameters,
    blocks: &[usize],
) {
    let expected = expected_samples(frames, gate, parameters, SAMPLE_RATE);
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        for &block_size in blocks {
            let program = compile_source(source, optimization, block_size);
            let actual = common::vm_values(&program);
            common::assert_bitwise(&actual, &expected);
        }
    }
    let program = compile_source(source, OptimizationLevel::Baseline, 128);
    common::assert_reset_repeats(&program, &expected);
}

fn variable_partition_values(program: &linen::CompiledProgram, partitions: &[usize]) -> Vec<f32> {
    let frames = program.typed.render.render_samples as usize;
    let mut vm = create_vm(program).expect("verified ADSR bytecode must create a VM");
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
            .expect("the variable-partition ADSR render must succeed");
        output.extend_from_slice(&block[..length]);
        frame += length;
        partition += 1;
    }
    output
}

#[test]
fn spec_4_11_reference_one_note_has_explicit_boundaries_and_retrigger() {
    let actual = expected_samples(8192, one_note_gate, |_| one_note_parameters(), SAMPLE_RATE);
    let explicit = [
        (0, 0.0_f32),
        (1, 1.0 / 256.0),
        (255, 255.0 / 256.0),
        (256, 1.0),
        (257, 1.0 - 1.0 / 1024.0),
        (512, 0.75),
        (767, 1.0 - 511.0 / 1024.0),
        (768, 0.5),
        (1023, 0.5),
        (1024, 0.5),
        (1025, 0.5 - 1.0 / 512.0),
        (1279, 1.0 / 512.0),
        (1280, 0.0),
        (4095, 0.0),
        (4096, 0.0),
        (4097, 1.0 / 256.0),
        (4352, 1.0),
    ];
    for (frame, expected) in explicit {
        assert_eq!(actual[frame].to_bits(), expected.to_bits(), "frame {frame}");
    }
    common::assert_bitwise(&actual[..4096], &actual[4096..]);
}

#[test]
fn spec_4_11_reference_fractional_and_integer_durations_avoid_rate_drift() {
    let fractional = expected_samples(
        5,
        |_| true,
        |_| Parameters {
            attack: 0.625,
            decay: 0.0,
            sustain: 1.0,
            release: 0.0,
        },
        4,
    );
    assert_eq!(fractional, vec![0.0, 0.4, 0.8, 1.0, 1.0]);

    let integer = expected_samples(
        12,
        |_| true,
        |_| Parameters {
            attack: 1.0,
            decay: 0.0,
            sustain: 1.0,
            release: 0.0,
        },
        10,
    );
    assert_eq!(integer[9], 0.9);
    assert_eq!(integer[10], 1.0);
    assert_eq!(integer[11], 1.0);
}

#[test]
fn spec_4_11_reference_validates_before_state_and_normalizes_signed_zero() {
    let mut adsr = Adsr::new();
    let valid = one_note_parameters();
    for _ in 0..16 {
        adsr.next_sample(true, valid, SAMPLE_RATE).unwrap();
    }
    let before = (adsr.segment(), adsr.level());
    let error = adsr
        .next_sample(
            true,
            Parameters {
                attack: -1.0,
                ..valid
            },
            SAMPLE_RATE,
        )
        .unwrap_err();
    assert_eq!(error.parameter, Parameter::Attack);
    assert_eq!(error.kind, EnvelopeErrorKind::NegativeDuration);
    assert_eq!((adsr.segment(), adsr.level()), before);

    adsr.reset();
    let output = adsr
        .next_sample(
            true,
            Parameters {
                attack: 0.0,
                decay: 0.0,
                sustain: -0.0,
                release: 0.0,
            },
            SAMPLE_RATE,
        )
        .unwrap();
    assert_eq!(output.to_bits(), 0.0_f32.to_bits());
}

#[test]
fn spec_9_stage8a_one_note_matches_analytic_partitions_reset_and_debug_stripping() {
    let expected = expected_one_note_samples(8192);
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        for block_size in [1, 3, 64, 128, 256] {
            let program = compile_source(ONE_NOTE, optimization, block_size);
            let actual = common::vm_values(&program);
            common::assert_bitwise(&actual, &expected);
            assert_eq!(
                variable_partition_values(&program, &[1, 7, 2, 16, 3]),
                expected,
                "variable partitions with maximum block size {block_size}"
            );
        }
    }

    let program = compile_source(ONE_NOTE, OptimizationLevel::Baseline, 128);
    common::assert_reset_repeats(&program, &expected);
    let mut stripped = program.clone();
    stripped.bytecode.strip_debug_info();
    common::assert_bitwise(&common::vm_values(&stripped), &expected);
}

#[test]
fn spec_4_11_attack_interruption_uses_current_level_and_full_release_time() {
    let source = adsr_source("phase(8) < 0.0625", "0.03125", "0", "1", "0.03125", "0.25s");
    assert_matches_reference(
        &source,
        2048,
        |frame| frame % 1024 < 64,
        |_| Parameters {
            attack: 0.03125,
            decay: 0.0,
            sustain: 1.0,
            release: 0.03125,
        },
        &[1, 3, 128],
    );
    let expected = expected_samples(
        1025,
        |frame| frame % 1024 < 64,
        |_| Parameters {
            attack: 0.03125,
            decay: 0.0,
            sustain: 1.0,
            release: 0.03125,
        },
        SAMPLE_RATE,
    );
    assert_eq!(expected[64], 0.25);
    assert_eq!(expected[319], 1.0 / 1024.0);
    assert_eq!(expected[320], 0.0);
    assert_eq!(expected[1024], 0.0);
}

#[test]
fn spec_4_11_decay_interruption_uses_current_level_and_full_release_time() {
    let source = adsr_source(
        "phase(8) < 0.25",
        "0.015625",
        "0.0625",
        "0.5",
        "0.03125",
        "0.25s",
    );
    let parameters = |_| Parameters {
        attack: 0.015625,
        decay: 0.0625,
        sustain: 0.5,
        release: 0.03125,
    };
    assert_matches_reference(
        &source,
        2048,
        |frame| frame % 1024 < 256,
        parameters,
        &[1, 128],
    );
    let expected = expected_samples(1025, |frame| frame % 1024 < 256, parameters, SAMPLE_RATE);
    assert_eq!(expected[128], 1.0);
    assert_eq!(expected[256], 0.875);
    assert_eq!(expected[512], 0.0);
    assert_eq!(expected[1024], 0.0);
}

#[test]
fn spec_4_11_release_retrigger_is_continuous_and_gets_full_attack_time() {
    let source = adsr_source("phase(8) < 0.75", "0.03125", "0", "1", "0.125", "0.25s");
    let parameters = |_| Parameters {
        attack: 0.03125,
        decay: 0.0,
        sustain: 1.0,
        release: 0.125,
    };
    assert_matches_reference(
        &source,
        2048,
        |frame| frame % 1024 < 768,
        parameters,
        &[3, 128],
    );
    let expected = expected_samples(1281, |frame| frame % 1024 < 768, parameters, SAMPLE_RATE);
    assert_eq!(expected[768], 1.0);
    assert_eq!(expected[1024], 0.75);
    assert_eq!(expected[1025], 0.75 + 0.25 / 256.0);
    assert_eq!(expected[1280], 1.0);
}

#[test]
fn spec_4_11_zero_and_equal_segments_resolve_before_output() {
    let zero = adsr_source("true", "0", "0", "0.25", "0", "0.125s");
    assert_matches_reference(
        &zero,
        1024,
        |_| true,
        |_| Parameters {
            attack: 0.0,
            decay: 0.0,
            sustain: 0.25,
            release: 0.0,
        },
        &[1, 128],
    );

    let equal = adsr_source("true", "0.03125", "0.0625", "1", "0", "0.125s");
    assert_matches_reference(
        &equal,
        1024,
        |_| true,
        |_| Parameters {
            attack: 0.03125,
            decay: 0.0625,
            sustain: 1.0,
            release: 0.0,
        },
        &[128],
    );

    let release = adsr_source("phase(128) < 0.0625", "0", "0", "0.5", "0", "0.03125s");
    let expected = expected_samples(
        256,
        |frame| frame % 64 < 4,
        |_| Parameters {
            attack: 0.0,
            decay: 0.0,
            sustain: 0.5,
            release: 0.0,
        },
        SAMPLE_RATE,
    );
    let program = compile_source(&release, OptimizationLevel::Baseline, 128);
    common::assert_bitwise(&common::vm_values(&program), &expected);
    assert_eq!(expected[3], 0.5);
    assert_eq!(expected[4], 0.0);
    assert_eq!(expected[64], 0.5);
}

#[test]
fn spec_4_11_segment_parameters_are_snapshots_but_validated_every_frame() {
    let source = adsr_source(
        "true",
        "select32(phase(8) < 0.5, 0.09375, 0.03125)",
        "0",
        "1",
        "0",
        "0.125s",
    );
    assert_matches_reference(
        &source,
        1024,
        |_| true,
        |frame| Parameters {
            attack: if frame < 512 { 0.09375 } else { 0.03125 },
            decay: 0.0,
            sustain: 1.0,
            release: 0.0,
        },
        &[1, 128],
    );
    let expected = expected_samples(
        1024,
        |_| true,
        |frame| Parameters {
            attack: if frame < 512 { 0.09375 } else { 0.03125 },
            decay: 0.0,
            sustain: 1.0,
            release: 0.0,
        },
        SAMPLE_RATE,
    );
    assert_eq!(expected[512], 2.0 / 3.0);
    assert_eq!(expected[768], 1.0);
}

#[test]
fn spec_4_11_invalid_parameters_have_exact_origins_frames_and_reset_behavior() {
    let cases = [
        (0, "narrow(0) / narrow(0)", "ensure_finite32(input)"),
        (0, "1 / narrow(0)", "ensure_finite32(input)"),
        (0, "-1", "ensure(value >= 0)"),
        (0, "1e13", "ensure(samples <= constants.MAX_EXACT_POSITION)"),
        (1, "narrow(0) / narrow(0)", "ensure_finite32(input)"),
        (1, "-1", "ensure(value >= 0)"),
        (1, "1e13", "ensure(samples <= constants.MAX_EXACT_POSITION)"),
        (2, "narrow(0) / narrow(0)", "ensure_finite32(sustain)"),
        (2, "-0.1", "ensure(sustain_value >= 0)"),
        (2, "1.1", "ensure(sustain_value <= 1)"),
        (3, "narrow(0) / narrow(0)", "ensure_finite32(input)"),
        (3, "-1", "ensure(value >= 0)"),
        (3, "1e13", "ensure(samples <= constants.MAX_EXACT_POSITION)"),
    ];

    for (parameter, value, needle) in cases {
        let mut arguments = ["0.03125", "0.0625", "0.5", "0.03125"];
        arguments[parameter] = value;
        let source = adsr_source(
            "false",
            arguments[0],
            arguments[1],
            arguments[2],
            arguments[3],
            "0.125s",
        );
        let outcome = compile_outcome(&source, OptimizationLevel::Baseline, 128);
        let program = outcome
            .result
            .as_ref()
            .expect("invalid runtime domain is valid source");
        let error = render(program, &mut Vec::new()).expect_err("the parameter must fail");
        let RenderError::Diagnostic(diagnostic) = error else {
            panic!("the ADSR parameter failure must retain a diagnostic");
        };
        assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput, "{needle}");
        assert_eq!(diagnostic.sample_index(), Some(0), "{needle}");
        let span = diagnostic.primary().span();
        assert_eq!(span.source().index(), 1, "{needle}");
        let file = outcome.sources.get(span.source()).unwrap();
        assert_eq!(file.logical_name(), "stdlib/envelopes.ln");
        let occurrences: Vec<usize> = file
            .text()
            .match_indices(needle)
            .map(|(index, _)| index)
            .collect();
        let start = *occurrences.first().unwrap_or_else(|| {
            panic!(
                "missing {needle} in stdlib/envelopes.ln; primary span is {:?}",
                &file.text()[span.start()..span.end()]
            )
        });
        assert_eq!(
            (span.start(), span.end()),
            (start, start + needle.len()),
            "{needle}"
        );
        assert!(
            diagnostic
                .secondary()
                .iter()
                .any(|label| label.span().source().index() == 0)
        );

        let mut vm = create_vm(program).unwrap();
        assert!(vm.render_into(&mut [0.0]).is_err());
        assert_eq!(vm.render_into(&mut []), Err(VmRuntimeError::Poisoned));
        vm.reset();
        assert!(vm.render_into(&mut [0.0]).is_err());
    }
}

#[test]
fn spec_4_11_unused_snapshot_change_still_fails_at_exact_late_frame() {
    let source = adsr_source(
        "false",
        "select32(phase(8) < 0.5, 0.03125, -1)",
        "0.0625",
        "0.5",
        "0.03125",
        "0.125s",
    );
    let outcome = compile_outcome(&source, OptimizationLevel::Baseline, 128);
    let program = outcome
        .result
        .as_ref()
        .expect("late invalid domain is valid source");
    let error =
        render(program, &mut Vec::new()).expect_err("the unused value must still be checked");
    let RenderError::Diagnostic(diagnostic) = error else {
        panic!("the late ADSR failure must retain a diagnostic");
    };
    assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(512));
    let span = diagnostic.primary().span();
    let file = outcome.sources.get(span.source()).unwrap();
    let needle = "ensure(value >= 0)";
    let start = file.text().find(needle).unwrap();
    assert_eq!(file.logical_name(), "stdlib/envelopes.ln");
    assert_eq!((span.start(), span.end()), (start, start + needle.len()));

    let mut vm = create_vm(program).unwrap();
    let mut prefix = vec![0.0; 512];
    for chunk in prefix.chunks_mut(128) {
        vm.render_into(chunk).unwrap();
    }
    assert!(vm.render_into(&mut [0.0]).is_err());
    assert_eq!(vm.render_into(&mut []), Err(VmRuntimeError::Poisoned));
    vm.reset();
    let mut repeated = vec![0.0; 512];
    for chunk in repeated.chunks_mut(128) {
        vm.render_into(chunk).unwrap();
    }
    assert_eq!(repeated, prefix);
}

#[test]
fn spec_4_8_7_ensure_true_and_false_preserve_types_output_and_diagnostic() {
    let program = compile_source(
        "let validation = ensure(true); let out = 0.25; render 0.125s;",
        OptimizationLevel::Baseline,
        128,
    );
    assert_eq!(common::vm_values(&program), vec![0.25; 1024]);

    let source = "let validation = ensure(false); let out = 0; render 0.125s;";
    let program = compile_source(source, OptimizationLevel::Baseline, 128);
    let error = render(&program, &mut Vec::new()).expect_err("false predicate must fail");
    let RenderError::Diagnostic(diagnostic) = error else {
        panic!("failed ensure must retain a source diagnostic");
    };
    assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(0));
    let needle = "ensure(false)";
    let start = source.find(needle).unwrap();
    let span = diagnostic.primary().span();
    assert_eq!(
        (span.source().index(), span.start(), span.end()),
        (0, start, start + needle.len())
    );

    let mut vm = create_vm(&program).unwrap();
    assert!(vm.render_into(&mut [0.0]).is_err());
    assert_eq!(vm.render_into(&mut []), Err(VmRuntimeError::Poisoned));
    vm.reset();
    assert!(vm.render_into(&mut [0.0]).is_err());
}

#[test]
fn spec_4_8_7_ensure_bool_result_is_not_an_audio_output() {
    let source = "let out = ensure(true); render 0.125s;";
    let outcome = common::check_with_stdlib(source);
    let error = outcome.result.expect_err("Bool output must be rejected");
    let linen::ModuleError::Diagnostic(diagnostic) = error else {
        panic!("Bool output must produce a source diagnostic");
    };
    assert_eq!(diagnostic.code(), ErrorCode::TypeMismatch);
    let span = diagnostic.primary().span();
    let needle = "ensure(true)";
    let start = source.find(needle).unwrap();
    assert_eq!(
        (span.source().index(), span.start(), span.end()),
        (0, start, start + needle.len())
    );
}

#[test]
fn spec_4_11_adsr_calls_have_fresh_state_and_independent_engines() {
    let source = concat!(
        "use \"stdlib/envelopes.ln\" as envelopes; ",
        "let gate = phase(2) < 0.25; ",
        "let shared = envelopes.adsr(gate, 0.03125, 0.0625, 0.5, 0.03125); ",
        "let fresh_a = envelopes.adsr(gate, 0.03125, 0.0625, 0.5, 0.03125); ",
        "let fresh_b = envelopes.adsr(gate, 0.03125, 0.0625, 0.5, 0.03125); ",
        "let out = shared + shared; render 1s;"
    );
    let program = compile_source(source, OptimizationLevel::Baseline, 128);
    assert_eq!(program.bytecode.state_count, 22);
    let expected: Vec<f32> =
        expected_samples(8192, one_note_gate, |_| one_note_parameters(), SAMPLE_RATE)
            .into_iter()
            .map(|sample| sample * 2.0)
            .collect();
    common::assert_bitwise(&common::vm_values(&program), &expected);

    let outcome = common::compile_executable_with_stdlib(ONE_NOTE, render_config(128));
    let executable = Arc::new(
        outcome
            .result
            .expect("the executable ADSR source must compile"),
    );
    let expected = expected_one_note_samples(8192);
    let mut first = executable
        .create_engine(EngineConfig::from(render_config(128)))
        .unwrap();
    let mut second = executable
        .create_engine(EngineConfig::from(render_config(128)))
        .unwrap();
    let first_values = render_engine(&mut first, 8192);
    let second_values = render_engine(&mut second, 8192);
    common::assert_bitwise(&first_values, &expected);
    common::assert_bitwise(&second_values, &expected);
    first.reset();
    common::assert_bitwise(&render_engine(&mut first, 8192), &expected);
}

fn render_engine(engine: &mut Engine<'_>, frames: usize) -> Vec<f32> {
    let mut output = vec![0.0; frames];
    for (index, chunk) in output.chunks_mut(128).enumerate() {
        if index % 3 == 1 && chunk.len() >= 3 {
            let (prefix, suffix) = chunk.split_at_mut(3);
            engine.render_into(prefix).unwrap();
            engine.render_into(suffix).unwrap();
        } else {
            engine.render_into(chunk).unwrap();
        }
    }
    output
}

#[test]
fn spec_9_stage8a_adsr_full_cycles_match_independent_oracle() {
    let source = "use \"stdlib/envelopes.ln\" as envelopes; let out = envelopes.adsr(phase(46.875) < 0.25, 0.001, 0.002, 0.5, 0.001); render 200ms;";
    let outcome = common::compile_with_stdlib_config(
        "main.ln",
        source,
        CompileConfig::default(),
        RenderConfig::default(),
    );
    let program = outcome
        .result
        .expect("the full-cycle ADSR source must compile");
    let actual = common::vm_values(&program);
    let mut adsr = envelope_reference::Adsr::new();
    let expected: Vec<f32> = (0..9_600)
        .map(|frame| {
            adsr.next_sample(
                frame % 1_024 < 256,
                envelope_reference::Parameters {
                    attack: 0.001,
                    decay: 0.002,
                    sustain: 0.5,
                    release: 0.001,
                },
                48_000,
            )
            .unwrap()
        })
        .collect();
    common::assert_bitwise(&actual, &expected);
}

#[test]
fn spec_4_11_duration_boundaries_match_explicit_sample_tables() {
    let cases = [
        ("0", 0.0, vec![1.0, 1.0]),
        ("0.000030517578125", 1.0 / 32768.0, vec![0.0, 1.0, 1.0]),
        ("0.0001220703125", 1.0 / 8192.0, vec![0.0, 1.0, 1.0]),
        ("1.5 / 8192.0", 1.5 / 8192.0, vec![0.0, 2.0 / 3.0, 1.0, 1.0]),
        ("2.5 / 8192.0", 2.5 / 8192.0, vec![0.0, 0.4, 0.8, 1.0, 1.0]),
        (
            "3.0 / 8192.0",
            3.0 / 8192.0,
            vec![0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0, 1.0],
        ),
    ];

    for (source_seconds, numeric_seconds, expected) in cases {
        let reference = expected_samples(
            expected.len(),
            |_| true,
            |_| Parameters {
                attack: numeric_seconds,
                decay: 0.0,
                sustain: 1.0,
                release: 0.0,
            },
            SAMPLE_RATE,
        );
        common::assert_bitwise(&reference, &expected);
        let source = adsr_source("true", source_seconds, "0", "1", "0", "0.125s");
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            let program = compile_source(&source, optimization, 128);
            let actual = common::vm_values(&program);
            common::assert_bitwise(&actual[..expected.len()], &expected);
            assert!(actual[expected.len()..].iter().all(|sample| *sample == 1.0));
        }
    }

    let expected: Vec<f32> = (0..12)
        .map(|position| {
            if position >= 11 {
                1.0
            } else {
                (position as f64 / 10.5) as f32
            }
        })
        .collect();
    let reference = expected_samples(
        expected.len(),
        |_| true,
        |_| Parameters {
            attack: 10.5 / 8192.0,
            decay: 0.0,
            sustain: 1.0,
            release: 0.0,
        },
        SAMPLE_RATE,
    );
    common::assert_bitwise(&reference, &expected);
    let source = adsr_source("true", "10.5 / 8192.0", "0", "1", "0", "0.125s");
    let program = compile_source(&source, OptimizationLevel::Baseline, 128);
    common::assert_bitwise(&common::vm_values(&program)[..expected.len()], &expected);
}

#[test]
fn spec_4_11_nonzero_attack_zero_decay_has_no_separate_peak_sample() {
    let source = adsr_source(
        "phase(128) < 0.0625",
        "3.0 / 8192.0",
        "0",
        "0.5",
        "0",
        "0.03125s",
    );
    let parameters = |_| Parameters {
        attack: 3.0 / 8192.0,
        decay: 0.0,
        sustain: 0.5,
        release: 0.0,
    };
    assert_matches_reference(&source, 256, |frame| frame % 64 < 4, parameters, &[1, 128]);
    let expected = expected_samples(64, |frame| frame % 64 < 4, parameters, SAMPLE_RATE);
    assert_eq!(
        &expected[..7],
        &[0.0, 1.0 / 3.0, 2.0 / 3.0, 0.5, 0.0, 0.0, 0.0]
    );
    assert!(expected[7..].iter().all(|sample| *sample == 0.0));
    assert_eq!(expected[3], 0.5);
    assert!(expected[..3].iter().all(|sample| *sample < 1.0));
}

#[test]
fn spec_4_11_sustain_is_latched_at_decay_entry() {
    let source = adsr_source(
        "phase(8) < 0.75",
        "3.0 / 8192.0",
        "3.0 / 8192.0",
        "select32(phase(8) < 0.5, 0.5, 0.25)",
        "0",
        "0.125s",
    );
    assert_matches_reference(
        &source,
        1024,
        |frame| frame % 1024 < 768,
        |frame| Parameters {
            attack: 3.0 / 8192.0,
            decay: 3.0 / 8192.0,
            sustain: if frame % 1024 < 512 { 0.5 } else { 0.25 },
            release: 0.0,
        },
        &[1, 128],
    );
    let expected = expected_samples(
        769,
        |frame| frame % 1024 < 768,
        |frame| Parameters {
            attack: 3.0 / 8192.0,
            decay: 3.0 / 8192.0,
            sustain: if frame % 1024 < 512 { 0.5 } else { 0.25 },
            release: 0.0,
        },
        SAMPLE_RATE,
    );
    assert_eq!(
        &expected[..6],
        &[0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0, 5.0 / 6.0, 2.0 / 3.0]
    );
    assert_eq!(expected[6], 0.5);
    assert_eq!(expected[511], 0.5);
    assert_eq!(expected[512], 0.5);
    assert_eq!(expected[768], 0.0);
}

#[test]
fn spec_4_11_decay_and_release_durations_are_snapshots() {
    let changing = "select32(phase(8) < 0.75, 0.125, 0.03125)";
    let source = adsr_source("phase(4) < 0.25", "0", changing, "0.5", changing, "0.25s");
    assert_matches_reference(
        &source,
        2048,
        |frame| frame % 2048 < 512,
        |frame| Parameters {
            attack: 0.0,
            decay: if frame % 1024 < 768 { 0.125 } else { 0.03125 },
            sustain: 0.5,
            release: if frame % 1024 < 768 { 0.125 } else { 0.03125 },
        },
        &[1, 128],
    );
    let expected = expected_samples(
        1537,
        |frame| frame % 2048 < 512,
        |frame| Parameters {
            attack: 0.0,
            decay: if frame % 1024 < 768 { 0.125 } else { 0.03125 },
            sustain: 0.5,
            release: if frame % 1024 < 768 { 0.125 } else { 0.03125 },
        },
        SAMPLE_RATE,
    );
    assert_eq!(expected[0], 1.0);
    assert_eq!(expected[512], 0.75);
    assert_eq!(expected[1024], 0.375);
    assert_eq!(expected[1536], 0.0);
}
