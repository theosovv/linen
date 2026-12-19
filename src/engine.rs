use std::{error::Error, fmt, sync::Arc};

use crate::{
    Diagnostic,
    bytecode::Bytecode,
    ir::{self, Graph},
    sema::TypedProgram,
    vm::{SharedBytecode, Vm, VmConfig, VmConfigError, VmCreateError, VmRuntimeError},
};

pub trait EngineExecutor: fmt::Debug + Send {
    fn sample_index(&self) -> u64;
    fn reset(&mut self);
    fn render_into(&mut self, output: &mut [f32]) -> Result<(), VmRuntimeError>;
}

#[derive(Debug)]
enum Execution<'program> {
    Reference(Box<Vm<'program>>),
    Provided(Box<dyn EngineExecutor>),
}

impl Execution<'_> {
    fn sample_index(&self) -> u64 {
        match self {
            Self::Reference(vm) => vm.sample_index(),
            Self::Provided(executor) => executor.sample_index(),
        }
    }

    fn reset(&mut self) {
        match self {
            Self::Reference(vm) => vm.reset(),
            Self::Provided(executor) => executor.reset(),
        }
    }

    fn render_into(&mut self, output: &mut [f32]) -> Result<(), VmRuntimeError> {
        match self {
            Self::Reference(vm) => vm.render_into(output),
            Self::Provided(executor) => executor.render_into(output),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RenderConfig {
    pub sample_rate: u32,
    pub block_size: usize,
    pub max_output_seconds: u64,
    pub max_delay_buffer_bytes: usize,
    pub max_vm_memory_bytes: usize,
    pub max_event_memory_bytes: usize,
}

impl RenderConfig {
    pub fn validate(self) -> Result<(), RenderConfigError> {
        if !(8_000..=384_000).contains(&self.sample_rate) {
            return Err(RenderConfigError::InvalidSampleRate(self.sample_rate));
        }
        if self.block_size == 0 {
            return Err(RenderConfigError::ZeroBlockSize);
        }
        Ok(())
    }
}

impl Default for RenderConfig {
    fn default() -> Self {
        Self {
            sample_rate: 48_000,
            block_size: 128,
            max_output_seconds: 600,
            max_delay_buffer_bytes: 64 * 1024 * 1024,
            max_vm_memory_bytes: 64 * 1024 * 1024,
            max_event_memory_bytes: 64 * 1024 * 1024,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RenderConfigError {
    InvalidSampleRate(u32),
    ZeroBlockSize,
}

impl fmt::Display for RenderConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::InvalidSampleRate(rate) => write!(
                formatter,
                "invalid sample rate {rate}; expected 8000..=384000"
            ),
            Self::ZeroBlockSize => formatter.write_str("block size must be greater than zero"),
        }
    }
}

impl Error for RenderConfigError {}

#[derive(Clone, Debug, PartialEq)]
pub struct CompiledProgram {
    pub typed: TypedProgram,
    pub ir: Graph,
    pub bytecode: Bytecode,
    pub config: RenderConfig,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EngineConfig {
    pub sample_rate: u32,
    pub block_size: usize,
    pub max_delay_buffer_bytes: usize,
    pub max_vm_memory_bytes: usize,
    pub max_event_memory_bytes: usize,
}

impl EngineConfig {
    pub fn validate(self) -> Result<(), VmConfigError> {
        VmConfig::from(self).validate()
    }
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            sample_rate: 48_000,
            block_size: 128,
            max_delay_buffer_bytes: 64 * 1024 * 1024,
            max_vm_memory_bytes: 64 * 1024 * 1024,
            max_event_memory_bytes: 64 * 1024 * 1024,
        }
    }
}

impl From<RenderConfig> for EngineConfig {
    fn from(config: RenderConfig) -> Self {
        Self {
            sample_rate: config.sample_rate,
            block_size: config.block_size,
            max_delay_buffer_bytes: config.max_delay_buffer_bytes,
            max_vm_memory_bytes: config.max_vm_memory_bytes,
            max_event_memory_bytes: config.max_event_memory_bytes,
        }
    }
}

impl From<EngineConfig> for VmConfig {
    fn from(config: EngineConfig) -> Self {
        Self {
            sample_rate: config.sample_rate,
            block_size: config.block_size,
            max_delay_buffer_bytes: config.max_delay_buffer_bytes,
            max_vm_memory_bytes: config.max_vm_memory_bytes,
            max_event_memory_bytes: config.max_event_memory_bytes,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum EngineCreateError {
    InvalidConfiguration(VmConfigError),
    SampleRateMismatch { program: u32, requested: u32 },
    Diagnostic(Diagnostic),
    VmCreate(VmCreateError),
}

impl EngineCreateError {
    pub const fn as_diagnostic(&self) -> Option<&Diagnostic> {
        match self {
            Self::Diagnostic(diagnostic) => Some(diagnostic),
            _ => None,
        }
    }
}

impl fmt::Display for EngineCreateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfiguration(error) => error.fmt(formatter),
            Self::SampleRateMismatch { program, requested } => write!(
                formatter,
                "Engine sample rate {requested} does not match executable sample rate {program}"
            ),
            Self::Diagnostic(diagnostic) => diagnostic.fmt(formatter),
            Self::VmCreate(error) => error.fmt(formatter),
        }
    }
}

impl Error for EngineCreateError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidConfiguration(error) => Some(error),
            Self::Diagnostic(diagnostic) => Some(diagnostic),
            Self::VmCreate(error) => Some(error),
            Self::SampleRateMismatch { .. } => None,
        }
    }
}

