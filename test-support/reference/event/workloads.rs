#![allow(dead_code)]

use super::{audio, envelope, model, native};

const IDLE_NOTES: [f32; 4] = [261.63, 329.63, 392.0, 329.63];
const BURST_NOTES: [f32; 4] = [293.66, 369.99, 440.0, 587.33];
const POLICY_NOTES: [f32; 4] = [220.0, 277.18, 329.63, 440.0];
const DENSE_NOTES: [f32; 4] = [196.0, 246.94, 293.66, 392.0];
const MUTATIONS_NOTES: [f32; 4] = [174.61, 220.0, 261.63, 349.23];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptEvent {
    pub at: u64,
    pub payload: f32,
}

pub fn script_events(workload: &str, visible_at: u64) -> Vec<ScriptEvent> {
    match workload {
        "event_idle" if visible_at.is_multiple_of(1024) => vec![ScriptEvent {
            at: visible_at,
            payload: 0.5,
        }],
        "event_policies" if visible_at % 128 == 3 => vec![ScriptEvent {
            at: visible_at,
            payload: 8.0,
        }],
        "event_policies" if visible_at.is_multiple_of(128) => {
            let phase = visible_at % 256;
            let mut events = Vec::new();
            if phase == 128 {
                events.push(ScriptEvent {
                    at: visible_at - 1,
                    payload: 0.5,
                });
            } else {
                events.extend([
                    ScriptEvent {
                        at: visible_at,
                        payload: 1.0,
                    },
                    ScriptEvent {
                        at: visible_at,
                        payload: 2.0,
                    },
                    ScriptEvent {
                        at: visible_at,
                        payload: 4.0,
                    },
                ]);
            }
            events.push(ScriptEvent {
                at: visible_at + 3,
                payload: 8.0,
            });
            if phase == 128 {
                events.push(ScriptEvent {
                    at: visible_at,
                    payload: 2.0,
                });
            }
            events
        }
        _ => Vec::new(),
    }
}

fn sig(value: model::Value) -> f32 {
    match value {
        model::Value::Sig(bits) => f32::from_bits(bits),
        _ => panic!("workload payload must be Sig"),
    }
}

fn batch_sum(occurrences: &[model::Occurrence]) -> f32 {
    occurrences.iter().fold(0.0_f32, |sum, occurrence| {
        sum + sig(occurrence.payload.clone())
    })
}

fn melody_sample(
    adsr: &mut envelope::Adsr,
    oscillator: &mut native::Oscillator,
    frame: u64,
    sample_rate: u32,
    notes: [f32; 4],
    event_sum: f32,
) -> f32 {
    let note_index = if frame < 2401 {
        0
    } else if frame < 4801 {
        1
    } else if frame < 7201 {
        2
    } else {
        3
    };
    let frequency = notes[note_index];
    let gate = frame < 9001;
    let envelope = adsr
        .next_sample(
            gate,
            envelope::Parameters {
                attack: 0.003,
                decay: 0.01,
                sustain: 0.7,
                release: 0.015,
            },
            sample_rate,
        )
        .unwrap();
    oscillator
        .next_sample(f64::from(frequency), sample_rate)
        .unwrap()
        * envelope
        * (0.04 + event_sum * 0.002)
}

fn event_idle_values(frames: usize, sample_rate: u32, host_events: bool) -> Vec<f32> {
    let input = model::QueueId(0);
    let output = model::QueueId(1);
    let mut adsr = envelope::Adsr::new();
    let mut oscillator = native::Oscillator::new(native::OscillatorKind::Sine);
    let mut engine = model::EventEngine::new(u64::MAX, 16);
    engine.add_queue(input, model::Direction::Input, 4).unwrap();
    engine
        .add_queue(output, model::Direction::Output, 4)
        .unwrap();
    (0..frames as u64)
        .map(|frame| {
            let events = if host_events {
                script_events("event_idle", frame)
            } else {
                Vec::new()
            };
            let inputs: Vec<_> = events
                .into_iter()
                .map(|event| model::HostInput {
                    queue: input,
                    at: event.at,
                    payload: model::Value::sig(event.payload),
                })
                .collect();
            engine
                .transact(&inputs, |execution| {
                    let input_sum = batch_sum(execution.queue_current(input));
                    let payloads: Vec<_> = execution
                        .queue_current(input)
                        .iter()
                        .map(|occurrence| occurrence.payload.clone())
                        .collect();
                    for payload in payloads {
                        for _ in 0..4 {
                            execution.emit(output, payload.clone())?;
                        }
                    }
                    let event_sum = input_sum + batch_sum(execution.queue_current(output));
                    Ok(melody_sample(
                        &mut adsr,
                        &mut oscillator,
                        frame,
                        sample_rate,
                        IDLE_NOTES,
                        event_sum,
                    ))
                })
                .unwrap()
        })
        .collect()
}

