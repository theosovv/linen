mod common;

#[allow(dead_code)]
#[path = "../test-support/reference/envelope.rs"]
mod independent_envelope;
#[allow(dead_code)]
#[path = "../test-support/reference/pm.rs"]
mod independent_pm;

use independent_envelope::{Adsr, Parameters};
use independent_pm::PmSine;
use linen::kernel::{FrameKernel, FrameKernelIr};
use linen::vm::VmConfig;
use linen::{
    CompiledProgram, EngineConfig, EventConfig, EventScalar, EventScalarType, ExecutableProgram,
    OfflineEventInput, QueueId, RenderConfig,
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
    .expect("8C.6 primitive source must compile")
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
    .expect("8C.6 event source must compile")
}

fn render_vm_events(program: &ExecutableProgram, input: &mut OfflineEventInput) -> Vec<f32> {
    let mut engine = program
        .create_engine_with_event_config(
            EngineConfig {
                sample_rate: 8_000,
                block_size: 2,
                ..EngineConfig::default()
            },
            &EventConfig::default(),
        )
        .expect("VM event engine creation must succeed");
    let frames = program.as_compiled().typed.render.render_samples as usize;
    let mut samples = Vec::with_capacity(frames);
    let mut block = [0.0; 2];
    while samples.len() < frames {
        let count = (frames - samples.len()).min(2);
        engine
            .render_with_events_into(input, &mut block[..count])
            .expect("VM event render must succeed");
        samples.extend_from_slice(&block[..count]);
    }
    samples
}

fn render_safe_events(program: &ExecutableProgram, input: &mut OfflineEventInput) -> Vec<f32> {
    let ir = FrameKernelIr::lower(&program.as_compiled().bytecode).expect("kernel lowering");
    let mut kernel = FrameKernel::new_with_event_config(
        &ir,
        VmConfig {
            sample_rate: 8_000,
            block_size: 1,
            ..VmConfig::default()
        },
        &EventConfig::default(),
    )
    .expect("safe event kernel creation must succeed");
    let frames = program.as_compiled().typed.render.render_samples as usize;
    let mut samples = Vec::with_capacity(frames);
    while samples.len() < frames {
        let mut block = [0.0];
        kernel
            .render_with_events_into(input, &mut block)
            .expect("safe event render must succeed");
        samples.push(block[0]);
    }
    samples
}

fn assert_events(program: &ExecutableProgram, input: &mut OfflineEventInput, expected: &[f32]) {
    let vm = render_vm_events(program, input);
    input.reset();
    let safe = render_safe_events(program, input);
    common::assert_bitwise(&vm, expected);
    common::assert_bitwise(&safe, expected);
}

fn note_on(id: u64, frequency_hz: f32, velocity: f32) -> Vec<EventScalar> {
    vec![
        EventScalar::U64(0),
        EventScalar::U64(id),
        EventScalar::sig(frequency_hz),
        EventScalar::sig(velocity),
        EventScalar::U64(0),
    ]
}

fn note_off(id: u64) -> Vec<EventScalar> {
    vec![
        EventScalar::U64(1),
        EventScalar::U64(0),
        EventScalar::sig(0.0),
        EventScalar::sig(0.0),
        EventScalar::U64(id),
    ]
}

fn note_reset() -> Vec<EventScalar> {
    vec![
        EventScalar::U64(2),
        EventScalar::U64(0),
        EventScalar::sig(0.0),
        EventScalar::sig(0.0),
        EventScalar::U64(0),
    ]
}

fn push_input(input: &mut OfflineEventInput, at: u64, payload: Vec<EventScalar>) {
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
            &EventConfig::default(),
        )
        .unwrap();
    let error = engine
        .render_with_events_into(input, &mut [0.0])
        .expect_err("event program must fail");
    linen::render::runtime_error_diagnostic(program.as_compiled(), error)
        .expect("source runtime diagnostic")
}

