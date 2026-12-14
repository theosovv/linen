mod common;
#[path = "../test-support/reference/structured.rs"]
mod structured_reference;

use linen::ir::NodeOp;
use linen::module::ModuleSourceSet;
use linen::sema::{
    FieldId, PatternLimits, SymbolStorage, Type, TypeId, TypedExprKind, TypedFieldDecl,
    TypedTypeDecl, TypedTypeDeclKind, TypedVariantDecl, VariantId,
};
use linen::syntax::{
    Expr, ExprKind, FieldPattern, Identifier, MatchArm, ParserConfig, Pattern, PatternKind,
    TopDecl, TypeAnnotation, TypeDeclKind, TypeName, parse, parse_with_config,
};
use linen::{
    CompileConfig, CompiledProgram, Diagnostic, ErrorCode, ModuleCompileError,
    ModuleCompileError as CompileError, ModuleCompileOutcome,
    ModuleCompileOutcome as CompileOutcome, RenderConfig, RenderError, SourceId, SourceMap,
    SourceSpan, compile_modules, render,
};

const SINGLE: &str = include_str!("../fixtures/valid/stage-07b-structured-single.ln");
const ENTRY: &str = include_str!("../fixtures/valid/stage-07b/main.ln");
const MODEL: &str = include_str!("../fixtures/valid/stage-07b/lib/model.ln");
const LEVELS: &str = include_str!("../fixtures/valid/stage-07b/lib/levels.ln");

macro_rules! oscillator_source {
    ($body:literal) => {
        concat!("use \"stdlib/oscillators.ln\" as oscillators;\n\n", $body)
    };
}

fn source_id() -> SourceId {
    let mut sources = SourceMap::new();
    sources.add_source("structured.ln", "")
}

fn span(source: SourceId, start: usize, end: usize) -> SourceSpan {
    SourceSpan::new(source, start, end).expect("the test span is valid")
}

fn identifier(name: &str) -> Identifier {
    Identifier::new(name, SourceSpan::empty(source_id(), 0))
}

fn compile_with(source: &str, config: CompileConfig, block_size: usize) -> CompileOutcome {
    common::compile_with_stdlib_config(
        "structured.ln",
        source,
        config,
        RenderConfig {
            block_size,
            ..RenderConfig::default()
        },
    )
}

fn compile_ok(source: &str) -> CompiledProgram {
    compile_with(source, CompileConfig::default(), 128)
        .result
        .expect("the structured source should compile")
}

fn source_error(source: &str) -> Diagnostic {
    source_error_with(source, CompileConfig::default())
}

fn source_error_with(source: &str, config: CompileConfig) -> Diagnostic {
    match compile_with(source, config, 128).result {
        Err(CompileError::Diagnostic(diagnostic)) => diagnostic,
        other => panic!("expected a structured source diagnostic, got {other:?}"),
    }
}

fn module_sources(reverse: bool) -> ModuleSourceSet {
    let mut sources = common::stdlib_sources("main.ln", ENTRY);
    let modules = if reverse {
        [("lib/model.ln", MODEL), ("lib/levels.ln", LEVELS)]
    } else {
        [("lib/levels.ln", LEVELS), ("lib/model.ln", MODEL)]
    };
    for (path, source) in modules {
        sources
            .add_module(path, source)
            .expect("the module path is valid and unique");
    }
    sources
}

fn compile_modules_with(
    sources: &ModuleSourceSet,
    config: CompileConfig,
    block_size: usize,
) -> ModuleCompileOutcome {
    compile_modules(
        sources,
        config,
        RenderConfig {
            block_size,
            ..RenderConfig::default()
        },
    )
    .expect("the module render configuration is valid")
}

fn compile_modules_ok(sources: &ModuleSourceSet, block_size: usize) -> CompiledProgram {
    compile_modules_with(sources, CompileConfig::default(), block_size)
        .result
        .expect("the structured module source set should compile")
}

fn module_error(sources: &ModuleSourceSet) -> Diagnostic {
    match compile_modules_with(sources, CompileConfig::default(), 128).result {
        Err(ModuleCompileError::Diagnostic(diagnostic)) => diagnostic,
        other => panic!("expected a structured module diagnostic, got {other:?}"),
    }
}

fn one_module(entry: &str, library: &str) -> ModuleSourceSet {
    let mut sources = common::stdlib_sources("main.ln", entry);
    sources
        .add_module("lib.ln", library)
        .expect("the library path is valid");
    sources
}

fn assert_sine_frequency_primary(diagnostic: &Diagnostic) {
    let module = include_str!("../stdlib/oscillators.ln");
    let start = module.find("sin64(phase(freq)").unwrap() + "sin64(phase(".len();
    assert_primary_at(diagnostic, 1, start, "freq".len());
}

fn assert_random_seed_primary(diagnostic: &Diagnostic) {
    let module = include_str!("../stdlib/random.ln");
    let start = module.find("u64(seed)").unwrap() + "u64(".len();
    assert_primary_at(diagnostic, 1, start, "seed".len());
}

fn assert_primary_at(diagnostic: &Diagnostic, source_index: usize, start: usize, length: usize) {
    assert_eq!(diagnostic.primary().span().source().index(), source_index);
    assert_eq!(
        (
            diagnostic.primary().span().start(),
            diagnostic.primary().span().end()
        ),
        (start, start + length)
    );
}

fn assert_audio(actual: &[f32], expected: &[f32]) {
    assert_eq!(actual.len(), expected.len());
    for (index, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        common::assert_close(*actual, *expected, index);
    }
}

fn sine(frequency: f64, frames: usize) -> Vec<f32> {
    (0..frames)
        .map(|index| (std::f64::consts::TAU * frequency * index as f64 / 48_000.0).sin() as f32)
        .collect()
}

#[test]
fn spec_10_1_pattern_limits_have_explicit_defaults() {
    assert_eq!(
        PatternLimits::default(),
        PatternLimits {
            max_analysis_steps: 100_000,
        }
    );
    assert_eq!(CompileConfig::default().patterns, PatternLimits::default());
}

