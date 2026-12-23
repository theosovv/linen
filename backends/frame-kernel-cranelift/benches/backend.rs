#[path = "../../../test-support/reference/event/audio.rs"]
mod audio;
#[path = "../../../test-support/reference/event/control.rs"]
mod control;
#[allow(dead_code)]
#[path = "../../../test-support/reference/envelope.rs"]
mod envelope;
#[path = "../../../test-support/reference/event/model.rs"]
mod model;
#[allow(dead_code)]
#[path = "../../../test-support/reference/pm.rs"]
mod pm;
#[path = "../../../test-support/reference/stress.rs"]
mod stress;
use stress::native;
#[path = "../../../test-support/reference/event/workloads.rs"]
mod workloads;

use std::{collections::BTreeMap, env, fs, hint::black_box, process::Command, time::Instant};

use linen::kernel::{
    FrameKernel, FrameKernelIr, KernelMemoryRequirements, KernelResources, resources,
};
use linen::module::ModuleSourceSet;
use linen::render::{quantize_pcm16, write_wav_header_with_channels};
use linen::vm::{Vm, VmConfig};
use linen::{
    CompileConfig, CompiledProgram, EngineConfig, EventConfig, EventPolicy, EventPolicyEntry,
    EventPolicyReason, EventScalar, OfflineEventInput, OptimizationLevel, QueueId, RenderConfig,
    compile_modules,
};
use linen_frame_kernel_cranelift::{
    CompiledKernel, CompiledProgram as JitProgram,
    create_cranelift_engine_from_compiled_with_event_config,
};

const MEASURED_SERIES: usize = 31;
const WARMUP_SERIES: usize = 5;
const VM_BLOCKS: usize = 128;
const SHORT_TIMING_BATCH: usize = 16;
const SAMPLE_RATE: u32 = 48_000;
const BLOCK_FRAMES: usize = 128;
const BLOCK_INTERVAL_US: f64 = 2_666.666_666_666_667;
const AUDIO_US: f64 = 200_000.0;
const STRESS_WARMUP: usize = 256;
const STRESS_BLOCKS: usize = 4096;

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
    family: Option<Family>,
    source_call: &'static str,
}

const WORKLOADS: [Workload; 23] = [
    Workload {
        name: "gain",
        family: Some(Family::Mixing),
        source_call: "mixing.gain(0.5, 0.25)",
    },
    Workload {
        name: "mix",
        family: Some(Family::Mixing),
        source_call: "mixing.mix(0.5, 0.25, 0.5)",
    },
    Workload {
        name: "pan",
        family: Some(Family::Mixing),
        source_call: "mixing.pan(0.5, 0)",
    },
    Workload {
        name: "sine",
        family: Some(Family::Oscillators),
        source_call: "oscillators.sine(480)",
    },
    Workload {
        name: "phasor",
        family: Some(Family::Oscillators),
        source_call: "oscillators.phasor(480)",
    },
    Workload {
        name: "saw",
        family: Some(Family::Oscillators),
        source_call: "oscillators.saw(480)",
    },
    Workload {
        name: "square",
        family: Some(Family::Oscillators),
        source_call: "oscillators.square(480)",
    },
    Workload {
        name: "triangle",
        family: Some(Family::Oscillators),
        source_call: "oscillators.triangle(480)",
    },
    Workload {
        name: "saw_polyblep",
        family: Some(Family::Oscillators),
        source_call: "oscillators.saw_polyblep(480)",
    },
    Workload {
        name: "square_polyblep",
        family: Some(Family::Oscillators),
        source_call: "oscillators.square_polyblep(480)",
    },
    Workload {
        name: "one_pole_lowpass",
        family: Some(Family::Filters),
        source_call: "filters.one_pole_lowpass(0.5, 480)",
    },
    Workload {
        name: "biquad_lowpass",
        family: Some(Family::Filters),
        source_call: "filters.biquad_lowpass(0.5, 480, 0.707)",
    },
    Workload {
        name: "noise",
        family: Some(Family::Random),
        source_call: "random.noise(42)",
    },
    Workload {
        name: "adsr",
        family: Some(Family::Envelopes),
        source_call: "envelopes.adsr(phase(46.875) < 0.25, 0.001, 0.002, 0.5, 0.001)",
    },
    Workload {
        name: "pm_two_operator",
        family: Some(Family::Oscillators),
        source_call: "oscillators.pm_sine(480, 1.5, oscillators.sine(960))",
    },
    Workload {
        name: "pattern_automation",
        family: None,
        source_call: "",
    },
    Workload {
        name: "source_dsp_stress_16",
        family: None,
        source_call: "",
    },
    Workload {
        name: "event_idle",
        family: None,
        source_call: "",
    },
    Workload {
        name: "event_burst",
        family: None,
        source_call: "",
    },
    Workload {
        name: "scheduler_dense",
        family: None,
        source_call: "",
    },
    Workload {
        name: "scheduler_mutations",
        family: None,
        source_call: "",
    },
    Workload {
        name: "event_policies",
        family: None,
        source_call: "",
    },
    Workload {
        name: "event_audio_stress",
        family: None,
        source_call: "",
    },
];

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Backend {
    Vm,
    Safe,
    Compiled,
    Adapter,
}

