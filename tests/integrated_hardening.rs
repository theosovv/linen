mod common;

#[path = "../test-support/reference/event/audio.rs"]
mod audio;
#[path = "../test-support/reference/event/control.rs"]
mod control;
#[allow(dead_code)]
#[path = "../test-support/reference/envelope.rs"]
mod envelope;
#[path = "../test-support/reference/native.rs"]
mod native;
#[allow(dead_code)]
#[path = "../test-support/reference/pm.rs"]
mod pm;

use std::collections::BTreeMap;
use std::sync::Arc;

use linen::kernel::{FrameKernel, FrameKernelIr, KernelCreateError, KernelMemoryRequirements};
use linen::vm::{VmConfig, VmCreateError, VmRuntimeError};
use linen::{
    CompileConfig, EngineConfig, ErrorCode, EventConfig, EventScalar, EventTrace,
    ExecutableProgram, OfflineEventInput, OptimizationLevel, QueueId, RealtimeCallback,
    RenderConfig,
};

const SOURCE: &str = include_str!("../fixtures/valid/stage-08c8-event-audio-stress.ln");
const FRAMES: usize = 4801;
const TRACE_CAPACITY: usize = 256;

struct Execution {
    samples: Vec<f32>,
    trace: EventTrace,
}

fn compile(optimization: OptimizationLevel) -> ExecutableProgram {
    linen::compile_executable_modules(
        &common::stdlib_sources("input.ln", SOURCE),
        CompileConfig {
            optimization,
            ..CompileConfig::default()
        },
        RenderConfig {
            sample_rate: 48_000,
            block_size: 128,
            ..RenderConfig::default()
        },
    )
    .unwrap()
    .result
    .expect("8C.8 integrated source must compile")
}

fn event_config(trace_capacity: Option<usize>) -> EventConfig {
    EventConfig {
        trace_capacity,
        ..EventConfig::default()
    }
}

fn expected() -> Vec<f32> {
    audio::event_audio_stress_samples(FRAMES, 48_000)
}

fn render_samples(
    frames: usize,
    partitions: &[usize],
    mut render: impl FnMut(&mut [f32]),
) -> Vec<f32> {
    let maximum = partitions.iter().copied().max().unwrap_or(1);
    let mut scratch = vec![0.0; maximum];
    let mut samples = Vec::with_capacity(frames);
    let mut partition = 0;
    while samples.len() < frames {
        let count = partitions[partition % partitions.len()].min(frames - samples.len());
        if count != 0 {
            render(&mut scratch[..count]);
            samples.extend_from_slice(&scratch[..count]);
        }
        partition += 1;
    }
    samples
}

fn render_vm(
    program: &ExecutableProgram,
    partitions: &[usize],
    trace_capacity: Option<usize>,
) -> Execution {
    let block_size = partitions.iter().copied().max().unwrap_or(1);
    let mut engine = program
        .create_engine_with_event_config(
            EngineConfig {
                sample_rate: 48_000,
                block_size,
                ..EngineConfig::default()
            },
            &event_config(trace_capacity),
        )
        .expect("VM integrated engine creation must succeed");
    let mut input = OfflineEventInput::default();
    let samples = render_samples(FRAMES, partitions, |output| {
        engine
            .render_with_events_into(&mut input, output)
            .expect("VM integrated render must succeed");
    });
    Execution {
        samples,
        trace: engine.event_trace().unwrap().clone(),
    }
}

fn render_safe(
    program: &ExecutableProgram,
    partitions: &[usize],
    trace_capacity: Option<usize>,
) -> Execution {
    let block_size = partitions.iter().copied().max().unwrap_or(1);
    let ir = FrameKernelIr::lower(&program.as_compiled().bytecode).expect("kernel lowering");
    let mut kernel = FrameKernel::new_with_event_config(
        &ir,
        VmConfig {
            sample_rate: 48_000,
            block_size,
            ..VmConfig::default()
        },
        &event_config(trace_capacity),
    )
    .expect("safe integrated kernel creation must succeed");
    let mut input = OfflineEventInput::default();
    let samples = render_samples(FRAMES, partitions, |output| {
        kernel
            .render_with_events_into(&mut input, output)
            .expect("safe integrated render must succeed");
    });
    Execution {
        samples,
        trace: kernel.event_state().trace().clone(),
    }
}

fn assert_expected_trace(trace: &EventTrace) {
    let counts = trace
        .records()
        .iter()
        .fold(BTreeMap::new(), |mut counts, record| {
            *counts.entry(record.at).or_insert(0_usize) += 1;
            counts
        });
    assert_eq!(counts, BTreeMap::from([(0, 3), (4800, 3)]));

    let note_ons: Vec<_> = trace
        .records()
        .iter()
        .filter(|record| record.payload().len() == 5 && record.payload()[0] == EventScalar::U64(0))
        .collect();
    assert_eq!(note_ons.len(), 2);
    for (index, (id, frequency, velocity)) in
        [(1, 440.0, 0.8), (2, 660.0, 0.7)].into_iter().enumerate()
    {
        let payload = note_ons[index].payload();
        assert_eq!(payload[1], EventScalar::U64(id));
        assert_eq!(payload[2], EventScalar::sig(frequency));
        assert_eq!(payload[3], EventScalar::sig(velocity));
    }
}

