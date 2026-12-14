mod common;
#[path = "../test-support/reference/generator.rs"]
mod generator;
#[path = "../test-support/reference/mod.rs"]
mod reference;

use common::{compile_program, vm_values};
use linen::ir::{NodeOp, ValueType, verify as verify_ir};
use linen::{CompiledProgram, Diagnostic, ErrorCode, ModuleError, create_vm};
use reference::native::Noise;

const MAX_SEED: u64 = 9_007_199_254_740_991;

fn expected(seed: u64) -> [f32; 4] {
    match seed {
        0 => [0x3F444150, 0xBE0C3B10, 0xBF727746, 0x3F711770],
        1 => [0x3E085168, 0x3EFBAE34, 0x3F712744, 0xBDE3E7A0],
        MAX_SEED => [0xBF368D62, 0xBF1E781C, 0x3D709C20, 0xBEFA3F14],
        _ => panic!("no independent vector for this seed"),
    }
    .map(f32::from_bits)
}

fn noise_program(seed: u64) -> CompiledProgram {
    compile_program(
        &format!("use \"stdlib/random.ln\" as random; let out = random.noise({seed}); render 1ms;"),
        3,
    )
}

fn diagnostic(source: &str) -> Diagnostic {
    match common::check_with_stdlib(source).result {
        Err(ModuleError::Diagnostic(diagnostic)) => diagnostic,
        other => panic!("expected a source diagnostic, got {other:?}"),
    }
}

fn assert_invalid_seed(source: &str) {
    let diagnostic = diagnostic(source);
    assert_eq!(diagnostic.code(), ErrorCode::InvalidNoiseSeed);
    let module = include_str!("../stdlib/random.ln");
    let start = module.find("u64(seed)").unwrap() + "u64(".len();
    let primary = diagnostic.primary().span();
    assert_eq!(primary.source().index(), 1);
    assert_eq!((primary.start(), primary.end()), (start, start + 4));
}

#[test]
fn adr_0015_test_only_noise_tracks_the_explicit_seed() {
    for seed in [0, 1, MAX_SEED] {
        let noise = Noise::new(seed);
        assert_eq!(noise.initial_seed(), seed);
        assert_eq!(noise.state(), seed);
    }
}

#[test]
fn adr_0015_reference_splitmix64_matches_independent_fixed_bit_vectors() {
    for seed in [0, 1, MAX_SEED] {
        let mut reference = Noise::new(seed);
        for (index, expected) in expected(seed).into_iter().enumerate() {
            let actual = reference.next_sample();
            assert_eq!(
                actual.to_bits(),
                expected.to_bits(),
                "seed {seed}, sample {index}"
            );
            assert!((-1.0..1.0).contains(&actual));
        }
    }
}

#[test]
fn adr_0015_seed_boundaries_and_exact_diagnostics() {
    for (source, seed) in [
        (
            "use \"stdlib/random.ln\" as random; let out = random.noise(0); render 1ms;",
            0,
        ),
        (
            "use \"stdlib/random.ln\" as random; let out = random.noise(-0); render 1ms;",
            0,
        ),
        (
            "use \"stdlib/random.ln\" as random; let out = random.noise(9007199254740991); render 1ms;",
            MAX_SEED,
        ),
        (
            include_str!("../fixtures/regression/stage-05-noise-computed-seed.ln"),
            2,
        ),
        (
            "use \"stdlib/random.ln\" as random; let white = (seed: Float): Sig => random.noise(seed); let out = white(1 + 1); render 1ms;",
            2,
        ),
    ] {
        let program = compile_program(source, 3);
        let actual = vm_values(&program);
        let mut reference = Noise::new(seed);
        for actual in actual {
            assert_eq!(actual.to_bits(), reference.next_sample().to_bits());
        }
    }

    for source in [
        include_str!("../fixtures/invalid/stage-05-noise-negative.ln"),
        include_str!("../fixtures/invalid/stage-05-noise-fraction.ln"),
        include_str!("../fixtures/invalid/stage-05-noise-seed-overflow.ln"),
    ] {
        assert_invalid_seed(source);
    }

    for (source, code) in [
        (
            "use \"stdlib/random.ln\" as random; let out = random.noise(1e999); render 1ms;",
            ErrorCode::InvalidFloat,
        ),
        (
            "use \"stdlib/random.ln\" as random; let out = random.noise(1 / 0); render 1ms;",
            ErrorCode::ConstantDivisionByZero,
        ),
    ] {
        assert_eq!(diagnostic(source).code(), code);
    }
}

#[test]
fn adr_0015_parameter_seed_error_keeps_definition_primary_and_call_chain() {
    let source = "use \"stdlib/random.ln\" as random; let white = (seed: Float): Sig => random.noise(seed); let out = white(0.5); render 1ms;";
    let diagnostic = diagnostic(source);
    assert_eq!(diagnostic.code(), ErrorCode::InvalidNoiseSeed);
    let module = include_str!("../stdlib/random.ln");
    let start = module.find("u64(seed)").unwrap() + "u64(".len();
    let primary = diagnostic.primary().span();
    assert_eq!(primary.source().index(), 1);
    assert_eq!((primary.start(), primary.end()), (start, start + 4));
    assert_eq!(diagnostic.secondary().len(), 2);
    let canonical = source.find("random.noise(seed)").unwrap();
    assert_eq!(
        (
            diagnostic.secondary()[0].span().start(),
            diagnostic.secondary()[0].span().end()
        ),
        (canonical, canonical + "random.noise(seed)".len())
    );
    let call_start = source.find("white(0.5)").unwrap();
    assert_eq!(
        (
            diagnostic.secondary()[1].span().start(),
            diagnostic.secondary()[1].span().end()
        ),
        (call_start, call_start + "white(0.5)".len())
    );
}

