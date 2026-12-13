use std::{env, fs, hint::black_box, process::Command, time::Instant};

use linen::module::ModuleSourceSet;
use linen::{
    CompileConfig, CompiledProgram, OptimizationLevel, RenderConfig, compile_modules, create_vm,
    render,
};

const MEASURED_SERIES: usize = 31;
const VM_BLOCKS: usize = 128;
const WARMUP_SERIES: usize = 5;
const SAMPLE_RATE: u32 = 48_000;
const BLOCK_FRAMES: usize = 128;
const AUDIO_DURATION_US: f64 = 200_000.0;
const BLOCK_INTERVAL_US: f64 = BLOCK_FRAMES as f64 / SAMPLE_RATE as f64 * 1_000_000.0;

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
    source_call: &'static str,
    native_call: &'static str,
}

const WORKLOADS: [Workload; 13] = [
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
        name: "biquad_lowpass",
        family: Family::Filters,
        source_call: "filters.biquad_lowpass(0.5, 480, 0.707)",
        native_call: "biquad_lowpass(0.5, 480, 0.707)",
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

fn optimization_name(optimization: OptimizationLevel) -> &'static str {
    match optimization {
        OptimizationLevel::None => "none",
        OptimizationLevel::Baseline => "baseline",
    }
}

fn entry(workload: &Workload, implementation: Implementation) -> String {
    match implementation {
        Implementation::Native => format!("let out = {}; render 200ms;", workload.native_call),
        Implementation::Source => {
            let (path, alias, _) = workload.family.module();
            format!(
                "use \"{path}\" as {alias}; let out = {}; render 200ms;",
                workload.source_call
            )
        }
    }
}

