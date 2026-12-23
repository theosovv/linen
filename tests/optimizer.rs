mod common;
#[path = "../test-support/reference/generator.rs"]
mod generator;
#[path = "../test-support/reference/mod.rs"]
mod reference;

use linen::bytecode::{
    CodegenOptions, Instruction, Operand, codegen_with_options, verify, verify_origins,
};
use linen::ir::{
    Graph, IrOptimizationConfig, Node, NodeId, NodeOp, NodeOrigin, OptimizationClass, Rate,
    ValueType, common_subexpression_elimination, constant_fold, infer_rates,
};
use linen::module::ModuleSourceSet;
use linen::vm::{Vm, VmRuntimeError};
use linen::{
    CompileConfig, CompiledProgram, Diagnostic, ModuleCompileOutcome as CompileOutcome,
    OptimizationLevel, RenderConfig, RenderConfigError, RenderError, SourceMap, SourceSpan,
    compile_modules, create_vm, render,
};

fn compile(source: &str, config: RenderConfig) -> Result<CompileOutcome, RenderConfigError> {
    Ok(common::compile_with_stdlib(source, config))
}

fn compile_with_config(
    logical_name: &str,
    source: &str,
    config: CompileConfig,
    render_config: RenderConfig,
) -> Result<CompileOutcome, RenderConfigError> {
    Ok(common::compile_with_stdlib_config(
        logical_name,
        source,
        config,
        render_config,
    ))
}

type OpPredicate = fn(&NodeOp) -> bool;

fn compile_mode_with_block(
    source: &str,
    optimization: OptimizationLevel,
    block_size: usize,
) -> CompileOutcome {
    compile_with_config(
        "optimizer.ln",
        source,
        CompileConfig {
            optimization,
            ..CompileConfig::default()
        },
        RenderConfig {
            block_size,
            ..RenderConfig::default()
        },
    )
    .expect("the optimizer test render config must be valid")
}

fn compile_mode(source: &str, optimization: OptimizationLevel) -> CompileOutcome {
    compile_mode_with_block(source, optimization, 256)
}

fn compile_program(source: &str, optimization: OptimizationLevel) -> CompiledProgram {
    compile_mode(source, optimization)
        .result
        .expect("the optimizer test source must compile")
}

fn output_origin(program: &CompiledProgram) -> NodeOrigin {
    NodeOrigin::new(
        program
            .typed
            .bindings()
            .into_iter()
            .find(|binding| binding.id == program.typed.output)
            .expect("typed output must have a binding")
            .value
            .span,
    )
}

fn count_lifts(bytecode: &linen::bytecode::Bytecode) -> usize {
    bytecode
        .instructions
        .iter()
        .filter(|instruction| matches!(instruction, Instruction::Lift { .. }))
        .count()
}

fn render_with_vm(vm: &mut Vm<'_>, program: &CompiledProgram, partitions: &[usize]) -> Vec<f32> {
    let channels = program.bytecode.output.channels();
    let target_values = program.typed.render.render_samples as usize * channels;
    let mut result = Vec::with_capacity(target_values);
    let mut scratch = vec![0.0; vm.config().block_size * channels];
    let mut partition = 0;

    while result.len() < target_values {
        let remaining_frames = (target_values - result.len()) / channels;
        let frames = partitions[partition % partitions.len()].min(remaining_frames);
        let length = frames * channels;
        vm.render_into(&mut scratch[..length])
            .expect("the finite optimizer corpus must render");
        result.extend_from_slice(&scratch[..length]);
        partition += 1;
    }
    result
}

fn render_values(program: &CompiledProgram, partitions: &[usize]) -> Vec<f32> {
    let mut vm = create_vm(program).expect("verified optimizer bytecode must create a VM");
    render_with_vm(&mut vm, program, partitions)
}

fn assert_bits_equal(actual: &[f32], expected: &[f32]) {
    assert_eq!(actual.len(), expected.len());
    for (index, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "sample value {index} differs"
        );
    }
}

fn operand_is(operand: Operand, register: linen::bytecode::AudioRegister) -> bool {
    operand == Operand::Audio(register)
}

