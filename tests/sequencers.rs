mod common;

#[path = "../test-support/reference/event/control.rs"]
mod control;
#[allow(dead_code)]
#[path = "../test-support/reference/envelope.rs"]
mod independent_envelope;
#[allow(dead_code)]
#[path = "../test-support/reference/pm.rs"]
mod independent_pm;
#[path = "../test-support/reference/event/model.rs"]
mod model;
#[path = "../test-support/reference/event/sequencer.rs"]
mod sequencer;

use independent_envelope::{Adsr, Parameters};
use independent_pm::PmSine;
use linen::kernel::{FrameKernel, FrameKernelIr};
use linen::vm::VmConfig;
use linen::{
    CompiledProgram, EngineConfig, EventConfig, EventScalar, EventScalarType, ExecutableProgram,
    OfflineEventInput, QueueId, RenderConfig,
};
use model::{
    EventEngine as IndependentEngine, QueueId as IndependentQueueId,
    SchedulerId as IndependentSchedulerId, Timed as IndependentTimed, Value as IndependentValue,
};
use sequencer::{
    Pattern as IndependentPattern, PatternMode as IndependentPatternMode,
    PatternPlayer as IndependentPatternPlayer,
};

fn compile(source: &str) -> CompiledProgram {
    common::compile_with_stdlib(
        source,
        RenderConfig {
            sample_rate: 8_000,
            block_size: 2,
            ..RenderConfig::default()
        },
    )
    .result
    .expect("8C.7 sequencer source must compile")
}

fn safe_values(program: &CompiledProgram) -> Vec<f32> {
    let ir = FrameKernelIr::lower(&program.bytecode).expect("kernel lowering must succeed");
    let mut kernel = FrameKernel::new(
        &ir,
        VmConfig {
            sample_rate: program.config.sample_rate,
            block_size: program.config.block_size,
            max_delay_buffer_bytes: program.config.max_delay_buffer_bytes,
            max_vm_memory_bytes: program.config.max_vm_memory_bytes,
            max_event_memory_bytes: program.config.max_event_memory_bytes,
        },
    )
    .expect("kernel creation must succeed");
    let frames = program.typed.render.render_samples as usize;
    let mut result = Vec::with_capacity(frames);
    let mut block = vec![0.0; program.config.block_size];
    while result.len() < frames {
        let count = (frames - result.len()).min(program.config.block_size);
        kernel
            .render_into(&mut block[..count])
            .map_err(|error| kernel.map_runtime_error(error))
            .expect("safe kernel render must succeed");
        result.extend_from_slice(&block[..count]);
    }
    result
}

fn assert_both(program: &CompiledProgram, expected: &[f32]) {
    common::assert_bitwise(&common::vm_values(program), expected);
    common::assert_bitwise(&safe_values(program), expected);
}

#[derive(Debug)]
struct EventExecution {
    samples: Vec<f32>,
    trace: linen::EventTrace,
}

fn compile_events(source: &str) -> ExecutableProgram {
    common::compile_executable_with_stdlib(
        source,
        RenderConfig {
            sample_rate: 8_000,
            block_size: 2,
            ..RenderConfig::default()
        },
    )
    .result
    .expect("8C.7 event source must compile")
}

fn event_config() -> EventConfig {
    EventConfig {
        trace_capacity: Some(64),
        ..EventConfig::default()
    }
}

fn render_vm_events_with_trace(
    program: &ExecutableProgram,
    input: &mut OfflineEventInput,
    block_size: usize,
    trace_capacity: Option<usize>,
) -> EventExecution {
    let mut engine = program
        .create_engine_with_event_config(
            EngineConfig {
                sample_rate: 8_000,
                block_size,
                ..EngineConfig::default()
            },
            &EventConfig {
                trace_capacity,
                ..EventConfig::default()
            },
        )
        .expect("VM event engine creation must succeed");
    let frames = program.as_compiled().typed.render.render_samples as usize;
    let mut samples = Vec::with_capacity(frames);
    let mut scratch = vec![0.0; block_size];
    while samples.len() < frames {
        let count = (frames - samples.len()).min(block_size);
        engine
            .render_with_events_into(input, &mut scratch[..count])
            .expect("VM sequencer render must succeed");
        samples.extend_from_slice(&scratch[..count]);
    }
    EventExecution {
        samples,
        trace: engine.event_trace().expect("VM event trace").clone(),
    }
}

fn render_vm_events(
    program: &ExecutableProgram,
    input: &mut OfflineEventInput,
    block_size: usize,
) -> EventExecution {
    render_vm_events_with_trace(program, input, block_size, Some(64))
}

fn render_safe_events(
    program: &ExecutableProgram,
    input: &mut OfflineEventInput,
    block_size: usize,
) -> EventExecution {
    let ir = FrameKernelIr::lower(&program.as_compiled().bytecode).expect("kernel lowering");
    let mut kernel = FrameKernel::new_with_event_config(
        &ir,
        VmConfig {
            sample_rate: 8_000,
            block_size,
            ..VmConfig::default()
        },
        &event_config(),
    )
    .expect("safe event kernel creation must succeed");
    let frames = program.as_compiled().typed.render.render_samples as usize;
    let mut samples = Vec::with_capacity(frames);
    let mut scratch = vec![0.0; block_size];
    while samples.len() < frames {
        let count = (frames - samples.len()).min(block_size);
        kernel
            .render_with_events_into(input, &mut scratch[..count])
            .expect("safe sequencer render must succeed");
        samples.extend_from_slice(&scratch[..count]);
    }
    EventExecution {
        samples,
        trace: kernel.event_state().trace().clone(),
    }
}

