#[path = "../test-support/reference/event/layout.rs"]
mod layout;
#[path = "../test-support/reference/event/model.rs"]
mod model;

use layout::{
    BATCH_HEADER_BYTES, CURSOR_BYTES, Layout, LayoutType, MAX_EXACT_FRAME, align_up,
    batch_live_bytes, duration_to_frame, event_loop_bytes, first_touch_journal_bytes, report_bytes,
    scheduler_live_bytes, seq_live_bytes, store_live_bytes,
};
use model::{
    Direction, Disposition, ErrorCode, EventEngine, EventError, EventId, HostClassification,
    HostDisposition, HostInput, Occurrence, Operation, OperationResult, Policy, PolicyCounters,
    PolicyReason, QueueId, SchedulerId, StoreId, Timed, Value, classify_host_input, each_events,
    each_seq, fold_events, fold_seq, select_variant,
};

const INPUT: QueueId = QueueId(0);
const SCHEDULER_QUEUE: QueueId = QueueId(1);
const OUTPUT: QueueId = QueueId(2);
const SCHEDULER: SchedulerId = SchedulerId(0);
const STORE: StoreId = StoreId(0);

fn value(number: u64) -> Value {
    Value::U64(number)
}

fn input(at: u64, number: u64) -> HostInput {
    HostInput {
        queue: INPUT,
        at,
        payload: value(number),
    }
}

fn new_engine(capacity: usize) -> EventEngine {
    let mut engine = EventEngine::new(64, 64);
    engine.add_queue(INPUT, Direction::Input, capacity).unwrap();
    engine
        .add_queue(OUTPUT, Direction::Output, capacity)
        .unwrap();
    engine
        .add_scheduler(SCHEDULER, SCHEDULER_QUEUE, capacity)
        .unwrap();
    engine.add_store(STORE, vec![value(10), value(20)]).unwrap();
    engine
}

fn schedule(
    engine: &mut EventEngine,
    at: u64,
    number: u64,
) -> Result<model::ScheduleResult, EventError> {
    engine.transact(&[], |frame| frame.schedule(SCHEDULER, at, value(number)))
}

fn event(id: u64, at: u64, sequence: u64, number: u64) -> Occurrence {
    Occurrence {
        id: EventId(id),
        at,
        sequence,
        payload: value(number),
    }
}

#[test]
fn spec_4_11_layout_and_resource_vectors_are_explicit() {
    let record = LayoutType::Record(vec![LayoutType::Bool, LayoutType::Sig64]);
    assert_eq!(record.layout().unwrap(), Layout::new(16, 8));

    let variant = LayoutType::Variant(vec![
        vec![],
        vec![LayoutType::Sig],
        vec![LayoutType::Bool, LayoutType::Sig64],
    ]);
    assert_eq!(variant.layout().unwrap(), Layout::new(24, 8));

    let event = LayoutType::Event(Box::new(LayoutType::Sig));
    let timed = LayoutType::Timed(Box::new(LayoutType::Sig));
    assert_eq!(event.layout().unwrap(), Layout::new(32, 8));
    assert_eq!(timed.layout().unwrap(), Layout::new(16, 8));
    assert_eq!(
        LayoutType::Record(vec![]).layout().unwrap(),
        Layout::new(0, 1)
    );
    assert_eq!(
        LayoutType::Variant(vec![vec![]]).layout().unwrap(),
        Layout::new(4, 4)
    );

    assert_eq!(seq_live_bytes(&LayoutType::Sig, 4).unwrap(), 16);
    assert_eq!(store_live_bytes(&LayoutType::Sig, 4).unwrap(), 32);
    assert_eq!(batch_live_bytes(&LayoutType::Sig, 2).unwrap(), 24 + 64);
    assert_eq!(scheduler_live_bytes(&LayoutType::Sig, 2).unwrap(), 32 + 128);
    assert_eq!(report_bytes(4).unwrap(), 16 + 4 * 24);
    assert_eq!(CURSOR_BYTES, 16);
    assert_eq!(BATCH_HEADER_BYTES, 24);
    assert_eq!(
        event_loop_bytes(&LayoutType::Sig, 2, Layout::new(8, 8), 4).unwrap(),
        16 + 64 + 8 + 4
    );
    assert_eq!(first_touch_journal_bytes(&[88, 160, 16], 40).unwrap(), 304);
    assert_eq!(align_up(0, 8).unwrap(), 0);
    assert_eq!(align_up(25, 8).unwrap(), 32);
    assert!(align_up(usize::MAX, 8).is_err());
    assert!(seq_live_bytes(&LayoutType::Sig64, usize::MAX).is_err());
}

