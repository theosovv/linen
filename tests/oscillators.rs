mod common;
#[path = "../test-support/reference/generator.rs"]
mod generator;
#[path = "../test-support/reference/mod.rs"]
mod reference;

use std::collections::BTreeSet;

use common::{assert_close, compile_program, vm_values};
use linen::bytecode::{Instruction, OutputLayout, codegen, verify as verify_bytecode};
use linen::ir::{Graph, Node, NodeId, NodeOp, NodeOrigin, ValueType, verify as verify_ir};
use linen::sema::{BUILTINS, BuiltinId, Statefulness, Type, builtin_by_name, builtin_descriptor};
use linen::{ErrorCode, RenderConfig, SourceMap, SourceSpan, check, create_vm, render};
use reference::native::{Oscillator, OscillatorKind};

const NAIVE: [OscillatorKind; 4] = [
    OscillatorKind::Phasor,
    OscillatorKind::Saw,
    OscillatorKind::Square,
    OscillatorKind::Triangle,
];

fn name(kind: OscillatorKind) -> &'static str {
    match kind {
        OscillatorKind::Sine => "sine",
        OscillatorKind::Phasor => "phasor",
        OscillatorKind::Saw => "saw",
        OscillatorKind::Square => "square",
        OscillatorKind::Triangle => "triangle",
        OscillatorKind::SawPolyblep => "saw_polyblep",
        OscillatorKind::SquarePolyblep => "square_polyblep",
    }
}

fn analytic_waveforms(kind: OscillatorKind) -> [f32; 8] {
    match kind {
        OscillatorKind::Phasor => [0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875],
        OscillatorKind::Saw => [-1.0, -0.75, -0.5, -0.25, 0.0, 0.25, 0.5, 0.75],
        OscillatorKind::Square => [1.0, 1.0, 1.0, 1.0, -1.0, -1.0, -1.0, -1.0],
        OscillatorKind::Triangle => [-1.0, -0.5, 0.0, 0.5, 1.0, 0.5, 0.0, -0.5],
        _ => panic!("expected a naive phase oscillator"),
    }
}

fn source_for(kind: OscillatorKind, frequency: &str) -> String {
    format!(
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.{}({frequency}); render 1ms;",
        name(kind)
    )
}

#[test]
fn spec_7g6_builtin_inventory_contains_only_general_kernel_primitives() {
    assert_eq!(BUILTINS.len(), 48);
    let mut names = BTreeSet::new();
    for (index, descriptor) in BUILTINS.iter().enumerate() {
        assert_eq!(descriptor.id.index(), index);
        assert!(names.insert(descriptor.name));
        assert_eq!(descriptor.documentation_name, descriptor.name);
        assert_eq!(builtin_descriptor(descriptor.id), Some(descriptor));
        assert_eq!(
            descriptor.generic,
            matches!(
                descriptor.name,
                "seq_get"
                    | "store_from_seq"
                    | "store_get"
                    | "store_set"
                    | "at"
                    | "fold_seq"
                    | "fold_events"
                    | "each_seq"
                    | "each_events"
                    | "emit"
                    | "scheduler"
                    | "schedule"
                    | "cancel"
                    | "reschedule"
                    | "find"
                    | "clear"
                    | "events"
                    | "select_value"
            )
        );
    }
    for bounded in [
        "seq_get",
        "store_from_seq",
        "store_get",
        "store_set",
        "at",
        "fold_seq",
        "fold_events",
        "each_seq",
        "each_events",
        "emit",
        "scheduler",
        "schedule",
        "cancel",
        "reschedule",
        "find",
        "clear",
        "events",
        "select_value",
    ] {
        assert!(
            names.contains(bounded),
            "missing bounded primitive {bounded}"
        );
    }
    for removed in [
        "sine",
        "phasor",
        "saw",
        "square",
        "triangle",
        "gain",
        "mix",
        "pan",
        "noise",
        "saw_polyblep",
        "square_polyblep",
        "one_pole_lowpass",
        "biquad_lowpass",
    ] {
        assert_eq!(builtin_by_name(removed), None, "removed builtin {removed}");
    }

    let phase = builtin_descriptor(BuiltinId::PHASE).unwrap();
    assert_eq!(phase.signature.parameters, &[Type::Sig]);
    assert_eq!(phase.signature.result, Type::Sig64);
    assert_eq!(phase.statefulness, Statefulness::Stateful);
    assert_eq!(phase.resources.wide_registers, 1);
    assert_eq!(phase.resources.state_slots, 1);
    assert_eq!(phase.resources.state_bytes, size_of::<f64>());

    let ensure = builtin_descriptor(BuiltinId::ENSURE).unwrap();
    assert_eq!(ensure.signature.parameters, &[Type::Bool]);
    assert_eq!(ensure.signature.result, Type::Bool);
    assert_eq!(ensure.statefulness, Statefulness::Stateless);
    assert_eq!(ensure.resources.predicate_registers, 1);
    assert_eq!(ensure.resources.state_slots, 0);
}

