mod common;

use common::{Backend, assert_bitwise};
use linen::{ErrorCode, RenderConfig, compile};

fn program(source: &str) -> linen::CompiledProgram {
    compile(
        source,
        RenderConfig {
            sample_rate: 8_000,
            block_size: 2,
            ..RenderConfig::default()
        },
    )
    .unwrap()
    .result
    .expect("bounded CFG source must compile")
}

#[test]
fn spec_4_11_all_backends_execute_fold_and_each_with_identical_samples() {
    let fold = program(
        "let values: Seq<Sig, 3> = [0.1, 0.2, 0.3];\nlet sum: Sig = fold_seq(values, 0.0, (state, element) => state + element);\nlet out = sum;\nrender 0.375ms;",
    );
    let each = program(
        "let values: Seq<Sig, 3> = [0.1, 0.2, 0.3];\nlet bank: Store<Sig, 1> = store_from_seq([0.0]);\nlet effects = each_seq(values, (element) => store_set(bank, u64(0), element));\nlet out = store_get(bank, u64(0));\nrender 0.375ms;",
    );
    for backend in [Backend::Vm, Backend::Safe, Backend::Compiled] {
        let (fold_values, fold_error) = common::render(&fold, backend, &[1, 2, 3]);
        assert_eq!(fold_error, None, "backend {backend:?}");
        assert_eq!(fold_values, [0.6, 0.6, 0.6], "backend {backend:?}");
        let (each_values, each_error) = common::render(&each, backend, &[1, 2, 3]);
        assert_eq!(each_error, None, "backend {backend:?}");
        assert_eq!(each_values, [0.3, 0.3, 0.3], "backend {backend:?}");
    }
}

#[test]
fn spec_4_11_all_backends_execute_only_the_selected_runtime_match_arm() {
    let program = program(
        "type Choice = | A { value: Sig } | B { value: Sig };\nlet choices: Seq<Choice, 2> = [A { value: 0.25 }, B { value: 0.2 }];\nlet selected = seq_get(choices, u64(0));\nlet result = match selected { | A { value } => value | B { value } => select32(ensure(false), value, 0.0) };\nlet out = result;\nrender 0.125ms;",
    );
    let (expected, error) = common::render(&program, Backend::Vm, &[1]);
    assert_eq!(error, None);
    for backend in [Backend::Safe, Backend::Compiled] {
        let (actual, error) = common::render(&program, backend, &[1]);
        assert_eq!(error, None, "backend {backend:?}");
        assert_bitwise(&actual, &expected);
    }
}

#[test]
fn spec_4_11_compiled_selected_arm_error_preserves_nested_origin() {
    let source = "type Choice = | A { value: Sig } | B { value: Sig };\nlet choices: Seq<Choice, 1> = [B { value: 0.2 }];\nlet selected = seq_get(choices, u64(0));\nlet result = match selected { | A { value } => value | B { value } => select32(ensure(false), value, 0.0) };\nlet out = result;\nrender 0.125ms;";
    let program = program(source);
    let (_, error) = common::render(&program, Backend::Compiled, &[1]);
    let error = error.expect("selected compiled arm must fail");
    let diagnostic = linen::render::runtime_error_diagnostic(&program, error)
        .expect("compiled selected-arm origin must resolve");
    assert_eq!(diagnostic.code(), ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(0));
    let start = source.find("ensure(false)").unwrap();
    assert_eq!(
        (
            diagnostic.primary().span().start(),
            diagnostic.primary().span().end()
        ),
        (start, start + "ensure(false)".len())
    );
}

#[test]
fn spec_4_11_compiled_stateful_loop_matches_reference_iteration() {
    let program = program(
        "let values: Seq<Sig, 3> = [800.0, 800.0, 800.0];\nlet bank: Store<Sig, 1> = store_from_seq([0.0]);\nlet effects = each_seq(values, (element) => store_set(bank, u64(0), narrow(phase(element))));\nlet out = store_get(bank, u64(0));\nrender 0.375ms;",
    );
    let (expected, error) = common::render(&program, Backend::Vm, &[1, 2, 3]);
    assert_eq!(error, None);
    assert_eq!(expected, [0.2, 0.5, 0.8]);
    for backend in [Backend::Safe, Backend::Compiled] {
        let (actual, error) = common::render(&program, backend, &[1, 2, 3]);
        assert_eq!(error, None, "backend {backend:?}");
        assert_bitwise(&actual, &expected);
    }
}

#[test]
fn spec_4_11_compiled_option_and_nested_loops_match_reference() {
    let option = program(
        "let values: Seq<Option<Sig>, 2> = [None, Some(0.4)];\nlet selected = seq_get(values, u64(1));\nlet result = match selected { | None => 0.0 | Some(value) => value };\nlet out = result;\nrender 0.125ms;",
    );
    let nested = program(
        "let outer: Seq<Sig, 2> = [1.0, 2.0];\nlet inner: Seq<Sig, 2> = [0.1, 0.2];\nlet result: Sig = fold_seq(outer, 0.0, (state, element) => { let subtotal: Sig = fold_seq(inner, 0.0, (nested, item) => nested + item); state + element + subtotal });\nlet out = result;\nrender 0.125ms;",
    );
    for backend in [Backend::Vm, Backend::Safe, Backend::Compiled] {
        let (option_values, error) = common::render(&option, backend, &[1]);
        assert_eq!(error, None, "backend {backend:?}");
        assert_eq!(option_values, [0.4], "backend {backend:?}");
        let (nested_values, error) = common::render(&nested, backend, &[1]);
        assert_eq!(error, None, "backend {backend:?}");
        assert_eq!(nested_values, [3.6], "backend {backend:?}");
    }
}