impl Backend {
    const ALL: [Self; 4] = [Self::Vm, Self::Safe, Self::Compiled, Self::Adapter];

    fn name(self) -> &'static str {
        match self {
            Self::Vm => "vm",
            Self::Safe => "safe",
            Self::Compiled => "compiled",
            Self::Adapter => "engine",
        }
    }
}

struct ProgramPair {
    source: CompiledProgram,
}

fn sequencer_sources(entry: &'static str) -> ModuleSourceSet {
    let mut sources = ModuleSourceSet::new("main.ln", entry).unwrap();
    for (path, module) in [
        (
            "stdlib/constants.ln",
            include_str!("../../../stdlib/constants.ln"),
        ),
        (
            "stdlib/automation.ln",
            include_str!("../../../stdlib/automation.ln"),
        ),
        (
            "stdlib/envelopes.ln",
            include_str!("../../../stdlib/envelopes.ln"),
        ),
        (
            "stdlib/events.ln",
            include_str!("../../../stdlib/events.ln"),
        ),
        ("stdlib/notes.ln", include_str!("../../../stdlib/notes.ln")),
        (
            "stdlib/oscillators.ln",
            include_str!("../../../stdlib/oscillators.ln"),
        ),
        (
            "stdlib/sequencers.ln",
            include_str!("../../../stdlib/sequencers.ln"),
        ),
    ] {
        sources.add_module(path, module).unwrap();
    }
    sources
}

fn event_fixture(workload: &str) -> Option<&'static str> {
    match workload {
        "event_idle" => Some(include_str!(
            "../../../fixtures/valid/stage-08c8-event-idle.ln"
        )),
        "event_burst" => Some(include_str!(
            "../../../fixtures/valid/stage-08c8-event-burst.ln"
        )),
        "event_policies" => Some(include_str!(
            "../../../fixtures/valid/stage-08c8-event-policies.ln"
        )),
        "scheduler_dense" => Some(include_str!(
            "../../../fixtures/valid/stage-08c8-scheduler-dense.ln"
        )),
        "scheduler_mutations" => Some(include_str!(
            "../../../fixtures/valid/stage-08c8-scheduler-mutations.ln"
        )),
        "event_audio_stress" => Some(include_str!(
            "../../../fixtures/valid/stage-08c8-event-audio-stress.ln"
        )),
        _ => None,
    }
}

fn is_event_workload(workload: &str) -> bool {
    matches!(
        workload,
        "event_idle"
            | "event_burst"
            | "scheduler_dense"
            | "scheduler_mutations"
            | "event_policies"
            | "pattern_automation"
            | "event_audio_stress"
    )
}

fn sources(workload: &Workload) -> ModuleSourceSet {
    if workload.name == "pattern_automation" {
        return sequencer_sources(include_str!(
            "../../../fixtures/valid/stage-08c7-pattern-automation.ln"
        ));
    }
    if workload.name == "event_audio_stress" {
        let mut sources = sequencer_sources(event_fixture(workload.name).unwrap());
        sources
            .add_module(
                "stdlib/filters.ln",
                include_str!("../../../stdlib/filters.ln"),
            )
            .unwrap();
        return sources;
    }
    if let Some(entry) = event_fixture(workload.name) {
        let mut sources = ModuleSourceSet::new("main.ln", entry).unwrap();
        for (path, module) in [
            (
                "stdlib/constants.ln",
                include_str!("../../../stdlib/constants.ln"),
            ),
            (
                "stdlib/oscillators.ln",
                include_str!("../../../stdlib/oscillators.ln"),
            ),
            (
                "stdlib/envelopes.ln",
                include_str!("../../../stdlib/envelopes.ln"),
            ),
        ] {
            sources.add_module(path, module).unwrap();
        }
        return sources;
    }
    if workload.family.is_none() {
        return stress::sources();
    }
    let (path, alias, module) = workload.family.unwrap().module();
    let entry = format!(
        "use \"{path}\" as {alias}; let out = {}; render 200ms;",
        workload.source_call
    );
    let mut sources = ModuleSourceSet::new("main.ln", entry).unwrap();
    sources
        .add_module(
            "stdlib/constants.ln",
            include_str!("../../../stdlib/constants.ln"),
        )
        .unwrap();
    sources.add_module(path, module).unwrap();
    sources
}