fn assert_reset_and_two_engines(program: &ExecutableProgram, expected: &[f32]) {
    let config = EngineConfig {
        sample_rate: 48_000,
        block_size: 128,
        ..EngineConfig::default()
    };
    let mut first = program
        .create_engine_with_event_config(config, &event_config(Some(TRACE_CAPACITY)))
        .unwrap();
    let mut second = program
        .create_engine_with_event_config(config, &event_config(Some(TRACE_CAPACITY)))
        .unwrap();
    let mut first_input = OfflineEventInput::default();
    let mut second_input = OfflineEventInput::default();
    let mut first_samples = Vec::with_capacity(FRAMES);
    let mut second_samples = Vec::with_capacity(FRAMES);
    let mut scratch = [0.0; 128];
    for _ in 0..2 {
        first_samples.clear();
        second_samples.clear();
        while first_samples.len() < FRAMES {
            let count = (FRAMES - first_samples.len()).min(128);
            first
                .render_with_events_into(&mut first_input, &mut scratch[..count])
                .unwrap();
            second
                .render_with_events_into(&mut second_input, &mut scratch[..count])
                .unwrap();
            first_samples.extend_from_slice(&scratch[..count]);
            second_samples.extend_from_slice(&scratch[..count]);
        }
        common::assert_bitwise(&first_samples, expected);
        common::assert_bitwise(&second_samples, expected);
        assert_eq!(
            first.event_trace().unwrap().records(),
            second.event_trace().unwrap().records()
        );
        first.reset();
        second.reset();
        first_input.reset();
        second_input.reset();
    }
}

#[test]
fn spec_4_11_event_audio_stress_matches_independent_audio_trace_and_execution_matrix() {
    let expected = expected();
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let program = compile(optimization);
        let full = render_vm(&program, &[128], Some(TRACE_CAPACITY));
        common::assert_bitwise(&full.samples, &expected);
        assert_expected_trace(&full.trace);

        for partitions in [
            &[1][..],
            &[3][..],
            &[64][..],
            &[127][..],
            &[128][..],
            &[256][..],
            &[1, 3, 2, 5, 0, 4][..],
        ] {
            let vm = render_vm(&program, partitions, Some(TRACE_CAPACITY));
            common::assert_bitwise(&vm.samples, &expected);
            assert_eq!(vm.trace.records(), full.trace.records());
            let safe = render_safe(&program, partitions, Some(TRACE_CAPACITY));
            common::assert_bitwise(&safe.samples, &expected);
            assert_eq!(safe.trace.records(), full.trace.records());
        }

        assert_reset_and_two_engines(&program, &expected);

        let mut stripped = program.clone();
        stripped.strip_debug_info();
        let stripped = render_vm(&stripped, &[3], Some(TRACE_CAPACITY));
        common::assert_bitwise(&stripped.samples, &expected);
        assert_eq!(stripped.trace.records(), full.trace.records());

        for capacity in [None, Some(0), Some(4)] {
            let bounded = render_vm(&program, &[128], capacity);
            common::assert_bitwise(&bounded.samples, &expected);
            let prefix = &full.trace.records()[..bounded.trace.records().len()];
            assert_eq!(bounded.trace.records(), prefix);
        }

        let realtime_program = Arc::new(program);
        let (mut callback, _monitor) = RealtimeCallback::new(
            &realtime_program,
            EngineConfig {
                sample_rate: 48_000,
                block_size: 128,
                ..EngineConfig::default()
            },
        )
        .unwrap();
        let mut actual = vec![0.0; FRAMES];
        callback.render_output(&mut actual);
        common::assert_bitwise(&actual, &expected);
    }
}

fn restart_at_zero() -> Vec<EventScalar> {
    vec![EventScalar::U64(2), EventScalar::U64(0)]
}