fn assert_events(
    program: &ExecutableProgram,
    input: &mut OfflineEventInput,
    expected: &[f32],
) -> EventExecution {
    let vm = render_vm_events(program, input, 2);
    input.reset();
    let safe = render_safe_events(program, input, 1);
    common::assert_bitwise(&vm.samples, expected);
    common::assert_bitwise(&safe.samples, expected);
    assert_eq!(vm.trace.records(), safe.trace.records());
    vm
}

fn cancel() -> Vec<EventScalar> {
    vec![EventScalar::U64(0), EventScalar::U64(0)]
}

fn reset() -> Vec<EventScalar> {
    vec![EventScalar::U64(1), EventScalar::U64(0)]
}

fn restart(start: u64) -> Vec<EventScalar> {
    vec![EventScalar::U64(2), EventScalar::U64(start)]
}

fn push_control(input: &mut OfflineEventInput, at: u64, payload: Vec<EventScalar>) {
    input.push(QueueId::new(0), at, payload).unwrap();
}

fn event_diagnostic(
    program: &ExecutableProgram,
    input: &mut OfflineEventInput,
) -> linen::Diagnostic {
    let mut engine = program
        .create_engine_with_event_config(
            EngineConfig {
                sample_rate: 8_000,
                block_size: 1,
                ..EngineConfig::default()
            },
            &event_config(),
        )
        .unwrap();
    let frames = program.as_compiled().typed.render.render_samples as usize;
    for _ in 0..frames {
        if let Err(error) = engine.render_with_events_into(input, &mut [0.0]) {
            return linen::render::runtime_error_diagnostic(program.as_compiled(), error)
                .expect("source runtime diagnostic");
        }
    }
    panic!("sequencer program must fail")
}

fn compile_with_note_id(initial: &str, source: &str) -> ExecutableProgram {
    let declaration = "let next_note_id: Store<U64, 1> = store_from_seq([u64(1)]);";
    let replacement = format!("let next_note_id: Store<U64, 1> = store_from_seq([{initial}]);");
    let sequencer = include_str!("../stdlib/sequencers.ln").replacen(declaration, &replacement, 1);
    assert_ne!(sequencer, include_str!("../stdlib/sequencers.ln"));
    let mut sources = linen::module::ModuleSourceSet::new("input.ln", source).unwrap();
    for (path, module) in [
        ("stdlib/events.ln", include_str!("../stdlib/events.ln")),
        ("stdlib/notes.ln", include_str!("../stdlib/notes.ln")),
        (
            "stdlib/automation.ln",
            include_str!("../stdlib/automation.ln"),
        ),
        ("stdlib/sequencers.ln", sequencer.as_str()),
    ] {
        sources.add_module(path, module).unwrap();
    }
    linen::compile_executable_modules(
        &sources,
        linen::CompileConfig::default(),
        RenderConfig {
            sample_rate: 8_000,
            block_size: 2,
            ..RenderConfig::default()
        },
    )
    .unwrap()
    .result
    .expect("NoteId boundary source must compile")
}

#[test]
fn spec_4_11_schedule_score_registers_absolute_events_once_on_vm_and_safe() {
    let program = compile(
        "use \"stdlib/sequencers.ln\" as sequencers;\nlet pending = scheduler<Sig, 2>();\nlet score: Seq<Timed<Sig>, 2> = [at(u64(0), 1.0), at(u64(2), 2.0)];\nlet current = sequencers.schedule_score(pending, score);\nlet out: Sig = fold_events(current, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.5ms;",
    );
    assert_both(&program, &[1.0, 0.0, 2.0, 0.0]);
}

#[test]
fn spec_4_11_controlled_loop_uses_relative_offsets_and_future_start() {
    let program = compile(
        "use \"stdlib/sequencers.ln\" as sequencers;\nevent stream control: Events<sequencers.SequencerControl, 1>;\nlet pending = scheduler<Sig, 2>();\nlet pattern: Seq<Timed<Sig>, 2> = [at(u64(0), 1.0), at(u64(1), 2.0)];\nlet current = sequencers.play(pending, control, u64(2), sequencers.Loop { period: u64(2) }, pattern);\nlet out: Sig = fold_events(current, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 1ms;",
    );
    assert_both(&program, &[0.0, 0.0, 1.0, 2.0, 1.0, 2.0, 1.0, 2.0]);
}

#[test]
fn spec_4_11_play_notes_materializes_rests_durations_and_monotonic_ids() {
    let program = compile(
        "use \"stdlib/notes.ln\" as notes;\nuse \"stdlib/sequencers.ln\" as sequencers;\nevent stream control: Events<sequencers.SequencerControl, 1>;\nlet pending = scheduler<notes.NoteEvent, 4>();\nlet pattern: Seq<Timed<sequencers.NoteStep>, 3> = [at(u64(0), sequencers.Note { frequency_hz: 440.0, velocity: 0.8, duration: u64(1) }), at(u64(1), sequencers.Rest), at(u64(2), sequencers.Note { frequency_hz: 660.0, velocity: 0.7, duration: u64(0) })];\nlet current = sequencers.play_notes(pending, control, u64(0), sequencers.OneShot, pattern);\nlet state = notes.latch_mono(current, notes.mono_idle(notes.A4));\nlet active = match state.active_note { | Some(note) => narrow_u64(note.value), | None => 0.0, };\nlet out = state.frequency_hz + active + select32(state.gate, 1000.0, 0.0) + select32(state.trigger, 10000.0, 0.0);\nrender 0.375ms;",
    );
    assert_both(&program, &[11_441.0, 440.0, 660.0]);
}

