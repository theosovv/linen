#![allow(unsafe_code)]

mod common;

use std::alloc::{GlobalAlloc, Layout};
use std::cell::Cell;
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex, MutexGuard};

use linen::module::ModuleSourceSet;
use linen::sema::PatternLimits;
use linen::vm::{Vm, VmRuntimeError};
use linen::{
    CompileConfig, Engine, EngineConfig, EngineRuntimeError, ErrorCode, EventConfig, EventScalar,
    ExecutableProgram, ModuleCompileError as CompileError, ModuleCompileOutcome, OfflineEventInput,
    QueueId, RealtimeCallback, RenderConfig, RenderConfigError, compile_modules, create_vm,
};

fn compile(source: &str, config: RenderConfig) -> Result<ModuleCompileOutcome, RenderConfigError> {
    Ok(common::compile_with_stdlib(source, config))
}

fn compile_with_config(
    logical_name: &str,
    source: &str,
    config: CompileConfig,
    render_config: RenderConfig,
) -> Result<ModuleCompileOutcome, RenderConfigError> {
    Ok(common::compile_with_stdlib_config(
        logical_name,
        source,
        config,
        render_config,
    ))
}

fn compile_executable(
    source: &str,
    config: RenderConfig,
) -> Result<ModuleCompileOutcome<ExecutableProgram>, RenderConfigError> {
    Ok(common::compile_executable_with_stdlib(source, config))
}

struct CountingAllocator;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
static TEST_LOCK: Mutex<()> = Mutex::new(());