#[test]
fn spec_4_11_canonical_event_transforms_map_filter_merge_and_latch() {
    let program = compile(
        "use \"stdlib/events.ln\" as events;\nevent stream source: Events<Sig, 2>;\nevent stream mapped: Events<Sig, 2>;\nevent stream filtered: Events<Sig, 2>;\nevent output merged: Events<Sig, 4>;\nlet first = emit(source, 0.25);\nlet second = emit(source, 0.5);\nlet mapped_events = events.map(source, mapped, (value) => value * 2);\nlet filtered_events = events.filter(source, filtered, (value) => value > 0.3);\nlet merged_events = events.merge(mapped_events, filtered_events, merged);\nlet initial: Sig = 0.0;\nlet latched = events.latch(source, initial, (state, value) => state + value);\nlet merged_sum: Sig = fold_events(merged_events, 0.0, (state, occurrence) => state + occurrence.payload);\nlet out = latched + merged_sum;\nrender 0.125ms;",
    );
    assert_both(&program, &[2.75]);
}

#[test]
fn spec_4_11_source_repeat_schedules_next_single_event_after_each_due_occurrence() {
    let program = compile(
        "use \"stdlib/events.ln\" as events;\nlet pending = scheduler<Sig, 1>();\nlet repeated = events.repeat(pending, u64(0), u64(2), 1.5);\nlet out: Sig = fold_events(repeated, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.75ms;",
    );
    assert_both(&program, &[1.5, 0.0, 1.5, 0.0, 1.5, 0.0]);
}

#[test]
fn spec_4_11_inline_mapper_substitutes_inside_effectful_event_loop() {
    let program = compile(
        "let map = <T, U, const N: U64, const M: U64>(input: Events<T, N>, output: Events<U, M>, mapper: (T) => U): Events<U, M> => { let applied = each_events(input, (occurrence) => emit(output, mapper(occurrence.payload))); output };\nevent stream source: Events<Sig, 2>;\nevent output mapped: Events<Sig, 2>;\nlet first = emit(source, 0.25);\nlet second = emit(source, 0.5);\nlet transformed = map(source, mapped, (value) => value * 2);\nlet out: Sig = fold_events(transformed, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.125ms;",
    );
    assert_both(&program, &[1.5]);
}

#[test]
fn spec_4_11_inline_function_parameters_substitute_generic_bodies_and_captures() {
    let program = compile(
        "let apply = <T, U>(value: T, mapper: (T) => U): U => mapper(value);\nlet twice = (value: Sig, mapper: (Sig) => Sig): Sig => mapper(mapper(value));\nlet captured = 0.3;\nlet first = apply<Sig, Sig>(0.4, (input) => input * captured);\nlet out = twice(first, (input) => input + 0.5);\nrender 0.125ms;",
    );
    assert_both(&program, &[1.12]);
}

#[test]
fn spec_4_8_7_wide_u64_uses_one_explicit_ieee_conversion_on_vm_and_safe() {
    for (literal, value) in [
        ("0x0", 0_u64),
        ("0x1", 1),
        ("0x1fffffffffffff", 9_007_199_254_740_991),
        ("0x20000000000000", 9_007_199_254_740_992),
        ("0x20000000000001", 9_007_199_254_740_993),
        ("0xffffffffffffffff", u64::MAX),
    ] {
        let program = compile(&format!(
            "let converted = wide_u64({literal});\nlet out = narrow(converted);\nrender 0.125ms;"
        ));
        assert_both(&program, &[value as f64 as f32]);
    }
}

#[test]
fn spec_4_11_phase_with_reset_returns_zero_and_advances_from_zero_on_vm_and_safe() {
    let program = compile(
        "let frame = feedback(previous: U64, u64(0)) { previous + u64(1) };\nlet reset = frame == u64(3);\nlet out = narrow(phase_with_reset(reset, 2000));\nrender 0.75ms;",
    );
    assert_both(&program, &[0.0, 0.25, 0.0, 0.25, 0.5, 0.75]);
}

fn mono_expected(frequency: f32, velocity: f32, id: u64, gate: bool, trigger: bool) -> f32 {
    frequency
        + velocity
        + id as f32
        + if gate { 10_000.0 } else { 0.0 }
        + if trigger { 100_000.0 } else { 0.0 }
}

