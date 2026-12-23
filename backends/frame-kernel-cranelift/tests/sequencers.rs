mod common;

#[allow(dead_code)]
#[path = "../../../test-support/reference/envelope.rs"]
mod independent_envelope;
#[allow(dead_code)]
#[path = "../../../test-support/reference/pm.rs"]
mod independent_pm;

use common::Backend;
use independent_envelope::{Adsr, Parameters};
use independent_pm::PmSine;
use linen::module::ModuleSourceSet;
use linen::{
    CompileConfig, EngineConfig, EventConfig, EventScalar, ExecutableProgram, OfflineEventInput,
    QueueId,
};
use linen_frame_kernel_cranelift::{ExecutionBackend, create_engine_with_backend_and_event_config};

fn sources(source: &str) -> ModuleSourceSet {
    let mut sources = ModuleSourceSet::new("input.ln", source).unwrap();
    for (path, module) in [
        (
            "stdlib/constants.ln",
            include_str!("../../../stdlib/constants.ln"),
        ),
        (
            "stdlib/oscillators.ln",
            include_str!("../../../stdlib/oscillators.ln"),
        ),
        (
            "stdlib/envelopes.ln",
            include_str!("../../../stdlib/envelopes.ln"),
        ),
        (
            "stdlib/events.ln",
            include_str!("../../../stdlib/events.ln"),
        ),
        ("stdlib/notes.ln", include_str!("../../../stdlib/notes.ln")),
        (
            "stdlib/automation.ln",
            include_str!("../../../stdlib/automation.ln"),
        ),
        (
            "stdlib/sequencers.ln",
            include_str!("../../../stdlib/sequencers.ln"),
        ),
    ] {
        sources.add_module(path, module).unwrap();
    }
    sources
}

fn compile(source: &str) -> linen::CompiledProgram {
    linen::compile_modules(
        &sources(source),
        CompileConfig::default(),
        common::render_config(2, 8_000),
    )
    .unwrap()
    .result
    .expect("8C.7 compiled sequencer source must compile")
}

fn compile_executable(source: &str) -> ExecutableProgram {
    linen::compile_executable_modules(
        &sources(source),
        CompileConfig::default(),
        common::render_config(2, 8_000),
    )
    .unwrap()
    .result
    .expect("8C.7 compiled event source must compile")
}

fn assert_compiled(program: &linen::CompiledProgram, expected: &[f32]) {
    let (actual, error) = common::render(program, Backend::Compiled, &[1, 2]);
    assert_eq!(error, None);
    common::assert_bitwise(&actual, expected);
}

#[test]
fn spec_4_11_compiled_schedule_score_and_controlled_loop_match_explicit_samples() {
    let score = compile(
        "use \"stdlib/sequencers.ln\" as sequencers;\nlet pending = scheduler<Sig, 2>();\nlet score: Seq<Timed<Sig>, 2> = [at(u64(0), 1.0), at(u64(2), 2.0)];\nlet current = sequencers.schedule_score(pending, score);\nlet out: Sig = fold_events(current, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.5ms;",
    );
    assert_compiled(&score, &[1.0, 0.0, 2.0, 0.0]);

    let repeated = compile(
        "use \"stdlib/sequencers.ln\" as sequencers;\nevent stream control: Events<sequencers.SequencerControl, 1>;\nlet pending = scheduler<Sig, 2>();\nlet pattern: Seq<Timed<Sig>, 2> = [at(u64(0), 1.0), at(u64(1), 2.0)];\nlet current = sequencers.play(pending, control, u64(2), sequencers.Loop { period: u64(2) }, pattern);\nlet out: Sig = fold_events(current, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 1ms;",
    );
    assert_compiled(&repeated, &[0.0, 0.0, 1.0, 2.0, 1.0, 2.0, 1.0, 2.0]);
}

