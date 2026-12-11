mod common;

use linen::ir::NodeOp;
use linen::module::ModuleSourceSet;
use linen::sema::{TypedExprKind, TypedTopDecl};
use linen::{
    CompileConfig, ErrorCode, ModuleCompileOutcome, RenderConfig, RenderError, check, compile,
    compile_modules, create_vm, render,
};

const MIXING: &str = include_str!("../stdlib/mixing.ln");
const ENTRY: &str = include_str!("../fixtures/valid/stage-07c/main.ln");
const NATIVE_ENTRY: &str = include_str!("../fixtures/valid/stage-07c/native-main.ln");

fn mixing_sources(entry: &str) -> ModuleSourceSet {
    let mut sources = ModuleSourceSet::new("main.ln", entry).expect("the entry path is valid");
    sources
        .add_module("stdlib/mixing.ln", MIXING)
        .expect("the stdlib path is valid and unique");
    sources
}

fn compile_mixing_with(entry: &str, block_size: usize) -> ModuleCompileOutcome {
    compile_modules(
        &mixing_sources(entry),
        CompileConfig::default(),
        RenderConfig {
            block_size,
            ..RenderConfig::default()
        },
    )
    .expect("the render configuration is valid")
}

fn compile_mixing(entry: &str, block_size: usize) -> linen::CompiledProgram {
    compile_mixing_with(entry, block_size)
        .result
        .expect("the stdlib source set must compile")
}

fn compile_native() -> linen::CompiledProgram {
    compile(NATIVE_ENTRY, RenderConfig::default())
        .expect("the native render configuration is valid")
        .result
        .expect("the native baseline must compile")
}

fn assert_same_primitive_graph_and_resources(
    source: &linen::CompiledProgram,
    native: &linen::CompiledProgram,
) {
    let native_nodes: Vec<_> = native
        .ir
        .nodes
        .iter()
        .map(|node| (node.op.clone(), node.result_type))
        .collect();
    let source_nodes: Vec<_> = source
        .ir
        .nodes
        .iter()
        .map(|node| (node.op.clone(), node.result_type))
        .collect();

    assert_eq!(source_nodes, native_nodes);
    assert_eq!(
        (
            source.bytecode.scalar_register_count,
            source.bytecode.audio_register_count,
            source.bytecode.state_count,
            source.bytecode.output,
        ),
        (
            native.bytecode.scalar_register_count,
            native.bytecode.audio_register_count,
            native.bytecode.state_count,
            native.bytecode.output,
        )
    );
}

fn analytic_sine(frequency: f64, frame: usize) -> f32 {
    let phase = frequency * frame as f64 / 48_000.0;
    ((2.0 * std::f64::consts::PI) * phase).sin() as f32
}

fn variable_partition_values(program: &linen::CompiledProgram, partitions: &[usize]) -> Vec<f32> {
    let channels = program.bytecode.output.channels();
    let frames = program.typed.render.render_samples as usize;
    let mut vm = create_vm(program).expect("verified stdlib bytecode must create a VM");
    let mut block = vec![0.0; program.config.block_size * channels];
    let mut output = Vec::with_capacity(frames * channels);
    let mut frame = 0;
    let mut partition = 0;

    vm.render_into(&mut block[..0])
        .expect("an empty block is a no-op");
    while frame < frames {
        let length = partitions[partition % partitions.len()]
            .min(program.config.block_size)
            .min(frames - frame);
        vm.render_into(&mut block[..length * channels])
            .expect("the variable-partition render must succeed");
        output.extend_from_slice(&block[..length * channels]);
        frame += length;
        partition += 1;
    }
    output
}

#[test]
fn spec_5_13_mixing_gain_and_mix_match_independent_analytic_audio() {
    let program = compile_mixing(ENTRY, 128);
    let actual = common::vm_values(&program);
    assert_eq!(actual.len(), 480_000);

    for (frame, actual) in actual.into_iter().enumerate() {
        let left = analytic_sine(480.0, frame) * 0.25;
        let right = analytic_sine(240.0, frame);
        let expected = left * (1.0 - 0.5) + right * 0.5;
        common::assert_close(actual, expected, frame);
    }
}

