mod common;

#[path = "../../../test-support/reference/event/audio.rs"]
mod audio;
#[path = "../../../test-support/reference/event/control.rs"]
mod control;
#[allow(dead_code)]
#[path = "../../../test-support/reference/envelope.rs"]
mod envelope;
#[path = "../../../test-support/reference/native.rs"]
mod native;
#[allow(dead_code)]
#[path = "../../../test-support/reference/pm.rs"]
mod pm;

use std::collections::BTreeMap;
use std::sync::Arc;

use linen::kernel::KernelCreateError;
use linen::module::ModuleSourceSet;
use linen::vm::VmRuntimeError;
use linen::{
    CompileConfig, EngineConfig, ErrorCode, EventConfig, EventScalar, EventTrace,
    ExecutableProgram, OfflineEventInput, OptimizationLevel, QueueId, RealtimeCallback,
    RenderConfig,
};
use linen_frame_kernel_cranelift::{
    CompiledError, CreateError, ExecutionBackend, create_engine_with_backend_and_event_config,
    create_owned_engine_with_backend,
};

const SOURCE: &str = include_str!("../../../fixtures/valid/stage-08c8-event-audio-stress.ln");
const FRAMES: usize = 4801;

fn sources() -> ModuleSourceSet {
    let mut sources = ModuleSourceSet::new("input.ln", SOURCE).unwrap();
    for (path, module) in [
        (
            "stdlib/constants.ln",
            include_str!("../../../stdlib/constants.ln"),
        ),
        (
            "stdlib/mixing.ln",
            include_str!("../../../stdlib/mixing.ln"),
        ),
        (
            "stdlib/events.ln",
            include_str!("../../../stdlib/events.ln"),
        ),
        ("stdlib/notes.ln", include_str!("../../../stdlib/notes.ln")),
        (
            "stdlib/automation.ln",
            include_str!("../../../stdlib/automation.ln"),
        ),
        (
            "stdlib/sequencers.ln",
            include_str!("../../../stdlib/sequencers.ln"),
        ),
        (
            "stdlib/oscillators.ln",
            include_str!("../../../stdlib/oscillators.ln"),
        ),
        (
            "stdlib/filters.ln",
            include_str!("../../../stdlib/filters.ln"),
        ),
        (
            "stdlib/envelopes.ln",
            include_str!("../../../stdlib/envelopes.ln"),
        ),
        (
            "stdlib/random.ln",
            include_str!("../../../stdlib/random.ln"),
        ),
    ] {
        sources.add_module(path, module).unwrap();
    }
    sources
}

