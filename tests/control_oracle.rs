#[path = "../test-support/reference/event/control.rs"]
mod control;
#[allow(dead_code)]
#[path = "../test-support/reference/envelope.rs"]
mod envelope;
#[path = "../test-support/reference/event/model.rs"]
mod model;
#[allow(dead_code)]
#[path = "../test-support/reference/pm.rs"]
mod pm;
#[path = "../test-support/reference/event/sequencer.rs"]
mod sequencer;

use control::{
    ControlErrorKind, MonoLatch, NoteEvent, NoteId, NoteIdCursor, ParameterBank, ParameterEvent,
    ParameterId, ResetPhase, mono_idle,
};
use envelope::{Adsr, Parameters};
use model::{
    Direction, EventEngine, EventId, EventTrace, Policy, PolicyReason, QueueId, SchedulerId, Timed,
    Value,
};
use pm::{PmPair, PmSine};
use sequencer::{Pattern, PatternMode, PatternPlayer};

const CUTOFF: ParameterId = ParameterId(1);
const SCHEDULER: SchedulerId = SchedulerId(0);
const QUEUE: QueueId = QueueId(1);

fn on(id: u64, frequency_hz: f32, velocity: f32) -> NoteEvent {
    NoteEvent::NoteOn {
        note_id: NoteId(id),
        frequency_hz,
        velocity,
    }
}

fn off(id: u64) -> NoteEvent {
    NoteEvent::NoteOff {
        note_id: NoteId(id),
    }
}

fn timed(at: u64, number: u64) -> Timed {
    Timed {
        at,
        payload: Value::U64(number),
    }
}

fn event_engine() -> EventEngine {
    let mut engine = EventEngine::new(64, 64);
    engine.add_scheduler(SCHEDULER, QUEUE, 8).unwrap();
    engine
}

#[test]
fn spec_4_11_mono_latch_has_final_gate_trigger_and_release_tail() {
    let mut latch = MonoLatch::new(440.0);
    let idle = latch.next_batch(0, &[]).unwrap();
    assert_eq!(idle, mono_idle(440.0));

    let off_on = latch.next_batch(1, &[off(1), on(2, 660.0, 0.7)]).unwrap();
    assert!(off_on.gate && off_on.trigger);
    assert_eq!(off_on.active_note, Some(NoteId(2)));
    assert_eq!(off_on.frequency_hz, 660.0);

    let held = latch.next_batch(2, &[]).unwrap();
    assert!(held.gate && !held.trigger);

    let mismatched = latch.next_batch(3, &[off(1)]).unwrap();
    assert!(mismatched.gate && !mismatched.trigger);
    assert_eq!(mismatched.active_note, Some(NoteId(2)));

    let on_off = latch.next_batch(4, &[on(3, 520.0, 0.6), off(3)]).unwrap();
    assert!(!on_off.gate && !on_off.trigger);
    assert_eq!(on_off.frequency_hz, 520.0);
    assert_eq!(on_off.velocity.to_bits(), 0.6_f32.to_bits());

    let reset = latch
        .next_batch(5, &[on(4, 220.0, 0.4), NoteEvent::NoteReset])
        .unwrap();
    assert!(!reset.gate && !reset.trigger);
    assert_eq!(reset.frequency_hz, 220.0);
}

#[test]
fn spec_4_11_chord_and_repeated_note_id_choose_last_lifecycle() {
    let mut latch = MonoLatch::new(440.0);
    let chord = latch
        .next_batch(
            0,
            &[on(1, 440.0, 0.8), on(2, 550.0, 0.7), on(3, 660.0, 0.6)],
        )
        .unwrap();
    assert_eq!(chord.active_note, Some(NoteId(3)));
    assert!(chord.trigger);

    let repeated = latch.next_batch(1, &[on(3, 330.0, 0.5)]).unwrap();
    assert_eq!(repeated.active_note, Some(NoteId(3)));
    assert_eq!(repeated.frequency_hz, 330.0);
    assert!(repeated.trigger);
}