fn assert_no_same_instruction_aliases(program: &CompiledProgram) {
    for instruction in &program.bytecode.instructions {
        match instruction {
            Instruction::NegAudio { dst, src } => assert_ne!(dst, src),
            Instruction::BinaryAudio { dst, lhs, rhs, .. } => {
                assert!(!operand_is(*lhs, *dst));
                assert!(!operand_is(*rhs, *dst));
            }
            Instruction::MakeStereo {
                dst_left,
                dst_right,
                src_left,
                src_right,
            } => {
                assert_ne!(dst_left, dst_right);
                assert_ne!(dst_left, src_left);
                assert_ne!(dst_left, src_right);
                assert_ne!(dst_right, src_left);
                assert_ne!(dst_right, src_right);
            }
            Instruction::Delay { dst, input, .. } => assert!(!operand_is(*input, *dst)),
            Instruction::FeedbackWrite { dst, value, .. } => {
                assert!(!operand_is(*value, *dst));
            }
            _ => {}
        }
    }
}

fn delay_frames(program: &CompiledProgram) -> usize {
    program
        .ir
        .nodes
        .iter()
        .map(|node| match node.op {
            NodeOp::Delay { frames, .. } => frames,
            _ => 0,
        })
        .sum()
}

fn assert_optimized_parity(source: &str) {
    let baseline_outcome = compile_mode(source, OptimizationLevel::None);
    let optimized_outcome = compile_mode(source, OptimizationLevel::Baseline);
    let baseline = baseline_outcome
        .result
        .as_ref()
        .expect("baseline must compile");
    let optimized = optimized_outcome
        .result
        .as_ref()
        .expect("baseline must compile");

    linen::ir::verify(&baseline.ir, &baseline_outcome.sources).expect("unoptimized IR must verify");
    linen::ir::verify(&optimized.ir, &optimized_outcome.sources).expect("optimized IR must verify");
    verify(&baseline.bytecode).expect("unoptimized bytecode must verify");
    verify(&optimized.bytecode).expect("optimized bytecode must verify");
    verify_origins(&baseline.bytecode, &baseline_outcome.sources)
        .expect("baseline origins must verify");
    verify_origins(&optimized.bytecode, &optimized_outcome.sources)
        .expect("optimized origins must verify");
    assert_eq!(baseline.ir.roots.len(), optimized.ir.roots.len());
    assert!(optimized.ir.nodes.len() <= baseline.ir.nodes.len());
    assert!(optimized.bytecode.instructions.len() <= baseline.bytecode.instructions.len());
    assert!(optimized.bytecode.scalar_register_count <= baseline.bytecode.scalar_register_count);
    assert!(optimized.bytecode.audio_register_count <= baseline.bytecode.audio_register_count);
    assert_eq!(
        optimized.bytecode.state_count,
        baseline.bytecode.state_count
    );
    assert_eq!(delay_frames(optimized), delay_frames(baseline));
    assert_no_same_instruction_aliases(optimized);

    let expected = render_values(baseline, &[256]);
    for block_size in [1, 3, 64, 128, 256] {
        let actual = render_values(optimized, &[block_size]);
        assert_bits_equal(&actual, &expected);
    }
    assert_bits_equal(&render_values(optimized, &[1, 7, 2, 64, 3, 128]), &expected);

    let mut vm = create_vm(optimized).expect("optimized bytecode must create a VM");
    let first = render_with_vm(&mut vm, optimized, &[1, 7, 2, 64, 3]);
    vm.reset();
    let repeated = render_with_vm(&mut vm, optimized, &[1, 7, 2, 64, 3]);
    assert_bits_equal(&repeated, &first);

    let mut stripped = optimized.clone();
    stripped.bytecode.strip_debug_info();
    assert_bits_equal(&render_values(&stripped, &[3, 1, 64]), &expected);
}

