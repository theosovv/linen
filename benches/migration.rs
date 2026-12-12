use std::{hint::black_box, time::Instant};

use linen::module::ModuleSourceSet;
use linen::{
    CompileConfig, CompiledProgram, OptimizationLevel, RenderConfig, compile_modules, create_vm,
    render,
};

const REPETITIONS: usize = 21;
const VM_BLOCKS: usize = 128;
const WARMUP: usize = 3;

#[derive(Clone, Copy)]
enum Family {
    Mixing,
    Oscillators,
    Filters,
    Random,
}

struct Workload {
    name: &'static str,
    family: Family,
    source_call: &'static str,
    native_call: &'static str,
}

const WORKLOADS: [Workload; 12] = [
    Workload {
        name: "gain",
        family: Family::Mixing,
        source_call: "mixing.gain(0.5, 0.25)",
        native_call: "gain(0.5, 0.25)",
    },
    Workload {
        name: "mix",
        family: Family::Mixing,
        source_call: "mixing.mix(0.5, 0.25, 0.5)",
        native_call: "mix(0.5, 0.25, 0.5)",
    },
    Workload {
        name: "pan",
        family: Family::Mixing,
        source_call: "mixing.pan(0.5, 0)",
        native_call: "pan(0.5, 0)",
    },
    Workload {
        name: "sine",
        family: Family::Oscillators,
        source_call: "oscillators.sine(480)",
        native_call: "sine(480)",
    },
    Workload {
        name: "phasor",
        family: Family::Oscillators,
        source_call: "oscillators.phasor(480)",
        native_call: "phasor(480)",
    },
    Workload {
        name: "saw",
        family: Family::Oscillators,
        source_call: "oscillators.saw(480)",
        native_call: "saw(480)",
    },
    Workload {
        name: "square",
        family: Family::Oscillators,
        source_call: "oscillators.square(480)",
        native_call: "square(480)",
    },
    Workload {
        name: "triangle",
        family: Family::Oscillators,
        source_call: "oscillators.triangle(480)",
        native_call: "triangle(480)",
    },
    Workload {
        name: "saw_polyblep",
        family: Family::Oscillators,
        source_call: "oscillators.saw_polyblep(480)",
        native_call: "saw_polyblep(480)",
    },
    Workload {
        name: "square_polyblep",
        family: Family::Oscillators,
        source_call: "oscillators.square_polyblep(480)",
        native_call: "square_polyblep(480)",
    },
    Workload {
        name: "one_pole_lowpass",
        family: Family::Filters,
        source_call: "filters.one_pole_lowpass(0.5, 480)",
        native_call: "one_pole_lowpass(0.5, 480)",
    },
    Workload {
        name: "noise",
        family: Family::Random,
        source_call: "random.noise(42)",
        native_call: "noise(42)",
    },
];

#[derive(Clone, Copy, Eq, PartialEq)]
enum Implementation {
    Source,
    Native,
}

impl Implementation {
    const ALL: [Self; 2] = [Self::Source, Self::Native];

    const fn name(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Native => "native",
        }
    }
}

fn sources(workload: &Workload, implementation: Implementation) -> ModuleSourceSet {
    let entry = match implementation {
        Implementation::Native => format!("let out = {}; render 200ms;", workload.native_call),
        Implementation::Source => {
            let (path, alias) = match workload.family {
                Family::Mixing => ("stdlib/mixing.ln", "mixing"),
                Family::Oscillators => ("stdlib/oscillators.ln", "oscillators"),
                Family::Filters => ("stdlib/filters.ln", "filters"),
                Family::Random => ("stdlib/random.ln", "random"),
            };
            format!(
                "use \"{path}\" as {alias}; let out = {}; render 200ms;",
                workload.source_call
            )
        }
    };
    let mut sources = ModuleSourceSet::new("main.ln", entry).unwrap();
    if implementation == Implementation::Source {
        let (path, source) = match workload.family {
            Family::Mixing => ("stdlib/mixing.ln", include_str!("../stdlib/mixing.ln")),
            Family::Oscillators => (
                "stdlib/oscillators.ln",
                include_str!("../stdlib/oscillators.ln"),
            ),
            Family::Filters => ("stdlib/filters.ln", include_str!("../stdlib/filters.ln")),
            Family::Random => ("stdlib/random.ln", include_str!("../stdlib/random.ln")),
        };
        sources.add_module(path, source).unwrap();
    }
    sources
}

fn compile(sources: &ModuleSourceSet, optimization: OptimizationLevel) -> CompiledProgram {
    compile_modules(
        sources,
        CompileConfig {
            optimization,
            ..CompileConfig::default()
        },
        RenderConfig::default(),
    )
    .unwrap()
    .result
    .expect("benchmark graph must compile")
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(|left, right| left.total_cmp(right));
    values[values.len() / 2]
}

fn compile_micros(sources: &ModuleSourceSet, optimization: OptimizationLevel) -> f64 {
    black_box(compile(sources, optimization));
    let mut measurements = Vec::with_capacity(REPETITIONS);
    for _ in 0..REPETITIONS {
        let start = Instant::now();
        let program = compile(sources, optimization);
        black_box(&program);
        measurements.push(start.elapsed().as_secs_f64() * 1e6);
    }
    median(measurements)
}