#[test]
fn spec_4_11_event_audio_stress_late_diagnostic_rolls_back_and_resets() {
    let program = compile(OptimizationLevel::Baseline);
    let mut engine = program
        .create_engine_with_event_config(
            EngineConfig {
                sample_rate: 48_000,
                block_size: 1,
                ..EngineConfig::default()
            },
            &event_config(Some(TRACE_CAPACITY)),
        )
        .unwrap();
    let mut input = OfflineEventInput::default();
    input.push(QueueId::new(0), 10, restart_at_zero()).unwrap();
    let mut sample = [0.0];
    for _ in 0..10 {
        engine
            .render_with_events_into(&mut input, &mut sample)
            .unwrap();
    }
    let before_failure = engine.event_trace().unwrap().clone();
    let error = engine
        .render_with_events_into(&mut input, &mut sample)
        .expect_err("past Restart must fail at the integrated frame");
    let diagnostic = linen::render::runtime_error_diagnostic(program.as_compiled(), error).unwrap();
    assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(10));
    assert_eq!(diagnostic.primary().span().source().index(), 8);
    common::assert_primary(
        include_str!("../stdlib/sequencers.ln"),
        &diagnostic,
        "ensure(start >= clock)",
    );
    assert_eq!(engine.sample_index(), 10);
    assert_eq!(
        engine.event_trace().unwrap().records(),
        before_failure.records()
    );
    assert!(matches!(
        engine.render_with_events_into(&mut input, &mut sample),
        Err(VmRuntimeError::Poisoned)
    ));

    input.clear();
    engine.reset();
    let actual = render_samples(FRAMES, &[1], |output| {
        engine
            .render_with_events_into(&mut input, output)
            .expect("integrated render after reset must succeed");
    });
    common::assert_bitwise(&actual, &expected());

    let ir = FrameKernelIr::lower(&program.as_compiled().bytecode).unwrap();
    let mut kernel = FrameKernel::new_with_event_config(
        &ir,
        VmConfig {
            sample_rate: 48_000,
            block_size: 1,
            ..VmConfig::default()
        },
        &event_config(Some(TRACE_CAPACITY)),
    )
    .unwrap();
    let mut input = OfflineEventInput::default();
    input.push(QueueId::new(0), 10, restart_at_zero()).unwrap();
    for _ in 0..10 {
        kernel
            .render_with_events_into(&mut input, &mut sample)
            .unwrap();
    }
    let error = kernel
        .render_with_events_into(&mut input, &mut sample)
        .expect_err("safe past Restart must fail");
    let error = kernel.map_runtime_error(error);
    let safe_diagnostic =
        linen::render::runtime_error_diagnostic(program.as_compiled(), error).unwrap();
    assert_eq!(safe_diagnostic, diagnostic);
}

#[test]
fn spec_4_11_event_audio_stress_has_exact_and_over_resource_limits() {
    let program = compile(OptimizationLevel::Baseline);
    let event_bytes = program.as_compiled().ir.event_memory_bytes;
    assert!(event_bytes > 0);
    program
        .create_engine(EngineConfig {
            sample_rate: 48_000,
            block_size: 128,
            max_event_memory_bytes: event_bytes,
            max_delay_buffer_bytes: 48 * size_of::<f32>(),
            ..EngineConfig::default()
        })
        .expect("exact integrated event/delay budgets must succeed");
    assert!(matches!(
        program.create_engine(EngineConfig {
            sample_rate: 48_000,
            block_size: 128,
            max_event_memory_bytes: event_bytes - 1,
            ..EngineConfig::default()
        }),
        Err(linen::EngineCreateError::VmCreate(VmCreateError::EventMemoryLimit {
            requested,
            limit,
        })) if requested == event_bytes && limit == event_bytes - 1
    ));
    let error = program
        .create_engine(EngineConfig {
            sample_rate: 48_000,
            block_size: 128,
            max_delay_buffer_bytes: 48 * size_of::<f32>() - 1,
            ..EngineConfig::default()
        })
        .expect_err("over-limit integrated delay must fail");
    let linen::EngineCreateError::Diagnostic(diagnostic) = error else {
        panic!("Engine delay validation must retain its source diagnostic");
    };
    assert_eq!(diagnostic.code(), ErrorCode::DelayMemoryLimit);
    let primary = diagnostic.primary().span();
    let start = SOURCE.rfind("0.001").unwrap();
    assert_eq!(primary.source().index(), 0);
    assert_eq!((primary.start(), primary.end()), (start, start + 5));

    let ir = FrameKernelIr::lower(&program.as_compiled().bytecode).unwrap();
    let config = VmConfig {
        sample_rate: 48_000,
        block_size: 128,
        ..VmConfig::default()
    };
    let required = KernelMemoryRequirements::for_ir(&ir, config).unwrap();
    assert_eq!(required.delay_bytes, 48 * size_of::<f32>());
    FrameKernel::new(
        &ir,
        VmConfig {
            max_vm_memory_bytes: required.working_bytes,
            max_delay_buffer_bytes: required.delay_bytes,
            max_event_memory_bytes: event_bytes,
            ..config
        },
    )
    .expect("exact safe integrated resources must succeed");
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
        Err(KernelCreateError::DelayMemoryLimit {
            requested: 192,
            limit: 191
        })
    ));
    assert!(matches!(
        FrameKernel::new(
            &ir,
            VmConfig {
                max_event_memory_bytes: event_bytes - 1,
                ..config
            }
        ),
        Err(KernelCreateError::EventMemoryLimit { requested, limit })
            if requested == event_bytes && limit == event_bytes - 1
    ));
}