#[test]
fn spec_4_11_reset_restart_clears_only_owned_pending_and_restores_note_ids() {
    let program = compile_events(
        r#"use "stdlib/events.ln" as events;
use "stdlib/notes.ln" as notes;
use "stdlib/sequencers.ln" as sequencers;
event input control: Events<sequencers.SequencerControl, 2>;
event stream resets: Events<notes.NoteEvent, 1>;
event stream combined: Events<notes.NoteEvent, 2>;
event stream other_control: Events<sequencers.SequencerControl, 1>;
let pending = scheduler<notes.NoteEvent, 4>();
let pattern: Seq<Timed<sequencers.NoteStep>, 1> = [
  at(u64(0), sequencers.Note { frequency_hz: 440.0, velocity: 0.8, duration: u64(2) })
];
let played = sequencers.play_notes(pending, control, u64(0), sequencers.Loop { period: u64(4) }, pattern);
let reset_events = sequencers.note_resets(control, resets);
let merged = events.merge(played, reset_events, combined);
let state = notes.latch_mono(merged, notes.mono_idle(notes.A4));
let other_pending = scheduler<Sig, 1>();
let other_pattern: Seq<Timed<Sig>, 1> = [at(u64(0), 7.0)];
let other = sequencers.play(other_pending, other_control, u64(0), sequencers.Loop { period: u64(1) }, other_pattern);
let other_sum: Sig = fold_events(other, 0.0, (sum, occurrence) => sum + occurrence.payload);
let active = match state.active_note { | Some(note) => narrow_u64(note.value), | None => 0.0, };
let out = state.frequency_hz + active + select32(state.gate, 1000.0, 0.0) + select32(state.trigger, 10000.0, 0.0) + other_sum;
render 0.75ms;"#,
    );
    assert_eq!(
        program.as_compiled().bytecode.events[0].payload_leaves,
        [EventScalarType::U64, EventScalarType::U64]
    );
    let mut input = OfflineEventInput::with_capacity(2);
    push_control(&mut input, 1, reset());
    push_control(&mut input, 3, restart(4));
    let execution = assert_events(
        &program,
        &mut input,
        &[11_448.0, 447.0, 447.0, 447.0, 11_448.0, 1_448.0],
    );
    let note_ons: Vec<_> = execution
        .trace
        .records()
        .iter()
        .filter(|record| {
            let payload = record.payload();
            payload.len() == 5 && payload[0] == EventScalar::U64(0)
        })
        .collect();
    assert_eq!(note_ons.len(), 4);
    for (record, at) in note_ons.iter().zip([0, 0, 4, 4]) {
        assert_eq!(record.at, at);
        assert_eq!(record.payload()[1], EventScalar::U64(1));
    }
    assert!(execution.trace.records().iter().any(|record| {
        record.at == 1 && record.payload().len() == 5 && record.payload()[0] == EventScalar::U64(2)
    }));
    assert!(execution.trace.records().iter().all(|record| {
        record.at != 2 || record.payload().len() != 5 || record.payload()[0] != EventScalar::U64(1)
    }));
    assert_eq!(
        execution
            .trace
            .records()
            .iter()
            .filter(|record| record.payload() == [EventScalar::sig(7.0)])
            .count(),
        6
    );
}

#[test]
fn spec_4_11_transpose_and_merge_preserve_time_note_ids_and_source_priority() {
    let program = compile_events(
        r#"use "stdlib/events.ln" as events;
use "stdlib/notes.ln" as notes;
use "stdlib/sequencers.ln" as sequencers;
event stream source: Events<notes.NoteEvent, 2>;
event stream mapped: Events<notes.NoteEvent, 2>;
event stream second: Events<notes.NoteEvent, 1>;
event output merged: Events<notes.NoteEvent, 3>;
let first = emit(source, notes.NoteOn {
  note_id: notes.NoteId { value: u64(7) }, frequency_hz: 440.0, velocity: 0.8
});
let second_note = emit(source, notes.NoteOn {
  note_id: notes.NoteId { value: u64(8) }, frequency_hz: 660.0, velocity: 0.7
});
let transposed = sequencers.transpose(source, mapped, 2.0);
let off = emit(second, notes.NoteOff { note_id: notes.NoteId { value: u64(8) } });
let combined = events.merge(transposed, second, merged);
let state = notes.latch_mono(combined, notes.mono_idle(notes.A4));
let out = state.frequency_hz + select32(state.gate, 10000.0, 0.0);
render 0.125ms;"#,
    );
    let execution = assert_events(&program, &mut OfflineEventInput::default(), &[1320.0]);
    let records = execution.trace.records();
    assert_eq!(records.len(), 8);
    for (record, (queue, id, sequence)) in records.iter().zip([
        (0, 0, 0),
        (0, 1, 1),
        (1, 2, 0),
        (1, 3, 1),
        (2, 4, 0),
        (3, 5, 0),
        (3, 6, 1),
        (3, 7, 2),
    ]) {
        assert_eq!(record.queue, QueueId::new(queue));
        assert_eq!((record.id, record.at, record.sequence), (id, 0, sequence));
    }
    assert_eq!(records[2].payload()[1], EventScalar::U64(7));
    assert_eq!(records[2].payload()[2], EventScalar::sig(880.0));
    assert_eq!(records[3].payload()[1], EventScalar::U64(8));
    assert_eq!(records[3].payload()[2], EventScalar::sig(1320.0));
    assert_eq!(records[7].payload(), records[4].payload());
}