#[test]
fn spec_5_14_mixing_dual_paths_preserve_primitive_graph_resources_and_pcm() {
    let native = compile_native();
    let source = compile_mixing(ENTRY, 128);
    assert_same_primitive_graph_and_resources(&source, &native);
    assert_eq!(common::vm_values(&source), common::vm_values(&native));

    let mut source_wav = Vec::new();
    let source_report = render(&source, &mut source_wav).expect("the source render must succeed");
    let mut native_wav = Vec::new();
    let native_report = render(&native, &mut native_wav).expect("the native render must succeed");
    assert_eq!(source_report, native_report);
    assert_eq!(source_wav, native_wav);
}

#[test]
fn spec_4_8_1_mix_balance_boundaries_match_explicit_arithmetic_vectors() {
    for (balance_source, balance) in [
        ("-1", -1.0_f32),
        ("0", 0.0),
        ("0.5", 0.5),
        ("1", 1.0),
        ("2", 2.0),
    ] {
        let entry = format!(
            "use \"stdlib/mixing.ln\" as mixing; let out = mixing.mix(2, 10, {balance_source}); render 1ms;"
        );
        let program = compile_mixing(&entry, 128);
        let expected = 2.0 * (1.0 - balance) + 10.0 * balance;
        assert_eq!(common::vm_values(&program), vec![expected; 48]);
    }
}

#[test]
fn spec_5_13_gain_source_matches_explicit_signed_and_zero_vectors() {
    for (input, amount, expected) in [
        ("2", "0.5", 1.0_f32),
        ("-2", "0.5", -1.0),
        ("0", "0.5", 0.0),
        ("2", "-1", -2.0),
        ("2", "0", 0.0),
        ("2", "2", 4.0),
    ] {
        let entry = format!(
            "use \"stdlib/mixing.ln\" as mixing; let out = mixing.gain({input}, {amount}); render 1ms;"
        );
        let source = compile_mixing(&entry, 128);
        let native_entry = format!("let out = gain({input}, {amount}); render 1ms;");
        let native = compile(
            &native_entry,
            RenderConfig {
                block_size: 128,
                ..RenderConfig::default()
            },
        )
        .expect("the native render configuration is valid")
        .result
        .expect("the native gain vector must compile");

        assert_eq!(common::vm_values(&source), vec![expected; 48]);
        assert_eq!(common::vm_values(&native), vec![expected; 48]);
    }
}

#[test]
fn spec_5_14_mixing_source_calls_share_arguments_and_create_fresh_state() {
    let entry = concat!(
        "use \"stdlib/mixing.ln\" as mixing; ",
        "let shared = sine(480); ",
        "let repeated = mixing.gain(shared, 0.5) + mixing.gain(shared, 0.5); ",
        "let fresh = mixing.gain(sine(480), 0.5) + mixing.gain(sine(480), 0.5); ",
        "let out = mixing.mix(repeated, fresh, sine(240)); render 1ms;"
    );
    let native_entry = concat!(
        "let shared = sine(480); ",
        "let repeated = gain(shared, 0.5) + gain(shared, 0.5); ",
        "let fresh = gain(sine(480), 0.5) + gain(sine(480), 0.5); ",
        "let out = mix(repeated, fresh, sine(240)); render 1ms;"
    );
    let source = compile_mixing(entry, 128);
    let native = compile(native_entry, RenderConfig::default())
        .expect("the native render configuration is valid")
        .result
        .expect("the native stateful baseline must compile");

    assert_same_primitive_graph_and_resources(&source, &native);
    assert_eq!(
        source
            .ir
            .nodes
            .iter()
            .filter(|node| matches!(node.op, NodeOp::Sine(_)))
            .count(),
        4
    );
    assert_eq!(source.bytecode.state_count, 4);

    let actual = common::vm_values(&source);
    assert_eq!(actual, common::vm_values(&native));
    for (frame, actual) in actual.into_iter().enumerate() {
        let shared = analytic_sine(480.0, frame);
        let repeated = shared * 0.5 + shared * 0.5;
        let fresh = analytic_sine(480.0, frame) * 0.5 + analytic_sine(480.0, frame) * 0.5;
        let balance = analytic_sine(240.0, frame);
        let expected = repeated * (1.0 - balance) + fresh * balance;
        common::assert_close(actual, expected, frame);
    }
}