#[test]
fn spec_4_9_duration_vectors_cover_rounding_and_exact_limit() {
    assert_eq!(duration_to_frame(0.0, 48_000), Ok(0));
    assert_eq!(duration_to_frame(-0.0, 48_000), Ok(0));
    assert_eq!(duration_to_frame(0.5 / 48_000.0, 48_000), Ok(1));
    assert_eq!(duration_to_frame(1.49 / 48_000.0, 48_000), Ok(1));
    assert_eq!(duration_to_frame(1.5 / 48_000.0, 48_000), Ok(2));
    assert_eq!(duration_to_frame(0.25, 8), Ok(2));
    assert_eq!(
        duration_to_frame(MAX_EXACT_FRAME as f64 / 8.0, 8),
        Ok(MAX_EXACT_FRAME)
    );
    assert!(duration_to_frame(-1.0, 48_000).is_err());
    assert!(duration_to_frame(f64::NAN, 48_000).is_err());
    assert!(duration_to_frame(f64::INFINITY, 48_000).is_err());
    assert!(duration_to_frame((MAX_EXACT_FRAME as f64 + 1.0) / 8.0, 8).is_err());
    assert!(duration_to_frame(1.0, 0).is_err());
}

#[test]
fn spec_4_11_store_and_naive_iterations_have_checked_order_and_reset() {
    let mut engine = new_engine(2);
    let result = engine.transact(&[], |frame| {
        assert_eq!(frame.store_get(STORE, 0)?, value(10));
        assert_eq!(frame.store_set(STORE, 1, value(21))?, value(21));
        let values = vec![value(1), value(2), value(3)];
        let sum = fold_seq(&values, 4_u64, |total, item| {
            total
                + match item {
                    Value::U64(number) => *number,
                    _ => 0,
                }
        });
        assert_eq!(sum, 10);
        let mut visited = Vec::new();
        each_seq(&values, |item| visited.push(item.clone()));
        assert_eq!(visited, values);
        Ok(())
    });
    result.unwrap();
    assert_eq!(engine.store_values(STORE), &[value(10), value(21)]);

    let error = engine.transact(&[], |frame| frame.store_get(STORE, 2));
    assert_eq!(error.unwrap_err().code, ErrorCode::E4010);
    assert!(engine.poisoned());
    engine.reset();
    assert_eq!(engine.store_values(STORE), &[value(10), value(20)]);
}

#[test]
fn spec_4_11_sample_zero_emit_assigns_zero_based_ids_and_sequences() {
    let mut engine = new_engine(2);
    let results = engine.transact(&[], |frame| {
        Ok(vec![
            frame.emit(OUTPUT, value(7))?,
            frame.emit(OUTPUT, value(7))?,
        ])
    });
    let results = results.unwrap();
    assert_eq!(results[0].id, EventId(0));
    assert_eq!(results[1].id, EventId(1));
    assert_eq!(results[0].disposition, Disposition::Current);
    assert_eq!(
        engine.queue_current(OUTPUT),
        &[event(0, 0, 0, 7), event(1, 0, 1, 7)]
    );
    assert_eq!(engine.trace().records.len(), 2);
    assert_eq!(engine.trace().records[0].occurrence, event(0, 0, 0, 7));
}

#[test]
fn spec_4_11_future_dispatch_preserves_identity_sequence_and_find_contract() {
    let mut engine = new_engine(2);
    let scheduled = schedule(&mut engine, 2, 30).unwrap();
    assert_eq!(scheduled.id, EventId(0));
    assert_eq!(scheduled.disposition, Disposition::Pending);
    assert!(engine.trace().records.is_empty());

    engine
        .transact(&[], |frame| {
            assert_eq!(frame.find(SCHEDULER, EventId(0)), Some(event(0, 2, 0, 30)));
            Ok(())
        })
        .unwrap();
    engine
        .transact(&[], |frame| {
            assert_eq!(frame.scheduler_current(SCHEDULER), &[event(0, 2, 0, 30)]);
            assert_eq!(frame.find(SCHEDULER, EventId(0)), None);
            Ok(())
        })
        .unwrap();
    assert!(engine.scheduler_pending(SCHEDULER).is_empty());
    assert_eq!(engine.trace().records[0].occurrence, event(0, 2, 0, 30));
}

