mod common;

#[path = "../test-support/reference/event/model.rs"]
mod independent_event_model;

use independent_event_model::{
    Direction, EventEngine as IndependentEngine, HostInput as IndependentHostInput,
    Policy as IndependentPolicy, PolicyReason as IndependentReason, QueueId as IndependentQueueId,
    Value as IndependentValue,
};
use linen::kernel::{FrameKernel, FrameKernelIr};
use linen::{
    EventConfig, EventPolicy, EventPolicyEntry, EventPolicyReason, EventReport, EventScalar,
    EventTrace, OfflineEventInput, QueueId, RenderConfig,
};

const RATE: u32 = 8_000;

fn compile(source: &str) -> linen::ExecutableProgram {
    compile_with_optimization(source, linen::OptimizationLevel::Baseline)
}

fn compile_with_optimization(
    source: &str,
    optimization: linen::OptimizationLevel,
) -> linen::ExecutableProgram {
    linen::compile_executable_modules(
        &common::stdlib_sources("input.ln", source),
        linen::CompileConfig {
            optimization,
            ..linen::CompileConfig::default()
        },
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

#[derive(Debug)]
struct Execution {
    samples: Vec<f32>,
    trace: EventTrace,
    report: EventReport,
}

fn input(events: &[(u64, f32)]) -> OfflineEventInput {
    let mut input = OfflineEventInput::with_capacity(events.len());
    for (at, value) in events {
        input
            .push(QueueId::new(0), *at, vec![EventScalar::sig(*value)])
            .expect("host ordinal must not be exhausted");
    }
    input
}

fn render_vm(
    program: &linen::ExecutableProgram,
    block_size: usize,
    config: &EventConfig,
    input: &mut OfflineEventInput,
) -> Execution {
    let mut engine = program
        .create_engine_with_event_config(
            linen::EngineConfig {
                sample_rate: RATE,
                block_size,
                ..linen::EngineConfig::default()
            },
            config,
        )
        .expect("reference Engine creation must succeed");
    let frames = program.as_compiled().typed.render.render_samples as usize;
    let mut samples = Vec::with_capacity(frames);
    let mut scratch = vec![0.0; block_size];
    while samples.len() < frames {
        let count = (frames - samples.len()).min(block_size);
        engine
            .render_with_events_into(input, &mut scratch[..count])
            .expect("reference event render must succeed");
        samples.extend_from_slice(&scratch[..count]);
    }
    Execution {
        samples,
        trace: engine.event_trace().expect("VM event state").clone(),
        report: engine.event_report().expect("VM event report").clone(),
    }
}

fn render_safe(
    program: &linen::ExecutableProgram,
    block_size: usize,
    config: &EventConfig,
    input: &mut OfflineEventInput,
) -> Execution {
    let ir = FrameKernelIr::lower(&program.as_compiled().bytecode).expect("kernel lowering");
    let mut kernel = FrameKernel::new_with_event_config(
        &ir,
        linen::vm::VmConfig {
            sample_rate: RATE,
            block_size,
            ..linen::vm::VmConfig::default()
        },
        config,
    )
    .expect("safe kernel creation must succeed");
    let frames = program.as_compiled().typed.render.render_samples as usize;
    let mut samples = Vec::with_capacity(frames);
    let mut scratch = vec![0.0; block_size];
    while samples.len() < frames {
        let count = (frames - samples.len()).min(block_size);
        kernel
            .render_with_events_into(input, &mut scratch[..count])
            .expect("safe event render must succeed");
        samples.extend_from_slice(&scratch[..count]);
    }
    Execution {
        samples,
        trace: kernel.event_state().trace().clone(),
        report: kernel.event_state().report().clone(),
    }
}

fn assert_both(
    program: &linen::ExecutableProgram,
    config: &EventConfig,
    input: &mut OfflineEventInput,
    expected: &[f32],
) {
    let vm = render_vm(program, 2, config, input);
    input.reset();
    let safe = render_safe(program, 1, config, input);
    common::assert_bitwise(&vm.samples, expected);
    common::assert_bitwise(&safe.samples, expected);
    assert_eq!(vm.trace.records(), safe.trace.records());
    assert_eq!(vm.report, safe.report);
}

#[test]
fn spec_4_11_host_input_and_same_frame_emit_have_analytic_audio_ids_and_traces() {
    let program = compile(
        "event input notes: Events<Sig, 2>;\nevent output control: Events<Sig, 4>;\nlet input_sum: Sig = fold_events(notes, 0.0, (state, occurrence) => state + occurrence.payload);\nlet first = emit(control, 1.0);\nlet second = emit(control, 2.0);\nlet emitted_sum: Sig = fold_events(control, 0.0, (state, occurrence) => state + occurrence.payload);\nlet out = input_sum + emitted_sum;\nrender 0.5ms;",
    );
    let config = EventConfig {
        trace_capacity: Some(10),
        ..EventConfig::default()
    };
    let mut input = input(&[(0, 0.5), (2, 1.5)]);
    assert_both(&program, &config, &mut input, &[3.5, 3.0, 4.5, 3.0]);
    input.reset();
    let execution = render_vm(&program, 1, &config, &mut input);
    let records = execution.trace.records();
    assert_eq!(records.len(), 10);
    let expected = [
        (0, 0, 0, 0),
        (1, 1, 0, 0),
        (1, 2, 0, 1),
        (1, 3, 1, 2),
        (1, 4, 1, 3),
        (0, 5, 2, 1),
        (1, 6, 2, 4),
        (1, 7, 2, 5),
        (1, 8, 3, 6),
        (1, 9, 3, 7),
    ];
    for (record, (queue, id, at, sequence)) in records.iter().zip(expected) {
        assert_eq!(record.queue, QueueId::new(queue));
        assert_eq!(record.id, id);
        assert_eq!(record.at, at);
        assert_eq!(record.sequence, sequence);
    }
    assert_eq!(records[0].payload(), &[EventScalar::sig(0.5)]);
    assert_eq!(records[1].payload(), &[EventScalar::sig(1.0)]);
}

#[test]
fn spec_4_11_event_loop_snapshot_excludes_emissions_added_by_its_body() {
    let program = compile(
        "event input notes: Events<Sig, 3>;\nevent output copies: Events<Sig, 3>;\nlet copy = each_events(notes, (occurrence) => emit(copies, occurrence.payload));\nlet out: Sig = fold_events(copies, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.375ms;",
    );
    let config = EventConfig {
        trace_capacity: Some(6),
        ..EventConfig::default()
    };
    let mut input = input(&[(0, 1.0), (0, 2.0), (0, 4.0)]);
    assert_both(&program, &config, &mut input, &[7.0, 0.0, 0.0]);
    input.reset();
    let execution = render_vm(&program, 3, &config, &mut input);
    let sequences: Vec<_> = execution
        .trace
        .records()
        .iter()
        .map(|record| record.sequence)
        .collect();
    assert_eq!(sequences, [0, 1, 2, 0, 1, 2]);
}

#[test]
fn spec_4_11_emit_drop_returns_typed_disposition_without_changing_accepted_events() {
    let program = compile(
        "event output control: Events<Sig, 1>;\nlet first = emit(control, 3.0);\nlet second = emit(control, 9.0);\nlet accepted: Sig = fold_events(control, 0.0, (state, occurrence) => state + occurrence.payload);\nlet dropped: Sig = match second.disposition {\n  | Current => 0.0,\n  | Dropped { reason } => match reason {\n    | CurrentOverflow => 1.0,\n    | Late => 2.0,\n    | OutOfOrder => 3.0,\n    | PendingOverflow => 4.0,\n  },\n  | Pending => 5.0,\n  | Clamped { reason, original_at } => 6.0,\n};\nlet out = accepted + dropped;\nrender 0.125ms;",
    );
    let config = EventConfig {
        policies: vec![EventPolicyEntry {
            queue: QueueId::new(0),
            reason: EventPolicyReason::CurrentOverflow,
            policy: EventPolicy::Drop,
        }],
        trace_capacity: Some(2),
        ..EventConfig::default()
    };
    let mut input = OfflineEventInput::default();
    assert_both(&program, &config, &mut input, &[4.0]);
    input.reset();
    let execution = render_vm(&program, 1, &config, &mut input);
    assert_eq!(execution.trace.records().len(), 1);
    assert_eq!(execution.trace.records()[0].id, 0);
    assert_eq!(execution.trace.omitted_count(), 0);
    let entry = execution
        .report
        .get(QueueId::new(0), EventPolicyReason::CurrentOverflow)
        .expect("overflow report entry");
    assert_eq!(entry.counters.dropped_count, 1);
    assert_eq!(entry.counters.clamped_count, 0);
}

#[test]
fn spec_4_11_late_out_of_order_and_future_capacity_use_staged_policy_order() {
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
    let mut input = input(&[(2, 1.0)]);
    let mut engine = program
        .create_engine_with_event_config(
            linen::EngineConfig {
                sample_rate: RATE,
                block_size: 1,
                ..linen::EngineConfig::default()
            },
            &config,
        )
        .unwrap();
    let mut scratch = [0.0];
    engine
        .render_with_events_into(&mut input, &mut scratch)
        .unwrap();
    assert_eq!(scratch, [0.0]);
    for (at, value) in [(0, 4.0), (1, 2.0), (2, 8.0), (2, 16.0)] {
        input
            .push(QueueId::new(0), at, vec![EventScalar::sig(value)])
            .unwrap();
    }
    let mut samples = Vec::new();
    for _ in 0..3 {
        engine
            .render_with_events_into(&mut input, &mut scratch)
            .unwrap();
        samples.push(scratch[0]);
    }
    assert_eq!(samples, [6.0, 9.0, 0.0]);
    let report = engine.event_report().unwrap();
    for (reason, clamped, dropped) in [
        (EventPolicyReason::Late, 1, 0),
        (EventPolicyReason::OutOfOrder, 1, 0),
        (EventPolicyReason::CurrentOverflow, 0, 1),
    ] {
        let counters = report.get(QueueId::new(0), reason).unwrap().counters;
        assert_eq!(counters.clamped_count, clamped);
        assert_eq!(counters.dropped_count, dropped);
    }
    assert_eq!(engine.event_trace().unwrap().records().len(), 4);
    let affected = report.first_affected().unwrap();
    assert_eq!(affected.sample_index, 1);
    assert_eq!(affected.reason, EventPolicyReason::Late);
}

#[test]
fn spec_4_11_host_pre_dispatch_reject_preserves_engine_and_allows_later_render() {
    let program = compile(
        "event input notes: Events<Sig, 1>;\nlet out: Sig = fold_events(notes, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.375ms;",
    );
    let mut input = input(&[(2, 1.0)]);
    let mut engine = program
        .create_engine(linen::EngineConfig {
            sample_rate: RATE,
            block_size: 1,
            ..linen::EngineConfig::default()
        })
        .unwrap();
    let mut scratch = [7.0];
    engine
        .render_with_events_into(&mut input, &mut scratch)
        .unwrap();
    input
        .push(QueueId::new(0), 0, vec![EventScalar::sig(4.0)])
        .unwrap();
    let error = engine
        .render_with_events_into(&mut input, &mut scratch)
        .expect_err("late default reject must fail");
    let linen::EngineRuntimeError::Event(event) = error else {
        panic!("expected structured event error")
    };
    assert_eq!(event.code(), linen::ErrorCode::LateEvent);
    assert_eq!(event.sample_index(), 1);
    assert_eq!(engine.sample_index(), 1);
    assert_eq!(scratch, [0.0]);
    input.clear();
    input
        .push(QueueId::new(0), 2, vec![EventScalar::sig(1.0)])
        .unwrap();
    engine
        .render_with_events_into(&mut input, &mut scratch)
        .expect("host rejection must not poison Engine");
    assert_eq!(engine.sample_index(), 2);
}

#[test]
fn spec_4_11_mutation_limit_rolls_back_trace_and_poisons_source_frame() {
    let program = compile(
        "event output control: Events<Sig, 2>;\nlet first = emit(control, 1.0);\nlet second = emit(control, 2.0);\nlet out: Sig = fold_events(control, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.125ms;",
    );
    let config = EventConfig {
        max_event_mutations_per_frame: 1,
        trace_capacity: Some(2),
        ..EventConfig::default()
    };
    let mut engine = program
        .create_engine_with_event_config(
            linen::EngineConfig {
                sample_rate: RATE,
                block_size: 1,
                ..linen::EngineConfig::default()
            },
            &config,
        )
        .unwrap();
    let error = engine
        .render_with_events_into(&mut OfflineEventInput::default(), &mut [0.0])
        .expect_err("second emit must exceed the mutation limit");
    let linen::EngineRuntimeError::Event(event) = error else {
        panic!("expected mutation error")
    };
    assert_eq!(event.code(), linen::ErrorCode::MutationLimit);
    assert_eq!(event.sample_index(), 0);
    assert!(event.operation().is_some());
    assert!(engine.event_trace().unwrap().records().is_empty());
    assert_eq!(engine.sample_index(), 0);
    assert!(matches!(
        engine.render_into(&mut [0.0]),
        Err(linen::EngineRuntimeError::Poisoned)
    ));
}

#[test]
fn spec_4_11_event_checkpoint_restores_only_uncommitted_ids_reports_and_trace() {
    let descriptor = linen::EventStreamDescriptor {
        id: QueueId::new(0),
        name: "control".to_string(),
        direction: linen::EventDirection::Output,
        capacity: 1,
        payload_layout_bytes: 4,
        payload_leaves: vec![linen::EventScalarType::Sig],
    };
    let config = EventConfig {
        policies: vec![EventPolicyEntry {
            queue: QueueId::new(0),
            reason: EventPolicyReason::CurrentOverflow,
            policy: EventPolicy::Drop,
        }],
        trace_capacity: Some(2),
        ..EventConfig::default()
    };
    let mut state = linen::EventState::new(
        std::slice::from_ref(&descriptor),
        &[
            vec![linen::EventScalarType::Sig],
            vec![linen::EventScalarType::Sig],
        ],
        &[],
        &config,
    )
    .unwrap();
    state.begin_frame(None, 0).unwrap();
    state.stage_emit_payload(0, 0, EventScalar::sig(1.0));
    state.emit(0, 0, 0, 0).unwrap();
    state.commit_frame();
    assert_eq!(state.trace().records().len(), 1);

    state.begin_frame(None, 1).unwrap();
    state.stage_emit_payload(0, 0, EventScalar::sig(2.0));
    state.emit(0, 0, 1, 1).unwrap();
    state.rollback();
    state.begin_frame(None, 1).unwrap();
    state.stage_emit_payload(0, 0, EventScalar::sig(2.0));
    state.emit(0, 0, 1, 1).unwrap();
    state.commit_frame();
    assert_eq!(state.trace().records().len(), 2);
    assert_eq!(state.trace().records()[1].id, 1);
    assert_eq!(state.trace().records()[1].sequence, 1);

    state.begin_frame(None, 2).unwrap();
    state.stage_emit_payload(0, 0, EventScalar::sig(2.0));
    state.emit(0, 0, 2, 2).unwrap();
    state.stage_emit_payload(1, 0, EventScalar::sig(3.0));
    state.emit(1, 0, 2, 2).unwrap();
    assert_eq!(
        state
            .report()
            .get(QueueId::new(0), EventPolicyReason::CurrentOverflow)
            .unwrap()
            .counters
            .dropped_count,
        1
    );
    state.rollback();
    assert_eq!(
        state
            .report()
            .get(QueueId::new(0), EventPolicyReason::CurrentOverflow)
            .unwrap()
            .counters
            .dropped_count,
        0
    );
    assert_eq!(state.trace().records().len(), 2);
}

#[test]
fn spec_4_11_trace_prefix_overflow_does_not_change_audio_or_event_semantics() {
    let source = "event output control: Events<Sig, 3>;\nlet first = emit(control, 1.0);\nlet second = emit(control, 2.0);\nlet third = emit(control, 3.0);\nlet out: Sig = fold_events(control, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.125ms;";
    let program = compile(source);
    for capacity in [None, Some(0), Some(1), Some(8)] {
        let config = EventConfig {
            trace_capacity: capacity,
            ..EventConfig::default()
        };
        let mut input = OfflineEventInput::default();
        let execution = render_vm(&program, 1, &config, &mut input);
        common::assert_bitwise(&execution.samples, &[6.0]);
        match capacity {
            None => {
                assert!(execution.trace.records().is_empty());
                assert!(!execution.trace.overflow());
            }
            Some(0) => {
                assert!(execution.trace.records().is_empty());
                assert!(execution.trace.overflow());
                assert_eq!(execution.trace.omitted_count(), 3);
                assert_eq!(execution.trace.first_omitted_sample(), Some(0));
            }
            Some(1) => {
                assert_eq!(execution.trace.records().len(), 1);
                assert!(execution.trace.overflow());
                assert_eq!(execution.trace.omitted_count(), 2);
                assert_eq!(execution.trace.first_omitted_sample(), Some(0));
            }
            Some(8) => {
                assert_eq!(execution.trace.records().len(), 3);
                assert!(!execution.trace.overflow());
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn spec_4_11_reset_replay_matches_fresh_engine_for_optimizer_and_stripped_programs() {
    let source = "event input notes: Events<Sig, 2>;\nevent output control: Events<Sig, 2>;\nlet copied = each_events(notes, (occurrence) => emit(control, occurrence.payload));\nlet out: Sig = fold_events(control, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.375ms;";
    for optimization in [
        linen::OptimizationLevel::None,
        linen::OptimizationLevel::Baseline,
    ] {
        let mut program = compile_with_optimization(source, optimization);
        if optimization == linen::OptimizationLevel::Baseline {
            program.strip_debug_info();
        }
        let config = EventConfig {
            trace_capacity: Some(3),
            ..EventConfig::default()
        };
        let mut input = input(&[(0, 1.0), (2, 2.0)]);
        let mut engine = program
            .create_engine_with_event_config(
                linen::EngineConfig {
                    sample_rate: RATE,
                    block_size: 1,
                    ..linen::EngineConfig::default()
                },
                &config,
            )
            .unwrap();
        let mut first = Vec::new();
        let mut scratch = [0.0];
        for _ in 0..3 {
            engine
                .render_with_events_into(&mut input, &mut scratch)
                .unwrap();
            first.push(scratch[0]);
        }
        assert_eq!(first, [1.0, 0.0, 2.0]);
        let first_trace = engine.event_trace().unwrap().clone();
        engine.reset();
        input.reset();
        let mut second = Vec::new();
        for _ in 0..3 {
            engine
                .render_with_events_into(&mut input, &mut scratch)
                .unwrap();
            second.push(scratch[0]);
        }
        assert_eq!(second, first);
        assert_eq!(
            engine.event_trace().unwrap().records(),
            first_trace.records()
        );
    }
}

#[test]
fn spec_4_11_event_memory_and_policy_configuration_have_exact_diagnostics() {
    let program = compile(
        "event output control: Events<Sig, 1>;\nlet emitted = emit(control, 1.0);\nlet out: Sig = fold_events(control, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.125ms;",
    );
    let bytes = program.as_compiled().ir.event_memory_bytes;
    program
        .create_engine(linen::EngineConfig {
            sample_rate: RATE,
            block_size: 1,
            max_event_memory_bytes: bytes,
            ..linen::EngineConfig::default()
        })
        .expect("exact event memory must succeed");
    let error = program
        .create_engine(linen::EngineConfig {
            sample_rate: RATE,
            block_size: 1,
            max_event_memory_bytes: bytes - 1,
            ..linen::EngineConfig::default()
        })
        .expect_err("over-limit event memory must fail");
    assert!(matches!(
        error,
        linen::EngineCreateError::VmCreate(linen::vm::VmCreateError::EventMemoryLimit {
            requested,
            limit,
        }) if requested == bytes && limit == bytes - 1
    ));
    let error = program
        .create_engine_with_event_config(
            linen::EngineConfig {
                sample_rate: RATE,
                block_size: 1,
                ..linen::EngineConfig::default()
            },
            &EventConfig {
                policies: vec![EventPolicyEntry {
                    queue: QueueId::new(0),
                    reason: EventPolicyReason::CurrentOverflow,
                    policy: EventPolicy::Clamp,
                }],
                ..EventConfig::default()
            },
        )
        .expect_err("overflow clamp must be rejected at creation");
    assert!(matches!(
        error,
        linen::EngineCreateError::EventConfiguration(linen::EventConfigError::InvalidPolicy { .. })
    ));
}

#[test]
fn spec_4_11_offline_and_fake_realtime_source_emit_audio_matches() {
    let program = std::sync::Arc::new(compile(
        "event output control: Events<Sig, 2>;\nlet first = emit(control, 1.0);\nlet second = emit(control, 2.0);\nlet out: Sig = fold_events(control, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.5ms;",
    ));
    let (mut callback, _monitor) = linen::RealtimeCallback::new(
        &program,
        linen::EngineConfig {
            sample_rate: RATE,
            block_size: 2,
            ..linen::EngineConfig::default()
        },
    )
    .expect("fake realtime callback creation must succeed");
    let mut samples = [0.0; 4];
    callback.render_output(&mut samples);
    assert_eq!(samples, [3.0, 3.0, 3.0, 3.0]);
}

#[test]
fn spec_4_11_generated_current_batches_match_independent_event_model() {
    let program = compile(
        "event input notes: Events<Sig, 2>;\nlet out: Sig = fold_events(notes, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 1ms;",
    );
    let config = EventConfig {
        policies: vec![EventPolicyEntry {
            queue: QueueId::new(0),
            reason: EventPolicyReason::CurrentOverflow,
            policy: EventPolicy::Drop,
        }],
        trace_capacity: Some(64),
        ..EventConfig::default()
    };
    let mut expected_engine = IndependentEngine::new(u64::MAX, 64);
    expected_engine
        .add_queue(IndependentQueueId(0), Direction::Input, 2)
        .unwrap();
    expected_engine
        .set_policy(
            IndependentQueueId(0),
            IndependentReason::CurrentOverflow,
            IndependentPolicy::Drop,
        )
        .unwrap();
    let mut input = OfflineEventInput::with_capacity(24);
    let mut expected_samples = Vec::new();
    let mut seed = 0x51_7a_11_u64;
    for frame in 0..8_u64 {
        let count = if frame % 3 == 2 {
            3
        } else {
            1 + seed as usize % 2
        };
        let mut independent_inputs = Vec::with_capacity(count);
        for _ in 0..count {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let value = (seed >> 32) as f32 / 16.0;
            input
                .push(QueueId::new(0), frame, vec![EventScalar::sig(value)])
                .unwrap();
            independent_inputs.push(IndependentHostInput {
                queue: IndependentQueueId(0),
                at: frame,
                payload: IndependentValue::sig(value),
            });
        }
        let sample = expected_engine
            .transact(&independent_inputs, |transaction| {
                Ok(transaction
                    .queue_current(IndependentQueueId(0))
                    .iter()
                    .fold(0.0_f32, |sum, occurrence| {
                        let IndependentValue::Sig(bits) = occurrence.payload else {
                            panic!("generated payload must be Sig")
                        };
                        sum + f32::from_bits(bits)
                    }))
            })
            .unwrap();
        expected_samples.push(sample);
    }
    let execution = render_vm(&program, 3, &config, &mut input);
    common::assert_bitwise(&execution.samples, &expected_samples);
    let expected_trace = expected_engine.trace();
    assert_eq!(
        execution.trace.records().len(),
        expected_trace.records.len()
    );
    for (actual, expected) in execution
        .trace
        .records()
        .iter()
        .zip(&expected_trace.records)
    {
        assert_eq!(actual.queue.index(), expected.queue.0 as usize);
        assert_eq!(actual.id, expected.occurrence.id.0);
        assert_eq!(actual.at, expected.occurrence.at);
        assert_eq!(actual.sequence, expected.occurrence.sequence);
        let IndependentValue::Sig(bits) = expected.occurrence.payload else {
            panic!("generated trace payload must be Sig")
        };
        assert_eq!(actual.payload(), &[EventScalar::Sig(bits)]);
    }
    let actual_overflow = execution
        .report
        .get(QueueId::new(0), EventPolicyReason::CurrentOverflow)
        .unwrap()
        .counters;
    let expected_overflow = expected_engine
        .report()
        .counters
        .get(&(IndependentQueueId(0), IndependentReason::CurrentOverflow))
        .cloned()
        .unwrap_or_default();
    assert!(actual_overflow.dropped_count > 0);
    assert_eq!(
        actual_overflow.dropped_count,
        expected_overflow.dropped_count
    );
    assert_eq!(
        actual_overflow.clamped_count,
        expected_overflow.clamped_count
    );
}

#[test]
fn spec_4_11_monomorphized_emit_input_direction_preserves_operation_origin() {
    let source = "let emit_into = (stream: Events<Sig, 1>): ScheduleResult => emit(stream, 1.0);\nevent input notes: Events<Sig, 1>;\nlet attempted = emit_into(notes);\nlet out = 0.0;\nrender 0.125ms;";
    let program = compile(source);
    let mut engine = program
        .create_engine(linen::EngineConfig {
            sample_rate: RATE,
            block_size: 1,
            ..linen::EngineConfig::default()
        })
        .unwrap();
    let error = engine
        .render_with_events_into(&mut OfflineEventInput::default(), &mut [0.0])
        .expect_err("monomorphized input emit must fail");
    let linen::EngineRuntimeError::Event(event) = error else {
        panic!("expected direction error")
    };
    assert!(event.operation().is_some());
    let diagnostic = linen::render::runtime_error_diagnostic(program.as_compiled(), error)
        .expect("source direction diagnostic");
    assert_eq!(diagnostic.code(), linen::ErrorCode::EventDirectionMismatch);
    assert_eq!(diagnostic.sample_index(), Some(0));
    assert_eq!(diagnostic.primary().span().source().index(), 0);
    common::assert_primary(source, &diagnostic, "emit(stream, 1.0)");
    assert_eq!(diagnostic.secondary().len(), 1);
    assert_eq!(diagnostic.secondary()[0].span().source().index(), 0);
}

#[test]
fn spec_4_11_required_partitions_and_two_engines_preserve_audio_and_traces() {
    let program = compile(
        "event input notes: Events<Sig, 2>;\nevent output control: Events<Sig, 4>;\nlet input_sum: Sig = fold_events(notes, 0.0, (state, occurrence) => state + occurrence.payload);\nlet first = emit(control, 1.0);\nlet second = emit(control, 2.0);\nlet emitted_sum: Sig = fold_events(control, 0.0, (state, occurrence) => state + occurrence.payload);\nlet out = input_sum + emitted_sum;\nrender 0.5ms;",
    );
    let config = EventConfig {
        trace_capacity: Some(10),
        ..EventConfig::default()
    };
    for block_size in [1, 3, 64, 127, 128, 256] {
        let mut first_input = input(&[(0, 0.5), (2, 1.5)]);
        let first = render_vm(&program, block_size, &config, &mut first_input);
        let mut second_input = input(&[(0, 0.5), (2, 1.5)]);
        let second = render_vm(&program, block_size, &config, &mut second_input);
        common::assert_bitwise(&first.samples, &[3.5, 3.0, 4.5, 3.0]);
        common::assert_bitwise(&second.samples, &first.samples);
        assert_eq!(second.trace.records(), first.trace.records());
        assert_eq!(second.report, first.report);
    }
}

#[test]
fn spec_4_11_store_set_consumes_uniform_mutation_budget_before_writing() {
    let program = compile(
        "let bank: Store<Sig, 1> = store_from_seq([0.25]);\nlet changed = store_set(bank, u64(0), 1.0);\nlet out = store_get(bank, u64(0));\nrender 0.125ms;",
    );
    let config = EventConfig {
        max_event_mutations_per_frame: 0,
        ..EventConfig::default()
    };
    let mut engine = program
        .create_engine_with_event_config(
            linen::EngineConfig {
                sample_rate: RATE,
                block_size: 1,
                ..linen::EngineConfig::default()
            },
            &config,
        )
        .unwrap();
    let error = engine
        .render_into(&mut [0.0])
        .expect_err("store_set must exceed zero mutation budget");
    let linen::EngineRuntimeError::Event(event) = error else {
        panic!("expected Store mutation error")
    };
    assert_eq!(event.code(), linen::ErrorCode::MutationLimit);
    assert_eq!(event.sample_index(), 0);
    assert!(event.operation().is_some());
}
