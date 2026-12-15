mod common;

#[allow(dead_code)]
#[path = "../test-support/reference/envelope.rs"]
mod envelope_reference;
#[path = "../test-support/reference/native.rs"]
mod native_reference;

use std::sync::Arc;

use linen::vm::{VmConfigError, VmCreateError, VmRuntimeError};
use linen::{
    CallbackError, EngineConfig, EngineCreateError, ErrorCode, ExecutableProgram, OwnedEngine,
    RealtimeCallback, RealtimeDevice, RealtimeError, RenderConfig,
};

fn compile_shared(source: &str) -> Arc<ExecutableProgram> {
    Arc::new(
        common::compile_executable_with_stdlib(source, RenderConfig::default())
            .result
            .expect("the realtime test source must compile"),
    )
}

fn config(program: &ExecutableProgram, block_size: usize) -> EngineConfig {
    EngineConfig {
        sample_rate: program.as_compiled().config.sample_rate,
        block_size,
        ..EngineConfig::default()
    }
}

fn offline_engine_samples(
    program: &Arc<ExecutableProgram>,
    frames: usize,
    block_size: usize,
) -> Vec<f32> {
    let channels = program.as_compiled().bytecode.output.channels();
    let mut engine = program
        .create_engine(config(program, block_size))
        .expect("offline Engine creation must succeed");
    let mut output = vec![7.0; frames * channels];
    for chunk in output.chunks_mut(block_size * channels) {
        engine.render_into(chunk).expect("offline render succeeds");
    }
    output
}

fn fake_device_samples(
    program: &Arc<ExecutableProgram>,
    partitions: &[usize],
    block_size: usize,
) -> (Vec<f32>, linen::CallbackStats) {
    let channels = program.as_compiled().bytecode.output.channels();
    let (mut callback, monitor) = RealtimeCallback::new(program, config(program, block_size))
        .expect("realtime callback creation must succeed");
    let mut output = Vec::new();
    for &frames in partitions {
        let mut block = vec![7.0; frames * channels];
        callback.render_output(&mut block);
        assert_eq!(monitor.callback_error(), None);
        output.extend_from_slice(&block);
    }
    (output, monitor.stats())
}

#[test]
fn spec_5_8_2_owned_engine_and_realtime_callback_are_send_static() {
    fn assert_send_static<T: Send + 'static>() {}
    assert_send_static::<OwnedEngine>();
    assert_send_static::<RealtimeCallback>();
    assert_send_static::<linen::CallbackMonitor>();
}

#[test]
fn spec_5_8_2_fake_device_matches_offline_engine_for_mono_partitions() {
    let program = compile_shared(
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(480) * 0.5; render 1ms;",
    );
    let partitions = [0, 1, 7, 2, 128, 3, 0];
    let frames: usize = partitions.iter().sum();
    for block_size in [1, 3, 64, 128, 256] {
        let expected = offline_engine_samples(&program, frames, block_size);
        let (actual, stats) = fake_device_samples(&program, &partitions, block_size);
        assert_eq!(actual, expected, "block size {block_size}");
        assert_eq!(stats.frames, frames as u64);
        assert_eq!(stats.callbacks, partitions.len() as u64);
    }
}

#[test]
fn spec_5_8_2_fake_stereo_oversized_partitions_match_offline_and_analytic_samples() {
    let program = compile_shared(
        "use \"stdlib/oscillators.ln\" as oscillators; let out = stereo(oscillators.sine(480) * 0.5, 0.25); render 1ms;",
    );
    let partitions = [0, 1, 7, 2, 128, 3, 256, 65];
    let frames: usize = partitions.iter().sum();
    let expected = offline_engine_samples(&program, frames, 3);
    let (actual, stats) = fake_device_samples(&program, &partitions, 3);
    assert_eq!(actual, expected);
    assert_eq!(stats.frames, frames as u64);

    for frame in 0..4 {
        let expected_left =
            (std::f64::consts::TAU * 480.0 * frame as f64 / 48_000.0).sin() as f32 * 0.5;
        let tolerance = 2e-5 + 2e-5 * expected_left.abs();
        assert!((actual[frame * 2] - expected_left).abs() <= tolerance);
        assert_eq!(actual[frame * 2 + 1], 0.25);
    }
}

