mod common;
#[path = "../test-support/reference/mod.rs"]
mod reference;

use reference::native::{
    BiquadLowpass, Noise, OnePoleLowpass, Oscillator, OscillatorKind, SawPolyblep, Sine, pan,
};

use linen::bytecode::{
    AudioRegister, BytecodeVerifyError, GroupOperand, Instruction, PredicateRegister, WideRegister,
};
use linen::ir::NodeOp;
use linen::module::ModuleSourceSet;
use linen::syntax::{ExprKind, TokenKind, lex, parse};
use linen::{
    CompileConfig, ErrorCode, OptimizationLevel, RenderConfig, RenderError, SourceMap, compile,
    compile_modules, create_vm, render,
};

fn program(source: &str) -> linen::CompiledProgram {
    compile(source, RenderConfig::default())
        .expect("the default render config is valid")
        .result
        .expect("the stage-7G source must compile")
}

fn compile_with_stdlib(entry: &str, oscillators: bool) -> linen::CompiledProgram {
    compile_with_options(entry, oscillators, OptimizationLevel::Baseline, 128)
}

fn compile_with_options(
    entry: &str,
    oscillators: bool,
    optimization: OptimizationLevel,
    block_size: usize,
) -> linen::CompiledProgram {
    let mut sources = ModuleSourceSet::new("main.ln", entry).unwrap();
    sources
        .add_module(
            "stdlib/constants.ln",
            include_str!("../stdlib/constants.ln"),
        )
        .unwrap();
    sources
        .add_module("stdlib/mixing.ln", include_str!("../stdlib/mixing.ln"))
        .unwrap();
    if oscillators {
        sources
            .add_module(
                "stdlib/oscillators.ln",
                include_str!("../stdlib/oscillators.ln"),
            )
            .unwrap();
    }
    sources
        .add_module("stdlib/filters.ln", include_str!("../stdlib/filters.ln"))
        .unwrap();
    sources
        .add_module("stdlib/random.ln", include_str!("../stdlib/random.ln"))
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
    .unwrap()
    .result
    .expect("the stage-7G module graph must compile")
}

fn analytic_sine(frequency: f64, frame: usize) -> f32 {
    let phase = (frequency * frame as f64 / 48_000.0).rem_euclid(1.0);
    ((2.0 * std::f64::consts::PI) * phase).sin() as f32
}

fn runtime_diagnostic(program: &linen::CompiledProgram) -> linen::Diagnostic {
    let error = render(program, &mut Vec::new()).expect_err("the runtime source must fail");
    let RenderError::Diagnostic(diagnostic) = error else {
        panic!("runtime failure must preserve a source diagnostic");
    };
    diagnostic
}

fn lazy_instruction(program: &linen::CompiledProgram) -> (usize, &Instruction) {
    program
        .bytecode
        .instructions
        .iter()
        .enumerate()
        .find(|(_, instruction)| matches!(instruction, Instruction::LazySelect { .. }))
        .expect("the lazy source must contain a top-level lazy select")
}

fn lazy_instruction_mut(program: &mut linen::CompiledProgram) -> (usize, &mut Instruction) {
    program
        .bytecode
        .instructions
        .iter_mut()
        .enumerate()
        .find(|(_, instruction)| matches!(instruction, Instruction::LazySelect { .. }))
        .expect("the lazy source must contain a top-level lazy select")
}

fn assert_eager_fallback(source: &str) {
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let program = compile_with_options(source, false, optimization, 128);
        assert!(
            !program
                .ir
                .nodes
                .iter()
                .any(|node| matches!(node.op, NodeOp::LazySelect { .. })),
            "non-pure branch must not remain lazy in {optimization:?}: {source}"
        );
        assert!(
            program
                .ir
                .nodes
                .iter()
                .any(|node| matches!(node.op, NodeOp::Select { .. })),
            "non-pure branch must use eager select in {optimization:?}: {source}"
        );
    }
}

#[test]
fn spec_4_8_7_hex_and_bool_literals_have_exact_tokens_and_ast() {
    let mut sources = SourceMap::new();
    let id = sources.add_source("literal.ln", "0xFFFFFFFFFFFFFFFF");
    let tokens = lex("0xFFFFFFFFFFFFFFFF", id).unwrap();
    assert!(matches!(
        tokens.first().map(|token| &token.kind),
        Some(TokenKind::U64Literal(u64::MAX))
    ));

    let program = parse("let out = true; render 1ms;", id).unwrap();
    assert!(matches!(
        program.bindings()[0].value.kind,
        ExprKind::Bool(true)
    ));
}

#[test]
fn spec_4_8_7_phase_and_wide_sine_match_independent_recurrence() {
    let actual = common::vm_values(&program(
        "let angle = phase(480) * 6.283185307179586; let out = narrow(sin64(angle)); render 1ms;",
    ));
    for (frame, actual) in actual.into_iter().enumerate() {
        assert_eq!(actual, analytic_sine(480.0, frame), "frame {frame}");
    }
}

#[test]
fn spec_4_8_7_comparison_and_select_match_naive_square() {
    let actual = common::vm_values(&program(
        "let p = phase(480); let out = narrow(select64(p < 0.5, 1, -1)); render 1ms;",
    ));
    for (frame, actual) in actual.into_iter().enumerate() {
        let phase = (480.0 * frame as f64 / 48_000.0).rem_euclid(1.0);
        let expected = if phase < 0.5 { 1.0 } else { -1.0 };
        assert_eq!(actual, expected, "frame {frame}");
    }
}

#[test]
fn spec_4_8_7_wide_feedback_has_fresh_one_frame_state_and_reset() {
    let program =
        program("let out = narrow(feedback(previous: Sig64, 0) { previous + 1 }); render 1ms;");
    let expected: Vec<f32> = (1..=48).map(|value| value as f32).collect();
    assert_eq!(common::vm_values(&program), expected);
    common::assert_reset_repeats(&program, &expected);
}