fn sources(workload: &Workload, implementation: Implementation) -> ModuleSourceSet {
    let mut sources = ModuleSourceSet::new("main.ln", entry(workload, implementation)).unwrap();
    if implementation == Implementation::Source {
        let (path, _, source) = workload.family.module();
        sources.add_module(path, source).unwrap();
    }
    sources
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn graph_hash(workload: &Workload, implementation: Implementation) -> u64 {
    let mut graph = entry(workload, implementation).into_bytes();
    if implementation == Implementation::Source {
        let (path, _, source) = workload.family.module();
        graph.extend_from_slice(path.as_bytes());
        graph.extend_from_slice(source.as_bytes());
    }
    fnv1a64(&graph)
}

fn compile(sources: &ModuleSourceSet, optimization: OptimizationLevel) -> CompiledProgram {
    compile_modules(
        sources,
        CompileConfig {
            optimization,
            ..CompileConfig::default()
        },
        RenderConfig {
            sample_rate: SAMPLE_RATE,
            block_size: BLOCK_FRAMES,
            ..RenderConfig::default()
        },
    )
    .unwrap()
    .result
    .expect("benchmark graph must compile")
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(|left, right| left.total_cmp(right));
    values[values.len() / 2]
}

#[derive(Clone, Copy)]
struct TimingSummary {
    median_us: f64,
    mad_us: f64,
}

fn summarize(values: Vec<f64>) -> TimingSummary {
    let median_us = median(values.clone());
    let deviations = values
        .into_iter()
        .map(|value| (value - median_us).abs())
        .collect();
    TimingSummary {
        median_us,
        mad_us: median(deviations),
    }
}

fn compile_micros(sources: &ModuleSourceSet, optimization: OptimizationLevel) -> TimingSummary {
    for _ in 0..WARMUP_SERIES {
        black_box(compile(sources, optimization));
    }
    let mut measurements = Vec::with_capacity(MEASURED_SERIES);
    for _ in 0..MEASURED_SERIES {
        let start = Instant::now();
        let program = compile(sources, optimization);
        black_box(&program);
        measurements.push(start.elapsed().as_secs_f64() * 1e6);
    }
    summarize(measurements)
}

fn create_micros(program: &CompiledProgram) -> TimingSummary {
    for _ in 0..WARMUP_SERIES {
        black_box(create_vm(program).unwrap());
    }
    let mut measurements = Vec::with_capacity(MEASURED_SERIES);
    for _ in 0..MEASURED_SERIES {
        let start = Instant::now();
        let vm = create_vm(program).unwrap();
        black_box(vm.bytecode());
        measurements.push(start.elapsed().as_secs_f64() * 1e6);
    }
    summarize(measurements)
}

fn vm_micros_per_block(program: &CompiledProgram) -> TimingSummary {
    let mut vm = create_vm(program).unwrap();
    let mut block = vec![0.0; program.config.block_size * program.bytecode.output.channels()];
    for _ in 0..WARMUP_SERIES {
        for _ in 0..VM_BLOCKS {
            vm.render_into(&mut block).unwrap();
        }
        vm.reset();
    }

    let mut measurements = Vec::with_capacity(MEASURED_SERIES);
    for _ in 0..MEASURED_SERIES {
        vm.reset();
        let start = Instant::now();
        for _ in 0..VM_BLOCKS {
            vm.render_into(black_box(&mut block)).unwrap();
        }
        measurements.push(start.elapsed().as_secs_f64() * 1e6 / VM_BLOCKS as f64);
    }
    summarize(measurements)
}

fn end_to_end_micros(sources: &ModuleSourceSet, optimization: OptimizationLevel) -> TimingSummary {
    let program = compile(sources, optimization);
    for _ in 0..WARMUP_SERIES {
        let mut warmup = Vec::new();
        render(&program, &mut warmup).unwrap();
        black_box(warmup);
    }
    let mut measurements = Vec::with_capacity(MEASURED_SERIES);
    for _ in 0..MEASURED_SERIES {
        let start = Instant::now();
        let mut wav = Vec::new();
        render(&program, &mut wav).unwrap();
        black_box(wav);
        measurements.push(start.elapsed().as_secs_f64() * 1e6);
    }
    summarize(measurements)
}

struct Measurement {
    workload: &'static str,
    implementation: Implementation,
    optimization: OptimizationLevel,
    graph_hash: u64,
    nodes: usize,
    instructions: usize,
    scalar_registers: usize,
    audio_registers: usize,
    wide_registers: usize,
    word_registers: usize,
    predicate_registers: usize,
    states: usize,
    compile: TimingSummary,
    create: TimingSummary,
    vm: TimingSummary,
    end_to_end: TimingSummary,
}

fn measure(
    workload: &Workload,
    implementation: Implementation,
    optimization: OptimizationLevel,
) -> Measurement {
    let sources = sources(workload, implementation);
    let program = compile(&sources, optimization);
    Measurement {
        workload: workload.name,
        implementation,
        optimization,
        graph_hash: graph_hash(workload, implementation),
        nodes: program.ir.nodes.len(),
        instructions: program.bytecode.instructions.len(),
        scalar_registers: program.bytecode.scalar_register_count,
        audio_registers: program.bytecode.audio_register_count,
        wide_registers: program.bytecode.wide_register_count,
        word_registers: program.bytecode.word_register_count,
        predicate_registers: program.bytecode.predicate_register_count,
        states: program.bytecode.state_count,
        compile: compile_micros(&sources, optimization),
        create: create_micros(&program),
        vm: vm_micros_per_block(&program),
        end_to_end: end_to_end_micros(&sources, optimization),
    }
}

fn print_measurement(series: &str, measurement: &Measurement) {
    println!(
        "{series},{},{},{},{:016x},{},{},{},{},{},{},{},{},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.6},{:.6}",
        measurement.workload,
        measurement.implementation.name(),
        optimization_name(measurement.optimization),
        measurement.graph_hash,
        measurement.nodes,
        measurement.instructions,
        measurement.scalar_registers,
        measurement.audio_registers,
        measurement.wide_registers,
        measurement.word_registers,
        measurement.predicate_registers,
        measurement.states,
        measurement.compile.median_us,
        measurement.compile.mad_us,
        measurement.create.median_us,
        measurement.create.mad_us,
        measurement.vm.median_us,
        measurement.vm.mad_us,
        measurement.end_to_end.median_us,
        measurement.end_to_end.mad_us,
        measurement.vm.median_us / BLOCK_INTERVAL_US * 100.0,
        measurement.end_to_end.median_us / AUDIO_DURATION_US * 100.0,
    );
}

fn assert_parity(workload: &Workload) {
    let native = sources(workload, Implementation::Native);
    let mut expected = Vec::new();
    render(&compile(&native, OptimizationLevel::None), &mut expected).unwrap();
    for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
        for implementation in Implementation::ALL {
            let sources = sources(workload, implementation);
            let mut actual = Vec::new();
            render(&compile(&sources, optimization), &mut actual).unwrap();
            assert_eq!(
                actual,
                expected,
                "{} {} {} parity failed",
                workload.name,
                implementation.name(),
                optimization_name(optimization)
            );
        }
    }
    println!("# parity,{},pass", workload.name);
}