#[test]
fn spec_5_8_2_callback_reset_and_instances_preserve_independent_initial_state() {
    let program = compile_shared(
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(480) * 0.5; render 1ms;",
    );
    let (mut first, first_monitor) =
        RealtimeCallback::new(&program, config(&program, 2)).expect("first callback");
    let (mut second, second_monitor) =
        RealtimeCallback::new(&program, config(&program, 2)).expect("second callback");
    let mut first_initial = [7.0; 2];
    first.render_output(&mut first_initial);
    let mut second_initial = [7.0; 2];
    second.render_output(&mut second_initial);
    assert_eq!(first_initial, second_initial);

    let mut advanced = [7.0; 4];
    first.render_output(&mut advanced);
    assert_eq!(first_monitor.stats().frames, 6);
    assert_eq!(second_monitor.stats().frames, 2);
    first.reset();
    assert_eq!(first_monitor.stats(), linen::CallbackStats::default());
    let mut repeated = [7.0; 2];
    first.render_output(&mut repeated);
    assert_eq!(repeated, first_initial);
    assert_eq!(second_monitor.stats().frames, 2);
}

#[test]
fn spec_5_8_2_runtime_failure_zeroes_buffers_and_preserves_first_source_diagnostic() {
    let source = "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(480) / 0; render 1ms;";
    let program = compile_shared(source);
    let (mut callback, monitor) = RealtimeCallback::new(&program, config(&program, 3)).unwrap();
    let mut failed = [7.0; 7];
    callback.render_output(&mut failed);
    assert_eq!(failed, [0.0; 7]);
    let expected_error = CallbackError::Engine(VmRuntimeError::NonFiniteOutput { sample_index: 0 });
    assert_eq!(monitor.callback_error(), Some(expected_error));
    assert!(monitor.is_stop_requested());
    assert_eq!(monitor.stats().frames, 0);

    let mut subsequent = [7.0; 4];
    callback.render_output(&mut subsequent);
    assert_eq!(subsequent, [0.0; 4]);
    assert_eq!(monitor.callback_error(), Some(expected_error));

    let CallbackError::Engine(error) = expected_error else {
        unreachable!();
    };
    let diagnostic = linen::render::runtime_error_diagnostic(program.as_compiled(), error)
        .expect("the output error must retain its source diagnostic");
    assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(0));
    let primary = diagnostic.primary().span();
    assert_eq!(primary.source().index(), 0);
    let needle = "oscillators.sine(480) / 0";
    let start = source.find(needle).unwrap();
    assert_eq!(
        (primary.start(), primary.end()),
        (start, start + needle.len())
    );

    callback.reset();
    assert_eq!(monitor.callback_error(), None);
    let mut after_reset = [7.0; 1];
    callback.render_output(&mut after_reset);
    assert_eq!(after_reset, [0.0]);
    assert_eq!(monitor.callback_error(), Some(expected_error));
}

#[test]
fn spec_5_8_2_invalid_stereo_layout_is_terminal_until_reset_without_engine_dispatch() {
    let program = compile_shared("let out = stereo(0.5, -0.25); render 1ms;");
    let (mut callback, monitor) = RealtimeCallback::new(&program, config(&program, 2)).unwrap();
    let mut odd = [7.0; 3];
    callback.render_output(&mut odd);
    assert_eq!(odd, [0.0; 3]);
    assert_eq!(
        monitor.callback_error(),
        Some(CallbackError::InvalidInterleavedBlock { length: 3 })
    );
    assert_eq!(monitor.stats().frames, 0);

    callback.reset();
    let mut valid = [7.0; 2];
    callback.render_output(&mut valid);
    assert_eq!(valid, [0.5, -0.25]);
}