#[test]
fn spec_4_8_7_u64_feedback_and_shifts_use_wrapping_recurrence() {
    let source = concat!(
        "let state = feedback(previous: U64, 0x0) { previous + 0x9E3779B97F4A7C15 }; ",
        "let out = narrow_u64(state >> 0x28); render 1ms;"
    );
    let program = program(source);
    let actual = common::vm_values(&program);
    let mut state = 0_u64;
    for actual in actual {
        state = state.wrapping_add(0x9E3779B97F4A7C15);
        assert_eq!(actual, (state >> 40) as f32);
    }
}

#[test]
fn spec_5_14_source_oscillators_match_native_at_frequency_boundaries() {
    for (name, kind) in [
        ("phasor", OscillatorKind::Phasor),
        ("sine", OscillatorKind::Sine),
        ("saw", OscillatorKind::Saw),
        ("square", OscillatorKind::Square),
        ("triangle", OscillatorKind::Triangle),
    ] {
        for frequency in [0, 480, 24_000, 48_000, -480] {
            let entry = format!(
                "use \"stdlib/oscillators.ln\" as source; let out = source.{name}({frequency}); render 1ms;"
            );
            let source_values = common::vm_values(&compile_with_stdlib(&entry, true));
            let mut native = Oscillator::new(kind);
            for (frame, actual) in source_values.into_iter().enumerate() {
                let expected = native.next_sample(frequency as f64, 48_000).unwrap();
                assert_eq!(
                    actual.to_bits(),
                    expected.to_bits(),
                    "{name} at {frequency} Hz, frame {frame}"
                );
            }
        }
    }
}

#[test]
fn spec_5_14_source_polyblep_matches_native_at_correction_boundaries() {
    for (name, kind) in [
        ("saw_polyblep", OscillatorKind::SawPolyblep),
        ("square_polyblep", OscillatorKind::SquarePolyblep),
    ] {
        for frequency in [0, 480, 24_000, 24_001, 48_000, -480] {
            let entry = format!(
                "use \"stdlib/oscillators.ln\" as source; let out = source.{name}({frequency}); render 1ms;"
            );
            let source_values = common::vm_values(&compile_with_stdlib(&entry, true));
            let mut native = Oscillator::new(kind);
            for (frame, actual) in source_values.into_iter().enumerate() {
                let expected = native.next_sample(frequency as f64, 48_000).unwrap();
                assert_eq!(
                    actual.to_bits(),
                    expected.to_bits(),
                    "{name} at {frequency} Hz, frame {frame}"
                );
            }
        }
    }
}

#[test]
fn spec_5_14_source_pan_matches_native_and_independent_center() {
    for position in ["-2", "-1", "-0.5", "0", "1", "2"] {
        let entry = format!(
            "use \"stdlib/mixing.ln\" as source; let out = source.pan(0.5, {position}); render 1ms;"
        );
        let source_values = common::vm_values(&compile_with_stdlib(&entry, false));
        let expected = pan(0.5, position.parse::<f32>().unwrap()).unwrap();
        for frame in source_values.as_chunks::<2>().0 {
            assert_eq!(
                frame[0].to_bits(),
                expected[0].to_bits(),
                "pan at {position}"
            );
            assert_eq!(
                frame[1].to_bits(),
                expected[1].to_bits(),
                "pan at {position}"
            );
        }
    }

    let center = compile_with_stdlib(
        "use \"stdlib/mixing.ln\" as source; let out = source.pan(0.5, 0); render 1ms;",
        false,
    );
    let values = common::vm_values(&center);
    let angle = std::f32::consts::PI / 4.0;
    let expected = 0.5_f32 * angle.cos();
    assert!(values.as_chunks::<2>().0.iter().all(|frame| {
        frame[0].to_bits() == expected.to_bits() && frame[1].to_bits() == expected.to_bits()
    }));
}

#[test]
fn spec_5_14_source_one_pole_matches_native_impulse_and_endpoints() {
    for cutoff in [-1, 0, 480, 24_000, 48_000] {
        let entry = format!(
            "use \"stdlib/filters.ln\" as source; let out = source.one_pole_lowpass(0.5, {cutoff}); render 1ms;"
        );
        let source_values = common::vm_values(&compile_with_stdlib(&entry, false));
        let mut native = OnePoleLowpass::new();
        for (frame, actual) in source_values.into_iter().enumerate() {
            let expected = native.next_sample(0.5, cutoff as f32, 48_000).unwrap();
            assert_eq!(
                actual.to_bits(),
                expected.to_bits(),
                "cutoff {cutoff}, frame {frame}"
            );
        }
    }

    let impulse = "let t = narrow(phase(480)); let impulse = narrow(select64(wide(t) == 0, 1, 0));";
    let source = compile_with_stdlib(
        &format!(
            "use \"stdlib/filters.ln\" as source; {impulse} let out = source.one_pole_lowpass(impulse, 480); render 1ms;"
        ),
        false,
    );
    let actual = common::vm_values(&source);
    let mut native = OnePoleLowpass::new();
    for (frame, actual) in actual.iter().enumerate() {
        let input = if frame == 0 { 1.0 } else { 0.0 };
        assert_eq!(
            actual.to_bits(),
            native.next_sample(input, 480.0, 48_000).unwrap().to_bits()
        );
    }

    let coefficient = 1.0 - (-2.0 * std::f64::consts::PI * 480.0 / 48_000.0).exp();
    for (frame, actual) in actual.into_iter().enumerate() {
        let expected = (coefficient * (1.0 - coefficient).powi(frame as i32)) as f32;
        common::assert_close(actual, expected, frame);
    }
}

