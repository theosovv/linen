mod common;

#[path = "../test-support/reference/event/model.rs"]
mod model;

use std::panic::{AssertUnwindSafe, catch_unwind};

use linen::vm::VmRuntimeError;
use linen::{
    EngineConfig, ErrorCode, EventConfig, EventDirection, EventError, EventLoopDescriptor,
    EventPolicy, EventPolicyEntry, EventPolicyReason, EventScalar, EventScalarType, EventState,
    EventStreamDescriptor, OfflineEventInput, QueueId, RenderConfig,
};

const INPUT_Q: QueueId = QueueId::new(0);

fn input_descriptor(capacity: u64) -> EventStreamDescriptor {
    EventStreamDescriptor {
        id: INPUT_Q,
        name: "inp".to_string(),
        direction: EventDirection::Input,
        capacity,
        payload_layout_bytes: 4,
        payload_leaves: vec![EventScalarType::Sig],
    }
}

fn config_with_policies(
    late: EventPolicy,
    out_of_order: EventPolicy,
    current_overflow: EventPolicy,
    mutation_limit: u64,
) -> EventConfig {
    EventConfig {
        max_event_mutations_per_frame: mutation_limit,
        policies: vec![
            EventPolicyEntry {
                queue: INPUT_Q,
                reason: EventPolicyReason::Late,
                policy: late,
            },
            EventPolicyEntry {
                queue: INPUT_Q,
                reason: EventPolicyReason::OutOfOrder,
                policy: out_of_order,
            },
            EventPolicyEntry {
                queue: INPUT_Q,
                reason: EventPolicyReason::CurrentOverflow,
                policy: current_overflow,
            },
        ],
        trace_capacity: Some(64),
    }
}

#[test]
fn spec_4_11_late_clamp_then_current_overflow_drop_records_both_policies() {
    // CurrentOverflow Reject: host pre-dispatch E4009, no mutation/report/poison/staging leak.
    let reject_cfg = config_with_policies(
        EventPolicy::Clamp,
        EventPolicy::Reject,
        EventPolicy::Reject,
        u64::MAX,
    );
    let mut state = EventState::new(&[input_descriptor(1)], &[], &[], &reject_cfg).unwrap();
    state
        .begin_frame(Some(&mut OfflineEventInput::default()), 0)
        .unwrap();
    state.commit_frame();
    let mut input = OfflineEventInput::default();
    input.push(INPUT_Q, 1, vec![EventScalar::sig(1.0)]).unwrap();
    input.push(INPUT_Q, 0, vec![EventScalar::sig(2.0)]).unwrap();

    let frame_error = state
        .begin_frame(Some(&mut input), 1)
        .expect_err("second current input must reject CurrentOverflow");
    assert!(frame_error.pre_dispatch);
    assert_eq!(frame_error.error.code(), ErrorCode::EventCapacity);
    assert!(matches!(
        frame_error.error,
        EventError::Rejected {
            reason: EventPolicyReason::CurrentOverflow,
            policy: EventPolicy::Reject,
            at: 0,
            capacity: Some(1),
            sample_index: 1,
            ..
        }
    ));
    assert_eq!(state.mutation_used(), 0);
    assert!(state.report().first_affected().is_none());
    assert!(state.trace().records().is_empty());
    assert!(!input.events()[0].dispatched());
    assert!(!input.events()[1].dispatched());
    assert!(
        state.begin_frame(None, 1).is_ok(),
        "host pre-dispatch reject must not poison EventState"
    );

    // CurrentOverflow Drop: current holds A only, report has Late Clamp and CurrentOverflow Drop.
    let drop_cfg = config_with_policies(
        EventPolicy::Clamp,
        EventPolicy::Reject,
        EventPolicy::Drop,
        u64::MAX,
    );
    let mut state = EventState::new(&[input_descriptor(1)], &[], &[], &drop_cfg).unwrap();
    state
        .begin_frame(Some(&mut OfflineEventInput::default()), 0)
        .unwrap();
    state.commit_frame();
    let mut input = OfflineEventInput::default();
    input.push(INPUT_Q, 1, vec![EventScalar::sig(1.0)]).unwrap();
    input.push(INPUT_Q, 0, vec![EventScalar::sig(2.0)]).unwrap();

    state.begin_frame(Some(&mut input), 1).unwrap();
    state.commit_frame();

    assert_eq!(state.current_len(0), 1);
    let values = state.current_values(0);
    assert_eq!(values.len(), 4);
    assert_eq!(values[0], EventScalar::U64(0));
    assert_eq!(values[1], EventScalar::U64(1));
    assert_eq!(values[2], EventScalar::U64(0));
    assert_eq!(values[3], EventScalar::Sig(1.0_f32.to_bits()));
    assert_eq!(state.trace().records().len(), 1);
    assert_eq!(state.trace().records()[0].id, 0);
    assert_eq!(state.mutation_used(), 2);

    let late = state
        .report()
        .get(INPUT_Q, EventPolicyReason::Late)
        .unwrap();
    assert_eq!(late.counters.clamped_count, 1);
    assert_eq!(late.counters.dropped_count, 0);
    let overflow = state
        .report()
        .get(INPUT_Q, EventPolicyReason::CurrentOverflow)
        .unwrap();
    assert_eq!(overflow.counters.clamped_count, 0);
    assert_eq!(overflow.counters.dropped_count, 1);
    let first = state.report().first_affected().unwrap();
    assert_eq!(first.reason, EventPolicyReason::Late);
    assert_eq!(first.policy, EventPolicy::Clamp);
    assert_eq!(first.sample_index, 1);
    assert!(input.events()[0].dispatched());
    assert!(input.events()[1].dispatched());

    // Strict mutation budget = 1 allows A (1) but not B's dispatched drop (1 more).
    let tight_cfg = config_with_policies(
        EventPolicy::Clamp,
        EventPolicy::Reject,
        EventPolicy::Drop,
        1,
    );
    let mut tight = EventState::new(&[input_descriptor(1)], &[], &[], &tight_cfg).unwrap();
    tight
        .begin_frame(Some(&mut OfflineEventInput::default()), 0)
        .unwrap();
    tight.commit_frame();
    let mut input = OfflineEventInput::default();
    input.push(INPUT_Q, 1, vec![EventScalar::sig(1.0)]).unwrap();
    input.push(INPUT_Q, 0, vec![EventScalar::sig(2.0)]).unwrap();
    let error = tight
        .begin_frame(Some(&mut input), 1)
        .expect_err("budget 1 must fail on second host mutation");
    assert_eq!(error.error.code(), ErrorCode::MutationLimit);
}