#[test]
fn spec_5_8_2_xrun_is_counted_and_continues_while_other_stream_errors_stop() {
    let program = compile_shared("let out = stereo(0.5, -0.25); render 1ms;");
    let (mut callback, monitor) = RealtimeCallback::new(&program, config(&program, 2)).unwrap();
    monitor.record_stream_error(cpal::Error::new(cpal::ErrorKind::Xrun));
    assert!(!monitor.is_stop_requested());
    let mut output = [7.0; 2];
    callback.render_output(&mut output);
    assert_eq!(output, [0.5, -0.25]);
    assert_eq!(monitor.stats().xruns, 1);
    assert_eq!(monitor.stats().underruns, 1);
    assert_eq!(monitor.stats().stream_errors, 1);

    monitor.record_stream_error(cpal::Error::new(cpal::ErrorKind::DeviceNotAvailable));
    assert!(monitor.is_stop_requested());
    assert!(monitor.has_fatal_stream_error());
    assert_eq!(monitor.stats().stream_errors, 2);
    assert_eq!(
        monitor.take_stream_error().map(|error| error.kind()),
        Some(cpal::ErrorKind::DeviceNotAvailable)
    );
}

#[test]
fn spec_5_8_1_owned_engine_repeats_source_aware_creation_checks() {
    let source = "let out = delay(0.25, 0.001); render 1ms;";
    let program = compile_shared(source);
    let error = program
        .create_owned_engine(EngineConfig {
            max_delay_buffer_bytes: 191,
            ..config(&program, 128)
        })
        .expect_err("48 stereo-independent delay frames require 192 bytes");
    let EngineCreateError::Diagnostic(diagnostic) = error else {
        panic!("owned creation must retain the delay diagnostic");
    };
    assert_eq!(diagnostic.code(), ErrorCode::DelayMemoryLimit);
    let start = source.find("0.001").unwrap();
    assert_eq!(diagnostic.primary().span().source().index(), 0);
    assert_eq!(
        (
            diagnostic.primary().span().start(),
            diagnostic.primary().span().end()
        ),
        (start, start + 5)
    );
    program
        .create_owned_engine(EngineConfig {
            max_delay_buffer_bytes: 192,
            ..config(&program, 128)
        })
        .expect("the exact delay budget must be accepted");

    let mismatch = program
        .create_owned_engine(EngineConfig {
            sample_rate: 44_100,
            ..config(&program, 128)
        })
        .expect_err("sample-rate mismatch must be rejected");
    assert_eq!(
        mismatch,
        EngineCreateError::SampleRateMismatch {
            program: 48_000,
            requested: 44_100,
        }
    );
    assert_eq!(
        RealtimeError::NoDefaultOutputDevice.code(),
        ErrorCode::RealtimeHost
    );
}

#[test]
fn spec_9_rt01_fake_device_matches_offline_engine_and_quarter_period_vector() {
    let program = compile_shared(include_str!("../fixtures/valid/stage-07e-rt-01.ln"));
    let partitions = [0, 1, 3, 64, 128, 256, 28];
    let frames: usize = partitions.iter().sum();
    assert_eq!(frames, 480);
    let expected = offline_engine_samples(&program, frames, 128);
    let (actual, stats) = fake_device_samples(&program, &partitions, 128);
    assert_eq!(actual, expected);
    assert_eq!(stats.frames, 480);
    assert_eq!(&actual[..2], &[0.0, 0.0]);
    let quarter_period = 25;
    let tolerance = 2e-5 + 2e-5 * 0.1_f32.abs();
    assert!((actual[quarter_period * 2] - 0.1).abs() <= tolerance);
    assert!((actual[quarter_period * 2 + 1] - 0.1).abs() <= tolerance);
}

#[test]
fn spec_6_2_realtime_error_preserves_engine_creation_diagnostic_codes() {
    let program = compile_shared("let out = 0.25; render 1ms;");
    let error = RealtimeDevice::default_output(
        &program,
        EngineConfig {
            sample_rate: 0,
            ..config(&program, 128)
        },
    )
    .expect_err("invalid sample rate must be rejected before device access");
    assert_eq!(error.code(), ErrorCode::InvalidRenderConfiguration);

    let cases = [
        (
            EngineCreateError::InvalidConfiguration(VmConfigError::InvalidSampleRate(0)),
            ErrorCode::InvalidRenderConfiguration,
        ),
        (
            EngineCreateError::SampleRateMismatch {
                program: 48_000,
                requested: 44_100,
            },
            ErrorCode::InvalidRenderConfiguration,
        ),
        (
            EngineCreateError::VmCreate(VmCreateError::InvalidConfiguration(
                VmConfigError::ZeroBlockSize,
            )),
            ErrorCode::InvalidRenderConfiguration,
        ),
        (
            EngineCreateError::VmCreate(VmCreateError::SizeOverflow),
            ErrorCode::RenderOverflow,
        ),
        (
            EngineCreateError::VmCreate(VmCreateError::DelayMemoryLimit {
                requested: 192,
                limit: 191,
            }),
            ErrorCode::DelayMemoryLimit,
        ),
        (
            EngineCreateError::VmCreate(VmCreateError::VmMemoryLimit {
                requested: 1_024,
                limit: 1_023,
            }),
            ErrorCode::VmMemoryLimit,
        ),
    ];
    for (error, expected) in cases {
        assert_eq!(RealtimeError::from(error).code(), expected);
    }

    let program = compile_shared("let out = delay(0.25, 0.001); render 1ms;");
    let error = program
        .create_owned_engine(EngineConfig {
            max_delay_buffer_bytes: 191,
            ..config(&program, 128)
        })
        .expect_err("the delay diagnostic fixture must exceed its explicit budget");
    assert_eq!(
        RealtimeError::from(error).code(),
        ErrorCode::DelayMemoryLimit
    );
}