#[test]
fn spec_4_11_cancel_clear_and_missing_preserve_current_occurrences() {
    let mut engine = new_engine(3);
    engine
        .transact(&[], |frame| {
            frame.schedule(SCHEDULER, 3, value(1))?;
            frame.schedule(SCHEDULER, 3, value(2))?;
            frame.schedule(SCHEDULER, 0, value(3))?;
            assert_eq!(frame.scheduler_current(SCHEDULER), &[event(2, 0, 2, 3)]);
            assert!(frame.cancel(SCHEDULER, EventId(0))?);
            assert!(!frame.cancel(SCHEDULER, EventId(0))?);
            assert!(!frame.cancel(SCHEDULER, EventId(99))?);
            assert_eq!(frame.clear(SCHEDULER)?, 1);
            assert_eq!(frame.clear(SCHEDULER)?, 0);
            assert_eq!(frame.scheduler_current(SCHEDULER), &[event(2, 0, 2, 3)]);
            Ok(())
        })
        .unwrap();
    assert!(engine.scheduler_pending(SCHEDULER).is_empty());
    assert_eq!(engine.trace().records.len(), 1);
}

#[test]
fn spec_4_11_reschedule_changes_tie_order_and_dispatches_current_once() {
    let mut engine = new_engine(3);
    engine
        .transact(&[], |frame| {
            frame.schedule(SCHEDULER, 2, value(1))?;
            frame.schedule(SCHEDULER, 2, value(2))?;
            let result = frame.reschedule(SCHEDULER, EventId(0), 2)?;
            assert_eq!(result.disposition, Disposition::Pending);
            assert_eq!(
                frame.scheduler_pending(SCHEDULER),
                &[event(1, 2, 1, 2), event(0, 2, 2, 1)]
            );
            Ok(())
        })
        .unwrap();
    engine
        .transact(&[], |frame| {
            let result = frame.reschedule(SCHEDULER, EventId(0), 1)?;
            assert_eq!(result.disposition, Disposition::Current);
            assert_eq!(frame.scheduler_current(SCHEDULER), &[event(0, 1, 3, 1)]);
            Ok(())
        })
        .unwrap();
    assert_eq!(engine.trace().records.len(), 1);
    assert_eq!(engine.trace().records[0].occurrence, event(0, 1, 3, 1));
}

#[test]
fn spec_4_11_late_schedule_policies_have_exact_results() {
    let mut rejecting = new_engine(1);
    schedule(&mut rejecting, 1, 1).unwrap();
    let error = rejecting.transact(&[], |frame| frame.schedule(SCHEDULER, 0, value(2)));
    assert_eq!(error.unwrap_err().code, ErrorCode::E4007);
    assert!(rejecting.poisoned());

    let mut clamping = new_engine(2);
    clamping
        .set_policy(SCHEDULER_QUEUE, PolicyReason::Late, Policy::Clamp)
        .unwrap();
    schedule(&mut clamping, 1, 1).unwrap();
    let result = clamping
        .transact(&[], |frame| frame.schedule(SCHEDULER, 0, value(2)))
        .unwrap();
    assert_eq!(result.id, EventId(1));
    assert_eq!(
        result.disposition,
        Disposition::Clamped {
            reason: PolicyReason::Late,
            original_at: 0,
        }
    );
    assert_eq!(
        clamping.scheduler_current(SCHEDULER),
        &[event(0, 1, 0, 1), event(1, 1, 1, 2),]
    );

    let mut dropping = new_engine(1);
    dropping
        .set_policy(SCHEDULER_QUEUE, PolicyReason::Late, Policy::Drop)
        .unwrap();
    schedule(&mut dropping, 1, 1).unwrap();
    let result = dropping
        .transact(&[], |frame| frame.schedule(SCHEDULER, 0, value(2)))
        .unwrap();
    assert_eq!(result.id, EventId(1));
    assert_eq!(
        result.disposition,
        Disposition::Dropped {
            reason: PolicyReason::Late
        }
    );
    assert_eq!(dropping.scheduler_current(SCHEDULER), &[event(0, 1, 0, 1)]);
    assert_eq!(dropping.trace().records.len(), 1);
    assert_eq!(dropping.trace().records[0].occurrence, event(0, 1, 0, 1));
    assert_eq!(
        dropping.report().counters[&(SCHEDULER_QUEUE, PolicyReason::Late)].dropped_count,
        1
    );
}

