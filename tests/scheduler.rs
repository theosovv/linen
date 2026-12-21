mod common;

#[path = "../test-support/reference/event/generator.rs"]
mod generator;
#[path = "../test-support/reference/event/model.rs"]
mod model;

use linen::kernel::{FrameKernel, FrameKernelIr};
use linen::{
    EventConfig, EventPolicy, EventPolicyEntry, EventPolicyReason, EventScalar, EventScalarType,
    EventState, EventStreamDescriptor, OfflineEventInput, QueueId, RenderConfig,
};
use model::{
    Disposition as IndependentDisposition, EventEngine as IndependentEngine,
    EventId as IndependentEventId, Operation as IndependentOperation,
    OperationResult as IndependentOperationResult, Policy as IndependentPolicy,
    PolicyReason as IndependentReason, QueueId as IndependentQueueId,
    SchedulerId as IndependentSchedulerId, Value as IndependentValue,
};

const RATE: u32 = 8_000;

fn compile(source: &str) -> linen::ExecutableProgram {
    compile_with_optimization(source, linen::OptimizationLevel::Baseline)
}

fn scheduler_diagnostic(source: &str) -> linen::Diagnostic {
    common::compile_with_stdlib(source, RenderConfig::default())
        .result
        .expect_err("invalid scheduler source must be rejected")
        .as_diagnostic()
        .expect("source error must be a diagnostic")
        .clone()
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
    .expect("scheduler source must compile")
}

#[derive(Debug)]
struct Execution {
    samples: Vec<f32>,
    trace: linen::EventTrace,
    report: linen::EventReport,
}

fn render_vm(
    program: &linen::ExecutableProgram,
    block_size: usize,
    config: &EventConfig,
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
            .render_with_events_into(&mut OfflineEventInput::default(), &mut scratch[..count])
            .expect("reference scheduler render must succeed");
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
            .render_with_events_into(&mut OfflineEventInput::default(), &mut scratch[..count])
            .expect("safe scheduler render must succeed");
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
    expected: &[f32],
) -> (Execution, Execution) {
    let vm = render_vm(program, 2, config);
    let safe = render_safe(program, 1, config);
    common::assert_bitwise(&vm.samples, expected);
    common::assert_bitwise(&safe.samples, expected);
    assert_eq!(vm.trace.records(), safe.trace.records());
    assert_eq!(vm.report, safe.report);
    (vm, safe)
}

#[test]
fn spec_4_11_future_due_find_and_current_view_preserve_ids_and_order() {
    let program = compile(
        "let pending = scheduler<Sig, 3>();\nlet scheduled = schedule(pending, u64(2), 1.5);\nlet found_payload: Sig = match find(pending, scheduled.id) {\n  | None => 0.0,\n  | Some(occurrence) => occurrence.payload,\n};\nlet current: Sig = fold_events(events(pending), 0.0, (state, occurrence) => state + occurrence.payload);\nlet out = found_payload + current;\nrender 0.375ms;",
    );
    let config = EventConfig {
        trace_capacity: Some(8),
        ..EventConfig::default()
    };
    let (vm, _) = assert_both(&program, &config, &[1.5, 1.5, 4.5]);
    let records = vm.trace.records();
    assert_eq!(records.len(), 3);
    for (record, (id, sequence)) in records.iter().zip([(0, 0), (1, 1), (2, 2)]) {
        assert_eq!(record.queue, QueueId::new(0));
        assert_eq!(record.id, id);
        assert_eq!(record.at, 2);
        assert_eq!(record.sequence, sequence);
        assert_eq!(record.payload(), &[EventScalar::sig(1.5)]);
    }
}

#[test]
fn spec_4_11_cancel_clear_and_missing_preserve_current_occurrence() {
    let program = compile(
        "let pending = scheduler<Sig, 3>();\nlet current = schedule(pending, u64(0), 1.0);\nlet cancelled = schedule(pending, u64(4), 2.0);\nlet cleared = schedule(pending, u64(4), 3.0);\nlet cancel_current = cancel(pending, current.id);\nlet cancel_pending = cancel(pending, cancelled.id);\nlet cancel_missing = cancel(pending, cancelled.id);\nlet removed = clear(pending);\nlet missing_payload: Sig = match find(pending, cleared.id) {\n  | None => 0.0,\n  | Some(occurrence) => occurrence.payload,\n};\nlet current_sum: Sig = fold_events(events(pending), 0.0, (state, occurrence) => state + occurrence.payload);\nlet out = current_sum + select32(cancel_current, 100.0, 0.0) + select32(cancel_pending, 10.0, 0.0) + select32(cancel_missing, 1000.0, 0.0) + narrow_u64(removed) + missing_payload;\nrender 0.125ms;",
    );
    let config = EventConfig {
        trace_capacity: Some(4),
        ..EventConfig::default()
    };
    let (vm, _) = assert_both(&program, &config, &[12.0]);
    assert_eq!(vm.trace.records().len(), 1);
    assert_eq!(vm.trace.records()[0].id, 0);
    assert_eq!(vm.trace.records()[0].at, 0);
    assert_eq!(vm.trace.records()[0].sequence, 0);
}

