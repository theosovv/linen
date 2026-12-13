mod common;

#[path = "../../../test-support/reference/stress.rs"]
mod stress;

use common::{Backend, assert_bitwise, render, render_config};
use linen::{CompileConfig, OptimizationLevel, compile_modules, compile_with_config};

#[test]
fn spec_10_2_compiled_source_dsp_stress_16_matches_native_vm_bitwise() {
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let config = CompileConfig {
            optimization,
            ..CompileConfig::default()
        };
        let source = compile_modules(&stress::sources(), config, render_config(128, 48_000))
            .unwrap()
            .result
            .unwrap();
        let native = compile_with_config(
            "source_dsp_stress_16_native.ln",
            &stress::native_entry(),
            config,
            render_config(128, 48_000),
        )
        .unwrap()
        .result
        .unwrap();
        let (native, None) = render(&native, Backend::Vm, &[128, 1, 3, 64, 7]) else {
            panic!("native stress must render")
        };
        for backend in [Backend::Vm, Backend::Safe, Backend::Compiled] {
            let (actual, error) = render(&source, backend, &[128, 1, 3, 64, 7]);
            assert_eq!(error, None, "{optimization:?}/{backend:?}");
            assert_bitwise(&actual, &native);
        }
    }
}