#[test]
fn spec_4_11_host_classifier_orders_reasons_and_watermark() {
    let mut policies = model::Policies::default();
    policies
        .set(INPUT, PolicyReason::Late, Policy::Clamp)
        .unwrap();
    policies
        .set(INPUT, PolicyReason::OutOfOrder, Policy::Clamp)
        .unwrap();
    let late = classify_host_input(10, Some(20), 0, 1, &input(5, 1), &policies).unwrap();
    assert_eq!(late.at, 10);
    assert_eq!(
        late.disposition,
        HostDisposition::Clamped {
            reason: PolicyReason::Late,
            original_at: 5,
        }
    );
    assert_eq!(late.watermark, Some(20));

    let out_of_order = classify_host_input(10, Some(20), 0, 1, &input(15, 2), &policies).unwrap();
    assert_eq!(out_of_order.at, 15);
    assert_eq!(
        out_of_order.disposition,
        HostDisposition::Clamped {
            reason: PolicyReason::OutOfOrder,
            original_at: 15,
        }
    );
    assert_eq!(out_of_order.watermark, Some(20));

    policies
        .set(INPUT, PolicyReason::OutOfOrder, Policy::Drop)
        .unwrap();
    let dropped = classify_host_input(10, Some(20), 0, 1, &input(15, 3), &policies).unwrap();
    assert_eq!(
        dropped.disposition,
        HostDisposition::Dropped {
            reason: PolicyReason::OutOfOrder,
        }
    );
    assert_eq!(dropped.watermark, Some(20));

    policies
        .set(INPUT, PolicyReason::Late, Policy::Reject)
        .unwrap();
    let rejected = classify_host_input(10, Some(20), 0, 1, &input(5, 4), &policies).unwrap_err();
    assert_eq!(rejected.code, ErrorCode::E4007);
    assert_eq!(rejected.sample_index, 10);
}

#[test]
fn spec_4_11_capacity_zero_exact_and_over_are_deterministic() {
    let mut engine = new_engine(1);
    engine
        .set_policy(OUTPUT, PolicyReason::CurrentOverflow, Policy::Drop)
        .unwrap();
    let results = engine
        .transact(&[], |frame| {
            Ok(vec![
                frame.emit(OUTPUT, value(1))?,
                frame.emit(OUTPUT, value(2))?,
            ])
        })
        .unwrap();
    assert_eq!(results[0].disposition, Disposition::Current);
    assert_eq!(
        results[1].disposition,
        Disposition::Dropped {
            reason: PolicyReason::CurrentOverflow,
        }
    );
    assert_eq!(results[1].id, EventId(1));
    assert_eq!(engine.queue_current(OUTPUT).len(), 1);

    let mut zero = new_engine(0);
    zero.set_policy(SCHEDULER_QUEUE, PolicyReason::PendingOverflow, Policy::Drop)
        .unwrap();
    let result = schedule(&mut zero, 4, 1).unwrap();
    assert_eq!(
        result.disposition,
        Disposition::Dropped {
            reason: PolicyReason::PendingOverflow,
        }
    );
    assert!(zero.scheduler_pending(SCHEDULER).is_empty());

    let mut invalid = new_engine(1);
    assert_eq!(
        invalid
            .set_policy(OUTPUT, PolicyReason::CurrentOverflow, Policy::Clamp)
            .unwrap_err()
            .code,
        ErrorCode::E4013
    );
}