#[test]
fn spec_4_11_canonical_mono_latch_matches_independent_lifecycle_vectors() {
    let program = compile_events(
        "use \"stdlib/notes.ln\" as notes;\nevent input note_input: Events<notes.NoteEvent, 4>;\nlet state = notes.latch_mono(note_input, notes.mono_idle(notes.A4));\nlet active = match state.active_note { | Some(note) => narrow_u64(note.value), | None => 0.0, };\nlet out = state.frequency_hz + state.velocity + active + select32(state.gate, 10000.0, 0.0) + select32(state.trigger, 100000.0, 0.0);\nrender 0.75ms;",
    );
    assert_eq!(
        program.as_compiled().bytecode.events[0].payload_leaves,
        [
            EventScalarType::U64,
            EventScalarType::U64,
            EventScalarType::Sig,
            EventScalarType::Sig,
            EventScalarType::U64,
        ]
    );
    let mut input = OfflineEventInput::with_capacity(10);
    push_input(&mut input, 0, note_on(1, 440.0, 0.8));
    push_input(&mut input, 0, note_on(2, 660.0, 0.7));
    push_input(&mut input, 2, note_off(1));
    push_input(&mut input, 3, note_off(2));
    push_input(&mut input, 3, note_on(3, 520.0, 0.6));
    push_input(&mut input, 4, note_on(4, 220.0, 0.4));
    push_input(&mut input, 4, note_off(4));
    push_input(&mut input, 5, note_on(5, 110.0, 0.2));
    push_input(&mut input, 5, note_reset());
    let expected = [
        mono_expected(660.0, 0.7, 2, true, true),
        mono_expected(660.0, 0.7, 2, true, false),
        mono_expected(660.0, 0.7, 2, true, false),
        mono_expected(520.0, 0.6, 3, true, true),
        mono_expected(220.0, 0.4, 0, false, false),
        mono_expected(110.0, 0.2, 0, false, false),
    ];
    assert_events(&program, &mut input, &expected);
}

fn parameter_set(id: u64, value: f64) -> Vec<EventScalar> {
    vec![
        EventScalar::U64(0),
        EventScalar::U64(id),
        EventScalar::sig64(value),
        EventScalar::U64(0),
        EventScalar::sig64(0.0),
        EventScalar::U64(0),
        EventScalar::U64(0),
    ]
}

fn parameter_linear(id: u64, target: f64, duration: u64) -> Vec<EventScalar> {
    vec![
        EventScalar::U64(1),
        EventScalar::U64(0),
        EventScalar::sig64(0.0),
        EventScalar::U64(id),
        EventScalar::sig64(target),
        EventScalar::U64(duration),
        EventScalar::U64(0),
    ]
}

fn parameter_reset(id: u64) -> Vec<EventScalar> {
    vec![
        EventScalar::U64(2),
        EventScalar::U64(0),
        EventScalar::sig64(0.0),
        EventScalar::U64(0),
        EventScalar::sig64(0.0),
        EventScalar::U64(0),
        EventScalar::U64(id),
    ]
}

fn automation_program(initial: f64) -> ExecutableProgram {
    compile_events(&format!(
        "use \"stdlib/automation.ln\" as automation;\nevent input parameters: Events<automation.ParameterEvent, 4>;\nlet cutoff = automation.ParameterId {{ value: u64(1) }};\nlet initial: Seq<automation.ParameterState, 1> = [automation.parameter(cutoff, {initial})];\nlet bank = automation.parameter_bank(initial);\nlet updated = automation.apply(bank, initial, parameters);\nlet out = narrow(automation.value(bank, initial, cutoff));\nrender 0.75ms;"
    ))
}

