use linen::kernel::{FrameKernel, FrameKernelIr};
use linen::vm::VmConfig;
use linen::{RenderConfig, compile};
use linen_frame_kernel_cranelift_spike::CompiledKernel;

#[test]
fn spec_5_20_compiled_constant_kernel_executes_and_resets() {
    let program = compile("let out = 0.25; render 1ms;", RenderConfig::default())
        .unwrap()
        .result
        .unwrap();
    let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
    let mut safe = FrameKernel::new(&ir, VmConfig::default()).unwrap();
    let mut compiled = CompiledKernel::new(&ir, VmConfig::default()).unwrap();
    assert!(compiled.code_size() > 0);
    let mut expected = [0.0; 48];
    let mut actual = [0.0; 48];
    safe.render_into(&mut expected).unwrap();
    compiled.render_into(&mut actual).unwrap();
    assert_eq!(actual, expected);
    assert_eq!(actual, [0.25; 48]);
    compiled.reset();
    let mut repeated = [0.0; 48];
    compiled.render_into(&mut repeated).unwrap();
    assert_eq!(repeated, actual);
}