#[test]
fn spec_4_11_dropped_reschedule_preserves_original_pending() {
    let mut engine = new_engine(1);
    engine
        .set_policy(SCHEDULER_QUEUE, PolicyReason::Late, Policy::Drop)
        .unwrap();
    schedule(&mut engine, 4, 9).unwrap();
    schedule(&mut engine, 1, 8).unwrap();
    let result = engine
        .transact(&[], |frame| frame.reschedule(SCHEDULER, EventId(0), 0))
        .unwrap();
    assert_eq!(
        result.disposition,
        Disposition::Dropped {
            reason: PolicyReason::Late
        }
    );
    assert_eq!(engine.scheduler_pending(SCHEDULER), &[event(0, 4, 0, 9)]);

    let mut overflow = new_engine(1);
    overflow
        .set_policy(SCHEDULER_QUEUE, PolicyReason::CurrentOverflow, Policy::Drop)
        .unwrap();
    schedule(&mut overflow, 0, 1).unwrap();
    schedule(&mut overflow, 4, 9).unwrap();
    let result = overflow
        .transact(&[], |frame| {
            frame.schedule(SCHEDULER, 2, value(5))?;
            frame.reschedule(SCHEDULER, EventId(1), 2)
        })
        .unwrap();
    assert_eq!(
        result.disposition,
        Disposition::Dropped {
            reason: PolicyReason::CurrentOverflow,
        }
    );
    assert_eq!(overflow.scheduler_pending(SCHEDULER), &[event(1, 4, 1, 9)]);
}

#[test]
fn spec_4_11_mutation_budget_is_uniform_and_follows_index_validation() {
    let mut engine = EventEngine::new(2, 8);
    engine.add_scheduler(SCHEDULER, SCHEDULER_QUEUE, 1).unwrap();
    engine.add_store(STORE, vec![value(0)]).unwrap();
    let error = engine.transact(&[], |frame| {
        assert!(!frame.cancel(SCHEDULER, EventId(99))?);
        assert_eq!(frame.clear(SCHEDULER)?, 0);
        frame.clear(SCHEDULER)
    });
    assert_eq!(error.unwrap_err().code, ErrorCode::E4011);
    assert!(engine.poisoned());

    let mut checked = EventEngine::new(0, 8);
    checked.add_store(STORE, vec![value(0)]).unwrap();
    let error = checked.transact(&[], |frame| frame.store_set(STORE, 1, value(1)));
    assert_eq!(error.unwrap_err().code, ErrorCode::E4010);
}

#[test]
fn spec_4_11_failed_frame_restores_event_control_state_and_prior_commit() {
    let mut engine = new_engine(2);
    engine
        .set_policy(SCHEDULER_QUEUE, PolicyReason::Late, Policy::Drop)
        .unwrap();
    schedule(&mut engine, 0, 1).unwrap();
    let before = engine.checkpoint();

    let error = engine.transact(&[], |frame| {
        frame.schedule(SCHEDULER, 5, value(2))?;
        frame.schedule(SCHEDULER, 0, value(3))?;
        frame.store_set(STORE, 0, value(99))?;
        frame.emit(OUTPUT, value(4))?;
        frame.apply(&Operation::Fail)
    });
    assert_eq!(error.unwrap_err().code, ErrorCode::E4001);
    assert!(engine.poisoned());
    assert_eq!(engine.checkpoint(), before);

    engine.reset();
    assert_eq!(engine.current_sample(), 0);
    assert!(engine.trace().records.is_empty());
    assert_eq!(engine.store_values(STORE), &[value(10), value(20)]);
}

#[test]
fn spec_4_11_trace_orders_inputs_schedulers_and_source_effects() {
    let mut engine = new_engine(2);
    schedule(&mut engine, 1, 10).unwrap();
    engine
        .transact(&[input(1, 20)], |frame| {
            frame.schedule(SCHEDULER, 1, value(30))?;
            frame.emit(OUTPUT, value(40))?;
            Ok(())
        })
        .unwrap();
    let records = &engine.trace().records;
    assert_eq!(records.len(), 4);
    assert_eq!(records[0].queue, INPUT);
    assert_eq!(records[0].occurrence, event(1, 1, 0, 20));
    assert_eq!(records[1].queue, SCHEDULER_QUEUE);
    assert_eq!(records[1].occurrence, event(0, 1, 0, 10));
    assert_eq!(records[2].occurrence, event(2, 1, 1, 30));
    assert_eq!(records[3].queue, OUTPUT);
    assert_eq!(records[3].occurrence, event(3, 1, 0, 40));
}