thread_local! {
    static MEASURING: Cell<bool> = const { Cell::new(false) };
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn record_allocation() {
    if MEASURING.with(Cell::get) {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
    }
}

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record_allocation();
        unsafe { std::alloc::System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record_allocation();
        unsafe { std::alloc::System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        record_allocation();
        unsafe { std::alloc::System.realloc(pointer, layout, size) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { std::alloc::System.dealloc(pointer, layout) }
    }
}

struct MeasurementGuard;

impl MeasurementGuard {
    fn new() -> Self {
        MEASURING.with(|measuring| measuring.set(true));
        Self
    }
}

impl Drop for MeasurementGuard {
    fn drop(&mut self) {
        MEASURING.with(|measuring| measuring.set(false));
    }
}

struct Measurement<T> {
    result: T,
    before: usize,
    after: usize,
}

fn measure<T>(operation: impl FnOnce() -> T) -> Measurement<T> {
    let before = ALLOCATIONS.load(Ordering::Relaxed);
    let guard = MeasurementGuard::new();
    let result = operation();
    drop(guard);
    let after = ALLOCATIONS.load(Ordering::Relaxed);
    Measurement {
        result,
        before,
        after,
    }
}

fn test_lock() -> MutexGuard<'static, ()> {
    TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn exercise_vm(
    vm: &mut Vm<'_>,
    block: &mut [f32],
    lengths: &[usize],
) -> Result<(), VmRuntimeError> {
    for &length in lengths {
        vm.render_into(&mut block[..length])?;
    }
    vm.reset();
    Ok(())
}

fn exercise_kernel(
    kernel: &mut linen::kernel::FrameKernel,
    block: &mut [f32],
    lengths: &[usize],
) -> Result<(), linen::kernel::KernelRuntimeError> {
    for &length in lengths {
        kernel.render_into(&mut block[..length])?;
    }
    kernel.reset();
    Ok(())
}

fn exercise_engine(
    engine: &mut Engine<'_>,
    block: &mut [f32],
    lengths: &[usize],
) -> Result<(), EngineRuntimeError> {
    for &length in lengths {
        engine.render_into(&mut block[..length])?;
    }
    engine.reset();
    Ok(())
}

fn assert_zero_allocations(label: &str, measurement: Measurement<Result<(), VmRuntimeError>>) {
    let Measurement {
        result,
        before,
        after,
    } = measurement;
    result.unwrap_or_else(|error| panic!("{label}: VM operation failed: {error}"));
    assert_eq!(
        after,
        before,
        "{label}: steady-state allocated; before={before}, after={after}, delta={}",
        after - before
    );
}

#[test]
fn spec_10_1_render_into_and_reset_have_zero_allocations_after_initialization() {
    let _guard = test_lock();
    for source in [
        include_str!("../fixtures/valid/stage-03-block-partitions.ln"),
        include_str!("../fixtures/valid/stage-04-blocks-pipeline.ln"),
        include_str!("../fixtures/valid/stage-05-oscillators.ln"),
        include_str!("../fixtures/valid/stage-05-stereo.ln"),
        include_str!("../fixtures/valid/stage-05-pan.ln"),
        include_str!("../fixtures/valid/stage-05-noise.ln"),
    ] {
        let program = compile(source, RenderConfig::default())
            .expect("the default config is valid")
            .result
            .expect("the allocation fixture must compile");
        let channels = program.bytecode.output.channels();
        let mut vm = create_vm(&program).expect("compiled bytecode must create a VM");
        let mut block = vec![0.0; program.config.block_size * channels];
        let lengths = [1, 7, 2, 128, 3, 0].map(|frames| frames * channels);

        exercise_vm(&mut vm, &mut block, &lengths)
            .expect("the complete initialization warm-up must succeed");
        let measurement = measure(|| exercise_vm(&mut vm, &mut block, &lengths));
        assert_zero_allocations(source, measurement);
    }
    assert_stage5_stereo_render_and_reset_have_zero_allocations();
}

fn assert_stage5_stereo_render_and_reset_have_zero_allocations() {
    use linen::bytecode::{AudioRegister, Bytecode, Instruction, OutputLayout, ScalarRegister};
    use linen::vm::{Vm, VmConfig};

    let bytecode = Bytecode {
        instructions: vec![
            Instruction::ConstScalar {
                dst: ScalarRegister::new(0),
                value: 0.25,
            },
            Instruction::ConstScalar {
                dst: ScalarRegister::new(1),
                value: -0.5,
            },
            Instruction::Lift {
                dst: AudioRegister::new(0),
                src: ScalarRegister::new(0),
            },
            Instruction::Lift {
                dst: AudioRegister::new(1),
                src: ScalarRegister::new(1),
            },
            Instruction::MakeStereo {
                dst_left: AudioRegister::new(2),
                dst_right: AudioRegister::new(3),
                src_left: AudioRegister::new(0),
                src_right: AudioRegister::new(1),
            },
            Instruction::SetStereoOutput {
                src_left: AudioRegister::new(2),
                src_right: AudioRegister::new(3),
            },
        ],
        scalar_register_count: 2,
        audio_register_count: 6,
        wide_register_count: 0,
        word_register_count: 0,
        predicate_register_count: 0,
        state_count: 0,
        stores: Vec::new(),
        sequences: Vec::new(),
        events: Vec::new(),
        event_loops: Vec::new(),
        emit_payloads: Vec::new(),
        event_memory_bytes: 0,
        output: OutputLayout::Stereo {
            left: AudioRegister::new(4),
            right: AudioRegister::new(5),
        },
        control_source_count: 0,
        control_origins: Vec::new(),
        debug_origins: None,
    };
    let mut vm = Vm::new(&bytecode, VmConfig::default()).unwrap();
    let mut block = vec![0.0; 256];
    let lengths = [2, 6, 4, 256, 0];

    exercise_vm(&mut vm, &mut block, &lengths).expect("stereo warm-up must succeed");
    let measurement = measure(|| exercise_vm(&mut vm, &mut block, &lengths));
    assert_zero_allocations("manual stereo bytecode", measurement);
}

#[test]
fn spec_10_1_polyblep_render_and_reset_have_zero_steady_state_allocations() {
    let _guard = test_lock();
    let source = include_str!("../fixtures/valid/stage-05d-polyblep.ln");
    let program = compile(source, RenderConfig::default())
        .expect("the default config is valid")
        .result
        .expect("the PolyBLEP allocation fixture must compile");
    let mut vm = create_vm(&program).expect("compiled PolyBLEP bytecode must create a VM");
    let mut block = vec![0.0; program.config.block_size];
    let lengths = [1, 7, 2, 128, 3, 0];

    exercise_vm(&mut vm, &mut block, &lengths).expect("PolyBLEP warm-up must succeed");
    let measurement = measure(|| exercise_vm(&mut vm, &mut block, &lengths));
    assert_zero_allocations("PolyBLEP", measurement);
}

#[test]
fn spec_10_1_stage6_render_and_reset_have_zero_steady_state_allocations() {
    let _guard = test_lock();
    for source in [
        include_str!("../fixtures/valid/stage-06-filters.ln"),
        include_str!("../fixtures/valid/stage-06-delay.ln"),
        include_str!("../fixtures/valid/stage-06-feedback.ln"),
    ] {
        let program = compile(source, RenderConfig::default())
            .unwrap()
            .result
            .expect("the stage 6 allocation fixture must compile");
        let mut vm = create_vm(&program).expect("stage 6 bytecode must create a VM");
        let mut block = vec![0.0; program.config.block_size];
        let lengths = [1, 7, 2, 128, 3, 0];

        exercise_vm(&mut vm, &mut block, &lengths).expect("stage 6 warm-up must succeed");
        let measurement = measure(|| exercise_vm(&mut vm, &mut block, &lengths));
        assert_zero_allocations(source, measurement);
    }
}

#[test]
fn spec_6h_2_allocation_counter_detects_an_intentional_same_thread_control() {
    let _guard = test_lock();
    let measurement = measure(|| {
        let allocation = Vec::<u8>::with_capacity(64);
        black_box(allocation);
    });
    assert_eq!(
        measurement.after - measurement.before,
        1,
        "the intentional Vec allocation identifies the same-thread control"
    );
}

#[test]
fn spec_6h_2_parallel_harness_allocation_does_not_enter_the_measured_delta() {
    let _guard = test_lock();
    let enter = std::sync::Arc::new(Barrier::new(2));
    let exit = std::sync::Arc::new(Barrier::new(2));
    let worker_enter = enter.clone();
    let worker_exit = exit.clone();
    let worker = std::thread::spawn(move || {
        for _ in 0..2 {
            worker_enter.wait();
            let allocation = Vec::<u8>::with_capacity(64);
            black_box(allocation);
            worker_exit.wait();
        }
    });

    enter.wait();
    exit.wait();
    let measurement = measure(|| {
        enter.wait();
        exit.wait();
    });
    worker
        .join()
        .expect("the allocation control worker succeeds");
    assert_eq!(
        measurement.after, measurement.before,
        "the worker allocation must remain outside the current-thread measured region"
    );
}

#[test]
fn spec_10_1_regression_pattern_limit_precedes_specialized_matrix_allocation() {
    let _guard = test_lock();
    let source = include_str!("../fixtures/regression/stage-07b-specialized-budget.ln");
    let covered = 8;
    let before_specialization = covered * covered + 2 * covered - 1;
    let compile_with_steps = |max_analysis_steps| {
        let config = CompileConfig {
            patterns: PatternLimits { max_analysis_steps },
            ..CompileConfig::default()
        };
        measure(|| {
            compile_with_config("pattern-budget.ln", source, config, RenderConfig::default())
                .expect("the render configuration is valid")
        })
    };

    let before_parent = compile_with_steps(before_specialization - 1);
    let before_child = compile_with_steps(before_specialization);
    for measurement in [&before_parent, &before_child] {
        match &measurement.result.result {
            Err(CompileError::Diagnostic(diagnostic)) => {
                assert_eq!(diagnostic.code(), ErrorCode::PatternAnalysisLimit);
            }
            other => panic!("expected a pattern analysis limit, got {other:?}"),
        }
    }
    assert_eq!(
        before_child.after - before_child.before,
        before_parent.after - before_parent.before,
        "the next permitted parent cell must not allocate the over-budget child matrix"
    );
}

#[test]
fn spec_10_1_stdlib_mixing_render_and_reset_have_zero_steady_state_allocations() {
    let _guard = test_lock();
    let mut sources = ModuleSourceSet::new(
        "main.ln",
        include_str!("../fixtures/valid/stage-07c/main.ln"),
    )
    .expect("the stdlib entry path is valid");
    sources
        .add_module(
            "stdlib/constants.ln",
            include_str!("../stdlib/constants.ln"),
        )
        .expect("the stdlib constants path is valid and unique");
    sources
        .add_module("stdlib/mixing.ln", include_str!("../stdlib/mixing.ln"))
        .expect("the stdlib module path is valid and unique");
    sources
        .add_module(
            "stdlib/oscillators.ln",
            include_str!("../stdlib/oscillators.ln"),
        )
        .unwrap();
    let program = compile_modules(&sources, CompileConfig::default(), RenderConfig::default())
        .expect("the default config is valid")
        .result
        .expect("the stdlib allocation fixture must compile");
    let mut vm = create_vm(&program).expect("stdlib bytecode must create a VM");
    let mut block = vec![0.0; program.config.block_size];
    let lengths = [1, 7, 2, 128, 3, 0];

    exercise_vm(&mut vm, &mut block, &lengths).expect("stdlib warm-up must succeed");
    let measurement = measure(|| exercise_vm(&mut vm, &mut block, &lengths));
    assert_zero_allocations("stdlib mixing", measurement);
}

#[test]
fn spec_10_1_stage7d_compile_create_and_engine_render_are_measured_separately() {
    let _guard = test_lock();
    let source = include_str!("../fixtures/valid/stage-06-delay.ln");
    let compile_measurement = measure(|| {
        compile_executable(source, RenderConfig::default())
            .expect("the default render configuration is valid")
    });
    let compile_allocations = compile_measurement.after - compile_measurement.before;
    assert!(
        compile_allocations > 0,
        "compiling the graph must allocate its owned artifacts: before={}, after={}",
        compile_measurement.before,
        compile_measurement.after
    );
    let outcome = compile_measurement.result;
    let program = outcome.result.expect("the delay fixture must compile");
    let config = EngineConfig::default();

    let create_measurement = measure(|| program.create_engine(config));
    let create_allocations = create_measurement.after - create_measurement.before;
    assert!(
        create_allocations > 0,
        "Engine creation must allocate its preallocated state: before={}, after={}",
        create_measurement.before,
        create_measurement.after
    );
    let mut engine = create_measurement
        .result
        .expect("the delay fixture must fit the default Engine budget");
    let channels = program.as_compiled().bytecode.output.channels();
    let mut block = vec![0.0; config.block_size * channels];
    let lengths = [1, 7, 2, 128, 3, 0].map(|frames| frames * channels);

    exercise_engine(&mut engine, &mut block, &lengths)
        .expect("the complete Engine warm-up must succeed");
    let render_measurement = measure(|| exercise_engine(&mut engine, &mut block, &lengths));
    assert_zero_allocations("stage 7D Engine render/reset", render_measurement);

    let mismatch_measurement = measure(|| {
        program.create_engine(EngineConfig {
            sample_rate: 44_100,
            ..config
        })
    });
    assert_eq!(
        mismatch_measurement.after, mismatch_measurement.before,
        "sample-rate mismatch must be rejected before allocations: before={}, after={}",
        mismatch_measurement.before, mismatch_measurement.after
    );
    assert!(matches!(
        mismatch_measurement.result,
        Err(linen::EngineCreateError::SampleRateMismatch {
            program: 48_000,
            requested: 44_100,
        })
    ));
}

#[test]
fn spec_10_1_stage7e_owned_callback_creation_render_reset_and_errors_are_separate() {
    let _guard = test_lock();
    let program = Arc::new(
        compile_executable(
            "use \"stdlib/oscillators.ln\" as oscillators; let out = stereo(oscillators.sine(480) * 0.5, 0.25); render 1ms;",
            RenderConfig::default(),
        )
        .unwrap()
        .result
        .expect("the realtime allocation fixture must compile"),
    );
    let create_measurement = measure(|| RealtimeCallback::new(&program, EngineConfig::default()));
    let create_allocations = create_measurement.after - create_measurement.before;
    assert!(
        create_allocations > 0,
        "OwnedEngine and monitor creation must allocate before steady state: before={}, after={}",
        create_measurement.before,
        create_measurement.after
    );
    let (mut callback, monitor) = create_measurement
        .result
        .expect("the realtime callback must be created");
    let mut block = vec![7.0; 512];
    let mut exercise = || {
        for frames in [0_usize, 1, 7, 2, 128, 3, 256] {
            callback.render_output(&mut block[..frames * 2]);
        }
        callback.reset();
    };
    exercise();
    let render_measurement = measure(&mut exercise);
    assert_eq!(
        render_measurement.after,
        render_measurement.before,
        "steady-state realtime callback allocated: before={}, after={}, delta={}",
        render_measurement.before,
        render_measurement.after,
        render_measurement.after - render_measurement.before
    );
    drop(exercise);

    let xrun_measurement = measure(|| {
        monitor.record_stream_error(cpal::Error::new(cpal::ErrorKind::Xrun));
    });
    assert_eq!(xrun_measurement.after, xrun_measurement.before);
    assert_eq!(monitor.stats().xruns, 1);
    assert_eq!(monitor.stats().underruns, 1);

    let fatal_measurement = measure(|| {
        monitor.record_stream_error(cpal::Error::new(cpal::ErrorKind::DeviceNotAvailable));
    });
    assert_eq!(fatal_measurement.after, fatal_measurement.before);
    assert!(monitor.has_fatal_stream_error());
    assert!(monitor.take_stream_error().is_some());

    let failing = Arc::new(
        compile_executable(
            "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(480) / 0; render 1ms;",
            RenderConfig::default(),
        )
        .unwrap()
        .result
        .expect("the failing realtime fixture must compile"),
    );
    let (mut failing, failing_monitor) =
        RealtimeCallback::new(&failing, EngineConfig::default()).unwrap();
    let mut output = [7.0; 3];
    failing.render_output(&mut output);
    failing.reset();
    let error_measurement = measure(|| {
        failing.render_output(&mut output);
        failing.render_output(&mut output);
        failing.reset();
    });
    assert_eq!(
        error_measurement.after,
        error_measurement.before,
        "realtime error/retry/reset allocated: before={}, after={}, delta={}",
        error_measurement.before,
        error_measurement.after,
        error_measurement.after - error_measurement.before
    );
    assert_eq!(failing_monitor.stats(), linen::CallbackStats::default());
}

#[test]
fn spec_10_1_stage7g_typed_source_render_and_reset_have_zero_steady_state_allocations() {
    let _guard = test_lock();
    let mut sources = ModuleSourceSet::new(
        "main.ln",
        include_str!("../fixtures/valid/stage-07g-source-migration.ln"),
    )
    .unwrap();
    for (path, source) in [
        (
            "stdlib/constants.ln",
            include_str!("../stdlib/constants.ln"),
        ),
        ("stdlib/mixing.ln", include_str!("../stdlib/mixing.ln")),
        (
            "stdlib/oscillators.ln",
            include_str!("../stdlib/oscillators.ln"),
        ),
        ("stdlib/filters.ln", include_str!("../stdlib/filters.ln")),
        ("stdlib/random.ln", include_str!("../stdlib/random.ln")),
    ] {
        sources.add_module(path, source).unwrap();
    }
    let program = compile_modules(&sources, CompileConfig::default(), RenderConfig::default())
        .unwrap()
        .result
        .expect("the stage-7G allocation fixture must compile");
    let mut vm = create_vm(&program).unwrap();
    let mut block = vec![0.0; program.config.block_size * program.bytecode.output.channels()];
    let lengths = [1, 7, 2, 128, 3, 0].map(|frames| frames * 2);

    exercise_vm(&mut vm, &mut block, &lengths).expect("stage-7G warm-up must succeed");
    let measurement = measure(|| exercise_vm(&mut vm, &mut block, &lengths));
    assert_zero_allocations("stage-7G typed source", measurement);
}

#[test]
fn spec_10_1_stage7g3_record_feedback_and_source_rbj_have_zero_steady_state_allocations() {
    let _guard = test_lock();
    let record = compile(
        concat!(
            "type State = { x1: Sig64, x2: Sig64 }; ",
            "let out = narrow(feedback(previous: State, State { x1: 0, x2: 0 }) { ",
            "step(previous.x1 + 1, State { x1: previous.x1 + 1, x2: previous.x2 + 1 }) ",
            "}); render 1ms;"
        ),
        RenderConfig::default(),
    )
    .unwrap()
    .result
    .expect("record feedback allocation source must compile");
    let mut vm = create_vm(&record).unwrap();
    let mut block = vec![0.0; record.config.block_size];
    let lengths = [1, 7, 2, 128, 3, 0];
    exercise_vm(&mut vm, &mut block, &lengths).expect("record feedback warm-up must succeed");
    let measurement = measure(|| exercise_vm(&mut vm, &mut block, &lengths));
    assert_zero_allocations("stage-7G.3 record feedback", measurement);

    let mut sources = ModuleSourceSet::new(
        "main.ln",
        concat!(
            "use \"stdlib/filters.ln\" as filters; ",
            "let out = filters.biquad_lowpass(0.5, 480, 0.707); render 1ms;"
        ),
    )
    .unwrap();
    sources
        .add_module(
            "stdlib/constants.ln",
            include_str!("../stdlib/constants.ln"),
        )
        .unwrap();
    sources
        .add_module("stdlib/filters.ln", include_str!("../stdlib/filters.ln"))
        .unwrap();
    let rbj = compile_modules(&sources, CompileConfig::default(), RenderConfig::default())
        .unwrap()
        .result
        .expect("source RBJ allocation source must compile");
    let mut vm = create_vm(&rbj).unwrap();
    let mut block = vec![0.0; rbj.config.block_size];
    exercise_vm(&mut vm, &mut block, &lengths).expect("source RBJ warm-up must succeed");
    let measurement = measure(|| exercise_vm(&mut vm, &mut block, &lengths));
    assert_zero_allocations("stage-7G.3 source RBJ", measurement);
}

#[test]
fn spec_10_1_stage7g4_safe_kernel_render_error_and_reset_have_zero_allocations() {
    use linen::kernel::{FrameKernel, FrameKernelIr};
    use linen::vm::VmConfig;

    let _guard = test_lock();
    let record = compile(
        concat!(
            "type State = { x1: Sig64, x2: Sig64 }; ",
            "let out = narrow(feedback(previous: State, State { x1: 0, x2: 0 }) { ",
            "step(previous.x1 + 1, State { x1: previous.x1 + 1, x2: previous.x2 + 1 }) ",
            "}); render 1ms;"
        ),
        RenderConfig::default(),
    )
    .unwrap()
    .result
    .expect("kernel record source must compile");
    let mut sources = ModuleSourceSet::new(
        "main.ln",
        concat!(
            "use \"stdlib/filters.ln\" as filters; ",
            "let out = filters.biquad_lowpass(0.5, 480, 0.707); render 1ms;"
        ),
    )
    .unwrap();
    sources
        .add_module(
            "stdlib/constants.ln",
            include_str!("../stdlib/constants.ln"),
        )
        .unwrap();
    sources
        .add_module("stdlib/filters.ln", include_str!("../stdlib/filters.ln"))
        .unwrap();
    let rbj = compile_modules(&sources, CompileConfig::default(), RenderConfig::default())
        .unwrap()
        .result
        .expect("kernel RBJ source must compile");
    let lengths = [1, 7, 2, 128, 3, 0];

    for (label, program) in [("kernel record", record), ("kernel RBJ", rbj)] {
        let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
        let mut kernel = FrameKernel::new(&ir, VmConfig::default()).unwrap();
        let mut block = vec![0.0; program.config.block_size];
        exercise_kernel(&mut kernel, &mut block, &lengths).expect("kernel warm-up must succeed");
        let measurement = measure(|| exercise_kernel(&mut kernel, &mut block, &lengths));
        assert_eq!(
            measurement.after, measurement.before,
            "{label}: steady-state allocated; before={}, after={}",
            measurement.before, measurement.after
        );
        measurement
            .result
            .expect("kernel measured render must succeed");
    }

    let failing = compile(
        "let value = narrow(0) / narrow(0); let out = ensure_finite32(value); render 1ms;",
        RenderConfig::default(),
    )
    .unwrap()
    .result
    .unwrap();
    let ir = FrameKernelIr::lower(&failing.bytecode).unwrap();
    let mut kernel = FrameKernel::new(&ir, VmConfig::default()).unwrap();
    let mut sample = [0.0];
    kernel.render_into(&mut sample).unwrap_err();
    kernel.reset();
    let measurement = measure(|| {
        kernel.render_into(&mut sample).unwrap_err();
        kernel.render_into(&mut []).unwrap_err();
        kernel.reset();
    });
    assert_eq!(measurement.after, measurement.before);
}

#[test]
fn spec_10_1_stage8a_adsr_render_and_reset_have_zero_steady_state_allocations() {
    let _guard = test_lock();
    let program = compile(
        include_str!("../fixtures/valid/stage-08a/one-note.ln"),
        RenderConfig {
            sample_rate: 8192,
            block_size: 128,
            ..RenderConfig::default()
        },
    )
    .unwrap()
    .result
    .expect("the ADSR allocation fixture must compile");
    let mut vm = create_vm(&program).expect("ADSR bytecode must create a VM");
    let mut block = vec![0.0; 128];
    let exercise = |vm: &mut Vm<'_>, block: &mut [f32]| -> Result<(), VmRuntimeError> {
        for _ in 0..64 {
            vm.render_into(block)?;
        }
        vm.reset();
        Ok(())
    };

    exercise(&mut vm, &mut block).expect("the complete ADSR warm-up must succeed");
    let measurement = measure(|| exercise(&mut vm, &mut block));
    assert_zero_allocations("stage-8A ADSR", measurement);
}

#[test]
fn spec_10_1_ensure_success_error_and_reset_have_zero_steady_state_allocations() {
    let _guard = test_lock();
    let successful = compile(
        "let validation = ensure(true); let out = select32(validation, 0.25, 0.5); render 1ms;",
        RenderConfig::default(),
    )
    .unwrap()
    .result
    .expect("successful Ensure must compile");
    let mut vm = create_vm(&successful).unwrap();
    let mut block = vec![0.0; successful.config.block_size];
    let lengths = [1, 7, 2, 128, 3, 0];
    exercise_vm(&mut vm, &mut block, &lengths).unwrap();
    let measurement = measure(|| exercise_vm(&mut vm, &mut block, &lengths));
    assert_zero_allocations("successful Ensure", measurement);

    let failing = compile(
        "let validation = ensure(false); let out = 0; render 1ms;",
        RenderConfig::default(),
    )
    .unwrap()
    .result
    .expect("failing Ensure must compile");
    let mut vm = create_vm(&failing).unwrap();
    let mut sample = [0.0];
    assert!(matches!(
        vm.render_into(&mut sample),
        Err(VmRuntimeError::CheckFailed {
            sample_index: 0,
            ..
        })
    ));
    vm.reset();
    let measurement = measure(|| {
        vm.render_into(&mut sample).unwrap_err();
        vm.render_into(&mut []).unwrap_err();
        vm.reset();
    });
    assert_eq!(
        measurement.after, measurement.before,
        "failing Ensure allocated in steady state"
    );
}

#[test]
fn spec_10_1_stage8b_pm_render_and_reset_have_zero_steady_state_allocations() {
    let _guard = test_lock();
    let program = compile(
        include_str!("../fixtures/valid/stage-08b/stationary-pair.ln"),
        RenderConfig {
            sample_rate: 8192,
            block_size: 128,
            ..RenderConfig::default()
        },
    )
    .unwrap()
    .result
    .expect("the PM allocation fixture must compile");
    let mut vm = create_vm(&program).expect("PM bytecode must create a VM");
    let mut block = vec![0.0; 128];
    let exercise = |vm: &mut Vm<'_>, block: &mut [f32]| -> Result<(), VmRuntimeError> {
        for _ in 0..64 {
            vm.render_into(block)?;
        }
        vm.reset();
        Ok(())
    };

    exercise(&mut vm, &mut block).expect("the complete PM warm-up must succeed");
    let measurement = measure(|| exercise(&mut vm, &mut block));
    assert_zero_allocations("stage-8B PM", measurement);
}