#[test]
fn spec_5_17_default_baseline_and_none_form_an_explicit_oracle() {
    let source = "let value = 1 + 2 * 3; let out = sin32(440) * value; render 1ms;";
    assert_eq!(
        CompileConfig::default().optimization,
        OptimizationLevel::Baseline
    );
    let default = compile(
        source,
        RenderConfig {
            block_size: 256,
            ..RenderConfig::default()
        },
    )
    .expect("default config must be valid")
    .result
    .expect("default source must compile");
    let baseline = compile_program(source, OptimizationLevel::Baseline);
    let unoptimized = compile_program(source, OptimizationLevel::None);
    assert_eq!(default, baseline);
    assert!(unoptimized.ir.nodes.iter().any(|node| {
        matches!(node.op, NodeOp::Add(..) | NodeOp::Mul(..)) && node.result_type == ValueType::Float
    }));
    assert!(baseline.ir.nodes.iter().all(|node| {
        !matches!(node.op, NodeOp::Add(..) | NodeOp::Mul(..))
            || node.result_type != ValueType::Float
    }));
    assert!(baseline.ir.nodes.len() < unoptimized.ir.nodes.len());
}

#[test]
fn spec_5_17_constant_folding_preserves_exact_f64_and_signed_zero() {
    let program = compile_program(
        "let value = 1 + 2 * 3; let out = -value / 7; render 1ms;",
        OptimizationLevel::Baseline,
    );
    let constants: Vec<_> = program
        .ir
        .nodes
        .iter()
        .filter_map(|node| match node.op {
            NodeOp::ConstFloat(value) => Some(value),
            _ => None,
        })
        .collect();
    assert_eq!(constants, vec![7.0, -1.0]);
    assert_bits_equal(&render_values(&program, &[256]), &[-1.0; 48]);

    let signed = compile_program("let out = -0.0; render 1ms;", OptimizationLevel::Baseline);
    assert!(signed.ir.nodes.iter().any(|node| {
        matches!(node.op, NodeOp::ConstFloat(value) if value.to_bits() == (-0.0_f64).to_bits())
    }));
    assert!(
        render_values(&signed, &[3])
            .iter()
            .all(|sample| sample.to_bits() == (-0.0_f32).to_bits())
    );
}

#[test]
fn spec_5_17_folding_rejects_nonfinite_results_as_constant_candidates() {
    let mut sources = SourceMap::new();
    let source = sources.add_source("manual.ln", "0");
    let span = SourceSpan::new(source, 0, 1).unwrap();

    for (right, operation) in [
        (1e308, NodeOp::Mul(NodeId::new(0), NodeId::new(1))),
        (0.0, NodeOp::Div(NodeId::new(0), NodeId::new(1))),
    ] {
        let nodes = vec![
            Node {
                id: NodeId::new(0),
                op: NodeOp::ConstFloat(1e308),
                result_type: ValueType::Float,
                origin: NodeOrigin::new(span),
            },
            Node {
                id: NodeId::new(1),
                op: NodeOp::ConstFloat(right),
                result_type: ValueType::Float,
                origin: NodeOrigin::new(span),
            },
            Node {
                id: NodeId::new(2),
                op: operation,
                result_type: ValueType::Float,
                origin: NodeOrigin::new(span),
            },
            Node {
                id: NodeId::new(3),
                op: NodeOp::LiftFloatToSig(NodeId::new(2)),
                result_type: ValueType::Sig,
                origin: NodeOrigin::new(span),
            },
        ];
        let graph = Graph {
            nodes,
            roots: vec![NodeId::new(3)],
            output: NodeId::new(3),
            render_samples: 48,
            stores: Vec::new(),
            sequences: Vec::new(),
            events: Vec::new(),
            event_memory_bytes: 0,
        };
        let folded = constant_fold(&graph, &sources).expect("nonfinite fold control must verify");
        assert_eq!(folded.nodes.len(), 4);
        assert!(matches!(
            folded.nodes[2].op,
            NodeOp::Mul(..) | NodeOp::Div(..)
        ));
    }
}