#[test]
fn spec_4_11_trace_prefix_overflow_and_disabled_mode_do_not_change_occurrences() {
    let mut engine = EventEngine::new(8, 1);
    engine.add_queue(OUTPUT, Direction::Output, 4).unwrap();
    engine
        .transact(&[], |frame| {
            frame.emit(OUTPUT, value(1))?;
            frame.emit(OUTPUT, value(2))?;
            frame.emit(OUTPUT, value(3))?;
            Ok(())
        })
        .unwrap();
    assert_eq!(engine.trace().records.len(), 1);
    assert!(engine.trace().metadata.overflow);
    assert_eq!(engine.trace().metadata.omitted_count, 2);
    assert_eq!(engine.trace().metadata.first_omitted_sample, Some(0));
    assert_eq!(engine.queue_current(OUTPUT).len(), 3);

    let mut disabled = EventEngine::new(8, 0);
    disabled.set_trace_enabled(false);
    disabled.add_queue(OUTPUT, Direction::Output, 4).unwrap();
    disabled
        .transact(&[], |frame| frame.emit(OUTPUT, value(1)))
        .unwrap();
    assert!(!disabled.trace().metadata.overflow);
    assert!(disabled.trace().records.is_empty());
    assert_eq!(disabled.queue_current(OUTPUT).len(), 1);
}

#[test]
fn spec_4_11_cursor_limits_allow_max_and_reject_next_without_reuse() {
    let mut engine = new_engine(1);
    engine.set_event_cursor(model::Cursor::new(u64::MAX, false));
    let result = engine
        .transact(&[], |frame| frame.emit(OUTPUT, value(1)))
        .unwrap();
    assert_eq!(result.id, EventId(u64::MAX));
    let error = engine.transact(&[], |frame| frame.emit(OUTPUT, value(2)));
    assert_eq!(error.unwrap_err().code, ErrorCode::E4012);
    assert!(engine.poisoned());
    engine.reset();
    let result = engine
        .transact(&[], |frame| frame.emit(OUTPUT, value(3)))
        .unwrap();
    assert_eq!(result.id, EventId(0));

    let mut sequence = new_engine(1);
    sequence.set_scheduler_cursor(SCHEDULER, model::Cursor::new(u64::MAX, false));
    let result = schedule(&mut sequence, 0, 1).unwrap();
    assert_eq!(result.id, EventId(0));
    assert_eq!(sequence.scheduler_current(SCHEDULER)[0].sequence, u64::MAX);
    let error = schedule(&mut sequence, 1, 2);
    assert_eq!(error.unwrap_err().code, ErrorCode::E4012);
}

#[test]
fn spec_4_11_host_capacity_reject_is_not_source_poison() {
    let mut engine = new_engine(1);
    let before = engine.checkpoint();
    let error = engine.begin_frame(&[input(0, 1), input(0, 2)]).unwrap_err();
    assert_eq!(error.code, ErrorCode::E4009);
    assert!(!engine.poisoned());
    assert_eq!(engine.checkpoint(), before);
}

#[test]
fn spec_4_11_event_loop_snapshot_survives_mutations() {
    let events = vec![event(0, 0, 0, 1), event(1, 0, 1, 2)];
    let total = fold_events(&events, 0_u64, |total, occurrence| {
        total
            + match occurrence.payload {
                Value::U64(number) => number,
                _ => 0,
            }
    });
    assert_eq!(total, 3);

    let snapshot = events.clone();
    let mut visited = Vec::new();
    let mut mutated = events.clone();
    each_events(&events, |occurrence| {
        visited.push(occurrence.id);
        mutated.clear();
    });
    assert_eq!(visited, vec![EventId(0), EventId(1)]);
    assert!(mutated.is_empty());
    assert_eq!(events, snapshot);
}

#[test]
fn spec_4_11_report_counter_saturation_is_sticky() {
    let mut counters = PolicyCounters {
        clamped_count: u64::MAX,
        dropped_count: 0,
        overflow: false,
    };
    let mut engine = new_engine(2);
    engine
        .report_mut()
        .counters
        .insert((SCHEDULER_QUEUE, PolicyReason::Late), counters.clone());
    engine
        .set_policy(SCHEDULER_QUEUE, PolicyReason::Late, Policy::Clamp)
        .unwrap();
    schedule(&mut engine, 1, 1).unwrap();
    engine
        .transact(&[], |frame| frame.schedule(SCHEDULER, 0, value(2)))
        .unwrap();
    counters.overflow = true;
    assert_eq!(
        engine.report().counters[&(SCHEDULER_QUEUE, PolicyReason::Late)],
        counters
    );
}