#[test]
fn spec_4_11_bounded_store_render_and_reset_have_zero_steady_state_allocations() {
    let program = common::compile_program(
        "let bank: Store<Sig, 3> = store_from_seq([0.1, 0.2, 0.3]);\nlet before = store_get(bank, u64(1));\nlet changed = store_set(bank, u64(1), 0.75);\nlet after = store_get(bank, u64(1));\nlet out = before + after * 0;\nrender 0.375ms;",
        2,
    );
    let mut vm = create_vm(&program).expect("bounded VM creation must succeed");
    let mut block = [0.0; 6];
    let lengths = [2, 1, 0];
    exercise_vm(&mut vm, &mut block, &lengths).expect("bounded warm-up must succeed");
    let measurement = measure(|| exercise_vm(&mut vm, &mut block, &lengths));
    assert_zero_allocations("bounded Store render", measurement);
    let measurement = measure(|| {
        vm.reset();
        Ok(())
    });
    assert_zero_allocations("bounded Store reset", measurement);
}

#[test]
fn spec_4_11_bounded_cfg_render_and_reset_have_zero_steady_state_allocations() {
    let _guard = test_lock();
    let program = common::compile_program(
        "type Choice = | A { value: Sig } | B { value: Sig };\nlet choices: Seq<Choice, 2> = [A { value: 0.1 }, B { value: 0.2 }];\nlet selected = seq_get(choices, u64(1));\nlet result = match selected { | A { value } => value | B { value } => value };\nlet summands: Seq<Sig, 1> = [result];\nlet sum: Sig = fold_seq(summands, 0.0, (state, element) => state + element);\nlet steps: Seq<Sig, 2> = [0.1, 0.2];\nlet bank: Store<Sig, 1> = store_from_seq([0.0]);\nlet effects = each_seq(steps, (element) => store_set(bank, u64(0), element));\nlet out = sum + store_get(bank, u64(0));\nrender 0.375ms;",
        2,
    );
    let mut vm = create_vm(&program).expect("bounded CFG VM creation must succeed");
    let mut block = [0.0; 6];
    let lengths = [2, 1, 0];
    exercise_vm(&mut vm, &mut block, &lengths).expect("bounded CFG warm-up must succeed");
    let measurement = measure(|| exercise_vm(&mut vm, &mut block, &lengths));
    assert_zero_allocations("bounded CFG render", measurement);
    let measurement = measure(|| {
        vm.reset();
        Ok(())
    });
    assert_zero_allocations("bounded CFG reset", measurement);

    let ir = linen::kernel::FrameKernelIr::lower(&program.bytecode)
        .expect("bounded CFG kernel lowering must succeed");
    let mut kernel = linen::kernel::FrameKernel::new(
        &ir,
        linen::vm::VmConfig {
            sample_rate: program.config.sample_rate,
            block_size: program.config.block_size,
            max_delay_buffer_bytes: program.config.max_delay_buffer_bytes,
            max_vm_memory_bytes: program.config.max_vm_memory_bytes,
            max_event_memory_bytes: program.config.max_event_memory_bytes,
        },
    )
    .expect("bounded CFG kernel creation must succeed");
    exercise_kernel(&mut kernel, &mut block, &lengths).expect("bounded CFG kernel warm-up");
    let measurement = measure(|| exercise_kernel(&mut kernel, &mut block, &lengths));
    assert_eq!(
        measurement.after, measurement.before,
        "bounded CFG safe kernel allocated in steady state"
    );
    measurement.result.expect("bounded CFG kernel render");
}

