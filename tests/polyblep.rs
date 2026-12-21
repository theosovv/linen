mod common;
#[path = "../test-support/reference/mod.rs"]
mod reference;

use common::{assert_close, compile_program};
use linen::bytecode::{BytecodeVerifyError, Instruction, StateId, verify as verify_bytecode};
use linen::ir::{IrVerifyError, NodeOp, ValueType, verify as verify_ir};
use linen::{Diagnostic, ErrorCode, ModuleCheckOutcome, ModuleError, RenderConfig, render};
use reference::native::{Oscillator, OscillatorKind, SawPolyblep, SquarePolyblep};

const ALIAS_BINS: [usize; 12] = [
    48, 96, 144, 857, 905, 953, 1049, 1097, 1145, 1858, 1906, 1954,
];
const POLYBLEP: [OscillatorKind; 2] = [OscillatorKind::SawPolyblep, OscillatorKind::SquarePolyblep];

fn name(kind: OscillatorKind) -> &'static str {
    match kind {
        OscillatorKind::SawPolyblep => "saw_polyblep",
        OscillatorKind::SquarePolyblep => "square_polyblep",
        _ => panic!("expected a PolyBLEP oscillator"),
    }
}

fn saw_dt_03_vector() -> [f32; 10] {
    [
        0.0,
        -0.4,
        0.2,
        16.0 / 45.0,
        -22.0 / 45.0,
        0.0,
        22.0 / 45.0,
        -16.0 / 45.0,
        -0.2,
        0.4,
    ]
}

fn square_dt_03_vector() -> [f32; 10] {
    [
        0.0,
        8.0 / 9.0,
        -5.0 / 9.0,
        -5.0 / 9.0,
        8.0 / 9.0,
        0.0,
        -8.0 / 9.0,
        5.0 / 9.0,
        5.0 / 9.0,
        -8.0 / 9.0,
    ]
}

fn dt_03_vector(kind: OscillatorKind) -> [f32; 10] {
    match kind {
        OscillatorKind::SawPolyblep => saw_dt_03_vector(),
        OscillatorKind::SquarePolyblep => square_dt_03_vector(),
        _ => panic!("expected a PolyBLEP oscillator"),
    }
}

fn assert_reference_vector(
    kind: OscillatorKind,
    frequency: f64,
    sample_rate: u32,
    expected: &[f32],
) {
    let mut reference = Oscillator::new(kind);
    for (index, expected) in expected.iter().enumerate() {
        let actual = reference.next_sample(frequency, sample_rate).unwrap();
        assert_close(actual, *expected, index);
    }
}

fn source_for(kind: OscillatorKind, frequency: &str, seconds: &str) -> String {
    format!(
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.{}({frequency}); render {seconds};",
        name(kind)
    )
}

fn compile_at_sample_rate(
    source: &str,
    sample_rate: u32,
    block_size: usize,
) -> linen::CompiledProgram {
    common::compile_with_stdlib(
        source,
        RenderConfig {
            sample_rate,
            block_size,
            ..RenderConfig::default()
        },
    )
    .result
    .expect("the PolyBLEP source must compile")
}

fn check(source: &str) -> ModuleCheckOutcome {
    common::check_with_stdlib(source)
}

fn source_diagnostic(source: &str) -> Diagnostic {
    match check(source).result {
        Err(ModuleError::Diagnostic(diagnostic)) => diagnostic,
        other => panic!("expected a source diagnostic, got {other:?}"),
    }
}

fn alias_energy(samples: &[f32]) -> f64 {
    let frame_count = samples.len() as f64;
    let mut energy = 0.0;
    for bin in ALIAS_BINS {
        let mut real = 0.0;
        let mut imaginary = 0.0;
        for (index, sample) in samples.iter().enumerate() {
            let angle = -std::f64::consts::TAU * bin as f64 * index as f64 / frame_count;
            let (sin, cos) = angle.sin_cos();
            let sample = f64::from(*sample);
            real += sample * cos;
            imaginary += sample * sin;
        }
        energy += (real * real + imaginary * imaginary) / (frame_count * frame_count);
    }
    energy
}