#[test]
fn spec_7_4_mixing_source_preserves_partitions_reset_and_debug_stripping() {
    let expected = common::vm_values(&compile_mixing(ENTRY, 128));
    for block_size in [1, 3, 64, 128, 256] {
        let program = compile_mixing(ENTRY, block_size);
        assert_eq!(
            common::vm_values(&program),
            expected,
            "block size {block_size}"
        );
        common::assert_reset_repeats(&program, &expected);
        assert_eq!(
            variable_partition_values(&program, &[1, 7, 2, 16, 3]),
            expected,
            "variable partitions with maximum block size {block_size}"
        );
    }

    let mut stripped = compile_mixing(ENTRY, 128);
    stripped.bytecode.strip_debug_info();
    assert!(stripped.bytecode.debug_origins.is_none());
    assert_eq!(common::vm_values(&stripped), expected);
}

#[test]
fn spec_6_2_mixing_source_preserves_the_first_nonfinite_output_diagnostic() {
    let entry = concat!(
        "use \"stdlib/mixing.ln\" as mixing; let zero = sine(0); ",
        "let out = mixing.mix(1 / zero, 1, 0.5); render 1ms;"
    );
    let program = compile_mixing(entry, 128);
    let error = render(&program, &mut Vec::new()).expect_err("the NaN output must fail");
    let RenderError::Diagnostic(diagnostic) = error else {
        panic!("the source failure must remain a diagnostic");
    };
    assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(0));
    let needle = "mixing.mix(1 / zero, 1, 0.5)";
    let start = entry.find(needle).expect("the output expression exists");
    let span = diagnostic.primary().span();
    assert_eq!(
        (span.source().index(), span.start(), span.end()),
        (0, start, start + needle.len())
    );

    let native = compile(
        "let zero = sine(0); let out = mix(1 / zero, 1, 0.5); render 1ms;",
        RenderConfig::default(),
    )
    .unwrap()
    .result
    .expect("the native error baseline must compile");
    let native_error = render(&native, &mut Vec::new()).expect_err("native NaN output must fail");
    let RenderError::Diagnostic(native_diagnostic) = native_error else {
        panic!("the native failure must remain a diagnostic");
    };
    assert_eq!(native_diagnostic.code(), diagnostic.code());
    assert_eq!(native_diagnostic.sample_index(), diagnostic.sample_index());
}

#[test]
fn spec_5_14_gain_source_and_native_preserve_nonfinite_errors_across_partitions() {
    for (source_call, native_call) in [
        ("mixing.gain(1 / zero, 0.5)", "gain(1 / zero, 0.5)"),
        ("mixing.gain(1, 1 / zero)", "gain(1, 1 / zero)"),
    ] {
        let entry = format!(
            "use \"stdlib/mixing.ln\" as mixing; let zero = sine(0); let out = {source_call}; render 1ms;"
        );
        let native_entry = format!("let zero = sine(0); let out = {native_call}; render 1ms;");

        for block_size in [1, 3, 64, 128, 256] {
            let source = compile_mixing(&entry, block_size);
            let error = render(&source, &mut Vec::new())
                .expect_err("the nonfinite source gain output must fail");
            let RenderError::Diagnostic(diagnostic) = error else {
                panic!("the source gain failure must remain a diagnostic");
            };
            assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
            assert_eq!(diagnostic.sample_index(), Some(0));
            let start = entry
                .find(source_call)
                .expect("the source gain call exists");
            let span = diagnostic.primary().span();
            assert_eq!(
                (span.source().index(), span.start(), span.end()),
                (0, start, start + source_call.len())
            );

            let native = compile(
                &native_entry,
                RenderConfig {
                    block_size,
                    ..RenderConfig::default()
                },
            )
            .expect("the native render configuration is valid")
            .result
            .expect("the native nonfinite gain baseline must compile");
            let native_error = render(&native, &mut Vec::new())
                .expect_err("the nonfinite native gain output must fail");
            let RenderError::Diagnostic(native_diagnostic) = native_error else {
                panic!("the native gain failure must remain a diagnostic");
            };
            assert_eq!(native_diagnostic.code(), diagnostic.code());
            assert_eq!(native_diagnostic.sample_index(), diagnostic.sample_index());
            let native_start = native_entry
                .find(native_call)
                .expect("the native gain call exists");
            let native_span = native_diagnostic.primary().span();
            assert_eq!(
                (
                    native_span.source().index(),
                    native_span.start(),
                    native_span.end()
                ),
                (0, native_start, native_start + native_call.len())
            );
        }
    }
}