fn graph_text(workload: &Workload) -> String {
    if matches!(workload.name, "pattern_automation" | "event_audio_stress") {
        let mut text = sources(workload).entry_source().to_owned();
        for module in [
            include_str!("../../../stdlib/constants.ln"),
            include_str!("../../../stdlib/automation.ln"),
            include_str!("../../../stdlib/envelopes.ln"),
            include_str!("../../../stdlib/events.ln"),
            include_str!("../../../stdlib/notes.ln"),
            include_str!("../../../stdlib/oscillators.ln"),
            include_str!("../../../stdlib/sequencers.ln"),
        ] {
            text.push_str(module);
        }
        if workload.name == "event_audio_stress" {
            text.push_str(include_str!("../../../stdlib/filters.ln"));
        }
        return text;
    }
    if let Some(entry) = event_fixture(workload.name) {
        let mut text = entry.to_owned();
        text.push_str(include_str!("../../../stdlib/constants.ln"));
        text.push_str(include_str!("../../../stdlib/oscillators.ln"));
        text.push_str(include_str!("../../../stdlib/envelopes.ln"));
        return text;
    }
    if workload.family.is_none() {
        return stress::graph_text();
    }
    let (path, _, module) = workload.family.unwrap().module();
    let mut text = sources(workload).entry_source().to_owned();
    text.push_str(path);
    text.push_str(module);
    text
}

fn compile_source(workload: &Workload, optimization: OptimizationLevel) -> CompiledProgram {
    compile_modules(
        &sources(workload),
        CompileConfig {
            optimization,
            ..CompileConfig::default()
        },
        RenderConfig::default(),
    )
    .unwrap()
    .result
    .expect("source benchmark must compile")
}

fn compile_pair(workload: &Workload, optimization: OptimizationLevel) -> ProgramPair {
    ProgramPair {
        source: compile_source(workload, optimization),
    }
}

fn config() -> VmConfig {
    VmConfig::default()
}

fn event_config(workload: &Workload) -> EventConfig {
    let trace_capacity = match workload.name {
        "event_idle" | "event_burst" => Some(16),
        "event_policies" => Some(4),
        "scheduler_dense" => Some(128),
        "scheduler_mutations" => Some(32),
        "pattern_automation" => Some(128),
        "event_audio_stress" => Some(256),
        _ => None,
    };
    let policies = if workload.name == "event_policies" {
        vec![
            EventPolicyEntry {
                queue: QueueId::new(0),
                reason: EventPolicyReason::Late,
                policy: EventPolicy::Clamp,
            },
            EventPolicyEntry {
                queue: QueueId::new(0),
                reason: EventPolicyReason::OutOfOrder,
                policy: EventPolicy::Clamp,
            },
            EventPolicyEntry {
                queue: QueueId::new(0),
                reason: EventPolicyReason::CurrentOverflow,
                policy: EventPolicy::Drop,
            },
        ]
    } else {
        Vec::new()
    };
    EventConfig {
        policies,
        trace_capacity,
        ..EventConfig::default()
    }
}

enum Runtime<'a> {
    Vm(Box<Vm<'a>>),
    Safe(Box<FrameKernel>),
    Compiled(Box<CompiledKernel>),
    Adapter(linen::Engine<'a>),
}

impl Runtime<'_> {
    fn render(&mut self, input: &mut OfflineEventInput, output: &mut [f32]) {
        match self {
            Self::Vm(runtime) => runtime.render_with_events_into(input, output).unwrap(),
            Self::Safe(runtime) => runtime.render_with_events_into(input, output).unwrap(),
            Self::Compiled(runtime) => runtime.render_with_events_into(input, output).unwrap(),
            Self::Adapter(runtime) => runtime.render_with_events_into(input, output).unwrap(),
        }
    }

    fn render_without_events(&mut self, output: &mut [f32]) {
        match self {
            Self::Vm(runtime) => runtime.render_into(output).unwrap(),
            Self::Safe(runtime) => runtime.render_into(output).unwrap(),
            Self::Compiled(runtime) => runtime.render_into(output).unwrap(),
            Self::Adapter(runtime) => runtime.render_into(output).unwrap(),
        }
    }

    fn reset(&mut self) {
        match self {
            Self::Vm(runtime) => runtime.reset(),
            Self::Safe(runtime) => runtime.reset(),
            Self::Compiled(runtime) => runtime.reset(),
            Self::Adapter(runtime) => runtime.reset(),
        }
    }
}

fn create_runtime<'a>(
    program: &'a CompiledProgram,
    ir: &FrameKernelIr,
    backend: Backend,
    workload: &Workload,
) -> Runtime<'a> {
    let event_config = event_config(workload);
    match backend {
        Backend::Vm => Runtime::Vm(Box::new(
            Vm::new_with_event_config(&program.bytecode, config(), &event_config).unwrap(),
        )),
        Backend::Safe => Runtime::Safe(Box::new(
            FrameKernel::new_with_event_config(ir, config(), &event_config).unwrap(),
        )),
        Backend::Compiled => Runtime::Compiled(Box::new(
            CompiledKernel::new_with_event_config(ir, config(), &event_config).unwrap(),
        )),
        Backend::Adapter => Runtime::Adapter(
            create_cranelift_engine_from_compiled_with_event_config(
                program,
                EngineConfig::default(),
                &event_config,
            )
            .unwrap(),
        ),
    }
}

struct EventScript {
    blocks: Vec<Option<OfflineEventInput>>,
    cursor: usize,
}