#[test]
fn spec_4_11_late_reschedule_drop_preserves_original_pending_and_mutation_type() {
    let source = "let pending = scheduler<Sig, 2>();\nlet frame = feedback(previous: U64, u64(0)) { previous + u64(1) };\nlet scheduled = schedule(pending, u64(4), 1.0);\nlet new_at = select_u64(frame == u64(1), u64(4), u64(0));\nlet moved = reschedule(pending, scheduled.id, new_at);\nlet found_payload: Sig = match find(pending, scheduled.id) {\n  | None => 0.0,\n  | Some(occurrence) => occurrence.payload,\n};\nlet marker: Sig = match moved.disposition {\n  | Pending => 0.0,\n  | Current => 2.0,\n  | Clamped { reason, original_at } => 3.0,\n  | Dropped { reason } => match reason {\n    | Late => 1.0,\n    | OutOfOrder => 4.0,\n    | CurrentOverflow => 5.0,\n    | PendingOverflow => 6.0,\n  },\n  | Missing => 7.0,\n};\nlet out = found_payload + marker;\nrender 0.25ms;";
    let program = compile(source);
    let config = EventConfig {
        policies: vec![EventPolicyEntry {
            queue: QueueId::new(0),
            reason: EventPolicyReason::Late,
            policy: EventPolicy::Drop,
        }],
        trace_capacity: Some(4),
        ..EventConfig::default()
    };
    let (vm, _) = assert_both(&program, &config, &[1.0, 2.0]);
    assert!(vm.trace.records().is_empty());
    let counters = vm
        .report
        .get(QueueId::new(0), EventPolicyReason::Late)
        .expect("late report")
        .counters;
    assert_eq!(counters.dropped_count, 1);
    assert_eq!(counters.clamped_count, 0);
}

fn scheduler_descriptor(capacity: u64) -> EventStreamDescriptor {
    EventStreamDescriptor {
        id: QueueId::new(0),
        name: "pending".to_string(),
        direction: linen::EventDirection::Scheduler,
        capacity,
        payload_layout_bytes: 8,
        payload_leaves: vec![EventScalarType::U64],
    }
}

fn assert_runtime_pending(
    actual: &EventState,
    expected: &IndependentEngine,
    scheduler: IndependentSchedulerId,
) {
    let expected = expected.scheduler_pending(scheduler);
    assert_eq!(actual.scheduler_pending_len(0), expected.len());
    let values = actual.scheduler_pending_values(0);
    for (index, occurrence) in expected.iter().enumerate() {
        let base = index * 4;
        let IndependentEventId(id) = occurrence.id;
        assert_eq!(values[base], EventScalar::U64(id));
        assert_eq!(values[base + 1], EventScalar::U64(occurrence.at));
        assert_eq!(values[base + 2], EventScalar::U64(occurrence.sequence));
        let IndependentValue::U64(payload) = occurrence.payload else {
            panic!("generated scheduler payload must be U64")
        };
        assert_eq!(values[base + 3], EventScalar::U64(payload));
    }
}

fn disposition_tag(disposition: IndependentDisposition) -> u64 {
    match disposition {
        IndependentDisposition::Pending => linen::event::DISPOSITION_PENDING,
        IndependentDisposition::Current => linen::event::DISPOSITION_CURRENT,
        IndependentDisposition::Clamped { .. } => linen::event::DISPOSITION_CLAMPED,
        IndependentDisposition::Dropped { .. } => linen::event::DISPOSITION_DROPPED,
        IndependentDisposition::Missing => linen::event::DISPOSITION_MISSING,
    }
}

#[test]
fn spec_4_11_runtime_late_drop_keeps_independent_pending_checkpoint() {
    let descriptor = scheduler_descriptor(2);
    let config = EventConfig {
        policies: vec![EventPolicyEntry {
            queue: QueueId::new(0),
            reason: EventPolicyReason::Late,
            policy: EventPolicy::Drop,
        }],
        trace_capacity: Some(4),
        ..EventConfig::default()
    };
    let mut actual = EventState::new(
        std::slice::from_ref(&descriptor),
        &[
            vec![EventScalarType::U64],
            Vec::new(),
            vec![EventScalarType::U64],
        ],
        &[],
        &config,
    )
    .unwrap();
    let mut expected = IndependentEngine::new(u64::MAX, 4);
    expected
        .add_scheduler(IndependentSchedulerId(0), IndependentQueueId(0), 2)
        .unwrap();
    expected
        .set_policy(
            IndependentQueueId(0),
            IndependentReason::Late,
            IndependentPolicy::Drop,
        )
        .unwrap();

    actual.begin_frame(None, 0).unwrap();
    actual.stage_emit_payload(0, 0, EventScalar::U64(9));
    actual.schedule(0, 0, 4, 0, 0).unwrap();
    actual.reschedule(1, 0, 0, 4, 1, 0).unwrap();
    actual.find(2, 0, 0, 2, 0).unwrap();
    let scheduled = expected
        .transact(&[], |frame| {
            let scheduled =
                frame.schedule(IndependentSchedulerId(0), 4, IndependentValue::U64(9))?;
            let moved = frame.reschedule(IndependentSchedulerId(0), IndependentEventId(0), 4)?;
            let found = frame.find(IndependentSchedulerId(0), IndependentEventId(0));
            Ok((scheduled, moved, found))
        })
        .unwrap();
    assert_eq!(actual.emit_result(0, 0), 0);
    assert_eq!(actual.emit_result(1, 0), 0);
    assert_eq!(actual.emit_result(2, 0), 1);
    assert_eq!(actual.emit_result(2, 1), 0);
    assert_eq!(actual.emit_result(2, 2), 4);
    assert_eq!(actual.emit_result(2, 3), 1);
    assert_eq!(actual.result_payload(2, 0), EventScalar::U64(9));
    assert_eq!(
        disposition_tag(scheduled.0.disposition),
        linen::event::DISPOSITION_PENDING
    );
    assert_eq!(
        disposition_tag(scheduled.1.disposition),
        linen::event::DISPOSITION_PENDING
    );
    assert_runtime_pending(&actual, &expected, IndependentSchedulerId(0));
    actual.commit_frame();

    actual.begin_frame(None, 1).unwrap();
    actual.reschedule(1, 0, 0, 0, 3, 1).unwrap();
    let moved = expected
        .transact(&[], |frame| {
            frame.reschedule(IndependentSchedulerId(0), IndependentEventId(0), 0)
        })
        .unwrap();
    assert_eq!(actual.emit_result(1, 1), disposition_tag(moved.disposition));
    assert_runtime_pending(&actual, &expected, IndependentSchedulerId(0));
    actual.commit_frame();
}

