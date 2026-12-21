use linen::module::ModuleSourceSet;
use linen::{
    CompileConfig, EngineConfig, EventConfig, EventPolicy, EventPolicyEntry, EventPolicyReason,
    EventScalar, OfflineEventInput, QueueId, RenderConfig,
};
use linen_frame_kernel_cranelift::{
    CompiledError, ExecutionBackend, create_engine_with_backend_and_event_config,
};

const RATE: u32 = 8_000;

fn compile(source: &str) -> linen::ExecutableProgram {
    linen::compile_executable_modules(
        &ModuleSourceSet::new("input.ln", source).unwrap(),
        CompileConfig::default(),
        RenderConfig {
            sample_rate: RATE,
            block_size: 2,
            ..RenderConfig::default()
        },
    )
    .expect("render config")
    .result
    .expect("current event source must compile")
}

fn render(
    program: &linen::ExecutableProgram,
    config: &EventConfig,
    input: &mut OfflineEventInput,
    block_size: usize,
) -> (Vec<f32>, linen::EventTrace, linen::EventReport) {
    let mut engine = create_engine_with_backend_and_event_config(
        program,
        EngineConfig {
            sample_rate: RATE,
            block_size,
            ..EngineConfig::default()
        },
        ExecutionBackend::Cranelift,
        config,
    )
    .expect("compiled event Engine must be created");
    let frames = program.as_compiled().typed.render.render_samples as usize;
    let mut samples = Vec::with_capacity(frames);
    let mut scratch = vec![0.0; block_size];
    while samples.len() < frames {
        let count = (frames - samples.len()).min(block_size);
        engine
            .render_with_events_into(input, &mut scratch[..count])
            .expect("compiled event render must succeed");
        samples.extend_from_slice(&scratch[..count]);
    }
    (
        samples,
        engine.event_trace().expect("compiled event trace").clone(),
        engine
            .event_report()
            .expect("compiled event report")
            .clone(),
    )
}

#[test]
fn spec_4_11_compiled_host_input_emit_and_trace_match_analytic_samples() {
    let program = compile(
        "event input notes: Events<Sig, 2>;\nevent output control: Events<Sig, 4>;\nlet input_sum: Sig = fold_events(notes, 0.0, (state, occurrence) => state + occurrence.payload);\nlet first = emit(control, 1.0);\nlet second = emit(control, 2.0);\nlet emitted_sum: Sig = fold_events(control, 0.0, (state, occurrence) => state + occurrence.payload);\nlet out = input_sum + emitted_sum;\nrender 0.5ms;",
    );
    let config = EventConfig {
        trace_capacity: Some(10),
        ..EventConfig::default()
    };
    let mut input = OfflineEventInput::with_capacity(2);
    input
        .push(QueueId::new(0), 0, vec![EventScalar::sig(0.5)])
        .unwrap();
    input
        .push(QueueId::new(0), 2, vec![EventScalar::sig(1.5)])
        .unwrap();
    let (samples, trace, _) = render(&program, &config, &mut input, 3);
    assert_eq!(samples, [3.5, 3.0, 4.5, 3.0]);
    assert_eq!(trace.records().len(), 10);
    let expected_sequences = [0, 0, 1, 2, 3, 1, 4, 5, 6, 7];
    for (record, sequence) in trace.records().iter().zip(expected_sequences) {
        assert_eq!(record.sequence, sequence);
    }
}

#[test]
fn spec_4_11_compiled_emit_drop_executes_selected_typed_disposition_arm() {
    let program = compile(
        "event output control: Events<Sig, 1>;\nlet first = emit(control, 3.0);\nlet second = emit(control, 9.0);\nlet accepted: Sig = fold_events(control, 0.0, (state, occurrence) => state + occurrence.payload);\nlet dropped: Sig = match second.disposition {\n  | Current => 0.0,\n  | Dropped { reason } => match reason {\n    | CurrentOverflow => 1.0,\n    | Late => 2.0,\n    | OutOfOrder => 3.0,\n    | PendingOverflow => 4.0,\n  },\n  | Pending => 5.0,\n  | Clamped { reason, original_at } => 6.0,\n};\nlet out = accepted + dropped;\nrender 0.125ms;",
    );
    let config = EventConfig {
        policies: vec![EventPolicyEntry {
            queue: QueueId::new(0),
            reason: EventPolicyReason::CurrentOverflow,
            policy: EventPolicy::Drop,
        }],
        trace_capacity: Some(1),
        ..EventConfig::default()
    };
    let (samples, trace, report) = render(&program, &config, &mut OfflineEventInput::default(), 1);
    assert_eq!(samples, [4.0]);
    assert_eq!(trace.records().len(), 1);
    assert_eq!(
        report
            .get(QueueId::new(0), EventPolicyReason::CurrentOverflow)
            .unwrap()
            .counters
            .dropped_count,
        1
    );
}

