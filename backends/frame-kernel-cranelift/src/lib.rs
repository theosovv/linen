#![deny(unsafe_op_in_unsafe_fn)]

mod compiler;
mod engine;
mod helpers;

pub use engine::{
    CreateError, ExecutionBackend, create_cranelift_engine_from_compiled,
    create_cranelift_engine_from_compiled_with_event_config, create_engine,
    create_engine_with_backend, create_engine_with_backend_and_event_config,
    create_engine_with_event_config, create_owned_engine, create_owned_engine_with_backend,
    create_owned_engine_with_backend_and_event_config, create_owned_engine_with_event_config,
    target,
};

use std::{error::Error, ffi::c_void, fmt};

use cranelift_codegen::ir::{AbiParam, types};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{Linkage, Module, ModuleError, default_libcall_names};
use linen::event::{EventConfig, EventState, OfflineEventInput};
use linen::kernel::{
    FrameKernel, FrameKernelIr, KernelCreateError, KernelRuntimeError, KernelState,
    KernelVerifyError, verify,
};
use linen::vm::{VmConfig, VmRuntimeError};

use helpers::FrameContext;

type FrameFunction = unsafe extern "C" fn(*mut c_void, u64, u64, u64) -> u32;

pub const TARGET: &str = "x86_64-unknown-linux-gnu";

#[derive(Debug)]
pub enum CompiledError {
    UnsupportedTarget,
    InvalidKernel(KernelVerifyError),
    Module(Box<ModuleError>),
    Create(KernelCreateError),
}

impl fmt::Display for CompiledError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedTarget => {
                write!(formatter, "Cranelift backend supports only {TARGET}")
            }
            Self::InvalidKernel(error) => error.fmt(formatter),
            Self::Module(error) => write!(formatter, "Cranelift compilation failed: {error}"),
            Self::Create(error) => error.fmt(formatter),
        }
    }
}

impl Error for CompiledError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidKernel(error) => Some(error),
            Self::Module(error) => Some(error.as_ref()),
            Self::Create(error) => Some(error),
            Self::UnsupportedTarget => None,
        }
    }
}

impl From<KernelVerifyError> for CompiledError {
    fn from(error: KernelVerifyError) -> Self {
        Self::InvalidKernel(error)
    }
}

impl From<ModuleError> for CompiledError {
    fn from(error: ModuleError) -> Self {
        Self::Module(Box::new(error))
    }
}

impl From<Box<ModuleError>> for CompiledError {
    fn from(error: Box<ModuleError>) -> Self {
        Self::Module(error)
    }
}

impl From<KernelCreateError> for CompiledError {
    fn from(error: KernelCreateError) -> Self {
        Self::Create(error)
    }
}

struct ModuleSlot {
    module: Option<JITModule>,
}

impl ModuleSlot {
    fn new(module: JITModule) -> Self {
        Self {
            module: Some(module),
        }
    }

    fn module_mut(&mut self) -> &mut JITModule {
        self.module.as_mut().expect("JIT module must be owned")
    }
}

impl Drop for ModuleSlot {
    fn drop(&mut self) {
        if let Some(module) = self.module.take() {
            unsafe { module.free_memory() };
        }
    }
}

pub struct CompiledProgram {
    _module: ModuleSlot,
    code: FrameFunction,
    ir: Option<FrameKernelIr>,
    code_size: usize,
}

impl fmt::Debug for CompiledProgram {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CompiledProgram")
            .field("target", &TARGET)
            .field("code_size", &self.code_size)
            .finish_non_exhaustive()
    }
}

impl CompiledProgram {
    pub fn compile(ir: &FrameKernelIr) -> Result<Self, CompiledError> {
        verify(ir)?;
        if !cfg!(all(target_arch = "x86_64", target_os = "linux")) {
            return Err(CompiledError::UnsupportedTarget);
        }
        let mut builder =
            JITBuilder::with_flags(&[("opt_level", "speed")], default_libcall_names())?;
        helpers::register_symbols(&mut builder);
        let mut module = ModuleSlot::new(JITModule::new(builder));
        let mut signature = module.module_mut().make_signature();
        let pointer = module.module_mut().target_config().pointer_type();
        signature.params.push(AbiParam::new(pointer));
        signature.params.push(AbiParam::new(types::I64));
        signature.params.push(AbiParam::new(types::I64));
        signature.params.push(AbiParam::new(types::I64));
        signature.returns.push(AbiParam::new(types::I32));
        let function = module.module_mut().declare_function(
            "linen_frame_kernel",
            Linkage::Local,
            &signature,
        )?;
        let mut context = module.module_mut().make_context();
        let code_size =
            compiler::compile_function(module.module_mut(), ir, &mut context, function)?;
        module.module_mut().clear_context(&mut context);
        module.module_mut().finalize_definitions()?;
        let pointer = module.module_mut().get_finalized_function(function);
        let code = unsafe { std::mem::transmute::<*const u8, FrameFunction>(pointer) };
        Ok(Self {
            _module: module,
            code,
            ir: Some(ir.clone()),
            code_size,
        })
    }