fn independent_reason_tag(reason: IndependentReason) -> u64 {
    match reason {
        IndependentReason::Late => 0,
        IndependentReason::OutOfOrder => 1,
        IndependentReason::CurrentOverflow => 2,
        IndependentReason::PendingOverflow => 3,
    }
}

fn assert_schedule_result(actual: &EventState, call: usize, expected: model::ScheduleResult) {
    let IndependentEventId(id) = expected.id;
    assert_eq!(actual.emit_result(call, 0), id);
    assert_eq!(
        actual.emit_result(call, 1),
        disposition_tag(expected.disposition.clone())
    );
    match expected.disposition {
        IndependentDisposition::Clamped {
            reason,
            original_at,
        } => {
            assert_eq!(actual.emit_result(call, 2), independent_reason_tag(reason));
            assert_eq!(actual.emit_result(call, 3), original_at);
        }
        IndependentDisposition::Dropped { reason } => {
            assert_eq!(actual.emit_result(call, 4), independent_reason_tag(reason));
        }
        _ => {}
    }
}

fn assert_runtime_current(
    actual: &EventState,
    expected: &IndependentEngine,
    scheduler: IndependentSchedulerId,
) {
    let expected = expected.scheduler_current(scheduler);
    let values = actual.current_values(0);
    assert_eq!(values.len(), expected.len() * 4);
    for (index, occurrence) in expected.iter().enumerate() {
        let base = index * 4;
        let IndependentEventId(id) = occurrence.id;
        assert_eq!(values[base], EventScalar::U64(id));
        assert_eq!(values[base + 1], EventScalar::U64(occurrence.at));
        assert_eq!(values[base + 2], EventScalar::U64(occurrence.sequence));
        let IndependentValue::U64(payload) = occurrence.payload else {
            panic!("generated scheduler payload must be U64")
        };
        assert_eq!(values[base + 3], EventScalar::U64(payload));
    }
}

fn assert_runtime_trace(actual: &EventState, expected: &IndependentEngine) {
    let actual = actual.trace().records();
    let expected = &expected.trace().records;
    assert_eq!(actual.len(), expected.len());
    for (actual, expected) in actual.iter().zip(expected) {
        assert_eq!(actual.queue.index(), expected.queue.0 as usize);
        let IndependentEventId(id) = expected.occurrence.id;
        assert_eq!(actual.id, id);
        assert_eq!(actual.at, expected.occurrence.at);
        assert_eq!(actual.sequence, expected.occurrence.sequence);
        let IndependentValue::U64(payload) = expected.occurrence.payload else {
            panic!("generated trace payload must be U64")
        };
        assert_eq!(actual.payload(), &[EventScalar::U64(payload)]);
    }
}

fn generated_scheduler_script(
    seed: u64,
) -> (generator::GeneratedScript, Vec<Vec<EventScalarType>>) {
    let mut script = generator::script(seed, 24, 12);
    let mut payloads = Vec::new();
    for frame in &mut script.frames {
        frame.inputs.clear();
        frame.operations.retain(|operation| {
            matches!(
                operation,
                IndependentOperation::Schedule { .. }
                    | IndependentOperation::Cancel { .. }
                    | IndependentOperation::Reschedule { .. }
                    | IndependentOperation::Find { .. }
                    | IndependentOperation::Clear { .. }
            )
        });
        for operation in &frame.operations {
            match operation {
                IndependentOperation::Schedule { .. } | IndependentOperation::Find { .. } => {
                    payloads.push(vec![EventScalarType::U64]);
                }
                IndependentOperation::Reschedule { .. } => payloads.push(Vec::new()),
                _ => {}
            }
        }
    }
    (script, payloads)
}

fn generated_policies() -> EventConfig {
    EventConfig {
        policies: [
            EventPolicyReason::Late,
            EventPolicyReason::CurrentOverflow,
            EventPolicyReason::PendingOverflow,
        ]
        .into_iter()
        .map(|reason| EventPolicyEntry {
            queue: QueueId::new(0),
            reason,
            policy: EventPolicy::Drop,
        })
        .collect(),
        trace_capacity: Some(512),
        ..EventConfig::default()
    }
}

fn configure_independent() -> IndependentEngine {
    let mut engine = IndependentEngine::new(u64::MAX, 512);
    engine
        .add_scheduler(IndependentSchedulerId(0), IndependentQueueId(0), 4)
        .unwrap();
    for reason in [
        IndependentReason::Late,
        IndependentReason::CurrentOverflow,
        IndependentReason::PendingOverflow,
    ] {
        engine
            .set_policy(IndependentQueueId(0), reason, IndependentPolicy::Drop)
            .unwrap();
    }
    engine
}