#[test]
fn spec_4_5_builtin_shadowing_preserves_source_order_and_builtin_body_resolution() {
    let source = concat!(
        "let before = sine(480); ",
        "let sine = (input: Sig): Sig => sine(input) * 2; ",
        "let after = sine(480); let out = before + after; render 1ms;"
    );
    let program = compile(source, RenderConfig::default())
        .unwrap()
        .result
        .expect("the shadowing source must compile");
    let TypedTopDecl::Binding(before) = &program.typed.declarations[0] else {
        panic!("the first declaration is a binding");
    };
    assert!(matches!(
        &before.value.kind,
        TypedExprKind::BuiltinCall { .. }
    ));
    let TypedTopDecl::Function(function) = &program.typed.declarations[1] else {
        panic!("the second declaration is the shadowing function");
    };
    let TypedExprKind::Binary { left, .. } = &function.body.kind else {
        panic!("the shadowing body multiplies the builtin result");
    };
    assert!(matches!(&left.kind, TypedExprKind::BuiltinCall { .. }));
    let TypedTopDecl::Binding(after) = &program.typed.declarations[2] else {
        panic!("the third declaration is a binding");
    };
    assert!(matches!(
        &after.value.kind,
        TypedExprKind::FunctionCall { .. }
    ));

    for (frame, actual) in common::vm_values(&program).into_iter().enumerate() {
        let before = analytic_sine(480.0, frame);
        let after = analytic_sine(480.0, frame) * 2.0;
        common::assert_close(actual, before + after, frame);
    }
}

#[test]
fn spec_4_5_shadowing_preserves_duplicate_user_errors_and_builtin_value_names() {
    let duplicate = concat!(
        "let gain = (input: Sig): Sig => input; ",
        "let gain = (input: Sig): Sig => input * 2; let out = 1; render 1ms;"
    );
    let diagnostic = check(duplicate)
        .result
        .expect_err("duplicate user functions must still fail");
    assert_eq!(diagnostic.code(), ErrorCode::DuplicateBinding);
    let first = duplicate.find("gain").expect("the first function exists");
    let second = duplicate.rfind("gain").expect("the second function exists");
    let primary = diagnostic.primary().span();
    assert_eq!(
        (primary.source().index(), primary.start(), primary.end()),
        (0, second, second + 4)
    );
    assert_eq!(diagnostic.secondary().len(), 1);
    let secondary = diagnostic.secondary()[0].span();
    assert_eq!(
        (
            secondary.source().index(),
            secondary.start(),
            secondary.end()
        ),
        (0, first, first + 4)
    );

    let program = compile(
        "let gain = 1; let out = gain; render 1ms;",
        RenderConfig::default(),
    )
    .unwrap()
    .result
    .expect("a value binding may retain a builtin name");
    assert_eq!(common::vm_values(&program), vec![1.0; 48]);
}

#[test]
fn spec_4_14_stdlib_requires_explicit_import_without_replacing_the_builtin_prelude() {
    let entry = "let out = mixing.gain(1, 0.5); render 1ms;";
    let sources = ModuleSourceSet::new("main.ln", entry).expect("the entry path is valid");
    let outcome = compile_modules(&sources, CompileConfig::default(), RenderConfig::default())
        .expect("the render configuration is valid");
    let diagnostic = match outcome.result {
        Err(linen::ModuleCompileError::Diagnostic(diagnostic)) => diagnostic,
        other => panic!("an implicit stdlib alias must fail, got {other:?}"),
    };
    assert_eq!(diagnostic.code(), ErrorCode::UnknownFunction);
    let start = entry.find("mixing").expect("the unknown alias exists");
    let span = diagnostic.primary().span();
    assert_eq!(
        (span.source().index(), span.start(), span.end()),
        (0, start, start + "mixing".len())
    );

    let native = compile(
        "let out = gain(1, 0.5); render 1ms;",
        RenderConfig::default(),
    )
    .unwrap()
    .result
    .expect("the unimported builtin remains available");
    assert_eq!(common::vm_values(&native), vec![0.5; 48]);
}

#[test]
fn spec_5_11_stdlib_repeated_compilation_ignores_supplied_and_unreachable_order() {
    let first = compile_mixing_with(ENTRY, 128);
    let mut second_sources =
        ModuleSourceSet::new("main.ln", ENTRY).expect("the entry path is valid");
    second_sources
        .add_module("unused.ln", "@")
        .expect("the unreachable path is valid");
    second_sources
        .add_module("stdlib/mixing.ln", MIXING)
        .expect("the stdlib path is valid and unique");
    let second = compile_modules(
        &second_sources,
        CompileConfig::default(),
        RenderConfig::default(),
    )
    .expect("the render configuration is valid");
    assert_eq!(first, second);
}