#[test]
fn spec_4_11_out_of_order_clamp_then_current_overflow_drop_counts_and_keeps_first() {
    let cfg = config_with_policies(
        EventPolicy::Reject,
        EventPolicy::Clamp,
        EventPolicy::Drop,
        u64::MAX,
    );
    let mut state = EventState::new(&[input_descriptor(1)], &[], &[], &cfg).unwrap();
    // Frame 0: future input at 50 accepted -> watermark becomes 50, current stays empty.
    let mut input = OfflineEventInput::default();
    input
        .push(INPUT_Q, 50, vec![EventScalar::sig(9.0)])
        .unwrap();
    state.begin_frame(Some(&mut input), 0).unwrap();
    state.commit_frame();
    assert_eq!(state.current_len(0), 0);
    assert!(!input.events()[0].dispatched());

    // At frame 1, both at=1 inputs are OutOfOrder relative to watermark 50 and clamp to at=1.
    input.push(INPUT_Q, 1, vec![EventScalar::sig(1.0)]).unwrap();
    input.push(INPUT_Q, 1, vec![EventScalar::sig(2.0)]).unwrap();
    state.begin_frame(Some(&mut input), 1).unwrap();
    state.commit_frame();

    assert_eq!(state.current_len(0), 1);
    assert_eq!(
        state.current_values(0)[3],
        EventScalar::Sig(1.0_f32.to_bits()),
        "first canonical input is kept and later overflow input dropped"
    );
    let ooo = state
        .report()
        .get(INPUT_Q, EventPolicyReason::OutOfOrder)
        .unwrap();
    assert_eq!(ooo.counters.clamped_count, 2);
    assert_eq!(ooo.counters.dropped_count, 0);
    let overflow = state
        .report()
        .get(INPUT_Q, EventPolicyReason::CurrentOverflow)
        .unwrap();
    assert_eq!(overflow.counters.dropped_count, 1);
    assert_eq!(state.trace().records().len(), 1);

    // With CurrentOverflow Reject, the first clamped input applies, second raises E4009 CurrentOverflow pre-dispatch.
    let reject_cfg = config_with_policies(
        EventPolicy::Reject,
        EventPolicy::Clamp,
        EventPolicy::Reject,
        u64::MAX,
    );
    let mut state = EventState::new(&[input_descriptor(1)], &[], &[], &reject_cfg).unwrap();
    let mut input = OfflineEventInput::default();
    input
        .push(INPUT_Q, 50, vec![EventScalar::sig(9.0)])
        .unwrap();
    state.begin_frame(Some(&mut input), 0).unwrap();
    state.commit_frame();
    input.push(INPUT_Q, 1, vec![EventScalar::sig(1.0)]).unwrap();
    input.push(INPUT_Q, 1, vec![EventScalar::sig(2.0)]).unwrap();
    let error = state
        .begin_frame(Some(&mut input), 1)
        .expect_err("second out-of-order current input hits CurrentOverflow Reject");
    assert!(error.pre_dispatch);
    assert_eq!(error.error.code(), ErrorCode::EventCapacity);
}