#[test]
fn spec_7g5_source_one_pole_nyquist_clears_history_before_next_interior_frame() {
    let entry = concat!(
        "use \"stdlib/filters.ln\" as source; ",
        "let t = narrow(phase(24000)); ",
        "let cutoff = select32(t < 0.5, 30000, 1000); ",
        "let out = source.one_pole_lowpass(1, cutoff); render 1ms;"
    );
    let actual = common::vm_values(&compile_with_stdlib(entry, false));
    let coefficient = 1.0 - (-2.0 * std::f64::consts::PI * 1000.0 / 48_000.0).exp();
    for (frame, actual) in actual.into_iter().enumerate() {
        if frame % 2 == 0 {
            assert_eq!(actual, 1.0, "pass-through frame {frame}");
        } else {
            common::assert_close(actual, coefficient as f32, frame);
            assert_ne!(actual, 1.0, "history must be cleared at Nyquist");
        }
    }
}

#[test]
fn spec_5_14_source_splitmix64_matches_native_and_independent_state() {
    for seed in [0, 1, 42, 9_007_199_254_740_991] {
        let entry = format!(
            "use \"stdlib/random.ln\" as source; let out = source.noise({seed}); render 20ms;"
        );
        let source_values = common::vm_values(&compile_with_stdlib(&entry, false));
        let mut native = Noise::new(seed);
        for actual in &source_values {
            assert_eq!(
                actual.to_bits(),
                native.next_sample().to_bits(),
                "seed {seed}"
            );
        }

        let mut state: u64 = seed;
        for (frame, actual) in source_values.into_iter().enumerate() {
            state = state.wrapping_add(0x9E3779B97F4A7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
            z ^= z >> 31;
            let expected = (z >> 40) as f32 / 8_388_608.0 - 1.0;
            assert_eq!(actual, expected, "seed {seed}, frame {frame}");
        }
    }
}

fn variable_values(program: &linen::CompiledProgram, partitions: &[usize]) -> Vec<f32> {
    let channels = program.bytecode.output.channels();
    let frames = program.typed.render.render_samples as usize;
    let mut vm = create_vm(program).unwrap();
    let mut block = vec![0.0; program.config.block_size * channels];
    let mut output = Vec::with_capacity(frames * channels);
    let mut frame = 0;
    let mut partition = 0;
    while frame < frames {
        let length = partitions[partition % partitions.len()]
            .min(program.config.block_size)
            .min(frames - frame);
        vm.render_into(&mut block[..length * channels]).unwrap();
        output.extend_from_slice(&block[..length * channels]);
        frame += length;
        partition += 1;
    }
    output
}

fn migration_reference(frames: usize) -> Vec<f32> {
    let mut carrier = Sine::new();
    let mut secondary = SawPolyblep::new();
    let mut filter = OnePoleLowpass::new();
    let mut noise = Noise::new(42);
    let mut output = Vec::with_capacity(frames * 2);
    for _ in 0..frames {
        let carrier = carrier.next_sample(480.0, 48_000).unwrap();
        let secondary = secondary.next_sample(240.0, 48_000).unwrap();
        let mixed = carrier * 0.5 + secondary * 0.5;
        let filtered = filter.next_sample(mixed, 480.0, 48_000).unwrap();
        let textured = filtered + noise.next_sample() * 0.01;
        output.extend_from_slice(&pan(textured, 0.0).unwrap());
    }
    output
}

#[test]
fn spec_7_12_migration_fixtures_are_bitwise_across_optimizers_partitions_and_reset() {
    let source = include_str!("../fixtures/valid/stage-07g-source-migration.ln");
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let expected = migration_reference(960);
        for block_size in [1, 3, 64, 128, 256] {
            let program = compile_with_options(source, true, optimization, block_size);
            let actual = common::vm_values(&program);
            assert_eq!(actual, expected, "{optimization:?}, block {block_size}");
            assert_eq!(variable_values(&program, &[1, 7, 2, 16, 3]), expected);
            common::assert_reset_repeats(&program, &expected);

            let mut stripped = compile_with_options(source, true, optimization, block_size);
            stripped.bytecode.strip_debug_info();
            assert_eq!(common::vm_values(&stripped), expected);
        }
    }

    let unoptimized = compile_with_options(source, true, OptimizationLevel::None, 128);
    let optimized = compile_with_options(source, true, OptimizationLevel::Baseline, 128);
    assert!(optimized.ir.nodes.len() <= unoptimized.ir.nodes.len());
    assert!(optimized.bytecode.audio_register_count <= unoptimized.bytecode.audio_register_count);
    assert_eq!(
        optimized.bytecode.wide_register_count,
        unoptimized.bytecode.wide_register_count
    );
    assert_eq!(
        optimized.bytecode.word_register_count,
        unoptimized.bytecode.word_register_count
    );
    assert_eq!(
        optimized.bytecode.predicate_register_count,
        unoptimized.bytecode.predicate_register_count
    );
    assert_eq!(
        optimized.bytecode.state_count,
        unoptimized.bytecode.state_count
    );
}