#[test]
fn spec_4_11_empty_one_shot_and_loop_advance_without_events_or_capacity() {
    let program = compile_events(
        r#"use "stdlib/sequencers.ln" as sequencers;
event stream control: Events<sequencers.SequencerControl, 1>;
let empty: Seq<Timed<Sig>, 0> = [];
let one_pending = scheduler<Sig, 0>();
let loop_pending = scheduler<Sig, 0>();
let one = sequencers.play(one_pending, control, u64(0), sequencers.OneShot, empty);
let repeated = sequencers.play(loop_pending, control, u64(0), sequencers.Loop { period: u64(2) }, empty);
let one_sum: Sig = fold_events(one, 0.0, (sum, occurrence) => sum + occurrence.payload);
let loop_sum: Sig = fold_events(repeated, 0.0, (sum, occurrence) => sum + occurrence.payload);
let out = one_sum + loop_sum;
render 0.5ms;"#,
    );
    let execution = assert_events(&program, &mut OfflineEventInput::default(), &[0.0; 4]);
    assert!(execution.trace.records().is_empty());
}

#[test]
fn spec_4_11_cancel_stops_only_controlled_pattern_until_restart() {
    let program = compile_events(
        r#"use "stdlib/sequencers.ln" as sequencers;
event input control: Events<sequencers.SequencerControl, 2>;
event stream other_control: Events<sequencers.SequencerControl, 1>;
let pending = scheduler<Sig, 1>();
let pattern: Seq<Timed<Sig>, 1> = [at(u64(0), 1.0)];
let current = sequencers.play(pending, control, u64(0), sequencers.Loop { period: u64(2) }, pattern);
let current_sum: Sig = fold_events(current, 0.0, (sum, occurrence) => sum + occurrence.payload);
let other_pending = scheduler<Sig, 1>();
let other_pattern: Seq<Timed<Sig>, 1> = [at(u64(0), 7.0)];
let other = sequencers.play(other_pending, other_control, u64(0), sequencers.Loop { period: u64(1) }, other_pattern);
let other_sum: Sig = fold_events(other, 0.0, (sum, occurrence) => sum + occurrence.payload);
let out = current_sum * 10 + other_sum;
render 0.75ms;"#,
    );
    let mut input = OfflineEventInput::with_capacity(2);
    push_control(&mut input, 1, cancel());
    push_control(&mut input, 3, restart(4));
    let execution = assert_events(&program, &mut input, &[17.0, 7.0, 7.0, 7.0, 17.0, 7.0]);
    assert!(
        execution
            .trace
            .records()
            .iter()
            .all(|record| { record.at != 2 || record.payload() != [EventScalar::sig(1.0)] })
    );
    assert_eq!(
        execution
            .trace
            .records()
            .iter()
            .filter(|record| record.payload() == [EventScalar::sig(7.0)])
            .count(),
        6
    );
}

#[test]
fn spec_4_11_invalid_loop_period_offset_and_note_duration_have_exact_origins() {
    let zero_period = compile_events(
        r#"use "stdlib/sequencers.ln" as sequencers;
event stream control: Events<sequencers.SequencerControl, 1>;
let pending = scheduler<Sig, 1>();
let pattern: Seq<Timed<Sig>, 0> = [];
let current = sequencers.play(pending, control, u64(0), sequencers.Loop { period: u64(0) }, pattern);
let out: Sig = fold_events(current, 0.0, (sum, occurrence) => sum + occurrence.payload);
render 0.125ms;"#,
    );
    let diagnostic = event_diagnostic(&zero_period, &mut OfflineEventInput::default());
    assert_eq!(diagnostic.code(), linen::ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(0));
    common::assert_primary(
        include_str!("../stdlib/sequencers.ln"),
        &diagnostic,
        "ensure(period > u64(0))",
    );

    let bad_offset = compile_events(
        r#"use "stdlib/sequencers.ln" as sequencers;
event stream control: Events<sequencers.SequencerControl, 1>;
let pending = scheduler<Sig, 1>();
let pattern: Seq<Timed<Sig>, 1> = [at(u64(2), 1.0)];
let current = sequencers.play(pending, control, u64(0), sequencers.Loop { period: u64(2) }, pattern);
let out: Sig = fold_events(current, 0.0, (sum, occurrence) => sum + occurrence.payload);
render 0.125ms;"#,
    );
    let diagnostic = event_diagnostic(&bad_offset, &mut OfflineEventInput::default());
    assert_eq!(diagnostic.sample_index(), Some(0));
    common::assert_primary(
        include_str!("../stdlib/sequencers.ln"),
        &diagnostic,
        "ensure(valid_offsets == u64(1))",
    );

    let bad_duration = compile_events(
        r#"use "stdlib/notes.ln" as notes;
use "stdlib/sequencers.ln" as sequencers;
event stream control: Events<sequencers.SequencerControl, 1>;
let pending = scheduler<notes.NoteEvent, 2>();
let pattern: Seq<Timed<sequencers.NoteStep>, 1> = [
  at(0xffffffffffffffff, sequencers.Note { frequency_hz: 440.0, velocity: 0.8, duration: u64(1) })
];
let current = sequencers.play_notes(pending, control, u64(0), sequencers.OneShot, pattern);
let state = notes.latch_mono(current, notes.mono_idle(notes.A4));
let out = select32(state.gate, 1.0, 0.0);
render 0.125ms;"#,
    );
    let diagnostic = event_diagnostic(&bad_duration, &mut OfflineEventInput::default());
    assert_eq!(diagnostic.sample_index(), Some(0));
    common::assert_primary(
        include_str!("../stdlib/sequencers.ln"),
        &diagnostic,
        "ensure(off_at >= at)",
    );
}