#[test]
fn spec_5_17_every_lowered_operation_has_explicit_optimizer_effects() {
    let mut sources = SourceMap::new();
    let source = sources.add_source("effects.ln", "0");
    let span = SourceSpan::new(source, 0, 1).unwrap();
    let id = NodeId::new(0);
    let cases = [
        (NodeOp::ConstFloat(1.0), OptimizationClass::Pure),
        (NodeOp::LiftFloatToSig(id), OptimizationClass::Pure),
        (NodeOp::Neg(id), OptimizationClass::Pure),
        (NodeOp::Add(id, id), OptimizationClass::Pure),
        (NodeOp::Sub(id, id), OptimizationClass::Pure),
        (NodeOp::Mul(id, id), OptimizationClass::Pure),
        (NodeOp::Div(id, id), OptimizationClass::Pure),
        (NodeOp::Phase(id), OptimizationClass::Stateful),
        (NodeOp::PhaseStep(id), OptimizationClass::Checked),
        (NodeOp::EnsureFinite(id), OptimizationClass::Checked),
        (NodeOp::Ensure(id), OptimizationClass::Checked),
        (NodeOp::Stereo(id, id), OptimizationClass::Pure),
        (
            NodeOp::Delay {
                input: id,
                seconds: id,
                seconds_span: span,
                frames: 1,
            },
            OptimizationClass::Stateful,
        ),
        (
            NodeOp::FeedbackRead { initial: id },
            OptimizationClass::Stateful,
        ),
        (
            NodeOp::FeedbackWrite {
                state: id,
                value: id,
            },
            OptimizationClass::StateMutation,
        ),
    ];
    assert_eq!(cases.len(), 15);
    for (operation, expected) in cases {
        assert_eq!(operation.optimization_class(), expected);
    }
}

#[test]
fn spec_5_17_cse_preserves_first_origin_roots_and_signed_zero_identity() {
    let source = "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(440) + oscillators.sine(440); render 1ms;";
    let outcome = compile_mode(source, OptimizationLevel::Baseline);
    let optimized = outcome.result.as_ref().unwrap();
    let constant = optimized
        .ir
        .nodes
        .iter()
        .find(|node| matches!(node.op, NodeOp::ConstFloat(value) if value == 440.0))
        .expect("CSE must retain one frequency constant");
    assert_eq!(constant.origin.primary.start(), source.find("440").unwrap());
    assert_eq!(
        optimized
            .ir
            .nodes
            .iter()
            .filter(|node| matches!(node.op, NodeOp::Phase(_)))
            .count(),
        2
    );

    let mut sources = SourceMap::new();
    let source_id = sources.add_source("zero.ln", "0");
    let span = SourceSpan::new(source_id, 0, 1).unwrap();
    let nodes = vec![
        Node {
            id: NodeId::new(0),
            op: NodeOp::ConstFloat(0.0),
            result_type: ValueType::Float,
            origin: NodeOrigin::new(span),
        },
        Node {
            id: NodeId::new(1),
            op: NodeOp::ConstFloat(-0.0),
            result_type: ValueType::Float,
            origin: NodeOrigin::new(span),
        },
        Node {
            id: NodeId::new(2),
            op: NodeOp::LiftFloatToSig(NodeId::new(0)),
            result_type: ValueType::Sig,
            origin: NodeOrigin::new(span),
        },
        Node {
            id: NodeId::new(3),
            op: NodeOp::LiftFloatToSig(NodeId::new(1)),
            result_type: ValueType::Sig,
            origin: NodeOrigin::new(span),
        },
        Node {
            id: NodeId::new(4),
            op: NodeOp::Stereo(NodeId::new(2), NodeId::new(3)),
            result_type: ValueType::Stereo,
            origin: NodeOrigin::new(span),
        },
    ];
    let graph = Graph {
        nodes,
        roots: vec![NodeId::new(4)],
        output: NodeId::new(4),
        render_samples: 48,
        stores: Vec::new(),
        sequences: Vec::new(),
        events: Vec::new(),
        event_memory_bytes: 0,
    };
    let optimized = common_subexpression_elimination(&graph, &sources).unwrap();
    let zero_bits: Vec<_> = optimized
        .nodes
        .iter()
        .filter_map(|node| match node.op {
            NodeOp::ConstFloat(value) => Some(value.to_bits()),
            _ => None,
        })
        .collect();
    assert_eq!(zero_bits.len(), 2);
    assert!(zero_bits.contains(&0.0_f64.to_bits()));
    assert!(zero_bits.contains(&(-0.0_f64).to_bits()));
}

