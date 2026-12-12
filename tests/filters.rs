mod common;
#[path = "../test-support/reference/mod.rs"]
mod reference;

use common::{assert_close, builtin, lift, number, typed_program};
use linen::dsp::{BiquadLowpass, OnePoleLowpass};
use linen::sema::{
    BuiltinId, ResourceModel, RuntimeCapability, Statefulness, Type, builtin_by_name,
};
use linen::{ErrorCode, RenderConfig, compile};
use reference::ReferenceInterpreter;

fn typed_filter(
    id: BuiltinId,
    cutoff: f64,
    q: Option<f64>,
    frames: u64,
) -> linen::sema::TypedProgram {
    let mut arguments = vec![lift(number(1.0)), lift(number(cutoff))];
    if let Some(q) = q {
        arguments.push(lift(number(q)));
    }
    typed_program(builtin(id, arguments, Type::Sig), frames)
}

#[test]
fn spec_5_13_filter_descriptors_and_builtin_shadowing_are_explicit() {
    let one_pole = builtin_by_name("one_pole_lowpass").unwrap();
    assert_eq!(one_pole.id, BuiltinId::ONE_POLE_LOWPASS);
    assert_eq!(one_pole.signature.parameters, [Type::Sig, Type::Sig]);
    assert_eq!(one_pole.signature.result, Type::Sig);
    assert_eq!(one_pole.statefulness, Statefulness::Stateful);
    assert_eq!(one_pole.capability, RuntimeCapability::CoreAudio);
    assert_eq!(
        one_pole.resources,
        ResourceModel {
            scalar_registers: 0,
            audio_registers: 1,
            wide_registers: 0,
            word_registers: 0,
            predicate_registers: 0,
            state_slots: 1,
            state_bytes: size_of::<f64>(),
        }
    );

    let biquad = builtin_by_name("biquad_lowpass").unwrap();
    assert_eq!(biquad.id, BuiltinId::BIQUAD_LOWPASS);
    assert_eq!(
        biquad.signature.parameters,
        [Type::Sig, Type::Sig, Type::Sig]
    );
    assert_eq!(
        biquad.resources,
        ResourceModel {
            scalar_registers: 0,
            audio_registers: 1,
            wide_registers: 0,
            word_registers: 0,
            predicate_registers: 0,
            state_slots: 1,
            state_bytes: 4 * size_of::<f64>(),
        }
    );

    for name in ["one_pole_lowpass", "biquad_lowpass"] {
        let shadowing =
            format!("let {name} = (x: Sig): Sig => x;\nlet out = {name}(1); render 1ms;");
        let program = compile(&shadowing, RenderConfig::default())
            .unwrap()
            .result
            .expect("a filter builtin name must resolve to the preceding user function");
        assert_eq!(common::vm_values(&program), vec![1.0; 48]);

        let value_binding = format!("let {name} = 1; let out = 0; render 1ms;");
        compile(&value_binding, RenderConfig::default())
            .unwrap()
            .result
            .expect("value bindings may share a builtin name");
    }
}

#[test]
fn adr_0017_reference_one_pole_step_matches_analytic_formula() {
    let sample_rate = 48_000;
    let cutoff = 12_000.0;
    let coefficient = 1.0 - (-2.0 * std::f64::consts::PI * cutoff / sample_rate as f64).exp();
    let program = typed_filter(BuiltinId::ONE_POLE_LOWPASS, cutoff, None, 12);
    let mut reference = ReferenceInterpreter::new(&program);

    for index in 0..12 {
        let expected = (1.0 - (1.0 - coefficient).powi(index + 1)) as f32;
        let actual = reference.next_sample(index as u64, sample_rate).unwrap();
        assert_close(actual, expected, index as usize);
    }

    reference.reset();
    let repeated = reference.next_sample(0, sample_rate).unwrap();
    assert_close(repeated, coefficient as f32, 0);
}

#[test]
fn adr_0017_production_one_pole_impulse_step_reset_and_boundaries() {
    let mut filter = OnePoleLowpass::new();
    let coefficient = 1.0 - (-2.0 * std::f64::consts::PI * 12_000.0 / 48_000.0).exp();
    for index in 0..8 {
        let input = if index == 0 { 1.0 } else { 0.0 };
        let expected = (coefficient * (1.0 - coefficient).powi(index)) as f32;
        let actual = filter.next_sample(input, 12_000.0, 48_000).unwrap();
        assert_close(actual, expected, index as usize);
    }

    filter.reset();
    assert_eq!(filter.history(), 0.0);
    assert_eq!(filter.next_sample(1.0, 0.0, 48_000).unwrap(), 0.0);
    assert_eq!(filter.next_sample(1.0, -1.0, 48_000).unwrap(), 0.0);
    assert_eq!(filter.next_sample(0.25, 24_000.0, 48_000).unwrap(), 0.25);
    assert_eq!(filter.next_sample(0.5, 30_000.0, 48_000).unwrap(), 0.5);
    assert_eq!(filter.history(), 0.0);
}

