mod common;

#[path = "../../../test-support/reference/kernel_generator.rs"]
mod kernel_generator;

use common::{Backend, assert_bitwise, render, render_config};
use linen::module::ModuleSourceSet;
use linen::render::runtime_error_diagnostic;
use linen::{
    CompileConfig, ErrorCode, OptimizationLevel, compile, compile_modules, compile_with_config,
};

#[derive(Clone, Copy)]
enum Family {
    Mixing,
    Oscillators,
    Filters,
    Envelopes,
    Random,
}

impl Family {
    fn module(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Mixing => (
                "stdlib/mixing.ln",
                "mixing",
                include_str!("../../../stdlib/mixing.ln"),
            ),
            Self::Oscillators => (
                "stdlib/oscillators.ln",
                "oscillators",
                include_str!("../../../stdlib/oscillators.ln"),
            ),
            Self::Filters => (
                "stdlib/filters.ln",
                "filters",
                include_str!("../../../stdlib/filters.ln"),
            ),
            Self::Envelopes => (
                "stdlib/envelopes.ln",
                "envelopes",
                include_str!("../../../stdlib/envelopes.ln"),
            ),
            Self::Random => (
                "stdlib/random.ln",
                "random",
                include_str!("../../../stdlib/random.ln"),
            ),
        }
    }
}

struct Workload {
    name: &'static str,
    family: Family,
    call: &'static str,
}

const WORKLOADS: [Workload; 14] = [
    Workload {
        name: "gain",
        family: Family::Mixing,
        call: "mixing.gain(0.5, 0.25)",
    },
    Workload {
        name: "mix",
        family: Family::Mixing,
        call: "mixing.mix(0.5, 0.25, 0.5)",
    },
    Workload {
        name: "pan",
        family: Family::Mixing,
        call: "mixing.pan(0.5, 0)",
    },
    Workload {
        name: "sine",
        family: Family::Oscillators,
        call: "oscillators.sine(480)",
    },
    Workload {
        name: "phasor",
        family: Family::Oscillators,
        call: "oscillators.phasor(480)",
    },
    Workload {
        name: "saw",
        family: Family::Oscillators,
        call: "oscillators.saw(480)",
    },
    Workload {
        name: "square",
        family: Family::Oscillators,
        call: "oscillators.square(480)",
    },
    Workload {
        name: "triangle",
        family: Family::Oscillators,
        call: "oscillators.triangle(480)",
    },
    Workload {
        name: "saw_polyblep",
        family: Family::Oscillators,
        call: "oscillators.saw_polyblep(480)",
    },
    Workload {
        name: "square_polyblep",
        family: Family::Oscillators,
        call: "oscillators.square_polyblep(480)",
    },
    Workload {
        name: "one_pole",
        family: Family::Filters,
        call: "filters.one_pole_lowpass(0.5, 480)",
    },
    Workload {
        name: "biquad",
        family: Family::Filters,
        call: "filters.biquad_lowpass(0.5, 480, 0.707)",
    },
    Workload {
        name: "noise",
        family: Family::Random,
        call: "random.noise(42)",
    },
    Workload {
        name: "adsr",
        family: Family::Envelopes,
        call: "envelopes.adsr(true, 0.25, 0.5, 0.5, 0.25)",
    },
];

fn compile_source(workload: &Workload, optimization: OptimizationLevel) -> linen::CompiledProgram {
    let (path, alias, module) = workload.family.module();
    let entry = format!(
        "use \"{path}\" as {alias}; let out = {}; render 4ms;",
        workload.call
    );
    let mut sources = ModuleSourceSet::new("main.ln", entry).unwrap();
    sources
        .add_module(
            "stdlib/constants.ln",
            include_str!("../../../stdlib/constants.ln"),
        )
        .unwrap();
    sources.add_module(path, module).unwrap();
    compile_modules(
        &sources,
        CompileConfig {
            optimization,
            ..CompileConfig::default()
        },
        render_config(64, 48_000),
    )
    .unwrap()
    .result
    .unwrap_or_else(|_| panic!("{} must compile", workload.name))
}