fn model_policy(policy: EventPolicy) -> model::Policy {
    match policy {
        EventPolicy::Reject => model::Policy::Reject,
        EventPolicy::Clamp => model::Policy::Clamp,
        EventPolicy::Drop => model::Policy::Drop,
    }
}

fn model_reason_tag(reason: model::PolicyReason) -> u64 {
    match reason {
        model::PolicyReason::Late => 0,
        model::PolicyReason::OutOfOrder => 1,
        model::PolicyReason::CurrentOverflow => 2,
        model::PolicyReason::PendingOverflow => 3,
    }
}

fn production_occurrence_tuple(values: &[EventScalar]) -> (u64, u64, u64, u32) {
    let EventScalar::U64(id) = values[0] else {
        panic!("id U64")
    };
    let EventScalar::U64(at) = values[1] else {
        panic!("at U64")
    };
    let EventScalar::U64(sequence) = values[2] else {
        panic!("sequence U64")
    };
    let EventScalar::Sig(bits) = values[3] else {
        panic!("payload Sig")
    };
    (id, at, sequence, bits)
}

fn model_occurrence_tuple(occurrence: &model::Occurrence) -> (u64, u64, u64, u32) {
    let model::Value::Sig(bits) = occurrence.payload else {
        panic!("payload Sig")
    };
    (occurrence.id.0, occurrence.at, occurrence.sequence, bits)
}

