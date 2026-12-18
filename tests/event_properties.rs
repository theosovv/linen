#[path = "../test-support/reference/event/generator.rs"]
mod generator;
#[path = "../test-support/reference/event/model.rs"]
mod model;

use std::collections::BTreeSet;

use generator::{GeneratedFrame, GeneratedScript};
use model::{
    Direction, EventCheckpoint, EventEngine, EventId, Operation, OperationResult, Policy,
    PolicyReason, QueueId, SchedulerId, StoreId, Value,
};

const INPUT: QueueId = QueueId(0);
const SCHEDULER_QUEUE: QueueId = QueueId(1);
const OUTPUT: QueueId = QueueId(2);
const SCHEDULER: SchedulerId = SchedulerId(0);
const STORE: StoreId = StoreId(0);
const CAPACITY: usize = 4;

#[derive(Debug, PartialEq)]
struct RunOutput {
    results: Vec<Vec<OperationResult>>,
    checkpoints: Vec<EventCheckpoint>,
    final_checkpoint: EventCheckpoint,
}

fn configured_engine(trace_capacity: usize, trace_enabled: bool) -> EventEngine {
    let mut engine = EventEngine::new(512, trace_capacity);
    engine.set_trace_enabled(trace_enabled);
    engine.add_queue(INPUT, Direction::Input, CAPACITY).unwrap();
    engine
        .add_queue(OUTPUT, Direction::Output, CAPACITY)
        .unwrap();
    engine
        .add_scheduler(SCHEDULER, SCHEDULER_QUEUE, CAPACITY)
        .unwrap();
    engine
        .add_store(STORE, vec![Value::U64(3), Value::U64(5)])
        .unwrap();
    for queue in [INPUT, SCHEDULER_QUEUE, OUTPUT] {
        for reason in [
            PolicyReason::Late,
            PolicyReason::CurrentOverflow,
            PolicyReason::PendingOverflow,
        ] {
            engine.set_policy(queue, reason, Policy::Drop).unwrap();
        }
    }
    engine
}

fn run_frame(engine: &mut EventEngine, frame: &GeneratedFrame) -> Vec<OperationResult> {
    engine
        .transact(&frame.inputs, |transaction| {
            let mut results = Vec::with_capacity(frame.operations.len());
            for operation in &frame.operations {
                results.push(transaction.apply(operation)?);
            }
            Ok(results)
        })
        .unwrap()
}

fn run_with_engine(
    engine: &mut EventEngine,
    script: &GeneratedScript,
    partitions: &[usize],
) -> RunOutput {
    assert!(!partitions.is_empty());
    assert!(partitions.iter().all(|partition| *partition > 0));
    let mut results = Vec::new();
    let mut checkpoints = Vec::new();
    let mut allocated = BTreeSet::new();
    let mut frame_index = 0;
    let mut partition_index = 0;
    while frame_index < script.frames.len() {
        let chunk = partitions[partition_index % partitions.len()];
        partition_index += 1;
        let end = (frame_index + chunk).min(script.frames.len());
        for frame in &script.frames[frame_index..end] {
            let frame_results = run_frame(engine, frame);
            for (operation, result) in frame.operations.iter().zip(&frame_results) {
                if matches!(
                    operation,
                    Operation::Emit { .. } | Operation::Schedule { .. }
                ) {
                    let OperationResult::Schedule(result) = result else {
                        panic!("schedule operation must return ScheduleResult")
                    };
                    assert!(allocated.insert(result.id), "EventId reused before reset");
                }
            }
            results.push(frame_results);
            checkpoints.push(engine.checkpoint());
            assert_bounded_and_ordered(engine);
        }
        frame_index = end;
    }
    let mut committed = BTreeSet::new();
    for record in &engine.trace().records {
        assert!(
            committed.insert(record.occurrence.id),
            "occurrence committed twice"
        );
    }
    RunOutput {
        results,
        checkpoints,
        final_checkpoint: engine.checkpoint(),
    }
}

fn run_script(
    script: &GeneratedScript,
    partitions: &[usize],
    trace_capacity: usize,
    trace_enabled: bool,
) -> (EventEngine, RunOutput) {
    let mut engine = configured_engine(trace_capacity, trace_enabled);
    let output = run_with_engine(&mut engine, script, partitions);
    (engine, output)
}

fn assert_bounded_and_ordered(engine: &EventEngine) {
    assert!(engine.scheduler_pending(SCHEDULER).len() <= CAPACITY);
    assert!(engine.scheduler_current(SCHEDULER).len() <= CAPACITY);
    assert!(engine.queue_current(OUTPUT).len() <= CAPACITY);
    assert!(engine.queue_current(INPUT).len() <= CAPACITY);
    assert_eq!(engine.store_values(STORE).len(), 2);
    assert_ordered(engine.scheduler_pending(SCHEDULER));
    assert_ordered(engine.scheduler_current(SCHEDULER));
    assert_ordered(engine.queue_current(OUTPUT));
    assert_ordered(engine.queue_current(INPUT));
    for event in engine.scheduler_pending(SCHEDULER) {
        assert!(event.at >= engine.current_sample());
    }
}

fn assert_ordered(events: &[model::Occurrence]) {
    assert!(
        events
            .windows(2)
            .all(|pair| { (pair[0].at, pair[0].sequence) <= (pair[1].at, pair[1].sequence) })
    );
}

fn assert_same_semantics(left: &EventCheckpoint, right: &EventCheckpoint) {
    assert_eq!(left.current_sample, right.current_sample);
    assert_eq!(left.event_cursor, right.event_cursor);
    assert_eq!(left.queue_cursors, right.queue_cursors);
    assert_eq!(left.scheduler_cursors, right.scheduler_cursors);
    assert_eq!(left.pending, right.pending);
    assert_eq!(left.stores, right.stores);
    assert_eq!(left.report, right.report);
}