#[test]
fn spec_4_11_automation_position_ramp_reaches_exact_target_without_accumulation() {
    let program = automation_program(1000.0);
    assert_eq!(
        program.as_compiled().bytecode.events[0].payload_leaves,
        [
            EventScalarType::U64,
            EventScalarType::U64,
            EventScalarType::Sig64,
            EventScalarType::U64,
            EventScalarType::Sig64,
            EventScalarType::U64,
            EventScalarType::U64,
        ]
    );
    let mut input = OfflineEventInput::with_capacity(1);
    push_input(&mut input, 0, parameter_linear(1, 3000.0, 4));
    assert_events(
        &program,
        &mut input,
        &[1000.0, 1500.0, 2000.0, 2500.0, 3000.0, 3000.0],
    );
}

#[test]
fn spec_4_11_automation_same_frame_interruption_set_zero_and_reset_are_exact() {
    let program = automation_program(0.0);
    let mut input = OfflineEventInput::with_capacity(5);
    push_input(&mut input, 0, parameter_linear(1, 100.0, 4));
    push_input(&mut input, 0, parameter_linear(1, 200.0, 2));
    push_input(&mut input, 3, parameter_set(1, 50.0));
    push_input(&mut input, 4, parameter_linear(1, 70.0, 0));
    push_input(&mut input, 5, parameter_reset(1));
    assert_events(&program, &mut input, &[0.0, 100.0, 200.0, 50.0, 70.0, 0.0]);
}

#[test]
fn spec_4_11_adsr_with_trigger_matches_independent_position_state_machine() {
    let program = compile(
        "use \"stdlib/envelopes.ln\" as envelopes;\nlet frame = feedback(previous: U64, u64(0)) { previous + u64(1) };\nlet gate_word = select_u64(frame <= u64(3), u64(1), select_u64(frame >= u64(6), u64(1), u64(0)));\nlet trigger_word = select_u64(frame == u64(3), u64(1), select_u64(frame == u64(5), u64(1), u64(0)));\nlet gate = gate_word == u64(1);\nlet trigger = trigger_word == u64(1);\nlet out = envelopes.adsr_with_trigger(gate, trigger, 0.0005, 0.0005, 0.5, 0.0005);\nrender 1ms;",
    );
    let parameters = Parameters {
        attack: 0.0005,
        decay: 0.0005,
        sustain: 0.5,
        release: 0.0005,
    };
    let mut adsr = Adsr::new();
    let expected: Vec<f32> = (1..=8_u64)
        .map(|frame| {
            adsr.next_sample_with_trigger(
                frame <= 3 || frame >= 6,
                frame == 3 || frame == 5,
                parameters,
                8_000,
            )
            .unwrap()
        })
        .collect();
    assert_both(&program, &expected);
}

#[test]
fn spec_4_11_pm_sine_with_trigger_matches_independent_phase_recurrence() {
    let program = compile(
        "use \"stdlib/oscillators.ln\" as oscillators;\nlet frame = feedback(previous: U64, u64(0)) { previous + u64(1) };\nlet trigger_word = select_u64(frame == u64(3), u64(1), select_u64(frame == u64(5), u64(1), u64(0)));\nlet out = oscillators.pm_sine_with_trigger(trigger_word == u64(1), 2000.0, 1.5, 0.25);\nrender 1ms;",
    );
    let mut pm = PmSine::new();
    let expected: Vec<f32> = (1..=8_u64)
        .map(|frame| {
            pm.next_sample_with_trigger(frame == 3 || frame == 5, 2_000.0, 1.5, 0.25, 8_000)
                .unwrap()
        })
        .collect();
    assert_both(&program, &expected);
}

#[test]
fn spec_4_11_free_running_pm_and_adsr_equal_false_trigger_variants() {
    let pm = compile(
        "use \"stdlib/oscillators.ln\" as oscillators;\nlet ordinary = oscillators.pm_sine(2000.0, 1.5, 0.25);\nlet wrapped = oscillators.pm_sine_with_trigger(false, 2000.0, 1.5, 0.25);\nlet out = ordinary - wrapped;\nrender 1ms;",
    );
    assert_both(&pm, &[0.0; 8]);

    let adsr = compile(
        "use \"stdlib/envelopes.ln\" as envelopes;\nlet frame = feedback(previous: U64, u64(0)) { previous + u64(1) };\nlet gate = frame <= u64(3);\nlet ordinary = envelopes.adsr(gate, 0.0005, 0.0005, 0.5, 0.0005);\nlet wrapped = envelopes.adsr_with_trigger(gate, false, 0.0005, 0.0005, 0.5, 0.0005);\nlet out = ordinary - wrapped;\nrender 1ms;",
    );
    assert_both(&adsr, &[0.0; 8]);
}