#[test]
fn spec_6_2_mixed_width_and_nonfinite_diagnostics_preserve_code_span_and_frame() {
    let mixed = include_str!("../fixtures/invalid/stage-07g-mixed-width.ln");
    let diagnostic = match common::check_with_stdlib(mixed).result {
        Err(linen::ModuleError::Diagnostic(diagnostic)) => diagnostic,
        other => panic!("mixed runtime widths must be rejected: {other:?}"),
    };
    assert_eq!(diagnostic.code(), ErrorCode::TypeMismatch);
    let needle = "oscillators.sine(480)";
    let start = mixed.rfind(needle).unwrap();
    let span = diagnostic.primary().span();
    assert_eq!(
        (span.source().index(), span.start(), span.end()),
        (0, start, start + needle.len())
    );

    let nonfinite = include_str!("../fixtures/invalid/stage-07g-nonfinite.ln");
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        for block_size in [1, 3, 64, 128, 256] {
            let program = compile_with_options(nonfinite, true, optimization, block_size);
            let error = render(&program, &mut Vec::new()).expect_err("NaN must fail");
            let RenderError::Diagnostic(diagnostic) = error else {
                panic!("nonfinite source must produce a source diagnostic");
            };
            assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
            assert_eq!(diagnostic.sample_index(), Some(0));
            let needle = "ensure_finite64(1 / wide(zero))";
            let start = nonfinite.find(needle).unwrap();
            let span = diagnostic.primary().span();
            assert_eq!(
                (span.source().index(), span.start(), span.end()),
                (0, start, start + needle.len())
            );
        }
    }

    for malformed in ["0x", "0xG", "0x10000000000000000"] {
        let mut sources = SourceMap::new();
        let id = sources.add_source("malformed.ln", malformed);
        let diagnostic = lex(malformed, id).expect_err("malformed U64 literal must fail");
        assert_eq!(diagnostic.code(), ErrorCode::InvalidNumberOrDuration);
        let span = diagnostic.primary().span();
        assert_eq!(
            (span.source(), span.start(), span.end()),
            (id, 0, malformed.len())
        );
    }

    let mut sources = SourceMap::new();
    let id = sources.add_source("suffix.ln", "0x1f!");
    let diagnostic = lex("0x1f!", id).expect_err("a suffix after U64 must fail");
    assert_eq!(diagnostic.code(), ErrorCode::UnknownCharacter);
    let span = diagnostic.primary().span();
    assert_eq!((span.source(), span.start(), span.end()), (id, 4, 5));
}

#[test]
fn spec_5_19_typed_bytecode_verifier_rejects_wide_register_corruption() {
    let mut program = compile_with_stdlib(
        "use \"stdlib/oscillators.ln\" as source; let out = source.sine(480); render 1ms;",
        true,
    );
    assert!(program.bytecode.wide_register_count > 0);
    program.bytecode.wide_register_count = 0;
    let error = linen::bytecode::verify(&program.bytecode)
        .expect_err("a wide input outside its bank must be rejected");
    assert!(matches!(
        error,
        linen::bytecode::BytecodeVerifyError::UnknownWideRegister { .. }
    ));
}

#[test]
fn spec_5_14_one_pole_nonfinite_frame_preserves_origin_and_reset_state() {
    let entry = concat!(
        "use \"stdlib/filters.ln\" as source; ",
        "let cutoff = 1 / (narrow(phase(12000)) - 0.5); ",
        "let out = source.one_pole_lowpass(0.5, cutoff); render 1ms;"
    );
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let source = compile_with_options(entry, false, optimization, 128);
        let source_error =
            render(&source, &mut Vec::new()).expect_err("source must fail at frame 2");
        let RenderError::Diagnostic(source_diagnostic) = source_error else {
            panic!("source failure must remain a diagnostic");
        };
        assert_eq!(source_diagnostic.code(), ErrorCode::NonFiniteOutput);
        assert_eq!(source_diagnostic.sample_index(), Some(2));
        let span = source_diagnostic.primary().span();
        assert_eq!(span.source().index(), 1);
        assert_eq!(
            &include_str!("../stdlib/filters.ln")[span.start()..span.end()],
            "ensure_finite32(cutoff)"
        );

        let mut vm = create_vm(&source).unwrap();
        let mut block = [7.0_f32; 3];
        vm.render_into(&mut block[..2]).unwrap();
        assert_eq!(&block[..2], &[0.0, 0.0]);
        assert!(vm.render_into(&mut block).is_err());
        vm.reset();
        let mut first = [7.0_f32; 2];
        vm.render_into(&mut first).unwrap();
        assert_eq!(first, [0.0, 0.0]);
        assert!(vm.render_into(&mut block).is_err());
    }
}

#[test]
fn spec_4_8_7_min_max_and_u64_wrapping_match_independent_vectors() {
    let min_nan = program("let zero = narrow(phase(0)); let out = min32(1 / zero, 1); render 1ms;");
    assert_eq!(common::vm_values(&min_nan), vec![1.0; 48]);

    let max_nan = program(
        "let zero = narrow(phase(0)); let out = narrow(max64(wide(zero / zero), 0)); render 1ms;",
    );
    assert_eq!(common::vm_values(&max_nan), vec![0.0; 48]);

    let signed_zero = program("let out = narrow(min64(0, -0)); render 1ms;");
    let expected = 0.0_f64.min(-0.0_f64) as f32;
    assert!(
        common::vm_values(&signed_zero)
            .into_iter()
            .all(|value| value.to_bits() == expected.to_bits())
    );

    let wrapping = program(concat!(
        "let overflow = 0xFFFFFFFFFFFFFFFF + 0x1; ",
        "let shifted = 0x8000000000000000 >> 0x41; ",
        "let out = narrow_u64(overflow + shifted); render 1ms;"
    ));
    assert_eq!(
        common::vm_values(&wrapping),
        vec![0x4000000000000000_u64 as f32; 48]
    );

    let chained = linen::check("let out = narrow(1 < 2 < 3); render 1ms;");
    let diagnostic = chained.result.expect_err("comparison chaining must fail");
    assert_eq!(diagnostic.code(), ErrorCode::UnexpectedToken);
}

#[test]
fn spec_7g6_biquad_source_matches_independent_native_baseline() {
    let source = compile_with_stdlib(
        concat!(
            "use \"stdlib/filters.ln\" as filters; ",
            "let out = filters.biquad_lowpass(0.5, 480, 0.7071067811865476); render 1ms;"
        ),
        false,
    );
    let actual = common::vm_values(&source);
    let mut native = BiquadLowpass::new();
    for (frame, actual) in actual.into_iter().enumerate() {
        let expected = native
            .next_sample(0.5, 480.0, std::f32::consts::FRAC_1_SQRT_2, 48_000)
            .unwrap();
        assert_eq!(actual.to_bits(), expected.to_bits(), "frame {frame}");
    }
}