#[test]
fn adr_0017_one_pole_rejects_nonfinite_values_before_state_commit() {
    let mut filter = OnePoleLowpass::new();
    filter.next_sample(0.5, 12_000.0, 48_000).unwrap();
    let before = filter.history();
    for (input, cutoff) in [(f32::NAN, 12_000.0), (0.5, f32::INFINITY)] {
        assert!(filter.next_sample(input, cutoff, 48_000).is_err());
        assert_eq!(filter.history(), before);
    }
}

fn reference_biquad_response(cutoff: f64, q: f64, input: &[f32]) -> Vec<f32> {
    let w0 = 2.0 * std::f64::consts::PI * cutoff / 48_000.0;
    let alpha = w0.sin() / (2.0 * q);
    let cosine = w0.cos();
    let a0 = 1.0 + alpha;
    let b0 = (1.0 - cosine) / 2.0 / a0;
    let b1 = (1.0 - cosine) / a0;
    let a1 = -2.0 * cosine / a0;
    let a2 = (1.0 - alpha) / a0;
    let mut history = [0.0_f64; 4];
    let mut output = Vec::with_capacity(input.len());

    for &input in input {
        let input = f64::from(input);
        let [x1, x2, y1, y2] = history;
        let sample = b0 * input + b1 * x1 + b0 * x2 - a1 * y1 - a2 * y2;
        output.push(sample as f32);
        history = [input, x1, sample, y1];
    }
    output
}

fn reference_biquad_step(cutoff: f64, q: f64, count: usize) -> Vec<f32> {
    reference_biquad_response(cutoff, q, &vec![1.0; count])
}

#[test]
fn adr_0017_reference_biquad_matches_independent_recurrence_and_reset() {
    let expected = reference_biquad_step(6_000.0, std::f64::consts::FRAC_1_SQRT_2, 16);
    let program = typed_filter(
        BuiltinId::BIQUAD_LOWPASS,
        6_000.0,
        Some(std::f64::consts::FRAC_1_SQRT_2),
        16,
    );
    let mut reference = ReferenceInterpreter::new(&program);
    for (index, expected) in expected.iter().enumerate() {
        let actual = reference.next_sample(index as u64, 48_000).unwrap();
        assert_close(actual, *expected, index);
    }

    reference.reset();
    assert_close(reference.next_sample(0, 48_000).unwrap(), expected[0], 0);
}

#[test]
fn adr_0017_production_biquad_impulse_q_clamp_reset_and_boundaries() {
    let impulse = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let expected = reference_biquad_response(6_000.0, std::f64::consts::FRAC_1_SQRT_2, &impulse);
    let mut filter = BiquadLowpass::new();
    for (index, (input, expected)) in impulse.into_iter().zip(expected).enumerate() {
        let actual = filter
            .next_sample(input, 6_000.0, std::f32::consts::FRAC_1_SQRT_2, 48_000)
            .unwrap();
        assert_close(actual, expected, index);
    }

    filter.reset();
    let clamped = reference_biquad_response(6_000.0, f32::EPSILON as f64, &[1.0]);
    assert_close(
        filter.next_sample(1.0, 6_000.0, 0.0, 48_000).unwrap(),
        clamped[0],
        0,
    );
    filter.reset();
    assert_eq!(filter.history(), [0.0; 4]);
    assert_eq!(filter.next_sample(1.0, 0.0, 1.0, 48_000).unwrap(), 0.0);
    assert_eq!(filter.next_sample(0.5, 24_000.0, 1.0, 48_000).unwrap(), 0.5);
    assert_eq!(filter.history(), [0.0; 4]);
}

#[test]
fn adr_0017_biquad_rejects_nonfinite_values_before_state_commit() {
    let mut filter = BiquadLowpass::new();
    filter.next_sample(0.5, 6_000.0, 1.0, 48_000).unwrap();
    let before = filter.history();
    for (input, cutoff, q) in [
        (f32::NAN, 6_000.0, 1.0),
        (0.5, f32::NEG_INFINITY, 1.0),
        (0.5, 6_000.0, f32::NAN),
    ] {
        assert!(filter.next_sample(input, cutoff, q, 48_000).is_err());
        assert_eq!(filter.history(), before);
    }
}