#[test]
fn spec_5_18_nominal_ids_and_symbol_storage_are_deterministic() {
    let source = source_id();
    let annotation = TypeAnnotation {
        kind: TypeName::Float,
        span: SourceSpan::empty(source, 0),
    };
    let field = TypedFieldDecl {
        id: FieldId::new(0),
        name: Identifier::new("frequency", SourceSpan::empty(source, 0)),
        annotation,
        ty: Type::Float,
        span: SourceSpan::empty(source, 0),
    };
    let record = TypedTypeDecl {
        id: TypeId::new(0),
        name: Identifier::new("Operator", SourceSpan::empty(source, 0)),
        kind: TypedTypeDeclKind::Record(vec![field.clone()]),
        span: SourceSpan::empty(source, 0),
    };
    let variant = TypedVariantDecl {
        id: VariantId::new(0),
        parent: TypeId::new(1),
        name: Identifier::new("Stack", SourceSpan::empty(source, 0)),
        fields: None,
        span: SourceSpan::empty(source, 0),
    };
    let algorithm = TypedTypeDecl {
        id: TypeId::new(1),
        name: Identifier::new("Algorithm", SourceSpan::empty(source, 0)),
        kind: TypedTypeDeclKind::Variant(vec![variant.clone()]),
        span: SourceSpan::empty(source, 0),
    };

    let mut symbols = SymbolStorage::new();
    symbols.define_field(field.clone());
    symbols.define_type(record.clone());
    symbols.define_type(algorithm.clone());
    symbols.define_variant(variant.clone());

    assert_eq!(symbols.get_type(record.id), Some(&record));
    assert_eq!(symbols.get_type(algorithm.id), Some(&algorithm));
    assert_eq!(symbols.get_variant(variant.id), Some(&variant));
    assert_eq!(symbols.get_field(field.id), Some(&field));
    assert_eq!(symbols.type_len(), 2);
    assert_eq!(symbols.variant_len(), 1);
    assert_eq!(symbols.field_len(), 1);
    assert_ne!(Type::Record(TypeId::new(0)), Type::Record(TypeId::new(1)));
    assert!(!symbols.is_empty());
}

#[test]
fn spec_10_1_structured_ast_stores_checked_constructor_and_match_heights() {
    let inner = Pattern::new(
        PatternKind::Constructor {
            path: identifier("Pulse"),
            fields: None,
        },
        SourceSpan::empty(source_id(), 0),
    );
    let outer = Pattern::new(
        PatternKind::Constructor {
            path: identifier("Wrap"),
            fields: Some(vec![FieldPattern {
                name: identifier("inner"),
                pattern: inner,
                span: SourceSpan::empty(source_id(), 0),
            }]),
        },
        SourceSpan::empty(source_id(), 0),
    );
    assert_eq!(outer.depth(), 2);

    let matched = Expr::new(
        ExprKind::Match {
            scrutinee: Box::new(Expr::new(
                ExprKind::Identifier(identifier("value")),
                SourceSpan::empty(source_id(), 0),
            )),
            arms: vec![MatchArm {
                pattern: outer,
                body: Expr::new(ExprKind::Number(1.0), SourceSpan::empty(source_id(), 0)),
                span: SourceSpan::empty(source_id(), 0),
            }],
        },
        SourceSpan::empty(source_id(), 0),
    );
    assert_eq!(matched.depth(), 3);
}

#[test]
fn adr_0023_stack_parallel_reference_has_fixed_initial_vectors() {
    let actual = structured_reference::stack_parallel(2, 48_000);
    assert_eq!(actual[0], 0.0);

    let serial = (std::f64::consts::TAU * 0.01).sin() as f32 * 0.25;
    let parallel = (std::f64::consts::TAU * 0.01).sin() as f32 * 0.25
        + (std::f64::consts::TAU * 0.005).sin() as f32 * 0.1;
    common::assert_close(actual[1], serial + parallel, 1);
}

#[test]
fn spec_4_6_type_parser_builds_variant_declarations_and_exact_spans() {
    let id = source_id();
    let program = common::parse_module_program(SINGLE, id);
    let TopDecl::Type(declaration) = &program.declarations[0] else {
        panic!("the first declaration must be a type");
    };
    assert_eq!(declaration.name.name, "Wave");
    let start = SINGLE.find("type Wave").unwrap();
    assert_eq!(
        declaration.span,
        span(
            id,
            start,
            start + SINGLE[start..].find(';').expect("type semicolon") + 1
        )
    );
    let TypeDeclKind::Variant(variants) = &declaration.kind else {
        panic!("Wave must be a variant type");
    };
    assert_eq!(
        variants
            .iter()
            .map(|variant| variant.name.name.as_str())
            .collect::<Vec<_>>(),
        ["Sine", "Saw", "Pulse"]
    );
    assert!(variants[0].fields.is_none());
    let fields = variants[2].fields.as_ref().expect("Pulse has a payload");
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].name.name, "duty");
    assert_eq!(fields[0].annotation.kind, TypeName::Float);
    assert!(fields[0].annotation.span.source().eq(&id));
}

#[test]
fn spec_4_6_constructor_parser_preserves_paths_fields_and_spans() {
    let source = "let out = Thing { value: 1 + 2, }; render 1ms;";
    let id = source_id();
    let program = parse(source, id).expect("constructor syntax should parse");
    let expression = &program.bindings()[0].value;
    let ExprKind::Constructor { path, fields } = &expression.kind else {
        panic!("the output must be a constructor expression");
    };
    assert_eq!(path.name, "Thing");
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].name.name, "value");
    assert!(matches!(fields[0].value.kind, ExprKind::Binary { .. }));
    assert_eq!(
        expression.span,
        span(id, 10, source.find('}').expect("constructor brace") + 1)
    );
    let field_start = source.find("value:").expect("field name");
    assert_eq!(
        fields[0].span,
        span(id, field_start, field_start + "value: 1 + 2".len())
    );
}

#[test]
fn spec_4_6_match_parser_builds_patterns_arms_and_shorthand() {
    let source = "let out = match value { | _ => 1, }; render 1ms;";
    let id = source_id();
    let program = parse(source, id).expect("match syntax should parse");
    let expression = &program.bindings()[0].value;
    let ExprKind::Match { scrutinee, arms } = &expression.kind else {
        panic!("the output must be a match expression");
    };
    assert!(matches!(scrutinee.kind, ExprKind::Identifier(_)));
    assert_eq!(arms.len(), 1);
    assert!(matches!(arms[0].pattern.kind, PatternKind::Wildcard));
    let arm_start = source.find('|').expect("arm pipe");
    assert_eq!(
        arms[0].span,
        span(id, arm_start, arm_start + "| _ => 1".len())
    );
    assert_eq!(expression.span, span(id, 10, 35));

    let program = common::parse_module_program(SINGLE, id);
    let output = program
        .bindings()
        .into_iter()
        .find(|binding| binding.name.name == "out")
        .expect("the fixture has an output");
    let ExprKind::Match { arms, .. } = &output.value.kind else {
        panic!("the fixture output must be a match");
    };
    let PatternKind::Constructor { path, fields } = &arms[2].pattern.kind else {
        panic!("the third arm must be a Pulse constructor pattern");
    };
    assert_eq!(path.name, "Pulse");
    let fields = fields.as_ref().expect("Pulse has payload patterns");
    assert_eq!(fields[0].name.name, "duty");
    assert!(matches!(
        &fields[0].pattern.kind,
        PatternKind::Binding(binding) if binding.name == "duty"
    ));
}

