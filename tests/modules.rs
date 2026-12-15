mod common;

use linen::ir::NodeOp;
use linen::module::{
    ModuleLimits, ModulePath, ModulePathError, ModuleProviderError, ModuleSourceProvider,
    ModuleSourceSet, ModuleSourceSetError, load_module_graph,
};
use linen::syntax::{
    ExprKind, ModuleKind, ParserConfig, PatternKind, TokenKind, TopDecl, lex, parse_module,
    parse_module_with_config,
};
use linen::{
    CompileConfig, ErrorCode, ModuleCompileError, ModuleCompileOutcome, RenderConfig, RenderError,
    SourceMap, SourceSpan, check_modules, check_modules_with, compile_modules, render,
};

const ENTRY: &str = concat!(
    "use \"lib/math.ln\" as math;\n",
    "use \"lib/osc.ln\" as osc;\n",
    "let out = math.scale(osc.tone(480), 0.5); render 1ms;"
);
const MATH: &str = "export let scale = (input: Sig, amount: Sig): Sig => input * amount;";
const OSC: &str = "use \"stdlib/oscillators.ln\" as oscillators; export let tone = (freq: Sig): Sig => oscillators.sine(freq);";

fn source_set(entry: &str, modules: &[(&str, &str)]) -> ModuleSourceSet {
    let mut sources = ModuleSourceSet::new("main.ln", entry).expect("the entry path is valid");
    for (path, source) in modules {
        sources
            .add_module(*path, *source)
            .expect("the test module path is valid and unique");
    }
    for (path, source) in [
        (
            "stdlib/constants.ln",
            include_str!("../stdlib/constants.ln"),
        ),
        ("stdlib/mixing.ln", include_str!("../stdlib/mixing.ln")),
        (
            "stdlib/oscillators.ln",
            include_str!("../stdlib/oscillators.ln"),
        ),
        ("stdlib/filters.ln", include_str!("../stdlib/filters.ln")),
        ("stdlib/random.ln", include_str!("../stdlib/random.ln")),
    ] {
        if !modules.iter().any(|(supplied, _)| *supplied == path) {
            sources.add_module(path, source).unwrap();
        }
    }
    sources
}

fn two_library_set() -> ModuleSourceSet {
    source_set(ENTRY, &[("lib/math.ln", MATH), ("lib/osc.ln", OSC)])
}

struct RecordingProvider<'a> {
    sources: &'a ModuleSourceSet,
    reads: Vec<String>,
    failing_path: Option<String>,
}

impl<'a> RecordingProvider<'a> {
    fn new(sources: &'a ModuleSourceSet) -> Self {
        Self {
            sources,
            reads: Vec::new(),
            failing_path: None,
        }
    }

    fn failing(mut self, path: &str) -> Self {
        self.failing_path = Some(path.to_string());
        self
    }

    fn reads(&self) -> Vec<&str> {
        self.reads.iter().map(String::as_str).collect()
    }
}

impl ModuleSourceProvider for RecordingProvider<'_> {
    fn read_module(
        &mut self,
        path: &ModulePath,
        _max_bytes: usize,
    ) -> Result<Option<String>, ModuleProviderError> {
        self.reads.push(path.as_str().to_string());
        if self.failing_path.as_deref() == Some(path.as_str()) {
            return Err(ModuleProviderError::new("injected provider read failure"));
        }
        Ok(self.sources.source(path).map(str::to_string))
    }
}

fn check_recording_provider(
    provider: &mut RecordingProvider<'_>,
    modules: ModuleLimits,
) -> linen::ModuleCheckOutcome {
    let entry = provider.sources.entry().clone();
    check_modules_with(
        provider,
        &entry,
        CompileConfig {
            modules,
            ..CompileConfig::default()
        },
    )
}

fn provider_diagnostic(outcome: &linen::ModuleCheckOutcome) -> &linen::Diagnostic {
    match &outcome.result {
        Err(linen::ModuleError::Diagnostic(diagnostic)) => diagnostic,
        other => panic!("expected a provider source diagnostic, got {other:?}"),
    }
}

fn compile_with(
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
    .expect("the render configuration is valid")
}

fn compile_ok(sources: &ModuleSourceSet, block_size: usize) -> linen::CompiledProgram {
    compile_with(sources, CompileConfig::default(), block_size)
        .result
        .expect("the module source set should compile")
}

fn source_diagnostic(outcome: &ModuleCompileOutcome) -> &linen::Diagnostic {
    match &outcome.result {
        Err(ModuleCompileError::Diagnostic(diagnostic)) => diagnostic,
        other => panic!("expected a source diagnostic, got {other:?}"),
    }
}

fn span_at(source_index: usize, start: usize, length: usize) -> SourceSpan {
    let mut sources = SourceMap::new();
    let mut id = sources.add_source("index-0.ln", "");
    for index in 1..=source_index {
        id = sources.add_source(format!("index-{index}.ln"), "");
    }
    SourceSpan::new(id, start, start + length).expect("the expected span is valid")
}

fn span_of(source: &str, source_index: usize, needle: &str) -> SourceSpan {
    let start = source
        .find(needle)
        .expect("the expected primary text exists");
    span_at(source_index, start, needle.len())
}

fn span_of_last(source: &str, source_index: usize, needle: &str) -> SourceSpan {
    let start = source
        .rfind(needle)
        .expect("the expected primary text exists");
    let mut sources = SourceMap::new();
    let mut id = sources.add_source("index-0.ln", "");
    for index in 1..=source_index {
        id = sources.add_source(format!("index-{index}.ln"), "");
    }
    SourceSpan::new(id, start, start + needle.len()).expect("the expected span is valid")
}

fn assert_primary(source: &str, source_index: usize, needle: &str, diagnostic: &linen::Diagnostic) {
    assert_eq!(
        diagnostic.primary().span(),
        span_of(source, source_index, needle)
    );
}

fn assert_audio(program: &linen::CompiledProgram, amplitude: f32) {
    let actual = common::vm_values(program);
    assert_eq!(actual.len(), 48);
    for (index, actual) in actual.into_iter().enumerate() {
        let phase = 480.0 * index as f64 / 48_000.0;
        let expected = (std::f64::consts::TAU * phase).sin() as f32 * amplitude;
        common::assert_close(actual, expected, index);
    }
}

