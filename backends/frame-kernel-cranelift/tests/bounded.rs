mod common;

use common::{Backend, assert_bitwise};
use linen::vm::VmRuntimeError;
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
    .expect("bounded source must compile")
}

#[test]
fn spec_4_11_backends_preserve_generic_store_samples_and_reset() {
    let program = program(
        "let second = <T, const N: U64>(input: Seq<T, N>, index: U64): T => seq_get(input, index);\nlet bank: Store<Sig, 3> = store_from_seq([0.1, 0.2, 0.3]);\nlet before = store_get(bank, u64(1));\nlet changed = store_set(bank, u64(1), second<Sig, 2>([0.4, 0.75], u64(1)));\nlet after = store_get(bank, u64(1));\nlet out = before + after * 0;\nrender 0.375ms;",
    );
    for backend in [Backend::Vm, Backend::Safe, Backend::Compiled] {
        let (actual, error) = common::render(&program, backend, &[1, 2, 3]);
        assert_eq!(error, None, "backend {backend:?}");
        assert_eq!(actual, [0.2, 0.75, 0.75], "backend {backend:?}");
    }
}

#[test]
fn spec_4_11_backends_preserve_bounds_identity_and_origin() {
    let program = program(
        "let bank: Store<Sig, 1> = store_from_seq([0.1]);\nlet out = store_get(bank, u64(1));\nrender 0.125ms;",
    );
    for backend in [Backend::Vm, Backend::Safe, Backend::Compiled] {
        let (_, error) = common::render(&program, backend, &[1]);
        let error = error.expect("backend must reject the invalid index");
        assert!(
            matches!(
                error,
                VmRuntimeError::BoundsCheckFailed {
                    store: Some(0),
                    capacity: 1,
                    index: 1,
                    sample_index: 0,
                    ..
                }
            ),
            "{error:?}"
        );
        let diagnostic = linen::render::runtime_error_diagnostic(&program, error)
            .expect("backend bounds origin must resolve");
        assert_eq!(diagnostic.code(), ErrorCode::BoundsCheckFailed);
        assert_eq!(diagnostic.sample_index(), Some(0));
        let span = diagnostic.primary().span();
        let source = "let bank: Store<Sig, 1> = store_from_seq([0.1]);\nlet out = store_get(bank, u64(1));\nrender 0.125ms;";
        let start = source.find("store_get(bank").unwrap();
        assert_eq!(
            (span.start(), span.end()),
            (start, start + "store_get(bank, u64(1))".len())
        );
    }
}

#[test]
fn spec_4_11_compiled_store_reset_repeats_fresh_engine_samples() {
    let program = program(
        "let bank: Store<Sig, 1> = store_from_seq([0.1]);\nlet before = store_get(bank, u64(0));\nlet changed = store_set(bank, u64(0), 0.6);\nlet after = store_get(bank, u64(0));\nlet out = before + after * 0;\nrender 0.375ms;",
    );
    let (expected, error) = common::render(&program, Backend::Vm, &[1, 2]);
    assert_eq!(error, None);
    let (actual, error) = common::render(&program, Backend::Compiled, &[2, 1]);
    assert_eq!(error, None);
    assert_bitwise(&actual, &expected);
}