#[test]
fn adr_0015_production_noise_matches_fixed_vectors_reset_partitions_and_strip() {
    for seed in [0, 1, MAX_SEED] {
        let program = noise_program(seed);
        let actual = vm_values(&program);
        let mut reference = Noise::new(seed);
        for (index, actual) in actual.iter().enumerate() {
            let expected_sample = reference.next_sample();
            assert_eq!(
                actual.to_bits(),
                expected_sample.to_bits(),
                "sample {index}"
            );
            if index < 4 {
                assert_eq!(actual.to_bits(), expected(seed)[index].to_bits());
            }
        }
        for block_size in [1, 3, 64, 128, 256] {
            let mut blocked = program.clone();
            blocked.config.block_size = block_size;
            assert_eq!(vm_values(&blocked), actual);
        }

        let mut vm = create_vm(&program).unwrap();
        let mut partitioned = Vec::new();
        for length in [1, 2, 1] {
            let mut block = vec![0.0; length];
            vm.render_into(&mut block).unwrap();
            partitioned.extend_from_slice(&block);
        }
        assert_eq!(partitioned, actual[..4]);
        vm.reset();
        let mut reset = vec![0.0; 48];
        for block in reset.chunks_mut(program.config.block_size) {
            vm.render_into(block).unwrap();
        }
        assert_eq!(reset, actual);

        let mut stripped = program.clone();
        stripped.bytecode.strip_debug_info();
        assert_eq!(vm_values(&stripped), actual);
    }
}

#[test]
fn adr_0015_reference_same_seed_matches_and_different_seed_is_independent() {
    let mut left = Noise::new(0);
    let mut right = Noise::new(0);
    let mut first = Vec::new();
    for _ in 0..4 {
        let channels = [left.next_sample(), right.next_sample()];
        assert_eq!(channels[0].to_bits(), channels[1].to_bits());
        first.push(channels);
    }
    left.reset();
    right.reset();
    for expected in first {
        assert_eq!([left.next_sample(), right.next_sample()], expected);
    }

    let mut left = Noise::new(0);
    let mut right = Noise::new(1);
    assert_ne!(left.next_sample().to_bits(), right.next_sample().to_bits());
}

#[test]
fn adr_0015_source_noise_uses_verified_u64_feedback_and_word_operations() {
    let outcome = common::compile_with_stdlib(
        "use \"stdlib/random.ln\" as random; let out = random.noise(0); render 1ms;",
        Default::default(),
    );
    let program = outcome.result.expect("canonical noise must compile");
    verify_ir(&program.ir, &outcome.sources).unwrap();
    assert!(
        program
            .ir
            .nodes
            .iter()
            .any(|node| matches!(node.op, NodeOp::FeedbackRead { .. })
                && node.result_type == ValueType::U64)
    );
    assert!(
        program
            .ir
            .nodes
            .iter()
            .any(|node| matches!(node.op, NodeOp::WordBinary { .. }))
    );
    linen::bytecode::verify(&program.bytecode).unwrap();
    assert_eq!(program.bytecode.state_count, 1);
    assert!(matches!(
        program.bytecode.output,
        linen::bytecode::OutputLayout::Mono(_)
    ));
}

#[test]
fn spec_7_5_generated_noise_function_fresh_state_and_fixture_match_reference() {
    for seed in 0..8 {
        let source = generator::stage5_noise_program(seed);
        let program = compile_program(&source, 1 + seed as usize % 7);
        let actual = vm_values(&program);
        let mut left = Noise::new(seed);
        let mut right = Noise::new(seed + 1);
        for frame in actual.as_chunks::<2>().0 {
            assert_eq!(frame[0].to_bits(), (left.next_sample() * 0.1).to_bits());
            assert_eq!(frame[1].to_bits(), (right.next_sample() * 0.1).to_bits());
        }
    }

    let source = "use \"stdlib/random.ln\" as random; let voice = (seed: Float): Sig => random.noise(seed); let a = voice(7); let b = voice(7); let out = stereo(a, b); render 1ms;";
    let program = compile_program(source, 3);
    assert_eq!(program.bytecode.state_count, 2);
    let actual = vm_values(&program);
    for frame in actual.as_chunks::<2>().0 {
        assert_eq!(frame[0].to_bits(), frame[1].to_bits());
    }

    let fixture = compile_program(include_str!("../fixtures/valid/stage-05-noise.ln"), 3);
    assert_eq!(fixture.bytecode.state_count, 2);
    assert!(matches!(
        fixture.bytecode.output,
        linen::bytecode::OutputLayout::Stereo { .. }
    ));
    let actual = vm_values(&fixture);
    let mut left = Noise::new(0);
    let mut right = Noise::new(1);
    assert_eq!(actual[0].to_bits(), left.next_sample().to_bits());
    assert_eq!(actual[1].to_bits(), right.next_sample().to_bits());
}