#[test]
fn spec_4_11_past_restart_is_checked_against_zero_based_absolute_clock() {
    let program = compile_events(
        r#"use "stdlib/sequencers.ln" as sequencers;
event input control: Events<sequencers.SequencerControl, 1>;
let pending = scheduler<Sig, 1>();
let pattern: Seq<Timed<Sig>, 1> = [at(u64(0), 1.0)];
let current = sequencers.play(pending, control, u64(0), sequencers.Loop { period: u64(2) }, pattern);
let out: Sig = fold_events(current, 0.0, (sum, occurrence) => sum + occurrence.payload);
render 0.375ms;"#,
    );
    let mut input = OfflineEventInput::with_capacity(1);
    push_control(&mut input, 1, restart(0));
    let diagnostic = event_diagnostic(&program, &mut input);
    assert_eq!(diagnostic.code(), linen::ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(1));
    common::assert_primary(
        include_str!("../stdlib/sequencers.ln"),
        &diagnostic,
        "ensure(start >= clock)",
    );
}

#[test]
fn spec_4_11_note_id_max_is_available_once_and_next_attempt_is_checked() {
    let success = compile_with_note_id(
        "0xffffffffffffffff",
        r#"use "stdlib/notes.ln" as notes;
use "stdlib/sequencers.ln" as sequencers;
event stream control: Events<sequencers.SequencerControl, 1>;
let pending = scheduler<notes.NoteEvent, 2>();
let pattern: Seq<Timed<sequencers.NoteStep>, 1> = [
  at(u64(0), sequencers.Note { frequency_hz: 440.0, velocity: 0.8, duration: u64(1) })
];
let current = sequencers.play_notes(pending, control, u64(0), sequencers.OneShot, pattern);
let state = notes.latch_mono(current, notes.mono_idle(notes.A4));
let out = select32(state.gate, 1.0, 0.0);
render 0.25ms;"#,
    );
    let execution = assert_events(&success, &mut OfflineEventInput::default(), &[1.0, 0.0]);
    assert!(execution.trace.records().iter().any(|record| {
        record.payload().len() == 5
            && record.payload()[0] == EventScalar::U64(0)
            && record.payload()[1] == EventScalar::U64(u64::MAX)
    }));

    let exhausted = compile_with_note_id(
        "0xffffffffffffffff",
        r#"use "stdlib/notes.ln" as notes;
use "stdlib/sequencers.ln" as sequencers;
event stream control: Events<sequencers.SequencerControl, 1>;
let pending = scheduler<notes.NoteEvent, 4>();
let pattern: Seq<Timed<sequencers.NoteStep>, 2> = [
  at(u64(0), sequencers.Note { frequency_hz: 440.0, velocity: 0.8, duration: u64(1) }),
  at(u64(0), sequencers.Note { frequency_hz: 660.0, velocity: 0.7, duration: u64(1) })
];
let current = sequencers.play_notes(pending, control, u64(0), sequencers.OneShot, pattern);
let state = notes.latch_mono(current, notes.mono_idle(notes.A4));
let out = select32(state.gate, 1.0, 0.0);
render 0.125ms;"#,
    );
    let diagnostic = event_diagnostic(&exhausted, &mut OfflineEventInput::default());
    assert_eq!(diagnostic.code(), linen::ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(0));
    common::assert_primary(
        include_str!("../stdlib/sequencers.ln"),
        &diagnostic,
        "ensure(next != u64(0))",
    );

    let mut engine = exhausted
        .create_engine_with_event_config(
            EngineConfig {
                sample_rate: 8_000,
                block_size: 1,
                ..EngineConfig::default()
            },
            &event_config(),
        )
        .unwrap();
    engine
        .render_with_events_into(&mut OfflineEventInput::default(), &mut [0.0])
        .expect_err("second NoteId must fail");
    assert_eq!(engine.sample_index(), 0);
    assert!(engine.event_trace().unwrap().records().is_empty());
}

