#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

use linen::kernel::FrameKernelIr;
use linen::module::ModuleSourceSet;
use linen::vm::VmConfig;
use linen::{RenderConfig, compile, compile_modules};
use linen_frame_kernel_cranelift_spike::CompiledKernel;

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
    let mut sources = ModuleSourceSet::new(
        "main.ln",
        "use \"stdlib/filters.ln\" as filters; let out = filters.biquad_lowpass(0.5, 480, 0.707); render 1ms;",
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