#[test]
fn spec_4_8_8_lazy_select_skips_only_pure_work_and_eagerly_preserves_checked_errors() {
    let source = concat!(
        "let zero = narrow(phase(0)); ",
        "let first = lazy_select64(true, 1, wide(zero / zero)); ",
        "let second = lazy_select64(false, wide(zero / zero), 2); ",
        "let out = narrow(first + second); render 1ms;"
    );
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        for block_size in [1, 3, 64, 128, 256] {
            let actual = compile_with_options(source, false, optimization, block_size);
            assert_eq!(common::vm_values(&actual), vec![3.0; 48]);
            assert_eq!(variable_values(&actual, &[1, 7, 2, 16, 3]), vec![3.0; 48]);
        }
    }

    let checked_source = concat!(
        "let zero = narrow(phase(0)); ",
        "let out = narrow(lazy_select64(true, 1, ensure_finite64(wide(zero / zero)))); render 1ms;"
    );
    assert_eager_fallback(checked_source);
    let checked = compile_with_options(checked_source, false, OptimizationLevel::None, 128);
    let expected = runtime_diagnostic(&checked);
    assert_eq!(expected.code(), ErrorCode::NonFiniteOutput);
    assert_eq!(expected.sample_index(), Some(0));
    let needle = "ensure_finite64(wide(zero / zero))";
    let start = checked_source.find(needle).unwrap();
    let span = expected.primary().span();
    assert_eq!(
        (span.source().index(), span.start(), span.end()),
        (0, start, start + needle.len())
    );
    assert!(expected.secondary().is_empty());

    let mut vm = create_vm(&checked).unwrap();
    let mut block = [7.0_f32; 48];
    let first = vm.render_into(&mut block).unwrap_err();
    assert!(matches!(
        vm.render_into(&mut block),
        Err(linen::vm::VmRuntimeError::Poisoned)
    ));
    vm.reset();
    assert_eq!(vm.render_into(&mut block).unwrap_err(), first);

    for block_size in [1, 3, 64, 128, 256] {
        let optimized = compile_with_options(
            checked_source,
            false,
            OptimizationLevel::Baseline,
            block_size,
        );
        assert_eq!(runtime_diagnostic(&optimized), expected);
    }
}

#[test]
fn spec_4_8_8_lazy_widths_nested_regions_and_condition_order_match_analytic_vectors() {
    let source = concat!(
        "let p = phase(12000); ",
        "let nested = lazy_select64(p < 0.5, lazy_select64(p < 0.25, 1, 2), ",
        "lazy_select64(p < 0.75, 3, 4)); ",
        "let audio = lazy_select32(p < 0.5, 10, 20); ",
        "let word = lazy_select_u64(p < 0.5, 0x5, 0x7); ",
        "let out = audio + narrow(nested) + narrow_u64(word); render 1ms;"
    );
    let expected: Vec<f32> = (0..48)
        .map(|frame| match frame % 4 {
            0 => 16.0,
            1 => 17.0,
            2 => 30.0,
            3 => 31.0,
            _ => unreachable!(),
        })
        .collect();

    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        for block_size in [1, 3, 64, 128, 256] {
            let program = compile_with_options(source, false, optimization, block_size);
            assert_eq!(common::vm_values(&program), expected);
            assert_eq!(variable_values(&program, &[1, 7, 2, 16, 3]), expected);
            common::assert_reset_repeats(&program, &expected);
            assert_eq!(
                program
                    .ir
                    .nodes
                    .iter()
                    .filter(|node| matches!(node.op, NodeOp::Phase(_)))
                    .count(),
                1
            );
            assert!(program.ir.nodes.iter().any(|node| {
                let NodeOp::LazySelect {
                    when_true,
                    when_false,
                    ..
                } = &node.op
                else {
                    return false;
                };
                when_true
                    .nodes
                    .iter()
                    .chain(&when_false.nodes)
                    .any(|node| matches!(node.op, NodeOp::LazySelect { .. }))
            }));

            let (lazy_index, lazy) = lazy_instruction(&program);
            let Instruction::LazySelect { condition, .. } = lazy else {
                panic!("the helper returned a non-lazy instruction");
            };
            let condition_position = program
                .bytecode
                .instructions
                .iter()
                .position(|instruction| {
                    matches!(
                        instruction,
                        Instruction::CompareWide { dst, .. } if dst == condition
                    )
                })
                .expect("the lazy condition must be materialized before selection");
            let phase_position = program
                .bytecode
                .instructions
                .iter()
                .position(|instruction| matches!(instruction, Instruction::Phase { .. }))
                .expect("the dynamic condition must evaluate its phase");
            assert!(phase_position < condition_position);
            assert!(condition_position < lazy_index);
        }
    }
}

#[test]
fn spec_4_8_8_lazy_regions_preserve_external_inputs_and_reset() {
    let source = concat!(
        "let p = phase(12000); let external = wide(narrow(phase(480))); ",
        "let selected = lazy_select64(p < 0.5, external + 1, external + 2); ",
        "let out = narrow(selected + external); render 1ms;"
    );
    let mut phasor = Oscillator::new(OscillatorKind::Phasor);
    let expected: Vec<f32> = (0..48)
        .map(|frame| {
            let external = f64::from(phasor.next_sample(480.0, 48_000).unwrap());
            if frame % 4 < 2 {
                ((external + 1.0) + external) as f32
            } else {
                ((external + 2.0) + external) as f32
            }
        })
        .collect();

    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let program = compile_with_options(source, false, optimization, 128);
        assert_eq!(common::vm_values(&program), expected);
        assert_eq!(variable_values(&program, &[1, 7, 2, 16, 3]), expected);
        common::assert_reset_repeats(&program, &expected);
        assert_eq!(common::vm_values(&program), common::vm_values(&program));

        let mut stripped = program.clone();
        stripped.bytecode.strip_debug_info();
        assert_eq!(common::vm_values(&stripped), expected);
    }
}

