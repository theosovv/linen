use std::{error::Error, fmt, sync::Arc};

use linen::{
    CompiledProgram, Engine, EngineConfig, EngineCreateError, EngineExecutor, ExecutableProgram,
    OwnedEngine,
    event::{EventConfig, EventState, OfflineEventInput},
    kernel::{FrameKernelIr, KernelLowerError},
    vm::VmRuntimeError,
};

use crate::{CompiledError, CompiledKernel, TARGET};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ExecutionBackend {
    #[default]
    Auto,
    Reference,
    Cranelift,
}

#[derive(Debug)]
pub enum CreateError {
    Engine(EngineCreateError),
    Lower(KernelLowerError),
    Compiled(CompiledError),
}

impl fmt::Display for CreateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Engine(error) => error.fmt(formatter),
            Self::Lower(error) => error.fmt(formatter),
            Self::Compiled(error) => error.fmt(formatter),
        }
    }
}

impl Error for CreateError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Engine(error) => Some(error),
            Self::Lower(error) => Some(error),
            Self::Compiled(error) => Some(error),
        }
    }
}

impl From<EngineCreateError> for CreateError {
    fn from(error: EngineCreateError) -> Self {
        Self::Engine(error)
    }
}

impl From<KernelLowerError> for CreateError {
    fn from(error: KernelLowerError) -> Self {
        Self::Lower(error)
    }
}

impl From<CompiledError> for CreateError {
    fn from(error: CompiledError) -> Self {
        Self::Compiled(error)
    }
}

impl EngineExecutor for CompiledKernel {
    fn sample_index(&self) -> u64 {
        CompiledKernel::sample_index(self)
    }

    fn reset(&mut self) {
        CompiledKernel::reset(self);
    }

    fn render_into(&mut self, output: &mut [f32]) -> Result<(), VmRuntimeError> {
        match CompiledKernel::render_into(self, output) {
            Ok(()) => Ok(()),
            Err(error) => Err(self.map_runtime_error(error)),
        }
    }

    fn event_state(&self) -> Option<&EventState> {
        Some(CompiledKernel::event_state(self))
    }

    fn event_state_mut(&mut self) -> Option<&mut EventState> {
        Some(CompiledKernel::event_state_mut(self))
    }

    fn render_with_events_into(
        &mut self,
        input: &mut OfflineEventInput,
        output: &mut [f32],
    ) -> Result<(), VmRuntimeError> {
        match CompiledKernel::render_with_events_into(self, input, output) {
            Ok(()) => Ok(()),
            Err(error) => Err(self.map_runtime_error(error)),
        }
    }
}

fn compile_executor(
    program: &CompiledProgram,
    config: EngineConfig,
    event_config: &EventConfig,
) -> Result<Box<dyn EngineExecutor>, CreateError> {
    if !cfg!(all(target_arch = "x86_64", target_os = "linux")) {
        return Err(CompiledError::UnsupportedTarget.into());
    }
    let ir = FrameKernelIr::lower(&program.bytecode)?;
    let kernel = CompiledKernel::new_with_event_config(&ir, config.into(), event_config)?;
    Ok(Box::new(kernel))
}

fn selects_cranelift(backend: ExecutionBackend, supported_target: bool) -> bool {
    match backend {
        ExecutionBackend::Auto => supported_target,
        ExecutionBackend::Reference => false,
        ExecutionBackend::Cranelift => true,
    }
}

fn compiled_by_default(backend: ExecutionBackend) -> bool {
    selects_cranelift(
        backend,
        cfg!(all(target_arch = "x86_64", target_os = "linux")),
    )
}

pub fn create_engine(
    program: &ExecutableProgram,
    config: EngineConfig,
) -> Result<Engine<'_>, CreateError> {
    create_engine_with_backend(program, config, ExecutionBackend::default())
}