#[test]
fn spec_4_8_7_check_failed_realtime_round_trip_preserves_error_and_origin() {
    let source = "let validation = ensure(false); let out = 0; render 1ms;";
    let program = compile_shared(source);
    let (mut callback, monitor) = RealtimeCallback::new(&program, config(&program, 3)).unwrap();
    let mut failed = [7.0; 7];
    callback.render_output(&mut failed);
    assert_eq!(failed, [0.0; 7]);

    let expected_error = monitor
        .callback_error()
        .expect("Ensure must fail the callback");
    let CallbackError::Engine(VmRuntimeError::CheckFailed {
        sample_index: 0, ..
    }) = expected_error
    else {
        panic!("the callback must preserve CheckFailed");
    };
    assert!(monitor.is_stop_requested());
    assert_eq!(monitor.stats().frames, 0);

    let mut subsequent = [7.0; 4];
    callback.render_output(&mut subsequent);
    assert_eq!(subsequent, [0.0; 4]);
    assert_eq!(monitor.callback_error(), Some(expected_error));

    let CallbackError::Engine(error) = expected_error else {
        unreachable!();
    };
    let diagnostic = linen::render::runtime_error_diagnostic(program.as_compiled(), error)
        .expect("CheckFailed must retain its source diagnostic");
    assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(0));
    let primary = diagnostic.primary().span();
    let needle = "ensure(false)";
    let start = source.find(needle).unwrap();
    assert_eq!(
        (primary.source().index(), primary.start(), primary.end()),
        (0, start, start + needle.len())
    );

    callback.reset();
    assert_eq!(monitor.callback_error(), None);
    let mut after_reset = [7.0; 1];
    callback.render_output(&mut after_reset);
    assert_eq!(after_reset, [0.0]);
    assert_eq!(monitor.callback_error(), Some(expected_error));
}

#[test]
fn spec_9_stage8a_fake_realtime_adsr_matches_offline_and_independent_samples() {
    let program = Arc::new(
        common::compile_executable_with_stdlib(
            include_str!("../fixtures/valid/stage-08a/one-note.ln"),
            RenderConfig {
                sample_rate: 8192,
                block_size: 256,
                ..RenderConfig::default()
            },
        )
        .result
        .expect("the realtime ADSR source must compile"),
    );
    let mut adsr = envelope_reference::Adsr::new();
    let mut carrier = native_reference::SawPolyblep::new();
    let expected: Vec<f32> = (0..8192)
        .map(|frame| {
            let envelope = adsr
                .next_sample(
                    frame % 4096 < 1024,
                    envelope_reference::Parameters {
                        attack: 0.03125,
                        decay: 0.0625,
                        sustain: 0.5,
                        release: 0.03125,
                    },
                    8192,
                )
                .unwrap();
            carrier.next_sample(440.0, 8192).unwrap() * envelope * 0.2
        })
        .collect();

    let offline = offline_engine_samples(&program, 8192, 256);
    common::assert_bitwise(&offline, &expected);
    let partitions = vec![256; 32];
    let (actual, stats) = fake_device_samples(&program, &partitions, 256);
    common::assert_bitwise(&actual, &expected);
    assert_eq!(stats.frames, 8192);
    assert_eq!(stats.callbacks, 32);
}