#[test]
fn spec_4_8_8_lazy_captured_u64_conversions_use_enclosing_scalar_values() {
    for expression in ["u64(seed)", "lazy_select_u64(false, 0x0, u64(seed))"] {
        let source = format!(
            "let seed = 42; let out = narrow_u64(lazy_select_u64(true, {expression}, 0x0)); render 1ms;"
        );
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            let program = compile_with_options(&source, false, optimization, 128);
            lazy_instruction(&program);
            assert_eq!(
                common::vm_values(&program),
                vec![42.0; 48],
                "captured conversion failed for {expression} in {optimization:?}"
            );
        }
    }
}

#[test]
fn spec_4_8_8_all_non_pure_lazy_branches_use_eager_fallback() {
    for source in [
        concat!(
            "let zero = narrow(phase(0)); ",
            "let out = narrow(lazy_select64(true, 1, ensure_finite64(wide(zero / zero)))); render 1ms;"
        ),
        concat!(
            "let zero = narrow(phase(0)); ",
            "let out = narrow(lazy_select64(true, 1, phase_step(zero / zero))); render 1ms;"
        ),
        concat!(
            "let zero = narrow(phase(0)); ",
            "let out = narrow(lazy_select64(true, 1, phase(zero / zero))); render 1ms;"
        ),
        "let out = lazy_select32(true, 1, delay(0.5, 1 / 48000)); render 1ms;",
        concat!(
            "let out = narrow(lazy_select64(true, 1, ",
            "feedback(previous: Sig64, 0) { previous + 1 })); render 1ms;"
        ),
        concat!(
            "let passthrough = (input: Sig): Sig => { let panned = ensure_finite32(input); input }; ",
            "let out = lazy_select32(true, 1, passthrough(0.5)); render 1ms;"
        ),
    ] {
        assert_eager_fallback(source);
    }

    for name in ["phase", "phase_step"] {
        let source = format!(
            "let zero = narrow(phase(0)); let out = narrow(lazy_select64(true, 1, {name}(zero / zero))); render 1ms;"
        );
        let expected = runtime_diagnostic(&compile_with_options(
            &source,
            false,
            OptimizationLevel::None,
            128,
        ));
        assert_eq!(expected.code(), ErrorCode::NonFiniteOutput);
        assert_eq!(expected.sample_index(), Some(0));
        let start = source.find("zero / zero").unwrap();
        let span = expected.primary().span();
        assert_eq!(
            (span.source().index(), span.start(), span.end()),
            (0, start, start + "zero / zero".len())
        );
        let optimized = compile_with_options(&source, false, OptimizationLevel::Baseline, 128);
        assert_eq!(runtime_diagnostic(&optimized), expected);
    }
}

#[test]
fn spec_4_8_8_condition_failure_precedes_pure_regions() {
    let source = concat!(
        "let zero = narrow(phase(0)); ",
        "let out = lazy_select32(phase(zero / zero) < 0.5, 1, 0); render 1ms;"
    );
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let program = compile_with_options(source, false, optimization, 128);
        lazy_instruction(&program);
        let diagnostic = runtime_diagnostic(&program);
        assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
        assert_eq!(diagnostic.sample_index(), Some(0));
        let start = source.find("zero / zero").unwrap();
        let span = diagnostic.primary().span();
        assert_eq!(
            (span.source().index(), span.start(), span.end()),
            (0, start, start + "zero / zero".len())
        );
    }
}

#[test]
fn spec_4_8_8_unselected_pure_overflow_and_nonfinite_arithmetic_stay_unchecked() {
    let source = concat!(
        "let zero = narrow(phase(0)); ",
        "let overflow = lazy_select32(false, narrow(1e300), 1); ",
        "let infinity = lazy_select32(true, 1, 1 / zero); ",
        "let nan = lazy_select64(false, wide(zero / zero), 2); ",
        "let out = overflow + infinity + narrow(nan); render 1ms;"
    );
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let program = compile_with_options(source, false, optimization, 128);
        assert_eq!(common::vm_values(&program), vec![4.0; 48]);
    }
}

#[test]
fn spec_4_8_8_lazy_region_loads_first_use_imported_constant() {
    let source = "use \"stdlib/constants.ln\" as constants; let out = lazy_select32(false, 1, constants.HALF_PHASE); render 1ms;";
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let program = compile_with_options(source, false, optimization, 128);
        assert_eq!(common::vm_values(&program), vec![0.5; 48]);
    }
}

#[test]
fn spec_4_8_7_ensure_forces_eager_lazy_fallback_and_preserves_first_error() {
    let source =
        "let out = lazy_select32(false, { let validation = ensure(false); 1 }, 0); render 1ms;";
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let program = compile_with_options(source, false, optimization, 128);
        assert!(
            !program
                .bytecode
                .instructions
                .iter()
                .any(|instruction| matches!(instruction, Instruction::LazySelect { .. }))
        );
        let diagnostic = runtime_diagnostic(&program);
        assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
        assert_eq!(diagnostic.sample_index(), Some(0));
        let needle = "ensure(false)";
        let start = source.find(needle).unwrap();
        let span = diagnostic.primary().span();
        assert_eq!(
            (span.source().index(), span.start(), span.end()),
            (0, start, start + needle.len())
        );
    }
}