#[test]
fn spec_4_14_module_paths_normalize_relative_imports_within_the_root() {
    let entry = ModulePath::new("project/entry.ln").expect("the entry path is valid");
    assert_eq!(entry.as_str(), "project/entry.ln");
    assert_eq!(
        entry
            .resolve("./lib/../math.ln")
            .expect("the normalized import stays in the root")
            .as_str(),
        "project/math.ln"
    );
    let nested = ModulePath::new("project/lib/math.ln").expect("the nested path is valid");
    assert_eq!(
        nested
            .resolve("../shared.ln")
            .expect("one parent remains inside the entry root")
            .as_str(),
        "project/shared.ln"
    );
    assert_eq!(
        ModulePath::new("./lib/../main.ln")
            .expect("dot segments normalize")
            .as_str(),
        "main.ln"
    );

    let escaping_entry =
        include_str!("../fixtures/regression/stage-07a-entry-root/project/main.ln");
    let shared = include_str!("../fixtures/regression/stage-07a-entry-root/shared.ln");
    let mut escaping = ModuleSourceSet::new("project/main.ln", escaping_entry)
        .expect("the nested entry path is valid");
    escaping
        .add_module("shared.ln", shared)
        .expect("the supplied path is valid and unique");
    let outcome = compile_with(&escaping, CompileConfig::default(), 128);
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::InvalidModulePath);
    assert_primary(escaping_entry, 0, "\"../shared.ln\"", diagnostic);

    let valid_entry = "use \"lib/shared.ln\" as shared; let out = shared.value; render 1ms;";
    let mut valid = ModuleSourceSet::new("project/main.ln", valid_entry)
        .expect("the nested entry path is valid");
    valid
        .add_module("project/lib/shared.ln", shared)
        .expect("the nested dependency is valid and unique");
    compile_with(&valid, CompileConfig::default(), 128)
        .result
        .expect("imports inside the entry parent remain valid");
}

#[test]
fn spec_4_14_module_paths_reject_absolute_escape_and_nonportable_forms() {
    let cases = [
        ("", ModulePathError::Empty),
        (
            "/absolute.ln",
            ModulePathError::Absolute("/absolute.ln".into()),
        ),
        (
            "../outside.ln",
            ModulePathError::EscapesRoot("../outside.ln".into()),
        ),
        (
            "lib\\math.ln",
            ModulePathError::InvalidCharacter("lib\\math.ln".into()),
        ),
        (
            "C:/math.ln",
            ModulePathError::InvalidCharacter("C:/math.ln".into()),
        ),
        (
            "lib//math.ln",
            ModulePathError::EmptySegment("lib//math.ln".into()),
        ),
        (
            "lib/math.txt",
            ModulePathError::MissingExtension("lib/math.txt".into()),
        ),
        (".ln", ModulePathError::MissingExtension(".ln".into())),
        (
            "lib/\nmath.ln",
            ModulePathError::InvalidCharacter("lib/\nmath.ln".into()),
        ),
    ];

    for (path, expected) in cases {
        assert_eq!(ModulePath::new(path), Err(expected), "path {path:?}");
    }
    assert!(matches!(
        ModulePath::new("main.ln")
            .expect("the root entry is valid")
            .resolve("../outside.ln"),
        Err(ModulePathError::EscapesRoot(_))
    ));
}

#[test]
fn spec_5_16_source_set_rejects_canonical_duplicates_and_has_stable_iteration() {
    let mut sources = ModuleSourceSet::new("dir/../main.ln", ENTRY).expect("entry normalizes");
    assert_eq!(sources.entry().as_str(), "main.ln");
    assert_eq!(sources.entry_source(), ENTRY);
    assert!(matches!(
        sources.add_module("./main.ln", "duplicate"),
        Err(ModuleSourceSetError::DuplicatePath(path)) if path.as_str() == "main.ln"
    ));

    sources.add_module("z.ln", "z").unwrap();
    sources.add_module("a.ln", "a").unwrap();
    let paths: Vec<_> = sources.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(paths, ["a.ln", "main.ln", "z.ln"]);
    assert_eq!(sources.len(), 3);
    assert!(!sources.is_empty());
}

#[test]
fn spec_10_1_module_limits_have_explicit_defaults() {
    assert_eq!(
        ModuleLimits::default(),
        ModuleLimits {
            max_modules: 128,
            max_depth: 32,
        }
    );
    assert_eq!(CompileConfig::default().modules, ModuleLimits::default());
}

#[test]
fn spec_4_14_lexer_recognizes_module_paths_and_qualified_dots() {
    let source = "use \"lib/math.ln\" as math; let out = math.value;";
    let mut map = SourceMap::new();
    let id = map.add_source("main.ln", source);
    let tokens = lex(source, id).expect("module syntax should lex");

    let path = tokens
        .iter()
        .find(|token| matches!(token.kind, TokenKind::ModulePath(_)))
        .expect("there is a module path token");
    assert_eq!(path.kind, TokenKind::ModulePath("lib/math.ln".into()));
    assert_eq!(path.span, span_of(source, 0, "\"lib/math.ln\""));

    let dot = tokens
        .iter()
        .find(|token| token.kind == TokenKind::Dot)
        .expect("there is a qualified-name dot");
    assert_eq!(dot.span, span_of_last(source, 0, "."));
    assert!(tokens.iter().all(|token| token.span.source() == id));
}

#[test]
fn spec_6_2_unterminated_module_paths_have_exact_spans() {
    for source in ["\"abc", "\"abc\nnext", "\"abc\r\nnext"] {
        let mut map = SourceMap::new();
        let id = map.add_source("main.ln", source);
        let diagnostic = lex(source, id).expect_err("the path has no closing quote");
        assert_eq!(diagnostic.code(), ErrorCode::InvalidModulePathLiteral);
        assert_eq!(diagnostic.primary().span(), span_of(source, 0, "\"abc"));
    }
}

#[test]
fn spec_4_14_module_parser_builds_imports_exports_and_qualified_spans() {
    let source = "use \"lib/math.ln\" as math;\nexport let out = math.twice(2); render 1ms;";
    let mut map = SourceMap::new();
    let id = map.add_source("main.ln", source);
    let module = parse_module(source, id, ModuleKind::Entry).expect("entry should parse");

    assert_eq!(module.imports.len(), 1);
    assert_eq!(module.declarations.len(), 1);
    assert!(module.declarations[0].exported);
    assert!(module.render.is_some());
    let import = &module.imports[0];
    assert_eq!(import.path.value, "lib/math.ln");
    assert_eq!(import.path.span, span_of(source, 0, "\"lib/math.ln\""));
    assert_eq!(import.alias.name, "math");
    assert_eq!(import.alias.span, SourceSpan::new(id, 21, 25).unwrap());

    let TopDecl::Let(binding) = &module.declarations[0].declaration else {
        panic!("the exported declaration is a value binding");
    };
    let ExprKind::Call { callee, arguments } = &binding.value.kind else {
        panic!("the output is a qualified call");
    };
    assert_eq!(callee.name, "twice");
    assert_eq!(callee.span, span_of(source, 0, "math.twice"));
    assert_eq!(callee.member_span, span_of(source, 0, "twice"));
    assert_eq!(
        callee
            .namespace
            .as_deref()
            .expect("qualified namespace")
            .name,
        "math"
    );
    assert_eq!(arguments.len(), 1);

    let library = "export let value = 1;";
    let id = map.add_source("lib/value.ln", library);
    let module = parse_module(library, id, ModuleKind::Library).expect("library should parse");
    assert!(module.render.is_none());
    assert!(module.declarations[0].exported);
}