impl From<VmConfigError> for EngineCreateError {
    fn from(error: VmConfigError) -> Self {
        Self::InvalidConfiguration(error)
    }
}

impl From<Diagnostic> for EngineCreateError {
    fn from(diagnostic: Diagnostic) -> Self {
        Self::Diagnostic(diagnostic)
    }
}

impl From<VmCreateError> for EngineCreateError {
    fn from(error: VmCreateError) -> Self {
        Self::VmCreate(error)
    }
}

/// A validated executable whose bytecode cannot be mutated through this handle.
#[derive(Clone, Debug, PartialEq)]
pub struct ExecutableProgram {
    program: CompiledProgram,
}

impl ExecutableProgram {
    pub(crate) fn from_compiled(program: CompiledProgram) -> Self {
        Self { program }
    }

    pub const fn as_compiled(&self) -> &CompiledProgram {
        &self.program
    }

    pub fn strip_debug_info(&mut self) {
        self.program.bytecode.strip_debug_info();
    }

    pub fn create_engine(&self, config: EngineConfig) -> Result<Engine<'_>, EngineCreateError> {
        Engine::from_compiled(&self.program, config)
    }

    pub fn create_engine_with_executor(
        &self,
        config: EngineConfig,
        executor: Box<dyn EngineExecutor>,
    ) -> Result<Engine<'_>, EngineCreateError> {
        Engine::from_compiled_with_executor(&self.program, config, executor)
    }

    pub fn create_owned_engine(
        self: &Arc<Self>,
        config: EngineConfig,
    ) -> Result<OwnedEngine, EngineCreateError> {
        OwnedEngine::from_executable(Arc::clone(self), config)
    }

    pub fn create_owned_engine_with_executor(
        self: &Arc<Self>,
        config: EngineConfig,
        executor: Box<dyn EngineExecutor>,
    ) -> Result<OwnedEngine, EngineCreateError> {
        OwnedEngine::from_executor(Arc::clone(self), config, executor)
    }
}

impl SharedBytecode for ExecutableProgram {
    fn bytecode(&self) -> &Bytecode {
        &self.program.bytecode
    }
}

pub type EngineRuntimeError = VmRuntimeError;

fn validate_engine_config(
    program: &CompiledProgram,
    config: EngineConfig,
) -> Result<(), EngineCreateError> {
    config.validate()?;
    if config.sample_rate != program.config.sample_rate {
        return Err(EngineCreateError::SampleRateMismatch {
            program: program.config.sample_rate,
            requested: config.sample_rate,
        });
    }
    ir::verify_delay_budget(&program.ir, config.max_delay_buffer_bytes)?;
    Ok(())
}

/// Preallocated execution state borrowing one immutable compiled program.
#[derive(Debug)]
pub struct Engine<'program> {
    program: &'program CompiledProgram,
    execution: Execution<'program>,
    config: EngineConfig,
}

impl<'program> Engine<'program> {
    pub(crate) fn from_compiled(
        program: &'program CompiledProgram,
        config: EngineConfig,
    ) -> Result<Self, EngineCreateError> {
        validate_engine_config(program, config)?;
        let vm = Vm::new(&program.bytecode, config.into())?;
        Ok(Self {
            program,
            execution: Execution::Reference(Box::new(vm)),
            config,
        })
    }

    pub fn from_compiled_with_executor(
        program: &'program CompiledProgram,
        config: EngineConfig,
        executor: Box<dyn EngineExecutor>,
    ) -> Result<Self, EngineCreateError> {
        validate_engine_config(program, config)?;
        Ok(Self {
            program,
            execution: Execution::Provided(executor),
            config,
        })
    }

    pub const fn program(&self) -> &'program CompiledProgram {
        self.program
    }

    pub const fn config(&self) -> EngineConfig {
        self.config
    }

    pub fn sample_index(&self) -> u64 {
        self.execution.sample_index()
    }

    pub fn reset(&mut self) {
        self.execution.reset();
    }

    pub fn render_into(&mut self, output: &mut [f32]) -> Result<(), EngineRuntimeError> {
        self.execution.render_into(output)
    }
}

/// Preallocated execution state with shared ownership of its immutable executable.
#[derive(Debug)]
pub struct OwnedEngine {
    program: Arc<ExecutableProgram>,
    execution: Execution<'static>,
    config: EngineConfig,
}

impl OwnedEngine {
    fn from_executable(
        program: Arc<ExecutableProgram>,
        config: EngineConfig,
    ) -> Result<Self, EngineCreateError> {
        validate_engine_config(&program.program, config)?;
        let vm = Vm::new_owned(Arc::clone(&program), config.into())?;
        Ok(Self {
            program,
            execution: Execution::Reference(Box::new(vm)),
            config,
        })
    }

    fn from_executor(
        program: Arc<ExecutableProgram>,
        config: EngineConfig,
        executor: Box<dyn EngineExecutor>,
    ) -> Result<Self, EngineCreateError> {
        validate_engine_config(&program.program, config)?;
        Ok(Self {
            program,
            execution: Execution::Provided(executor),
            config,
        })
    }

    pub fn program(&self) -> &CompiledProgram {
        self.program.as_compiled()
    }

    pub const fn config(&self) -> EngineConfig {
        self.config
    }

    pub fn sample_index(&self) -> u64 {
        self.execution.sample_index()
    }

    pub fn reset(&mut self) {
        self.execution.reset();
    }

    pub fn render_into(&mut self, output: &mut [f32]) -> Result<(), EngineRuntimeError> {
        self.execution.render_into(output)
    }
}
