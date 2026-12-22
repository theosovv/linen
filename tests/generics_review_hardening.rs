mod common;

use linen::kernel::{FrameKernel, FrameKernelIr};
use linen::vm::VmConfig;
use linen::{ErrorCode, RenderConfig};

fn safe_values(program: &linen::CompiledProgram) -> Vec<f32> {
    let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
    let mut kernel = FrameKernel::new(
        &ir,
        VmConfig {
            sample_rate: program.config.sample_rate,
            block_size: program.config.block_size,
            ..VmConfig::default()
        },
    )
    .unwrap();
    let frames = program.typed.render.render_samples as usize;
    let mut out = Vec::with_capacity(frames);
    let mut block = vec![0.0_f32; program.config.block_size];
    let mut done = 0;
    while done < frames {
        let count = (frames - done).min(program.config.block_size);
        kernel.render_into(&mut block[..count]).unwrap();
        out.extend_from_slice(&block[..count]);
        done += count;
    }
    out
}

#[test]
fn spec_4_11_adr0054_mapper_inference_fixture_compiles_and_has_expected_value() {
    let source = include_str!("../fixtures/regression/stage-08c8-generic-mapper-inference.ln");
    let outcome = common::compile_with_stdlib(source, RenderConfig::default());
    let program = outcome.result.unwrap_or_else(|error| {
        panic!(
            "ADR 0054 mapper inference fixture must compile: {:?}",
            error
                .as_diagnostic()
                .map(|d| (d.code(), d.primary().message()))
        )
    });
    let expected = ((0.4_f64 * 2.0) + (0.4_f64 * 2.0)) as f32;
    let values = common::vm_values(&program);
    assert_eq!(values, vec![expected; 48]);
    assert_eq!(safe_values(&program), values);
}

#[test]
fn spec_4_11_pure_inline_parameter_substitution_in_fold_is_allowed_and_exact() {
    let source = include_str!("../fixtures/regression/stage-08c8-pure-inline-fold.ln");
    let outcome = common::compile_with_stdlib(source, RenderConfig::default());
    let program = outcome.result.unwrap_or_else(|error| {
        panic!(
            "pure inline parameter fold must compile: {:?}",
            error
                .as_diagnostic()
                .map(|d| (d.code(), d.primary().message()))
        )
    });
    let values: [f32; 4] = [0.5, 1.0, 2.0, 4.0];
    let expected_doubled = values.iter().map(|v| v * 2.0).sum::<f32>();
    let expected_inferred = values.iter().map(|v| v * 3.0).sum::<f32>();
    let expected = expected_doubled + expected_inferred * 0.1_f32;
    let vm = common::vm_values(&program);
    assert_eq!(vm, vec![expected; 48]);
    assert_eq!(safe_values(&program), vm);
}

#[test]
fn spec_4_11_impure_inline_parameter_substitution_in_fold_keeps_e2310_origin() {
    let source = r#"
let apply = <T, U>(value: T, mapper: (T) => U): U => mapper(value);
let bank: Store<Sig, 1> = store_from_seq([0.0]);
let values: Seq<Sig, 2> = [1.0, 2.0];
let result: Sig = fold_seq(values, 0.0, (state, element) => state + apply<Sig, Sig>(element, (v) => store_set(bank, u64(0), v)));
let out = result;
render 0.125ms;
"#;
    let outcome = common::compile_with_stdlib(source, RenderConfig::default());
    let diagnostic = outcome
        .result
        .expect_err("store_set inside fold via inline parameter must fail")
        .as_diagnostic()
        .expect("diagnostic")
        .clone();
    assert_eq!(diagnostic.code(), ErrorCode::InvalidEventUsage);
    assert_eq!(diagnostic.primary().span().source().index(), 0);
    common::assert_primary(
        source,
        &diagnostic,
        "fold_seq(values, 0.0, (state, element) => state + apply<Sig, Sig>(element, (v) => store_set(bank, u64(0), v)))",
    );

    let emit_source = r#"
event output bus: Events<Sig, 2>;
let helper = (value: Sig, mapper: (Sig) => Sig): Sig => mapper(value);
let values: Seq<Sig, 1> = [1.0];
let out: Sig = fold_seq(values, 0.0, (state, element) => state + helper(element, (v) => { let r = emit(bus, v); element }));
render 0.125ms;
"#;
    let emit_outcome = common::compile_with_stdlib(emit_source, RenderConfig::default());
    let emit_diag = emit_outcome
        .result
        .expect_err("emit inside fold via inline parameter must fail")
        .as_diagnostic()
        .expect("diagnostic")
        .clone();
    assert_eq!(emit_diag.code(), ErrorCode::InvalidEventUsage);
    assert_eq!(emit_diag.primary().span().source().index(), 0);
}

#[test]
fn spec_4_11_conflicting_mapper_result_types_still_fail_e2100() {
    let source = "let apply = <T, U>(value: T, mapper: (T) => U): U => mapper(value);\nlet answer = apply(0.4, (input) => input * 2);\nlet use_one: U64 = answer;\nlet out = 0.0;\nrender 1ms;";
    // U is inferred from lambda body as Float; binding answer to U64 must fail type mismatch (E2100).
    let outcome = common::compile_with_stdlib(source, RenderConfig::default());
    let error = outcome
        .result
        .expect_err("Float mapper result cannot bind to U64");
    let diagnostic = error.as_diagnostic().expect("type diagnostic");
    assert_eq!(diagnostic.code(), ErrorCode::TypeMismatch);
}
