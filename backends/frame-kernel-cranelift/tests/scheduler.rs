use linen::module::ModuleSourceSet;
use linen::{
    CompileConfig, EngineConfig, EventConfig, EventPolicy, EventPolicyEntry, EventPolicyReason,
    OfflineEventInput, QueueId, RenderConfig,
};
use linen_frame_kernel_cranelift::{ExecutionBackend, create_engine_with_backend_and_event_config};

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
    .expect("scheduler source must compile")
}

fn render(
    program: &linen::ExecutableProgram,
    config: &EventConfig,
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
    .expect("compiled scheduler Engine must be created");
    let frames = program.as_compiled().typed.render.render_samples as usize;
    let mut samples = Vec::with_capacity(frames);
    let mut scratch = vec![0.0; block_size];
    while samples.len() < frames {
        let count = (frames - samples.len()).min(block_size);
        engine
            .render_with_events_into(&mut OfflineEventInput::default(), &mut scratch[..count])
            .expect("compiled scheduler render must succeed");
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
fn spec_4_11_compiled_future_due_find_and_current_view_match_analytic_trace() {
    let program = compile(
        "let pending = scheduler<Sig, 3>();\nlet scheduled = schedule(pending, u64(2), 1.5);\nlet found_payload: Sig = match find(pending, scheduled.id) {\n  | None => 0.0,\n  | Some(occurrence) => occurrence.payload,\n};\nlet current: Sig = fold_events(events(pending), 0.0, (state, occurrence) => state + occurrence.payload);\nlet out = found_payload + current;\nrender 0.375ms;",
    );
    let config = EventConfig {
        trace_capacity: Some(8),
        ..EventConfig::default()
    };
    let (samples, trace, _) = render(&program, &config, 2);
    assert_eq!(samples, [1.5, 1.5, 4.5]);
    assert_eq!(trace.records().len(), 3);
    for (record, (id, sequence)) in trace.records().iter().zip([(0, 0), (1, 1), (2, 2)]) {
        assert_eq!(record.queue, QueueId::new(0));
        assert_eq!(record.id, id);
        assert_eq!(record.at, 2);
        assert_eq!(record.sequence, sequence);
    }
}

#[test]
fn spec_4_11_compiled_cancel_clear_and_mutation_result_execute_selected_arms() {
    let program = compile(
        "let pending = scheduler<Sig, 3>();\nlet current = schedule(pending, u64(0), 1.0);\nlet cancelled = schedule(pending, u64(4), 2.0);\nlet cleared = schedule(pending, u64(4), 3.0);\nlet cancel_current = cancel(pending, current.id);\nlet cancel_pending = cancel(pending, cancelled.id);\nlet cancel_missing = cancel(pending, cancelled.id);\nlet removed = clear(pending);\nlet missing_payload: Sig = match find(pending, cleared.id) {\n  | None => 0.0,\n  | Some(occurrence) => occurrence.payload,\n};\nlet current_sum: Sig = fold_events(events(pending), 0.0, (state, occurrence) => state + occurrence.payload);\nlet out = current_sum + select32(cancel_current, 100.0, 0.0) + select32(cancel_pending, 10.0, 0.0) + select32(cancel_missing, 1000.0, 0.0) + narrow_u64(removed) + missing_payload;\nrender 0.125ms;",
    );
    let config = EventConfig {
        trace_capacity: Some(4),
        ..EventConfig::default()
    };
    let (samples, trace, _) = render(&program, &config, 1);
    assert_eq!(samples, [12.0]);
    assert_eq!(trace.records().len(), 1);
    assert_eq!(trace.records()[0].id, 0);
}

#[test]
fn spec_4_11_compiled_late_reschedule_drop_preserves_pending_and_report() {
    let program = compile(
        "let pending = scheduler<Sig, 2>();\nlet frame = feedback(previous: U64, u64(0)) { previous + u64(1) };\nlet scheduled = schedule(pending, u64(4), 1.0);\nlet new_at = select_u64(frame == u64(1), u64(4), u64(0));\nlet moved = reschedule(pending, scheduled.id, new_at);\nlet found_payload: Sig = match find(pending, scheduled.id) {\n  | None => 0.0,\n  | Some(occurrence) => occurrence.payload,\n};\nlet marker: Sig = match moved.disposition {\n  | Pending => 0.0,\n  | Current => 2.0,\n  | Clamped { reason, original_at } => 3.0,\n  | Dropped { reason } => match reason {\n    | Late => 1.0,\n    | OutOfOrder => 4.0,\n    | CurrentOverflow => 5.0,\n    | PendingOverflow => 6.0,\n  },\n  | Missing => 7.0,\n};\nlet out = found_payload + marker;\nrender 0.25ms;",
    );
    let config = EventConfig {
        policies: vec![EventPolicyEntry {
            queue: QueueId::new(0),
            reason: EventPolicyReason::Late,
            policy: EventPolicy::Drop,
        }],
        trace_capacity: Some(4),
        ..EventConfig::default()
    };
    let (samples, trace, report) = render(&program, &config, 1);
    assert_eq!(samples, [1.0, 2.0]);
    assert!(trace.records().is_empty());
    assert_eq!(
        report
            .get(QueueId::new(0), EventPolicyReason::Late)
            .unwrap()
            .counters
            .dropped_count,
        1
    );
}

#[test]
fn spec_4_11_compiled_scheduler_effects_inside_loop_match_analytic_snapshot() {
    let program = compile(
        "let pending = scheduler<Sig, 4>();\nlet other = scheduler<Sig, 2>();\nlet bank: Store<Sig, 1> = store_from_seq([0.0]);\nlet first = schedule(pending, u64(0), 1.0);\nlet second = schedule(pending, u64(0), 2.0);\nlet effects = each_events(events(pending), (occurrence) => {\n  let scheduled = schedule(other, u64(4), occurrence.payload);\n  let extra = schedule(other, u64(5), occurrence.payload);\n  let moved = reschedule(other, scheduled.id, u64(5));\n  let found: Sig = match find(other, scheduled.id) {\n    | None => 0.0,\n    | Some(found_event) => found_event.payload,\n  };\n  let cancelled = cancel(other, extra.id);\n  let removed = clear(other);\n  store_set(bank, u64(0), store_get(bank, u64(0)) + found + select32(cancelled, 1.0, 0.0) + narrow_u64(removed))\n});\nlet out = store_get(bank, u64(0));\nrender 0.125ms;",
    );
    let config = EventConfig {
        trace_capacity: Some(2),
        ..EventConfig::default()
    };
    let (samples, trace, _) = render(&program, &config, 1);
    assert_eq!(samples, [7.0]);
    assert_eq!(trace.records().len(), 2);
}

#[test]
fn spec_4_11_compiled_scheduler_loop_snapshot_excludes_same_frame_schedule() {
    let program = compile(
        "let pending = scheduler<Sig, 4>();\nlet first = schedule(pending, u64(0), 1.0);\nlet second = schedule(pending, u64(0), 2.0);\nlet copies = each_events(events(pending), (occurrence) => schedule(pending, u64(0), occurrence.payload));\nlet out: Sig = fold_events(events(pending), 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.125ms;",
    );
    let config = EventConfig {
        trace_capacity: Some(4),
        ..EventConfig::default()
    };
    let (samples, trace, _) = render(&program, &config, 1);
    assert_eq!(samples, [6.0]);
    assert_eq!(trace.records().len(), 4);
}