#[test]
fn spec_4_11_canonical_note_and_automation_lanes_match_hand_written_trace() {
    let program = compile_events(
        r#"use "stdlib/automation.ln" as automation;
use "stdlib/events.ln" as events;
use "stdlib/notes.ln" as notes;
use "stdlib/sequencers.ln" as sequencers;
event stream control: Events<sequencers.SequencerControl, 1>;
let note_pending = scheduler<notes.NoteEvent, 6>();
let note_pattern: Seq<Timed<sequencers.NoteStep>, 3> = [
  at(u64(0), sequencers.Note { frequency_hz: 440.0, velocity: 0.8, duration: u64(960) }),
  at(u64(0), sequencers.Note { frequency_hz: 660.0, velocity: 0.7, duration: u64(1440) }),
  at(u64(960), sequencers.Note { frequency_hz: 520.0, velocity: 0.6, duration: u64(480) })
];
let note_events = sequencers.play_notes(note_pending, control, u64(0), sequencers.OneShot, note_pattern);
let state = notes.latch_mono(note_events, notes.mono_idle(notes.A4));
let cutoff = automation.ParameterId { value: u64(1) };
let parameter_pending = scheduler<automation.ParameterEvent, 2>();
let parameter_pattern: Seq<Timed<automation.ParameterEvent>, 2> = [
  at(u64(0), automation.Set { parameter: cutoff, value: 1000.0 }),
  at(u64(480), automation.LinearTo { parameter: cutoff, target: 3000.0, duration: u64(480) })
];
let parameter_events = sequencers.play(parameter_pending, control, u64(0), sequencers.OneShot, parameter_pattern);
let initial: Seq<automation.ParameterState, 1> = [automation.parameter(cutoff, 1000.0)];
let bank = automation.parameter_bank(initial);
let updated = automation.apply(bank, initial, parameter_events);
let active = match state.active_note { | Some(note) => narrow_u64(note.value), | None => 0.0, };
let out = state.frequency_hz + state.velocity + active + select32(state.gate, 10000.0, 0.0) + select32(state.trigger, 100000.0, 0.0) + narrow(automation.value(bank, initial, cutoff)) / 1000;
render 187.5ms;"#,
    );
    let vm = render_vm_events(&program, &mut OfflineEventInput::default(), 2);
    let safe = render_safe_events(&program, &mut OfflineEventInput::default(), 1);
    common::assert_bitwise(&vm.samples, &safe.samples);
    for (index, expected) in [
        (0, 110_663.7),
        (480, 10_663.7),
        (720, 10_664.7),
        (960, 110_526.6),
        (1440, 523.6),
    ] {
        common::assert_close(vm.samples[index], expected, index);
    }
    let records = vm.trace.records();
    assert_eq!(records.len(), 8);
    for (record, (queue, at, id, sequence)) in records.iter().zip([
        (1, 0, 0, 0),
        (1, 0, 2, 2),
        (2, 0, 6, 0),
        (2, 480, 7, 1),
        (1, 960, 1, 1),
        (1, 960, 4, 4),
        (1, 1440, 3, 3),
        (1, 1440, 5, 5),
    ]) {
        assert_eq!(record.queue, QueueId::new(queue));
        assert_eq!((record.at, record.id, record.sequence), (at, id, sequence));
    }
    assert_eq!(records[0].payload()[1], EventScalar::U64(1));
    assert_eq!(records[1].payload()[1], EventScalar::U64(2));
    assert_eq!(records[4].payload()[4], EventScalar::U64(1));
    assert_eq!(records[5].payload()[1], EventScalar::U64(3));
    assert_eq!(records[6].payload()[4], EventScalar::U64(2));
    assert_eq!(records[7].payload()[4], EventScalar::U64(3));
}

#[test]
fn spec_4_11_source_reset_controls_note_latch_and_active_ramp_before_restart() {
    let program = compile_events(
        r#"use "stdlib/automation.ln" as automation;
use "stdlib/events.ln" as events;
use "stdlib/notes.ln" as notes;
use "stdlib/sequencers.ln" as sequencers;
event input control: Events<sequencers.SequencerControl, 2>;
event stream note_reset_stream: Events<notes.NoteEvent, 1>;
event stream note_combined: Events<notes.NoteEvent, 2>;
event stream parameter_reset_stream: Events<automation.ParameterEvent, 1>;
event stream parameter_combined: Events<automation.ParameterEvent, 2>;
let note_pending = scheduler<notes.NoteEvent, 2>();
let note_pattern: Seq<Timed<sequencers.NoteStep>, 1> = [
  at(u64(0), sequencers.Note { frequency_hz: 440.0, velocity: 0.8, duration: u64(4) })
];
let played_notes = sequencers.play_notes(note_pending, control, u64(0), sequencers.Loop { period: u64(8) }, note_pattern);
let note_resets = sequencers.note_resets(control, note_reset_stream);
let note_events = events.merge(played_notes, note_resets, note_combined);
let state = notes.latch_mono(note_events, notes.mono_idle(notes.A4));
let cutoff = automation.ParameterId { value: u64(1) };
let parameter_pending = scheduler<automation.ParameterEvent, 1>();
let parameter_pattern: Seq<Timed<automation.ParameterEvent>, 1> = [
  at(u64(0), automation.LinearTo { parameter: cutoff, target: 3000.0, duration: u64(4) })
];
let played_parameters = sequencers.play(parameter_pending, control, u64(0), sequencers.Loop { period: u64(8) }, parameter_pattern);
let parameter_resets = sequencers.parameter_resets(control, [automation.parameter(cutoff, 1000.0)], parameter_reset_stream);
let parameter_events = events.merge(played_parameters, parameter_resets, parameter_combined);
let initial: Seq<automation.ParameterState, 1> = [automation.parameter(cutoff, 1000.0)];
let bank = automation.parameter_bank(initial);
let updated = automation.apply(bank, initial, parameter_events);
let active = match state.active_note { | Some(note) => narrow_u64(note.value), | None => 0.0, };
let out = active + select32(state.gate, 10000.0, 0.0) + select32(state.trigger, 100000.0, 0.0) + narrow(automation.value(bank, initial, cutoff));
render 1ms;"#,
    );
    let mut input = OfflineEventInput::with_capacity(2);
    push_control(&mut input, 2, reset());
    push_control(&mut input, 4, restart(6));
    let execution = assert_events(
        &program,
        &mut input,
        &[
            111_001.0, 11_501.0, 1_000.0, 1_000.0, 1_000.0, 1_000.0, 111_001.0, 11_501.0,
        ],
    );
    assert!(
        execution
            .trace
            .records()
            .iter()
            .any(|record| record.at == 0)
    );
    assert!(execution.trace.records().iter().any(|record| {
        record.at == 2 && record.payload().len() == 5 && record.payload()[0] == EventScalar::U64(2)
    }));
    assert!(execution.trace.records().iter().all(|record| {
        record.at != 4 || record.payload().len() != 5 || record.payload()[0] != EventScalar::U64(1)
    }));
}