impl EventScript {
    fn new(workload: &Workload, blocks: usize) -> Self {
        let blocks = (0..blocks)
            .map(|block| {
                let mut input = OfflineEventInput::default();
                for event in workloads::script_events(workload.name, (block * BLOCK_FRAMES) as u64)
                {
                    input
                        .push(
                            QueueId::new(0),
                            event.at,
                            vec![EventScalar::sig(event.payload)],
                        )
                        .unwrap();
                }
                Some(input)
            })
            .collect();
        Self { blocks, cursor: 0 }
    }

    fn reset(&mut self) {
        self.cursor = 0;
        for input in self.blocks.iter_mut().flatten() {
            input.reset();
        }
    }

    fn render(&mut self, runtime: &mut Runtime<'_>, output: &mut [f32]) {
        let mut input = self
            .blocks
            .get_mut(self.cursor)
            .and_then(Option::take)
            .unwrap_or_default();
        if input.is_empty() {
            runtime.render_without_events(output);
        } else {
            runtime.render(&mut input, output);
        }
        if let Some(slot) = self.blocks.get_mut(self.cursor) {
            *slot = Some(input);
        }
        self.cursor += 1;
    }
}

#[derive(Clone, Copy, Debug)]
struct Summary {
    median: f64,
    mad: f64,
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

fn summarize(values: Vec<f64>) -> Summary {
    let center = median(values.clone());
    let deviations = values
        .into_iter()
        .map(|value| (value - center).abs())
        .collect();
    Summary {
        median: center,
        mad: median(deviations),
    }
}

fn elapsed_us(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1_000_000.0
}

fn compile_timing(workload: &Workload, optimization: OptimizationLevel) -> Summary {
    for _ in 0..WARMUP_SERIES {
        black_box(compile_source(workload, optimization));
    }
    let mut values = Vec::with_capacity(MEASURED_SERIES);
    for _ in 0..MEASURED_SERIES {
        let start = Instant::now();
        black_box(compile_source(workload, optimization));
        values.push(elapsed_us(start));
    }
    summarize(values)
}

fn lower_timing(program: &CompiledProgram) -> Summary {
    for _ in 0..WARMUP_SERIES {
        black_box(FrameKernelIr::lower(&program.bytecode).unwrap());
    }
    let mut values = Vec::with_capacity(MEASURED_SERIES);
    for _ in 0..MEASURED_SERIES {
        let start = Instant::now();
        black_box(FrameKernelIr::lower(&program.bytecode).unwrap());
        values.push(elapsed_us(start));
    }
    summarize(values)
}

fn jit_timing(ir: &FrameKernelIr) -> Summary {
    for _ in 0..WARMUP_SERIES {
        black_box(JitProgram::compile(ir).unwrap());
    }
    let mut values = Vec::with_capacity(MEASURED_SERIES);
    for _ in 0..MEASURED_SERIES {
        let start = Instant::now();
        black_box(JitProgram::compile(ir).unwrap());
        values.push(elapsed_us(start));
    }
    summarize(values)
}

fn creation_series<T>(mut create: impl FnMut() -> T) -> Summary {
    for _ in 0..WARMUP_SERIES {
        black_box(create());
    }
    let mut values = Vec::with_capacity(MEASURED_SERIES);
    for _ in 0..MEASURED_SERIES {
        let start = Instant::now();
        let value = create();
        values.push(elapsed_us(start));
        black_box(value);
    }
    summarize(values)
}

fn create_timing(
    program: &CompiledProgram,
    ir: &FrameKernelIr,
    backend: Backend,
    workload: &Workload,
) -> Summary {
    let event_config = event_config(workload);
    if backend == Backend::Compiled {
        let artifacts: Vec<_> = (0..MEASURED_SERIES + WARMUP_SERIES)
            .map(|_| JitProgram::compile(ir).unwrap())
            .collect();
        let mut values = Vec::with_capacity(MEASURED_SERIES);
        for (index, artifact) in artifacts.into_iter().enumerate() {
            if index < WARMUP_SERIES {
                black_box(
                    artifact
                        .create_with_event_config(config(), &event_config)
                        .unwrap(),
                );
                continue;
            }
            let start = Instant::now();
            let kernel = artifact
                .create_with_event_config(config(), &event_config)
                .unwrap();
            values.push(elapsed_us(start));
            black_box(kernel);
        }
        return summarize(values);
    }
    match backend {
        Backend::Vm => creation_series(|| {
            Vm::new_with_event_config(&program.bytecode, config(), &event_config).unwrap()
        }),
        Backend::Safe => creation_series(|| {
            FrameKernel::new_with_event_config(ir, config(), &event_config).unwrap()
        }),
        Backend::Compiled => unreachable!("compiled creation is measured above"),
        Backend::Adapter => creation_series(|| {
            create_cranelift_engine_from_compiled_with_event_config(
                program,
                EngineConfig::default(),
                &event_config,
            )
            .unwrap()
        }),
    }
}

#[derive(Clone, Copy)]
struct Execution {
    block: Summary,
    offline: Summary,
}

fn execution(
    program: &CompiledProgram,
    ir: &FrameKernelIr,
    backend: Backend,
    batch: usize,
    workload: &Workload,
) -> Execution {
    let channels = program.bytecode.output.channels();
    let mut runtime = create_runtime(program, ir, backend, workload);
    let mut block = vec![0.0; BLOCK_FRAMES * channels];
    let mut script = EventScript::new(workload, VM_BLOCKS * batch);
    for _ in 0..WARMUP_SERIES {
        for _ in 0..VM_BLOCKS * batch {
            script.render(&mut runtime, black_box(&mut block));
        }
        runtime.reset();
        script.reset();
    }
    let mut blocks = Vec::with_capacity(MEASURED_SERIES);
    for _ in 0..MEASURED_SERIES {
        let start = Instant::now();
        for _ in 0..VM_BLOCKS * batch {
            script.render(&mut runtime, black_box(&mut block));
        }
        blocks.push(elapsed_us(start) / (VM_BLOCKS * batch) as f64);
        runtime.reset();
        script.reset();
    }

    let frames = program.typed.render.render_samples as usize;
    let offline_blocks = frames.div_ceil(BLOCK_FRAMES) * batch;
    let mut script = EventScript::new(workload, offline_blocks);
    let mut wav = Vec::with_capacity(44 + frames * channels * 2);
    for _ in 0..WARMUP_SERIES {
        for _ in 0..batch {
            offline(&mut runtime, &mut script, program, &mut wav, &mut block);
        }
        runtime.reset();
        script.reset();
    }
    let mut offline_values = Vec::with_capacity(MEASURED_SERIES);
    for _ in 0..MEASURED_SERIES {
        let start = Instant::now();
        for _ in 0..batch {
            offline(&mut runtime, &mut script, program, &mut wav, &mut block);
        }
        offline_values.push(elapsed_us(start) / batch as f64);
        runtime.reset();
        script.reset();
    }
    Execution {
        block: summarize(blocks),
        offline: summarize(offline_values),
    }
}

fn offline(
    runtime: &mut Runtime<'_>,
    script: &mut EventScript,
    program: &CompiledProgram,
    wav: &mut Vec<u8>,
    scratch: &mut [f32],
) {
    wav.clear();
    let frames = program.typed.render.render_samples;
    let channels = program.bytecode.output.channels();
    write_wav_header_with_channels(wav, SAMPLE_RATE, frames, channels as u16).unwrap();
    let mut rendered = 0_usize;
    while rendered < frames as usize {
        let length = BLOCK_FRAMES.min(frames as usize - rendered);
        script.render(runtime, &mut scratch[..length * channels]);
        for sample in &scratch[..length * channels] {
            wav.extend_from_slice(&quantize_pcm16(*sample).unwrap().to_le_bytes());
        }
        rendered += length;
    }
    black_box(&wav);
}

fn render_values(
    program: &CompiledProgram,
    ir: &FrameKernelIr,
    backend: Backend,
    workload: &Workload,
) -> Vec<f32> {
    let channels = program.bytecode.output.channels();
    let frames = program.typed.render.render_samples as usize;
    let mut runtime = create_runtime(program, ir, backend, workload);
    let mut script = EventScript::new(workload, frames.div_ceil(BLOCK_FRAMES));
    let mut output = Vec::with_capacity(frames * channels);
    let mut scratch = vec![0.0; BLOCK_FRAMES * channels];
    while output.len() < frames * channels {
        let length = BLOCK_FRAMES.min(frames - output.len() / channels);
        script.render(&mut runtime, &mut scratch[..length * channels]);
        output.extend_from_slice(&scratch[..length * channels]);
    }
    output
}

#[derive(Clone, Copy, Debug)]
struct Distribution {
    p50: f64,
    p95: f64,
    p99: f64,
    mad: f64,
}

fn block_distribution(
    program: &CompiledProgram,
    ir: &FrameKernelIr,
    backend: Backend,
    workload: &Workload,
) -> Distribution {
    let mut runtime = create_runtime(program, ir, backend, workload);
    let mut script = EventScript::new(workload, STRESS_WARMUP + STRESS_BLOCKS);
    let channels = program.bytecode.output.channels();
    let mut block = vec![0.0; BLOCK_FRAMES * channels];
    for _ in 0..STRESS_WARMUP {
        script.render(&mut runtime, &mut block);
    }
    let mut values = Vec::with_capacity(STRESS_BLOCKS);
    for _ in 0..STRESS_BLOCKS {
        let start = Instant::now();
        script.render(&mut runtime, black_box(&mut block));
        values.push(elapsed_us(start));
    }
    let center = median(values.clone());
    let mad = summarize(values.clone()).mad;
    values.sort_by(f64::total_cmp);
    Distribution {
        p50: center,
        p95: values[(values.len() * 95 / 100).min(values.len() - 1)],
        p99: values[(values.len() * 99 / 100).min(values.len() - 1)],
        mad,
    }
}

fn timing_batch(workload: &Workload) -> usize {
    if matches!(workload.name, "gain" | "mix") {
        SHORT_TIMING_BATCH
    } else {
        1
    }
}

fn aa_percent(left: f64, right: f64) -> f64 {
    (left - right).abs() / ((left + right) / 2.0) * 100.0
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn command(program: &str, arguments: &[&str]) -> String {
    Command::new(program)
        .args(arguments)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .trim()
                .replace('\n', " | ")
        })
        .unwrap_or_else(|| "unknown".into())
}