const INTEGRATED: &str = "use \"stdlib/events.ln\" as events;\nuse \"stdlib/notes.ln\" as notes;\nuse \"stdlib/envelopes.ln\" as envelopes;\nuse \"stdlib/oscillators.ln\" as oscillators;\nlet pending = scheduler<notes.NoteEvent, 1>();\nlet occurrence = notes.NoteOn { note_id: notes.NoteId { value: u64(1) }, frequency_hz: 2000.0, velocity: 0.8 };\nlet repeated = events.repeat(pending, u64(0), u64(2), occurrence);\nlet state = notes.latch_mono(repeated, notes.mono_idle(2000.0));\nlet envelope = envelopes.adsr_with_trigger(state.gate, state.trigger, 0.0005, 0.0005, 0.5, 0.0005);\nlet out = oscillators.pm_sine_with_trigger(state.trigger, state.frequency_hz, envelope, 0.25);\nrender 1ms;";

fn integrated_expected() -> Vec<f32> {
    let parameters = Parameters {
        attack: 0.0005,
        decay: 0.0005,
        sustain: 0.5,
        release: 0.0005,
    };
    let mut adsr = Adsr::new();
    let mut pm = PmSine::new();
    (1..=8_u64)
        .map(|frame| {
            let trigger = frame % 2 == 1;
            let envelope = adsr
                .next_sample_with_trigger(true, trigger, parameters, 8_000)
                .unwrap();
            pm.next_sample_with_trigger(trigger, 2_000.0, envelope, 0.25, 8_000)
                .unwrap()
        })
        .collect()
}

#[test]
fn spec_4_11_integrated_stdlib_preserves_partitions_optimizers_reset_and_stripping() {
    let expected = integrated_expected();
    for optimization in [
        linen::OptimizationLevel::None,
        linen::OptimizationLevel::Baseline,
    ] {
        for block_size in [1, 3, 64, 127, 128, 256] {
            let program = common::compile_with_stdlib_config(
                "input.ln",
                INTEGRATED,
                linen::CompileConfig {
                    optimization,
                    ..linen::CompileConfig::default()
                },
                RenderConfig {
                    sample_rate: 8_000,
                    block_size,
                    ..RenderConfig::default()
                },
            )
            .result
            .expect("integrated stdlib source must compile");
            common::assert_bitwise(&common::vm_values(&program), &expected);
            common::assert_bitwise(&safe_values(&program), &expected);
            common::assert_reset_repeats(&program, &expected);
            let mut stripped = program.clone();
            stripped.bytecode.strip_debug_info();
            common::assert_bitwise(&common::vm_values(&stripped), &expected);
        }
    }
}