#[test]
fn spec_4_11_generated_scheduler_operations_match_independent_model() {
    for seed in 0..16 {
        let (script, payloads) = generated_scheduler_script(seed);
        let config = generated_policies();
        let mut actual =
            EventState::new(&[scheduler_descriptor(4)], &payloads, &[], &config).unwrap();
        let mut expected = configure_independent();
        let mut result_call = 0;
        let mut allocated = std::collections::BTreeSet::new();
        for (sample_index, frame) in script.frames.iter().enumerate() {
            let sample_index = sample_index as u64;
            actual.begin_frame(None, sample_index).unwrap();
            let expected_results = expected
                .transact(&[], |transaction| {
                    frame
                        .operations
                        .iter()
                        .map(|operation| transaction.apply(operation))
                        .collect::<Result<Vec<_>, _>>()
                })
                .unwrap();
            for (operation, expected) in frame.operations.iter().zip(expected_results) {
                match (operation, expected) {
                    (
                        IndependentOperation::Schedule { at, payload, .. },
                        IndependentOperationResult::Schedule(result),
                    ) => {
                        let IndependentValue::U64(payload) = payload else {
                            panic!("generated schedule payload must be U64")
                        };
                        actual.stage_emit_payload(result_call, 0, EventScalar::U64(*payload));
                        actual
                            .schedule(result_call, 0, *at, result_call, sample_index)
                            .unwrap();
                        assert!(allocated.insert(actual.emit_result(result_call, 0)));
                        assert_schedule_result(&actual, result_call, result);
                        result_call += 1;
                    }
                    (
                        IndependentOperation::Cancel { id, .. },
                        IndependentOperationResult::Bool(result),
                    ) => {
                        let IndependentEventId(id) = id;
                        assert_eq!(
                            actual.cancel(0, *id, result_call, sample_index).unwrap(),
                            result
                        );
                    }
                    (
                        IndependentOperation::Reschedule { id, new_at, .. },
                        IndependentOperationResult::Mutation(result),
                    ) => {
                        let IndependentEventId(id) = id;
                        actual
                            .reschedule(result_call, 0, *id, *new_at, result_call, sample_index)
                            .unwrap();
                        assert_schedule_result(&actual, result_call, result);
                        result_call += 1;
                    }
                    (
                        IndependentOperation::Find { id, .. },
                        IndependentOperationResult::Event(result),
                    ) => {
                        let IndependentEventId(id) = id;
                        actual
                            .find(result_call, 0, *id, result_call, sample_index)
                            .unwrap();
                        match result {
                            Some(occurrence) => {
                                let IndependentEventId(expected_id) = occurrence.id;
                                assert_eq!(actual.emit_result(result_call, 0), 1);
                                assert_eq!(actual.emit_result(result_call, 1), expected_id);
                                assert_eq!(actual.emit_result(result_call, 2), occurrence.at);
                                assert_eq!(actual.emit_result(result_call, 3), occurrence.sequence);
                                let IndependentValue::U64(payload) = occurrence.payload else {
                                    panic!("generated find payload must be U64")
                                };
                                assert_eq!(
                                    actual.result_payload(result_call, 0),
                                    EventScalar::U64(payload)
                                );
                            }
                            None => assert_eq!(actual.emit_result(result_call, 0), 0),
                        }
                        result_call += 1;
                    }
                    (
                        IndependentOperation::Clear { .. },
                        IndependentOperationResult::Count(result),
                    ) => {
                        assert_eq!(actual.clear(0, result_call, sample_index).unwrap(), result);
                    }
                    _ => panic!("unexpected generated scheduler operation"),
                }
            }
            assert!(actual.scheduler_pending_len(0) <= 4);
            assert!(actual.current_len(0) <= 4);
            assert_runtime_pending(&actual, &expected, IndependentSchedulerId(0));
            assert_runtime_current(&actual, &expected, IndependentSchedulerId(0));
            actual.commit_frame();
            assert_runtime_trace(&actual, &expected);
        }
        for reason in [
            IndependentReason::Late,
            IndependentReason::CurrentOverflow,
            IndependentReason::PendingOverflow,
        ] {
            let actual_counters = actual
                .report()
                .get(
                    QueueId::new(0),
                    match reason {
                        IndependentReason::Late => EventPolicyReason::Late,
                        IndependentReason::OutOfOrder => EventPolicyReason::OutOfOrder,
                        IndependentReason::CurrentOverflow => EventPolicyReason::CurrentOverflow,
                        IndependentReason::PendingOverflow => EventPolicyReason::PendingOverflow,
                    },
                )
                .unwrap()
                .counters;
            let expected_counters = expected
                .report()
                .counters
                .get(&(IndependentQueueId(0), reason))
                .cloned()
                .unwrap_or_default();
            assert_eq!(
                actual_counters.clamped_count,
                expected_counters.clamped_count
            );
            assert_eq!(
                actual_counters.dropped_count,
                expected_counters.dropped_count
            );
            assert_eq!(actual_counters.counter_overflow, expected_counters.overflow);
        }
    }
}