#[test]
fn spec_4_6_structured_parser_rejects_invalid_names_and_rest_patterns() {
    for source in [
        "type wave = {}; let out = 1; render 1ms;",
        "type Wave = | sine; let out = 1; render 1ms;",
        "type Wave = | Sine { value: Float }; let out = match Sine { value: 1 } { | Sine { value } => value, }; render 1ms;",
        "type Wave = | Sine { value: Float }; let out = match Sine { | Sine { .. } => 1, }; render 1ms;",
    ] {
        let diagnostic = parse(source, source_id()).expect_err("malformed structured syntax");
        assert_eq!(diagnostic.code(), ErrorCode::UnexpectedToken);
        assert_eq!(diagnostic.primary().span().source().index(), 0);
    }
}

#[test]
fn spec_4_6_nested_qualified_patterns_and_empty_match_have_exact_ast_spans() {
    let source =
        "let out = match value { | lib.Wrap { inner: Pulse { duty } } => duty, }; render 1ms;";
    let id = source_id();
    let program = parse(source, id).expect("nested qualified patterns should parse");
    let expression = &program.bindings()[0].value;
    let ExprKind::Match { scrutinee, arms } = &expression.kind else {
        panic!("output must be a match expression");
    };
    assert!(matches!(scrutinee.kind, ExprKind::Identifier(_)));
    assert_eq!(arms.len(), 1);

    let PatternKind::Constructor {
        path,
        fields: outer_fields,
    } = &arms[0].pattern.kind
    else {
        panic!("outer pattern must be a constructor");
    };
    assert_eq!(path.name, "Wrap");
    assert_eq!(
        path.namespace.as_deref().map(|name| name.name.as_str()),
        Some("lib")
    );
    let outer_fields = outer_fields.as_ref().expect("outer payload");
    assert_eq!(outer_fields.len(), 1);
    assert_eq!(outer_fields[0].name.name, "inner");

    let PatternKind::Constructor {
        path: inner_path,
        fields: inner_fields,
    } = &outer_fields[0].pattern.kind
    else {
        panic!("inner pattern must be a constructor");
    };
    assert_eq!(inner_path.name, "Pulse");
    let inner_fields = inner_fields.as_ref().expect("inner payload");
    let PatternKind::Binding(binding) = &inner_fields[0].pattern.kind else {
        panic!("shorthand must create a binding");
    };
    assert_eq!(binding.name, "duty");
    assert_eq!(binding.span, inner_fields[0].name.span);
    assert_eq!(arms[0].pattern.depth(), 2);
    assert_eq!(expression.depth(), 3);

    let outer_pattern = "lib.Wrap { inner: Pulse { duty } }";
    let outer_start = source.find(outer_pattern).expect("outer pattern");
    assert_eq!(
        arms[0].pattern.span,
        span(id, outer_start, outer_start + outer_pattern.len())
    );
    assert_eq!(
        outer_fields[0].span,
        span(
            id,
            source.find("inner:").expect("outer field"),
            source.find("inner:").expect("outer field") + "inner: Pulse { duty }".len(),
        )
    );
    let inner_pattern = "Pulse { duty }";
    let inner_start = source.find(inner_pattern).expect("inner pattern");
    assert_eq!(
        inner_path.span,
        span(id, inner_start, inner_start + "Pulse".len())
    );
    assert_eq!(
        outer_fields[0].pattern.span,
        span(id, inner_start, inner_start + inner_pattern.len())
    );
    let arm_text = "| lib.Wrap { inner: Pulse { duty } } => duty";
    let arm_start = source.find(arm_text).expect("arm text");
    assert_eq!(
        arms[0].span,
        span(id, arm_start, arm_start + arm_text.len())
    );

    let empty = parse("let out = match value {}; render 1ms;", id).expect("empty match");
    let ExprKind::Match { arms, .. } = &empty.bindings()[0].value.kind else {
        panic!("empty match must remain an expression");
    };
    assert!(arms.is_empty());

    let comma_free = parse(
        "let out = match value { | _ => 1 | _ => 2 }; render 1ms;",
        id,
    )
    .expect("commas between arms are optional");
    let ExprKind::Match { arms, .. } = &comma_free.bindings()[0].value.kind else {
        panic!("comma-free match must remain an expression");
    };
    assert_eq!(arms.len(), 2);
}

#[test]
fn spec_4_6_match_scrutinee_allows_constructors_in_nested_delimiters() {
    for source in [
        "let out = match (Pulse { duty: 0.5 }) { | _ => 1, }; render 1ms;",
        "let out = match choose(Pulse { duty: 0.5 }) { | _ => 1, }; render 1ms;",
        "let out = match { let value = Pulse { duty: 0.5 }; value } { | _ => 1, }; render 1ms;",
    ] {
        let program = parse(source, source_id()).expect("nested constructor should parse");
        assert!(matches!(
            program.bindings()[0].value.kind,
            ExprKind::Match { .. }
        ));
    }
}