#[test]
fn spec_7_5_vm_safe_and_compiled_source_algorithms_are_bitwise_equal() {
    for workload in &WORKLOADS {
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            let program = compile_source(workload, optimization);
            let (expected, expected_error) = render(&program, Backend::Vm, &[1, 3, 64, 7, 2]);
            assert_eq!(expected_error, None);
            for backend in [Backend::Safe, Backend::Compiled] {
                let (actual, error) = render(&program, backend, &[1, 3, 64, 7, 2]);
                assert_eq!(
                    error, None,
                    "{} {optimization:?} {backend:?}",
                    workload.name
                );
                assert_bitwise(&actual, &expected);
            }
        }
    }
}

#[test]
fn spec_8_4_compiled_generated_all_width_corpus_matches_vm() {
    for seed in 0..32 {
        let source = kernel_generator::program(seed);
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            let program = compile_with_config(
                "compiled-generated.ln",
                &source,
                CompileConfig {
                    optimization,
                    ..CompileConfig::default()
                },
                render_config(64, 48_000),
            )
            .unwrap()
            .result
            .unwrap_or_else(|error| panic!("seed {seed}: {error}\n{source}"));
            let (expected, expected_error) = render(&program, Backend::Vm, &[1, 3, 64, 7, 2]);
            for backend in [Backend::Safe, Backend::Compiled] {
                let (actual, error) = render(&program, backend, &[1, 3, 64, 7, 2]);
                assert_eq!(
                    error, expected_error,
                    "seed {seed}/{optimization:?}/{backend:?}"
                );
                assert_bitwise(&actual, &expected);
            }
        }
    }
}

#[test]
fn spec_5_20_compiled_math_phase_and_sample_rate_match_vm() {
    for sample_rate in [8_000, 44_100, 48_000, 96_000] {
        let source = "let out = narrow(sin64(phase(48)) + cos64(phase(96)) + sample_rate() * 0); render 4ms;";
        let program = compile(source, render_config(64, sample_rate))
            .unwrap()
            .result
            .unwrap();
        let (expected, None) = render(&program, Backend::Vm, &[1, 3, 64, 7]) else {
            panic!("sample-rate VM must render")
        };
        for backend in [Backend::Safe, Backend::Compiled] {
            let (actual, error) = render(&program, backend, &[1, 3, 64, 7]);
            assert_eq!(error, None);
            assert_bitwise(&actual, &expected);
        }
    }
}

#[test]
fn spec_5_20_compiled_errors_map_to_exact_vm_diagnostics_and_poison() {
    for source in [
        "let frequency = narrow(0) / narrow(0); let out = narrow(phase(frequency)); render 4ms;",
        "let value = narrow(0) / narrow(0); let out = ensure_finite32(value); render 4ms;",
        "let out = narrow(0) / narrow(0); render 4ms;",
    ] {
        let program = compile(source, render_config(64, 48_000))
            .unwrap()
            .result
            .unwrap();
        let (expected, expected_error) = render(&program, Backend::Vm, &[64]);
        let expected_error = expected_error.unwrap();
        for backend in [Backend::Safe, Backend::Compiled] {
            let (actual, error) = render(&program, backend, &[64]);
            assert_bitwise(&actual, &expected);
            assert_eq!(error, Some(expected_error), "{backend:?}: {source}");
            let expected_diagnostic = runtime_error_diagnostic(&program, expected_error).unwrap();
            let actual_diagnostic = runtime_error_diagnostic(&program, error.unwrap()).unwrap();
            assert_eq!(actual_diagnostic, expected_diagnostic);
        }
    }
}

#[test]
fn spec_4_8_7_ensure_matches_vm_safe_and_compiled() {
    for (source, expected_frame) in [
        (
            "let validation = ensure(true); let out = select32(validation, 0.25, 0.5); render 4ms;",
            None,
        ),
        (
            "let validation = ensure(false); let out = 0; render 4ms;",
            Some(0),
        ),
        (
            "let validation = ensure(phase(480) < 0.5); let out = 0; render 4ms;",
            Some(50),
        ),
    ] {
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            let program = compile_with_config(
                "ensure.ln",
                source,
                CompileConfig {
                    optimization,
                    ..CompileConfig::default()
                },
                render_config(64, 48_000),
            )
            .unwrap()
            .result
            .unwrap();
            let (expected, expected_error) = render(&program, Backend::Vm, &[1, 3, 64, 7, 2]);
            match (expected_frame, expected_error) {
                (None, None) => {}
                (
                    Some(expected),
                    Some(linen::vm::VmRuntimeError::CheckFailed { sample_index, .. }),
                ) => assert_eq!(sample_index, expected),
                (expected, actual) => {
                    panic!("unexpected VM result: expected {expected:?}, got {actual:?}")
                }
            }

            for backend in [Backend::Safe, Backend::Compiled] {
                let (actual, error) = render(&program, backend, &[1, 3, 64, 7, 2]);
                assert_bitwise(&actual, &expected);
                assert_eq!(
                    error, expected_error,
                    "{optimization:?}/{backend:?}: {source}"
                );
                if let Some(error) = error {
                    let expected_diagnostic =
                        runtime_error_diagnostic(&program, expected_error.unwrap()).unwrap();
                    let actual_diagnostic = runtime_error_diagnostic(&program, error).unwrap();
                    assert_eq!(actual_diagnostic, expected_diagnostic);
                }
            }
        }
    }
}