#[test]
fn spec_4_11_compiled_note_steps_preserve_rests_durations_and_ids() {
    let program = compile(
        "use \"stdlib/notes.ln\" as notes;\nuse \"stdlib/sequencers.ln\" as sequencers;\nevent stream control: Events<sequencers.SequencerControl, 1>;\nlet pending = scheduler<notes.NoteEvent, 4>();\nlet pattern: Seq<Timed<sequencers.NoteStep>, 3> = [at(u64(0), sequencers.Note { frequency_hz: 440.0, velocity: 0.8, duration: u64(1) }), at(u64(1), sequencers.Rest), at(u64(2), sequencers.Note { frequency_hz: 660.0, velocity: 0.7, duration: u64(0) })];\nlet current = sequencers.play_notes(pending, control, u64(0), sequencers.OneShot, pattern);\nlet state = notes.latch_mono(current, notes.mono_idle(notes.A4));\nlet active = match state.active_note { | Some(note) => narrow_u64(note.value), | None => 0.0, };\nlet out = state.frequency_hz + active + select32(state.gate, 1000.0, 0.0) + select32(state.trigger, 10000.0, 0.0);\nrender 0.375ms;",
    );
    assert_compiled(&program, &[11_441.0, 440.0, 660.0]);
}

#[test]
fn spec_4_11_compiled_transpose_and_merge_match_derived_audio() {
    let program = compile(
        "use \"stdlib/events.ln\" as events;\nuse \"stdlib/notes.ln\" as notes;\nuse \"stdlib/sequencers.ln\" as sequencers;\nevent stream source: Events<notes.NoteEvent, 2>;\nevent stream mapped: Events<notes.NoteEvent, 2>;\nevent stream second: Events<notes.NoteEvent, 1>;\nevent output merged: Events<notes.NoteEvent, 3>;\nlet first = emit(source, notes.NoteOn { note_id: notes.NoteId { value: u64(7) }, frequency_hz: 440.0, velocity: 0.8 });\nlet second_note = emit(source, notes.NoteOn { note_id: notes.NoteId { value: u64(8) }, frequency_hz: 660.0, velocity: 0.7 });\nlet transposed = sequencers.transpose(source, mapped, 2.0);\nlet off = emit(second, notes.NoteOff { note_id: notes.NoteId { value: u64(8) } });\nlet combined = events.merge(transposed, second, merged);\nlet state = notes.latch_mono(combined, notes.mono_idle(notes.A4));\nlet out = state.frequency_hz + select32(state.gate, 10000.0, 0.0);\nrender 0.125ms;",
    );
    assert_compiled(&program, &[1320.0]);
}

#[test]
fn spec_4_11_compiled_host_reset_restart_preserves_other_execution_state() {
    let program = compile_executable(
        r#"use "stdlib/events.ln" as events;
use "stdlib/notes.ln" as notes;
use "stdlib/sequencers.ln" as sequencers;
event input control: Events<sequencers.SequencerControl, 1>;
event stream resets: Events<notes.NoteEvent, 1>;
event stream combined: Events<notes.NoteEvent, 2>;
let pending = scheduler<notes.NoteEvent, 4>();
let pattern: Seq<Timed<sequencers.NoteStep>, 1> = [
  at(u64(0), sequencers.Note { frequency_hz: 440.0, velocity: 0.8, duration: u64(2) })
];
let played = sequencers.play_notes(pending, control, u64(0), sequencers.Loop { period: u64(4) }, pattern);
let reset_events = sequencers.note_resets(control, resets);
let merged = events.merge(played, reset_events, combined);
let state = notes.latch_mono(merged, notes.mono_idle(notes.A4));
let active = match state.active_note { | Some(note) => narrow_u64(note.value), | None => 0.0, };
let out = state.frequency_hz + active + select32(state.gate, 1000.0, 0.0) + select32(state.trigger, 10000.0, 0.0);
render 0.75ms;"#,
    );
    let mut engine = create_engine_with_backend_and_event_config(
        &program,
        EngineConfig {
            sample_rate: 8_000,
            block_size: 1,
            ..EngineConfig::default()
        },
        ExecutionBackend::Cranelift,
        &EventConfig {
            trace_capacity: Some(16),
            ..EventConfig::default()
        },
    )
    .unwrap();
    let mut input = OfflineEventInput::with_capacity(2);
    input
        .push(
            QueueId::new(0),
            1,
            vec![EventScalar::U64(1), EventScalar::U64(0)],
        )
        .unwrap();
    input
        .push(
            QueueId::new(0),
            3,
            vec![EventScalar::U64(2), EventScalar::U64(4)],
        )
        .unwrap();
    let mut actual = Vec::new();
    for _ in 0..6 {
        let mut sample = [0.0];
        engine
            .render_with_events_into(&mut input, &mut sample)
            .unwrap();
        actual.push(sample[0]);
    }
    common::assert_bitwise(&actual, &[11_441.0, 440.0, 440.0, 440.0, 11_441.0, 1_441.0]);
    let note_ons: Vec<_> = engine
        .event_trace()
        .unwrap()
        .records()
        .iter()
        .filter(|record| {
            let payload = record.payload();
            payload.len() == 5 && payload[0] == EventScalar::U64(0)
        })
        .collect();
    assert!(
        note_ons
            .iter()
            .all(|record| { record.payload()[1] == EventScalar::U64(1) })
    );
}