#[test]
fn spec_4_11_current_events_render_and_reset_have_zero_steady_state_allocations() {
    let _guard = test_lock();
    let program = compile_executable(
        "event input notes: Events<Sig, 2>;\nevent output control: Events<Sig, 3>;\nlet copied = each_events(notes, (occurrence) => emit(control, occurrence.payload));\nlet extra = emit(control, 1.0);\nlet out: Sig = fold_events(control, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.375ms;",
        RenderConfig {
            sample_rate: 8_000,
            block_size: 2,
            ..RenderConfig::default()
        },
    )
    .expect("render config")
    .result
    .expect("current event allocation program must compile");
    let config = EventConfig {
        trace_capacity: Some(6),
        ..EventConfig::default()
    };
    let mut engine = program
        .create_engine_with_event_config(
            EngineConfig {
                sample_rate: 8_000,
                block_size: 2,
                ..EngineConfig::default()
            },
            &config,
        )
        .unwrap();
    let mut input = OfflineEventInput::with_capacity(2);
    input
        .push(QueueId::new(0), 0, vec![EventScalar::sig(0.5)])
        .unwrap();
    input
        .push(QueueId::new(0), 2, vec![EventScalar::sig(1.5)])
        .unwrap();
    let mut block = [0.0; 2];
    engine
        .render_with_events_into(&mut input, &mut block[..1])
        .unwrap();
    engine.reset();
    input.reset();
    let measurement = measure(|| {
        for count in [2, 1, 0] {
            engine.render_with_events_into(&mut input, &mut block[..count])?;
        }
        Ok(())
    });
    assert_zero_allocations("current events VM render", measurement);
    let measurement = measure(|| {
        engine.reset();
        Ok(())
    });
    assert_zero_allocations("current events VM reset", measurement);

    let ir = linen::kernel::FrameKernelIr::lower(&program.as_compiled().bytecode).unwrap();
    let mut kernel = linen::kernel::FrameKernel::new_with_event_config(
        &ir,
        linen::vm::VmConfig {
            sample_rate: 8_000,
            block_size: 2,
            ..linen::vm::VmConfig::default()
        },
        &config,
    )
    .unwrap();
    input.reset();
    kernel
        .render_with_events_into(&mut input, &mut block[..1])
        .unwrap();
    kernel.reset();
    input.reset();
    let measurement = measure(|| {
        for count in [2, 1, 0] {
            kernel
                .render_with_events_into(&mut input, &mut block[..count])
                .map_err(|error| kernel.map_runtime_error(error))?;
        }
        Ok(())
    });
    assert_zero_allocations("current events safe render", measurement);
    let measurement = measure(|| {
        kernel.reset();
        Ok(())
    });
    assert_zero_allocations("current events safe reset", measurement);
}