#[test]
fn spec_4_14_qualified_pipeline_desugars_with_the_lhs_first() {
    let source = "use \"math.ln\" as math; use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(480) |> math.scale(0.5); render 1ms;";
    let mut map = SourceMap::new();
    let id = map.add_source("main.ln", source);
    let module = parse_module(source, id, ModuleKind::Entry).expect("pipeline should parse");
    let TopDecl::Let(binding) = &module.declarations[0].declaration else {
        panic!("the output is a binding");
    };
    let ExprKind::Call { callee, arguments } = &binding.value.kind else {
        panic!("pipeline desugars to a call");
    };
    assert_eq!(callee.name, "scale");
    assert!(callee.namespace.is_some());
    assert_eq!(arguments.len(), 2);
    assert!(matches!(arguments[0].kind, ExprKind::Call { .. }));
    assert_eq!(
        binding.value.span,
        span_of(source, 0, "oscillators.sine(480) |> math.scale(0.5)")
    );
}

#[test]
fn spec_4_14_module_parser_rejects_malformed_forms_and_library_render() {
    let cases = [
        (
            "let x = 1; use \"a.ln\" as a;",
            ModuleKind::Library,
            ErrorCode::UnexpectedToken,
            "use",
        ),
        (
            "use \"a.ln\";",
            ModuleKind::Library,
            ErrorCode::UnexpectedToken,
            ";",
        ),
        (
            "export use \"a.ln\" as a;",
            ModuleKind::Library,
            ErrorCode::UnexpectedToken,
            "export",
        ),
        (
            "render 1ms;",
            ModuleKind::Library,
            ErrorCode::MissingOrMisplacedRender,
            "render",
        ),
        (
            "let out = a.b.c; render 1ms;",
            ModuleKind::Entry,
            ErrorCode::UnexpectedToken,
            ".c",
        ),
        (
            "let out = \"a.ln\"; render 1ms;",
            ModuleKind::Entry,
            ErrorCode::UnexpectedToken,
            "\"a.ln\"",
        ),
    ];

    for (source, kind, code, primary) in cases {
        let mut map = SourceMap::new();
        let id = map.add_source("main.ln", source);
        let diagnostic = parse_module(source, id, kind).expect_err("malformed module must fail");
        assert_eq!(diagnostic.code(), code);
        if primary == ".c" {
            let start = source.rfind('.').unwrap();
            assert_eq!(diagnostic.primary().span().start(), start);
            assert_eq!(diagnostic.primary().span().end(), start + 1);
        } else {
            assert_primary(source, 0, primary, &diagnostic);
        }
    }
}

#[test]
fn spec_5_16_loader_assigns_deterministic_preorder_ids_and_depths() {
    let supplied = two_library_set();
    let mut sources = SourceMap::new();
    let graph = load_module_graph(
        &supplied,
        &mut sources,
        CompileConfig::default().max_source_bytes,
        ParserConfig::default(),
        ModuleLimits::default(),
    )
    .expect("the supplied graph should load");

    assert_eq!(graph.entry.index(), 0);
    let paths: Vec<_> = graph
        .modules
        .iter()
        .map(|module| module.path.as_str())
        .collect();
    assert_eq!(
        paths,
        [
            "main.ln",
            "lib/math.ln",
            "lib/osc.ln",
            "stdlib/oscillators.ln",
            "stdlib/constants.ln"
        ]
    );
    assert_eq!(
        graph
            .modules
            .iter()
            .map(|module| module.source.index())
            .collect::<Vec<_>>(),
        [0, 1, 2, 3, 4]
    );
    assert_eq!(
        graph
            .modules
            .iter()
            .map(|module| module.depth)
            .collect::<Vec<_>>(),
        [0, 1, 1, 2, 3]
    );
    assert_eq!(graph.modules[0].imports[0].target.index(), 1);
    assert_eq!(graph.modules[0].imports[0].alias.name, "math");
    assert_eq!(graph.modules[0].imports[1].target.index(), 2);
    assert_eq!(graph.modules[0].imports[1].alias.name, "osc");

    let mut expected = SourceMap::new();
    expected.add_source("main.ln", ENTRY);
    expected.add_source("lib/math.ln", MATH);
    expected.add_source("lib/osc.ln", OSC);
    expected.add_source(
        "stdlib/oscillators.ln",
        include_str!("../stdlib/oscillators.ln"),
    );
    expected.add_source(
        "stdlib/constants.ln",
        include_str!("../stdlib/constants.ln"),
    );
    assert_eq!(sources, expected);
}

#[test]
fn spec_5_16_two_independent_libraries_render_analytic_audio() {
    let program = compile_ok(&two_library_set(), 128);
    assert_audio(&program, 0.5);
}

#[test]
fn spec_5_16_missing_invalid_and_cyclic_imports_have_source_aware_diagnostics() {
    let missing = "use \"missing.ln\" as missing; let out = 1; render 1ms;";
    let outcome = compile_with(&source_set(missing, &[]), CompileConfig::default(), 128);
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::MissingModule);
    assert_primary(missing, 0, "\"missing.ln\"", diagnostic);

    let invalid = "use \"../outside.ln\" as outside; let out = 1; render 1ms;";
    let outcome = compile_with(&source_set(invalid, &[]), CompileConfig::default(), 128);
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::InvalidModulePath);
    assert_primary(invalid, 0, "\"../outside.ln\"", diagnostic);

    let self_cycle = "use \"main.ln\" as itself; let out = 1; render 1ms;";
    let outcome = compile_with(&source_set(self_cycle, &[]), CompileConfig::default(), 128);
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::ModuleCycle);
    assert_primary(self_cycle, 0, "\"main.ln\"", diagnostic);
    assert!(diagnostic.secondary().is_empty());

    let dependency_entry =
        include_str!("../fixtures/regression/stage-07a-dependency-self-cycle/main.ln");
    let dependency_a = include_str!("../fixtures/regression/stage-07a-dependency-self-cycle/a.ln");
    let outcome = compile_with(
        &source_set(dependency_entry, &[("a.ln", dependency_a)]),
        CompileConfig::default(),
        128,
    );
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::ModuleCycle);
    assert_primary(dependency_a, 1, "\"a.ln\"", diagnostic);
    assert!(
        diagnostic.secondary().is_empty(),
        "a dependency self-cycle must not label the import that led to the module"
    );

    let a = "use \"b.ln\" as b; export let a = 1;";
    let b = "use \"a.ln\" as a; export let b = 1;";
    let main = "use \"a.ln\" as a; let out = 1; render 1ms;";
    let outcome = compile_with(
        &source_set(main, &[("a.ln", a), ("b.ln", b)]),
        CompileConfig::default(),
        128,
    );
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::ModuleCycle);
    assert_primary(b, 2, "\"a.ln\"", diagnostic);
    assert_eq!(diagnostic.secondary().len(), 2);
    assert_eq!(diagnostic.secondary()[0].span().source().index(), 0);
    assert_eq!(diagnostic.secondary()[1].span().source().index(), 1);

    let c = "use \"a.ln\" as a; export let c = 1;";
    let b_three = "use \"c.ln\" as c; export let b = 1;";
    let outcome = compile_with(
        &source_set(main, &[("a.ln", a), ("b.ln", b_three), ("c.ln", c)]),
        CompileConfig::default(),
        128,
    );
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::ModuleCycle);
    assert_primary(c, 3, "\"a.ln\"", diagnostic);
    assert_eq!(diagnostic.secondary().len(), 3);
}