pub fn create_engine_with_backend(
    program: &ExecutableProgram,
    config: EngineConfig,
    backend: ExecutionBackend,
) -> Result<Engine<'_>, CreateError> {
    create_engine_with_backend_and_event_config(program, config, backend, &EventConfig::default())
}

pub fn create_engine_with_event_config<'program>(
    program: &'program ExecutableProgram,
    config: EngineConfig,
    event_config: &EventConfig,
) -> Result<Engine<'program>, CreateError> {
    create_engine_with_backend_and_event_config(
        program,
        config,
        ExecutionBackend::default(),
        event_config,
    )
}

pub fn create_engine_with_backend_and_event_config<'program>(
    program: &'program ExecutableProgram,
    config: EngineConfig,
    backend: ExecutionBackend,
    event_config: &EventConfig,
) -> Result<Engine<'program>, CreateError> {
    if !compiled_by_default(backend) {
        return Ok(program.create_engine_with_event_config(config, event_config)?);
    }
    let executor = compile_executor(program.as_compiled(), config, event_config)?;
    Ok(program.create_engine_with_executor_and_event_config(config, executor, event_config)?)
}

pub fn create_cranelift_engine_from_compiled(
    program: &CompiledProgram,
    config: EngineConfig,
) -> Result<Engine<'_>, CreateError> {
    create_cranelift_engine_from_compiled_with_event_config(
        program,
        config,
        &EventConfig::default(),
    )
}

pub fn create_cranelift_engine_from_compiled_with_event_config<'program>(
    program: &'program CompiledProgram,
    config: EngineConfig,
    event_config: &EventConfig,
) -> Result<Engine<'program>, CreateError> {
    let executor = compile_executor(program, config, event_config)?;
    Ok(Engine::from_compiled_with_executor_and_event_config(
        program,
        config,
        executor,
        event_config,
    )?)
}

pub fn create_owned_engine(
    program: &Arc<ExecutableProgram>,
    config: EngineConfig,
) -> Result<OwnedEngine, CreateError> {
    create_owned_engine_with_backend(program, config, ExecutionBackend::default())
}

pub fn create_owned_engine_with_backend(
    program: &Arc<ExecutableProgram>,
    config: EngineConfig,
    backend: ExecutionBackend,
) -> Result<OwnedEngine, CreateError> {
    create_owned_engine_with_backend_and_event_config(
        program,
        config,
        backend,
        &EventConfig::default(),
    )
}

pub fn create_owned_engine_with_event_config(
    program: &Arc<ExecutableProgram>,
    config: EngineConfig,
    event_config: &EventConfig,
) -> Result<OwnedEngine, CreateError> {
    create_owned_engine_with_backend_and_event_config(
        program,
        config,
        ExecutionBackend::default(),
        event_config,
    )
}

pub fn create_owned_engine_with_backend_and_event_config(
    program: &Arc<ExecutableProgram>,
    config: EngineConfig,
    backend: ExecutionBackend,
    event_config: &EventConfig,
) -> Result<OwnedEngine, CreateError> {
    if !compiled_by_default(backend) {
        return Ok(program.create_owned_engine_with_event_config(config, event_config)?);
    }
    let executor = compile_executor(program.as_compiled(), config, event_config)?;
    Ok(program.create_owned_engine_with_executor_and_event_config(
        config,
        executor,
        event_config,
    )?)
}

pub const fn target() -> &'static str {
    TARGET
}

#[cfg(test)]
mod tests {
    use super::{ExecutionBackend, selects_cranelift};

    #[test]
    fn spec_7g5_auto_selects_compiled_only_on_the_supported_target() {
        assert_eq!(ExecutionBackend::default(), ExecutionBackend::Auto);
        assert!(selects_cranelift(ExecutionBackend::Auto, true));
        assert!(!selects_cranelift(ExecutionBackend::Auto, false));
        for supported in [false, true] {
            assert!(!selects_cranelift(ExecutionBackend::Reference, supported));
            assert!(selects_cranelift(ExecutionBackend::Cranelift, supported));
        }
    }
}