#[test]
fn spec_4_11_scheduler_render_and_reset_have_zero_steady_state_allocations() {
    let _guard = test_lock();
    let program = compile_executable(
        "let pending = scheduler<Sig, 3>();\nlet other = scheduler<Sig, 1>();\nlet scheduled = schedule(pending, u64(2), 1.5);\nlet moved = schedule(pending, u64(4), 2.0);\nlet rescheduled = reschedule(pending, moved.id, u64(4));\nlet cancelled = cancel(pending, moved.id);\nlet found: Sig = match find(pending, scheduled.id) {\n  | None => 0.0,\n  | Some(occurrence) => occurrence.payload,\n};\nlet extra = schedule(other, u64(4), 1.0);\nlet removed = clear(other);\nlet current: Sig = fold_events(events(pending), 0.0, (state, occurrence) => state + occurrence.payload);\nlet out = current + found + narrow_u64(removed) + select32(cancelled, 0.0, 1.0);\nrender 0.375ms;",
        RenderConfig {
            sample_rate: 8_000,
            block_size: 2,
            ..RenderConfig::default()
        },
    )
    .expect("render config")
    .result
    .expect("scheduler allocation program must compile");
    let config = EventConfig {
        trace_capacity: Some(16),
        ..EventConfig::default()
    };
    let mut engine = program
        .create_engine_with_event_config(
            EngineConfig {
                sample_rate: 8_000,
                block_size: 2,
                ..EngineConfig::default()
            },
            &config,
        )
        .unwrap();
    let mut input = OfflineEventInput::default();
    let mut block = [0.0; 2];
    for count in [2, 1, 0] {
        engine
            .render_with_events_into(&mut input, &mut block[..count])
            .unwrap();
    }
    engine.reset();
    let measurement = measure(|| {
        for count in [2, 1, 0] {
            engine.render_with_events_into(&mut input, &mut block[..count])?;
        }
        Ok(())
    });
    assert_zero_allocations("scheduler VM render", measurement);
    let measurement = measure(|| {
        engine.reset();
        Ok(())
    });
    assert_zero_allocations("scheduler VM reset", measurement);

    let ir = linen::kernel::FrameKernelIr::lower(&program.as_compiled().bytecode).unwrap();
    let mut kernel = linen::kernel::FrameKernel::new_with_event_config(
        &ir,
        linen::vm::VmConfig {
            sample_rate: 8_000,
            block_size: 2,
            ..linen::vm::VmConfig::default()
        },
        &config,
    )
    .unwrap();
    for count in [2, 1, 0] {
        kernel
            .render_with_events_into(&mut input, &mut block[..count])
            .unwrap();
    }
    kernel.reset();
    let measurement = measure(|| {
        for count in [2, 1, 0] {
            kernel
                .render_with_events_into(&mut input, &mut block[..count])
                .map_err(|error| kernel.map_runtime_error(error))?;
        }
        Ok(())
    });
    assert_zero_allocations("scheduler safe render", measurement);
    let measurement = measure(|| {
        kernel.reset();
        Ok(())
    });
    assert_zero_allocations("scheduler safe reset", measurement);
}