    pub const fn code_size(&self) -> usize {
        self.code_size
    }

    pub fn ir(&self) -> &FrameKernelIr {
        self.ir.as_ref().expect("compiled program retains its IR")
    }

    pub fn create(self, config: VmConfig) -> Result<CompiledKernel, CompiledError> {
        self.create_with_event_config(config, &EventConfig::default())
    }

    pub fn create_with_event_config(
        mut self,
        config: VmConfig,
        event_config: &EventConfig,
    ) -> Result<CompiledKernel, CompiledError> {
        let ir = self
            .ir
            .take()
            .expect("compiled program can be created once");
        let kernel = FrameKernel::from_ir_with_event_config(ir, config, event_config)?;
        Ok(CompiledKernel {
            kernel,
            program: self,
        })
    }
}

pub struct CompiledKernel {
    kernel: FrameKernel,
    program: CompiledProgram,
}

impl fmt::Debug for CompiledKernel {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CompiledKernel")
            .field("target", &TARGET)
            .field("code_size", &self.program.code_size)
            .field("sample_index", &self.sample_index())
            .finish_non_exhaustive()
    }
}

impl CompiledKernel {
    pub fn new(ir: &FrameKernelIr, config: VmConfig) -> Result<Self, CompiledError> {
        Self::new_with_event_config(ir, config, &EventConfig::default())
    }

    pub fn new_with_event_config(
        ir: &FrameKernelIr,
        config: VmConfig,
        event_config: &EventConfig,
    ) -> Result<Self, CompiledError> {
        CompiledProgram::compile(ir)?.create_with_event_config(config, event_config)
    }

    pub fn ir(&self) -> &FrameKernelIr {
        self.kernel.ir()
    }

    pub const fn state(&self) -> &KernelState {
        self.kernel.state()
    }

    pub const fn event_state(&self) -> &EventState {
        self.kernel.event_state()
    }

    pub fn event_state_mut(&mut self) -> &mut EventState {
        self.kernel.event_state_mut()
    }

    pub const fn code_size(&self) -> usize {
        self.program.code_size()
    }

    pub const fn sample_index(&self) -> u64 {
        self.kernel.sample_index()
    }

    pub fn reset(&mut self) {
        self.kernel.reset();
    }

    pub fn render_into(&mut self, output: &mut [f32]) -> Result<(), KernelRuntimeError> {
        self.render_internal(None, output)
    }

    pub fn render_with_events_into(
        &mut self,
        input: &mut OfflineEventInput,
        output: &mut [f32],
    ) -> Result<(), KernelRuntimeError> {
        self.render_internal(Some(input), output)
    }

    fn render_internal(
        &mut self,
        input: Option<&mut OfflineEventInput>,
        output: &mut [f32],
    ) -> Result<(), KernelRuntimeError> {
        let code = self.program.code;
        let sample_rate = u64::from(self.kernel.config().sample_rate);
        let execute = |state: &mut KernelState, frame: usize, sample_index: u64| {
            let mut context = FrameContext::new(state);
            let status = unsafe {
                code(
                    &mut context as *mut FrameContext as *mut c_void,
                    frame as u64,
                    sample_index,
                    sample_rate,
                )
            };
            if status == 0 {
                Ok(())
            } else {
                let error = context.error(sample_index);
                Err(error)
            }
        };
        match input {
            Some(input) => self.kernel.render_with_events(input, output, execute),
            None => self.kernel.render_with(output, execute),
        }
    }

    pub fn map_runtime_error(&self, error: KernelRuntimeError) -> VmRuntimeError {
        self.kernel.map_runtime_error(error)
    }
}