#[test]
fn spec_4_8_8_eager_lazy_fallback_preserves_fresh_and_shared_phase_state() {
    let source = concat!(
        "let make = (frequency: Sig): Sig64 => lazy_select64(false, 1, phase(frequency)); ",
        "let shared = make(480); let first = make(480); let second = make(480); ",
        "let out = narrow(shared + shared + first + second); render 1ms;"
    );
    let expected: Vec<f32> = (0..48)
        .map(|frame| {
            let phase = 480.0 * frame as f64 / 48_000.0;
            (((phase + phase) + phase) + phase) as f32
        })
        .collect();
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let program = compile_with_options(source, false, optimization, 128);
        assert_eager_fallback(source);
        assert_eq!(common::vm_values(&program), expected);
        common::assert_reset_repeats(&program, &expected);
        assert_eq!(common::vm_values(&program), common::vm_values(&program));
    }
}

#[test]
fn spec_4_8_8_lazy_verifier_rejects_non_pure_mismatched_and_leaked_regions() {
    let source = concat!(
        "let p = phase(480); ",
        "let out = narrow(lazy_select64(p < 0.5, 1, 2)); render 1ms;"
    );
    let valid = program(source);
    linen::bytecode::verify(&valid.bytecode).unwrap();

    let mut nested = program(concat!(
        "let out = narrow(lazy_select64(true, lazy_select64(true, 1, 2), 3)); ",
        "render 1ms;"
    ));
    {
        let (_, instruction) = lazy_instruction_mut(&mut nested);
        let Instruction::LazySelect { when_true, .. } = instruction else {
            panic!("the helper returned a non-lazy instruction");
        };
        let nested = when_true
            .instructions
            .iter_mut()
            .find(|instruction| matches!(instruction, Instruction::LazySelect { .. }))
            .expect("the outer region must contain nested lazy select");
        let Instruction::LazySelect { when_true, .. } = nested else {
            panic!("the nested instruction must remain lazy");
        };
        when_true.instructions[0] = Instruction::SetOutput {
            src: AudioRegister::new(0),
        };
    }
    assert_eq!(
        linen::bytecode::verify(&nested.bytecode),
        Err(BytecodeVerifyError::InvalidMathOperation { instruction: 0 })
    );

    let mut mismatched = valid.clone();
    let (lazy_index, instruction) = lazy_instruction_mut(&mut mismatched);
    let Instruction::LazySelect { dst, .. } = instruction else {
        panic!("the helper returned a non-lazy instruction");
    };
    *dst = GroupOperand::Audio(AudioRegister::new(0));
    assert_eq!(
        linen::bytecode::verify(&mismatched.bytecode),
        Err(BytecodeVerifyError::InvalidLazySelect {
            instruction: lazy_index
        })
    );

    let mut checked = valid.clone();
    let (_, instruction) = lazy_instruction_mut(&mut checked);
    let Instruction::LazySelect { when_true, .. } = instruction else {
        panic!("the helper returned a non-lazy instruction");
    };
    when_true.instructions[0] = Instruction::Ensure {
        dst: PredicateRegister::new(0),
        condition: PredicateRegister::new(0),
    };
    assert_eq!(
        linen::bytecode::verify(&checked.bytecode),
        Err(BytecodeVerifyError::InvalidMathOperation { instruction: 0 })
    );

    let mut bad_condition = valid.clone();
    let (lazy_index, instruction) = lazy_instruction_mut(&mut bad_condition);
    let Instruction::LazySelect { condition, .. } = instruction else {
        panic!("the helper returned a non-lazy instruction");
    };
    *condition = PredicateRegister::new(usize::MAX);
    assert_eq!(
        linen::bytecode::verify(&bad_condition.bytecode),
        Err(BytecodeVerifyError::UnknownPredicateRegister {
            instruction: lazy_index,
            register: PredicateRegister::new(usize::MAX),
        })
    );

    let mut leaked = valid.clone();
    let branch_output = {
        let (_, instruction) = lazy_instruction_mut(&mut leaked);
        let Instruction::LazySelect { when_true, .. } = instruction else {
            panic!("the helper returned a non-lazy instruction");
        };
        let GroupOperand::Wide(register) = when_true.output else {
            panic!("the wide lazy branch must have a wide output");
        };
        register
    };
    let (narrow_index, narrow) = leaked
        .bytecode
        .instructions
        .iter_mut()
        .enumerate()
        .find(|(_, instruction)| matches!(instruction, Instruction::NarrowToAudio { .. }))
        .expect("the lazy result must be narrowed");
    let Instruction::NarrowToAudio { src, .. } = narrow else {
        panic!("the selected instruction must be a narrowing conversion");
    };
    *src = branch_output;
    assert_eq!(
        linen::bytecode::verify(&leaked.bytecode),
        Err(BytecodeVerifyError::UninitializedWideRegister {
            instruction: narrow_index,
            register: branch_output,
        })
    );

    let mut wrong_dst = valid.clone();
    let (_, instruction) = lazy_instruction_mut(&mut wrong_dst);
    let Instruction::LazySelect {
        when_false, dst, ..
    } = instruction
    else {
        panic!("the helper returned a non-lazy instruction");
    };
    let GroupOperand::Wide(register) = *dst else {
        panic!("the valid lazy select must have a wide destination");
    };
    when_false.output = GroupOperand::Wide(WideRegister::new(register.index() + 10_000));
    assert!(matches!(
        linen::bytecode::verify(&wrong_dst.bytecode),
        Err(BytecodeVerifyError::UnknownWideRegister { .. })
    ));
}