#[test]
fn spec_4_5_builtin_function_names_are_shadowable_after_declaration() {
    for descriptor in &BUILTINS {
        let source = format!(
            "let {} = (x: Sig): Sig => x; let out = 1; render 1ms;",
            descriptor.name
        );
        check(&source).result.unwrap_or_else(|diagnostic| {
            panic!(
                "builtin name `{}` must be shadowable, got {diagnostic}",
                descriptor.name
            )
        });
    }

    for source in [
        include_str!("../fixtures/valid/stage-07c-builtin-shadowing.ln"),
        include_str!("../fixtures/valid/stage-07c-polyblep-builtin-shadowing.ln"),
    ] {
        check(source)
            .result
            .expect("ordinary user functions may retain historical DSP names");
    }
}

#[test]
fn adr_0013_reference_waveforms_match_explicit_phase_vectors_and_edges() {
    for kind in NAIVE {
        let mut reference = Oscillator::new(kind);
        for (index, expected) in analytic_waveforms(kind).into_iter().enumerate() {
            let actual = reference.next_sample(1_000.0, 8_000).unwrap();
            assert_close(actual, expected, index);
        }

        let mut zero = Oscillator::new(kind);
        for index in 0..8 {
            assert_close(
                zero.next_sample(0.0, 8_000).unwrap(),
                analytic_waveforms(kind)[0],
                index,
            );
        }
    }

    let mut negative = Oscillator::new(OscillatorKind::Phasor);
    for (index, expected) in [0.0, 0.875, 0.75, 0.625, 0.5].into_iter().enumerate() {
        assert_close(
            negative.next_sample(-1_000.0, 8_000).unwrap(),
            expected,
            index,
        );
    }
    let mut high = Oscillator::new(OscillatorKind::Phasor);
    for (index, expected) in analytic_waveforms(OscillatorKind::Phasor)[..5]
        .iter()
        .enumerate()
    {
        assert_close(high.next_sample(9_000.0, 8_000).unwrap(), *expected, index);
    }
}

#[test]
fn adr_0013_production_waveforms_match_vectors_at_block_boundaries() {
    for kind in NAIVE {
        let source = source_for(kind, "1000");
        for block_size in [1, 3, 64, 128, 256] {
            let program = common::compile_with_stdlib(
                &source,
                RenderConfig {
                    sample_rate: 8_000,
                    block_size,
                    ..RenderConfig::default()
                },
            )
            .result
            .expect("the oscillator source must compile");
            let actual = vm_values(&program);
            assert_eq!(actual.len(), 8);
            for (index, expected) in analytic_waveforms(kind).into_iter().enumerate() {
                assert_close(actual[index], expected, index);
            }
            common::assert_reset_repeats(&program, &actual);
        }
    }
}