#[test]
fn spec_5_20_compiled_debug_stripping_preserves_samples() {
    let mut program = compile_source(&WORKLOADS[11], OptimizationLevel::Baseline);
    let (expected, None) = render(&program, Backend::Vm, &[64]) else {
        panic!("VM must render")
    };
    program.bytecode.strip_debug_info();
    for backend in [Backend::Safe, Backend::Compiled] {
        let (actual, error) = render(&program, backend, &[1, 3, 64]);
        assert_eq!(error, None);
        assert_bitwise(&actual, &expected);
    }
}

#[test]
fn spec_5_20_compiled_nan_signed_zero_and_word_rounding_match_independent_vectors() {
    let nan_program = compile(
        concat!(
            "let nan = narrow(0) / narrow(0); ",
            "let comparisons = select32(nan != nan, 1, 0) + select32(nan == nan, 1, 0) + select32(nan < 1, 1, 0) + select32(nan >= 1, 1, 0); ",
            "let finite = min32(nan, 2) + max32(nan, 2) + narrow(min64(wide(nan), 2) + max64(wide(nan), 2)); ",
            "let out = comparisons + finite; render 4ms;"
        ),
        render_config(64, 48_000),
    )
    .unwrap()
    .result
    .unwrap();
    for backend in [Backend::Vm, Backend::Safe, Backend::Compiled] {
        let (actual, error) = render(&nan_program, backend, &[64]);
        assert_eq!(error, None, "{backend:?}");
        assert_bitwise(&actual, &vec![9.0; 192]);
    }

    let zero_program = compile(
        "let negative = -narrow(0); let positive = narrow(0); let out = stereo(min32(negative, positive), max32(negative, positive)); render 4ms;",
        render_config(64, 48_000),
    )
    .unwrap()
    .result
    .unwrap();
    let expected_min = std::hint::black_box(-0.0_f32).min(std::hint::black_box(0.0_f32));
    let expected_max = std::hint::black_box(-0.0_f32).max(std::hint::black_box(0.0_f32));
    for backend in [Backend::Vm, Backend::Safe, Backend::Compiled] {
        let (actual, error) = render(&zero_program, backend, &[64]);
        assert_eq!(error, None, "{backend:?}");
        assert_eq!(actual[0].to_bits(), expected_min.to_bits(), "{backend:?}");
        assert_eq!(actual[1].to_bits(), expected_max.to_bits(), "{backend:?}");
    }

    for (literal, expected) in [
        ("0x0000000000000000", 0.0_f32),
        ("0x0000000000000001", 1.0_f32),
        ("0x0020000000000001", 9_007_199_254_740_993_u64 as f32),
        ("0xFFFFFFFFFFFFFFFF", u64::MAX as f32),
    ] {
        let source = format!("let out = narrow_u64({literal}); render 4ms;");
        let program = compile(&source, render_config(64, 48_000))
            .unwrap()
            .result
            .unwrap();
        for backend in [Backend::Vm, Backend::Safe, Backend::Compiled] {
            let (actual, error) = render(&program, backend, &[64]);
            assert_eq!(error, None, "{backend:?}: {literal}");
            assert_bitwise(&actual, &vec![expected; 192]);
        }
    }
}

