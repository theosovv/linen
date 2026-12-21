#![allow(dead_code)]

use linen::module::ModuleSourceSet;
use linen::sema::{
    BindingId, BuiltinId, Type, TypedBinding, TypedExpr, TypedExprKind, TypedProgram, TypedRender,
    TypedTopDecl,
};
use linen::syntax::{DurationLiteral, DurationUnit, Identifier, ModuleKind, Program, parse_module};
use linen::{
    CompileConfig, CompiledProgram, ExecutableProgram, ModuleCheckOutcome, ModuleCompileOutcome,
    RenderConfig, SourceMap, SourceSpan, check_modules, compile_executable_modules,
    compile_modules, create_vm,
};

pub fn parse_module_program(source: &str, source_id: linen::SourceId) -> Program {
    let module = parse_module(source, source_id, ModuleKind::Entry)
        .expect("the module fixture should parse");
    Program {
        declarations: module
            .declarations
            .into_iter()
            .map(|declaration| declaration.declaration)
            .collect(),
        render: module.render.expect("the entry has a render declaration"),
        span: module.span,
    }
}

pub fn stdlib_sources(logical_name: &str, source: &str) -> ModuleSourceSet {
    let mut sources = ModuleSourceSet::new(logical_name, source).unwrap();
    for (path, module) in [
        (
            "stdlib/constants.ln",
            include_str!("../../stdlib/constants.ln"),
        ),
        ("stdlib/mixing.ln", include_str!("../../stdlib/mixing.ln")),
        ("stdlib/events.ln", include_str!("../../stdlib/events.ln")),
        ("stdlib/notes.ln", include_str!("../../stdlib/notes.ln")),
        (
            "stdlib/automation.ln",
            include_str!("../../stdlib/automation.ln"),
        ),
        (
            "stdlib/sequencers.ln",
            include_str!("../../stdlib/sequencers.ln"),
        ),
        (
            "stdlib/oscillators.ln",
            include_str!("../../stdlib/oscillators.ln"),
        ),
        ("stdlib/filters.ln", include_str!("../../stdlib/filters.ln")),
        (
            "stdlib/envelopes.ln",
            include_str!("../../stdlib/envelopes.ln"),
        ),
        ("stdlib/random.ln", include_str!("../../stdlib/random.ln")),
    ] {
        sources.add_module(path, module).unwrap();
    }
    sources
}

pub fn compile_with_stdlib_config(
    logical_name: &str,
    source: &str,
    config: CompileConfig,
    render_config: RenderConfig,
) -> ModuleCompileOutcome {
    compile_modules(&stdlib_sources(logical_name, source), config, render_config)
        .expect("the test render config is valid")
}

pub fn compile_with_stdlib(source: &str, render_config: RenderConfig) -> ModuleCompileOutcome {
    compile_with_stdlib_config("input.ln", source, CompileConfig::default(), render_config)
}

pub fn check_with_stdlib(source: &str) -> ModuleCheckOutcome {
    check_modules(
        &stdlib_sources("input.ln", source),
        CompileConfig::default(),
    )
}

pub fn compile_executable_with_stdlib(
    source: &str,
    render_config: RenderConfig,
) -> ModuleCompileOutcome<ExecutableProgram> {
    compile_executable_modules(
        &stdlib_sources("input.ln", source),
        CompileConfig::default(),
        render_config,
    )
    .expect("the test render config is valid")
}

pub fn compile_program(source: &str, block_size: usize) -> CompiledProgram {
    compile_with_stdlib(
        source,
        RenderConfig {
            block_size,
            ..RenderConfig::default()
        },
    )
    .result
    .expect("the source should compile")
}

pub fn span() -> SourceSpan {
    let mut sources = SourceMap::new();
    let source = sources.add_source("stage-05-test.ln", "");
    SourceSpan::empty(source, 0)
}

pub fn number(value: f64) -> TypedExpr {
    TypedExpr {
        kind: TypedExprKind::Number(value),
        ty: Type::Float,
        span: span(),
    }
}

pub fn lift(value: TypedExpr) -> TypedExpr {
    TypedExpr {
        kind: TypedExprKind::LiftFloatToSig(Box::new(value)),
        ty: Type::Sig,
        span: span(),
    }
}

pub fn builtin(builtin: BuiltinId, arguments: Vec<TypedExpr>, ty: Type) -> TypedExpr {
    let name = linen::sema::builtin_descriptor(builtin)
        .expect("the test builtin must exist")
        .name;
    TypedExpr {
        kind: TypedExprKind::BuiltinCall {
            builtin,
            callee: Identifier::new(name, span()),
            arguments,
        },
        ty,
        span: span(),
    }
}

pub fn typed_program(value: TypedExpr, frames: u64) -> TypedProgram {
    let id = BindingId::new(0);
    TypedProgram {
        declarations: vec![TypedTopDecl::Binding(TypedBinding {
            id,
            name: Identifier::new("out", span()),
            annotation: None,
            value,
            span: span(),
        })],
        output: id,
        render: TypedRender {
            duration: DurationLiteral {
                value: 1.0,
                unit: DurationUnit::Milliseconds,
                span: span(),
            },
            duration_seconds: 0.001,
            render_samples: frames,
            span: span(),
        },
        span: span(),
    }
}

pub fn assert_bitwise(actual: &[f32], expected: &[f32]) {
    assert_eq!(actual.len(), expected.len());
    for (index, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "sample {index}: actual {actual:?}, expected {expected:?}"
        );
    }
}

pub fn assert_close(actual: f32, expected: f32, sample_index: usize) {
    let tolerance = 2e-5 + 2e-5 * expected.abs();
    assert!(
        (actual - expected).abs() <= tolerance,
        "sample {sample_index}: actual {actual}, expected {expected}, tolerance {tolerance}"
    );
}

pub fn assert_primary(source: &str, diagnostic: &linen::Diagnostic, needle: &str) {
    let start = source
        .find(needle)
        .expect("the expected primary text exists");
    assert_eq!(
        (
            diagnostic.primary().span().start(),
            diagnostic.primary().span().end()
        ),
        (start, start + needle.len())
    );
}

pub fn vm_values(program: &CompiledProgram) -> Vec<f32> {
    let channels = program.bytecode.output.channels();
    let frames = program.typed.render.render_samples as usize;
    let target_values = frames * channels;
    let mut vm = create_vm(program).expect("verified bytecode must create a VM");
    let mut values = Vec::with_capacity(target_values);
    let mut scratch = vec![0.0; program.config.block_size * channels];

    while values.len() < target_values {
        let remaining_frames = (target_values - values.len()) / channels;
        let frames = remaining_frames.min(program.config.block_size);
        let length = frames * channels;
        vm.render_into(&mut scratch[..length])
            .expect("the stage 5 render must succeed");
        values.extend_from_slice(&scratch[..length]);
    }

    values
}

pub fn assert_reset_repeats(program: &CompiledProgram, expected: &[f32]) {
    let channels = program.bytecode.output.channels();
    let block_values = program.config.block_size * channels;
    let mut vm = create_vm(program).expect("verified bytecode must create a VM");
    let mut first = vec![0.0; expected.len()];
    for block in first.chunks_mut(block_values) {
        vm.render_into(block)
            .expect("the first render must succeed");
    }
    assert_eq!(first, expected);

    vm.reset();

    let mut second = vec![0.0; expected.len()];
    for block in second.chunks_mut(block_values) {
        vm.render_into(block)
            .expect("the render after reset must succeed");
    }
    assert_eq!(second, expected);
}