#[test]
fn spec_4_11_scheduler_memory_exact_over_and_zero_capacity_are_checked() {
    let source = "let pending = scheduler<Sig, 2>();\nlet scheduled = schedule(pending, u64(2), 1.0);\nlet moved = reschedule(pending, scheduled.id, u64(3));\nlet found: Sig = match find(pending, scheduled.id) {\n  | None => 0.0,\n  | Some(occurrence) => occurrence.payload,\n};\nlet out = found;\nrender 0.125ms;";
    let program = compile(source);
    let bytes = program.as_compiled().ir.event_memory_bytes;
    assert_eq!(bytes, 776);
    program
        .create_engine(linen::EngineConfig {
            sample_rate: RATE,
            block_size: 1,
            max_event_memory_bytes: bytes,
            ..linen::EngineConfig::default()
        })
        .expect("exact scheduler memory must succeed");
    let error = program
        .create_engine(linen::EngineConfig {
            sample_rate: RATE,
            block_size: 1,
            max_event_memory_bytes: bytes - 1,
            ..linen::EngineConfig::default()
        })
        .expect_err("over-limit scheduler memory must fail");
    assert!(matches!(
        error,
        linen::EngineCreateError::VmCreate(linen::vm::VmCreateError::EventMemoryLimit {
            requested,
            limit,
        }) if requested == bytes && limit == bytes - 1
    ));

    let zero = compile(
        "let pending = scheduler<Sig, 0>();\nlet scheduled = schedule(pending, u64(1), 1.0);\nlet dropped: Sig = match scheduled.disposition {\n  | Pending => 0.0,\n  | Current => 1.0,\n  | Clamped { reason, original_at } => 2.0,\n  | Dropped { reason } => match reason {\n    | Late => 3.0,\n    | OutOfOrder => 4.0,\n    | CurrentOverflow => 5.0,\n    | PendingOverflow => 6.0,\n  },\n};\nlet out = dropped;\nrender 0.125ms;",
    );
    let config = EventConfig {
        policies: vec![EventPolicyEntry {
            queue: QueueId::new(0),
            reason: EventPolicyReason::PendingOverflow,
            policy: EventPolicy::Drop,
        }],
        ..EventConfig::default()
    };
    assert_both(&zero, &config, &[6.0]);
}

#[test]
fn spec_4_11_stream_and_scheduler_queue_ids_remain_deterministic_after_interleaved_lowering() {
    let source = "let pending = scheduler<Sig, 1>();\nevent output control: Events<Sig, 1>;\nlet scheduled = schedule(pending, u64(0), 1.0);\nlet emitted = emit(control, 2.0);\nlet scheduled_sum: Sig = fold_events(events(pending), 0.0, (state, occurrence) => state + occurrence.payload);\nlet emitted_sum: Sig = fold_events(control, 0.0, (state, occurrence) => state + occurrence.payload);\nlet out = scheduled_sum + emitted_sum;\nrender 0.125ms;";
    let program = compile(source);
    assert_eq!(program.as_compiled().bytecode.events.len(), 2);
    assert_eq!(program.as_compiled().bytecode.events[0].id, QueueId::new(1));
    assert_eq!(program.as_compiled().bytecode.events[1].id, QueueId::new(0));
    assert_eq!(
        program.as_compiled().bytecode.events[0].direction,
        linen::EventDirection::Scheduler
    );
    let config = EventConfig {
        trace_capacity: Some(2),
        ..EventConfig::default()
    };
    let (vm, _) = assert_both(&program, &config, &[3.0]);
    assert_eq!(vm.trace.records().len(), 2);
    assert_eq!(vm.trace.records()[0].queue, QueueId::new(1));
    assert_eq!(vm.trace.records()[1].queue, QueueId::new(0));
}

#[test]
fn spec_4_11_pending_and_current_overflow_drop_return_exact_dispositions() {
    let pending = compile(
        "let pending = scheduler<Sig, 1>();\nlet accepted = schedule(pending, u64(4), 1.0);\nlet dropped = schedule(pending, u64(4), 2.0);\nlet found: Sig = match find(pending, accepted.id) {\n  | None => 0.0,\n  | Some(occurrence) => occurrence.payload,\n};\nlet marker: Sig = match dropped.disposition {\n  | Pending => 0.0,\n  | Current => 1.0,\n  | Clamped { reason, original_at } => 2.0,\n  | Dropped { reason } => match reason {\n    | Late => 3.0,\n    | OutOfOrder => 4.0,\n    | CurrentOverflow => 5.0,\n    | PendingOverflow => 6.0,\n  },\n};\nlet out = found + marker;\nrender 0.125ms;",
    );
    let pending_config = EventConfig {
        policies: vec![EventPolicyEntry {
            queue: QueueId::new(0),
            reason: EventPolicyReason::PendingOverflow,
            policy: EventPolicy::Drop,
        }],
        ..EventConfig::default()
    };
    assert_both(&pending, &pending_config, &[7.0]);

    let current = compile(
        "let pending = scheduler<Sig, 1>();\nlet accepted = schedule(pending, u64(0), 1.0);\nlet dropped = schedule(pending, u64(0), 2.0);\nlet current: Sig = fold_events(events(pending), 0.0, (state, occurrence) => state + occurrence.payload);\nlet marker: Sig = match dropped.disposition {\n  | Pending => 0.0,\n  | Current => 1.0,\n  | Clamped { reason, original_at } => 2.0,\n  | Dropped { reason } => match reason {\n    | Late => 3.0,\n    | OutOfOrder => 4.0,\n    | CurrentOverflow => 5.0,\n    | PendingOverflow => 6.0,\n  },\n};\nlet out = current + marker;\nrender 0.125ms;",
    );
    let current_config = EventConfig {
        policies: vec![EventPolicyEntry {
            queue: QueueId::new(0),
            reason: EventPolicyReason::CurrentOverflow,
            policy: EventPolicy::Drop,
        }],
        trace_capacity: Some(1),
        ..EventConfig::default()
    };
    let (vm, _) = assert_both(&current, &current_config, &[6.0]);
    assert_eq!(vm.trace.records().len(), 1);
    assert_eq!(vm.trace.records()[0].id, 0);
}