#[test]
fn spec_5_16_private_unknown_and_duplicate_names_have_exact_diagnostics() {
    let library = "use \"stdlib/oscillators.ln\" as oscillators; let hidden = 1; let secret = (): Sig => oscillators.sine(1); export let visible = 2;";
    for (member, code) in [
        ("lib.hidden", ErrorCode::PrivateModuleMember),
        ("lib.missing", ErrorCode::UnknownName),
    ] {
        let entry = format!("use \"lib.ln\" as lib; let out = {member}; render 1ms;");
        let outcome = compile_with(
            &source_set(&entry, &[("lib.ln", library)]),
            CompileConfig::default(),
            128,
        );
        let diagnostic = source_diagnostic(&outcome);
        assert_eq!(diagnostic.code(), code);
        assert_primary(&entry, 0, member, diagnostic);
        if code == ErrorCode::PrivateModuleMember {
            assert_eq!(diagnostic.secondary().len(), 1);
            assert_eq!(diagnostic.secondary()[0].span().source().index(), 1);
            assert_eq!(
                diagnostic.secondary()[0].span(),
                span_of(library, 1, "hidden")
            );
        }
    }

    let entry = "use \"lib.ln\" as lib; let out = lib.secret(); render 1ms;";
    let outcome = compile_with(
        &source_set(entry, &[("lib.ln", library)]),
        CompileConfig::default(),
        128,
    );
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::PrivateModuleMember);
    assert_primary(entry, 0, "lib.secret", diagnostic);

    let entry = "use \"a.ln\" as same; use \"b.ln\" as same; let out = 1; render 1ms;";
    let outcome = compile_with(
        &source_set(entry, &[("a.ln", ""), ("b.ln", "")]),
        CompileConfig::default(),
        128,
    );
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::DuplicateBinding);
    let second = entry.rfind("same").unwrap();
    assert_eq!(diagnostic.primary().span().start(), second);
    assert_eq!(diagnostic.primary().span().end(), second + 4);
    assert_eq!(diagnostic.secondary().len(), 1);
    assert_eq!(diagnostic.secondary()[0].span(), span_of(entry, 0, "same"));
}

#[test]
fn spec_4_14_stdlib_imports_are_root_relative_from_entry_and_nested_modules() {
    let entry = concat!(
        "use \"lib/apply.ln\" as apply; use \"stdlib/mixing.ln\" as mixing; ",
        "let out = mixing.gain(apply.twice(2), 0.5); render 1ms;"
    );
    let apply = concat!(
        "use \"stdlib/mixing.ln\" as mixing; ",
        "export let twice = (input: Sig): Sig => mixing.gain(input, 2);"
    );
    let mut sources =
        ModuleSourceSet::new("project/main.ln", entry).expect("the nested entry path is valid");
    sources
        .add_module("project/lib/apply.ln", apply)
        .expect("the nested consumer path is valid and unique");
    sources
        .add_module(
            "project/stdlib/constants.ln",
            include_str!("../stdlib/constants.ln"),
        )
        .expect("the root constants path is valid and unique");
    sources
        .add_module(
            "project/stdlib/mixing.ln",
            include_str!("../stdlib/mixing.ln"),
        )
        .expect("the root stdlib path is valid and unique");

    let mut source_map = SourceMap::new();
    let graph = load_module_graph(
        &sources,
        &mut source_map,
        100_000,
        ParserConfig::default(),
        ModuleLimits::default(),
    )
    .expect("entry and nested consumer must share the root stdlib module");
    let paths: Vec<_> = graph
        .modules
        .iter()
        .map(|module| module.path.as_str())
        .collect();
    assert_eq!(
        paths,
        [
            "project/main.ln",
            "project/lib/apply.ln",
            "project/stdlib/mixing.ln",
            "project/stdlib/constants.ln"
        ]
    );
    let source_ids: Vec<_> = graph
        .modules
        .iter()
        .map(|module| module.source.index())
        .collect();
    assert_eq!(source_ids, [0, 1, 2, 3]);
    assert_eq!(common::vm_values(&compile_ok(&sources, 128)), vec![2.0; 48]);
}

#[test]
fn spec_4_14_dot_stdlib_import_remains_importer_relative() {
    let entry = "use \"lib/apply.ln\" as apply; let out = apply.twice(2); render 1ms;";
    let apply = concat!(
        "use \"./stdlib/mixing.ln\" as mixing; ",
        "export let twice = (input: Sig): Sig => mixing.gain(input, 2);"
    );
    let mut sources =
        ModuleSourceSet::new("project/main.ln", entry).expect("the nested entry path is valid");
    sources
        .add_module("project/lib/apply.ln", apply)
        .expect("the nested consumer path is valid and unique");
    sources
        .add_module(
            "project/stdlib/mixing.ln",
            include_str!("../stdlib/mixing.ln"),
        )
        .expect("the root stdlib path is valid and unique");

    let outcome = compile_with(&sources, CompileConfig::default(), 128);
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::MissingModule);
    assert_primary(apply, 1, "\"./stdlib/mixing.ln\"", diagnostic);
    assert!(
        diagnostic
            .to_string()
            .contains("project/lib/stdlib/mixing.ln")
    );
}

#[test]
fn spec_6_2_unknown_root_relative_stdlib_path_has_exact_quoted_span() {
    let entry = "use \"stdlib/missing.ln\" as missing; let out = 1; render 1ms;";
    let sources =
        ModuleSourceSet::new("project/main.ln", entry).expect("the nested entry path is valid");
    let outcome = compile_with(&sources, CompileConfig::default(), 128);
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::MissingModule);
    assert_primary(entry, 0, "\"stdlib/missing.ln\"", diagnostic);
    assert!(diagnostic.to_string().contains("project/stdlib/missing.ln"));
}

