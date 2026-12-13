mod common;

use linen::vm::{VmConfigError, VmCreateError, VmRuntimeError};
use linen::{
    CompileConfig, Engine, EngineConfig, EngineCreateError, ErrorCode, ExecutableProgram,
    ModuleCompileOutcome, RenderConfig, RenderConfigError, RenderError, compile_executable_modules,
    render_offline,
};

fn compile_executable(
    source: &str,
    config: RenderConfig,
) -> Result<ModuleCompileOutcome<ExecutableProgram>, RenderConfigError> {
    Ok(common::compile_executable_with_stdlib(source, config))
}

fn compile_executable_with_config(
    logical_name: &str,
    source: &str,
    config: CompileConfig,
    render_config: RenderConfig,
) -> Result<ModuleCompileOutcome<ExecutableProgram>, RenderConfigError> {
    let sources = common::stdlib_sources(logical_name, source);
    Ok(
        linen::compile_executable_modules(&sources, config, render_config)
            .expect("the module render configuration is valid"),
    )
}

fn compile_program(source: &str) -> ExecutableProgram {
    compile_executable(source, RenderConfig::default())
        .expect("the default render config is valid")
        .result
        .expect("the Engine test source must compile")
}

fn config_for(program: &ExecutableProgram, block_size: usize) -> EngineConfig {
    EngineConfig {
        sample_rate: program.as_compiled().config.sample_rate,
        block_size,
        ..EngineConfig::default()
    }
}

fn assert_close(actual: f32, expected: f32, frame: usize) {
    let tolerance = 2e-5 + 2e-5 * expected.abs();
    assert!(
        (actual - expected).abs() <= tolerance,
        "frame {frame}: actual {actual}, expected {expected}, tolerance {tolerance}"
    );
}

fn analytic_sine(frame: usize, amplitude: f32) -> f32 {
    let phase = 480.0 * frame as f64 / 48_000.0;
    (std::f64::consts::TAU * phase).sin() as f32 * amplitude
}

#[test]
fn spec_5_8_1_executable_compile_and_engine_creation_are_separate() {
    let outcome = compile_executable_with_config(
        "engine.ln",
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(480) * 0.5; render 1ms;",
        CompileConfig::default(),
        RenderConfig::default(),
    )
    .expect("the default configs are valid");
    let program = outcome.result.expect("the source must compile");
    let compiled = program.as_compiled();
    linen::ir::verify(&compiled.ir, &outcome.sources).expect("executable IR must stay verified");
    linen::bytecode::verify(&compiled.bytecode).expect("executable bytecode must stay verified");
    linen::bytecode::verify_origins(&compiled.bytecode, &outcome.sources)
        .expect("executable origins must resolve in the owning outcome");

    let mut engine = program
        .create_engine(config_for(&program, 3))
        .expect("creation accepts a block size different from the compile default");
    assert_eq!(engine.config().block_size, 3);
    assert_eq!(engine.config().sample_rate, 48_000);
    assert_eq!(engine.sample_index(), 0);

    let mut actual = [0.0; 3];
    engine
        .render_into(&mut actual)
        .expect("render must succeed");
    for (frame, actual) in actual.into_iter().enumerate() {
        assert_close(actual, analytic_sine(frame, 0.5), frame);
    }
    assert_eq!(engine.sample_index(), 3);
}

#[test]
fn spec_5_8_1_engine_config_validates_before_rate_match_and_creation() {
    let program = compile_program(
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(480); render 1ms;",
    );
    for rate in [0, 7_999, 384_001] {
        let error = program
            .create_engine(EngineConfig {
                sample_rate: rate,
                ..EngineConfig::default()
            })
            .expect_err("invalid rates must be rejected");
        assert!(matches!(
            error,
            EngineCreateError::InvalidConfiguration(VmConfigError::InvalidSampleRate(
                actual
            )) if actual == rate
        ));
    }

    let error = program
        .create_engine(EngineConfig {
            block_size: 0,
            ..EngineConfig::default()
        })
        .expect_err("zero block size must be rejected");
    assert!(matches!(
        error,
        EngineCreateError::InvalidConfiguration(VmConfigError::ZeroBlockSize)
    ));

    let error = program
        .create_engine(EngineConfig {
            sample_rate: 44_100,
            ..EngineConfig::default()
        })
        .expect_err("a valid but different rate must not re-lower the executable");
    assert_eq!(
        error,
        EngineCreateError::SampleRateMismatch {
            program: 48_000,
            requested: 44_100,
        }
    );

    for sample_rate in [8_000, 384_000] {
        let program = compile_executable(
            "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(480); render 1ms;",
            RenderConfig {
                sample_rate,
                ..RenderConfig::default()
            },
        )
        .unwrap()
        .result
        .expect("boundary sample rates must compile");
        program
            .create_engine(config_for(&program, 1))
            .expect("matching boundary rates must create an Engine");
    }
}