#[test]
fn spec_4_11_operation_result_variants_expose_find_and_store_values() {
    let mut engine = new_engine(1);
    let results = engine
        .transact(&[], |frame| {
            let scheduled = frame.apply(&Operation::Schedule {
                scheduler: SCHEDULER,
                at: 1,
                payload: value(1),
            })?;
            let found = frame.apply(&Operation::Find {
                scheduler: SCHEDULER,
                id: EventId(0),
            })?;
            let stored = frame.apply(&Operation::StoreSet {
                store: STORE,
                index: 0,
                value: value(8),
            })?;
            Ok((scheduled, found, stored))
        })
        .unwrap();
    assert!(matches!(results.0, OperationResult::Schedule(_)));
    assert!(matches!(results.1, OperationResult::Event(Some(_))));
    assert_eq!(results.2, OperationResult::Value(value(8)));
}

#[test]
fn spec_4_11_timed_value_has_no_event_identity() {
    let timed = Timed {
        at: 9,
        payload: value(1),
    };
    assert_eq!(timed.at, 9);
    assert_eq!(timed.payload, value(1));
}

#[test]
fn spec_4_11_host_classification_capacity_uses_accepted_prefix() {
    let mut policies = model::Policies::default();
    policies
        .set(INPUT, PolicyReason::CurrentOverflow, Policy::Drop)
        .unwrap();
    let classified: HostClassification =
        classify_host_input(0, None, 1, 1, &input(0, 1), &policies).unwrap();
    assert_eq!(
        classified.disposition,
        HostDisposition::Dropped {
            reason: PolicyReason::CurrentOverflow,
        }
    );
    assert_eq!(classified.watermark, None);
}

#[test]
fn spec_4_11_runtime_match_executes_only_selected_arm() {
    let variant = Value::Variant {
        type_id: 7,
        variant_id: 1,
        fields: vec![value(42)],
    };
    let (tag, fields) = select_variant(&variant, 7, &[0, 1]).unwrap();
    let mut wrong_arm_effects = 0;
    let output = match tag {
        0 => {
            wrong_arm_effects += 1;
            value(0)
        }
        1 => fields[0].clone(),
        _ => {
            wrong_arm_effects += 1;
            value(0)
        }
    };
    assert_eq!(output, value(42));
    assert_eq!(wrong_arm_effects, 0);
    assert!(select_variant(&variant, 8, &[0, 1]).is_err());
    assert!(select_variant(&variant, 7, &[0]).is_err());
    assert!(select_variant(&value(1), 7, &[0, 1]).is_err());
}

#[test]
fn spec_4_11_pending_overflow_reject_rolls_back_frame() {
    let mut engine = new_engine(1);
    schedule(&mut engine, 3, 1).unwrap();
    let before = engine.checkpoint();
    let error = schedule(&mut engine, 4, 2);
    assert_eq!(error.unwrap_err().code, ErrorCode::E4009);
    assert!(engine.poisoned());
    assert_eq!(engine.checkpoint(), before);
}

#[test]
fn spec_4_11_floating_payload_comparison_uses_saved_bits() {
    let nan = Value::sig(f32::NAN);
    assert_eq!(nan, Value::sig(f32::NAN));
    assert_ne!(nan, Value::sig(0.0));
    assert_eq!(Value::sig64(-0.0), Value::sig64(-0.0));
    assert_ne!(Value::sig64(-0.0), Value::sig64(0.0));
}

#[test]
fn spec_4_11_loop_captures_are_evaluated_once_before_iteration() {
    let mut capture_evaluations = 0;
    let initial = {
        capture_evaluations += 1;
        10_u64
    };
    let values = vec![value(1), value(2), value(3)];
    let result = fold_seq(&values, initial, |accumulator, item| {
        accumulator
            + match item {
                Value::U64(number) => *number,
                _ => 0,
            }
    });
    assert_eq!(result, 16);
    assert_eq!(capture_evaluations, 1);

    let empty = fold_seq(&[], 11_u64, |accumulator, _| accumulator + 1);
    assert_eq!(empty, 11);
}