const INTEGRATED: &str = r#"use "stdlib/automation.ln" as automation;
use "stdlib/envelopes.ln" as envelopes;
use "stdlib/events.ln" as events;
use "stdlib/notes.ln" as notes;
use "stdlib/oscillators.ln" as oscillators;
use "stdlib/sequencers.ln" as sequencers;
event stream control: Events<sequencers.SequencerControl, 1>;
let note_pending = scheduler<notes.NoteEvent, 2>();
let note_pattern: Seq<Timed<sequencers.NoteStep>, 1> = [
  at(u64(0), sequencers.Note { frequency_hz: 2000.0, velocity: 0.8, duration: u64(1) })
];
let note_events = sequencers.play_notes(note_pending, control, u64(0), sequencers.Loop { period: u64(2) }, note_pattern);
let state = notes.latch_mono(note_events, notes.mono_idle(2000.0));
let cutoff = automation.ParameterId { value: u64(1) };
let parameter_pending = scheduler<automation.ParameterEvent, 1>();
let parameter_pattern: Seq<Timed<automation.ParameterEvent>, 1> = [
  at(u64(0), automation.LinearTo { parameter: cutoff, target: 3000.0, duration: u64(2) })
];
let parameter_events = sequencers.play(parameter_pending, control, u64(0), sequencers.Loop { period: u64(2) }, parameter_pattern);
let initial: Seq<automation.ParameterState, 1> = [automation.parameter(cutoff, 1000.0)];
let bank = automation.parameter_bank(initial);
let updated = automation.apply(bank, initial, parameter_events);
let repeat_pending = scheduler<Sig, 1>();
let repeated = events.repeat(repeat_pending, u64(0), u64(2), 0.25);
let repeated_sum: Sig = fold_events(repeated, 0.0, (sum, occurrence) => sum + occurrence.payload);
let envelope = envelopes.adsr_with_trigger(state.gate, state.trigger, 0.0005, 0.0005, 0.5, 0.0005);
let index = envelope + narrow(automation.value(bank, initial, cutoff)) / 12000 + repeated_sum;
let out = oscillators.pm_sine_with_trigger(state.trigger, state.frequency_hz, index, 0.25);
render 1ms;"#;

#[test]
fn spec_4_11_compiled_integrated_sequencer_matches_independent_audio_recurrence() {
    let program = compile(INTEGRATED);
    let parameters = Parameters {
        attack: 0.0005,
        decay: 0.0005,
        sustain: 0.5,
        release: 0.0005,
    };
    let mut adsr = Adsr::new();
    let mut pm = PmSine::new();
    let expected: Vec<f32> = (0..8_u64)
        .map(|frame| {
            let trigger = frame % 2 == 0;
            let envelope = adsr
                .next_sample_with_trigger(trigger, trigger, parameters, 8_000)
                .unwrap();
            let parameter = match frame {
                0 => 1_000.0_f32,
                1 => 2_000.0,
                _ => 3_000.0,
            };
            let repeated = if trigger { 0.25_f32 } else { 0.0 };
            let index = envelope + parameter / 12_000.0 + repeated;
            pm.next_sample_with_trigger(trigger, 2_000.0, index, 0.25, 8_000)
                .unwrap()
        })
        .collect();
    assert_compiled(&program, &expected);
}