#[test]
fn spec_4_11_note_validation_restores_previous_latch() {
    let mut latch = MonoLatch::new(440.0);
    latch.next_batch(0, &[on(1, 440.0, 0.8)]).unwrap();
    let error = latch
        .next_batch(1, &[on(2, 660.0, 0.7), on(3, f32::NAN, 0.6)])
        .unwrap_err();
    assert_eq!(error.kind, ControlErrorKind::NonFiniteFrequency);
    assert_eq!(error.sample_index, 1);
    let state = latch.next_batch(2, &[]).unwrap();
    assert_eq!(state.active_note, Some(NoteId(1)));
    assert_eq!(state.frequency_hz, 440.0);
    assert_eq!(state.velocity.to_bits(), 0.8_f32.to_bits());

    let mut invalid_idle = MonoLatch::new(0.0);
    assert_eq!(
        invalid_idle.next_batch(0, &[]).unwrap_err().kind,
        ControlErrorKind::NonPositiveFrequency
    );
    let mut invalid_velocity = MonoLatch::new(440.0);
    assert_eq!(
        invalid_velocity
            .next_batch(0, &[on(1, 440.0, 1.1)])
            .unwrap_err()
            .kind,
        ControlErrorKind::VelocityOutOfRange
    );
}

#[test]
fn spec_4_11_note_id_cursor_starts_at_one_and_exhaustion_is_checked() {
    let mut ids = NoteIdCursor::default();
    assert_eq!(ids.allocate(0).unwrap(), NoteId(1));
    assert_eq!(ids.allocate(1).unwrap(), NoteId(2));

    let mut maximum = NoteIdCursor::new(u64::MAX, false);
    assert_eq!(maximum.allocate(2).unwrap(), NoteId(u64::MAX));
    assert_eq!(
        maximum.allocate(3).unwrap_err().kind,
        ControlErrorKind::NoteIdExhausted
    );
    maximum.reset();
    assert_eq!(maximum.allocate(4).unwrap(), NoteId(1));
}

#[test]
fn spec_4_11_automation_reaches_target_by_position_not_accumulation() {
    let mut bank = ParameterBank::new(&[(CUTOFF, 1000.0)]);
    let mut samples = Vec::new();
    for frame in 0..=480_u64 {
        let events = if frame == 0 {
            vec![ParameterEvent::LinearTo {
                parameter: CUTOFF,
                target: 3000.0,
                duration: 480,
            }]
        } else {
            Vec::new()
        };
        samples.push(bank.next_frame(frame, &events).unwrap()[0].1);
    }
    assert_eq!(samples[0], 1000.0);
    assert_eq!(samples[1], 1000.0 + 2000.0 / 480.0);
    assert_eq!(samples[240], 2000.0);
    assert_eq!(samples[479], 1000.0 + 2000.0 * (479.0 / 480.0));
    assert_eq!(samples[480], 3000.0);
    assert_eq!(bank.value(CUTOFF), Some(3000.0));
}

#[test]
fn spec_4_11_same_frame_ramp_interruption_set_and_reset_are_explicit() {
    let mut bank = ParameterBank::new(&[(CUTOFF, 0.0)]);
    let entry = bank
        .next_frame(
            0,
            &[
                ParameterEvent::LinearTo {
                    parameter: CUTOFF,
                    target: 100.0,
                    duration: 4,
                },
                ParameterEvent::LinearTo {
                    parameter: CUTOFF,
                    target: 200.0,
                    duration: 2,
                },
            ],
        )
        .unwrap();
    assert_eq!(entry[0].1, 0.0);
    assert_eq!(bank.next_frame(1, &[]).unwrap()[0].1, 100.0);
    assert_eq!(bank.next_frame(2, &[]).unwrap()[0].1, 200.0);

    assert_eq!(
        bank.next_frame(
            3,
            &[ParameterEvent::Set {
                parameter: CUTOFF,
                value: 50.0,
            }]
        )
        .unwrap()[0]
            .1,
        50.0
    );
    assert_eq!(
        bank.next_frame(
            4,
            &[ParameterEvent::LinearTo {
                parameter: CUTOFF,
                target: 70.0,
                duration: 0,
            }]
        )
        .unwrap()[0]
            .1,
        70.0
    );
    assert_eq!(
        bank.next_frame(5, &[ParameterEvent::ParameterReset { parameter: CUTOFF }])
            .unwrap()[0]
            .1,
        0.0
    );
}

#[test]
fn spec_4_11_unknown_or_invalid_parameter_rolls_back_same_frame_operations() {
    let mut bank = ParameterBank::new(&[(CUTOFF, 1000.0)]);
    let error = bank
        .next_frame(
            4,
            &[
                ParameterEvent::Set {
                    parameter: CUTOFF,
                    value: 2000.0,
                },
                ParameterEvent::Set {
                    parameter: ParameterId(99),
                    value: 1.0,
                },
            ],
        )
        .unwrap_err();
    assert_eq!(error.kind, ControlErrorKind::UnknownParameter);
    assert_eq!(error.parameter, Some(ParameterId(99)));
    assert_eq!(bank.value(CUTOFF), Some(1000.0));

    let error = bank
        .next_frame(
            5,
            &[ParameterEvent::LinearTo {
                parameter: CUTOFF,
                target: f64::INFINITY,
                duration: 2,
            }],
        )
        .unwrap_err();
    assert_eq!(error.kind, ControlErrorKind::NonFiniteValue);
    assert_eq!(bank.value(CUTOFF), Some(1000.0));
}