#[test]
fn spec_10_1_engine_creation_checks_delay_and_working_memory_boundaries() {
    let delay_source = "let out = delay(0.25, 0.001); render 1ms;";
    let delay_program = compile_program(delay_source);
    let seconds_start = delay_source.find("0.001").unwrap();
    for limit in [0, 191] {
        let error = delay_program
            .create_engine(EngineConfig {
                max_delay_buffer_bytes: limit,
                ..config_for(&delay_program, 128)
            })
            .expect_err("48 delay frames require 192 bytes");
        let EngineCreateError::Diagnostic(diagnostic) = error else {
            panic!("delay rejection must preserve its source diagnostic");
        };
        assert_eq!(diagnostic.code(), ErrorCode::DelayMemoryLimit);
        let span = diagnostic.primary().span();
        assert_eq!(span.source().index(), 0);
        assert_eq!(
            (span.start(), span.end()),
            (seconds_start, seconds_start + "0.001".len())
        );
    }
    delay_program
        .create_engine(EngineConfig {
            max_delay_buffer_bytes: 192,
            ..config_for(&delay_program, 128)
        })
        .expect("an exact delay budget must be accepted");

    let constant_program = compile_program("let out = 0; render 1ms;");
    let block_size = 3;
    let requested =
        size_of::<f64>() + 2 * size_of::<Vec<f32>>() + 2 * block_size * size_of::<f32>();
    let error = constant_program
        .create_engine(EngineConfig {
            max_vm_memory_bytes: requested - 1,
            ..config_for(&constant_program, block_size)
        })
        .expect_err("one byte below the manual VM total must fail");
    assert!(matches!(
        error,
        EngineCreateError::VmCreate(VmCreateError::VmMemoryLimit {
            requested: actual,
            limit
        }) if actual == requested && limit == requested - 1
    ));
    constant_program
        .create_engine(EngineConfig {
            max_vm_memory_bytes: requested,
            ..config_for(&constant_program, block_size)
        })
        .expect("the independently calculated exact VM budget must be accepted");
}

#[test]
fn spec_5_7_engine_preserves_stereo_layout_and_pre_dispatch_validation() {
    let program = compile_program(
        "use \"stdlib/oscillators.ln\" as oscillators; let out = stereo(oscillators.sine(480), 0.25); render 1ms;",
    );
    let mut engine = program.create_engine(config_for(&program, 3)).unwrap();

    engine.render_into(&mut []).expect("empty block is a no-op");
    assert_eq!(engine.sample_index(), 0);

    let mut odd = [7.0; 3];
    let error = engine
        .render_into(&mut odd)
        .expect_err("odd stereo slices are invalid");
    assert_eq!(error, VmRuntimeError::InvalidInterleavedBlock { length: 3 });
    assert_eq!(odd, [7.0; 3]);

    let mut oversized = [7.0; 8];
    let error = engine
        .render_into(&mut oversized)
        .expect_err("four frames exceed the configured maximum of three");
    assert_eq!(
        error,
        VmRuntimeError::BlockTooLarge {
            requested: 4,
            maximum: 3,
        }
    );
    assert_eq!(oversized, [7.0; 8]);
    assert_eq!(engine.sample_index(), 0);

    let mut actual = [0.0; 4];
    engine
        .render_into(&mut actual)
        .expect("pre-dispatch errors must not poison the Engine");
    for frame in 0..2 {
        assert_close(actual[frame * 2], analytic_sine(frame, 1.0), frame);
        assert_eq!(actual[frame * 2 + 1], 0.25);
    }
    assert_eq!(engine.sample_index(), 2);
}