#[test]
fn spec_4_11_integrated_event_memory_has_exact_and_over_limit_outcomes() {
    let program = compile_events(INTEGRATED);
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

#[test]
fn spec_4_11_invalid_note_on_has_exact_stdlib_origin_and_sample() {
    let source = "use \"stdlib/notes.ln\" as notes;\nevent input note_input: Events<notes.NoteEvent, 1>;\nlet state = notes.latch_mono(note_input, notes.mono_idle(notes.A4));\nlet out = select32(state.gate, 1.0, 0.0);\nrender 0.125ms;";
    let program = compile_events(source);
    let mut input = OfflineEventInput::with_capacity(1);
    push_input(&mut input, 0, note_on(1, f32::NAN, 0.8));
    let diagnostic = event_diagnostic(&program, &mut input);
    assert_eq!(diagnostic.code(), linen::ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(0));
    assert_eq!(diagnostic.primary().span().source().index(), 1);
    common::assert_primary(
        include_str!("../stdlib/notes.ln"),
        &diagnostic,
        "ensure_finite32(frequency_hz)",
    );
}

#[test]
fn spec_4_11_unknown_parameter_and_zero_repeat_period_have_exact_origins() {
    let automation = compile_events(
        "use \"stdlib/automation.ln\" as automation;\nevent input parameters: Events<automation.ParameterEvent, 1>;\nlet cutoff = automation.ParameterId { value: u64(1) };\nlet initial: Seq<automation.ParameterState, 1> = [automation.parameter(cutoff, 1000.0)];\nlet bank = automation.parameter_bank(initial);\nlet updated = automation.apply(bank, initial, parameters);\nlet out = narrow(automation.value(bank, initial, cutoff));\nrender 0.125ms;",
    );
    let mut input = OfflineEventInput::with_capacity(1);
    push_input(&mut input, 0, parameter_set(99, 2.0));
    let diagnostic = event_diagnostic(&automation, &mut input);
    assert_eq!(diagnostic.code(), linen::ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(0));
    assert_eq!(diagnostic.primary().span().source().index(), 1);
    common::assert_primary(
        include_str!("../stdlib/automation.ln"),
        &diagnostic,
        "ensure(found.matches == u64(1))",
    );

    let repeat = compile_events(
        "use \"stdlib/events.ln\" as events;\nlet pending = scheduler<Sig, 1>();\nlet repeated = events.repeat(pending, u64(0), u64(0), 1.0);\nlet out: Sig = fold_events(repeated, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.125ms;",
    );
    let diagnostic = event_diagnostic(&repeat, &mut OfflineEventInput::default());
    assert_eq!(diagnostic.code(), linen::ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(0));
    assert_eq!(diagnostic.primary().span().source().index(), 1);
    common::assert_primary(
        include_str!("../stdlib/events.ln"),
        &diagnostic,
        "ensure(period > u64(0))",
    );
}

#[test]
fn spec_4_11_inline_function_result_escape_is_rejected_with_exact_span() {
    let source =
        "let escape = (mapper: (Sig) => Sig): (Sig) => Sig => mapper;\nlet out = 0.0;\nrender 1ms;";
    let diagnostic = common::check_with_stdlib(source)
        .result
        .expect_err("inline function result must be rejected")
        .as_diagnostic()
        .unwrap()
        .clone();
    assert_eq!(diagnostic.code(), linen::ErrorCode::InvalidEventUsage);
    let start = source.rfind("(Sig) => Sig").unwrap();
    assert_eq!(
        (
            diagnostic.primary().span().start(),
            diagnostic.primary().span().end()
        ),
        (start, start + "(Sig) => Sig".len())
    );
}

#[test]
fn spec_4_11_materialized_map_preserves_source_identity_and_allocates_derived_ids() {
    let program = compile_events(
        "use \"stdlib/events.ln\" as events;\nevent stream source: Events<Sig, 2>;\nevent output mapped: Events<Sig, 2>;\nlet first = emit(source, 0.25);\nlet second = emit(source, 0.5);\nlet transformed = events.map(source, mapped, (value) => value * 2);\nlet out: Sig = fold_events(transformed, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.125ms;",
    );
    let mut engine = program
        .create_engine_with_event_config(
            EngineConfig {
                sample_rate: 8_000,
                block_size: 1,
                ..EngineConfig::default()
            },
            &EventConfig {
                trace_capacity: Some(8),
                ..EventConfig::default()
            },
        )
        .unwrap();
    engine
        .render_with_events_into(&mut OfflineEventInput::default(), &mut [0.0])
        .unwrap();
    let records = engine.event_trace().unwrap().records();
    assert_eq!(records.len(), 4);
    for (record, (queue, id, sequence)) in records.iter().zip([
        (QueueId::new(0), 0, 0),
        (QueueId::new(0), 1, 1),
        (QueueId::new(1), 2, 0),
        (QueueId::new(1), 3, 1),
    ]) {
        assert_eq!(record.queue, queue);
        assert_eq!(record.id, id);
        assert_eq!(record.sequence, sequence);
        assert_eq!(record.at, 0);
    }
}