#[test]
fn spec_4_11_generated_sequences_preserve_capacity_order_and_id_uniqueness() {
    for seed in 0..32 {
        let script = generator::script(seed, 32, 16);
        let (_, output) = run_script(&script, &[1], usize::MAX, true);
        assert_eq!(output.results.len(), 32);
        assert_eq!(output.checkpoints.len(), 32);
        assert!(output.final_checkpoint.event_cursor.next <= 24 * 32);
    }
}

#[test]
fn spec_4_11_generated_sequences_are_partition_invariant() {
    for seed in 32..40 {
        let script = generator::script(seed, 24, 12);
        let (_, expected) = run_script(&script, &[1], usize::MAX, true);
        for partitions in [vec![3], vec![64, 127, 128, 256], vec![2, 1, 4, 3]] {
            let (_, actual) = run_script(&script, &partitions, usize::MAX, true);
            assert_eq!(actual, expected, "seed {seed}, partitions {partitions:?}");
        }
    }
}

#[test]
fn spec_4_11_trace_capacity_and_enablement_do_not_change_semantics() {
    for seed in 40..48 {
        let script = generator::script(seed, 24, 16);
        let (_, full) = run_script(&script, &[1, 3, 2], usize::MAX, true);
        let (_, zero) = run_script(&script, &[1, 3, 2], 0, true);
        let (_, prefix) = run_script(&script, &[1, 3, 2], 1, true);
        let (_, disabled) = run_script(&script, &[1, 3, 2], 0, false);

        for actual in [&zero, &prefix, &disabled] {
            assert_eq!(actual.results, full.results, "seed {seed}");
            assert_same_semantics(&actual.final_checkpoint, &full.final_checkpoint);
        }
        assert!(zero.final_checkpoint.trace.records.is_empty());
        assert_eq!(
            zero.final_checkpoint.trace.metadata.omitted_count as usize,
            full.final_checkpoint.trace.records.len()
        );
        assert_eq!(prefix.final_checkpoint.trace.records.len(), 1);
        assert_eq!(
            prefix.final_checkpoint.trace.records[0],
            full.final_checkpoint.trace.records[0]
        );
        assert!(!disabled.final_checkpoint.trace.metadata.overflow);
    }
}

#[test]
fn spec_4_11_reset_replay_and_two_engines_match_fresh_execution() {
    for seed in 48..56 {
        let script = generator::script(seed, 20, 12);
        let (mut reset_engine, expected) = run_script(&script, &[1, 2, 4], usize::MAX, true);
        reset_engine.reset();
        let replayed = run_with_engine(&mut reset_engine, &script, &[1, 2, 4]);
        assert_eq!(replayed, expected, "reset seed {seed}");

        let mut first = configured_engine(usize::MAX, true);
        let mut second = configured_engine(usize::MAX, true);
        let midpoint = script.frames.len() / 2;
        let first_prefix = GeneratedScript {
            frames: script.frames[..midpoint].to_vec(),
        };
        let first_suffix = GeneratedScript {
            frames: script.frames[midpoint..].to_vec(),
        };
        let first_results = run_with_engine(&mut first, &first_prefix, &[1, 2, 4]);
        let second_results = run_with_engine(&mut second, &script, &[1, 2, 4]);
        let suffix_results = run_with_engine(&mut first, &first_suffix, &[1, 2, 4]);
        assert_eq!(
            first.checkpoint(),
            second.checkpoint(),
            "engine seed {seed}"
        );
        assert_eq!(second_results, expected);
        let combined = first_results
            .results
            .into_iter()
            .chain(suffix_results.results)
            .collect::<Vec<_>>();
        assert_eq!(combined, expected.results);
    }
}

#[test]
fn spec_4_11_generated_late_failure_restores_checkpoint_and_reset_replays() {
    for seed in 56..64 {
        let script = generator::script(seed, 16, 12);
        let committed = GeneratedScript {
            frames: script.frames[..4].to_vec(),
        };
        let mut engine = configured_engine(usize::MAX, true);
        run_with_engine(&mut engine, &committed, &[1, 3]);
        let before = engine.checkpoint();
        let failed_frame = &script.frames[4];
        let error = engine.transact(&failed_frame.inputs, |transaction| {
            for operation in &failed_frame.operations {
                transaction.apply(operation)?;
            }
            transaction.apply(&Operation::Fail)
        });
        assert_eq!(error.unwrap_err().code, model::ErrorCode::E4001);
        assert!(engine.poisoned());
        assert_eq!(engine.checkpoint(), before, "rollback seed {seed}");

        let (_, expected) = run_script(&script, &[1, 3], usize::MAX, true);
        engine.reset();
        let replayed = run_with_engine(&mut engine, &script, &[1, 3]);
        assert_eq!(replayed, expected, "reset replay seed {seed}");
    }
}

#[test]
fn spec_4_11_completed_events_do_not_grow_pending_or_identity_state() {
    let script = generator::script(64, 64, 16);
    let (engine, output) = run_script(&script, &[1, 3, 64], usize::MAX, true);
    assert!(engine.scheduler_pending(SCHEDULER).len() <= CAPACITY);
    assert!(engine.scheduler_current(SCHEDULER).len() <= CAPACITY);
    assert_eq!(output.final_checkpoint.stores[&STORE].len(), 2);
    let ids: BTreeSet<EventId> = output
        .final_checkpoint
        .trace
        .records
        .iter()
        .map(|record| record.occurrence.id)
        .collect();
    assert_eq!(ids.len(), output.final_checkpoint.trace.records.len());
}