#[test]
fn spec_4_11_generated_patterns_match_independent_pattern_player() {
    for seed in 0..8_u64 {
        let looping = seed % 2 == 1;
        let start = seed % 4;
        let period = seed / 2 + 1;
        let length = (seed as usize * 3) % 5;
        let offsets: Vec<u64> = (0..length)
            .map(|index| ((index as u64 * 2 + seed) % period).min(period - 1))
            .collect();
        let source_offsets = offsets
            .iter()
            .enumerate()
            .map(|(index, offset)| {
                let at = if looping { *offset } else { start + offset };
                format!("at(u64({at}), {}.0)", index + 1)
            })
            .collect::<Vec<_>>()
            .join(", ");
        let source = format!(
            "use \"stdlib/sequencers.ln\" as sequencers;\nevent stream control: Events<sequencers.SequencerControl, 1>;\nlet pending = scheduler<Sig, 4>();\nlet pattern: Seq<Timed<Sig>, {length}> = [{source_offsets}];\nlet mode = {};\nlet current = sequencers.play(pending, control, u64({start}), mode, pattern);\nlet out: Sig = fold_events(current, 0.0, (sum, occurrence) => sum + occurrence.payload);\nrender 1.5ms;",
            if looping {
                format!("sequencers.Loop {{ period: u64({period}) }}")
            } else {
                "sequencers.OneShot".to_string()
            }
        );
        let program = compile(&source);

        let scheduler = IndependentSchedulerId(0);
        let mut independent = IndependentEngine::new(64, 64);
        independent
            .add_scheduler(scheduler, IndependentQueueId(1), 4)
            .unwrap();
        let mut player = IndependentPatternPlayer::new(
            scheduler,
            IndependentPattern {
                start,
                mode: if looping {
                    IndependentPatternMode::Loop { period }
                } else {
                    IndependentPatternMode::OneShot
                },
                events: offsets
                    .iter()
                    .enumerate()
                    .map(|(index, offset)| IndependentTimed {
                        at: if looping { *offset } else { start + offset },
                        payload: IndependentValue::U64(index as u64 + 1),
                    })
                    .collect(),
            },
            0,
        )
        .unwrap();
        let mut expected = Vec::new();
        for _ in 0..12 {
            independent
                .transact(&[], |frame| {
                    player.sync(frame)?;
                    Ok(())
                })
                .unwrap();
            let sum =
                independent
                    .scheduler_current(scheduler)
                    .iter()
                    .fold(0.0_f32, |sum, occurrence| {
                        sum + match occurrence.payload {
                            IndependentValue::U64(value) => value as f32,
                            _ => panic!("generated pattern payload must be U64"),
                        }
                    });
            expected.push(sum);
        }
        common::assert_bitwise(&common::vm_values(&program), &expected);
        common::assert_bitwise(&safe_values(&program), &expected);
    }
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

fn integrated_expected() -> Vec<f32> {
    let parameters = Parameters {
        attack: 0.0005,
        decay: 0.0005,
        sustain: 0.5,
        release: 0.0005,
    };
    let mut adsr = Adsr::new();
    let mut pm = PmSine::new();
    (0..8_u64)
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
        .collect()
}

fn compile_integrated(optimization: linen::OptimizationLevel) -> ExecutableProgram {
    linen::compile_executable_modules(
        &common::stdlib_sources("input.ln", INTEGRATED),
        linen::CompileConfig {
            optimization,
            ..linen::CompileConfig::default()
        },
        RenderConfig {
            sample_rate: 8_000,
            block_size: 2,
            ..RenderConfig::default()
        },
    )
    .unwrap()
    .result
    .expect("integrated sequencer source must compile")
}

fn assert_reset_repeats(program: &ExecutableProgram, expected: &[f32]) {
    let mut engine = program
        .create_engine_with_event_config(
            EngineConfig {
                sample_rate: 8_000,
                block_size: 2,
                ..EngineConfig::default()
            },
            &event_config(),
        )
        .unwrap();
    let mut first_trace = None;
    for _ in 0..2 {
        let mut actual = Vec::new();
        let mut scratch = [0.0; 2];
        while actual.len() < expected.len() {
            let count = (expected.len() - actual.len()).min(2);
            engine
                .render_with_events_into(&mut OfflineEventInput::default(), &mut scratch[..count])
                .unwrap();
            actual.extend_from_slice(&scratch[..count]);
        }
        common::assert_bitwise(&actual, expected);
        let trace = engine.event_trace().unwrap().records();
        if let Some(first) = &first_trace {
            assert_eq!(trace, first);
        } else {
            first_trace = Some(trace.to_vec());
        }
        engine.reset();
    }
}

fn assert_variable_partitions(program: &ExecutableProgram, expected: &[f32]) {
    let mut engine = program
        .create_engine_with_event_config(
            EngineConfig {
                sample_rate: 8_000,
                block_size: 5,
                ..EngineConfig::default()
            },
            &event_config(),
        )
        .unwrap();
    let partitions = [1, 3, 2, 5, 0, 4];
    let mut actual = Vec::new();
    let mut scratch = [0.0; 5];
    let mut partition = 0;
    while actual.len() < expected.len() {
        let count = partitions[partition % partitions.len()].min(expected.len() - actual.len());
        engine
            .render_with_events_into(&mut OfflineEventInput::default(), &mut scratch[..count])
            .unwrap();
        actual.extend_from_slice(&scratch[..count]);
        partition += 1;
    }
    common::assert_bitwise(&actual, expected);
}

fn assert_two_engines(program: &ExecutableProgram, expected: &[f32]) {
    let config = EngineConfig {
        sample_rate: 8_000,
        block_size: 1,
        ..EngineConfig::default()
    };
    let mut first = program
        .create_engine_with_event_config(config, &event_config())
        .unwrap();
    let mut second = program
        .create_engine_with_event_config(config, &event_config())
        .unwrap();
    for expected_sample in expected {
        let mut first_sample = [0.0];
        let mut second_sample = [0.0];
        first
            .render_with_events_into(&mut OfflineEventInput::default(), &mut first_sample)
            .unwrap();
        second
            .render_with_events_into(&mut OfflineEventInput::default(), &mut second_sample)
            .unwrap();
        common::assert_bitwise(&first_sample, &second_sample);
        common::assert_bitwise(&first_sample, &[*expected_sample]);
    }
    assert_eq!(
        first.event_trace().unwrap().records(),
        second.event_trace().unwrap().records()
    );
}

#[test]
fn spec_4_11_integrated_sequencer_preserves_execution_reset_and_trace_matrix() {
    let expected = integrated_expected();
    for optimization in [
        linen::OptimizationLevel::None,
        linen::OptimizationLevel::Baseline,
    ] {
        let program = compile_integrated(optimization);
        for block_size in [1, 3, 64, 127, 128, 256] {
            let vm = render_vm_events(&program, &mut OfflineEventInput::default(), block_size);
            let safe = render_safe_events(&program, &mut OfflineEventInput::default(), block_size);
            common::assert_bitwise(&vm.samples, &expected);
            common::assert_bitwise(&safe.samples, &expected);
            assert_eq!(vm.trace.records(), safe.trace.records());
        }
        assert_reset_repeats(&program, &expected);
        assert_two_engines(&program, &expected);
        assert_variable_partitions(&program, &expected);

        let mut stripped = program.clone();
        stripped.strip_debug_info();
        let execution = render_vm_events(&stripped, &mut OfflineEventInput::default(), 3);
        common::assert_bitwise(&execution.samples, &expected);

        let full = render_vm_events(&program, &mut OfflineEventInput::default(), 2);
        for capacity in [None, Some(0), Some(4)] {
            let bounded = render_vm_events_with_trace(
                &program,
                &mut OfflineEventInput::default(),
                2,
                capacity,
            );
            common::assert_bitwise(&bounded.samples, &full.samples);
            let prefix = &full.trace.records()[..bounded.trace.records().len()];
            assert_eq!(bounded.trace.records(), prefix);
        }

        let realtime_program = std::sync::Arc::new(program);
        let (mut callback, _monitor) = linen::RealtimeCallback::new(
            &realtime_program,
            EngineConfig {
                sample_rate: 8_000,
                block_size: 2,
                ..EngineConfig::default()
            },
        )
        .unwrap();
        let mut actual = [0.0; 8];
        callback.render_output(&mut actual);
        common::assert_bitwise(&actual, &expected);
    }
}

#[test]
fn spec_4_11_integrated_event_memory_has_exact_and_over_limit_outcomes() {
    let program = compile_integrated(linen::OptimizationLevel::Baseline);
    let bytes = program.as_compiled().ir.event_memory_bytes;
    program
        .create_engine(EngineConfig {
            sample_rate: 8_000,
            block_size: 1,
            max_event_memory_bytes: bytes,
            ..EngineConfig::default()
        })
        .expect("exact event memory must succeed");
    let error = program
        .create_engine(EngineConfig {
            sample_rate: 8_000,
            block_size: 1,
            max_event_memory_bytes: bytes - 1,
            ..EngineConfig::default()
        })
        .expect_err("over-limit event memory must fail");
    assert!(matches!(
        error,
        linen::EngineCreateError::VmCreate(linen::vm::VmCreateError::EventMemoryLimit {
            requested,
            limit,
        }) if requested == bytes && limit == bytes - 1
    ));
}