fn event_policy_values(frames: usize, sample_rate: u32, host_events: bool) -> Vec<f32> {
    let input = model::QueueId(0);
    let output = model::QueueId(1);
    let mut adsr = envelope::Adsr::new();
    let mut oscillator = native::Oscillator::new(native::OscillatorKind::Sine);
    let mut engine = model::EventEngine::new(u64::MAX, 4);
    engine.add_queue(input, model::Direction::Input, 2).unwrap();
    engine
        .add_queue(output, model::Direction::Output, 2)
        .unwrap();
    for reason in [model::PolicyReason::Late, model::PolicyReason::OutOfOrder] {
        engine
            .set_policy(input, reason, model::Policy::Clamp)
            .unwrap();
    }
    engine
        .set_policy(
            input,
            model::PolicyReason::CurrentOverflow,
            model::Policy::Drop,
        )
        .unwrap();
    (0..frames as u64)
        .map(|frame| {
            let events = if host_events {
                script_events("event_policies", frame)
            } else {
                Vec::new()
            };
            let inputs: Vec<_> = events
                .into_iter()
                .map(|event| model::HostInput {
                    queue: input,
                    at: event.at,
                    payload: model::Value::sig(event.payload),
                })
                .collect();
            engine
                .transact(&inputs, |execution| {
                    let input_sum = batch_sum(execution.queue_current(input));
                    execution.emit(output, model::Value::sig(1.0))?;
                    execution.emit(output, model::Value::sig(2.0))?;
                    let event_sum = input_sum + batch_sum(execution.queue_current(output));
                    Ok(melody_sample(
                        &mut adsr,
                        &mut oscillator,
                        frame,
                        sample_rate,
                        POLICY_NOTES,
                        event_sum,
                    ))
                })
                .unwrap()
        })
        .collect()
}

fn melody_values(frames: usize, sample_rate: u32, notes: [f32; 4], event_sum: f32) -> Vec<f32> {
    let mut adsr = envelope::Adsr::new();
    let mut oscillator = native::Oscillator::new(native::OscillatorKind::Sine);
    (0..frames as u64)
        .map(|frame| {
            melody_sample(
                &mut adsr,
                &mut oscillator,
                frame,
                sample_rate,
                notes,
                event_sum,
            )
        })
        .collect()
}

pub fn workload_values(workload: &str, frames: usize, sample_rate: u32) -> Vec<f32> {
    workload_values_with_host(workload, frames, sample_rate, true)
}

pub fn workload_values_without_host(workload: &str, frames: usize, sample_rate: u32) -> Vec<f32> {
    workload_values_with_host(workload, frames, sample_rate, false)
}

fn workload_values_with_host(
    workload: &str,
    frames: usize,
    sample_rate: u32,
    host_events: bool,
) -> Vec<f32> {
    match workload {
        "event_idle" => event_idle_values(frames, sample_rate, host_events),
        "event_burst" => melody_values(frames, sample_rate, BURST_NOTES, 10.0),
        "event_policies" => event_policy_values(frames, sample_rate, host_events),
        "scheduler_dense" => melody_values(frames, sample_rate, DENSE_NOTES, 64.0),
        "scheduler_mutations" => melody_values(frames, sample_rate, MUTATIONS_NOTES, 12.0),
        "event_audio_stress" => audio::event_audio_stress_samples(frames, sample_rate),
        _ => panic!("unknown event workload {workload}"),
    }
}