#[test]
fn spec_4_11_host_non_reject_differential_matches_independent_model() {
    let future_at = 64_u64; // beyond compared frames 0..32 so no staged future becomes due inside window.
    for seed in 0..24_u64 {
        for capacity in [1_u64, 2, 3] {
            let late_policies = [EventPolicy::Clamp, EventPolicy::Drop];
            let late = late_policies[(seed as usize) % 2];
            let ooo = late_policies[((seed / 2) as usize) % 2];
            let config = config_with_policies(late, ooo, EventPolicy::Drop, u64::MAX);
            let mut state =
                EventState::new(&[input_descriptor(capacity)], &[], &[], &config).unwrap();

            let mut expected_engine = model::EventEngine::new(u64::MAX, 64);
            expected_engine
                .add_queue(
                    model::QueueId(0),
                    model::Direction::Input,
                    capacity as usize,
                )
                .unwrap();
            expected_engine
                .set_policy(
                    model::QueueId(0),
                    model::PolicyReason::Late,
                    model_policy(late),
                )
                .unwrap();
            expected_engine
                .set_policy(
                    model::QueueId(0),
                    model::PolicyReason::OutOfOrder,
                    model_policy(ooo),
                )
                .unwrap();
            expected_engine
                .set_policy(
                    model::QueueId(0),
                    model::PolicyReason::CurrentOverflow,
                    model::Policy::Drop,
                )
                .unwrap();

            let mut input = OfflineEventInput::default();
            let mut rng = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(12345);

            for frame_index in 0..32_u64 {
                let count = (rng as usize) % 5;
                let mut model_inputs = Vec::new();
                for item_index in 0..count {
                    rng = rng.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    let choice = (rng >> 32) % 4;
                    let at = match choice {
                        0 => frame_index.saturating_sub(2),
                        1 => frame_index.saturating_sub(1),
                        2 => frame_index,
                        _ => future_at,
                    };
                    let payload_value =
                        ((seed * 100 + frame_index * 10 + item_index as u64) % 97) as f32;
                    input
                        .push(INPUT_Q, at, vec![EventScalar::sig(payload_value)])
                        .unwrap();
                    model_inputs.push(model::HostInput {
                        queue: model::QueueId(0),
                        at,
                        payload: model::Value::sig(payload_value),
                    });
                }

                state.begin_frame(Some(&mut input), frame_index).unwrap();
                state.commit_frame();
                let expected_current = expected_engine
                    .transact(&model_inputs, |transaction| {
                        Ok(transaction.queue_current(model::QueueId(0)).to_vec())
                    })
                    .unwrap();

                let actual_current = state
                    .current_values(0)
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|chunk| production_occurrence_tuple(chunk))
                    .collect::<Vec<_>>();
                let expected_current_tuples = expected_current
                    .iter()
                    .map(model_occurrence_tuple)
                    .collect::<Vec<_>>();
                assert_eq!(
                    actual_current, expected_current_tuples,
                    "seed {seed} capacity {capacity} frame {frame_index} current parity"
                );

                let actual_trace = state
                    .trace()
                    .records()
                    .iter()
                    .map(|record| {
                        let EventScalar::Sig(bits) = record.payload()[0] else {
                            panic!("Sig trace payload")
                        };
                        (
                            record.queue.index() as u64,
                            record.id,
                            record.at,
                            record.sequence,
                            bits,
                        )
                    })
                    .collect::<Vec<_>>();
                let expected_trace = expected_engine
                    .trace()
                    .records
                    .iter()
                    .map(|record| {
                        let (id, at, sequence, bits) = model_occurrence_tuple(&record.occurrence);
                        (record.queue.0 as u64, id, at, sequence, bits)
                    })
                    .collect::<Vec<_>>();
                assert_eq!(
                    actual_trace, expected_trace,
                    "seed {seed} capacity {capacity} frame {frame_index} trace parity"
                );
                assert_eq!(
                    state.trace().overflow(),
                    expected_engine.trace().metadata.overflow
                );
                assert_eq!(
                    state.trace().omitted_count(),
                    expected_engine.trace().metadata.omitted_count
                );
                assert_eq!(
                    state.trace().first_omitted_sample(),
                    expected_engine.trace().metadata.first_omitted_sample
                );
                assert_eq!(
                    state.trace().counter_overflow(),
                    expected_engine.trace().metadata.counter_overflow
                );

                let mut actual_counters = state
                    .report()
                    .entries()
                    .iter()
                    .filter(|entry| {
                        entry.counters.clamped_count != 0
                            || entry.counters.dropped_count != 0
                            || entry.counters.counter_overflow
                    })
                    .map(|entry| {
                        (
                            entry.queue.index() as u64,
                            entry.reason.tag(),
                            entry.counters.clamped_count,
                            entry.counters.dropped_count,
                            entry.counters.counter_overflow,
                        )
                    })
                    .collect::<Vec<_>>();
                actual_counters.sort_by_key(|entry| (entry.0, entry.1));
                let mut expected_counters = expected_engine
                    .report()
                    .counters
                    .iter()
                    .filter(|(_, counters)| {
                        counters.clamped_count != 0
                            || counters.dropped_count != 0
                            || counters.overflow
                    })
                    .map(|((queue, reason), counters)| {
                        (
                            queue.0 as u64,
                            model_reason_tag(*reason),
                            counters.clamped_count,
                            counters.dropped_count,
                            counters.overflow,
                        )
                    })
                    .collect::<Vec<_>>();
                expected_counters.sort_by_key(|entry| (entry.0, entry.1));
                assert_eq!(
                    actual_counters, expected_counters,
                    "seed {seed} capacity {capacity} frame {frame_index} report counters parity"
                );
            }
        }
    }
}