#[test]
fn spec_7g6_polyblep_typing_and_user_shadowing_use_source_functions() {
    let wrong_arity = "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.saw_polyblep(); render 1ms;";
    let diagnostic = source_diagnostic(wrong_arity);
    assert_eq!(diagnostic.code(), ErrorCode::InvalidArity);
    common::assert_primary(wrong_arity, &diagnostic, "oscillators.saw_polyblep");

    let wrong_type = "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.square_polyblep(stereo(1, 1)); render 1ms;";
    let diagnostic = source_diagnostic(wrong_type);
    assert_eq!(diagnostic.code(), ErrorCode::TypeMismatch);
    common::assert_primary(wrong_type, &diagnostic, "stereo(1, 1)");

    let value_binding = "use \"stdlib/oscillators.ln\" as oscillators; let saw_polyblep = 480; let out = oscillators.sine(saw_polyblep); render 1ms;";
    check(value_binding).result.unwrap();

    let shadowing = include_str!("../fixtures/valid/stage-07c-polyblep-builtin-shadowing.ln");
    check(shadowing)
        .result
        .expect("a historical DSP name is an ordinary user function");
}

#[test]
fn adr_0016_reference_matches_fixed_saw_and_square_vectors() {
    assert_reference_vector(
        OscillatorKind::SawPolyblep,
        3_000.0,
        10_000,
        &saw_dt_03_vector(),
    );
    assert_reference_vector(
        OscillatorKind::SquarePolyblep,
        3_000.0,
        10_000,
        &square_dt_03_vector(),
    );
}

#[test]
fn adr_0016_reference_covers_strict_boundaries_and_frequency_branches() {
    for (kind, expected) in [
        (
            OscillatorKind::SawPolyblep,
            [0.0, -0.5, 0.0, 0.5, 0.0, -0.5, 0.0, 0.5],
        ),
        (
            OscillatorKind::SquarePolyblep,
            [0.0, 1.0, 0.0, -1.0, 0.0, 1.0, 0.0, -1.0],
        ),
    ] {
        assert_reference_vector(kind, 2_000.0, 8_000, &expected);
    }

    for (kind, initial) in [
        (OscillatorKind::SawPolyblep, -1.0),
        (OscillatorKind::SquarePolyblep, 1.0),
    ] {
        assert_reference_vector(kind, 0.0, 8_000, &[initial; 8]);
        assert_reference_vector(kind, 4_000.0, 8_000, &[0.0; 8]);
    }

    assert_reference_vector(
        OscillatorKind::SawPolyblep,
        -3_000.0,
        10_000,
        &[
            0.0,
            0.4,
            -0.2,
            -16.0 / 45.0,
            22.0 / 45.0,
            0.0,
            -22.0 / 45.0,
            16.0 / 45.0,
        ],
    );
    assert_reference_vector(
        OscillatorKind::SquarePolyblep,
        -3_000.0,
        10_000,
        &[
            0.0,
            -8.0 / 9.0,
            5.0 / 9.0,
            5.0 / 9.0,
            -8.0 / 9.0,
            0.0,
            8.0 / 9.0,
            -5.0 / 9.0,
        ],
    );

    for (polyblep, naive) in [
        (OscillatorKind::SawPolyblep, OscillatorKind::Saw),
        (OscillatorKind::SquarePolyblep, OscillatorKind::Square),
    ] {
        let mut polyblep_reference = Oscillator::new(polyblep);
        let mut naive_reference = Oscillator::new(naive);
        for index in 0..48 {
            let actual = polyblep_reference.next_sample(25_000.0, 48_000).unwrap();
            let expected = naive_reference.next_sample(25_000.0, 48_000).unwrap();
            assert_close(actual, expected, index);
        }
    }
}