#[test]
fn spec_4_6_structured_malformed_inputs_have_exact_codes_and_spans() {
    for (source, code, start, length) in [
        (
            "type wave = {}; let out = 1; render 1ms;",
            ErrorCode::UnexpectedToken,
            5,
            4,
        ),
        (
            "type Wave = | sine; let out = 1; render 1ms;",
            ErrorCode::UnexpectedToken,
            14,
            4,
        ),
        (
            "type Wave = | ; let out = 1; render 1ms;",
            ErrorCode::UnexpectedToken,
            14,
            1,
        ),
        (
            "type Wave = { duty Float }; let out = 1; render 1ms;",
            ErrorCode::UnexpectedToken,
            19,
            5,
        ),
        (
            "let out = Thing { duty }; render 1ms;",
            ErrorCode::UnexpectedToken,
            23,
            1,
        ),
        (
            "let out = match value { | _ 1, }; render 1ms;",
            ErrorCode::UnexpectedToken,
            28,
            1,
        ),
        (
            "let out = match value { | value {} => 1, }; render 1ms;",
            ErrorCode::UnexpectedToken,
            26,
            5,
        ),
        (
            "let out = match value { | lib.value => 1, }; render 1ms;",
            ErrorCode::UnexpectedToken,
            26,
            9,
        ),
    ] {
        let diagnostic = parse(source, source_id()).expect_err("malformed structured syntax");
        assert_eq!(diagnostic.code(), code, "source: {source}");
        assert_primary_at(&diagnostic, 0, start, length);
    }

    let duplicate_comma = "type Wave = { duty: Float,, }; let out = 1; render 1ms;";
    let diagnostic = parse(duplicate_comma, source_id()).expect_err("duplicate comma");
    assert_eq!(diagnostic.code(), ErrorCode::UnexpectedToken);
    let start = duplicate_comma.rfind(',').expect("second comma");
    assert_primary_at(&diagnostic, 0, start, 1);

    let rest = "let out = match value { | Sine { .. } => 1, }; render 1ms;";
    let diagnostic = parse(rest, source_id()).expect_err("rest patterns are not supported");
    assert_eq!(diagnostic.code(), ErrorCode::UnexpectedToken);
    let start = rest.find("..").expect("rest dots");
    assert_primary_at(&diagnostic, 0, start, 1);

    let missing_semicolon = "type Wave = | Sine";
    let diagnostic = parse(missing_semicolon, source_id()).expect_err("missing semicolon");
    assert_eq!(diagnostic.code(), ErrorCode::MissingSemicolon);
    assert_primary_at(&diagnostic, 0, missing_semicolon.len(), 0);
}

#[test]
fn spec_6_2_unknown_named_type_is_e2300_on_the_type_path() {
    let source = oscillator_source!(
        "let run = (wave: Missing): Sig => oscillators.sine(1); let out = run(Sine); render 1ms;"
    );
    let diagnostic = source_error(source);
    assert_eq!(diagnostic.code(), ErrorCode::UnknownType);
    common::assert_primary(source, &diagnostic, "Missing");
    assert_eq!(diagnostic.sample_index(), None);
}

#[test]
fn spec_6_2_record_shape_diagnostics_have_exact_codes_and_spans() {
    let prefix = "type Operator = { frequency: Float, level: Sig }; ";
    let unknown = format!(
        "{prefix}let config = Operator {{ frequency: 480, level: 0.2, extra: 1 }}; let out = 1; render 1ms;"
    );
    let diagnostic = source_error(&unknown);
    assert_eq!(diagnostic.code(), ErrorCode::UnknownField);
    common::assert_primary(&unknown, &diagnostic, "extra");

    let missing =
        format!("{prefix}let config = Operator {{ frequency: 480 }}; let out = 1; render 1ms;");
    let diagnostic = source_error(&missing);
    assert_eq!(diagnostic.code(), ErrorCode::MissingField);
    let constructor = missing.rfind("Operator").expect("constructor path");
    assert_primary_at(&diagnostic, 0, constructor, "Operator".len());
    assert_eq!(diagnostic.secondary().len(), 1);
    assert_eq!(diagnostic.secondary()[0].span().source().index(), 0);

    let duplicate = format!(
        "{prefix}let config = Operator {{ frequency: 480, frequency: 960, level: 0.2 }}; let out = 1; render 1ms;"
    );
    let diagnostic = source_error(&duplicate);
    assert_eq!(diagnostic.code(), ErrorCode::DuplicateField);
    let second = duplicate.rfind("frequency").expect("second field");
    assert_primary_at(&diagnostic, 0, second, "frequency".len());
    assert_eq!(diagnostic.secondary().len(), 1);

    let projection = format!(
        "{prefix}let config = Operator {{ frequency: 480, level: 0.2 }}; let out = config.extra; render 1ms;"
    );
    let diagnostic = source_error(&projection);
    assert_eq!(diagnostic.code(), ErrorCode::UnknownField);
    common::assert_primary(&projection, &diagnostic, "extra");
}

#[test]
fn spec_4_6_duplicate_type_variant_and_pattern_bindings_use_e2000() {
    let source = "type Wave = | Sine; type Wave = | Saw; let out = 1; render 1ms;";
    let diagnostic = source_error(source);
    assert_eq!(diagnostic.code(), ErrorCode::DuplicateBinding);
    let second = source.rfind("Wave").expect("second type");
    assert_primary_at(&diagnostic, 0, second, 4);

    let source = "type Wave = | Sine | Sine; let out = 1; render 1ms;";
    let diagnostic = source_error(source);
    assert_eq!(diagnostic.code(), ErrorCode::DuplicateBinding);
    let second = source.rfind("Sine").expect("second constructor");
    assert_primary_at(&diagnostic, 0, second, 4);

    let source = "type Wave = | Pair { left: Float, right: Float }; let wave = Pair { left: 1, right: 2 }; let out = match wave { | Pair { left: same, right: same } => same, }; render 1ms;";
    let diagnostic = source_error(source);
    assert_eq!(diagnostic.code(), ErrorCode::DuplicateBinding);
    let first = source.find("same").expect("first pattern binding");
    let second = source[first + 4..]
        .find("same")
        .map(|offset| first + 4 + offset)
        .expect("second pattern binding");
    assert_primary_at(&diagnostic, 0, second, 4);
}

#[test]
fn spec_4_6_private_types_in_exported_signatures_are_e2203() {
    let library = "use \"stdlib/oscillators.ln\" as oscillators; type Hidden = { value: Float }; export let run = (value: Hidden): Sig => oscillators.sine(1);";
    let entry = "use \"lib.ln\" as lib; let out = 1; render 1ms;";
    let diagnostic = module_error(&one_module(entry, library));
    assert_eq!(diagnostic.code(), ErrorCode::PrivateModuleMember);
    let annotation = library.rfind("Hidden").expect("private annotation");
    assert_primary_at(&diagnostic, 1, annotation, "Hidden".len());
    assert_eq!(diagnostic.secondary().len(), 1);
    assert_eq!(diagnostic.secondary()[0].span().source().index(), 1);
    let declaration = library.find("Hidden").unwrap();
    assert_eq!(diagnostic.secondary()[0].span().start(), declaration);
}

#[test]
fn spec_4_6_private_qualified_constructor_is_e2203_across_sources() {
    let library = "type Wave = | Sine; export let value: Float = 1;";
    let entry = "use \"lib.ln\" as lib; let out = lib.Sine; render 1ms;";
    let diagnostic = module_error(&one_module(entry, library));
    assert_eq!(diagnostic.code(), ErrorCode::PrivateModuleMember);
    common::assert_primary(entry, &diagnostic, "lib.Sine");
    assert_eq!(diagnostic.primary().span().source().index(), 0);
    assert_eq!(diagnostic.secondary()[0].span().source().index(), 1);
}