#[test]
fn spec_4_11_due_mutation_limit_rolls_back_all_scheduler_checkpoints() {
    let descriptors = [
        EventStreamDescriptor {
            id: QueueId::new(0),
            name: "first".to_string(),
            ..scheduler_descriptor(1)
        },
        EventStreamDescriptor {
            id: QueueId::new(1),
            name: "second".to_string(),
            ..scheduler_descriptor(1)
        },
    ];
    let config = EventConfig {
        max_event_mutations_per_frame: 1,
        trace_capacity: Some(4),
        ..EventConfig::default()
    };
    let mut state = EventState::new(
        &descriptors,
        &[vec![EventScalarType::U64], vec![EventScalarType::U64]],
        &[],
        &config,
    )
    .unwrap();
    state.begin_frame(None, 0).unwrap();
    state.stage_emit_payload(0, 0, EventScalar::U64(10));
    state.schedule(0, 0, 2, 0, 0).unwrap();
    state.commit_frame();
    state.begin_frame(None, 1).unwrap();
    state.stage_emit_payload(1, 0, EventScalar::U64(20));
    state.schedule(1, 1, 2, 1, 1).unwrap();
    state.commit_frame();
    let first_pending = state.scheduler_pending_values(0).to_vec();
    let second_pending = state.scheduler_pending_values(1).to_vec();

    let error = state.begin_frame(None, 2).unwrap_err();
    assert_eq!(error.error.code(), linen::ErrorCode::MutationLimit);
    assert!(!error.pre_dispatch);
    state.rollback();
    assert_eq!(state.scheduler_pending_values(0), first_pending);
    assert_eq!(state.scheduler_pending_values(1), second_pending);
    assert!(state.trace().records().is_empty());
}

#[test]
fn spec_4_11_failed_scheduler_frame_restores_pending_trace_and_identity_state() {
    let config = EventConfig {
        trace_capacity: Some(8),
        ..EventConfig::default()
    };
    let mut state = EventState::new(
        &[scheduler_descriptor(2)],
        &[
            vec![EventScalarType::U64],
            vec![EventScalarType::U64],
            vec![EventScalarType::U64],
        ],
        &[],
        &config,
    )
    .unwrap();
    state.begin_frame(None, 0).unwrap();
    state.stage_emit_payload(0, 0, EventScalar::U64(10));
    state.schedule(0, 0, 4, 0, 0).unwrap();
    state.commit_frame();
    let pending = state.scheduler_pending_values(0).to_vec();

    state.begin_frame(None, 1).unwrap();
    state.stage_emit_payload(1, 0, EventScalar::U64(20));
    state.schedule(1, 0, 5, 1, 1).unwrap();
    state.reschedule(2, 0, 0, 6, 2, 1).unwrap();
    assert!(state.cancel(0, 0, 3, 1).unwrap());
    state.stage_emit_payload(1, 0, EventScalar::U64(30));
    state.schedule(1, 0, 1, 4, 1).unwrap();
    state.rollback();
    assert_eq!(state.scheduler_pending_values(0), pending);
    assert!(state.trace().records().is_empty());

    state.begin_frame(None, 1).unwrap();
    state.stage_emit_payload(1, 0, EventScalar::U64(20));
    state.schedule(1, 0, 5, 1, 1).unwrap();
    assert_eq!(state.emit_result(1, 0), 1);
    state.rollback();
    state.reset();
    state.begin_frame(None, 0).unwrap();
    state.stage_emit_payload(0, 0, EventScalar::U64(40));
    state.schedule(0, 0, 5, 0, 0).unwrap();
    assert_eq!(state.emit_result(0, 0), 0);
}

#[test]
fn spec_4_11_pending_overflow_reject_has_exact_source_diagnostic() {
    let source = "let pending = scheduler<Sig, 1>();\nlet accepted = schedule(pending, u64(4), 1.0);\nlet rejected = schedule(pending, u64(4), 2.0);\nlet out = 0.0;\nrender 0.125ms;";
    let program = compile(source);
    let mut engine = program
        .create_engine(linen::EngineConfig {
            sample_rate: RATE,
            block_size: 1,
            ..linen::EngineConfig::default()
        })
        .unwrap();
    let error = engine
        .render_into(&mut [0.0])
        .expect_err("second pending event must be rejected");
    let linen::EngineRuntimeError::Event(event) = error else {
        panic!("expected scheduler policy error")
    };
    assert_eq!(event.code(), linen::ErrorCode::EventCapacity);
    assert_eq!(event.sample_index(), 0);
    let diagnostic = linen::render::runtime_error_diagnostic(program.as_compiled(), error)
        .expect("scheduler source diagnostic");
    assert_eq!(diagnostic.code(), linen::ErrorCode::EventCapacity);
    assert_eq!(diagnostic.primary().span().source().index(), 0);
    assert_eq!(diagnostic.sample_index(), Some(0));
    common::assert_primary(source, &diagnostic, "schedule(pending, u64(4), 2.0)");
}