#[test]
fn spec_5_11_supplied_source_order_does_not_change_artifacts_or_diagnostics() {
    let first = two_library_set();
    let second = source_set(ENTRY, &[("lib/osc.ln", OSC), ("lib/math.ln", MATH)]);

    assert_eq!(
        compile_with(&first, CompileConfig::default(), 128),
        compile_with(&second, CompileConfig::default(), 128)
    );

    let invalid = "use \"missing.ln\" as missing; let out = 1; render 1ms;";
    let first = source_set(invalid, &[("a.ln", "@"), ("b.ln", "#")]);
    let mut second = ModuleSourceSet::new("main.ln", invalid).unwrap();
    second.add_module("b.ln", "#").unwrap();
    second.add_module("a.ln", "@").unwrap();
    assert_eq!(
        compile_with(&first, CompileConfig::default(), 128),
        compile_with(&second, CompileConfig::default(), 128)
    );
}

#[test]
fn spec_4_14_diamond_values_are_shared_and_function_calls_stay_fresh() {
    let core = concat!(
        "use \"stdlib/oscillators.ln\" as oscillators; ",
        "let base = oscillators.sine(480); export let value = base; ",
        "export let tone = (freq: Sig): Sig => oscillators.sine(freq);"
    );
    let a = "use \"core.ln\" as core; export let a = core.value;";
    let b = "use \"core.ln\" as core; export let b = core.value;";
    let entry = concat!(
        "use \"a.ln\" as a; use \"b.ln\" as b; ",
        "use \"core.ln\" as one; use \"core.ln\" as two; ",
        "let shared = a.a + b.b; let fresh = one.tone(480) + two.tone(480); ",
        "let out = shared + fresh; render 1ms;"
    );
    let program = compile_ok(
        &source_set(entry, &[("core.ln", core), ("a.ln", a), ("b.ln", b)]),
        128,
    );
    let sine_count = program
        .ir
        .nodes
        .iter()
        .filter(|node| matches!(&node.op, NodeOp::Phase(_)))
        .count();
    assert_eq!(sine_count, 3);
    assert_audio(&program, 4.0);
}

#[test]
fn spec_4_14_unused_import_has_no_roots_but_used_module_values_are_eager() {
    let library = concat!(
        "use \"stdlib/oscillators.ln\" as oscillators; ",
        "let zero = oscillators.sine(0); let failure = oscillators.sine(1 / zero); ",
        "export let value = 1; export let get = (): Sig => oscillators.sine(1);"
    );
    let unused = "use \"lib.ln\" as unused; let out = 1; render 1ms;";
    let program = compile_ok(&source_set(unused, &[("lib.ln", library)]), 128);
    assert!(
        !program
            .ir
            .nodes
            .iter()
            .any(|node| matches!(&node.op, NodeOp::Phase(_)))
    );
    assert_eq!(common::vm_values(&program), vec![1.0; 48]);

    let used = "use \"lib.ln\" as used; let out = used.get(); render 1ms;";
    let outcome = compile_with(
        &source_set(used, &[("lib.ln", library)]),
        CompileConfig::default(),
        128,
    );
    let program = outcome.result.as_ref().expect("the used module compiles");
    let error = render(program, &mut Vec::new()).expect_err("eager module roots must run");
    let RenderError::Diagnostic(diagnostic) = error else {
        panic!("the eager frequency error must remain a source diagnostic");
    };
    assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(0));
    let module = include_str!("../stdlib/oscillators.ln");
    let start = module.find("sin64(phase(freq)").unwrap() + "sin64(phase(".len();
    assert_eq!(diagnostic.primary().span(), span_at(2, start, 4));
    assert_eq!(diagnostic.secondary().len(), 1);
    assert_eq!(
        diagnostic.secondary()[0].span(),
        span_of(library, 1, "oscillators.sine(1 / zero)")
    );
}

#[test]
fn spec_6_2_cross_module_compile_time_and_runtime_origins() {
    let reciprocal = "export let reciprocal = (x: Float): Float => 1 / x;";
    let entry = "use \"lib.ln\" as lib; let out = lib.reciprocal(0); render 1ms;";
    let outcome = compile_with(
        &source_set(entry, &[("lib.ln", reciprocal)]),
        CompileConfig::default(),
        128,
    );
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::ConstantDivisionByZero);
    let divisor = reciprocal.rfind('x').unwrap();
    assert_eq!(diagnostic.primary().span().source().index(), 1);
    assert_eq!(diagnostic.primary().span().start(), divisor);
    assert_eq!(diagnostic.primary().span().end(), divisor + 1);
    assert_eq!(diagnostic.secondary().len(), 1);
    assert_eq!(
        diagnostic.secondary()[0].span(),
        span_of(entry, 0, "lib.reciprocal(0)")
    );

    let library = "use \"stdlib/oscillators.ln\" as oscillators; export let run = (frequency: Sig): Sig => oscillators.sine(frequency);";
    let entry = concat!(
        "use \"lib.ln\" as lib; use \"stdlib/oscillators.ln\" as oscillators; let zero = oscillators.sine(0); ",
        "let out = lib.run(1 / zero); render 1ms;"
    );
    let outcome = compile_with(
        &source_set(entry, &[("lib.ln", library)]),
        CompileConfig::default(),
        128,
    );
    let program = outcome.result.as_ref().expect("runtime source compiles");
    let error = render(program, &mut Vec::new()).expect_err("frequency must fail at frame zero");
    let RenderError::Diagnostic(diagnostic) = error else {
        panic!("runtime failure must remain a source diagnostic");
    };
    assert_eq!(diagnostic.sample_index(), Some(0));
    let module = include_str!("../stdlib/oscillators.ln");
    let phase = module.find("sin64(phase(freq)").unwrap() + "sin64(phase(".len();
    assert_eq!(diagnostic.primary().span(), span_at(2, phase, 4));
    assert_eq!(diagnostic.primary().span().start(), phase);
    assert_eq!(diagnostic.secondary().len(), 2);
    assert_eq!(
        diagnostic.secondary()[0].span(),
        span_of(library, 1, "oscillators.sine(frequency)")
    );
    assert_eq!(
        diagnostic.secondary()[1].span(),
        span_of(entry, 0, "lib.run(1 / zero)")
    );
}