fn compile_canonical(source: &str, optimization: OptimizationLevel) -> linen::CompiledProgram {
    let mut sources = ModuleSourceSet::new("main.ln", source).unwrap();
    for (path, module) in [
        (
            "stdlib/constants.ln",
            include_str!("../../../stdlib/constants.ln"),
        ),
        (
            "stdlib/mixing.ln",
            include_str!("../../../stdlib/mixing.ln"),
        ),
        (
            "stdlib/oscillators.ln",
            include_str!("../../../stdlib/oscillators.ln"),
        ),
        (
            "stdlib/filters.ln",
            include_str!("../../../stdlib/filters.ln"),
        ),
        (
            "stdlib/random.ln",
            include_str!("../../../stdlib/random.ln"),
        ),
    ] {
        sources.add_module(path, module).unwrap();
    }
    compile_modules(
        &sources,
        CompileConfig {
            optimization,
            ..CompileConfig::default()
        },
        render_config(64, 48_000),
    )
    .unwrap()
    .result
    .unwrap()
}

#[test]
fn spec_7g6_legacy_algorithms_are_rejected_before_backend_execution() {
    for call in [
        "gain(0.5, 0.25)",
        "mix(0.5, 0.25, 0.5)",
        "pan(0.5, 0)",
        "sine(480)",
        "phasor(480)",
        "saw(480)",
        "square(480)",
        "triangle(480)",
        "saw_polyblep(480)",
        "square_polyblep(480)",
        "one_pole_lowpass(0.5, 480)",
        "biquad_lowpass(0.5, 480, 0.707)",
        "noise(42)",
    ] {
        let source = format!("let out = {call}; render 1ms;");
        let error = compile(&source, render_config(64, 48_000))
            .unwrap()
            .result
            .expect_err("removed legacy input must not reach an adapter backend");
        assert_eq!(
            error.as_diagnostic().unwrap().code(),
            ErrorCode::UnknownFunction
        );
    }
}

#[test]
fn spec_7g6_canonical_errors_match_vm_diagnostics_and_poison() {
    for source in [
        "use \"stdlib/oscillators.ln\" as oscillators; let value = narrow(0) / narrow(0); let out = oscillators.sine(value); render 4ms;",
        "use \"stdlib/oscillators.ln\" as oscillators; let value = narrow(0) / narrow(0); let out = oscillators.saw_polyblep(value); render 4ms;",
        "use \"stdlib/mixing.ln\" as mixing; let value = narrow(0) / narrow(0); let out = mixing.pan(0.5, value); render 4ms;",
        "use \"stdlib/filters.ln\" as filters; let value = narrow(0) / narrow(0); let out = filters.one_pole_lowpass(value, 480); render 4ms;",
        "use \"stdlib/filters.ln\" as filters; let value = narrow(0) / narrow(0); let out = filters.biquad_lowpass(0.5, 480, value); render 4ms;",
    ] {
        let program = compile_canonical(source, OptimizationLevel::Baseline);
        let (expected, expected_error) = render(&program, Backend::Vm, &[64]);
        let expected_error = expected_error.expect("canonical VM must fail");
        for backend in [Backend::Safe, Backend::Compiled] {
            let (actual, error) = render(&program, backend, &[64]);
            assert_bitwise(&actual, &expected);
            assert_eq!(error, Some(expected_error), "{backend:?}: {source}");
            let expected_diagnostic = runtime_error_diagnostic(&program, expected_error).unwrap();
            let actual_diagnostic = runtime_error_diagnostic(&program, error.unwrap()).unwrap();
            assert_eq!(actual_diagnostic, expected_diagnostic);
        }
    }
}

#[test]
fn spec_7g6_canonical_oscillator_frequency_boundaries_match_vm() {
    for name in [
        "phasor",
        "sine",
        "saw",
        "square",
        "triangle",
        "saw_polyblep",
        "square_polyblep",
    ] {
        for frequency in [0, 480, 24_000, 24_001, 48_000, -480] {
            let source = format!(
                "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.{name}({frequency}); render 4ms;"
            );
            let program = compile_canonical(&source, OptimizationLevel::Baseline);
            let (expected, expected_error) = render(&program, Backend::Vm, &[1, 3, 64, 7, 2]);
            assert_eq!(expected_error, None);
            for backend in [Backend::Safe, Backend::Compiled] {
                let (actual, error) = render(&program, backend, &[1, 3, 64, 7, 2]);
                assert_eq!(error, None, "{name}/{frequency}/{backend:?}");
                assert_bitwise(&actual, &expected);
            }
        }
    }

    let program = compile_canonical(
        "use \"stdlib/random.ln\" as random; let out = random.noise(9007199254740991); render 20ms;",
        OptimizationLevel::Baseline,
    );
    let (expected, None) = render(&program, Backend::Vm, &[1, 3, 64, 7, 2]) else {
        panic!("noise VM must render")
    };
    for backend in [Backend::Safe, Backend::Compiled] {
        let (actual, error) = render(&program, backend, &[1, 3, 64, 7, 2]);
        assert_eq!(error, None);
        assert_bitwise(&actual, &expected);
    }
}