fn environment() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let root = std::path::Path::new(manifest).join("../..");
    let root_lock = fs::read(root.join("Cargo.lock")).unwrap();
    let spike_lock = fs::read(std::path::Path::new(manifest).join("Cargo.lock")).unwrap();
    let cpu = fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|text| {
            text.lines()
                .find(|line| line.starts_with("model name"))
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "unknown CPU".into());
    println!("ENV,target={}", env::consts::ARCH);
    println!("ENV,os={}", env::consts::OS);
    println!("ENV,cpu={cpu}");
    println!(
        "ENV,logical_cpus={:?}",
        std::thread::available_parallelism()
    );
    println!("ENV,rustc={}", command("rustc", &["-vV"]));
    println!("ENV,uname={}", command("uname", &["-a"]));
    println!(
        "ENV,clocksource={}",
        fs::read_to_string("/sys/devices/system/clocksource/clocksource0/current_clocksource")
            .map(|value| value.trim().to_owned())
            .unwrap_or_else(|_| "unknown".into())
    );
    println!("ENV,commit={}", command("git", &["rev-parse", "HEAD"]));
    println!("ENV,tree={}", command("git", &["status", "--porcelain"]));
    println!(
        "ENV,profile=bench,root_lock={:016x},adapter_lock={:016x}",
        fnv1a64(&root_lock),
        fnv1a64(&spike_lock)
    );
    println!(
        "CONFIG,rate={SAMPLE_RATE},block={BLOCK_FRAMES},block_interval_us={BLOCK_INTERVAL_US},audio_us={AUDIO_US},warmup={WARMUP_SERIES},series={MEASURED_SERIES},vm_blocks={VM_BLOCKS},short_workloads=gain|mix,short_batch={SHORT_TIMING_BATCH},default_batch=1,stress_warmup={STRESS_WARMUP},stress_blocks={STRESS_BLOCKS}"
    );
}

