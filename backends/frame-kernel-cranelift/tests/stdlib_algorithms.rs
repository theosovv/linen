mod common;

use common::Backend;
use linen::CompileConfig;
use linen::module::ModuleSourceSet;

fn compile(source: &str) -> linen::CompiledProgram {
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
    ] {
        sources.add_module(path, module).unwrap();
    }
    linen::compile_modules(
        &sources,
        CompileConfig::default(),
        common::render_config(2, 8_000),
    )
    .expect("render config")
    .result
    .expect("8C.6 primitive source must compile")
}

#[test]
fn spec_4_8_7_compiled_wide_u64_matches_explicit_ieee_vectors() {
    for (literal, value) in [
        ("0x0", 0_u64),
        ("0x20000000000001", 9_007_199_254_740_993),
        ("0xffffffffffffffff", u64::MAX),
    ] {
        let program = compile(&format!(
            "let converted = wide_u64({literal});\nlet out = narrow(converted);\nrender 0.125ms;"
        ));
        let (actual, error) = common::render(&program, Backend::Compiled, &[1, 2]);
        assert_eq!(error, None);
        common::assert_bitwise(&actual, &[value as f64 as f32]);
    }
}

#[test]
fn spec_4_11_compiled_phase_with_reset_matches_analytic_samples() {
    let program = compile(
        "let frame = feedback(previous: U64, u64(0)) { previous + u64(1) };\nlet reset = frame == u64(3);\nlet out = narrow(phase_with_reset(reset, 2000));\nrender 0.75ms;",
    );
    let (actual, error) = common::render(&program, Backend::Compiled, &[1, 2]);
    assert_eq!(error, None);
    common::assert_bitwise(&actual, &[0.0, 0.25, 0.0, 0.25, 0.5, 0.75]);
}

#[test]
fn spec_4_11_compiled_canonical_transforms_and_latch_match_analytic_sum() {
    let program = compile(
        "use \"stdlib/events.ln\" as events;\nevent stream source: Events<Sig, 2>;\nevent stream mapped: Events<Sig, 2>;\nevent stream filtered: Events<Sig, 2>;\nevent output merged: Events<Sig, 4>;\nlet first = emit(source, 0.25);\nlet second = emit(source, 0.5);\nlet mapped_events = events.map(source, mapped, (value) => value * 2);\nlet filtered_events = events.filter(source, filtered, (value) => value > 0.3);\nlet merged_events = events.merge(mapped_events, filtered_events, merged);\nlet initial: Sig = 0.0;\nlet latched = events.latch(source, initial, (state, value) => state + value);\nlet merged_sum: Sig = fold_events(merged_events, 0.0, (state, occurrence) => state + occurrence.payload);\nlet out = latched + merged_sum;\nrender 0.125ms;",
    );
    let (actual, error) = common::render(&program, Backend::Compiled, &[1]);
    assert_eq!(error, None);
    common::assert_bitwise(&actual, &[2.75]);
}

#[test]
fn spec_4_11_compiled_repeat_and_mono_latch_preserve_gate_and_trigger() {
    let program = compile(
        "use \"stdlib/events.ln\" as events;\nuse \"stdlib/notes.ln\" as notes;\nlet pending = scheduler<notes.NoteEvent, 1>();\nlet occurrence = notes.NoteOn { note_id: notes.NoteId { value: u64(1) }, frequency_hz: 440.0, velocity: 0.8 };\nlet repeated = events.repeat(pending, u64(0), u64(2), occurrence);\nlet state = notes.latch_mono(repeated, notes.mono_idle(notes.A4));\nlet out = state.frequency_hz + select32(state.gate, 1000.0, 0.0) + select32(state.trigger, 10000.0, 0.0);\nrender 0.75ms;",
    );
    let (actual, error) = common::render(&program, Backend::Compiled, &[1, 2]);
    assert_eq!(error, None);
    common::assert_bitwise(
        &actual,
        &[11_440.0, 1_440.0, 11_440.0, 1_440.0, 11_440.0, 1_440.0],
    );
}

#[test]
fn spec_4_11_compiled_repeat_drives_position_based_automation() {
    let program = compile(
        "use \"stdlib/events.ln\" as events;\nuse \"stdlib/automation.ln\" as automation;\nlet cutoff = automation.ParameterId { value: u64(1) };\nlet occurrence = automation.LinearTo { parameter: cutoff, target: 3000.0, duration: u64(2) };\nlet pending = scheduler<automation.ParameterEvent, 1>();\nlet repeated = events.repeat(pending, u64(0), u64(2), occurrence);\nlet initial: Seq<automation.ParameterState, 1> = [automation.parameter(cutoff, 1000.0)];\nlet bank = automation.parameter_bank(initial);\nlet updated = automation.apply(bank, initial, repeated);\nlet out = narrow(automation.value(bank, initial, cutoff));\nrender 0.75ms;",
    );
    let (actual, error) = common::render(&program, Backend::Compiled, &[2, 1]);
    assert_eq!(error, None);
    common::assert_bitwise(
        &actual,
        &[1_000.0, 2_000.0, 3_000.0, 3_000.0, 3_000.0, 3_000.0],
    );
}

#[test]
fn spec_4_11_compiled_pm_trigger_matches_direct_analytic_recurrence() {
    let program = compile(
        "use \"stdlib/oscillators.ln\" as oscillators;\nlet frame = feedback(previous: U64, u64(0)) { previous + u64(1) };\nlet out = oscillators.pm_sine_with_trigger(frame == u64(3), 2000.0, 1.5, 0.25);\nrender 0.75ms;",
    );
    let (actual, error) = common::render(&program, Backend::Compiled, &[1, 2]);
    assert_eq!(error, None);
    let mut phase = 0.0_f64;
    let expected: Vec<f32> = (1..=6_u64)
        .map(|frame| {
            let current = if frame == 3 { 0.0 } else { phase };
            let output = (std::f64::consts::TAU * current + 1.5_f64 * 0.25_f64).sin() as f32;
            phase = (current + 0.25).rem_euclid(1.0);
            output
        })
        .collect();
    common::assert_bitwise(&actual, &expected);
}