#[test]
fn spec_4_11_compiled_late_out_of_order_and_capacity_policies_match_report() {
    let program = compile(
        "event input notes: Events<Sig, 2>;\nlet out: Sig = fold_events(notes, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.5ms;",
    );
    let config = EventConfig {
        policies: vec![
            EventPolicyEntry {
                queue: QueueId::new(0),
                reason: EventPolicyReason::Late,
                policy: EventPolicy::Clamp,
            },
            EventPolicyEntry {
                queue: QueueId::new(0),
                reason: EventPolicyReason::OutOfOrder,
                policy: EventPolicy::Clamp,
            },
            EventPolicyEntry {
                queue: QueueId::new(0),
                reason: EventPolicyReason::CurrentOverflow,
                policy: EventPolicy::Drop,
            },
        ],
        trace_capacity: Some(4),
        ..EventConfig::default()
    };
    let mut input = OfflineEventInput::with_capacity(5);
    input
        .push(QueueId::new(0), 2, vec![EventScalar::sig(1.0)])
        .unwrap();
    let mut engine = create_engine_with_backend_and_event_config(
        &program,
        EngineConfig {
            sample_rate: RATE,
            block_size: 1,
            ..EngineConfig::default()
        },
        ExecutionBackend::Cranelift,
        &config,
    )
    .unwrap();
    let mut sample = [0.0];
    engine
        .render_with_events_into(&mut input, &mut sample)
        .unwrap();
    for (at, value) in [(0, 4.0), (1, 2.0), (2, 8.0), (2, 16.0)] {
        input
            .push(QueueId::new(0), at, vec![EventScalar::sig(value)])
            .unwrap();
    }
    let mut samples = Vec::new();
    for _ in 0..3 {
        engine
            .render_with_events_into(&mut input, &mut sample)
            .unwrap();
        samples.push(sample[0]);
    }
    assert_eq!(samples, [6.0, 9.0, 0.0]);
    let report = engine.event_report().unwrap();
    for reason in [
        EventPolicyReason::Late,
        EventPolicyReason::OutOfOrder,
        EventPolicyReason::CurrentOverflow,
    ] {
        let counters = report.get(QueueId::new(0), reason).unwrap().counters;
        match reason {
            EventPolicyReason::CurrentOverflow => assert_eq!(counters.dropped_count, 1),
            _ => assert_eq!(counters.clamped_count, 1),
        }
    }
}

#[test]
fn spec_4_11_compiled_mutation_failure_rolls_back_trace_and_reset_replays_ids() {
    let program = compile(
        "event output control: Events<Sig, 2>;\nlet first = emit(control, 1.0);\nlet second = emit(control, 2.0);\nlet out: Sig = fold_events(control, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.125ms;",
    );
    let config = EventConfig {
        max_event_mutations_per_frame: 1,
        trace_capacity: Some(2),
        ..EventConfig::default()
    };
    let mut engine = create_engine_with_backend_and_event_config(
        &program,
        EngineConfig {
            sample_rate: RATE,
            block_size: 1,
            ..EngineConfig::default()
        },
        ExecutionBackend::Cranelift,
        &config,
    )
    .unwrap();
    let error = engine
        .render_with_events_into(&mut OfflineEventInput::default(), &mut [0.0])
        .expect_err("second emit must exceed mutation budget");
    let linen::EngineRuntimeError::Event(event) = error else {
        panic!("expected compiled mutation error")
    };
    assert_eq!(event.code(), linen::ErrorCode::MutationLimit);
    assert!(engine.event_trace().unwrap().records().is_empty());
    assert_eq!(engine.sample_index(), 0);
    assert!(matches!(
        engine.render_into(&mut [0.0]),
        Err(linen::EngineRuntimeError::Poisoned)
    ));
}