#[test]
fn spec_5_17_cse_merges_only_pure_duplicate_computations() {
    let source = concat!(
        "let shared = sin32(480); ",
        "let first = shared * 0.5; let second = shared * 0.5; ",
        "let out = first + second; render 1ms;"
    );
    let baseline = compile_program(source, OptimizationLevel::None);
    let optimized = compile_program(source, OptimizationLevel::Baseline);
    assert_eq!(
        baseline
            .ir
            .nodes
            .iter()
            .filter(|node| matches!(node.op, NodeOp::Mul(..)))
            .count(),
        2
    );
    assert_eq!(
        optimized
            .ir
            .nodes
            .iter()
            .filter(|node| matches!(node.op, NodeOp::Mul(..)))
            .count(),
        1
    );
    assert_eq!(baseline.ir.roots.len(), optimized.ir.roots.len());
    assert!(optimized.ir.nodes.len() < baseline.ir.nodes.len());
    assert_optimized_parity(source);

    let stereo = concat!(
        "let left = sin32(480); let right = sin32(240); ",
        "let first = stereo(left, right); let second = stereo(left, right); ",
        "let out = second; render 1ms;"
    );
    let optimized = compile_program(stereo, OptimizationLevel::Baseline);
    assert_eq!(
        optimized
            .ir
            .nodes
            .iter()
            .filter(|node| matches!(node.op, NodeOp::Stereo(..)))
            .count(),
        1
    );
    assert_optimized_parity(stereo);
}

#[test]
fn spec_5_17_cse_never_merges_fresh_state_or_checked_pan() {
    let cases: &[(&str, OpPredicate, usize)] = &[
        (
            "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(440) + oscillators.sine(440); render 1ms;",
            |op| matches!(op, NodeOp::Phase(_)),
            2,
        ),
        (
            "use \"stdlib/random.ln\" as random; let out = random.noise(7) + random.noise(7); render 1ms;",
            |op| matches!(op, NodeOp::FeedbackRead { .. }),
            2,
        ),
        (
            "use \"stdlib/oscillators.ln\" as oscillators; use \"stdlib/filters.ln\" as filters; let out = filters.one_pole_lowpass(oscillators.sine(440), 1000) + filters.one_pole_lowpass(oscillators.sine(440), 1000); render 1ms;",
            |op| matches!(op, NodeOp::FeedbackGroupCommit { .. }),
            2,
        ),
        (
            "use \"stdlib/oscillators.ln\" as oscillators; use \"stdlib/filters.ln\" as filters; let out = filters.biquad_lowpass(oscillators.sine(440), 1000, 0.7) + filters.biquad_lowpass(oscillators.sine(440), 1000, 0.7); render 1ms;",
            |op| matches!(op, NodeOp::FeedbackGroupCommit { .. }),
            2,
        ),
        (
            "use \"stdlib/oscillators.ln\" as oscillators; let out = delay(oscillators.sine(440), 1 / 48000) + delay(oscillators.sine(440), 1 / 48000); render 1ms;",
            |op| matches!(op, NodeOp::Delay { .. }),
            2,
        ),
        (
            "let first = feedback(previous, 0) { previous + 1 }; let second = feedback(previous, 0) { previous + 1 }; let out = first + second; render 1ms;",
            |op| matches!(op, NodeOp::FeedbackRead { .. }),
            2,
        ),
        (
            "use \"stdlib/oscillators.ln\" as oscillators; use \"stdlib/mixing.ln\" as mixing; let input = oscillators.sine(480); let position = oscillators.sine(0); let first = mixing.pan(input, position); let second = mixing.pan(input, position); let out = second; render 1ms;",
            |op| matches!(op, NodeOp::EnsureFinite(_)),
            2,
        ),
        (
            "use \"stdlib/oscillators.ln\" as oscillators; let make = (frequency: Sig): Sig => oscillators.sine(frequency); let out = make(440) + make(440); render 1ms;",
            |op| matches!(op, NodeOp::Phase(_)),
            2,
        ),
    ];

    for (source, predicate, expected) in cases {
        let optimized = compile_program(source, OptimizationLevel::Baseline);
        assert_eq!(
            optimized
                .ir
                .nodes
                .iter()
                .filter(|node| predicate(&node.op))
                .count(),
            *expected
        );
        assert_optimized_parity(source);
    }
}