#[test]
fn spec_4_11_resettable_phase_checks_before_reset_and_update() {
    let mut phase = ResetPhase::new();
    assert_eq!(phase.next_sample(0, false, 0.25, 4).unwrap(), 0.0);
    assert_eq!(phase.next_sample(1, false, 0.25, 4).unwrap(), 0.0625);
    assert_eq!(phase.next_sample(2, true, 0.25, 4).unwrap(), 0.0);
    assert_eq!(phase.phase(), 0.0625);
    let before = phase.phase();
    assert_eq!(
        phase.next_sample(3, true, f32::NAN, 4).unwrap_err().kind,
        ControlErrorKind::NonFiniteFrequency
    );
    assert_eq!(phase.phase(), before);
}

#[test]
fn spec_4_11_trigger_adsr_restarts_from_current_level_and_false_gate_releases() {
    let parameters = Parameters {
        attack: 1.0,
        decay: 1.0,
        sustain: 0.5,
        release: 1.0,
    };
    let mut adsr = Adsr::new();
    assert_eq!(
        adsr.next_sample_with_trigger(true, false, parameters, 4)
            .unwrap(),
        0.0
    );
    assert_eq!(
        adsr.next_sample_with_trigger(true, false, parameters, 4)
            .unwrap(),
        0.25
    );
    assert_eq!(
        adsr.next_sample_with_trigger(true, true, parameters, 4)
            .unwrap(),
        0.5
    );
    assert_eq!(
        adsr.next_sample_with_trigger(true, false, parameters, 4)
            .unwrap(),
        0.625
    );
    assert_eq!(
        adsr.next_sample_with_trigger(false, true, parameters, 4)
            .unwrap(),
        0.75
    );
    assert_eq!(
        adsr.next_sample_with_trigger(false, false, parameters, 4)
            .unwrap(),
        0.5625
    );

    let mut free_running = Adsr::new();
    let mut wrapper = Adsr::new();
    for frame in 0..32 {
        let gate = frame % 7 < 3;
        let actual = free_running.next_sample(gate, parameters, 8).unwrap();
        let equivalent = wrapper
            .next_sample_with_trigger(gate, false, parameters, 8)
            .unwrap();
        assert_eq!(actual.to_bits(), equivalent.to_bits(), "frame {frame}");
    }
}

#[test]
fn spec_4_11_trigger_pm_resets_both_operator_phases_and_preserves_free_running_api() {
    let mut pair = PmPair::new();
    let _ = pair.next_sample(220.0, 110.0, 1.5, 16);
    assert_eq!(
        pair.next_sample_with_trigger(true, 220.0, 110.0, 1.5, 16),
        0.0
    );
    assert_eq!(pair.carrier_phase(), 0.75);
    assert_eq!(pair.modulator_phase(), 0.875);

    let mut carrier = PmSine::new();
    carrier.next_sample(220.0, 1.5, 0.25, 16).unwrap();
    let phase = carrier.phase();
    let error = carrier.next_sample_with_trigger(true, f32::NAN, 1.5, 0.25, 16);
    assert!(error.is_err());
    assert_eq!(carrier.phase(), phase);

    let mut ordinary = PmSine::new();
    let mut wrapper = PmSine::new();
    for frame in 0..12 {
        let actual = ordinary.next_sample(220.0, 1.5, 0.25, 16).unwrap();
        let equivalent = wrapper
            .next_sample_with_trigger(false, 220.0, 1.5, 0.25, 16)
            .unwrap();
        assert_eq!(actual.to_bits(), equivalent.to_bits(), "frame {frame}");
    }
}

#[test]
fn spec_4_11_one_shot_registers_once_and_due_dispatch_does_not_repeat_score() {
    let mut engine = event_engine();
    let mut player = PatternPlayer::new(
        SCHEDULER,
        Pattern {
            start: 0,
            mode: PatternMode::OneShot,
            events: vec![timed(0, 1), timed(2, 2)],
        },
        0,
    )
    .unwrap();
    let results = engine.transact(&[], |frame| player.sync(frame)).unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].id, EventId(0));
    assert_eq!(results[1].id, EventId(1));
    assert!(player.started());

    engine
        .transact(&[], |frame| {
            assert!(player.sync(frame)?.is_empty());
            Ok(())
        })
        .unwrap();
    engine
        .transact(&[], |frame| {
            assert!(player.sync(frame)?.is_empty());
            assert_eq!(frame.scheduler_pending(SCHEDULER).len(), 0);
            Ok(())
        })
        .unwrap();
    assert_eq!(engine.trace().records.len(), 2);
}