#[test]
fn adr_0013_nonfinite_frequency_preserves_phase_and_runtime_diagnostic() {
    for kind in NAIVE {
        let mut oscillator = Oscillator::new(kind);
        for frequency in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(oscillator.next_sample(frequency, 48_000).is_err());
            assert_eq!(oscillator.phase(), 0.0);
        }
        for _ in 0..100_000 {
            oscillator.next_sample(1_000.0, 8_000).unwrap();
        }
        assert!(oscillator.phase().is_finite() && (0.0..1.0).contains(&oscillator.phase()));

        let source = format!(
            "use \"stdlib/oscillators.ln\" as oscillators; let zero = oscillators.sine(0); let out = oscillators.{}(zero / zero); render 1ms;",
            name(kind)
        );
        let program = compile_program(&source, 128);
        let error = render(&program, &mut Vec::new()).expect_err("NaN frequency must fail");
        let linen::RenderError::Diagnostic(diagnostic) = error else {
            panic!("runtime frequency error must be source-aware")
        };
        assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
        assert_eq!(diagnostic.sample_index(), Some(0));
        assert_eq!(
            diagnostic.message(),
            "oscillator frequency contains NaN or infinity"
        );
        let module = include_str!("../stdlib/oscillators.ln");
        let function = module.find(&format!("export let {}", name(kind))).unwrap();
        let start = function + module[function..].find("phase(freq)").unwrap() + "phase(".len();
        let primary = diagnostic.primary().span();
        assert_eq!(primary.source().index(), 1);
        assert_eq!((primary.start(), primary.end()), (start, start + 4));
    }
}

#[test]
fn adr_0013_production_frequency_edges_match_reference() {
    for kind in NAIVE {
        for frequency in [0.0, -1_000.0, 25_000.0] {
            let source = source_for(kind, &frequency.to_string());
            let program = compile_program(&source, 3);
            let actual = vm_values(&program);
            let mut reference = Oscillator::new(kind);
            for (index, actual) in actual.into_iter().enumerate() {
                let expected = reference.next_sample(frequency, 48_000).unwrap();
                assert_close(actual, expected, index);
            }
        }
    }
}

#[test]
fn adr_0013_gain_and_mix_match_exact_arithmetic_vectors() {
    let production = compile_program(
        "use \"stdlib/mixing.ln\" as mixing; let out = mixing.gain(0.5, -0.25); render 1ms;",
        3,
    );
    assert_eq!(vm_values(&production)[0], -0.125);

    for (balance, expected) in [
        (-1.0, -0.25),
        (0.0, 0.25),
        (0.5, 0.5),
        (1.0, 0.75),
        (2.0, 1.25),
    ] {
        assert_eq!(0.25 * (1.0 - balance) + 0.75 * balance, expected);
        let source = format!(
            "use \"stdlib/mixing.ln\" as mixing; let out = mixing.mix(0.25, 0.75, {balance}); render 1ms;"
        );
        let production = compile_program(&source, 3);
        assert_eq!(vm_values(&production)[0], expected);
    }
}

#[test]
fn adr_0013_gain_mix_lower_with_one_time_args_and_reference_parity() {
    let source = concat!(
        "use \"stdlib/oscillators.ln\" as oscillators; use \"stdlib/mixing.ln\" as mixing; ",
        "let balance = oscillators.saw(1); ",
        "let out = mixing.mix(oscillators.sine(10), oscillators.sine(20), balance) |> mixing.gain(0.1); render 1ms;"
    );
    let program = compile_program(source, 3);
    assert_eq!(
        program
            .ir
            .nodes
            .iter()
            .filter(|node| matches!(node.op, NodeOp::Phase(_)))
            .count(),
        3
    );
    assert_eq!(program.bytecode.state_count, 3);

    let actual = vm_values(&program);
    let mut balance = Oscillator::new(OscillatorKind::Saw);
    let mut left = Oscillator::new(OscillatorKind::Sine);
    let mut right = Oscillator::new(OscillatorKind::Sine);
    for (index, actual) in actual.into_iter().enumerate() {
        let balance = balance.next_sample(1.0, 48_000).unwrap();
        let left = left.next_sample(10.0, 48_000).unwrap();
        let right = right.next_sample(20.0, 48_000).unwrap();
        assert_close(
            actual,
            (left * (1.0 - balance) + right * balance) * 0.1,
            index,
        );
    }
}