#[test]
fn spec_4_8_8_lazy_verifier_rejects_writes_to_external_inputs() {
    let source = concat!(
        "let external = wide(narrow(phase(480))); ",
        "let selected = lazy_select64(true, 1, 2); ",
        "let out = narrow(selected + external); render 1ms;"
    );
    let mut malformed = program(source);
    linen::bytecode::verify(&malformed.bytecode).unwrap();
    let external = malformed
        .bytecode
        .instructions
        .iter()
        .find_map(|instruction| match instruction {
            Instruction::WideFromAudio { dst, .. } => Some(*dst),
            _ => None,
        })
        .expect("the source must materialize its external wide input");

    let (_, instruction) = lazy_instruction_mut(&mut malformed);
    let Instruction::LazySelect { when_true, .. } = instruction else {
        panic!("the helper returned a non-lazy instruction");
    };
    let write_index = when_true
        .instructions
        .iter()
        .position(|instruction| matches!(instruction, Instruction::LiftWide { .. }))
        .expect("the constant branch must contain a wide lift");
    let Instruction::LiftWide { dst, .. } = &mut when_true.instructions[write_index] else {
        panic!("the recorded instruction must remain a wide lift");
    };
    *dst = external;
    when_true.output = GroupOperand::Wide(external);

    assert_eq!(
        linen::bytecode::verify(&malformed.bytecode),
        Err(BytecodeVerifyError::InvalidLazySelect {
            instruction: write_index
        })
    );
}

#[test]
fn spec_4_8_8_lazy_origin_verifier_rejects_invalid_nested_metadata() {
    let source = concat!(
        "let p = phase(480); ",
        "let out = narrow(lazy_select64(p < 0.5, 1, 2)); render 1ms;"
    );
    let outcome = linen::compile_with_config(
        "lazy-origin.ln",
        source,
        CompileConfig::default(),
        RenderConfig::default(),
    )
    .unwrap();
    let valid = outcome.result.as_ref().unwrap();
    linen::bytecode::verify_origins(&valid.bytecode, &outcome.sources).unwrap();

    let mut invalid = valid.clone();
    let mut other = SourceMap::new();
    other.add_source("zero.ln", "0");
    let unknown = other.add_source("one.ln", "1");
    {
        let (_, instruction) = lazy_instruction_mut(&mut invalid);
        let Instruction::LazySelect { when_true, .. } = instruction else {
            panic!("the helper returned a non-lazy instruction");
        };
        when_true.origins[0] = linen::ir::NodeOrigin::new(linen::SourceSpan::empty(unknown, 0));
    }
    assert_eq!(
        linen::bytecode::verify_origins(&invalid.bytecode, &outcome.sources),
        Err(BytecodeVerifyError::InvalidOrigin { instruction: 0 })
    );

    let mut extra = valid.clone();
    let expected_instructions = {
        let (_, instruction) = lazy_instruction_mut(&mut extra);
        let Instruction::LazySelect { when_true, .. } = instruction else {
            panic!("the helper returned a non-lazy instruction");
        };
        when_true.origins.push(when_true.origins[0].clone());
        when_true.instructions.len()
    };
    assert_eq!(
        linen::bytecode::verify_origins(&extra.bytecode, &outcome.sources),
        Err(BytecodeVerifyError::DebugOriginCount {
            instructions: expected_instructions,
            origins: expected_instructions + 1,
        })
    );

    let mut stripped = valid.clone();
    stripped.bytecode.strip_debug_info();
    linen::bytecode::verify(&stripped.bytecode).unwrap();
    linen::bytecode::verify_origins(&stripped.bytecode, &outcome.sources).unwrap();
}

#[test]
fn spec_4_8_8_generated_nested_lazy_regions_match_independent_selected_values() {
    fn region(depth: usize, seed: usize, value: f64) -> (String, f64) {
        if depth == 0 {
            return (value.to_string(), value);
        }
        let (selected, expected) = region(depth - 1, seed + 1, value);
        if (depth + seed).is_multiple_of(2) {
            (
                format!("lazy_select64(true, {selected}, wide(zero / zero))"),
                expected,
            )
        } else {
            (
                format!("lazy_select64(false, wide(zero / zero), {selected})"),
                expected,
            )
        }
    }

    for depth in 1..=5 {
        for seed in 0..5 {
            let value = seed as f64 - 2.0;
            let (expression, expected) = region(depth, seed, value);
            let source =
                format!("let zero = narrow(phase(0)); let out = narrow({expression}); render 1ms;");
            for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
                for block_size in [1, 3, 128] {
                    let program = compile_with_options(&source, false, optimization, block_size);
                    lazy_instruction(&program);
                    assert_eq!(
                        common::vm_values(&program),
                        vec![expected as f32; 48],
                        "depth {depth}, seed {seed}, {optimization:?}, block {block_size}"
                    );
                    assert_eq!(
                        variable_values(&program, &[1, 7, 2, 16, 3]),
                        vec![expected as f32; 48]
                    );
                }
            }
        }
    }
}

#[test]
fn spec_4_8_8_generated_eager_error_positions_preserve_exact_diagnostics() {
    let checked = "ensure_finite64(wide(zero / zero))";
    for (condition, checked_in_true) in [(true, true), (true, false), (false, true), (false, false)]
    {
        let (when_true, when_false) = if checked_in_true {
            (checked, "1")
        } else {
            ("1", checked)
        };
        let source = format!(
            "let zero = narrow(phase(0)); let out = narrow(lazy_select64({condition}, {when_true}, {when_false})); render 1ms;"
        );
        assert_eager_fallback(&source);
        let expected = runtime_diagnostic(&compile_with_options(
            &source,
            false,
            OptimizationLevel::None,
            128,
        ));
        assert_eq!(expected.code(), ErrorCode::NonFiniteOutput);
        assert_eq!(expected.sample_index(), Some(0));
        let start = source.find(checked).unwrap();
        let span = expected.primary().span();
        assert_eq!(
            (span.source().index(), span.start(), span.end()),
            (0, start, start + checked.len())
        );
        assert!(expected.secondary().is_empty());

        for block_size in [1, 3, 128] {
            let optimized =
                compile_with_options(&source, false, OptimizationLevel::Baseline, block_size);
            assert_eq!(runtime_diagnostic(&optimized), expected);
        }
    }
}