fn optimization_name(optimization: OptimizationLevel) -> &'static str {
    match optimization {
        OptimizationLevel::None => "none",
        OptimizationLevel::Baseline => "baseline",
    }
}

fn pattern_values() -> Vec<f32> {
    let mut notes = control::MonoLatch::new(440.0);
    let cutoff = control::ParameterId(1);
    let mut parameters = control::ParameterBank::new(&[(cutoff, 1000.0)]);
    let mut adsr = envelope::Adsr::new();
    let mut pm = pm::PmSine::new();
    (0..9_600_u64)
        .map(|frame| {
            let iteration = frame / 4800;
            let offset = frame % 4800;
            let mut note_events = Vec::new();
            if offset == 0 {
                if iteration > 0 {
                    note_events.push(control::NoteEvent::NoteOff {
                        note_id: control::NoteId(2 * iteration),
                    });
                }
                note_events.push(control::NoteEvent::NoteOn {
                    note_id: control::NoteId(2 * iteration + 1),
                    frequency_hz: 440.0,
                    velocity: 0.8,
                });
            } else if offset == 2400 {
                note_events.push(control::NoteEvent::NoteOff {
                    note_id: control::NoteId(2 * iteration + 1),
                });
                note_events.push(control::NoteEvent::NoteOn {
                    note_id: control::NoteId(2 * iteration + 2),
                    frequency_hz: 660.0,
                    velocity: 0.7,
                });
            }
            let state = notes.next_batch(frame, &note_events).unwrap();

            let parameter_events = if offset == 0 {
                vec![control::ParameterEvent::Set {
                    parameter: cutoff,
                    value: 1000.0,
                }]
            } else if offset == 2400 {
                vec![control::ParameterEvent::LinearTo {
                    parameter: cutoff,
                    target: 3000.0,
                    duration: 2400,
                }]
            } else {
                Vec::new()
            };
            let parameter = parameters.next_frame(frame, &parameter_events).unwrap()[0].1;
            let envelope = adsr
                .next_sample_with_trigger(
                    state.gate,
                    state.trigger,
                    envelope::Parameters {
                        attack: 0.005,
                        decay: 0.01,
                        sustain: 0.6,
                        release: 0.02,
                    },
                    SAMPLE_RATE,
                )
                .unwrap();
            let repeated = if frame % 4800 == 0 { 0.25_f32 } else { 0.0 };
            let index = envelope + parameter as f32 / 12_000.0 + repeated;
            pm.next_sample_with_trigger(state.trigger, state.frequency_hz, index, 0.25, SAMPLE_RATE)
                .unwrap()
                * state.velocity
                * 0.15
        })
        .collect()
}

