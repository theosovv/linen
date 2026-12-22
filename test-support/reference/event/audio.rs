#![allow(dead_code)]

use super::{control, envelope, native, pm};

pub const EVENT_AUDIO_STRESS_PERIOD: u64 = 9600;

pub fn event_audio_stress_samples(frames: usize, sample_rate: u32) -> Vec<f32> {
    let cutoff = control::ParameterId(1);
    let mut notes = control::MonoLatch::new(440.0);
    let mut parameters = control::ParameterBank::new(&[(cutoff, 1000.0)]);
    let mut adsr = envelope::Adsr::new();
    let mut pm = pm::PmSine::new();
    let mut biquad = native::BiquadLowpass::new();
    let mut one_pole = native::OnePoleLowpass::new();
    let delay_frames = (f64::from(sample_rate) * 0.001).round() as usize;
    let mut delay = native::ReferenceDelay::new(delay_frames);

    (0..frames as u64)
        .map(|frame| {
            let iteration = frame / EVENT_AUDIO_STRESS_PERIOD;
            let offset = frame % EVENT_AUDIO_STRESS_PERIOD;
            let mut note_events = Vec::new();
            if offset == 0 {
                if iteration > 0 {
                    note_events.push(control::NoteEvent::NoteOff {
                        note_id: control::NoteId(2 * iteration),
                    });
                }
                note_events.push(control::NoteEvent::NoteOn {
                    note_id: control::NoteId(2 * iteration + 1),
                    frequency_hz: 440.0,
                    velocity: 0.8,
                });
            } else if offset == 4800 {
                note_events.push(control::NoteEvent::NoteOff {
                    note_id: control::NoteId(2 * iteration + 1),
                });
                note_events.push(control::NoteEvent::NoteOn {
                    note_id: control::NoteId(2 * iteration + 2),
                    frequency_hz: 660.0,
                    velocity: 0.7,
                });
            }
            let state = notes.next_batch(frame, &note_events).unwrap();

            let parameter_events = if offset == 0 {
                vec![control::ParameterEvent::Set {
                    parameter: cutoff,
                    value: 1000.0,
                }]
            } else if offset == 4800 {
                vec![control::ParameterEvent::LinearTo {
                    parameter: cutoff,
                    target: 3000.0,
                    duration: 4800,
                }]
            } else {
                Vec::new()
            };
            let cutoff = parameters.next_frame(frame, &parameter_events).unwrap()[0].1 as f32;
            let envelope = adsr
                .next_sample_with_trigger(
                    state.gate,
                    state.trigger,
                    envelope::Parameters {
                        attack: 0.005,
                        decay: 0.02,
                        sustain: 0.6,
                        release: 0.05,
                    },
                    sample_rate,
                )
                .unwrap();
            let repeated = if offset == 0 { 0.25_f32 } else { 0.0 };
            let carrier = pm
                .next_sample_with_trigger(
                    state.trigger,
                    state.frequency_hz,
                    envelope + repeated,
                    0.25,
                    sample_rate,
                )
                .unwrap()
                * state.velocity
                * 0.15;
            let filtered = biquad
                .next_sample(carrier, cutoff, 0.707, sample_rate)
                .unwrap();
            let filtered = one_pole.next_sample(filtered, 6000.0, sample_rate).unwrap();
            let echoed = delay.next_sample(filtered);
            filtered + echoed * 0.25
        })
        .collect()
}