fn find_measurement<'a>(
    measurements: &'a [Measurement],
    workload: &str,
    implementation: Implementation,
    optimization: OptimizationLevel,
) -> &'a Measurement {
    measurements
        .iter()
        .find(|measurement| {
            measurement.workload == workload
                && measurement.implementation == implementation
                && measurement.optimization == optimization
        })
        .expect("every primary/A-A measurement must be present")
}

fn change_percent(actual: f64, baseline: f64) -> f64 {
    (actual - baseline) / baseline * 100.0
}

fn noise_percent(first: f64, second: f64) -> f64 {
    let midpoint = (first + second) / 2.0;
    if midpoint == 0.0 {
        0.0
    } else {
        (first - second).abs() / midpoint * 100.0
    }
}

fn command_output(command: &str, arguments: &[&str]) -> Option<String> {
    let output = Command::new(command).args(arguments).output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout)
        .ok()
        .map(|value| value.trim().to_owned())
}

fn cpu_model() -> String {
    if env::consts::OS == "linux"
        && let Ok(cpuinfo) = fs::read_to_string("/proc/cpuinfo")
        && let Some(model) = cpuinfo.lines().find_map(|line| {
            line.strip_prefix("model name")
                .and_then(|line| line.split_once(':'))
                .map(|(_, model)| model.trim().to_owned())
        })
    {
        return model;
    }
    "unknown".to_owned()
}

fn print_environment() {
    let commit = command_output("git", &["rev-parse", "HEAD"]).unwrap_or_else(|| "unknown".into());
    let tree = command_output("git", &["status", "--porcelain"])
        .map(|status| {
            if status.is_empty() {
                "clean".to_owned()
            } else {
                format!("dirty ({} status entries)", status.lines().count())
            }
        })
        .unwrap_or_else(|| "unknown".into());
    let rustc = command_output("rustc", &["--version"]).unwrap_or_else(|| "unknown".into());
    let cpus = std::thread::available_parallelism()
        .map(|count| count.get().to_string())
        .unwrap_or_else(|_| "unknown".into());
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release/bench"
    };

    println!("# commit={commit}");
    println!("# tree={tree}");
    println!("# os={}", env::consts::OS);
    println!("# arch={}", env::consts::ARCH);
    println!("# cpu_model={}", cpu_model());
    println!("# logical_cpus={cpus}");
    println!("# rustc={rustc}");
    println!("# profile={profile}");
    println!("# sample_rate_hz={SAMPLE_RATE}");
    println!("# block_frames={BLOCK_FRAMES}");
    println!("# block_interval_us={BLOCK_INTERVAL_US:.6}");
    println!("# audio_duration_us={AUDIO_DURATION_US:.0}");
    println!("# warmup_series={WARMUP_SERIES}");
    println!("# measured_series={MEASURED_SERIES}");
    println!("# vm_blocks_per_series={VM_BLOCKS}");
    println!(
        "# cargo_lock_fnv1a64={:016x}",
        fnv1a64(include_bytes!("../Cargo.lock"))
    );
    println!("# timing=median/MAD; A/A threshold is diagnostic, not a functional assertion");
}

fn print_native_source_comparisons(measurements: &[Measurement]) {
    println!("# native/source corresponding-mode comparison; 5% is a diagnostic target");
    println!(
        "workload,optimization,native_vm_us,source_vm_us,vm_change_percent,native_end_to_end_us,source_end_to_end_us,end_to_end_change_percent,within_5_percent_diagnostic"
    );
    for workload in &WORKLOADS {
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            let native = find_measurement(
                measurements,
                workload.name,
                Implementation::Native,
                optimization,
            );
            let source = find_measurement(
                measurements,
                workload.name,
                Implementation::Source,
                optimization,
            );
            let vm_change = change_percent(source.vm.median_us, native.vm.median_us);
            let end_to_end_change =
                change_percent(source.end_to_end.median_us, native.end_to_end.median_us);
            println!(
                "{},{},{:.3},{:.3},{vm_change:.3},{:.3},{:.3},{end_to_end_change:.3},{}",
                workload.name,
                optimization_name(optimization),
                native.vm.median_us,
                source.vm.median_us,
                native.end_to_end.median_us,
                source.end_to_end.median_us,
                vm_change <= 5.0 && end_to_end_change <= 5.0
            );
        }
    }
}

