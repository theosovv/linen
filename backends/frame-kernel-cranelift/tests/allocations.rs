#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use linen::kernel::FrameKernelIr;
use linen::module::ModuleSourceSet;
use linen::vm::VmConfig;
use linen::{
    EngineConfig, EventConfig, EventScalar, OfflineEventInput, QueueId, RealtimeCallback,
    RenderConfig, compile, compile_executable_modules, compile_modules,
};
use linen_frame_kernel_cranelift::{
    CompiledKernel, ExecutionBackend, create_engine, create_engine_with_backend_and_event_config,
    create_owned_engine,
};

static TEST_LOCK: Mutex<()> = Mutex::new(());

fn test_lock() -> MutexGuard<'static, ()> {
    TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

struct CountingAllocator;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static MEASURING: Cell<bool> = const { Cell::new(false) };
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record();
        unsafe { std::alloc::System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record();
        unsafe { std::alloc::System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        record();
        unsafe { std::alloc::System.realloc(pointer, layout, size) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { std::alloc::System.dealloc(pointer, layout) }
    }
}

fn record() {
    if MEASURING.with(Cell::get) {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
    }
}

struct Guard;

impl Guard {
    fn new() -> Self {
        MEASURING.with(|measuring| measuring.set(true));
        Self
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        MEASURING.with(|measuring| measuring.set(false));
    }
}

fn measure(operation: impl FnOnce()) -> usize {
    let before = ALLOCATIONS.load(Ordering::Relaxed);
    let guard = Guard::new();
    operation();
    drop(guard);
    ALLOCATIONS.load(Ordering::Relaxed) - before
}

fn exercise(kernel: &mut CompiledKernel, output: &mut [f32]) {
    for length in [1, 7, 2, 128, 3, 0] {
        kernel.render_into(&mut output[..length]).unwrap();
    }
    kernel.reset();
}

#[test]
fn spec_10_1_compiled_render_error_and_reset_have_zero_steady_state_allocations() {
    let _guard = test_lock();
    let mut sources = ModuleSourceSet::new(
        "main.ln",
        "use \"stdlib/filters.ln\" as filters; let out = filters.biquad_lowpass(0.5, 480, 0.707); render 1ms;",
    )
    .unwrap();
    sources
        .add_module(
            "stdlib/constants.ln",
            include_str!("../../../stdlib/constants.ln"),
        )
        .unwrap();
    sources
        .add_module(
            "stdlib/filters.ln",
            include_str!("../../../stdlib/filters.ln"),
        )
        .unwrap();
    let program = compile_modules(&sources, Default::default(), RenderConfig::default())
        .unwrap()
        .result
        .unwrap();
    let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
    let mut kernel = CompiledKernel::new(&ir, VmConfig::default()).unwrap();
    let mut output = [0.0; 128];
    exercise(&mut kernel, &mut output);
    assert_eq!(measure(|| exercise(&mut kernel, &mut output)), 0);

    let failing = compile(
        "let value = narrow(0) / narrow(0); let out = ensure_finite32(value); render 1ms;",
        RenderConfig::default(),
    )
    .unwrap()
    .result
    .unwrap();
    let ir = FrameKernelIr::lower(&failing.bytecode).unwrap();
    let mut kernel = CompiledKernel::new(&ir, VmConfig::default()).unwrap();
    let mut sample = [0.0];
    kernel.render_into(&mut sample).unwrap_err();
    kernel.reset();
    assert_eq!(
        measure(|| {
            kernel.render_into(&mut sample).unwrap_err();
            kernel.render_into(&mut []).unwrap_err();
            kernel.reset();
        }),
        0
    );
}

#[test]
fn spec_10_1_adapter_engine_and_callback_have_zero_steady_state_allocations() {
    let _guard = test_lock();
    let mut sources = ModuleSourceSet::new(
        "main.ln",
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(480) * 0.1; render 1ms;",
    )
    .unwrap();
    sources
        .add_module(
            "stdlib/constants.ln",
            include_str!("../../../stdlib/constants.ln"),
        )
        .unwrap();
    sources
        .add_module(
            "stdlib/oscillators.ln",
            include_str!("../../../stdlib/oscillators.ln"),
        )
        .unwrap();
    let program = Arc::new(
        compile_executable_modules(&sources, Default::default(), RenderConfig::default())
            .unwrap()
            .result
            .unwrap(),
    );
    let mut engine = create_engine(&program, Default::default()).unwrap();
    let mut output = [0.0; 128];
    for length in [1, 7, 2, 128, 3, 0] {
        engine.render_into(&mut output[..length]).unwrap();
    }
    engine.reset();
    assert_eq!(
        measure(|| {
            for length in [1, 7, 2, 128, 3, 0] {
                engine.render_into(&mut output[..length]).unwrap();
            }
            engine.reset();
        }),
        0
    );

    let owned = create_owned_engine(&program, Default::default()).unwrap();
    let (mut callback, _monitor) = RealtimeCallback::from_engine(owned).unwrap();
    callback.render_output(&mut output);
    callback.reset();
    assert_eq!(
        measure(|| {
            callback.render_output(&mut output);
            callback.reset();
        }),
        0
    );
}

#[test]
fn spec_10_1_stage8a_compiled_adsr_render_and_reset_have_zero_allocations() {
    let _guard = test_lock();
    let mut sources = ModuleSourceSet::new(
        "main.ln",
        include_str!("../../../fixtures/valid/stage-08a/one-note.ln"),
    )
    .unwrap();
    sources
        .add_module(
            "stdlib/constants.ln",
            include_str!("../../../stdlib/constants.ln"),
        )
        .unwrap();
    sources
        .add_module(
            "stdlib/envelopes.ln",
            include_str!("../../../stdlib/envelopes.ln"),
        )
        .unwrap();
    sources
        .add_module(
            "stdlib/oscillators.ln",
            include_str!("../../../stdlib/oscillators.ln"),
        )
        .unwrap();
    let config = RenderConfig {
        sample_rate: 8192,
        block_size: 128,
        ..RenderConfig::default()
    };
    let program = compile_modules(&sources, Default::default(), config)
        .unwrap()
        .result
        .expect("the compiled ADSR allocation fixture must compile");
    let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
    let vm_config = VmConfig {
        sample_rate: 8192,
        block_size: 128,
        ..VmConfig::default()
    };
    let mut kernel = CompiledKernel::new(&ir, vm_config).unwrap();
    let mut output = [0.0; 128];
    let exercise = |kernel: &mut CompiledKernel, output: &mut [f32]| {
        for _ in 0..64 {
            kernel.render_into(output).unwrap();
        }
        kernel.reset();
    };

    exercise(&mut kernel, &mut output);
    assert_eq!(measure(|| exercise(&mut kernel, &mut output)), 0);
}

#[test]
fn spec_10_1_compiled_ensure_success_error_and_reset_have_zero_allocations() {
    let _guard = test_lock();
    let successful = compile(
        "let validation = ensure(true); let out = select32(validation, 0.25, 0.5); render 1ms;",
        RenderConfig::default(),
    )
    .unwrap()
    .result
    .expect("successful compiled Ensure must compile");
    let ir = FrameKernelIr::lower(&successful.bytecode).unwrap();
    let mut kernel = CompiledKernel::new(&ir, VmConfig::default()).unwrap();
    let mut output = [0.0; 128];
    exercise(&mut kernel, &mut output);
    assert_eq!(measure(|| exercise(&mut kernel, &mut output)), 0);

    let failing = compile(
        "let validation = ensure(false); let out = 0; render 1ms;",
        RenderConfig::default(),
    )
    .unwrap()
    .result
    .expect("failing compiled Ensure must compile");
    let ir = FrameKernelIr::lower(&failing.bytecode).unwrap();
    let mut kernel = CompiledKernel::new(&ir, VmConfig::default()).unwrap();
    let mut sample = [0.0];
    kernel.render_into(&mut sample).unwrap_err();
    kernel.reset();
    assert_eq!(
        measure(|| {
            kernel.render_into(&mut sample).unwrap_err();
            kernel.render_into(&mut []).unwrap_err();
            kernel.reset();
        }),
        0
    );
}

#[test]
fn spec_10_1_stage8b_compiled_pm_render_and_reset_have_zero_allocations() {
    let _guard = test_lock();
    let mut sources = ModuleSourceSet::new(
        "main.ln",
        include_str!("../../../fixtures/valid/stage-08b/stationary-pair.ln"),
    )
    .unwrap();
    sources
        .add_module(
            "stdlib/constants.ln",
            include_str!("../../../stdlib/constants.ln"),
        )
        .unwrap();
    sources
        .add_module(
            "stdlib/oscillators.ln",
            include_str!("../../../stdlib/oscillators.ln"),
        )
        .unwrap();
    let config = RenderConfig {
        sample_rate: 8192,
        block_size: 128,
        ..RenderConfig::default()
    };
    let program = compile_modules(&sources, Default::default(), config)
        .unwrap()
        .result
        .expect("the compiled PM allocation fixture must compile");
    let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
    let vm_config = VmConfig {
        sample_rate: 8192,
        block_size: 128,
        ..VmConfig::default()
    };
    let mut kernel = CompiledKernel::new(&ir, vm_config).unwrap();
    let mut output = [0.0; 128];
    let exercise = |kernel: &mut CompiledKernel, output: &mut [f32]| {
        for _ in 0..64 {
            kernel.render_into(output).unwrap();
        }
        kernel.reset();
    };

    exercise(&mut kernel, &mut output);
    assert_eq!(measure(|| exercise(&mut kernel, &mut output)), 0);
}

#[test]
fn spec_4_11_compiled_current_events_have_zero_steady_state_allocations() {
    let _guard = test_lock();
    let sources = ModuleSourceSet::new(
        "main.ln",
        "event input notes: Events<Sig, 2>;\nevent output control: Events<Sig, 3>;\nlet copied = each_events(notes, (occurrence) => emit(control, occurrence.payload));\nlet extra = emit(control, 1.0);\nlet out: Sig = fold_events(control, 0.0, (state, occurrence) => state + occurrence.payload);\nrender 0.375ms;",
    )
    .unwrap();
    let program = compile_executable_modules(
        &sources,
        Default::default(),
        RenderConfig {
            sample_rate: 8_000,
            block_size: 2,
            ..RenderConfig::default()
        },
    )
    .unwrap()
    .result
    .unwrap();
    let ir = FrameKernelIr::lower(&program.as_compiled().bytecode).unwrap();
    let mut kernel = CompiledKernel::new_with_event_config(
        &ir,
        VmConfig {
            sample_rate: 8_000,
            block_size: 2,
            ..VmConfig::default()
        },
        &EventConfig {
            trace_capacity: Some(6),
            ..EventConfig::default()
        },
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
    kernel
        .render_with_events_into(&mut input, &mut block[..1])
        .unwrap();
    kernel.reset();
    input.reset();
    assert_eq!(
        measure(|| {
            for count in [2, 1, 0] {
                kernel
                    .render_with_events_into(&mut input, &mut block[..count])
                    .unwrap();
            }
        }),
        0
    );
    assert_eq!(measure(|| kernel.reset()), 0);
}

#[test]
fn spec_4_11_compiled_scheduler_has_zero_steady_state_allocations() {
    let _guard = test_lock();
    let sources = ModuleSourceSet::new(
        "main.ln",
        "let pending = scheduler<Sig, 3>();\nlet other = scheduler<Sig, 1>();\nlet scheduled = schedule(pending, u64(2), 1.5);\nlet moved = schedule(pending, u64(4), 2.0);\nlet rescheduled = reschedule(pending, moved.id, u64(4));\nlet cancelled = cancel(pending, moved.id);\nlet found: Sig = match find(pending, scheduled.id) {\n  | None => 0.0,\n  | Some(occurrence) => occurrence.payload,\n};\nlet extra = schedule(other, u64(4), 1.0);\nlet removed = clear(other);\nlet current: Sig = fold_events(events(pending), 0.0, (state, occurrence) => state + occurrence.payload);\nlet out = current + found + narrow_u64(removed) + select32(cancelled, 0.0, 1.0);\nrender 0.375ms;",
    )
    .unwrap();
    let program = compile_executable_modules(
        &sources,
        Default::default(),
        RenderConfig {
            sample_rate: 8_000,
            block_size: 2,
            ..RenderConfig::default()
        },
    )
    .unwrap()
    .result
    .unwrap();
    let ir = FrameKernelIr::lower(&program.as_compiled().bytecode).unwrap();
    let mut kernel = CompiledKernel::new_with_event_config(
        &ir,
        VmConfig {
            sample_rate: 8_000,
            block_size: 2,
            ..VmConfig::default()
        },
        &EventConfig {
            trace_capacity: Some(16),
            ..EventConfig::default()
        },
    )
    .unwrap();
    let mut input = OfflineEventInput::default();
    let mut block = [0.0; 2];
    for count in [2, 1, 0] {
        kernel
            .render_with_events_into(&mut input, &mut block[..count])
            .unwrap();
    }
    kernel.reset();
    assert_eq!(
        measure(|| {
            for count in [2, 1, 0] {
                kernel
                    .render_with_events_into(&mut input, &mut block[..count])
                    .unwrap();
            }
        }),
        0
    );
    assert_eq!(measure(|| kernel.reset()), 0);
}

#[test]
fn spec_4_11_compiled_pattern_automation_has_zero_steady_state_allocations() {
    let _guard = test_lock();
    let mut sources = ModuleSourceSet::new(
        "main.ln",
        include_str!("../../../fixtures/valid/stage-08c7-pattern-automation.ln"),
    )
    .unwrap();
    for (path, source) in [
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
        (
            "stdlib/events.ln",
            include_str!("../../../stdlib/events.ln"),
        ),
        ("stdlib/notes.ln", include_str!("../../../stdlib/notes.ln")),
        (
            "stdlib/automation.ln",
            include_str!("../../../stdlib/automation.ln"),
        ),
        (
            "stdlib/sequencers.ln",
            include_str!("../../../stdlib/sequencers.ln"),
        ),
    ] {
        sources.add_module(path, source).unwrap();
    }
    let program = compile_executable_modules(
        &sources,
        Default::default(),
        RenderConfig {
            sample_rate: 48_000,
            block_size: 2,
            ..RenderConfig::default()
        },
    )
    .unwrap()
    .result
    .unwrap();
    let ir = FrameKernelIr::lower(&program.as_compiled().bytecode).unwrap();
    let mut kernel = CompiledKernel::new_with_event_config(
        &ir,
        VmConfig {
            sample_rate: 48_000,
            block_size: 2,
            ..VmConfig::default()
        },
        &EventConfig {
            trace_capacity: Some(128),
            ..EventConfig::default()
        },
    )
    .unwrap();
    let mut input = OfflineEventInput::default();
    let mut block = [0.0; 2];
    for count in [2, 1, 0] {
        kernel
            .render_with_events_into(&mut input, &mut block[..count])
            .unwrap();
    }
    kernel.reset();
    assert_eq!(
        measure(|| {
            for count in [2, 1, 0] {
                kernel
                    .render_with_events_into(&mut input, &mut block[..count])
                    .unwrap();
            }
        }),
        0
    );
    assert_eq!(measure(|| kernel.reset()), 0);
}

#[test]
fn spec_4_11_compiled_event_audio_stress_has_zero_steady_state_allocations() {
    let _guard = test_lock();
    let mut sources = ModuleSourceSet::new(
        "main.ln",
        include_str!("../../../fixtures/valid/stage-08c8-event-audio-stress.ln"),
    )
    .unwrap();
    for (path, source) in [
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
        (
            "stdlib/events.ln",
            include_str!("../../../stdlib/events.ln"),
        ),
        ("stdlib/notes.ln", include_str!("../../../stdlib/notes.ln")),
        (
            "stdlib/automation.ln",
            include_str!("../../../stdlib/automation.ln"),
        ),
        (
            "stdlib/sequencers.ln",
            include_str!("../../../stdlib/sequencers.ln"),
        ),
        (
            "stdlib/filters.ln",
            include_str!("../../../stdlib/filters.ln"),
        ),
    ] {
        sources.add_module(path, source).unwrap();
    }
    let program = compile_executable_modules(
        &sources,
        Default::default(),
        RenderConfig {
            sample_rate: 48_000,
            block_size: 128,
            ..RenderConfig::default()
        },
    )
    .unwrap()
    .result
    .unwrap();
    let config = EventConfig {
        trace_capacity: Some(256),
        ..EventConfig::default()
    };
    let lengths = [128, 3, 64, 1, 0];
    let mut input = OfflineEventInput::default();
    let mut block = [0.0; 128];
    let ir = FrameKernelIr::lower(&program.as_compiled().bytecode).unwrap();
    let mut kernel = CompiledKernel::new_with_event_config(
        &ir,
        VmConfig {
            sample_rate: 48_000,
            block_size: 128,
            ..VmConfig::default()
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
    assert_eq!(
        measure(|| {
            for _ in 0..50 {
                for count in lengths {
                    kernel
                        .render_with_events_into(&mut input, &mut block[..count])
                        .unwrap();
                }
            }
        }),
        0
    );
    assert_eq!(measure(|| kernel.reset()), 0);

    let mut engine = create_engine_with_backend_and_event_config(
        &program,
        EngineConfig {
            sample_rate: 48_000,
            block_size: 128,
            ..EngineConfig::default()
        },
        ExecutionBackend::Cranelift,
        &config,
    )
    .unwrap();
    for _ in 0..50 {
        for count in lengths {
            engine
                .render_with_events_into(&mut input, &mut block[..count])
                .unwrap();
        }
    }
    engine.reset();
    assert_eq!(
        measure(|| {
            for _ in 0..50 {
                for count in lengths {
                    engine
                        .render_with_events_into(&mut input, &mut block[..count])
                        .unwrap();
                }
            }
        }),
        0
    );
    assert_eq!(measure(|| engine.reset()), 0);
}