#[test]
fn spec_5_17_rate_inference_is_limited_to_exact_scalar_forwarding() {
    let outcome = compile_mode(
        "let value = 2 * 3; let out = sin32(440) * value; render 1ms;",
        OptimizationLevel::None,
    );
    let program = outcome.result.as_ref().unwrap();
    let rates = infer_rates(&program.ir);
    assert_eq!(rates.len(), program.ir.nodes.len());
    for (node, rate) in program.ir.nodes.iter().zip(rates) {
        let expected = match node.result_type {
            ValueType::Float => Rate::Constant,
            ValueType::Sig if matches!(node.op, NodeOp::LiftFloatToSig(_)) => Rate::Constant,
            _ => Rate::Audio,
        };
        assert_eq!(rate, expected);
    }
}

#[test]
fn spec_5_17_lift_elimination_and_buffer_reuse_have_exact_layout() {
    let outcome = compile_mode(
        "let out = sin32(480) * 0.1; render 1ms;",
        OptimizationLevel::None,
    );
    let baseline = outcome.result.as_ref().unwrap();
    let origin = output_origin(baseline);
    let forward = codegen_with_options(
        &baseline.ir,
        origin.clone(),
        CodegenOptions {
            scalar_forwarding: true,
            buffer_reuse: false,
        },
    )
    .unwrap();
    let reused = codegen_with_options(
        &baseline.ir,
        origin.clone(),
        CodegenOptions {
            scalar_forwarding: false,
            buffer_reuse: true,
        },
    )
    .unwrap();
    let both = codegen_with_options(&baseline.ir, origin, CodegenOptions::baseline()).unwrap();

    assert_eq!(baseline.bytecode.instructions.len(), 7);
    assert_eq!(forward.instructions.len(), 5);
    assert_eq!(reused.instructions.len(), 7);
    assert_eq!(both.instructions.len(), 5);
    assert!(
        both.instructions
            .iter()
            .any(|instruction| matches!(instruction, Instruction::ConstScalar { .. }))
    );
    assert!(both.instructions.iter().any(|instruction| matches!(
        instruction,
        Instruction::UnaryAudioMath {
            op: linen::bytecode::UnaryMathOp::Sin,
            ..
        }
    )));
    assert!(
        both.instructions
            .iter()
            .any(|instruction| matches!(instruction, Instruction::BinaryAudio { .. }))
    );
    assert_eq!(baseline.bytecode.audio_register_count, 5);
    assert_eq!(forward.audio_register_count, 3);
    assert_eq!(reused.audio_register_count, 4);
    assert_eq!(both.audio_register_count, 3);
    assert_eq!(both.state_count, baseline.bytecode.state_count);
    assert_eq!(both.debug_origins.as_ref().map(Vec::len), Some(5));
    verify_origins(&both, &outcome.sources).unwrap();

    for bytecode in [forward, reused, both] {
        let mut program = baseline.clone();
        program.bytecode = bytecode;
        verify(&program.bytecode).unwrap();
        assert_no_same_instruction_aliases(&program);
        assert_bits_equal(
            &render_values(&program, &[3, 1, 64]),
            &render_values(baseline, &[256]),
        );
    }

    let direct = compile_program("let out = 1; render 1ms;", OptimizationLevel::Baseline);
    assert_eq!(direct.bytecode.instructions.len(), 3);
    assert_eq!(count_lifts(&direct.bytecode), 1);
    let stereo = compile_program(
        "let out = stereo(1, 2); render 1ms;",
        OptimizationLevel::Baseline,
    );
    assert_eq!(count_lifts(&stereo.bytecode), 2);
    assert_optimized_parity("let out = stereo(1, 2); render 1ms;");
}

#[test]
fn spec_7_5_optimizer_generated_corpus_is_bitwise_and_reset_invariant() {
    for seed in 0..16 {
        let sources = [
            generator::program(seed),
            generator::function_program(seed),
            generator::stage5_mono_program(seed),
            generator::stage5_stereo_program(seed),
            generator::stage5_noise_program(seed),
            generator::stage5d_polyblep_program(seed),
            generator::stage6_program(seed),
            generator::stage6_function_program(seed),
        ];
        for source in sources {
            assert_optimized_parity(&source);
        }
    }
}