#[test]
fn spec_4_11_compiled_reset_replay_matches_fresh_trace() {
    let program = compile(
        "event input notes: Events<Sig, 1>;\nevent output control: Events<Sig, 2>;\nlet copied = each_events(notes, (occurrence) => emit(control, occurrence.payload));\nlet extra = emit(control, 1.0);\nlet out: Sig = fold_events(control, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.25ms;",
    );
    let config = EventConfig {
        trace_capacity: Some(3),
        ..EventConfig::default()
    };
    let mut engine = create_engine_with_backend_and_event_config(
        &program,
        EngineConfig {
            sample_rate: RATE,
            block_size: 2,
            ..EngineConfig::default()
        },
        ExecutionBackend::Cranelift,
        &config,
    )
    .unwrap();
    let mut input = OfflineEventInput::with_capacity(1);
    input
        .push(QueueId::new(0), 0, vec![EventScalar::sig(2.0)])
        .unwrap();
    let mut samples = [0.0; 2];
    engine
        .render_with_events_into(&mut input, &mut samples)
        .unwrap();
    assert_eq!(samples, [3.0, 1.0]);
    let first_trace = engine.event_trace().unwrap().clone();
    engine.reset();
    input.reset();
    engine
        .render_with_events_into(&mut input, &mut samples)
        .unwrap();
    assert_eq!(samples, [3.0, 1.0]);
    assert_eq!(
        engine.event_trace().unwrap().records(),
        first_trace.records()
    );
}

#[test]
fn spec_4_11_compiled_required_partitions_preserve_audio_and_trace() {
    let program = compile(
        "event input notes: Events<Sig, 2>;\nevent output control: Events<Sig, 4>;\nlet input_sum: Sig = fold_events(notes, 0.0, (state, occurrence) => state + occurrence.payload);\nlet first = emit(control, 1.0);\nlet second = emit(control, 2.0);\nlet emitted_sum: Sig = fold_events(control, 0.0, (state, occurrence) => state + occurrence.payload);\nlet out = input_sum + emitted_sum;\nrender 0.5ms;",
    );
    let config = EventConfig {
        trace_capacity: Some(10),
        ..EventConfig::default()
    };
    for block_size in [1, 3, 64, 127, 128, 256] {
        let mut input = OfflineEventInput::with_capacity(2);
        input
            .push(QueueId::new(0), 0, vec![EventScalar::sig(0.5)])
            .unwrap();
        input
            .push(QueueId::new(0), 2, vec![EventScalar::sig(1.5)])
            .unwrap();
        let (samples, trace, _) = render(&program, &config, &mut input, block_size);
        assert_eq!(samples, [3.5, 3.0, 4.5, 3.0]);
        assert_eq!(trace.records().len(), 10);
        let expected_sequences = [0, 0, 1, 2, 3, 1, 4, 5, 6, 7];
        for (record, sequence) in trace.records().iter().zip(expected_sequences) {
            assert_eq!(record.sequence, sequence);
        }
    }
}

#[test]
fn spec_4_11_compiled_event_memory_limit_is_exact_and_checked() {
    let program = compile(
        "event output control: Events<Sig, 1>;\nlet emitted = emit(control, 1.0);\nlet out: Sig = fold_events(control, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.125ms;",
    );
    let bytes = program.as_compiled().ir.event_memory_bytes;
    for (limit, succeeds) in [(bytes, true), (bytes - 1, false)] {
        let result = create_engine_with_backend_and_event_config(
            &program,
            EngineConfig {
                sample_rate: RATE,
                block_size: 1,
                max_event_memory_bytes: limit,
                ..EngineConfig::default()
            },
            ExecutionBackend::Cranelift,
            &EventConfig::default(),
        );
        if succeeds {
            result.expect("exact compiled event memory must succeed");
        } else {
            assert!(matches!(
                result,
                Err(linen_frame_kernel_cranelift::CreateError::Compiled(
                    CompiledError::Create(linen::kernel::KernelCreateError::EventMemoryLimit {
                        requested,
                        limit: actual_limit,
                    })
                )) if requested == bytes && actual_limit == limit
            ));
        }
    }
}