#[test]
fn spec_4_11_reset_partitions_optimizers_and_two_engines_match_fresh_execution() {
    let source = "let pending = scheduler<Sig, 3>();\nlet scheduled = schedule(pending, u64(2), 1.5);\nlet out: Sig = fold_events(events(pending), 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.375ms;";
    for optimization in [
        linen::OptimizationLevel::None,
        linen::OptimizationLevel::Baseline,
    ] {
        let mut program = compile_with_optimization(source, optimization);
        if optimization == linen::OptimizationLevel::Baseline {
            program.strip_debug_info();
        }
        let config = EventConfig {
            trace_capacity: Some(4),
            ..EventConfig::default()
        };
        let mut expected: Option<(Vec<f32>, Vec<linen::EventTraceRecord>)> = None;
        for block_size in [1, 3, 64, 127, 128, 256] {
            let first = render_vm(&program, block_size, &config);
            common::assert_bitwise(&first.samples, &[0.0, 0.0, 4.5]);
            let second = render_vm(&program, block_size, &config);
            common::assert_bitwise(&second.samples, &first.samples);
            assert_eq!(second.trace.records(), first.trace.records());
            if let Some(expected) = &expected {
                let (samples, records) = expected;
                common::assert_bitwise(&first.samples, samples);
                assert_eq!(first.trace.records(), records);
            } else {
                expected = Some((first.samples, first.trace.records().to_vec()));
            }
        }
    }
}

#[test]
fn spec_4_11_fake_realtime_scheduler_output_matches_offline_samples() {
    let program = std::sync::Arc::new(compile(
        "let pending = scheduler<Sig, 4>();\nlet scheduled = schedule(pending, u64(3), 1.5);\nlet out: Sig = fold_events(events(pending), 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.5ms;",
    ));
    let (mut callback, _monitor) = linen::RealtimeCallback::new(
        &program,
        linen::EngineConfig {
            sample_rate: RATE,
            block_size: 2,
            ..linen::EngineConfig::default()
        },
    )
    .expect("fake realtime scheduler callback creation must succeed");
    let mut samples = [0.0; 4];
    callback.render_output(&mut samples);
    common::assert_bitwise(&samples, &[0.0, 0.0, 0.0, 6.0]);
}

#[test]
fn spec_4_11_scheduler_effects_inside_bounded_loop_preserve_snapshot_and_order() {
    let source = "let pending = scheduler<Sig, 4>();\nlet other = scheduler<Sig, 2>();\nlet bank: Store<Sig, 1> = store_from_seq([0.0]);\nlet first = schedule(pending, u64(0), 1.0);\nlet second = schedule(pending, u64(0), 2.0);\nlet effects = each_events(events(pending), (occurrence) => {\n  let scheduled = schedule(other, u64(4), occurrence.payload);\n  let extra = schedule(other, u64(5), occurrence.payload);\n  let moved = reschedule(other, scheduled.id, u64(5));\n  let found: Sig = match find(other, scheduled.id) {\n    | None => 0.0,\n    | Some(found_event) => found_event.payload,\n  };\n  let cancelled = cancel(other, extra.id);\n  let removed = clear(other);\n  store_set(bank, u64(0), store_get(bank, u64(0)) + found + select32(cancelled, 1.0, 0.0) + narrow_u64(removed))\n});\nlet out = store_get(bank, u64(0));\nrender 0.125ms;";
    let program = compile(source);
    let config = EventConfig {
        trace_capacity: Some(2),
        ..EventConfig::default()
    };
    let (vm, _) = assert_both(&program, &config, &[7.0]);
    assert_eq!(vm.trace.records().len(), 2);
}

#[test]
fn spec_4_11_scheduler_event_loop_snapshot_excludes_same_frame_schedule() {
    let source = "let pending = scheduler<Sig, 4>();\nlet first = schedule(pending, u64(0), 1.0);\nlet second = schedule(pending, u64(0), 2.0);\nlet copies = each_events(events(pending), (occurrence) => schedule(pending, u64(0), occurrence.payload));\nlet out: Sig = fold_events(events(pending), 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.125ms;";
    let program = compile(source);
    let config = EventConfig {
        trace_capacity: Some(4),
        ..EventConfig::default()
    };
    let (vm, _) = assert_both(&program, &config, &[6.0]);
    assert_eq!(vm.trace.records().len(), 4);
}

#[test]
fn spec_4_11_late_reschedule_clamp_has_exact_original_at_current_trace_and_report() {
    let source = "let pending = scheduler<Sig, 2>();\nlet frame = feedback(previous: U64, u64(0)) { previous + u64(1) };\nlet scheduled = schedule(pending, u64(4), 1.0);\nlet new_at = select_u64(frame == u64(1), u64(4), u64(0));\nlet moved = reschedule(pending, scheduled.id, new_at);\nlet found_payload: Sig = match find(pending, scheduled.id) {\n  | None => 0.0,\n  | Some(occurrence) => occurrence.payload,\n};\nlet current: Sig = fold_events(events(pending), 0.0, (state, occurrence) => state + occurrence.payload);\nlet marker: Sig = match moved.disposition {\n  | Pending => 0.0,\n  | Current => 2.0,\n  | Clamped { reason, original_at } => match reason {\n    | Late => 1.0 + narrow_u64(original_at),\n    | OutOfOrder => 4.0,\n    | CurrentOverflow => 5.0,\n    | PendingOverflow => 6.0,\n  },\n  | Dropped { reason } => 7.0,\n  | Missing => 8.0,\n};\nlet out = found_payload + current + marker;\nrender 0.25ms;";
    let program = compile(source);
    let config = EventConfig {
        policies: vec![EventPolicyEntry {
            queue: QueueId::new(0),
            reason: EventPolicyReason::Late,
            policy: EventPolicy::Clamp,
        }],
        trace_capacity: Some(1),
        ..EventConfig::default()
    };
    let (vm, _) = assert_both(&program, &config, &[1.0, 2.0]);
    assert_eq!(vm.trace.records().len(), 1);
    assert_eq!(vm.trace.records()[0].id, 1);
    assert_eq!(vm.trace.records()[0].at, 1);
    assert_eq!(vm.trace.records()[0].sequence, 3);
    let counters = vm
        .report
        .get(QueueId::new(0), EventPolicyReason::Late)
        .unwrap()
        .counters;
    assert_eq!(counters.clamped_count, 1);
    assert_eq!(counters.dropped_count, 0);
}