#[test]
fn spec_4_6_non_exhaustive_match_has_e2301_and_full_match_span() {
    let source = include_str!("../fixtures/invalid/stage-07b-non-exhaustive.ln");
    let diagnostic = source_error(source);
    assert_eq!(diagnostic.code(), ErrorCode::NonExhaustiveMatch);
    let start = source.find("match").expect("match keyword");
    let end = source.rfind('}').expect("match closing brace") + 1;
    assert_primary_at(&diagnostic, 0, start, end - start);
    assert!(!diagnostic.notes().is_empty());
}

#[test]
fn spec_4_6_unreachable_pattern_has_e2302_and_pattern_span() {
    let source = include_str!("../fixtures/invalid/stage-07b-unreachable-pattern.ln");
    let diagnostic = source_error(source);
    assert_eq!(diagnostic.code(), ErrorCode::UnreachablePattern);
    let start = source.rfind("Saw").expect("unreachable constructor");
    assert_primary_at(&diagnostic, 0, start, 3);
}

#[test]
fn spec_4_6_nested_patterns_have_independent_exhaustiveness_vectors() {
    let prefix = "type Inner = | A | B; type Outer = | Wrap { inner: Inner }; let value = Wrap { inner: A }; ";
    let complete = format!(
        "{prefix}let out = match value {{ | Wrap {{ inner: A }} => 0, | Wrap {{ inner: B }} => 1, }}; render 1ms;"
    );
    let program = compile_ok(&complete);
    assert_eq!(common::vm_values(&program), vec![0.0; 48]);

    let missing =
        format!("{prefix}let out = match value {{ | Wrap {{ inner: A }} => 0, }}; render 1ms;");
    let diagnostic = source_error(&missing);
    assert_eq!(diagnostic.code(), ErrorCode::NonExhaustiveMatch);
}

#[test]
fn spec_4_6_match_result_promotion_and_mismatch_are_explicit() {
    let source = oscillator_source!(
        "type Wave = | Sine | Saw; let wave = Sine; let out = match wave { | Sine => 0, | Saw => oscillators.sine(480), }; render 1ms;"
    );
    let program = compile_ok(source);
    let output = program
        .typed
        .bindings()
        .into_iter()
        .find(|binding| binding.name.name == "out")
        .expect("typed output");
    let TypedExprKind::Match { arms, .. } = &output.value.kind else {
        panic!("output must remain a typed match");
    };
    assert!(matches!(
        arms[0].body.kind,
        TypedExprKind::LiftFloatToSig(_)
    ));
    assert!(matches!(
        arms[1].body.kind,
        TypedExprKind::FunctionCall { .. }
    ));

    let mismatch = oscillator_source!(
        "type Wave = | Sine | Saw; let wave = Sine; let out = match wave { | Sine => wave, | Saw => oscillators.sine(480), }; render 1ms;"
    );
    let diagnostic = source_error(mismatch);
    assert_eq!(diagnostic.code(), ErrorCode::TypeMismatch);
    common::assert_primary(mismatch, &diagnostic, "oscillators.sine(480)");
    assert_eq!(diagnostic.secondary().len(), 1);
}

#[test]
fn spec_4_6_runtime_signal_scrutinee_is_rejected_as_type_mismatch() {
    let source =
        oscillator_source!("let out = match oscillators.sine(1) { | _ => 0, }; render 1ms;");
    let diagnostic = source_error(source);
    assert_eq!(diagnostic.code(), ErrorCode::TypeMismatch);
    common::assert_primary(source, &diagnostic, "oscillators.sine(1)");
}

#[test]
fn spec_4_6_only_selected_arm_creates_nodes_state_and_runtime_errors() {
    let source = oscillator_source!(
        "type Choice = | Chosen | Other; let choice = Chosen; let zero = oscillators.sine(0); let out = match choice { | Chosen => oscillators.sine(480), | Other => oscillators.sine(1 / zero), }; render 1ms;"
    );
    let program = compile_ok(source);
    assert_eq!(
        program
            .ir
            .nodes
            .iter()
            .filter(|node| matches!(node.op, NodeOp::Phase(_)))
            .count(),
        2
    );
    assert_audio(&common::vm_values(&program), &sine(480.0, 48));
}

#[test]
fn spec_4_6_match_scrutinee_preserves_eager_unused_signal_fields() {
    let source = oscillator_source!(
        "type Config = { level: Sig }; let zero = oscillators.sine(0); let config = Config { level: oscillators.sine(1 / zero) }; let out = match config { | Config { level: _ } => 1, }; render 1ms;"
    );
    let program = compile_ok(source);
    let error = render(&program, &mut Vec::new()).expect_err("the unused field must remain eager");
    let RenderError::Diagnostic(diagnostic) = error else {
        panic!("the field failure must be a source runtime diagnostic");
    };
    assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(0));
    assert_sine_frequency_primary(&diagnostic);
}

#[test]
fn spec_4_6_structured_function_calls_keep_fresh_selected_state() {
    let source = oscillator_source!(
        "type Choice = | One; let choose = (choice: Choice): Sig => match choice { | One => oscillators.sine(480), }; let out = choose(One) + choose(One); render 1ms;"
    );
    let program = compile_ok(source);
    assert_eq!(
        program
            .ir
            .nodes
            .iter()
            .filter(|node| matches!(node.op, NodeOp::Phase(_)))
            .count(),
        2
    );
    let expected: Vec<_> = sine(480.0, 48)
        .into_iter()
        .map(|value| value * 2.0)
        .collect();
    assert_audio(&common::vm_values(&program), &expected);
}

#[test]
fn spec_9_stage7b_single_file_fixture_selects_analytic_pulse_graph() {
    let program = compile_ok(SINGLE);
    assert_eq!(
        program
            .ir
            .nodes
            .iter()
            .filter(|node| matches!(node.op, NodeOp::Phase(_)))
            .count(),
        1
    );
    assert_audio(&common::vm_values(&program), &sine(240.0, 48));
}

#[test]
fn spec_9_stage7b_operator_algorithm_fixture_builds_stack_and_parallel() {
    let program = compile_modules_ok(&module_sources(false), 128);
    assert_eq!(
        program
            .ir
            .nodes
            .iter()
            .filter(|node| matches!(node.op, NodeOp::Phase(_)))
            .count(),
        4
    );
    let expected = structured_reference::stack_parallel(48, 48_000);
    assert_audio(&common::vm_values(&program), &expected);
}