#[test]
fn adr_0016_square_shifted_phase_rounding_uses_unwrapped_right_branch() {
    let phase = f64::from_bits(0.5_f64.to_bits() - 1);
    let sample_rate = 1_000_000;
    let frequency = phase * f64::from(sample_rate);
    assert!(phase < 0.5);
    assert_eq!(phase + 0.5, 1.0);
    assert_eq!(frequency / f64::from(sample_rate), phase);

    let mut square = SquarePolyblep::new();
    assert_eq!(square.next_sample(frequency, sample_rate).unwrap(), 0.0);
    assert_eq!(square.phase(), phase);
    assert_eq!(square.next_sample(frequency, sample_rate).unwrap(), 0.0);
}

#[test]
fn adr_0016_production_matches_fixed_vectors_at_required_block_sizes() {
    for kind in POLYBLEP {
        let source = source_for(kind, "3000", "1ms");
        let expected = dt_03_vector(kind);
        for block_size in [1, 3, 64, 128, 256] {
            let program = compile_at_sample_rate(&source, 10_000, block_size);
            let actual = common::vm_values(&program);
            assert_eq!(actual.len(), expected.len());
            for (index, (actual, expected)) in actual.iter().zip(&expected).enumerate() {
                assert_close(*actual, *expected, index);
            }
            common::assert_reset_repeats(&program, &actual);
        }
    }
}

#[test]
fn adr_0016_production_frequency_edges_match_independent_reference() {
    for kind in POLYBLEP {
        for frequency in [0.0, -3_000.0, 4_000.0, 9_000.0] {
            let source = source_for(kind, &frequency.to_string(), "1ms");
            let program = compile_at_sample_rate(&source, 8_000, 3);
            let actual = common::vm_values(&program);
            let mut reference = Oscillator::new(kind);
            for (index, actual) in actual.into_iter().enumerate() {
                let expected = reference.next_sample(frequency, 8_000).unwrap();
                assert_close(actual, expected, index);
            }
        }
    }
}

#[test]
fn adr_0016_nonfinite_frequency_preserves_phase_and_reset_restores_state() {
    let mut saw = SawPolyblep::new();
    let mut square = SquarePolyblep::new();
    assert!(saw.next_sample(f64::NAN, 48_000).is_err());
    assert!(square.next_sample(f64::INFINITY, 48_000).is_err());
    assert_eq!(saw.phase(), 0.0);
    assert_eq!(square.phase(), 0.0);

    saw.next_sample(1_000.0, 8_000).unwrap();
    square.next_sample(-1_000.0, 8_000).unwrap();
    let saw_phase = saw.phase();
    let square_phase = square.phase();
    assert_ne!(saw_phase, 0.0);
    assert_ne!(square_phase, 0.0);
    assert!(saw.next_sample(f64::NEG_INFINITY, 8_000).is_err());
    assert!(square.next_sample(f64::NAN, 8_000).is_err());
    assert_eq!(saw.phase(), saw_phase);
    assert_eq!(square.phase(), square_phase);

    for _ in 0..100_000 {
        saw.next_sample(1_000.0, 8_000).unwrap();
        square.next_sample(-1_000.0, 8_000).unwrap();
    }
    for phase in [saw.phase(), square.phase()] {
        assert!(phase.is_finite() && (0.0..1.0).contains(&phase));
    }
    saw.reset();
    square.reset();
    assert_eq!(saw.phase(), 0.0);
    assert_eq!(square.phase(), 0.0);
}