#[test]
fn adr_0013_function_calls_fresh_state_reset_and_fixture_match_reference() {
    let source = concat!(
        "use \"stdlib/oscillators.ln\" as oscillators; ",
        "let voice = (f: Sig): Sig => oscillators.saw(f); ",
        "let shared = voice(100); let out = voice(100) + shared; render 1ms;"
    );
    let program = compile_program(source, 3);
    assert_eq!(
        program
            .ir
            .nodes
            .iter()
            .filter(|node| matches!(node.op, NodeOp::Phase(_)))
            .count(),
        2
    );
    let first = vm_values(&program);
    let mut vm = create_vm(&program).unwrap();
    let mut repeated = vec![0.0; first.len()];
    for block in repeated.chunks_mut(program.config.block_size) {
        vm.render_into(block).unwrap();
    }
    vm.reset();
    let mut after_reset = vec![0.0; repeated.len()];
    for block in after_reset.chunks_mut(program.config.block_size) {
        vm.render_into(block).unwrap();
    }
    assert_eq!(repeated, after_reset);

    let fixture = compile_program(include_str!("../fixtures/valid/stage-05-oscillators.ln"), 3);
    let actual = vm_values(&fixture);
    let mut carrier = Oscillator::new(OscillatorKind::Saw);
    let mut shape = Oscillator::new(OscillatorKind::Triangle);
    let mut modulation = Oscillator::new(OscillatorKind::Phasor);
    let mut pulse = Oscillator::new(OscillatorKind::Square);
    for (index, actual) in actual.into_iter().enumerate() {
        let carrier = carrier.next_sample(220.0, 48_000).unwrap();
        let shape = shape.next_sample(110.0, 48_000).unwrap();
        let mixed = carrier * 0.75 + shape * 0.25;
        let expected = (mixed
            + modulation.next_sample(2.0, 48_000).unwrap()
            + pulse.next_sample(0.0, 48_000).unwrap())
            * 0.1;
        assert_close(actual, expected, index);
    }
}

#[test]
fn adr_0013_general_phase_ir_codegen_verifiers_and_resources_are_explicit() {
    let mut sources = SourceMap::new();
    let source = sources.add_source("phase.ln", "0");
    let span = SourceSpan::new(source, 0, 1).unwrap();
    let graph = Graph {
        nodes: vec![
            Node {
                id: NodeId::new(0),
                op: NodeOp::ConstFloat(1_000.0),
                result_type: ValueType::Float,
                origin: NodeOrigin::new(span),
            },
            Node {
                id: NodeId::new(1),
                op: NodeOp::LiftFloatToSig(NodeId::new(0)),
                result_type: ValueType::Sig,
                origin: NodeOrigin::new(span),
            },
            Node {
                id: NodeId::new(2),
                op: NodeOp::Phase(NodeId::new(1)),
                result_type: ValueType::Sig64,
                origin: NodeOrigin::new(span),
            },
            Node {
                id: NodeId::new(3),
                op: NodeOp::Narrow(NodeId::new(2)),
                result_type: ValueType::Sig,
                origin: NodeOrigin::new(span),
            },
        ],
        roots: vec![NodeId::new(3)],
        output: NodeId::new(3),
        render_samples: 8,
        stores: Vec::new(),
        sequences: Vec::new(),
        events: Vec::new(),
        event_memory_bytes: 0,
    };
    verify_ir(&graph, &sources).unwrap();
    let phase = NodeOp::Phase(NodeId::new(1));
    assert_eq!(phase.descriptor(ValueType::Sig64).resources.state_slots, 1);
    assert_eq!(
        phase.descriptor(ValueType::Sig64).resources.state_bytes,
        size_of::<f64>()
    );
    let bytecode = codegen(&graph, NodeOrigin::new(span));
    verify_bytecode(&bytecode).unwrap();
    assert_eq!(bytecode.state_count, 1);
    assert!(matches!(bytecode.output, OutputLayout::Mono(_)));
    assert!(matches!(
        bytecode.instructions[2],
        Instruction::Phase { .. }
    ));
}

#[test]
fn spec_7_5_generated_stage_5_mono_corpus_matches_reference() {
    for seed in 0..8 {
        let source = generator::stage5_mono_program(seed);
        let program = compile_program(&source, 1 + seed as usize % 7);
        let actual = vm_values(&program);
        let expected = generator::stage5_mono_reference(seed, actual.len());
        for (index, (actual, expected)) in actual.into_iter().zip(expected).enumerate() {
            assert_close(actual, expected, index);
        }
    }
}