#[test]
fn spec_5_11_structured_module_permutations_preserve_artifacts_and_diagnostics() {
    let first = compile_modules_with(&module_sources(false), CompileConfig::default(), 128);
    let second = compile_modules_with(&module_sources(true), CompileConfig::default(), 128);
    assert_eq!(first, second);

    let entry = "use \"lib.ln\" as lib; let out = lib.Sine; render 1ms;";
    let library = "type Wave = | Sine; export let value: Float = 1;";
    let first = one_module(entry, library);
    let mut second = ModuleSourceSet::new("main.ln", entry).expect("entry path");
    second.add_module("lib.ln", library).expect("library path");
    assert_eq!(module_error(&first), module_error(&second));
}

#[test]
fn spec_4_6_type_only_import_does_not_instantiate_module_state() {
    let entry = "use \"lib.ln\" as lib; let out = 1; render 1ms;";
    let program = compile_modules_ok(&one_module(entry, MODEL), 128);
    assert!(
        !program
            .ir
            .nodes
            .iter()
            .any(|node| matches!(node.op, NodeOp::Phase(_)))
    );
    assert_eq!(common::vm_values(&program), vec![1.0; 48]);
}

#[test]
fn spec_10_1_pattern_analysis_budget_has_zero_exact_and_over_boundaries() {
    let source =
        "type Only = | One; let value = One; let out = match value { | _ => 1, }; render 1ms;";
    let zero = CompileConfig {
        patterns: PatternLimits {
            max_analysis_steps: 0,
        },
        ..CompileConfig::default()
    };
    let diagnostic = source_error_with(source, zero);
    assert_eq!(diagnostic.code(), ErrorCode::PatternAnalysisLimit);
    common::assert_primary(source, &diagnostic, "match value { | _ => 1, }");

    let exact = CompileConfig {
        patterns: PatternLimits {
            max_analysis_steps: 1,
        },
        ..CompileConfig::default()
    };
    compile_with(source, exact, 128)
        .result
        .expect("the one-cell match exactly fits");

    let two_arms = "type Only = | One; let value = One; let out = match value { | _ => 1, | _ => 2, }; render 1ms;";
    let diagnostic = source_error_with(two_arms, exact);
    assert_eq!(diagnostic.code(), ErrorCode::PatternAnalysisLimit);
    let enough_for_second = CompileConfig {
        patterns: PatternLimits {
            max_analysis_steps: 2,
        },
        ..CompileConfig::default()
    };
    let diagnostic = source_error_with(two_arms, enough_for_second);
    assert_eq!(diagnostic.code(), ErrorCode::UnreachablePattern);
}

#[test]
fn spec_10_1_structured_ast_node_and_depth_budgets_are_exact() {
    let source = "type Empty = {}; let out = 1; render 1ms;";
    let exact = ParserConfig {
        max_nodes: 4,
        ..ParserConfig::default()
    };
    parse_with_config(source, source_id(), exact).expect("four manually counted nodes fit");
    let diagnostic = parse_with_config(
        source,
        source_id(),
        ParserConfig {
            max_nodes: 3,
            ..exact
        },
    )
    .expect_err("the render declaration exceeds the node budget");
    assert_eq!(diagnostic.code(), ErrorCode::AstNodeLimit);
    common::assert_primary(source, &diagnostic, "render");

    let source =
        "type Only = | One; let value = One; let out = match value { | _ => 1, }; render 1ms;";
    let diagnostic = parse_with_config(
        source,
        source_id(),
        ParserConfig {
            max_depth: 0,
            ..ParserConfig::default()
        },
    )
    .expect_err("match adds a structural expression level");
    assert_eq!(diagnostic.code(), ErrorCode::ExpressionDepthLimit);
    common::assert_primary(source, &diagnostic, "match");
}

#[test]
fn spec_10_1_constructor_and_match_budgets_have_exact_boundaries() {
    let constructor = "let out = Thing {}; render 1ms;";
    parse_with_config(
        constructor,
        source_id(),
        ParserConfig {
            max_nodes: 3,
            ..ParserConfig::default()
        },
    )
    .expect("let, constructor and render are exactly three nodes");
    let diagnostic = parse_with_config(
        constructor,
        source_id(),
        ParserConfig {
            max_nodes: 1,
            ..ParserConfig::default()
        },
    )
    .expect_err("the constructor exceeds the node budget after let");
    assert_eq!(diagnostic.code(), ErrorCode::AstNodeLimit);
    assert_primary_at(&diagnostic, 0, 10, "Thing".len());

    parse_with_config(
        constructor,
        source_id(),
        ParserConfig {
            max_depth: 1,
            ..ParserConfig::default()
        },
    )
    .expect("an empty constructor has height one");
    let diagnostic = parse_with_config(
        constructor,
        source_id(),
        ParserConfig {
            max_depth: 0,
            ..ParserConfig::default()
        },
    )
    .expect_err("a constructor exceeds zero depth");
    assert_eq!(diagnostic.code(), ErrorCode::ExpressionDepthLimit);
    assert_primary_at(&diagnostic, 0, 10, "Thing".len());

    let matched = "let out = match value { | Pulse { duty } => 1, }; render 1ms;";
    parse_with_config(
        matched,
        source_id(),
        ParserConfig {
            max_nodes: 7,
            ..ParserConfig::default()
        },
    )
    .expect("seven manually counted match and declaration nodes fit");
    let diagnostic = parse_with_config(
        matched,
        source_id(),
        ParserConfig {
            max_nodes: 5,
            ..ParserConfig::default()
        },
    )
    .expect_err("the match itself exceeds the node budget");
    assert_eq!(diagnostic.code(), ErrorCode::AstNodeLimit);
    assert_primary_at(&diagnostic, 0, 10, "match".len());

    parse_with_config(
        matched,
        source_id(),
        ParserConfig {
            max_depth: 2,
            ..ParserConfig::default()
        },
    )
    .expect("constructor pattern one plus match one exactly fits depth two");
    let diagnostic = parse_with_config(
        matched,
        source_id(),
        ParserConfig {
            max_depth: 1,
            ..ParserConfig::default()
        },
    )
    .expect_err("constructor pattern and match require depth two");
    assert_eq!(diagnostic.code(), ErrorCode::ExpressionDepthLimit);
    assert_primary_at(&diagnostic, 0, 10, "match".len());

    let diagnostic = parse_with_config(
        matched,
        source_id(),
        ParserConfig {
            max_nodes: 2,
            ..ParserConfig::default()
        },
    )
    .expect_err("the shorthand binding exceeds the pattern node budget");
    assert_eq!(diagnostic.code(), ErrorCode::AstNodeLimit);
    assert_primary_at(&diagnostic, 0, matched.find("duty").expect("duty"), 4);

    let mut nested = "value".to_string();
    for _ in 0..140 {
        nested = format!("Wrap {{ inner: {nested} }}");
    }
    let source = format!("let out = match value {{ | {nested} => 1, }}; render 1ms;");
    let diagnostic = parse(&source, source_id()).expect_err("nested patterns must hit depth limit");
    assert_eq!(diagnostic.code(), ErrorCode::ExpressionDepthLimit);
    assert_eq!(diagnostic.primary().span().source().index(), 0);
}