#[test]
fn spec_7g6_source_filter_nyquist_transitions_match_vm_in_both_modes() {
    for name in ["one_pole_lowpass", "biquad_lowpass"] {
        let arguments = if name == "one_pole_lowpass" {
            "1, cutoff"
        } else {
            "1, cutoff, 0.707"
        };
        let source = format!(
            "use \"stdlib/filters.ln\" as filters; let t = narrow(phase(24000)); let cutoff = select32(t < 0.5, 30000, 1000); let out = filters.{name}({arguments}); render 4ms;"
        );
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            let program = compile_canonical(&source, optimization);
            let (expected, expected_error) = render(&program, Backend::Vm, &[1, 3, 64, 7, 2]);
            assert_eq!(expected_error, None);
            for backend in [Backend::Safe, Backend::Compiled] {
                let (actual, error) = render(&program, backend, &[1, 3, 64, 7, 2]);
                assert_eq!(error, None, "{name}/{optimization:?}/{backend:?}");
                assert_bitwise(&actual, &expected);
            }
        }
    }
}

#[test]
fn spec_7g6_source_filter_error_after_successful_frames_matches_vm() {
    let source = concat!(
        "use \"stdlib/filters.ln\" as filters; use \"stdlib/oscillators.ln\" as oscillators; ",
        "let cutoff = 1 / (oscillators.phasor(12000) - 0.5); ",
        "let out = filters.one_pole_lowpass(0.5, cutoff); render 1ms;"
    );
    let program = compile_canonical(source, OptimizationLevel::Baseline);
    let (expected, expected_error) = render(&program, Backend::Vm, &[2, 1]);
    let expected_error = expected_error.expect("frame two must fail");
    assert_eq!(expected.len(), 2);
    for backend in [Backend::Safe, Backend::Compiled] {
        let (actual, error) = render(&program, backend, &[2, 1]);
        assert_bitwise(&actual, &expected);
        assert_eq!(error, Some(expected_error), "{backend:?}");
    }
}

#[test]
fn spec_9_stage8b_pm_pair_and_errors_match_vm_in_both_modes() {
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let program = compile_canonical(
            include_str!("../../../fixtures/valid/stage-08b/stationary-pair.ln"),
            optimization,
        );
        let (expected, expected_error) = render(&program, Backend::Vm, &[1, 3, 64, 7, 2]);
        assert_eq!(expected_error, None);
        for backend in [Backend::Safe, Backend::Compiled] {
            let (actual, error) = render(&program, backend, &[1, 3, 64, 7, 2]);
            assert_eq!(error, None, "{optimization:?} {backend:?}");
            assert_bitwise(&actual, &expected);
        }

        for arguments in ["invalid, 1, 0.25", "512, invalid, 0.25", "512, 1, invalid"] {
            let source = format!(
                "use \"stdlib/oscillators.ln\" as oscillators; let invalid = narrow(0) / narrow(0); let out = oscillators.pm_sine({arguments}); render 4ms;"
            );
            let program = compile_canonical(&source, optimization);
            let (expected, expected_error) = render(&program, Backend::Vm, &[64]);
            let expected_error = expected_error.expect("PM VM must reject nonfinite input");
            for backend in [Backend::Safe, Backend::Compiled] {
                let (actual, error) = render(&program, backend, &[64]);
                assert_bitwise(&actual, &expected);
                assert_eq!(error, Some(expected_error), "{backend:?}: {arguments}");
                let expected_diagnostic =
                    runtime_error_diagnostic(&program, expected_error).unwrap();
                let actual_diagnostic = runtime_error_diagnostic(&program, error.unwrap()).unwrap();
                assert_eq!(actual_diagnostic, expected_diagnostic);
            }
        }
    }
}