fn native_values(workload: &Workload) -> Vec<f32> {
    use stress::native::{BiquadLowpass, Noise, OnePoleLowpass, Oscillator, OscillatorKind, pan};

    if workload.name == "pattern_automation" {
        return pattern_values();
    }
    if is_event_workload(workload.name) {
        return workloads::workload_values(workload.name, 9_600, SAMPLE_RATE);
    }
    if workload.family.is_none() {
        return stress::native_samples(9_600);
    }
    if workload.name == "pm_two_operator" {
        let mut pair = pm::PmPair::new();
        return (0..9_600)
            .map(|_| pair.next_sample(480.0, 960.0, 1.5, SAMPLE_RATE))
            .collect();
    }
    if workload.name == "adsr" {
        let mut adsr = envelope::Adsr::new();
        return (0..9_600)
            .map(|frame| {
                adsr.next_sample(
                    frame % 1_024 < 256,
                    envelope::Parameters {
                        attack: 0.001,
                        decay: 0.002,
                        sustain: 0.5,
                        release: 0.001,
                    },
                    SAMPLE_RATE,
                )
                .unwrap()
            })
            .collect();
    }
    let kind = match workload.name {
        "sine" => OscillatorKind::Sine,
        "phasor" => OscillatorKind::Phasor,
        "saw" => OscillatorKind::Saw,
        "square" => OscillatorKind::Square,
        "triangle" => OscillatorKind::Triangle,
        "saw_polyblep" => OscillatorKind::SawPolyblep,
        "square_polyblep" => OscillatorKind::SquarePolyblep,
        _ => OscillatorKind::Sine,
    };
    let mut oscillator = Oscillator::new(kind);
    let mut one_pole = OnePoleLowpass::new();
    let mut biquad = BiquadLowpass::new();
    let mut noise = Noise::new(42);
    let channels = if workload.name == "pan" { 2 } else { 1 };
    let mut values = Vec::with_capacity(9_600 * channels);
    for _ in 0..9_600 {
        let samples = match workload.name {
            "gain" => [0.5 * 0.25, 0.0],
            "mix" => [0.5 * 0.5 + 0.25 * 0.5, 0.0],
            "pan" => pan(0.5, 0.0).unwrap(),
            "one_pole_lowpass" => [one_pole.next_sample(0.5, 480.0, SAMPLE_RATE).unwrap(), 0.0],
            "biquad_lowpass" => [
                biquad.next_sample(0.5, 480.0, 0.707, SAMPLE_RATE).unwrap(),
                0.0,
            ],
            "noise" => [noise.next_sample(), 0.0],
            _ => [oscillator.next_sample(480.0, SAMPLE_RATE).unwrap(), 0.0],
        };
        values.extend_from_slice(&samples[..channels]);
    }
    values
}