#[test]
fn spec_4_11_future_accepted_host_input_gets_id_and_mutation_at_due_insertion() {
    let cfg = EventConfig {
        max_event_mutations_per_frame: 1,
        policies: Vec::new(),
        trace_capacity: Some(16),
    };
    let mut state = EventState::new(&[input_descriptor(2)], &[], &[], &cfg).unwrap();
    let mut input = OfflineEventInput::default();
    input.push(INPUT_Q, 5, vec![EventScalar::sig(3.0)]).unwrap();

    for frame_index in 0..5_u64 {
        state.begin_frame(Some(&mut input), frame_index).unwrap();
        assert_eq!(
            state.mutation_used(),
            0,
            "future staged input costs 0 mutations at arrival"
        );
        assert_eq!(state.current_len(0), 0);
        assert!(state.trace().records().is_empty());
        assert!(!input.events()[0].dispatched());
        state.commit_frame();
    }

    state.begin_frame(Some(&mut input), 5).unwrap();
    state.commit_frame();
    assert_eq!(state.mutation_used(), 1);
    assert_eq!(state.current_len(0), 1);
    assert_eq!(state.current_values(0)[0], EventScalar::U64(0));
    assert_eq!(state.current_values(0)[2], EventScalar::U64(0));
    assert_eq!(state.trace().records().len(), 1);
    assert_eq!(state.trace().records()[0].at, 5);
    assert!(input.events()[0].dispatched());
}

#[test]
fn spec_4_11_event_state_rejects_bad_descriptors_and_sparse_controls_without_panic() {
    let base_loop = EventLoopDescriptor {
        control: usize::MAX,
        stream: 0,
        capacity: 2,
        leaves_per_event: 4,
        leaf_types: vec![
            EventScalarType::U64,
            EventScalarType::U64,
            EventScalarType::U64,
            EventScalarType::Sig,
        ],
    };
    let state = catch_unwind(AssertUnwindSafe(|| {
        EventState::new(
            &[input_descriptor(2)],
            &[],
            std::slice::from_ref(&base_loop),
            &EventConfig::default(),
        )
    }));
    let state = state
        .unwrap_or_else(|_| panic!("EventState::new panicked on sparse usize::MAX loop control"))
        .expect("valid descriptor with sparse control is supported without dense vector resize");
    let mut state = state;
    // Simulate one current entry via scheduler/stream? Just check loop_len initially 0 and begin_loop works without panic.
    state.begin_loop(usize::MAX);
    assert_eq!(state.loop_len(usize::MAX), 0);

    let duplicate_control = vec![
        base_loop.clone(),
        EventLoopDescriptor {
            control: usize::MAX,
            ..base_loop.clone()
        },
    ];
    assert!(
        EventState::new(
            &[input_descriptor(2)],
            &[],
            &duplicate_control,
            &EventConfig::default()
        )
        .is_err(),
        "duplicate loop control descriptors must be rejected"
    );

    let mut wrong_leaves = base_loop.clone();
    wrong_leaves.leaf_types[3] = EventScalarType::U64;
    assert!(
        EventState::new(
            &[input_descriptor(2)],
            &[],
            &[wrong_leaves],
            &EventConfig::default()
        )
        .is_err(),
        "loop descriptor leaf_types must match stream leaf_types"
    );

    let huge_capacity_loop = EventLoopDescriptor {
        control: 0,
        stream: 0,
        capacity: u64::MAX / 8,
        leaves_per_event: 4,
        leaf_types: base_loop.leaf_types.clone(),
    };
    let huge = catch_unwind(AssertUnwindSafe(|| {
        EventState::new(
            &[input_descriptor(2)],
            &[],
            &[huge_capacity_loop],
            &EventConfig::default(),
        )
    }));
    assert!(
        matches!(huge, Ok(Err(_))),
        "impossible Vec byte capacity must return typed error, not panic/OOM abort"
    );

    let huge_trace = EventConfig {
        trace_capacity: Some(usize::MAX),
        ..EventConfig::default()
    };
    let trace_result = catch_unwind(AssertUnwindSafe(|| {
        EventState::new(&[input_descriptor(2)], &[], &[], &huge_trace)
    }));
    assert!(
        matches!(trace_result, Ok(Err(_))),
        "usize::MAX trace capacity must return typed config error, not panic"
    );
}

fn compile_exec(source: &str) -> linen::ExecutableProgram {
    linen::compile_executable_modules(
        &common::stdlib_sources("input.ln", source),
        linen::CompileConfig::default(),
        RenderConfig {
            sample_rate: 48_000,
            block_size: 8,
            ..RenderConfig::default()
        },
    )
    .unwrap()
    .result
    .expect("stdlib test source must compile")
}