#[test]
fn spec_4_6_structured_out_is_rejected_before_ir() {
    let source = "type Only = | One; let out = One; render 1ms;";
    let diagnostic = source_error(source);
    assert_eq!(diagnostic.code(), ErrorCode::TypeMismatch);
    let value = source.rfind("One").expect("output constructor value");
    assert_primary_at(&diagnostic, 0, value, 3);
}

#[test]
fn spec_7_4_structured_audio_preserves_partitions_reset_and_debug_stripping() {
    let baseline = compile_modules_ok(&module_sources(false), 128);
    let expected = common::vm_values(&baseline);
    assert_audio(&expected, &structured_reference::stack_parallel(48, 48_000));

    for block_size in [1, 3, 64, 128, 256] {
        let program = compile_modules_ok(&module_sources(false), block_size);
        assert_eq!(common::vm_values(&program), expected, "block {block_size}");
        common::assert_reset_repeats(&program, &expected);
    }

    let mut stripped = baseline;
    stripped.bytecode.strip_debug_info();
    assert_eq!(common::vm_values(&stripped), expected);
}

#[test]
fn spec_4_6_exported_type_fields_and_inferred_values_reject_private_types() {
    let public_field = "type Hidden = { value: Float }; export type Public = { hidden: Hidden };";
    let entry = "use \"lib.ln\" as lib; let out = 1; render 1ms;";
    let diagnostic = module_error(&one_module(entry, public_field));
    assert_eq!(diagnostic.code(), ErrorCode::PrivateModuleMember);
    let annotation = public_field.rfind("Hidden").expect("private field type");
    assert_primary_at(&diagnostic, 1, annotation, "Hidden".len());
    assert_eq!(diagnostic.secondary()[0].span().source().index(), 1);

    let inferred = "type Hidden = { value: Float }; export let hidden = Hidden { value: 1 };";
    let diagnostic = module_error(&one_module(entry, inferred));
    assert_eq!(diagnostic.code(), ErrorCode::PrivateModuleMember);
    let constructor = inferred.rfind("Hidden").expect("inferred private value");
    assert_primary_at(&diagnostic, 1, constructor, "Hidden { value: 1 }".len());
    assert_eq!(diagnostic.secondary()[0].span().source().index(), 1);
}

#[test]
fn spec_4_6_empty_records_construct_and_match_without_runtime_nodes() {
    let source = "type Empty = {}; let empty = Empty {}; let out = match empty { | Empty {} => 1, }; render 1ms;";
    let program = compile_ok(source);
    assert_eq!(common::vm_values(&program), vec![1.0; 48]);
}

#[test]
fn spec_4_6_field_access_receiver_preserves_eager_unprojected_fields() {
    let source = oscillator_source!(
        "type Config = { chosen: Sig, unused: Sig }; let zero = oscillators.sine(0); let config = Config { chosen: 1, unused: oscillators.sine(1 / zero) }; let out = config.chosen; render 1ms;"
    );
    let program = compile_ok(source);
    let error =
        render(&program, &mut Vec::new()).expect_err("the unprojected field must remain eager");
    let RenderError::Diagnostic(diagnostic) = error else {
        panic!("the receiver failure must remain a source runtime diagnostic");
    };
    assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(0));
    assert_sine_frequency_primary(&diagnostic);
}

#[test]
fn regression_stage_07b_feedback_previous_binding_evaluates_recurrence() {
    let source = include_str!("../fixtures/regression/stage-07b-feedback-previous.ln");
    let program = compile_ok(source);
    let expected: Vec<f32> = (1..=48).map(|value| value as f32).collect();
    assert_eq!(common::vm_values(&program), expected);
}

#[test]
fn spec_4_6_regression_nonselected_arm_checks_only_source_independent_errors() {
    let source = include_str!("../fixtures/regression/stage-07b-nonselected-static-error.ln");
    let diagnostic = source_error(source);
    assert_eq!(diagnostic.code(), ErrorCode::InvalidNoiseSeed);
    assert_random_seed_primary(&diagnostic);

    let argument_dependent = "use \"stdlib/random.ln\" as random; type Choice = | A | B; let choose = (choice: Choice, seed: Float): Sig => match choice { | A => 0, | B => random.noise(seed), }; let out = choose(A, -1); render 1ms;";
    let program = compile_ok(argument_dependent);
    assert_eq!(common::vm_values(&program), vec![0.0; 48]);
}

#[test]
fn spec_4_6_regression_nested_generic_arm_checks_static_errors() {
    let source = include_str!("../fixtures/regression/stage-07b-nested-generic-static-error.ln");
    let diagnostic = source_error(source);
    assert_eq!(diagnostic.code(), ErrorCode::InvalidNoiseSeed);
    assert_random_seed_primary(&diagnostic);
}

#[test]
fn spec_4_6_regression_nested_unknown_variant_does_not_select_a_value() {
    let source = include_str!("../fixtures/regression/stage-07b-nested-generic-value.ln");
    let program = compile_ok(source);
    assert_eq!(common::vm_values(&program), vec![1.0; 48]);
}