#[test]
fn spec_4_11_stdlib_algorithms_render_and_reset_have_zero_steady_state_allocations() {
    let _guard = test_lock();
    let program = compile_executable(
        "use \"stdlib/events.ln\" as events;\nuse \"stdlib/notes.ln\" as notes;\nuse \"stdlib/automation.ln\" as automation;\nlet note_pending = scheduler<notes.NoteEvent, 1>();\nlet note = notes.NoteOn { note_id: notes.NoteId { value: u64(1) }, frequency_hz: 440.0, velocity: 0.8 };\nlet note_events = events.repeat(note_pending, u64(0), u64(2), note);\nlet state = notes.latch_mono(note_events, notes.mono_idle(notes.A4));\nlet cutoff = automation.ParameterId { value: u64(1) };\nlet parameter_pending = scheduler<automation.ParameterEvent, 1>();\nlet ramp = automation.LinearTo { parameter: cutoff, target: 3000.0, duration: u64(2) };\nlet parameter_events = events.repeat(parameter_pending, u64(0), u64(2), ramp);\nlet initial: Seq<automation.ParameterState, 1> = [automation.parameter(cutoff, 1000.0)];\nlet bank = automation.parameter_bank(initial);\nlet updated = automation.apply(bank, initial, parameter_events);\nlet out = select32(state.trigger, 1.0, 0.0) + narrow(automation.value(bank, initial, cutoff));\nrender 0.375ms;",
        RenderConfig {
            sample_rate: 8_000,
            block_size: 2,
            ..RenderConfig::default()
        },
    )
    .expect("render config")
    .result
    .expect("stdlib allocation program must compile");
    let config = EventConfig {
        trace_capacity: Some(16),
        ..EventConfig::default()
    };
    let mut engine = program
        .create_engine_with_event_config(
            EngineConfig {
                sample_rate: 8_000,
                block_size: 2,
                ..EngineConfig::default()
            },
            &config,
        )
        .unwrap();
    let mut input = OfflineEventInput::default();
    let mut block = [0.0; 2];
    for count in [2, 1, 0] {
        engine
            .render_with_events_into(&mut input, &mut block[..count])
            .unwrap();
    }
    engine.reset();
    let measurement = measure(|| {
        for count in [2, 1, 0] {
            engine.render_with_events_into(&mut input, &mut block[..count])?;
        }
        Ok(())
    });
    assert_zero_allocations("stdlib algorithms VM render", measurement);
    let measurement = measure(|| {
        engine.reset();
        Ok(())
    });
    assert_zero_allocations("stdlib algorithms VM reset", measurement);

    let ir = linen::kernel::FrameKernelIr::lower(&program.as_compiled().bytecode).unwrap();
    let mut kernel = linen::kernel::FrameKernel::new_with_event_config(
        &ir,
        linen::vm::VmConfig {
            sample_rate: 8_000,
            block_size: 2,
            ..linen::vm::VmConfig::default()
        },
        &config,
    )
    .unwrap();
    for count in [2, 1, 0] {
        kernel
            .render_with_events_into(&mut input, &mut block[..count])
            .unwrap();
    }
    kernel.reset();
    let measurement = measure(|| {
        for count in [2, 1, 0] {
            kernel
                .render_with_events_into(&mut input, &mut block[..count])
                .map_err(|error| kernel.map_runtime_error(error))?;
        }
        Ok(())
    });
    assert_zero_allocations("stdlib algorithms safe render", measurement);
    let measurement = measure(|| {
        kernel.reset();
        Ok(())
    });
    assert_zero_allocations("stdlib algorithms safe reset", measurement);
}