#[test]
fn adr_0016_runtime_frequency_diagnostic_keeps_code_span_and_frame() {
    let source = include_str!("../fixtures/invalid/stage-05d-polyblep-frequency.ln");
    let program = compile_program(source, 3);
    let error = render(&program, &mut Vec::new()).unwrap_err();
    let linen::RenderError::Diagnostic(diagnostic) = error else {
        panic!("frequency failure must be a source diagnostic")
    };
    assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(0));
    let module = include_str!("../stdlib/oscillators.ln");
    let function = module.find("export let saw_polyblep").unwrap();
    let start = function + module[function..].find("phase(freq)").unwrap() + "phase(".len();
    let primary = diagnostic.primary().span();
    assert_eq!(primary.source().index(), 1);
    assert_eq!((primary.start(), primary.end()), (start, start + 4));
    let call = "oscillators.saw_polyblep(zero / zero)";
    let call_start = source.find(call).unwrap();
    let secondary = diagnostic.secondary()[0].span();
    assert_eq!(secondary.source().index(), 0);
    assert_eq!(
        (secondary.start(), secondary.end()),
        (call_start, call_start + call.len())
    );
}

#[test]
fn adr_0016_general_phase_verifier_rejects_result_and_state_corruption() {
    let outcome = common::compile_with_stdlib(
        &source_for(OscillatorKind::SawPolyblep, "3000", "1ms"),
        RenderConfig::default(),
    );
    let program = outcome.result.expect("canonical PolyBLEP must compile");
    verify_ir(&program.ir, &outcome.sources).unwrap();
    verify_bytecode(&program.bytecode).unwrap();
    assert_eq!(program.bytecode.state_count, 1);

    let phase_index = program
        .ir
        .nodes
        .iter()
        .position(|node| matches!(node.op, NodeOp::Phase(_)))
        .unwrap();
    let mut wrong_type = program.ir.clone();
    wrong_type.nodes[phase_index].result_type = ValueType::Sig;
    assert!(matches!(
        verify_ir(&wrong_type, &outcome.sources),
        Err(IrVerifyError::ResultTypeMismatch { .. })
    ));

    let mut unknown_state = program.bytecode.clone();
    let instruction = unknown_state
        .instructions
        .iter_mut()
        .position(|instruction| matches!(instruction, Instruction::Phase { .. }))
        .unwrap();
    let Instruction::Phase { state, .. } = &mut unknown_state.instructions[instruction] else {
        panic!("phase instruction expected")
    };
    *state = StateId::new(1);
    assert!(matches!(
        verify_bytecode(&unknown_state),
        Err(BytecodeVerifyError::UnknownState { instruction: found, .. }) if found == instruction
    ));
}

#[test]
fn adr_0016_function_state_origins_partitions_and_debug_stripping() {
    let source = include_str!("../fixtures/valid/stage-05d-polyblep.ln");
    let outcome = common::compile_with_stdlib(
        source,
        RenderConfig {
            block_size: 7,
            ..RenderConfig::default()
        },
    );
    let program = outcome.result.expect("PolyBLEP fixture must compile");
    assert_eq!(program.bytecode.state_count, 4);
    let phases: Vec<_> = program
        .ir
        .nodes
        .iter()
        .filter(|node| matches!(node.op, NodeOp::Phase(_)))
        .collect();
    assert_eq!(phases.len(), 4);
    let module = include_str!("../stdlib/oscillators.ln");
    for node in phases {
        assert_eq!(node.origin.primary.source().index(), 1);
        assert_eq!(
            &module[node.origin.primary.start()..node.origin.primary.end()],
            "freq"
        );
        assert_eq!(node.origin.inlined_from.len(), 2);
        let call = node.origin.inlined_from[1].call_span;
        assert!(matches!(
            &source[call.start()..call.end()],
            "voice(3000)" | "voice(1000)"
        ));
    }

    let expected = common::vm_values(&program);
    let mut shared_saw = SawPolyblep::new();
    let mut shared_square = SquarePolyblep::new();
    let mut fresh_saw = SawPolyblep::new();
    let mut fresh_square = SquarePolyblep::new();
    for (index, actual) in expected.iter().enumerate() {
        let shared = shared_saw.next_sample(3_000.0, 48_000).unwrap() * 0.75
            + shared_square.next_sample(1_500.0, 48_000).unwrap() * 0.25;
        let fresh = fresh_saw.next_sample(1_000.0, 48_000).unwrap() * 0.75
            + fresh_square.next_sample(500.0, 48_000).unwrap() * 0.25;
        assert_close(*actual, (shared + fresh) * 0.1, index);
    }
    common::assert_reset_repeats(&program, &expected);

    let mut stripped = compile_program(source, 3);
    stripped.bytecode.strip_debug_info();
    assert_eq!(common::vm_values(&stripped), expected);
}