#[test]
fn spec_6h_5_engine_poison_and_reset_preserve_the_first_runtime_error() {
    let program = compile_program(
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(480) / 0; render 1ms;",
    );
    let mut engine = program.create_engine(EngineConfig::default()).unwrap();
    let mut output = [7.0];

    let error = engine.render_into(&mut output).expect_err("output is NaN");
    assert_eq!(error, VmRuntimeError::NonFiniteOutput { sample_index: 0 });
    assert_eq!(output, [7.0]);
    assert_eq!(engine.sample_index(), 0);
    assert_eq!(
        engine.render_into(&mut output),
        Err(VmRuntimeError::Poisoned)
    );
    assert_eq!(engine.render_into(&mut []), Err(VmRuntimeError::Poisoned));

    engine.reset();
    assert_eq!(engine.sample_index(), 0);
    assert_eq!(
        engine.render_into(&mut output),
        Err(VmRuntimeError::NonFiniteOutput { sample_index: 0 })
    );
}

#[test]
fn spec_7_12_engine_reset_and_multiple_instances_have_independent_state() {
    let program = compile_program(
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(480) * 0.5; render 1ms;",
    );
    let mut first = program.create_engine(config_for(&program, 2)).unwrap();
    let mut second = program.create_engine(config_for(&program, 2)).unwrap();

    let mut first_initial = [0.0; 2];
    first.render_into(&mut first_initial).unwrap();
    for (frame, actual) in first_initial.into_iter().enumerate() {
        assert_close(actual, analytic_sine(frame, 0.5), frame);
    }

    let mut second_initial = [0.0; 1];
    second.render_into(&mut second_initial).unwrap();
    assert_close(second_initial[0], analytic_sine(0, 0.5), 0);

    first.reset();
    let mut repeated = [0.0; 2];
    first.render_into(&mut repeated).unwrap();
    assert_eq!(repeated, first_initial);

    let mut second_next = [0.0; 1];
    second.render_into(&mut second_next).unwrap();
    assert_close(second_next[0], analytic_sine(1, 0.5), 1);
}

#[test]
fn spec_5_7_executable_debug_stripping_preserves_engine_samples() {
    let program = compile_program(
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(480); render 1ms;",
    );
    let mut stripped = program.clone();
    stripped.strip_debug_info();
    assert!(stripped.as_compiled().bytecode.debug_origins.is_none());
    assert_eq!(
        stripped.as_compiled().bytecode.instructions,
        program.as_compiled().bytecode.instructions
    );

    let mut regular_engine = program.create_engine(EngineConfig::default()).unwrap();
    let mut stripped_engine = stripped.create_engine(EngineConfig::default()).unwrap();
    let mut regular = [0.0; 4];
    let mut actual = [0.0; 4];
    regular_engine.render_into(&mut regular).unwrap();
    stripped_engine.render_into(&mut actual).unwrap();
    assert_eq!(actual, regular);
    for (frame, actual) in actual.into_iter().enumerate() {
        assert_close(actual, analytic_sine(frame, 1.0), frame);
    }
}