#[test]
fn spec_7_12_structured_and_stdlib_graphs_preserve_optimizer_parity() {
    assert_optimized_parity(include_str!("../fixtures/valid/stage-07f-optimizer-dsp.ln"));
    assert_optimized_parity(include_str!(
        "../fixtures/valid/stage-07b-structured-single.ln"
    ));

    let mut sources = ModuleSourceSet::new(
        "main.ln",
        include_str!("../fixtures/valid/stage-07f-optimizer-mixing.ln"),
    )
    .unwrap();
    sources
        .add_module(
            "stdlib/constants.ln",
            include_str!("../stdlib/constants.ln"),
        )
        .unwrap();
    sources
        .add_module("stdlib/mixing.ln", include_str!("../stdlib/mixing.ln"))
        .unwrap();
    sources
        .add_module(
            "stdlib/oscillators.ln",
            include_str!("../stdlib/oscillators.ln"),
        )
        .unwrap();
    let baseline_outcome = compile_modules(
        &sources,
        CompileConfig {
            optimization: OptimizationLevel::None,
            ..CompileConfig::default()
        },
        RenderConfig {
            block_size: 256,
            ..RenderConfig::default()
        },
    )
    .unwrap();
    let optimized_outcome = compile_modules(
        &sources,
        CompileConfig::default(),
        RenderConfig {
            block_size: 256,
            ..RenderConfig::default()
        },
    )
    .unwrap();
    let baseline = baseline_outcome.result.as_ref().unwrap();
    let optimized = optimized_outcome.result.as_ref().unwrap();
    linen::ir::verify(&optimized.ir, &optimized_outcome.sources).unwrap();
    verify(&optimized.bytecode).unwrap();
    verify_origins(&optimized.bytecode, &optimized_outcome.sources).unwrap();
    assert!(optimized.ir.nodes.len() <= baseline.ir.nodes.len());
    assert!(optimized.bytecode.audio_register_count <= baseline.bytecode.audio_register_count);
    assert_eq!(
        optimized.bytecode.state_count,
        baseline.bytecode.state_count
    );
    assert_bits_equal(
        &render_values(optimized, &[1, 7, 2, 64, 3, 128]),
        &render_values(baseline, &[256]),
    );
}

fn offline_diagnostic(program: &CompiledProgram) -> Diagnostic {
    match render(program, &mut Vec::new()).expect_err("nonfinite corpus must fail") {
        RenderError::Diagnostic(diagnostic) => diagnostic,
        error => panic!("expected a source diagnostic, got {error}"),
    }
}

#[test]
fn spec_6_2_optimizer_preserves_nonfinite_diagnostic_identity_and_first_frame() {
    let sources = [
        include_str!("../fixtures/invalid/stage-07f-optimizer-nonfinite.ln"),
        "use \"stdlib/oscillators.ln\" as oscillators; use \"stdlib/mixing.ln\" as mixing; let position = 1 / (oscillators.phasor(12000) - 0.5); let out = mixing.pan(oscillators.sine(480), position); render 1ms;",
        "use \"stdlib/oscillators.ln\" as oscillators; use \"stdlib/filters.ln\" as filters; let cutoff = 1 / (oscillators.phasor(12000) - 0.5); let out = filters.one_pole_lowpass(oscillators.sine(480), cutoff); render 1ms;",
        "use \"stdlib/oscillators.ln\" as oscillators; let input = 1 / (oscillators.phasor(12000) - 0.5); let out = delay(input, 1 / 48000); render 1ms;",
        "use \"stdlib/oscillators.ln\" as oscillators; let out = feedback(previous, 0) { 1 / (oscillators.phasor(12000) - 0.5) }; render 1ms;",
        "use \"stdlib/oscillators.ln\" as oscillators; let out = 1 / (oscillators.phasor(12000) - 0.5); render 1ms;",
        include_str!("../fixtures/invalid/stage-03-unused-runtime-error.ln"),
    ];

    for source in sources {
        for block_size in [1, 3, 64, 128, 256] {
            let baseline = compile_mode_with_block(source, OptimizationLevel::None, block_size)
                .result
                .unwrap();
            let optimized =
                compile_mode_with_block(source, OptimizationLevel::Baseline, block_size)
                    .result
                    .unwrap();
            let expected = offline_diagnostic(&baseline);
            let actual = offline_diagnostic(&optimized);
            assert_eq!(actual, expected, "source {source}, block size {block_size}");
            if source != include_str!("../fixtures/invalid/stage-03-unused-runtime-error.ln") {
                assert_eq!(actual.sample_index(), Some(2));
            }
        }
    }
}