#[test]
fn adr_0017_stage6_filter_lowering_retains_full_call_origins_and_resources() {
    let source = "let filtered = one_pole_lowpass(sine(440), 1000);\nlet out = biquad_lowpass(filtered, 1200, 0.5); render 1ms;";
    let outcome = compile(source, RenderConfig::default()).unwrap();
    let program = outcome.result.expect("stage 6 filters must lower");
    let calls: Vec<_> = program
        .ir
        .nodes
        .iter()
        .filter(|node| {
            matches!(
                node.op,
                linen::ir::NodeOp::OnePoleLowpass { .. } | linen::ir::NodeOp::BiquadLowpass { .. }
            )
        })
        .collect();
    assert_eq!(calls.len(), 2);
    for (node, call) in calls.into_iter().zip([
        "one_pole_lowpass(sine(440), 1000)",
        "biquad_lowpass(filtered, 1200, 0.5)",
    ]) {
        let start = source.find(call).unwrap();
        assert_eq!(
            (node.origin.primary.start(), node.origin.primary.end()),
            (start, start + call.len())
        );
    }
}

#[test]
fn adr_0017_filter_runtime_errors_use_full_call_frame_and_call_origin() {
    for (source, call) in [
        (
            "let apply = (input: Sig): Sig => one_pole_lowpass(input, 1000); let out = apply(1 / (sine(480) + 1)); render 2ms;",
            "one_pole_lowpass(input, 1000)",
        ),
        (
            "let apply = (input: Sig): Sig => biquad_lowpass(input, 1000, 0.75); let out = apply(1 / (sine(480) + 1)); render 2ms;",
            "biquad_lowpass(input, 1000, 0.75)",
        ),
    ] {
        let program = compile(source, RenderConfig::default())
            .unwrap()
            .result
            .expect("a runtime filter error is valid at compile time");
        let error = linen::render(&program, &mut Vec::new()).unwrap_err();
        let linen::render::RenderError::Diagnostic(diagnostic) = error else {
            panic!("filter transition error must be localized");
        };
        assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
        assert_eq!(diagnostic.sample_index(), Some(75));

        let call_start = source.find(call).unwrap();
        assert_eq!(
            (
                diagnostic.primary().span().start(),
                diagnostic.primary().span().end(),
            ),
            (call_start, call_start + call.len())
        );
        let outer = "apply(1 / (sine(480) + 1))";
        let outer_start = source.find(outer).unwrap();
        assert_eq!(diagnostic.secondary().len(), 1);
        assert_eq!(
            (
                diagnostic.secondary()[0].span().start(),
                diagnostic.secondary()[0].span().end(),
            ),
            (outer_start, outer_start + outer.len())
        );
    }
}

fn direct_dft_magnitude(samples: &[f32], bin: usize) -> f64 {
    let mut real = 0.0;
    let mut imaginary = 0.0;
    for (index, sample) in samples.iter().enumerate() {
        let angle = -2.0 * std::f64::consts::PI * bin as f64 * index as f64 / samples.len() as f64;
        real += f64::from(*sample) * angle.cos();
        imaginary += f64::from(*sample) * angle.sin();
    }
    real.hypot(imaginary)
}

#[test]
fn adr_0017_filter_impulse_spectra_match_independent_reference() {
    for id in [BuiltinId::ONE_POLE_LOWPASS, BuiltinId::BIQUAD_LOWPASS] {
        let mut impulse = vec![0.0_f32; 64];
        impulse[0] = 1.0;
        let expected: Vec<f32> = if id == BuiltinId::ONE_POLE_LOWPASS {
            let coefficient = 1.0 - (-2.0 * std::f64::consts::PI * 6_000.0 / 48_000.0).exp();
            (0..64)
                .map(|index| (coefficient * (1.0 - coefficient).powi(index)) as f32)
                .collect()
        } else {
            reference_biquad_response(6_000.0, 0.75, &impulse)
        };
        let actual: Vec<f32> = if id == BuiltinId::ONE_POLE_LOWPASS {
            let mut filter = OnePoleLowpass::new();
            impulse
                .into_iter()
                .map(|input| filter.next_sample(input, 6_000.0, 48_000).unwrap())
                .collect()
        } else {
            let mut filter = BiquadLowpass::new();
            impulse
                .into_iter()
                .map(|input| filter.next_sample(input, 6_000.0, 0.75, 48_000).unwrap())
                .collect()
        };

        for (index, (actual, expected)) in actual.iter().zip(&expected).enumerate() {
            assert_close(*actual, *expected, index);
        }
        for bin in [0, 4, 8, 16] {
            let actual = direct_dft_magnitude(&actual, bin);
            let expected = direct_dft_magnitude(&expected, bin);
            let tolerance = 2e-5 + 2e-5 * expected.abs();
            assert!(
                (actual - expected).abs() <= tolerance,
                "bin {bin}: actual {actual}, expected {expected}"
            );
        }
    }
}