fn main() {
    if env::var_os("LINEN_BACKEND_BENCH").is_none() {
        println!("set LINEN_BACKEND_BENCH=1 to run the backend benchmark");
        return;
    }
    environment();
    let filter = env::var("LINEN_BACKEND_BENCH_FILTER").ok();
    let backend_filter = env::var("LINEN_BACKEND_BENCH_BACKEND").ok();
    assert!(
        backend_filter
            .as_deref()
            .is_none_or(|name| Backend::ALL.iter().any(|backend| backend.name() == name)),
        "unknown backend filter: {backend_filter:?}"
    );
    let mut aggregate: BTreeMap<(&'static str, Backend), (f64, f64)> = BTreeMap::new();
    let common = [OptimizationLevel::None, OptimizationLevel::Baseline]
        .into_iter()
        .flat_map(|optimization| {
            WORKLOADS
                .iter()
                .filter(|workload| workload.name != "pm_two_operator")
                .filter(|workload| filter.as_deref().is_none_or(|name| name == workload.name))
                .map(move |workload| (optimization, workload))
        });
    let pm = [OptimizationLevel::None, OptimizationLevel::Baseline]
        .into_iter()
        .flat_map(|optimization| {
            WORKLOADS
                .iter()
                .filter(|workload| workload.name == "pm_two_operator")
                .filter(|workload| filter.as_deref().is_none_or(|name| name == workload.name))
                .map(move |workload| (optimization, workload))
        });
    for (optimization, workload) in common.chain(pm) {
        let pair = compile_pair(workload, optimization);
        let ir = FrameKernelIr::lower(&pair.source.bytecode).unwrap();
        let source_hash = fnv1a64(graph_text(workload).as_bytes());
        let resources: KernelResources = resources(&ir).unwrap();
        let memory = KernelMemoryRequirements::for_ir(&ir, config()).unwrap();
        println!(
            "GRAPH,{},{},hash={:016x},nodes={},instructions={},values={},states={},operations={},blocks={},working_bytes={},delay_bytes={}",
            workload.name,
            optimization_name(optimization),
            source_hash,
            pair.source.ir.nodes.len(),
            pair.source.bytecode.instructions.len(),
            resources.values.total(),
            resources.state_slots,
            resources.operations,
            resources.blocks,
            memory.working_bytes,
            memory.delay_bytes
        );

        let source_values = render_values(&pair.source, &ir, Backend::Vm, workload);
        assert_eq!(
            render_values(&pair.source, &ir, Backend::Safe, workload),
            source_values,
            "safe parity {}/{}",
            workload.name,
            optimization_name(optimization)
        );
        assert_eq!(
            render_values(&pair.source, &ir, Backend::Compiled, workload),
            source_values,
            "compiled parity {}/{}",
            workload.name,
            optimization_name(optimization)
        );
        assert_eq!(
            render_values(&pair.source, &ir, Backend::Adapter, workload),
            source_values,
            "adapter Engine parity {}/{}",
            workload.name,
            optimization_name(optimization)
        );
        let native_values = native_values(workload);
        assert_eq!(
            native_values,
            source_values,
            "native parity {}/{}",
            workload.name,
            optimization_name(optimization)
        );
        println!(
            "PARITY,{},{},frames={},bitwise=true",
            workload.name,
            optimization_name(optimization),
            source_values.len()
        );

        let source_compile = compile_timing(workload, optimization);
        let lower = lower_timing(&pair.source);
        let jit = jit_timing(&ir);
        println!(
            "COMPILE,{},{},source={:.3}/{:.3},lower={:.3}/{:.3},jit={:.3}/{:.3},code_size={}",
            workload.name,
            optimization_name(optimization),
            source_compile.median,
            source_compile.mad,
            lower.median,
            lower.mad,
            jit.median,
            jit.mad,
            JitProgram::compile(&ir).unwrap().code_size()
        );

        for backend in Backend::ALL.into_iter().filter(|backend| {
            backend_filter
                .as_deref()
                .is_none_or(|name| name == backend.name())
        }) {
            let batch = timing_batch(workload);
            let create = create_timing(&pair.source, &ir, backend, workload);
            let measured = execution(&pair.source, &ir, backend, batch, workload);
            aggregate
                .entry((optimization_name(optimization), backend))
                .and_modify(|total| {
                    total.0 += measured.block.median;
                    total.1 += measured.offline.median;
                })
                .or_insert((measured.block.median, measured.offline.median));
            println!(
                "TIMING,{},{},{},batch={batch},create={:.3}/{:.3},block={:.3}/{:.3},offline={:.3}/{:.3},block_interval_pct={:.6},audio_pct={:.6}",
                workload.name,
                optimization_name(optimization),
                backend.name(),
                create.median,
                create.mad,
                measured.block.median,
                measured.block.mad,
                measured.offline.median,
                measured.offline.mad,
                measured.block.median / BLOCK_INTERVAL_US * 100.0,
                measured.offline.median / AUDIO_US * 100.0
            );
            if matches!(
                workload.name,
                "gain" | "mix" | "one_pole_lowpass" | "pm_two_operator" | "source_dsp_stress_16"
            ) || is_event_workload(workload.name)
            {
                let repeated = execution(&pair.source, &ir, backend, batch, workload);
                let block_aa = aa_percent(measured.block.median, repeated.block.median);
                let offline_aa = aa_percent(measured.offline.median, repeated.offline.median);
                println!(
                    "AA,{},{},{},block_pct={block_aa:.3},offline_pct={offline_aa:.3},valid={}",
                    workload.name,
                    optimization_name(optimization),
                    backend.name(),
                    block_aa <= 5.0 && offline_aa <= 5.0
                );
            }
            if workload.family.is_none() || workload.name == "pm_two_operator" {
                let distribution = block_distribution(&pair.source, &ir, backend, workload);
                let budget = distribution.p50 <= 666.667
                    && distribution.p99 <= 1333.333
                    && measured.offline.median <= 100_000.0;
                println!(
                    "STRESS,{},{},{},p50={:.3},p95={:.3},p99={:.3},mad={:.3},offline={:.3},absolute_budget={}",
                    workload.name,
                    optimization_name(optimization),
                    backend.name(),
                    distribution.p50,
                    distribution.p95,
                    distribution.p99,
                    distribution.mad,
                    measured.offline.median,
                    budget
                );
            }
        }
    }
    for ((optimization, backend), (block, offline)) in &aggregate {
        println!(
            "AGGREGATE,{optimization},{},block_sum={block:.3},offline_sum={offline:.3}",
            backend.name()
        );
    }
    if backend_filter.is_none() {
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            let name = optimization_name(optimization);
            let vm = aggregate[&(name, Backend::Vm)].0;
            for backend in [Backend::Safe, Backend::Compiled] {
                let candidate = aggregate[&(name, backend)].0;
                println!(
                    "IMPROVEMENT,{name},{},vs_vm_pct={:.3},safe_target_25={}",
                    backend.name(),
                    (1.0 - candidate / vm) * 100.0,
                    (1.0 - candidate / vm) >= 0.25
                );
            }
        }
    }
}