#[test]
fn spec_4_11_source_reset_clears_only_owned_pending_and_requires_restart() {
    let mut engine = event_engine();
    engine.add_scheduler(SchedulerId(1), QueueId(2), 8).unwrap();

    let mut player = PatternPlayer::new(
        SCHEDULER,
        Pattern {
            start: 0,
            mode: PatternMode::Loop { period: 4 },
            events: vec![timed(0, 1), timed(1, 2)],
        },
        0,
    )
    .unwrap();
    let cleared = engine
        .transact(&[], |frame| {
            player.sync(frame)?;
            frame.schedule(SchedulerId(1), 3, Value::U64(99))?;
            player.source_reset(frame)
        })
        .unwrap();
    assert_eq!(cleared, 1);
    assert!(player.stopped());
    assert_eq!(engine.scheduler_pending(SchedulerId(1)).len(), 1);
    assert_eq!(engine.trace().records.len(), 1);

    player.restart(4);
    for _ in 0..3 {
        engine
            .transact(&[], |frame| {
                assert!(player.sync(frame)?.is_empty());
                Ok(())
            })
            .unwrap();
    }
    engine
        .transact(&[], |frame| {
            assert_eq!(player.sync(frame)?.len(), 2);
            Ok(())
        })
        .unwrap();
    assert_eq!(engine.scheduler_pending(SCHEDULER)[0].at, 5);
}

#[test]
fn spec_4_11_engine_reset_replays_pattern_as_fresh() {
    let mut engine = event_engine();
    let mut player = PatternPlayer::new(
        SCHEDULER,
        Pattern {
            start: 0,
            mode: PatternMode::Loop { period: 2 },
            events: vec![timed(0, 1), timed(1, 2)],
        },
        0,
    )
    .unwrap();
    for _ in 0..2 {
        engine.transact(&[], |frame| player.sync(frame)).unwrap();
    }
    let fresh_trace = engine.trace().records.clone();
    engine.reset();
    player.reset();
    for _ in 0..2 {
        engine.transact(&[], |frame| player.sync(frame)).unwrap();
    }
    assert_eq!(engine.trace().records, fresh_trace);
    assert_eq!(engine.trace().metadata, EventTrace::new(true, 64));
}

#[test]
fn spec_4_11_canonical_note_and_parameter_vectors_match_independent_models() {
    let mut notes = MonoLatch::new(440.0);
    let sample0 = notes
        .next_batch(0, &[on(1, 440.0, 0.8), on(2, 660.0, 0.7)])
        .unwrap();
    assert_eq!(sample0.active_note, Some(NoteId(2)));
    assert!(sample0.trigger);

    let sample960 = notes.next_batch(960, &[off(1), on(3, 520.0, 0.6)]).unwrap();
    assert_eq!(sample960.active_note, Some(NoteId(3)));
    assert!(sample960.trigger);

    let sample1440 = notes.next_batch(1440, &[off(2), off(3)]).unwrap();
    assert!(!sample1440.gate && !sample1440.trigger);
    assert_eq!(sample1440.frequency_hz, 520.0);
    assert_eq!(sample1440.velocity.to_bits(), 0.6_f32.to_bits());

    let mut bank = ParameterBank::new(&[(CUTOFF, 1000.0)]);
    for frame in 0..=960_u64 {
        let events = if frame == 480 {
            vec![ParameterEvent::LinearTo {
                parameter: CUTOFF,
                target: 3000.0,
                duration: 480,
            }]
        } else {
            Vec::new()
        };
        let output = bank.next_frame(frame, &events).unwrap();
        if frame == 480 {
            assert_eq!(output[0].1, 1000.0);
        }
        if frame == 960 {
            assert_eq!(output[0].1, 3000.0);
        }
    }
}

#[test]
fn spec_4_11_scheduler_drop_config_is_used_by_pattern_player() {
    let mut engine = EventEngine::new(64, 8);
    engine.add_scheduler(SCHEDULER, QUEUE, 0).unwrap();
    engine
        .set_policy(QUEUE, PolicyReason::CurrentOverflow, Policy::Drop)
        .unwrap();
    let mut player = PatternPlayer::new(
        SCHEDULER,
        Pattern {
            start: 0,
            mode: PatternMode::OneShot,
            events: vec![timed(0, 1)],
        },
        0,
    )
    .unwrap();
    let result = engine.transact(&[], |frame| player.sync(frame)).unwrap();
    assert_eq!(result.len(), 1);
    assert!(engine.scheduler_current(SCHEDULER).is_empty());
}

