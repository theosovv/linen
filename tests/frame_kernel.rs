mod common;

use linen::kernel::{FrameKernel, FrameKernelIr, KernelRuntimeError};
use linen::module::ModuleSourceSet;
use linen::render::runtime_error_diagnostic;
use linen::vm::{Vm, VmConfig, VmRuntimeError};
use linen::{
    CompileConfig, CompiledProgram, ErrorCode, OptimizationLevel, RenderConfig, compile_modules,
};

const BLOCK_SIZE: usize = 256;
const PARTITIONS: [usize; 8] = [1, 3, 64, 128, 7, 256, 2, 65];

#[derive(Clone, Copy)]
enum Family {
    Mixing,
    Oscillators,
    Filters,
    Random,
}

impl Family {
    fn module(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Mixing => (
                "stdlib/mixing.ln",
                "mixing",
                include_str!("../stdlib/mixing.ln"),
            ),
            Self::Oscillators => (
                "stdlib/oscillators.ln",
                "oscillators",
                include_str!("../stdlib/oscillators.ln"),
            ),
            Self::Filters => (
                "stdlib/filters.ln",
                "filters",
                include_str!("../stdlib/filters.ln"),
            ),
            Self::Random => (
                "stdlib/random.ln",
                "random",
                include_str!("../stdlib/random.ln"),
            ),
        }
    }
}

struct Workload {
    name: &'static str,
    family: Family,
    call: &'static str,
}

const WORKLOADS: [Workload; 13] = [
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
];

fn compile_source(workload: &Workload, optimization: OptimizationLevel) -> CompiledProgram {
    let (path, alias, module) = workload.family.module();
    let entry = format!(
        "use \"{path}\" as {alias}; let out = {}; render 200ms;",
        workload.call
    );
    let mut sources = ModuleSourceSet::new("main.ln", entry).unwrap();
    sources
        .add_module(
            "stdlib/constants.ln",
            include_str!("../stdlib/constants.ln"),
        )
        .unwrap();
    sources.add_module(path, module).unwrap();
    compile_modules(
        &sources,
        CompileConfig {
            optimization,
            ..CompileConfig::default()
        },
        RenderConfig {
            block_size: BLOCK_SIZE,
            ..RenderConfig::default()
        },
    )
    .unwrap()
    .result
    .unwrap_or_else(|_| panic!("{} must compile", workload.name))
}

fn config(program: &CompiledProgram) -> VmConfig {
    VmConfig {
        sample_rate: program.config.sample_rate,
        block_size: program.config.block_size,
        max_delay_buffer_bytes: program.config.max_delay_buffer_bytes,
        max_vm_memory_bytes: program.config.max_vm_memory_bytes,
        max_event_memory_bytes: program.config.max_event_memory_bytes,
    }
}

fn vm_render(program: &CompiledProgram) -> (Vec<f32>, Option<VmRuntimeError>) {
    let channels = program.bytecode.output.channels();
    let mut vm = Vm::new(&program.bytecode, config(program)).unwrap();
    let mut values = Vec::new();
    let mut scratch = vec![0.0; BLOCK_SIZE * channels];
    for frames in PARTITIONS {
        let length = frames * channels;
        if let Err(error) = vm.render_into(&mut scratch[..length]) {
            return (values, Some(error));
        }
        values.extend_from_slice(&scratch[..length]);
    }
    (values, None)
}

fn kernel_render(program: &CompiledProgram) -> (Vec<f32>, Option<KernelRuntimeError>, FrameKernel) {
    let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
    let mut kernel = FrameKernel::new(&ir, config(program)).unwrap();
    let channels = program.bytecode.output.channels();
    let mut values = Vec::new();
    let mut scratch = vec![0.0; BLOCK_SIZE * channels];
    for frames in PARTITIONS {
        let length = frames * channels;
        if let Err(error) = kernel.render_into(&mut scratch[..length]) {
            return (values, Some(error), kernel);
        }
        values.extend_from_slice(&scratch[..length]);
    }
    (values, None, kernel)
}

#[test]
fn spec_5_20_all_source_algorithms_match_reference_vm_bitwise() {
    for workload in &WORKLOADS {
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            let program = compile_source(workload, optimization);
            let (expected, expected_error) = vm_render(&program);
            let (actual, actual_error, mut kernel) = kernel_render(&program);
            assert_eq!(
                actual_error, None,
                "{} {:?} kernel error",
                workload.name, optimization
            );
            assert_eq!(
                expected_error, None,
                "{} {:?} VM error",
                workload.name, optimization
            );
            common::assert_bitwise(&actual, &expected);

            kernel.reset();
            let channels = program.bytecode.output.channels();
            let mut first = vec![0.0; 128 * channels];
            kernel.render_into(&mut first).unwrap();
            kernel.reset();
            let mut second = vec![0.0; 128 * channels];
            kernel.render_into(&mut second).unwrap();
            common::assert_bitwise(&first, &second);
        }
    }
}