#[test]
fn spec_4_6_regression_partially_known_match_prunes_only_proven_mismatch() {
    let source = include_str!("../fixtures/regression/stage-07b-partially-known-match.ln");
    for (output, expected) in [
        ("wrap(X)", 0.0),
        ("wrap(Y)", 1.0),
        ("choose(A { inner: X }, -1)", 0.0),
        ("choose(A { inner: Y }, -1)", 1.0),
    ] {
        let concrete = source.replacen("let out = wrap(X);", &format!("let out = {output};"), 1);
        let program = compile_ok(&concrete);
        assert_eq!(common::vm_values(&program), vec![expected; 48]);
        assert!(
            !program
                .ir
                .nodes
                .iter()
                .any(|node| matches!(node.op, NodeOp::FeedbackRead { .. }))
        );
        assert_eq!(program.bytecode.state_count, 0);
    }

    let direct_b = source.replacen("let out = wrap(X);", "let out = choose(B, -1);", 1);
    let diagnostic = source_error(&direct_b);
    assert_eq!(diagnostic.code(), ErrorCode::InvalidNoiseSeed);
    assert_random_seed_primary(&diagnostic);
    assert_eq!(diagnostic.secondary().len(), 2);
    let canonical_call = direct_b.find("random.noise(seed)").unwrap();
    assert_eq!(
        diagnostic.secondary()[0].span(),
        span(
            source_id(),
            canonical_call,
            canonical_call + "random.noise(seed)".len()
        )
    );
    let call = direct_b.rfind("choose(B, -1)").unwrap();
    assert_eq!(
        diagnostic.secondary()[1].span(),
        span(source_id(), call, call + "choose(B, -1)".len())
    );
}

#[test]
fn spec_4_6_regression_partially_known_match_preserves_deep_constraints() {
    let source = concat!(
        "use \"stdlib/random.ln\" as random; ",
        "type Leaf = | X | Y; ",
        "type Middle = | P { leaf: Leaf } | Q; ",
        "type Outer = | A { middle: Middle } | B; ",
        "let choose = (outer: Outer, seed: Float): Sig => match outer { ",
        "| A { middle: P { leaf: X } } => 0, ",
        "| A { middle: P { leaf: Y } } => 1, ",
        "| A { middle: Q } => 2, ",
        "| B => random.noise(seed), }; ",
        "let wrap = (leaf: Leaf): Sig => ",
        "choose(A { middle: P { leaf: leaf } }, -1); ",
        "let out = wrap(X); render 1ms;"
    );
    for (leaf, expected) in [("X", 0.0), ("Y", 1.0)] {
        let concrete = source.replacen("wrap(X)", &format!("wrap({leaf})"), 1);
        let program = compile_ok(&concrete);
        assert_eq!(common::vm_values(&program), vec![expected; 48]);
        assert_eq!(program.bytecode.state_count, 0);
    }
}

#[test]
fn spec_4_6_regression_partially_known_match_binding_retains_known_constructor() {
    let source = concat!(
        "use \"stdlib/random.ln\" as random; ",
        "type Inner = | X | Y; type Outer = | A { inner: Inner } | B; ",
        "let choose = (outer: Outer, seed: Float): Sig => match outer { ",
        "| A { inner: X } => 0, ",
        "| other => match other { ",
        "| A { inner: Y } => 1, ",
        "| B => random.noise(seed), ",
        "| _ => 0, }, }; ",
        "let wrap = (inner: Inner): Sig => choose(A { inner: inner }, -1); ",
        "let out = wrap(X); render 1ms;"
    );
    for (inner, expected) in [("X", 0.0), ("Y", 1.0)] {
        let concrete = source.replacen("wrap(X)", &format!("wrap({inner})"), 1);
        let program = compile_ok(&concrete);
        assert_eq!(common::vm_values(&program), vec![expected; 48]);
        assert_eq!(program.bytecode.state_count, 0);
    }
}

#[test]
fn spec_4_6_regression_partially_known_match_keeps_reachable_and_static_errors() {
    let source = include_str!("../fixtures/regression/stage-07b-partially-known-match.ln");
    let reachable = source.replace(
        "| A { inner: Y } => 1,",
        "| A { inner: Y } => random.noise(seed),",
    );
    let diagnostic = source_error(&reachable);
    assert_eq!(diagnostic.code(), ErrorCode::InvalidNoiseSeed);
    assert_random_seed_primary(&diagnostic);

    let source_independent = source.replace("noise(seed)", "noise(-1)");
    let diagnostic = source_error(&source_independent);
    assert_eq!(diagnostic.code(), ErrorCode::InvalidNoiseSeed);
    assert_random_seed_primary(&diagnostic);
}

#[test]
fn spec_5_18_regression_uncovered_witness_does_not_expand_unconstrained_fields() {
    let source = include_str!("../fixtures/regression/stage-07b-compact-witness.ln");
    let diagnostic = source_error(source);
    assert_eq!(diagnostic.code(), ErrorCode::NonExhaustiveMatch);
    assert_eq!(diagnostic.notes().len(), 1);
    assert_eq!(
        diagnostic.notes()[0],
        "uncovered pattern: R2 { a: _, b: _ }"
    );
}

#[test]
fn spec_6_2_regression_qualified_unknown_types_keep_module_diagnostics() {
    let library = include_str!("../fixtures/regression/stage-07b-qualified-unknown-type/lib.ln");
    for (entry, primary) in [
        (
            include_str!("../fixtures/regression/stage-07b-qualified-unknown-type/member.ln"),
            "lib.Missing",
        ),
        (
            include_str!("../fixtures/regression/stage-07b-qualified-unknown-type/alias.ln"),
            "other",
        ),
    ] {
        let diagnostic = module_error(&one_module(entry, library));
        assert_eq!(diagnostic.code(), ErrorCode::UnknownName);
        common::assert_primary(entry, &diagnostic, primary);
    }
}

#[test]
fn spec_6_2_regression_non_record_field_access_marks_only_the_receiver() {
    let source = include_str!("../fixtures/regression/stage-07b-non-record-field.ln");
    let diagnostic = source_error(source);
    assert_eq!(diagnostic.code(), ErrorCode::TypeMismatch);
    let receiver = source.rfind("value").expect("the field receiver");
    assert_primary_at(&diagnostic, 0, receiver, "value".len());
}

#[test]
fn spec_10_1_regression_specialized_pattern_budget_has_analytic_boundaries() {
    let source = include_str!("../fixtures/regression/stage-07b-specialized-budget.ln");
    let covered = 8;
    let before_specialization = covered * covered + 2 * covered - 1;
    let full_analysis = covered * covered + 3 * covered;
    let config = |max_analysis_steps| CompileConfig {
        patterns: PatternLimits { max_analysis_steps },
        ..CompileConfig::default()
    };

    for limit in [before_specialization - 1, before_specialization] {
        let diagnostic = source_error_with(source, config(limit));
        assert_eq!(diagnostic.code(), ErrorCode::PatternAnalysisLimit);
    }
    let diagnostic = source_error_with(source, config(full_analysis));
    assert_eq!(diagnostic.code(), ErrorCode::NonExhaustiveMatch);
    assert_eq!(
        diagnostic.notes()[0],
        "uncovered pattern: Pair { inner: Missing }"
    );
}