fn print_optimizer_comparisons(measurements: &[Measurement]) {
    println!("# Baseline versus None within each implementation");
    println!(
        "workload,implementation,none_vm_us,baseline_vm_us,vm_change_percent,none_end_to_end_us,baseline_end_to_end_us,end_to_end_change_percent,compile_change_percent,create_change_percent"
    );
    for workload in &WORKLOADS {
        for implementation in Implementation::ALL {
            let none = find_measurement(
                measurements,
                workload.name,
                implementation,
                OptimizationLevel::None,
            );
            let baseline = find_measurement(
                measurements,
                workload.name,
                implementation,
                OptimizationLevel::Baseline,
            );
            println!(
                "{},{},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3}",
                workload.name,
                implementation.name(),
                none.vm.median_us,
                baseline.vm.median_us,
                change_percent(baseline.vm.median_us, none.vm.median_us),
                none.end_to_end.median_us,
                baseline.end_to_end.median_us,
                change_percent(baseline.end_to_end.median_us, none.end_to_end.median_us),
                change_percent(baseline.compile.median_us, none.compile.median_us),
                change_percent(baseline.create.median_us, none.create.median_us),
            );
        }
    }
}

fn print_aa_comparisons(primary: &[Measurement], repeated: &[Measurement]) {
    println!("# A/A repeated identical source measurement");
    println!(
        "workload,optimization,vm_noise_percent,end_to_end_noise_percent,compile_noise_percent,create_noise_percent,within_5_percent_diagnostic"
    );
    for workload in &WORKLOADS {
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            let first =
                find_measurement(primary, workload.name, Implementation::Source, optimization);
            let second = find_measurement(
                repeated,
                workload.name,
                Implementation::Source,
                optimization,
            );
            let vm_noise = noise_percent(first.vm.median_us, second.vm.median_us);
            let end_to_end_noise =
                noise_percent(first.end_to_end.median_us, second.end_to_end.median_us);
            let compile_noise = noise_percent(first.compile.median_us, second.compile.median_us);
            let create_noise = noise_percent(first.create.median_us, second.create.median_us);
            println!(
                "{},{},{vm_noise:.3},{end_to_end_noise:.3},{compile_noise:.3},{create_noise:.3},{}",
                workload.name,
                optimization_name(optimization),
                vm_noise <= 5.0
                    && end_to_end_noise <= 5.0
                    && compile_noise <= 5.0
                    && create_noise <= 5.0
            );
        }
    }
}

fn main() {
    if env::var_os("LINEN_MIGRATION_BENCH").is_none() {
        println!("set LINEN_MIGRATION_BENCH=1 to run migration timing measurements");
        return;
    }

    print_environment();
    for workload in &WORKLOADS {
        assert_parity(workload);
    }

    println!(
        "series,workload,implementation,optimization,graph_fnv1a64,nodes,instructions,scalar_registers,audio_registers,wide_registers,word_registers,predicate_registers,states,compile_median_us,compile_mad_us,create_median_us,create_mad_us,vm_median_us_per_128_frames,vm_mad_us,end_to_end_median_us,end_to_end_mad_us,vm_block_interval_percent,end_to_end_audio_duration_percent"
    );
    let mut primary = Vec::new();
    for workload in &WORKLOADS {
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            for implementation in Implementation::ALL {
                let measurement = measure(workload, implementation, optimization);
                print_measurement("primary", &measurement);
                primary.push(measurement);
            }
        }
    }

    let mut repeated = Vec::new();
    for workload in &WORKLOADS {
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            let measurement = measure(workload, Implementation::Source, optimization);
            print_measurement("aa_repeat", &measurement);
            repeated.push(measurement);
        }
    }

    print_native_source_comparisons(&primary);
    print_optimizer_comparisons(&primary);
    print_aa_comparisons(&primary, &repeated);
}