fn compile(optimization: OptimizationLevel) -> ExecutableProgram {
    linen::compile_executable_modules(
        &sources(),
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
    .expect("8C.8 compiled integrated source must compile")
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

struct Execution {
    samples: Vec<f32>,
    trace: EventTrace,
}

fn render_compiled(
    program: &ExecutableProgram,
    partitions: &[usize],
    trace_capacity: Option<usize>,
) -> Execution {
    let block_size = partitions.iter().copied().max().unwrap_or(1);
    let mut engine = create_engine_with_backend_and_event_config(
        program,
        EngineConfig {
            sample_rate: 48_000,
            block_size,
            ..EngineConfig::default()
        },
        ExecutionBackend::Cranelift,
        &event_config(trace_capacity),
    )
    .expect("compiled integrated engine creation must succeed");
    let mut input = OfflineEventInput::default();
    let mut scratch = vec![0.0; block_size];
    let mut samples = Vec::with_capacity(FRAMES);
    let mut partition = 0;
    while samples.len() < FRAMES {
        let count = partitions[partition % partitions.len()].min(FRAMES - samples.len());
        if count != 0 {
            engine
                .render_with_events_into(&mut input, &mut scratch[..count])
                .expect("compiled integrated render must succeed");
            samples.extend_from_slice(&scratch[..count]);
        }
        partition += 1;
    }
    Execution {
        samples,
        trace: engine.event_trace().unwrap().clone(),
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
    for (index, id) in [1, 2].into_iter().enumerate() {
        assert_eq!(note_ons[index].payload()[1], EventScalar::U64(id));
    }
}

#[test]
fn spec_4_11_compiled_event_audio_stress_matches_independent_execution_matrix() {
    let expected = expected();
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let program = compile(optimization);
        let full = render_compiled(&program, &[128], Some(256));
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
            let execution = render_compiled(&program, partitions, Some(256));
            common::assert_bitwise(&execution.samples, &expected);
            assert_eq!(execution.trace.records(), full.trace.records());
        }

        let bounded = render_compiled(&program, &[3], Some(4));
        common::assert_bitwise(&bounded.samples, &expected);
        assert_eq!(bounded.trace.records(), &full.trace.records()[..4]);

        let mut stripped = program.clone();
        stripped.strip_debug_info();
        let stripped = render_compiled(&stripped, &[3], Some(256));
        common::assert_bitwise(&stripped.samples, &expected);

        let realtime_program = Arc::new(program);
        let owned = create_owned_engine_with_backend(
            &realtime_program,
            EngineConfig {
                sample_rate: 48_000,
                block_size: 128,
                ..EngineConfig::default()
            },
            ExecutionBackend::Cranelift,
        )
        .unwrap();
        let (mut callback, _monitor) = RealtimeCallback::from_engine(owned).unwrap();
        let mut actual = vec![0.0; FRAMES];
        callback.render_output(&mut actual);
        common::assert_bitwise(&actual, &expected);
    }
}

#[test]
fn spec_4_11_compiled_event_audio_stress_preserves_late_diagnostic_and_resources() {
    let program = compile(OptimizationLevel::Baseline);
    let mut engine = create_engine_with_backend_and_event_config(
        &program,
        EngineConfig {
            sample_rate: 48_000,
            block_size: 1,
            ..EngineConfig::default()
        },
        ExecutionBackend::Cranelift,
        &event_config(Some(256)),
    )
    .unwrap();
    let mut input = OfflineEventInput::default();
    input
        .push(
            QueueId::new(0),
            10,
            vec![EventScalar::U64(2), EventScalar::U64(0)],
        )
        .unwrap();
    let mut sample = [0.0];
    for _ in 0..10 {
        engine
            .render_with_events_into(&mut input, &mut sample)
            .unwrap();
    }
    let before_failure = engine.event_trace().unwrap().clone();
    let error = engine
        .render_with_events_into(&mut input, &mut sample)
        .expect_err("compiled past Restart must fail");
    let diagnostic = linen::render::runtime_error_diagnostic(program.as_compiled(), error).unwrap();
    assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(10));
    let primary = diagnostic.primary().span();
    let source = include_str!("../../../stdlib/sequencers.ln");
    let start = source.find("ensure(start >= clock)").unwrap();
    assert_eq!(primary.source().index(), 8);
    assert_eq!((primary.start(), primary.end()), (start, start + 22));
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
    let mut actual = Vec::with_capacity(FRAMES);
    for _ in 0..FRAMES {
        engine
            .render_with_events_into(&mut input, &mut sample)
            .unwrap();
        actual.push(sample[0]);
    }
    common::assert_bitwise(&actual, &expected());

    let event_bytes = program.as_compiled().ir.event_memory_bytes;
    create_engine_with_backend_and_event_config(
        &program,
        EngineConfig {
            sample_rate: 48_000,
            block_size: 128,
            max_event_memory_bytes: event_bytes,
            max_delay_buffer_bytes: 192,
            ..EngineConfig::default()
        },
        ExecutionBackend::Cranelift,
        &EventConfig::default(),
    )
    .expect("exact compiled integrated resources must succeed");
    assert!(matches!(
        create_engine_with_backend_and_event_config(
            &program,
            EngineConfig {
                sample_rate: 48_000,
                block_size: 128,
                max_event_memory_bytes: event_bytes - 1,
                ..EngineConfig::default()
            },
            ExecutionBackend::Cranelift,
            &EventConfig::default(),
        ),
        Err(CreateError::Compiled(CompiledError::Create(
            KernelCreateError::EventMemoryLimit { requested, limit }
        ))) if requested == event_bytes && limit == event_bytes - 1
    ));
    assert!(matches!(
        create_engine_with_backend_and_event_config(
            &program,
            EngineConfig {
                sample_rate: 48_000,
                block_size: 128,
                max_delay_buffer_bytes: 191,
                ..EngineConfig::default()
            },
            ExecutionBackend::Cranelift,
            &EventConfig::default(),
        ),
        Err(CreateError::Compiled(CompiledError::Create(
            KernelCreateError::DelayMemoryLimit {
                requested: 192,
                limit: 191,
            }
        )))
    ));
}