#[test]
fn spec_4_11_loop_rejects_zero_period_and_out_of_period_offsets() {
    for (period, offset) in [(0, 0), (2, 2), (2, 3)] {
        let result = PatternPlayer::new(
            SCHEDULER,
            Pattern {
                start: 0,
                mode: PatternMode::Loop { period },
                events: vec![timed(offset, 1)],
            },
            7,
        );
        let error = result.unwrap_err();
        assert_eq!(error.kind, ControlErrorKind::InvalidPattern);
        assert_eq!(error.sample_index, 7);
    }
}

#[test]
fn spec_4_11_unused_scheduler_direction_is_not_needed_by_pattern_reference() {
    let mut engine = EventEngine::new(8, 8);
    engine.add_queue(QUEUE, Direction::Internal, 0).unwrap();
    engine.transact(&[], |_| Ok(())).unwrap();
    assert!(!engine.poisoned());
}

#[test]
fn spec_4_11_source_reset_during_pending_pattern_and_active_ramp_preserves_history() {
    let mut engine = event_engine();
    let mut player = PatternPlayer::new(
        SCHEDULER,
        Pattern {
            start: 0,
            mode: PatternMode::Loop { period: 4 },
            events: vec![timed(0, 1), timed(2, 2)],
        },
        0,
    )
    .unwrap();
    let mut notes = MonoLatch::new(440.0);
    let mut bank = ParameterBank::new(&[(CUTOFF, 1000.0)]);

    engine.transact(&[], |frame| player.sync(frame)).unwrap();
    notes.next_batch(0, &[on(1, 440.0, 0.8)]).unwrap();
    bank.next_frame(
        0,
        &[ParameterEvent::LinearTo {
            parameter: CUTOFF,
            target: 3000.0,
            duration: 480,
        }],
    )
    .unwrap();
    assert_eq!(engine.trace().records.len(), 1);
    assert_eq!(engine.scheduler_pending(SCHEDULER).len(), 1);

    assert!(notes.next_batch(1, &[]).unwrap().gate);
    assert!(bank.next_frame(1, &[]).unwrap()[0].1 > 1000.0);
    let cleared = engine
        .transact(&[], |frame| player.source_reset(frame))
        .unwrap();
    assert_eq!(cleared, 1);
    let note_reset = notes.next_batch(1, &[NoteEvent::NoteReset]).unwrap();
    assert!(!note_reset.gate && !note_reset.trigger);
    assert_eq!(note_reset.frequency_hz, 440.0);
    let parameter_reset = bank
        .next_frame(1, &[ParameterEvent::ParameterReset { parameter: CUTOFF }])
        .unwrap();
    assert_eq!(parameter_reset[0].1, 1000.0);
    assert_eq!(engine.trace().records.len(), 1);
    assert!(engine.scheduler_pending(SCHEDULER).is_empty());
    assert!(player.stopped());
}

#[test]
fn spec_4_11_engine_reset_clears_pending_ramp_note_and_registration_state() {
    let mut engine = event_engine();
    let mut player = PatternPlayer::new(
        SCHEDULER,
        Pattern {
            start: 0,
            mode: PatternMode::Loop { period: 4 },
            events: vec![timed(0, 1), timed(2, 2)],
        },
        0,
    )
    .unwrap();
    let mut notes = MonoLatch::new(440.0);
    let mut bank = ParameterBank::new(&[(CUTOFF, 1000.0)]);
    engine.transact(&[], |frame| player.sync(frame)).unwrap();
    notes.next_batch(0, &[on(1, 440.0, 0.8)]).unwrap();
    bank.next_frame(
        0,
        &[ParameterEvent::LinearTo {
            parameter: CUTOFF,
            target: 3000.0,
            duration: 480,
        }],
    )
    .unwrap();

    engine.reset();
    player.reset();
    notes.reset();
    bank.reset();
    assert!(engine.scheduler_pending(SCHEDULER).is_empty());
    assert!(engine.trace().records.is_empty());
    assert!(!notes.next_batch(0, &[]).unwrap().gate);
    assert_eq!(bank.next_frame(0, &[]).unwrap()[0].1, 1000.0);
    assert!(!player.started() && !player.stopped());

    let replayed = engine.transact(&[], |frame| player.sync(frame)).unwrap();
    assert_eq!(replayed[0].id, EventId(0));
    assert_eq!(replayed[1].id, EventId(1));
    assert_eq!(engine.scheduler_pending(SCHEDULER)[0].at, 2);
}