#[test]
fn spec_4_11_pattern_automation_render_and_reset_have_zero_steady_state_allocations() {
    let _guard = test_lock();
    let program = compile_executable(
        include_str!("../fixtures/valid/stage-08c7-pattern-automation.ln"),
        RenderConfig {
            sample_rate: 48_000,
            block_size: 2,
            ..RenderConfig::default()
        },
    )
    .expect("render config")
    .result
    .expect("pattern automation allocation program must compile");
    let config = EventConfig {
        trace_capacity: Some(128),
        ..EventConfig::default()
    };
    let mut engine = program
        .create_engine_with_event_config(
            EngineConfig {
                sample_rate: 48_000,
                block_size: 2,
                ..EngineConfig::default()
            },
            &config,
        )
        .unwrap();
    let mut input = OfflineEventInput::default();
    let mut block = [0.0; 2];
    for count in [2, 1, 0] {
        engine
            .render_with_events_into(&mut input, &mut block[..count])
            .unwrap();
    }
    engine.reset();
    let measurement = measure(|| {
        for count in [2, 1, 0] {
            engine.render_with_events_into(&mut input, &mut block[..count])?;
        }
        Ok(())
    });
    assert_zero_allocations("pattern automation VM render", measurement);
    let measurement = measure(|| {
        engine.reset();
        Ok(())
    });
    assert_zero_allocations("pattern automation VM reset", measurement);

    let ir = linen::kernel::FrameKernelIr::lower(&program.as_compiled().bytecode).unwrap();
    let mut kernel = linen::kernel::FrameKernel::new_with_event_config(
        &ir,
        linen::vm::VmConfig {
            sample_rate: 48_000,
            block_size: 2,
            ..linen::vm::VmConfig::default()
        },
        &config,
    )
    .unwrap();
    for count in [2, 1, 0] {
        kernel
            .render_with_events_into(&mut input, &mut block[..count])
            .unwrap();
    }
    kernel.reset();
    let measurement = measure(|| {
        for count in [2, 1, 0] {
            kernel
                .render_with_events_into(&mut input, &mut block[..count])
                .map_err(|error| kernel.map_runtime_error(error))?;
        }
        Ok(())
    });
    assert_zero_allocations("pattern automation safe render", measurement);
    let measurement = measure(|| {
        kernel.reset();
        Ok(())
    });
    assert_zero_allocations("pattern automation safe reset", measurement);
}