#[test]
fn spec_10_1_module_count_and_depth_have_zero_exact_and_over_boundaries() {
    let plain = "let out = 1; render 1ms;";
    let zero = CompileConfig {
        modules: ModuleLimits {
            max_modules: 0,
            max_depth: 32,
        },
        ..CompileConfig::default()
    };
    let outcome = compile_with(&source_set(plain, &[]), zero, 128);
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::ModuleCountLimit);
    assert_eq!(
        diagnostic.primary().span(),
        SourceSpan::empty(diagnostic.primary().span().source(), 0)
    );
    assert_eq!(diagnostic.primary().span().source().index(), 0);

    let exact_one = CompileConfig {
        modules: ModuleLimits {
            max_modules: 1,
            max_depth: 0,
        },
        ..zero
    };
    compile_with(&source_set(plain, &[]), exact_one, 128)
        .result
        .expect("one entry at depth zero exactly fits");

    let direct = "use \"lib.ln\" as lib; let out = lib.value; render 1ms;";
    let library = "export let value = 1;";
    let outcome = compile_with(&source_set(direct, &[("lib.ln", library)]), exact_one, 128);
    assert_eq!(
        source_diagnostic(&outcome).code(),
        ErrorCode::ModuleCountLimit
    );

    let count_two_depth_zero = CompileConfig {
        modules: ModuleLimits {
            max_modules: 2,
            max_depth: 0,
        },
        ..zero
    };
    let outcome = compile_with(
        &source_set(direct, &[("lib.ln", library)]),
        count_two_depth_zero,
        128,
    );
    assert_eq!(
        source_diagnostic(&outcome).code(),
        ErrorCode::ModuleDepthLimit
    );

    let count_two_depth_one = CompileConfig {
        modules: ModuleLimits {
            max_modules: 2,
            max_depth: 1,
        },
        ..zero
    };
    compile_with(
        &source_set(direct, &[("lib.ln", library)]),
        count_two_depth_one,
        128,
    )
    .result
    .expect("two modules at depth one exactly fit");

    let chain_entry = "use \"a.ln\" as a; let out = 1; render 1ms;";
    let chain_a = "use \"b.ln\" as b; export let value = 1;";
    let outcome = compile_with(
        &source_set(chain_entry, &[("a.ln", chain_a), ("b.ln", "")]),
        count_two_depth_one,
        128,
    );
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::ModuleCountLimit);
    assert_primary(chain_a, 1, "\"b.ln\"", diagnostic);

    let cached_entry = include_str!("../fixtures/regression/stage-07a-cached-module-depth/main.ln");
    let cached_a = include_str!("../fixtures/regression/stage-07a-cached-module-depth/a.ln");
    let cached_shared =
        include_str!("../fixtures/regression/stage-07a-cached-module-depth/shared.ln");
    let cached = source_set(
        cached_entry,
        &[("a.ln", cached_a), ("shared.ln", cached_shared)],
    );
    let outcome = compile_with(
        &cached,
        CompileConfig {
            modules: ModuleLimits {
                max_modules: 3,
                max_depth: 1,
            },
            ..CompileConfig::default()
        },
        128,
    );
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::ModuleDepthLimit);
    assert_primary(cached_a, 2, "\"shared.ln\"", diagnostic);
}

#[test]
fn spec_6_2_regression_over_budget_missing_dependency_is_rejected_before_provider_read() {
    let entry = include_str!("../fixtures/regression/stage-07a-over-budget-missing.ln");
    for (limits, expected) in [
        (
            ModuleLimits {
                max_modules: 1,
                max_depth: 32,
            },
            ErrorCode::ModuleCountLimit,
        ),
        (
            ModuleLimits {
                max_modules: 8,
                max_depth: 0,
            },
            ErrorCode::ModuleDepthLimit,
        ),
        (
            ModuleLimits {
                max_modules: 1,
                max_depth: 0,
            },
            ErrorCode::ModuleCountLimit,
        ),
    ] {
        let sources = source_set(entry, &[]);
        let mut provider = RecordingProvider::new(&sources);
        let outcome = check_recording_provider(&mut provider, limits);
        let diagnostic = provider_diagnostic(&outcome);
        assert_eq!(diagnostic.code(), expected);
        assert_primary(entry, 0, "\"missing.ln\"", diagnostic);
        assert_eq!(provider.reads(), ["main.ln"]);

        let mut expected_sources = SourceMap::new();
        expected_sources.add_source("main.ln", entry);
        assert_eq!(&outcome.sources, &expected_sources);
    }

    let sources = source_set(entry, &[]);
    let mut provider = RecordingProvider::new(&sources).failing("missing.ln");
    let outcome = check_recording_provider(
        &mut provider,
        ModuleLimits {
            max_modules: 1,
            max_depth: 32,
        },
    );
    assert_eq!(
        provider_diagnostic(&outcome).code(),
        ErrorCode::ModuleCountLimit
    );
    assert_eq!(provider.reads(), ["main.ln"]);
}

#[test]
fn spec_10_1_provider_exact_boundaries_and_entry_limits_keep_their_contract() {
    let entry = "use \"a.ln\" as a; let out = 1; render 1ms;";
    let a = "use \"b.ln\" as b; export let value = 1;";
    let sources = source_set(entry, &[("a.ln", a), ("b.ln", "export let value = 2;")]);
    let mut provider = RecordingProvider::new(&sources);
    let outcome = check_recording_provider(
        &mut provider,
        ModuleLimits {
            max_modules: 3,
            max_depth: 2,
        },
    );
    outcome
        .result
        .expect("three unique modules at depth two exactly fit");
    assert_eq!(provider.reads(), ["main.ln", "a.ln", "b.ln"]);

    let plain = "let out = 1; render 1ms;";
    let sources = source_set(plain, &[]);
    let mut provider = RecordingProvider::new(&sources);
    let outcome = check_recording_provider(
        &mut provider,
        ModuleLimits {
            max_modules: 0,
            max_depth: 32,
        },
    );
    let diagnostic = provider_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::ModuleCountLimit);
    assert_eq!(diagnostic.primary().span().start(), 0);
    assert_eq!(diagnostic.primary().span().end(), 0);
    assert_eq!(provider.reads(), ["main.ln"]);
    let mut expected_sources = SourceMap::new();
    expected_sources.add_source("main.ln", plain);
    assert_eq!(&outcome.sources, &expected_sources);

    let mut provider = RecordingProvider::new(&sources);
    check_recording_provider(
        &mut provider,
        ModuleLimits {
            max_modules: 1,
            max_depth: 0,
        },
    )
    .result
    .expect("an entry without imports fits depth zero");
    assert_eq!(provider.reads(), ["main.ln"]);
}

