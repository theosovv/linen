use std::{hint::black_box, time::Instant};

use linen::bytecode::{CodegenOptions, codegen_with_options, verify, verify_origins};
use linen::ir::{IrOptimizationConfig, NodeOrigin, optimize};
use linen::module::ModuleSourceSet;
use linen::{
    CompileConfig, CompiledProgram, OptimizationLevel, RenderConfig, compile_modules, create_vm,
    render,
};

const REPETITIONS: usize = 9;
const VM_BLOCKS: usize = 512;
const WARMUP: usize = 3;

#[derive(Clone, Copy)]
enum Mode {
    None,
    Fold,
    Cse,
    Lift,
    Reuse,
    Baseline,
}

impl Mode {
    const ALL: [Self; 6] = [
        Self::None,
        Self::Fold,
        Self::Cse,
        Self::Lift,
        Self::Reuse,
        Self::Baseline,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Fold => "fold",
            Self::Cse => "cse",
            Self::Lift => "lift",
            Self::Reuse => "reuse",
            Self::Baseline => "baseline",
        }
    }

    fn compile_level(self) -> OptimizationLevel {
        match self {
            Self::Baseline => OptimizationLevel::Baseline,
            _ => OptimizationLevel::None,
        }
    }
}

struct Workload {
    name: &'static str,
    entry: &'static str,
    stdlib: bool,
}

const WORKLOADS: [Workload; 2] = [
    Workload {
        name: "stdlib-mixing",
        entry: include_str!("../fixtures/valid/stage-07f-optimizer-mixing.ln"),
        stdlib: true,
    },
    Workload {
        name: "stateful-dsp",
        entry: include_str!("../fixtures/valid/stage-07f-optimizer-dsp.ln"),
        stdlib: false,
    },
];

fn sources(workload: &Workload) -> ModuleSourceSet {
    let mut sources = ModuleSourceSet::new("main.ln", workload.entry).unwrap();
    if workload.stdlib {
        sources
            .add_module(
                "stdlib/constants.ln",
                include_str!("../stdlib/constants.ln"),
            )
            .unwrap();
        sources
            .add_module("stdlib/mixing.ln", include_str!("../stdlib/mixing.ln"))
            .unwrap();
    }
    sources
}

fn output_origin(program: &CompiledProgram) -> NodeOrigin {
    NodeOrigin::new(
        program
            .typed
            .bindings()
            .into_iter()
            .find(|binding| binding.id == program.typed.output)
            .unwrap()
            .value
            .span,
    )
}

fn transform(program: &CompiledProgram, sources: &linen::SourceMap, mode: Mode) -> CompiledProgram {
    let (ir_config, codegen_options) = match mode {
        Mode::None | Mode::Baseline => return program.clone(),
        Mode::Fold => (
            IrOptimizationConfig {
                constant_folding: true,
                common_subexpression_elimination: false,
            },
            CodegenOptions::none(),
        ),
        Mode::Cse => (
            IrOptimizationConfig {
                constant_folding: false,
                common_subexpression_elimination: true,
            },
            CodegenOptions::none(),
        ),
        Mode::Lift => (
            IrOptimizationConfig::none(),
            CodegenOptions {
                scalar_forwarding: true,
                buffer_reuse: false,
            },
        ),
        Mode::Reuse => (
            IrOptimizationConfig::none(),
            CodegenOptions {
                scalar_forwarding: false,
                buffer_reuse: true,
            },
        ),
    };
    let ir = optimize(&program.ir, sources, ir_config).unwrap();
    let bytecode = codegen_with_options(&ir, output_origin(program), codegen_options).unwrap();
    verify(&bytecode).unwrap();
    verify_origins(&bytecode, sources).unwrap();
    CompiledProgram {
        typed: program.typed.clone(),
        ir,
        bytecode,
        config: program.config,
    }
}

fn compile(sources: &ModuleSourceSet, mode: Mode) -> CompiledProgram {
    let outcome = compile_modules(
        sources,
        CompileConfig {
            optimization: mode.compile_level(),
            ..CompileConfig::default()
        },
        RenderConfig::default(),
    )
    .unwrap();
    let program = outcome.result.as_ref().unwrap();
    transform(program, &outcome.sources, mode)
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(|left, right| left.total_cmp(right));
    values[values.len() / 2]
}

fn compile_micros(sources: &ModuleSourceSet, mode: Mode) -> f64 {
    black_box(compile(sources, mode));
    let mut measurements = Vec::with_capacity(REPETITIONS);
    for _ in 0..REPETITIONS {
        let start = Instant::now();
        let program = compile(sources, mode);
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

fn end_to_end_micros(sources: &ModuleSourceSet, mode: Mode) -> f64 {
    let program = compile(sources, mode);
    let mut warmup = Vec::new();
    render(&program, &mut warmup).unwrap();
    black_box(warmup);

    let mut measurements = Vec::with_capacity(REPETITIONS);
    for _ in 0..REPETITIONS {
        let start = Instant::now();
        let program = compile(sources, mode);
        let mut wav = Vec::new();
        render(&program, &mut wav).unwrap();
        black_box(wav);
        measurements.push(start.elapsed().as_secs_f64() * 1e6);
    }
    median(measurements)
}

fn assert_parity(sources: &ModuleSourceSet) {
    let baseline = compile(sources, Mode::None);
    let mut expected = Vec::new();
    render(&baseline, &mut expected).unwrap();
    for mode in Mode::ALL.into_iter().skip(1) {
        let optimized = compile(sources, mode);
        let mut actual = Vec::new();
        render(&optimized, &mut actual).unwrap();
        assert_eq!(actual, expected, "{} parity failed", mode.name());
    }
}

fn measure(workload: &Workload, sources: &ModuleSourceSet, mode: Mode) {
    let program = compile(sources, mode);
    println!(
        "{},{},{},{},{},{},{},{:.3},{:.3},{:.3},{:.3}",
        workload.name,
        mode.name(),
        program.ir.nodes.len(),
        program.bytecode.instructions.len(),
        program.bytecode.scalar_register_count,
        program.bytecode.audio_register_count,
        program.bytecode.state_count,
        compile_micros(sources, mode),
        create_micros(&program),
        vm_micros_per_block(&program),
        end_to_end_micros(sources, mode),
    );
}

fn main() {
    if std::env::var_os("LINEN_OPTIMIZER_BENCH").is_none() {
        println!("set LINEN_OPTIMIZER_BENCH=1 to run optimizer timing measurements");
        return;
    }

    println!(
        "workload,mode,nodes,instructions,scalar_registers,audio_registers,states,compile_us,create_us,vm_us_per_128_frames,end_to_end_us"
    );
    for workload in &WORKLOADS {
        let sources = sources(workload);
        assert_parity(&sources);
        for mode in Mode::ALL {
            measure(workload, &sources, mode);
        }
    }
}