#[test]
fn spec_6h_5_optimizer_preserves_runtime_error_kind_poison_and_reset() {
    let source = "use \"stdlib/oscillators.ln\" as oscillators; let frequency = 1 / (oscillators.phasor(12000) - 0.5); let out = oscillators.sine(frequency); render 1ms;";
    let baseline = compile_program(source, OptimizationLevel::None);
    let optimized = compile_program(source, OptimizationLevel::Baseline);
    let mut baseline_vm = create_vm(&baseline).unwrap();
    let mut optimized_vm = create_vm(&optimized).unwrap();

    let expected = baseline_vm.render_into(&mut [0.0; 3]).unwrap_err();
    let actual = optimized_vm.render_into(&mut [0.0; 3]).unwrap_err();
    match (expected, actual) {
        (
            VmRuntimeError::NonFiniteFrequency {
                sample_index: expected,
                ..
            },
            VmRuntimeError::NonFiniteFrequency {
                sample_index: actual,
                ..
            },
        ) => assert_eq!(actual, expected),
        pair => panic!("optimized error kind changed: {pair:?}"),
    }
    assert_eq!(
        baseline_vm.render_into(&mut [0.0; 0]),
        Err(VmRuntimeError::Poisoned)
    );
    assert_eq!(
        optimized_vm.render_into(&mut [0.0; 0]),
        Err(VmRuntimeError::Poisoned)
    );
    baseline_vm.reset();
    optimized_vm.reset();
    assert!(matches!(
        optimized_vm.render_into(&mut [0.0; 3]),
        Err(VmRuntimeError::NonFiniteFrequency {
            sample_index: 2,
            ..
        })
    ));
}

#[test]
fn spec_5_17_ir_optimizer_none_and_verifier_boundaries_are_explicit() {
    let source = "let value = 1 + 2; let out = value; render 1ms;";
    let outcome = compile_mode(source, OptimizationLevel::None);
    let program = outcome.result.as_ref().unwrap();
    let unchanged =
        linen::ir::optimize(&program.ir, &outcome.sources, IrOptimizationConfig::none())
            .expect("None IR config must preserve the graph");
    assert_eq!(unchanged, program.ir);
    let folded = constant_fold(&program.ir, &outcome.sources).unwrap();
    linen::ir::verify(&folded, &outcome.sources).unwrap();
    let cse = common_subexpression_elimination(&program.ir, &outcome.sources).unwrap();
    linen::ir::verify(&cse, &outcome.sources).unwrap();
    verify_origins(
        &compile_program(source, OptimizationLevel::Baseline).bytecode,
        &outcome.sources,
    )
    .expect("optimized origins must remain valid in the original source map");
}

#[test]
fn spec_4_8_7_ensure_checked_operations_are_not_cse_or_removed() {
    let source = "let first = ensure(false); let second = ensure(false); let out = 0; render 1ms;";
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let program = compile_program(source, optimization);
        assert_eq!(
            program
                .bytecode
                .instructions
                .iter()
                .filter(|instruction| matches!(instruction, Instruction::Ensure { .. }))
                .count(),
            2,
            "{optimization:?}"
        );
        let diagnostic = offline_diagnostic(&program);
        let needle = "ensure(false)";
        let start = source.find(needle).unwrap();
        let span = diagnostic.primary().span();
        assert_eq!(diagnostic.sample_index(), Some(0));
        assert_eq!(
            (span.source().index(), span.start(), span.end()),
            (0, start, start + needle.len()),
            "{optimization:?}"
        );
    }
}