#[test]
fn spec_6_2_executable_modules_preserve_cross_source_engine_diagnostics() {
    let entry = "use \"osc.ln\" as osc; let out = osc.wave(480); render 1ms;";
    let dependency = "use \"stdlib/oscillators.ln\" as oscillators; export let wave = (freq: Sig): Sig => oscillators.sine(freq / 0);";
    let mut sources = common::stdlib_sources("main.ln", entry);
    sources.add_module("osc.ln", dependency).unwrap();
    let outcome =
        compile_executable_modules(&sources, CompileConfig::default(), RenderConfig::default())
            .unwrap();
    let program = outcome.result.expect("the module source set must compile");
    let mut engine = program.create_engine(EngineConfig::default()).unwrap();
    let error = render_offline(&mut engine, &mut Vec::new(), 600)
        .expect_err("the imported nonfinite frequency must fail");

    let RenderError::Diagnostic(diagnostic) = error else {
        panic!("Engine errors must retain source diagnostics at the offline host");
    };
    assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(0));
    let primary = diagnostic.primary().span();
    let module = include_str!("../stdlib/oscillators.ln");
    let primary_start = module.find("sin64(phase(freq)").unwrap() + "sin64(phase(".len();
    assert_eq!(primary.source().index(), 2);
    assert_eq!(
        (primary.start(), primary.end()),
        (primary_start, primary_start + "freq".len())
    );
    assert_eq!(diagnostic.secondary().len(), 2);
    let canonical = diagnostic.secondary()[0].span();
    let canonical_start = dependency.find("oscillators.sine(freq / 0)").unwrap();
    assert_eq!(canonical.source().index(), 1);
    assert_eq!(
        (canonical.start(), canonical.end()),
        (
            canonical_start,
            canonical_start + "oscillators.sine(freq / 0)".len()
        )
    );
    let call = diagnostic.secondary()[1].span();
    let call_start = entry.find("osc.wave(480)").unwrap();
    assert_eq!(call.source().index(), 0);
    assert_eq!(
        (call.start(), call.end()),
        (call_start, call_start + "osc.wave(480)".len())
    );
}

fn independent_constant_stereo_wav(frames: u32) -> Vec<u8> {
    let data_size = frames * 4;
    let mut expected = Vec::new();
    expected.extend_from_slice(b"RIFF");
    expected.extend_from_slice(&(36 + data_size).to_le_bytes());
    expected.extend_from_slice(b"WAVEfmt ");
    expected.extend_from_slice(&16_u32.to_le_bytes());
    expected.extend_from_slice(&1_u16.to_le_bytes());
    expected.extend_from_slice(&2_u16.to_le_bytes());
    expected.extend_from_slice(&48_000_u32.to_le_bytes());
    expected.extend_from_slice(&192_000_u32.to_le_bytes());
    expected.extend_from_slice(&4_u16.to_le_bytes());
    expected.extend_from_slice(&16_u16.to_le_bytes());
    expected.extend_from_slice(b"data");
    expected.extend_from_slice(&data_size.to_le_bytes());
    for _ in 0..frames {
        expected.extend_from_slice(&[0x00, 0x40, 0x01, 0x80]);
    }
    expected
}

#[test]
fn spec_6_3_render_offline_consumes_an_existing_engine_and_matches_manual_wav() {
    let program = compile_program("let out = stereo(0.5, -1); render 0.00008s;");
    let mut engine = program.create_engine(config_for(&program, 3)).unwrap();
    let mut actual = Vec::new();
    let report = render_offline(&mut engine, &mut actual, 600).expect("offline render succeeds");

    assert_eq!(report.samples, 4);
    assert_eq!(report.sample_rate, 48_000);
    assert_eq!(report.channels, 2);
    assert_eq!(engine.sample_index(), 4);
    assert_eq!(actual, independent_constant_stereo_wav(4));
}

#[test]
fn spec_6_4_offline_limit_is_host_side_and_does_not_poison_engine() {
    let program = compile_program("let out = 0; render 1ms;");
    let mut engine: Engine<'_> = program.create_engine(EngineConfig::default()).unwrap();
    let mut output = Vec::new();
    let error = render_offline(&mut engine, &mut output, 0)
        .expect_err("zero host limit must reject a positive render");

    let RenderError::Diagnostic(diagnostic) = error else {
        panic!("the protective limit must remain a source diagnostic");
    };
    assert_eq!(diagnostic.code(), ErrorCode::RenderLimitExceeded);
    assert_eq!(diagnostic.primary().span().source().index(), 0);
    assert!(output.is_empty());
    assert_eq!(engine.sample_index(), 0);

    render_offline(&mut engine, &mut output, 600)
        .expect("the same fresh Engine must render after changing only the host limit");
    assert_eq!(output.len(), 44 + 48 * 2);

    let mut extra = [7.0];
    engine
        .render_into(&mut extra)
        .expect("the Engine stream continues after the offline host's declared duration");
    assert_eq!(extra, [0.0]);
    assert_eq!(engine.sample_index(), 49);
}
