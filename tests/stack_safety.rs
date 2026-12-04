use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use linen::syntax::{ExprKind, parse};
use linen::{ErrorCode, SourceId, SourceMap};

static NEXT_TEMP_ID: AtomicUsize = AtomicUsize::new(0);

fn source_id() -> SourceId {
    SourceMap::new().add_source("stack-safety.ln", "")
}

fn binary_source(operators: usize) -> String {
    format!("let out = 1{}; render 1ms;\n", " + 1".repeat(operators))
}

fn pipeline_source(operators: usize) -> String {
    format!(
        "let id = (x: Sig): Sig => x;\nlet out = 1{}; render 1ms;\n",
        " |> id".repeat(operators)
    )
}

struct TempSource {
    directory: PathBuf,
    path: PathBuf,
}

impl TempSource {
    fn new(name: &str, contents: &str) -> Self {
        let unique = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let directory =
            std::env::temp_dir().join(format!("linen-6h-stack-{}-{unique}", std::process::id()));
        let path = directory.join(name);
        fs::create_dir_all(&directory).expect("temporary directory should be created");
        fs::write(&path, contents).expect("temporary source should be written");
        Self { directory, path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn check(&self) -> Output {
        Command::new(env!("CARGO_BIN_EXE_linen"))
            .arg("check")
            .arg(self.path())
            .output()
            .expect("linen subprocess should run")
    }
}

impl Drop for TempSource {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

fn assert_depth_diagnostic(output: &Output, operator: &str) {
    assert_eq!(
        output.status.code(),
        Some(1),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("error[E1102]"), "stderr: {stderr}");
    assert!(stderr.contains(operator), "stderr: {stderr}");
    assert!(!stderr.contains("stack overflow"), "stderr: {stderr}");
}

#[test]
fn spec_6h_1_binary_and_pipeline_height_boundaries_are_exact() {
    let accepted_binary = binary_source(128);
    let program = parse(&accepted_binary, source_id()).expect("height 128 is accepted");
    let out = &program.bindings()[0].value;
    assert_eq!(out.depth(), 128);
    assert!(matches!(out.kind, ExprKind::Binary { .. }));

    let rejected_binary = binary_source(129);
    let diagnostic = parse(&rejected_binary, source_id()).expect_err("height 129 is rejected");
    let operator = rejected_binary.match_indices('+').nth(128).unwrap().0;
    assert_eq!(diagnostic.code(), ErrorCode::ExpressionDepthLimit);
    assert_eq!(diagnostic.primary().span().source(), source_id());
    assert_eq!(
        (
            diagnostic.primary().span().start(),
            diagnostic.primary().span().end()
        ),
        (operator, operator + 1)
    );

    let accepted_pipeline = pipeline_source(128);
    let program = parse(&accepted_pipeline, source_id()).expect("pipeline height 128 is accepted");
    assert_eq!(program.bindings()[0].value.depth(), 128);
    let rejected_pipeline = pipeline_source(129);
    let diagnostic = parse(&rejected_pipeline, source_id()).expect_err("height 129 is rejected");
    let operator = rejected_pipeline.match_indices("|>").nth(128).unwrap().0;
    assert_eq!(diagnostic.code(), ErrorCode::ExpressionDepthLimit);
    assert_eq!(
        (
            diagnostic.primary().span().start(),
            diagnostic.primary().span().end()
        ),
        (operator, operator + 2)
    );
}

#[test]
fn spec_6h_1_mixed_children_use_actual_tree_height() {
    let source = "let out = 1 + (2 + 3); render 1s;";
    let diagnostic = parse(source, source_id()).expect("the default depth accepts the expression");
    assert_eq!(diagnostic.bindings()[0].value.depth(), 3);

    let config = linen::syntax::ParserConfig {
        max_depth: 2,
        ..linen::syntax::ParserConfig::default()
    };
    let diagnostic = linen::syntax::parse_with_config(source, source_id(), config)
        .expect_err("outer binary creates height three");
    assert_eq!(diagnostic.code(), ErrorCode::ExpressionDepthLimit);
    assert_eq!(
        diagnostic.primary().span(),
        linen::SourceSpan::new(source_id(), 12, 13).unwrap()
    );
}

#[test]
fn spec_6h_1_debug_and_release_subprocesses_finish_without_stack_overflow() {
    for source in [
        TempSource::new("accepted-binary.ln", &binary_source(128)),
        TempSource::new("rejected-binary.ln", &binary_source(4_990)),
        TempSource::new("accepted-pipeline.ln", &pipeline_source(128)),
        TempSource::new("rejected-pipeline.ln", &pipeline_source(4_990)),
    ] {
        let output = source.check();
        if source
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("accepted")
        {
            assert!(
                output.status.success(),
                "{}: {}",
                source.path().display(),
                String::from_utf8_lossy(&output.stderr)
            );
        } else {
            assert_depth_diagnostic(&output, "exceeds the configured maximum depth of 128");
        }
    }
}

#[test]
fn spec_6h_1_zero_structural_depth_accepts_only_leaf_expressions() {
    let config = linen::syntax::ParserConfig {
        max_depth: 0,
        ..linen::syntax::ParserConfig::default()
    };
    linen::syntax::parse_with_config("let out = 1; render 1s;", source_id(), config)
        .expect("a leaf has height zero");
    let source = "let out = 1 + 2; render 1s;";
    let diagnostic = linen::syntax::parse_with_config(source, source_id(), config)
        .expect_err("a binary expression has height one");
    assert_eq!(diagnostic.code(), ErrorCode::ExpressionDepthLimit);
    assert_eq!(
        diagnostic.primary().span(),
        linen::SourceSpan::new(source_id(), 12, 13).unwrap()
    );
}