#[test]
fn spec_4_11_current_overflow_reschedule_drop_preserves_original_pending() {
    let config = EventConfig {
        policies: vec![EventPolicyEntry {
            queue: QueueId::new(0),
            reason: EventPolicyReason::CurrentOverflow,
            policy: EventPolicy::Drop,
        }],
        ..EventConfig::default()
    };
    let mut actual = EventState::new(
        &[scheduler_descriptor(1)],
        &[
            vec![EventScalarType::U64],
            vec![EventScalarType::U64],
            Vec::new(),
        ],
        &[],
        &config,
    )
    .unwrap();
    actual.begin_frame(None, 0).unwrap();
    actual.stage_emit_payload(0, 0, EventScalar::U64(10));
    actual.schedule(0, 0, 0, 0, 0).unwrap();
    actual.stage_emit_payload(1, 0, EventScalar::U64(20));
    actual.schedule(1, 0, 4, 1, 0).unwrap();
    actual.reschedule(2, 0, 1, 0, 2, 0).unwrap();
    assert_eq!(actual.emit_result(2, 1), linen::event::DISPOSITION_DROPPED);
    assert_eq!(actual.scheduler_pending_len(0), 1);
    assert_eq!(actual.scheduler_pending_values(0)[1], EventScalar::U64(4));
    assert_eq!(actual.scheduler_pending_values(0)[2], EventScalar::U64(1));
    assert_eq!(actual.scheduler_pending_values(0)[3], EventScalar::U64(20));

    let mut expected = IndependentEngine::new(u64::MAX, 4);
    expected
        .add_scheduler(IndependentSchedulerId(0), IndependentQueueId(0), 1)
        .unwrap();
    expected
        .set_policy(
            IndependentQueueId(0),
            IndependentReason::CurrentOverflow,
            IndependentPolicy::Drop,
        )
        .unwrap();
    expected
        .transact(&[], |frame| {
            frame.schedule(IndependentSchedulerId(0), 0, IndependentValue::U64(10))?;
            frame.schedule(IndependentSchedulerId(0), 4, IndependentValue::U64(20))?;
            frame.reschedule(IndependentSchedulerId(0), IndependentEventId(1), 0)
        })
        .unwrap();
    assert_runtime_pending(&actual, &expected, IndependentSchedulerId(0));
}

#[test]
fn spec_4_11_scheduler_constructor_requires_explicit_complete_generic_arguments() {
    let source = "let pending = scheduler();\nlet out = 0.0;\nrender 0.125ms;";
    let diagnostic = scheduler_diagnostic(source);
    assert_eq!(diagnostic.code(), linen::ErrorCode::TypeMismatch);
    assert_eq!(diagnostic.primary().span().source().index(), 0);
    common::assert_primary(source, &diagnostic, "scheduler()");

    let source = "let pending = scheduler<Events<Sig, 1>, 2>();\nlet out = 0.0;\nrender 0.125ms;";
    let diagnostic = scheduler_diagnostic(source);
    assert_eq!(diagnostic.code(), linen::ErrorCode::UnsupportedLayout);
    common::assert_primary(source, &diagnostic, "Events<Sig, 1>");
}

#[test]
fn spec_4_11_scheduler_wrong_receiver_and_read_only_mutation_have_exact_diagnostics() {
    let source = "event input notes: Events<Sig, 1>;\nlet attempted = schedule(notes, u64(1), 1.0);\nlet out = 0.0;\nrender 0.125ms;";
    let diagnostic = scheduler_diagnostic(source);
    assert_eq!(diagnostic.code(), linen::ErrorCode::EventDirectionMismatch);
    common::assert_primary(source, &diagnostic, "schedule(notes, u64(1), 1.0)");

    let source = "let pending = scheduler<Sig, 1>();\nlet invalid: Sig = fold_events(events(pending), 0.0, (state, occurrence) => { let attempted = schedule(pending, u64(1), occurrence.payload); state });\nlet out = invalid;\nrender 0.125ms;";
    let diagnostic = scheduler_diagnostic(source);
    assert_eq!(diagnostic.code(), linen::ErrorCode::InvalidEventUsage);
    common::assert_primary(
        source,
        &diagnostic,
        "fold_events(events(pending), 0.0, (state, occurrence) => { let attempted = schedule(pending, u64(1), occurrence.payload); state })",
    );
}

#[test]
fn spec_4_11_generic_scheduler_constructor_monomorphizes_capacity_and_payload() {
    let source = "let make = <T, const N: U64>(): Scheduler<T, N> => scheduler<T, N>();\nlet pending = make<Sig, 2>();\nlet scheduled = schedule(pending, u64(0), 1.5);\nlet out: Sig = fold_events(events(pending), 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.125ms;";
    let program = compile(source);
    let config = EventConfig {
        trace_capacity: Some(1),
        ..EventConfig::default()
    };
    let (vm, _) = assert_both(&program, &config, &[1.5]);
    assert_eq!(vm.trace.records()[0].id, 0);
}