#[test]
fn adr_0016_polyblep_reduces_fixed_alias_energy_by_at_least_20_db() {
    for (naive, polyblep) in [
        (OscillatorKind::Saw, OscillatorKind::SawPolyblep),
        (OscillatorKind::Square, OscillatorKind::SquarePolyblep),
    ] {
        let naive_source = format!(
            "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.{}(1001); render 1s;",
            match naive {
                OscillatorKind::Saw => "saw",
                OscillatorKind::Square => "square",
                _ => unreachable!(),
            }
        );
        let polyblep_source = source_for(polyblep, "1001", "1s");
        let naive_samples = common::vm_values(&compile_program(&naive_source, 256));
        let polyblep_samples = common::vm_values(&compile_program(&polyblep_source, 256));
        assert_eq!(polyblep_samples.len(), 48_000);
        let naive_energy = alias_energy(&naive_samples);
        let polyblep_energy = alias_energy(&polyblep_samples);
        assert!(naive_energy > 0.0 && polyblep_energy > 0.0);
        let reduction_db = 10.0 * (naive_energy / polyblep_energy).log10();
        assert!(
            reduction_db >= 20.0,
            "{}: alias reduction {reduction_db} dB",
            name(polyblep)
        );
    }
}

#[test]
fn adr_0016_general_phase_accepts_a_scalar_frequency_operand() {
    use linen::bytecode::{
        AudioRegister, Bytecode, Operand, OutputLayout, ScalarRegister, WideRegister,
    };
    use linen::vm::{Vm, VmConfig};

    let bytecode = Bytecode {
        instructions: vec![
            Instruction::ConstScalar {
                dst: ScalarRegister::new(0),
                value: 3_000.0,
            },
            Instruction::Phase {
                dst: WideRegister::new(0),
                freq: Operand::Scalar(ScalarRegister::new(0)),
                state: StateId::new(0),
            },
            Instruction::NarrowToAudio {
                dst: AudioRegister::new(0),
                src: WideRegister::new(0),
            },
            Instruction::SetOutput {
                src: AudioRegister::new(0),
            },
        ],
        scalar_register_count: 1,
        audio_register_count: 2,
        wide_register_count: 1,
        word_register_count: 0,
        predicate_register_count: 0,
        state_count: 1,
        stores: Vec::new(),
        sequences: Vec::new(),
        events: Vec::new(),
        event_loops: Vec::new(),
        emit_payloads: Vec::new(),
        event_memory_bytes: 0,
        output: OutputLayout::Mono(AudioRegister::new(1)),
        control_source_count: 0,
        control_origins: Vec::new(),
        debug_origins: None,
    };
    let mut vm = Vm::new(
        &bytecode,
        VmConfig {
            sample_rate: 10_000,
            block_size: 3,
            ..VmConfig::default()
        },
    )
    .unwrap();
    let mut reference = reference::native::Phasor::new();
    let mut output = [0.0; 8];
    for block in output.chunks_mut(3) {
        vm.render_into(block).unwrap();
    }
    for (index, actual) in output.into_iter().enumerate() {
        assert_close(
            actual,
            reference.next_sample(3_000.0, 10_000).unwrap(),
            index,
        );
    }
}