#[test]
fn spec_7g6_removed_unqualified_algorithms_get_e2102_at_the_callee() {
    for (name, call) in [
        ("gain", "gain(0.5, 0.25)"),
        ("mix", "mix(0.5, 0.25, 0.5)"),
        ("pan", "pan(0.5, 0)"),
        ("sine", "sine(480)"),
        ("phasor", "phasor(480)"),
        ("saw", "saw(480)"),
        ("square", "square(480)"),
        ("triangle", "triangle(480)"),
        ("saw_polyblep", "saw_polyblep(480)"),
        ("square_polyblep", "square_polyblep(480)"),
        ("one_pole_lowpass", "one_pole_lowpass(0.5, 480)"),
        ("biquad_lowpass", "biquad_lowpass(0.5, 480, 0.707)"),
        ("noise", "noise(42)"),
    ] {
        let source = format!("let out = {call}; render 1ms;");
        let error = linen::compile(&source, RenderConfig::default())
            .unwrap()
            .result
            .expect_err("the removed unqualified builtin must be rejected");
        let diagnostic = error.as_diagnostic().unwrap();
        assert_eq!(diagnostic.code(), ErrorCode::UnknownFunction, "{name}");
        let span = diagnostic.primary().span();
        let start = source.find(name).unwrap();
        assert_eq!(
            (span.source().index(), span.start(), span.end()),
            (0, start, start + name.len()),
            "{name}"
        );
    }
}

#[test]
fn spec_5_20_debug_stripping_does_not_change_samples_or_resources() {
    let workload = &WORKLOADS[10];
    let mut program = compile_source(workload, OptimizationLevel::Baseline);
    let (expected, None) = vm_render(&program) else {
        panic!("workload must render")
    };
    program.bytecode.strip_debug_info();
    let (actual, error, kernel) = kernel_render(&program);
    assert_eq!(error, None);
    common::assert_bitwise(&actual, &expected);
    assert!(kernel.ir().origins.is_none());
}

fn error_program(source: &str) -> (CompiledProgram, linen::SourceMap) {
    let outcome = linen::compile(
        source,
        RenderConfig {
            block_size: BLOCK_SIZE,
            ..RenderConfig::default()
        },
    )
    .unwrap();
    let program = outcome.result.expect("error program must compile");
    (program, outcome.sources)
}

#[test]
fn spec_5_20_kernel_error_maps_to_exact_source_diagnostic() {
    for source in [
        "let frequency = narrow(0) / narrow(0); let out = narrow(phase(frequency)); render 1s;",
        "let value = narrow(0) / narrow(0); let out = ensure_finite32(value); render 1s;",
        "let validation = ensure(false); let out = 0; render 1s;",
        "let validation = ensure(phase(480) < 0.5); let out = 0; render 1s;",
        "let out = narrow(0) / narrow(0); render 1s;",
    ] {
        let (program, _) = error_program(source);
        let (expected_values, expected_error) = vm_render(&program);
        let expected_error = expected_error.expect("VM must fail");
        let (actual_values, actual_error, mut kernel) = kernel_render(&program);
        let actual_error = actual_error.expect("kernel must fail");
        assert_eq!(actual_values, expected_values);
        let mapped = kernel.map_runtime_error(actual_error);
        assert_eq!(mapped, expected_error);
        let expected_diagnostic = runtime_error_diagnostic(&program, expected_error).unwrap();
        let actual_diagnostic = runtime_error_diagnostic(&program, mapped).unwrap();
        assert_eq!(actual_diagnostic, expected_diagnostic);

        let mut empty = [];
        assert_eq!(
            kernel.render_into(&mut empty),
            Err(KernelRuntimeError::Poisoned)
        );
    }
}

#[test]
fn spec_4_8_7_ensure_true_matches_reference_vm_in_both_optimizer_modes() {
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        let outcome = linen::compile_with_config(
            "ensure-true.ln",
            "let validation = ensure(true); let out = select32(validation, 0.25, 0.5); render 1ms;",
            CompileConfig {
                optimization,
                ..CompileConfig::default()
            },
            RenderConfig {
                block_size: BLOCK_SIZE,
                ..RenderConfig::default()
            },
        )
        .unwrap();
        let program = outcome.result.unwrap();
        let (expected, expected_error) = vm_render(&program);
        let (actual, actual_error, _) = kernel_render(&program);
        assert_eq!(expected_error, None);
        assert_eq!(actual_error, None);
        common::assert_bitwise(&actual, &expected);
        assert!(actual.iter().all(|sample| *sample == 0.25));
        assert_eq!(program.bytecode.state_count, 0);
    }
}