fn zero_budget_engine(program: &linen::ExecutableProgram, limit: u64) -> linen::Engine<'_> {
    program
        .create_engine_with_event_config(
            EngineConfig {
                sample_rate: 48_000,
                block_size: 8,
                ..EngineConfig::default()
            },
            &EventConfig {
                max_event_mutations_per_frame: limit,
                ..EventConfig::default()
            },
        )
        .unwrap()
}

#[test]
fn spec_4_11_automation_idle_frames_consume_zero_store_mutation_budget() {
    let idle_source = r#"
use "stdlib/automation.ln" as automation;
let p1 = automation.ParameterId { value: u64(1) };
let p2 = automation.ParameterId { value: u64(2) };
event input parameters: Events<automation.ParameterEvent, 4>;
let initial: Seq<automation.ParameterState, 2> = [automation.parameter(p1, 1000.0), automation.parameter(p2, 2000.0)];
let bank = automation.parameter_bank(initial);
let updated = automation.apply(bank, initial, parameters);
let out: Sig = narrow(automation.value(bank, initial, p1));
render 1ms;
"#;
    let program = compile_exec(idle_source);
    let mut engine = zero_budget_engine(&program, 0);
    for _ in 0..4 {
        engine
            .render_with_events_into(&mut OfflineEventInput::default(), &mut [0.0_f32; 8])
            .expect("idle automation bank must render with max_event_mutations_per_frame = 0");
    }
    assert_eq!(engine.sample_index(), 32);

    // Idle bank with active ramp also fails budget 0 once it must persist advancing state, while exact Set output is analytic.
    let active_source = r#"
use "stdlib/automation.ln" as automation;
let p1 = automation.ParameterId { value: u64(1) };
event input parameters: Events<automation.ParameterEvent, 4>;
let initial: Seq<automation.ParameterState, 1> = [automation.parameter(p1, 0.0)];
let bank = automation.parameter_bank(initial);
let updated = automation.apply(bank, initial, parameters);
let out: Sig = narrow(automation.value(bank, initial, p1));
render 1ms;
"#;
    let active_program = compile_exec(active_source);
    let make_input = || {
        let mut input = OfflineEventInput::with_capacity(1);
        input.push(
            QueueId::new(0),
            0,
            vec![
                EventScalar::U64(1),
                EventScalar::U64(0),
                EventScalar::sig64(0.0),
                EventScalar::U64(1),
                EventScalar::sig64(2.0),
                EventScalar::U64(2),
                EventScalar::U64(0),
            ],
        );
        input
    };
    let mut limited = zero_budget_engine(&active_program, 1);
    let error = limited
        .render_with_events_into(&mut make_input(), &mut [0.0_f32; 8])
        .expect_err("active apply store_set after host input must exceed budget 1");
    assert!(matches!(
        error,
        VmRuntimeError::Event(ref event) if event.code() == ErrorCode::MutationLimit
    ));

    // One LinearTo at at = 0 yields exact samples [0, 1] followed by 30 samples of 2.
    let mut unlimited = zero_budget_engine(&active_program, 1_000);
    let mut input = make_input();
    let mut samples = Vec::new();
    for _ in 0..4 {
        let mut block = [0.0_f32; 8];
        unlimited
            .render_with_events_into(&mut input, &mut block)
            .unwrap();
        samples.extend_from_slice(&block);
    }
    let mut expected = vec![0.0_f32, 1.0];
    expected.extend([2.0_f32; 30]);
    assert_eq!(samples, expected);
}

#[test]
fn spec_4_11_latch_mono_idle_batch_consumes_zero_store_mutation_budget() {
    let source = r#"
use "stdlib/notes.ln" as notes;
event input notes_in: Events<notes.NoteEvent, 2>;
let state = notes.latch_mono(notes_in, notes.mono_idle(notes.A4));
let out: Sig = state.frequency_hz;
render 1ms;
"#;
    let program = compile_exec(source);
    let mut engine = zero_budget_engine(&program, 0);
    for _ in 0..4 {
        engine
            .render_with_events_into(&mut OfflineEventInput::default(), &mut [0.0_f32; 8])
            .expect("idle note latch must render with max_event_mutations_per_frame = 0");
    }
    assert_eq!(engine.sample_index(), 32);
}