#[test]
fn spec_6_2_provider_missing_and_io_errors_remain_when_budgets_allow_loading() {
    let entry = include_str!("../fixtures/regression/stage-07a-over-budget-missing.ln");
    let sources = source_set(entry, &[]);
    let mut provider = RecordingProvider::new(&sources);
    let outcome = check_recording_provider(&mut provider, ModuleLimits::default());
    let diagnostic = provider_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::MissingModule);
    assert_primary(entry, 0, "\"missing.ln\"", diagnostic);
    assert_eq!(provider.reads(), ["main.ln", "missing.ln"]);

    let mut provider = RecordingProvider::new(&sources).failing("missing.ln");
    let outcome = check_recording_provider(&mut provider, ModuleLimits::default());
    match &outcome.result {
        Err(linen::ModuleError::Provider(error)) => {
            assert_eq!(error.message(), "injected provider read failure");
        }
        other => panic!("expected the injected provider error, got {other:?}"),
    }
    assert_eq!(provider.reads(), ["main.ln", "missing.ln"]);
}

#[test]
fn spec_5_16_provider_repeated_diamond_and_cycle_imports_keep_cached_behavior() {
    let core = "export let value = 1;";
    let a = "use \"core.ln\" as core; export let a = core.value;";
    let b = "use \"core.ln\" as core; export let b = core.value;";
    let entry = concat!(
        "use \"a.ln\" as a; use \"b.ln\" as b; ",
        "use \"core.ln\" as one; use \"core.ln\" as two; ",
        "let out = a.a + b.b + one.value + two.value; render 1ms;"
    );
    let sources = source_set(entry, &[("core.ln", core), ("a.ln", a), ("b.ln", b)]);
    let mut provider = RecordingProvider::new(&sources);
    check_recording_provider(&mut provider, ModuleLimits::default())
        .result
        .expect("diamond and repeated canonical imports must compile");
    assert_eq!(provider.reads(), ["main.ln", "a.ln", "core.ln", "b.ln"]);

    let entry = "use \"a.ln\" as a; let out = 1; render 1ms;";
    let a = "use \"main.ln\" as main; export let value = 1;";
    let sources = source_set(entry, &[("a.ln", a)]);
    let mut provider = RecordingProvider::new(&sources);
    let outcome = check_recording_provider(&mut provider, ModuleLimits::default());
    let diagnostic = provider_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::ModuleCycle);
    assert_primary(a, 1, "\"main.ln\"", diagnostic);
    assert_eq!(provider.reads(), ["main.ln", "a.ln"]);
}

#[test]
fn spec_10_1_source_token_and_ast_budgets_are_aggregate() {
    let entry = "use \"lib.ln\" as lib; let out = lib.tone(1); render 1ms;";
    let library = "export let tone = (freq: Sig): Sig => ensure_finite32(freq);";
    let sources = source_set(entry, &[("lib.ln", library)]);

    let total_bytes = entry.len() + library.len();
    let exact_bytes = CompileConfig {
        max_source_bytes: total_bytes,
        ..CompileConfig::default()
    };
    compile_with(&sources, exact_bytes, 128)
        .result
        .expect("exact source bytes fit");
    let outcome = compile_with(
        &sources,
        CompileConfig {
            max_source_bytes: total_bytes - 1,
            ..exact_bytes
        },
        128,
    );
    assert_eq!(source_diagnostic(&outcome).code(), ErrorCode::SourceLimit);

    let mut map = SourceMap::new();
    let entry_id = map.add_source("main.ln", entry);
    let library_id = map.add_source("lib.ln", library);
    let total_tokens =
        lex(entry, entry_id).unwrap().len() + lex(library, library_id).unwrap().len();
    let exact_tokens = CompileConfig {
        parser: ParserConfig {
            max_tokens: total_tokens,
            ..ParserConfig::default()
        },
        ..exact_bytes
    };
    compile_with(&sources, exact_tokens, 128)
        .result
        .expect("independently counted tokens fit");
    let outcome = compile_with(
        &sources,
        CompileConfig {
            parser: ParserConfig {
                max_tokens: total_tokens - 1,
                ..exact_tokens.parser
            },
            ..exact_tokens
        },
        128,
    );
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::TokenLimit);
    assert_eq!(diagnostic.primary().span().source().index(), 1);
    assert_eq!(diagnostic.primary().span().start(), library.len());
    assert_eq!(diagnostic.primary().span().end(), library.len());

    let exact_nodes = CompileConfig {
        parser: ParserConfig {
            max_nodes: 8,
            ..ParserConfig::default()
        },
        ..exact_bytes
    };
    compile_with(&sources, exact_nodes, 128)
        .result
        .expect("eight manually counted AST nodes fit");
    let outcome = compile_with(
        &sources,
        CompileConfig {
            parser: ParserConfig {
                max_nodes: 7,
                ..exact_nodes.parser
            },
            ..exact_nodes
        },
        128,
    );
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::AstNodeLimit);
    assert_primary(library, 1, "ensure_finite32", diagnostic);
}

#[test]
fn spec_5_16_unreachable_supplied_files_are_not_loaded() {
    let entry = "let out = 1; render 1ms;";
    let mut sources = source_set(entry, &[]);
    sources.add_module("broken.ln", "@").unwrap();
    let outcome = compile_with(&sources, CompileConfig::default(), 128);
    outcome
        .result
        .as_ref()
        .expect("unreachable invalid source is ignored");

    let mut expected = SourceMap::new();
    expected.add_source("main.ln", entry);
    assert_eq!(outcome.sources, expected);
}

#[test]
fn spec_5_16_same_basenames_and_repeated_aliases_share_only_the_canonical_module() {
    let entry = concat!(
        "use \"one/util.ln\" as one; use \"two/util.ln\" as two; ",
        "use \"one/util.ln\" as repeated; ",
        "let out = one.value + two.value + repeated.value; render 1ms;"
    );
    let sources = source_set(
        entry,
        &[
            ("one/util.ln", "export let value = 1;"),
            ("two/util.ln", "export let value = 2;"),
        ],
    );
    let outcome = compile_with(&sources, CompileConfig::default(), 128);
    let program = outcome.result.as_ref().expect("canonical aliases compile");
    assert_eq!(common::vm_values(program), vec![4.0; 48]);

    let mut expected = SourceMap::new();
    expected.add_source("main.ln", entry);
    expected.add_source("one/util.ln", "export let value = 1;");
    expected.add_source("two/util.ln", "export let value = 2;");
    assert_eq!(outcome.sources, expected);
}

#[test]
fn spec_7_4_module_audio_preserves_partitions_reset_and_debug_stripping() {
    let expected = common::vm_values(&compile_ok(&two_library_set(), 128));
    for block_size in [1, 3, 64, 128, 256] {
        let program = compile_ok(&two_library_set(), block_size);
        assert_eq!(
            common::vm_values(&program),
            expected,
            "block size {block_size}"
        );
        common::assert_reset_repeats(&program, &expected);
    }

    let mut stripped = compile_ok(&two_library_set(), 128);
    stripped.bytecode.strip_debug_info();
    assert!(stripped.bytecode.debug_origins.is_none());
    assert_eq!(common::vm_values(&stripped), expected);
}