#[test]
fn spec_4_11_event_audio_stress_render_and_reset_have_zero_steady_state_allocations() {
    let _guard = test_lock();
    let program = compile_executable(
        include_str!("../fixtures/valid/stage-08c8-event-audio-stress.ln"),
        RenderConfig {
            sample_rate: 48_000,
            block_size: 128,
            ..RenderConfig::default()
        },
    )
    .expect("render config")
    .result
    .expect("integrated audio allocation program must compile");
    let config = EventConfig {
        trace_capacity: Some(256),
        ..EventConfig::default()
    };
    let lengths = [128, 3, 64, 1, 0];
    let mut engine = program
        .create_engine_with_event_config(
            EngineConfig {
                sample_rate: 48_000,
                block_size: 128,
                ..EngineConfig::default()
            },
            &config,
        )
        .unwrap();
    let mut input = OfflineEventInput::default();
    let mut block = [0.0; 128];
    for _ in 0..50 {
        for count in lengths {
            engine
                .render_with_events_into(&mut input, &mut block[..count])
                .unwrap();
        }
    }
    engine.reset();
    let measurement = measure(|| {
        for _ in 0..50 {
            for count in lengths {
                engine.render_with_events_into(&mut input, &mut block[..count])?;
            }
        }
        Ok(())
    });
    assert_zero_allocations("event audio stress VM render", measurement);
    let measurement = measure(|| {
        engine.reset();
        Ok(())
    });
    assert_zero_allocations("event audio stress VM reset", measurement);

    let ir = linen::kernel::FrameKernelIr::lower(&program.as_compiled().bytecode).unwrap();
    let mut kernel = linen::kernel::FrameKernel::new_with_event_config(
        &ir,
        linen::vm::VmConfig {
            sample_rate: 48_000,
            block_size: 128,
            ..linen::vm::VmConfig::default()
        },
        &config,
    )
    .unwrap();
    for _ in 0..50 {
        for count in lengths {
            kernel
                .render_with_events_into(&mut input, &mut block[..count])
                .unwrap();
        }
    }
    kernel.reset();
    let measurement = measure(|| {
        for _ in 0..50 {
            for count in lengths {
                kernel
                    .render_with_events_into(&mut input, &mut block[..count])
                    .map_err(|error| kernel.map_runtime_error(error))?;
            }
        }
        Ok(())
    });
    assert_zero_allocations("event audio stress safe render", measurement);
    let measurement = measure(|| {
        kernel.reset();
        Ok(())
    });
    assert_zero_allocations("event audio stress safe reset", measurement);
}
