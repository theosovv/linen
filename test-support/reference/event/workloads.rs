#![allow(dead_code)]

use super::{audio, model, native};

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

fn event_idle_values(frames: usize, sample_rate: u32, host_events: bool) -> Vec<f32> {
    let input = model::QueueId(0);
    let output = model::QueueId(1);
    let mut oscillator = native::Oscillator::new(native::OscillatorKind::Sine);
    let mut engine = model::EventEngine::new(u64::MAX, 16);
    engine.add_queue(input, model::Direction::Input, 4).unwrap();
    engine
        .add_queue(output, model::Direction::Output, 4)
        .unwrap();
    (0..frames as u64)
        .map(|frame| {
            let inputs: Vec<_> = if host_events {
                script_events("event_idle", frame)
            } else {
                Vec::new()
            }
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
                    Ok(oscillator.next_sample(220.0, sample_rate).unwrap()
                        * (0.05 + event_sum * 0.01))
                })
                .unwrap()
        })
        .collect()
}

fn event_policy_values(frames: usize, sample_rate: u32, host_events: bool) -> Vec<f32> {
    let input = model::QueueId(0);
    let output = model::QueueId(1);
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
            let inputs: Vec<_> = if host_events {
                script_events("event_policies", frame)
            } else {
                Vec::new()
            }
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
                    Ok(oscillator.next_sample(660.0, sample_rate).unwrap() * event_sum * 0.02)
                })
                .unwrap()
        })
        .collect()
}

fn scaled_sine_values(
    frames: usize,
    sample_rate: u32,
    frequency: f64,
    event_sum: f32,
    gain: f32,
) -> Vec<f32> {
    let mut oscillator = native::Oscillator::new(native::OscillatorKind::Sine);
    (0..frames)
        .map(|_| oscillator.next_sample(frequency, sample_rate).unwrap() * event_sum * gain)
        .collect()
}

pub fn workload_values(workload: &str, frames: usize, sample_rate: u32) -> Vec<f32> {
    match workload {
        "event_idle" => event_idle_values(frames, sample_rate, true),
        "event_burst" => scaled_sine_values(frames, sample_rate, 440.0, 10.0, 0.01),
        "event_policies" => event_policy_values(frames, sample_rate, true),
        "scheduler_dense" => scaled_sine_values(frames, sample_rate, 330.0, 64.0, 0.001),
        "scheduler_mutations" => scaled_sine_values(frames, sample_rate, 550.0, 12.0, 0.005),
        "event_audio_stress" => audio::event_audio_stress_samples(frames, sample_rate),
        _ => panic!("unknown event workload {workload}"),
    }
}

pub fn workload_values_without_host(workload: &str, frames: usize, sample_rate: u32) -> Vec<f32> {
    match workload {
        "event_idle" => event_idle_values(frames, sample_rate, false),
        "event_burst" => scaled_sine_values(frames, sample_rate, 440.0, 10.0, 0.01),
        "event_policies" => event_policy_values(frames, sample_rate, false),
        "scheduler_dense" => scaled_sine_values(frames, sample_rate, 330.0, 64.0, 0.001),
        "scheduler_mutations" => scaled_sine_values(frames, sample_rate, 550.0, 12.0, 0.005),
        "event_audio_stress" => audio::event_audio_stress_samples(frames, sample_rate),
        _ => panic!("unknown event workload {workload}"),
    }
}