fn create_micros(program: &CompiledProgram) -> f64 {
    let mut measurements = Vec::with_capacity(REPETITIONS);
    for _ in 0..REPETITIONS {
        let start = Instant::now();
        let vm = create_vm(program).unwrap();
        black_box(vm.bytecode());
        measurements.push(start.elapsed().as_secs_f64() * 1e6);
    }
    median(measurements)
}

fn vm_micros_per_block(program: &CompiledProgram) -> f64 {
    let mut measurements = Vec::with_capacity(REPETITIONS);
    for _ in 0..REPETITIONS {
        let mut vm = create_vm(program).unwrap();
        let mut block = vec![0.0; program.config.block_size * program.bytecode.output.channels()];
        for _ in 0..WARMUP {
            vm.render_into(&mut block).unwrap();
            vm.reset();
        }
        let start = Instant::now();
        for _ in 0..VM_BLOCKS {
            vm.render_into(black_box(&mut block)).unwrap();
        }
        measurements.push(start.elapsed().as_secs_f64() * 1e6 / VM_BLOCKS as f64);
    }
    median(measurements)
}

fn end_to_end_micros(sources: &ModuleSourceSet, optimization: OptimizationLevel) -> f64 {
    let program = compile(sources, optimization);
    let mut warmup = Vec::new();
    render(&program, &mut warmup).unwrap();
    black_box(warmup);
    let mut measurements = Vec::with_capacity(REPETITIONS);
    for _ in 0..REPETITIONS {
        let start = Instant::now();
        let mut wav = Vec::new();
        render(&program, &mut wav).unwrap();
        black_box(wav);
        measurements.push(start.elapsed().as_secs_f64() * 1e6);
    }
    median(measurements)
}

#[derive(Clone)]
struct Measurement {
    workload: &'static str,
    implementation: Implementation,
    optimization: OptimizationLevel,
    vm_us: f64,
    end_to_end_us: f64,
}

fn measure(
    workload: &Workload,
    implementation: Implementation,
    optimization: OptimizationLevel,
) -> Measurement {
    let sources = sources(workload, implementation);
    let program = compile(&sources, optimization);
    let compile_us = compile_micros(&sources, optimization);
    let create_us = create_micros(&program);
    let vm_us = vm_micros_per_block(&program);
    let end_to_end_us = end_to_end_micros(&sources, optimization);
    println!(
        "{},{},{},{},{},{},{},{},{},{},{},{:.3},{:.3},{:.3},{:.3}",
        workload.name,
        implementation.name(),
        match optimization {
            OptimizationLevel::None => "none",
            OptimizationLevel::Baseline => "baseline",
        },
        program.ir.nodes.len(),
        program.bytecode.instructions.len(),
        program.bytecode.scalar_register_count,
        program.bytecode.audio_register_count,
        program.bytecode.wide_register_count,
        program.bytecode.word_register_count,
        program.bytecode.predicate_register_count,
        program.bytecode.state_count,
        compile_us,
        create_us,
        vm_us,
        end_to_end_us,
    );
    Measurement {
        workload: workload.name,
        implementation,
        optimization,
        vm_us,
        end_to_end_us,
    }
}

fn assert_parity(workload: &Workload, optimization: OptimizationLevel) {
    let mut expected = Vec::new();
    let native = sources(workload, Implementation::Native);
    render(&compile(&native, optimization), &mut expected).unwrap();
    let source = sources(workload, Implementation::Source);
    let mut actual = Vec::new();
    render(&compile(&source, optimization), &mut actual).unwrap();
    assert_eq!(actual, expected, "{} parity failed", workload.name);
}

fn main() {
    if std::env::var_os("LINEN_MIGRATION_BENCH").is_none() {
        println!("set LINEN_MIGRATION_BENCH=1 to run migration timing measurements");
        return;
    }

    println!(
        "workload,implementation,optimization,nodes,instructions,scalar_registers,audio_registers,wide_registers,word_registers,predicate_registers,states,compile_us,create_us,vm_us_per_128_frames,end_to_end_us"
    );
    let mut measurements = Vec::new();
    for workload in &WORKLOADS {
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            assert_parity(workload, optimization);
            for implementation in Implementation::ALL {
                measurements.push(measure(workload, implementation, optimization));
            }
        }
    }

    println!(
        "workload,optimization,vm_regression_percent,end_to_end_regression_percent,within_5_percent"
    );
    for workload in &WORKLOADS {
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            let native = measurements
                .iter()
                .find(|measurement| {
                    measurement.workload == workload.name
                        && measurement.implementation == Implementation::Native
                        && measurement.optimization == optimization
                })
                .unwrap();
            let source = measurements
                .iter()
                .find(|measurement| {
                    measurement.workload == workload.name
                        && measurement.implementation == Implementation::Source
                        && measurement.optimization == optimization
                })
                .unwrap();
            let vm_regression = (source.vm_us - native.vm_us) / native.vm_us * 100.0;
            let end_to_end_regression =
                (source.end_to_end_us - native.end_to_end_us) / native.end_to_end_us * 100.0;
            println!(
                "{},{:?},{vm_regression:.3},{end_to_end_regression:.3},{}",
                workload.name,
                optimization,
                vm_regression <= 5.0 && end_to_end_regression <= 5.0
            );
        }
    }
}