#[test]
fn spec_9_stage7a_two_library_fixture_preserves_analytic_audio() {
    let entry = include_str!("../fixtures/valid/stage-07a/main.ln");
    let math = include_str!("../fixtures/valid/stage-07a/lib/math.ln");
    let osc = include_str!("../fixtures/valid/stage-07a/lib/osc.ln");
    let program = compile_ok(
        &source_set(entry, &[("lib/math.ln", math), ("lib/osc.ln", osc)]),
        128,
    );
    assert_audio(&program, 0.5);
}

#[test]
fn spec_5_8_check_modules_owns_sources_and_symbols() {
    let outcome = check_modules(&two_library_set(), CompileConfig::default());
    let typed = outcome
        .result
        .as_ref()
        .expect("typed module graph should check");
    assert_eq!(typed.entry.index(), 0);
    assert_eq!(typed.modules.len(), 5);
    assert!(!outcome.symbols.is_empty());
    assert_eq!(typed.entry_program().render.render_samples, 48);
    assert!(outcome.sources.get(typed.modules[1].source).is_some());
}

#[test]
fn spec_4_14_library_out_is_an_ordinary_exported_name() {
    let library = "export let out: Float = 2;";
    let entry = "use \"lib.ln\" as lib; let out = lib.out; render 1ms;";
    let program = compile_ok(&source_set(entry, &[("lib.ln", library)]), 128);
    assert_eq!(common::vm_values(&program), vec![2.0; 48]);
}

#[test]
fn spec_5_16_unused_loaded_modules_are_checked_and_duplicate_exports_fail() {
    let entry = "use \"lib.ln\" as unused; let out = 1; render 1ms;";
    let unknown = "let value = unknown;";
    let outcome = compile_with(
        &source_set(entry, &[("lib.ln", unknown)]),
        CompileConfig::default(),
        128,
    );
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::UnknownName);
    assert_primary(unknown, 1, "unknown", diagnostic);

    let duplicate = "export let value = 1; export let value = 2;";
    let outcome = compile_with(
        &source_set(entry, &[("lib.ln", duplicate)]),
        CompileConfig::default(),
        128,
    );
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::DuplicateBinding);
    assert_eq!(
        diagnostic.primary().span(),
        span_of_last(duplicate, 1, "value")
    );
    assert_eq!(diagnostic.secondary().len(), 1);
    assert_eq!(
        diagnostic.secondary()[0].span(),
        span_of(duplicate, 1, "value")
    );
}

#[test]
fn spec_4_14_unknown_aliases_and_cross_kind_references_have_stable_codes() {
    let entry = "let out = missing.value; render 1ms;";
    let outcome = compile_with(&source_set(entry, &[]), CompileConfig::default(), 128);
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::UnknownName);
    assert_primary(entry, 0, "missing", diagnostic);

    let library = concat!(
        "export let value = 1; ",
        "export let compute = (): Float => 2;"
    );
    let function_as_value = "use \"lib.ln\" as lib; let out = lib.compute; render 1ms;";
    let outcome = compile_with(
        &source_set(function_as_value, &[("lib.ln", library)]),
        CompileConfig::default(),
        128,
    );
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::UnknownName);
    assert_primary(function_as_value, 0, "lib.compute", diagnostic);

    let value_as_callee = "use \"lib.ln\" as lib; let out = lib.value(); render 1ms;";
    let outcome = compile_with(
        &source_set(value_as_callee, &[("lib.ln", library)]),
        CompileConfig::default(),
        128,
    );
    let diagnostic = source_diagnostic(&outcome);
    assert_eq!(diagnostic.code(), ErrorCode::UnknownFunction);
    assert_primary(value_as_callee, 0, "lib.value", diagnostic);
}

#[test]
fn spec_4_6_module_parser_exports_types_and_qualified_patterns_with_exact_budgets() {
    let mut sources = SourceMap::new();
    let library_id = sources.add_source("lib.ln", "export type Empty = {};");
    let library_source = "export type Empty = {};";
    let library = parse_module_with_config(
        library_source,
        library_id,
        ModuleKind::Library,
        ParserConfig {
            max_nodes: 1,
            ..ParserConfig::default()
        },
    )
    .expect("an exported type is exactly one AST node");
    assert_eq!(library.node_count, 1);
    assert!(library.declarations[0].exported);
    let TopDecl::Type(declaration) = &library.declarations[0].declaration else {
        panic!("the library declaration must be a type");
    };
    assert_eq!(
        declaration.span,
        SourceSpan::new(library_id, 7, library_source.len()).unwrap()
    );
    assert_eq!(
        library.declarations[0].span,
        SourceSpan::new(library_id, 0, library_source.len()).unwrap()
    );

    let entry_source = "use \"lib.ln\" as lib; let thing = lib.Thing {}; let out = match thing { | lib.Sine => 1, }; render 1ms;";
    let entry_id = sources.add_source("main.ln", entry_source);
    let exact = ParserConfig {
        max_nodes: 9,
        ..ParserConfig::default()
    };
    let entry = parse_module_with_config(entry_source, entry_id, ModuleKind::Entry, exact)
        .expect("nine manually counted module nodes fit");
    assert_eq!(entry.node_count, 9);

    let TopDecl::Let(thing) = &entry.declarations[0].declaration else {
        panic!("the first entry declaration must be a binding");
    };
    let ExprKind::Constructor { path, fields } = &thing.value.kind else {
        panic!("the first value must be a qualified constructor");
    };
    assert_eq!(path.name, "Thing");
    assert_eq!(
        path.namespace.as_deref().map(|name| name.name.as_str()),
        Some("lib")
    );
    assert!(fields.is_empty());

    let TopDecl::Let(output) = &entry.declarations[1].declaration else {
        panic!("the second entry declaration must be the output binding");
    };
    let ExprKind::Match { arms, .. } = &output.value.kind else {
        panic!("the output must be a match");
    };
    let PatternKind::Constructor { path, fields } = &arms[0].pattern.kind else {
        panic!("the arm must be a qualified constructor pattern");
    };
    assert_eq!(path.name, "Sine");
    assert_eq!(
        path.namespace.as_deref().map(|name| name.name.as_str()),
        Some("lib")
    );
    assert!(fields.is_none());

    let diagnostic = parse_module_with_config(
        entry_source,
        entry_id,
        ModuleKind::Entry,
        ParserConfig {
            max_nodes: 8,
            ..exact
        },
    )
    .expect_err("render exceeds the exact module node budget");
    assert_eq!(diagnostic.code(), ErrorCode::AstNodeLimit);
    assert_primary(entry_source, 1, "render", &diagnostic);
}
