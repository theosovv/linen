use std::{error::Error, fmt};

use crate::{
    Diagnostic, DiagnosticLabel, ErrorCode,
    bytecode::{self, BytecodeVerifyError},
    engine::{CompiledProgram, ExecutableProgram, RenderConfig, RenderConfigError},
    ir::{self, IrVerifyError},
    module::{
        self, ModuleGraph, ModuleLimits, ModuleLoadError, ModulePath, ModuleProviderError,
        ModuleSourceProvider, ModuleSourceSet,
    },
    sema::{self, FunctionLimits, PatternLimits, SymbolStorage, TypedModuleGraph, check_program},
    source::{SourceId, SourceMap, SourceSpan},
    syntax::{ParserConfig, Program, parse_with_config},
    vm::{Vm, VmConfig, VmCreateError},
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum OptimizationLevel {
    None,
    #[default]
    Baseline,
}

impl OptimizationLevel {
    fn ir_config(self) -> ir::IrOptimizationConfig {
        match self {
            Self::None => ir::IrOptimizationConfig::none(),
            Self::Baseline => ir::IrOptimizationConfig::baseline(),
        }
    }

    fn codegen_options(self) -> bytecode::CodegenOptions {
        match self {
            Self::None => bytecode::CodegenOptions::none(),
            Self::Baseline => bytecode::CodegenOptions::baseline(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CompileConfig {
    pub max_source_bytes: usize,
    pub parser: ParserConfig,
    pub functions: FunctionLimits,
    pub modules: ModuleLimits,
    pub patterns: PatternLimits,
    pub optimization: OptimizationLevel,
}

impl Default for CompileConfig {
    fn default() -> Self {
        Self {
            max_source_bytes: 16 * 1024 * 1024,
            parser: ParserConfig::default(),
            functions: FunctionLimits::default(),
            modules: ModuleLimits::default(),
            patterns: PatternLimits::default(),
            optimization: OptimizationLevel::default(),
        }
    }
}

fn source_prefix_at_limit(source: &str, limit: usize) -> &str {
    let mut end = limit.min(source.len());
    while !source.is_char_boundary(end) {
        end -= 1;
    }
    &source[..end]
}

fn source_limit_diagnostic(source: &str, source_id: SourceId, limit: usize) -> Option<Diagnostic> {
    if source.len() <= limit {
        return None;
    }
    let prefix_length = source_prefix_at_limit(source, limit).len();
    Some(Diagnostic::error(
        ErrorCode::SourceLimit,
        format!(
            "source contains at least {} bytes, exceeding the configured limit of {limit}",
            limit.saturating_add(1)
        ),
        DiagnosticLabel::new(
            SourceSpan::empty(source_id, prefix_length),
            "the source byte limit ends here",
        ),
    ))
}

/// Owns the source map used to produce the contained result.
///
/// Use `result` only with `sources` from this outcome or an identical clone.
/// IDs from other outcomes and sessions may have colliding map-local indices.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckOutcome {
    pub sources: SourceMap,
    pub result: Result<Program, Diagnostic>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompileOutcome<T = CompiledProgram> {
    pub sources: SourceMap,
    pub symbols: SymbolStorage,
    pub result: Result<T, CompileError>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModuleCheckOutcome {
    pub sources: SourceMap,
    pub symbols: SymbolStorage,
    pub result: Result<TypedModuleGraph, ModuleError>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModuleCompileOutcome<T = CompiledProgram> {
    pub sources: SourceMap,
    pub symbols: SymbolStorage,
    pub result: Result<T, ModuleCompileError>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ModuleError {
    Diagnostic(Diagnostic),
    Provider(ModuleProviderError),
}

impl ModuleError {
    pub const fn as_diagnostic(&self) -> Option<&Diagnostic> {
        match self {
            Self::Diagnostic(diagnostic) => Some(diagnostic),
            Self::Provider(_) => None,
        }
    }
}

impl fmt::Display for ModuleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Diagnostic(diagnostic) => diagnostic.fmt(formatter),
            Self::Provider(error) => error.fmt(formatter),
        }
    }
}

impl Error for ModuleError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Diagnostic(diagnostic) => Some(diagnostic),
            Self::Provider(error) => Some(error),
        }
    }
}

impl From<Diagnostic> for ModuleError {
    fn from(diagnostic: Diagnostic) -> Self {
        Self::Diagnostic(diagnostic)
    }
}

impl From<ModuleLoadError> for ModuleError {
    fn from(error: ModuleLoadError) -> Self {
        match error {
            ModuleLoadError::Diagnostic(diagnostic) => Self::Diagnostic(diagnostic),
            ModuleLoadError::Provider(error) => Self::Provider(error),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ModuleCompileError {
    Diagnostic(Diagnostic),
    Provider(ModuleProviderError),
    IrVerify(IrVerifyError),
    BytecodeVerify(BytecodeVerifyError),
}

impl ModuleCompileError {
    pub const fn as_diagnostic(&self) -> Option<&Diagnostic> {
        match self {
            Self::Diagnostic(diagnostic) => Some(diagnostic),
            Self::Provider(_) | Self::IrVerify(_) | Self::BytecodeVerify(_) => None,
        }
    }
}

impl fmt::Display for ModuleCompileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Diagnostic(diagnostic) => diagnostic.fmt(formatter),
            Self::Provider(error) => error.fmt(formatter),
            Self::IrVerify(error) => error.fmt(formatter),
            Self::BytecodeVerify(error) => error.fmt(formatter),
        }
    }
}

impl Error for ModuleCompileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Diagnostic(diagnostic) => Some(diagnostic),
            Self::Provider(error) => Some(error),
            Self::IrVerify(error) => Some(error),
            Self::BytecodeVerify(error) => Some(error),
        }
    }
}

impl From<Diagnostic> for ModuleCompileError {
    fn from(diagnostic: Diagnostic) -> Self {
        Self::Diagnostic(diagnostic)
    }
}

impl From<ModuleError> for ModuleCompileError {
    fn from(error: ModuleError) -> Self {
        match error {
            ModuleError::Diagnostic(diagnostic) => Self::Diagnostic(diagnostic),
            ModuleError::Provider(error) => Self::Provider(error),
        }
    }
}

impl From<IrVerifyError> for ModuleCompileError {
    fn from(error: IrVerifyError) -> Self {
        Self::IrVerify(error)
    }
}

impl From<BytecodeVerifyError> for ModuleCompileError {
    fn from(error: BytecodeVerifyError) -> Self {
        Self::BytecodeVerify(error)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum CompileError {
    Diagnostic(Diagnostic),
    IrVerify(IrVerifyError),
    BytecodeVerify(BytecodeVerifyError),
}

impl CompileError {
    pub const fn as_diagnostic(&self) -> Option<&Diagnostic> {
        match self {
            Self::Diagnostic(diagnostic) => Some(diagnostic),
            Self::IrVerify(_) | Self::BytecodeVerify(_) => None,
        }
    }
}

impl fmt::Display for CompileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Diagnostic(diagnostic) => diagnostic.fmt(formatter),
            Self::IrVerify(error) => error.fmt(formatter),
            Self::BytecodeVerify(error) => error.fmt(formatter),
        }
    }
}

impl Error for CompileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Diagnostic(diagnostic) => Some(diagnostic),
            Self::IrVerify(error) => Some(error),
            Self::BytecodeVerify(error) => Some(error),
        }
    }
}

impl From<Diagnostic> for CompileError {
    fn from(diagnostic: Diagnostic) -> Self {
        Self::Diagnostic(diagnostic)
    }
}

impl From<IrVerifyError> for CompileError {
    fn from(error: IrVerifyError) -> Self {
        Self::IrVerify(error)
    }
}

impl From<BytecodeVerifyError> for CompileError {
    fn from(error: BytecodeVerifyError) -> Self {
        Self::BytecodeVerify(error)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompileSession {
    sources: SourceMap,
    symbols: SymbolStorage,
    config: CompileConfig,
}

impl CompileSession {
    pub const fn new(config: CompileConfig) -> Self {
        Self {
            sources: SourceMap::new(),
            symbols: SymbolStorage::new(),
            config,
        }
    }

    pub const fn sources(&self) -> &SourceMap {
        &self.sources
    }

    pub fn sources_mut(&mut self) -> &mut SourceMap {
        &mut self.sources
    }

    /// Returns symbols produced by the latest semantic compilation.
    ///
    /// Storage is reset whenever `check` or `compile` reaches semantic
    /// analysis. Resolve earlier typed results before another such call.
    pub const fn symbols(&self) -> &SymbolStorage {
        &self.symbols
    }

    /// Checks a source previously added to this session.
    ///
    /// `source` must originate from `self.sources()`. Only an index absent
    /// from this session produces [`SessionError::UnknownSource`]; a foreign
    /// ID with an in-range index cannot be distinguished from a local ID.
    pub fn check(&mut self, source: SourceId) -> Result<Result<Program, Diagnostic>, SessionError> {
        let file = self
            .sources
            .get(source)
            .ok_or(SessionError::UnknownSource(source))?;
        let result = if let Some(diagnostic) =
            source_limit_diagnostic(file.text(), source, self.config.max_source_bytes)
        {
            Err(diagnostic)
        } else {
            parse_with_config(file.text(), source, self.config.parser).and_then(|program| {
                check_program(
                    &program,
                    &mut self.symbols,
                    RenderConfig::default().sample_rate,
                    self.config.functions,
                    self.config.patterns,
                )?;
                Ok(program)
            })
        };
        Ok(result)
    }

    pub fn compile(
        &mut self,
        source: SourceId,
        render_config: RenderConfig,
    ) -> Result<Result<CompiledProgram, CompileError>, SessionError> {
        render_config
            .validate()
            .map_err(SessionError::InvalidRenderConfiguration)?;
        let file = self
            .sources
            .get(source)
            .ok_or(SessionError::UnknownSource(source))?;
        let result = if let Some(diagnostic) =
            source_limit_diagnostic(file.text(), source, self.config.max_source_bytes)
        {
            Err(CompileError::Diagnostic(diagnostic))
        } else {
            parse_with_config(file.text(), source, self.config.parser)
                .map_err(CompileError::Diagnostic)
                .and_then(|program| {
                    let typed = check_program(
                        &program,
                        &mut self.symbols,
                        render_config.sample_rate,
                        self.config.functions,
                        self.config.patterns,
                    )?;
                    let output_origin = typed
                        .bindings()
                        .into_iter()
                        .find(|binding| binding.id == typed.output)
                        .expect("typed output must refer to a binding")
                        .value
                        .span;
                    let graph =
                        ir::lower_checked(&typed, &self.symbols, render_config.sample_rate)?;
                    ir::verify(&graph, &self.sources)?;
                    ir::verify_delay_budget(&graph, render_config.max_delay_buffer_bytes)?;
                    let graph =
                        ir::optimize(&graph, &self.sources, self.config.optimization.ir_config())?;
                    ir::verify_delay_budget(&graph, render_config.max_delay_buffer_bytes)?;
                    let bytecode = bytecode::codegen_with_options(
                        &graph,
                        ir::NodeOrigin::new(output_origin),
                        self.config.optimization.codegen_options(),
                    )?;
                    bytecode::verify(&bytecode)?;
                    bytecode::verify_origins(&bytecode, &self.sources)?;

                    Ok(CompiledProgram {
                        typed,
                        ir: graph,
                        bytecode,
                        config: render_config,
                    })
                })
        };
        Ok(result)
    }
}

fn check_loaded_modules(
    session: &mut CompileSession,
    loaded: Result<ModuleGraph, ModuleLoadError>,
    sample_rate: u32,
) -> Result<TypedModuleGraph, ModuleError> {
    let graph = loaded.map_err(ModuleError::from)?;
    sema::check_modules(
        &graph,
        &mut session.symbols,
        sample_rate,
        session.config.functions,
        session.config.patterns,
    )
    .map_err(ModuleError::Diagnostic)
}

fn check_module_sources(
    session: &mut CompileSession,
    supplied: &ModuleSourceSet,
    sample_rate: u32,
) -> Result<TypedModuleGraph, ModuleError> {
    let loaded = module::load_module_graph(
        supplied,
        &mut session.sources,
        session.config.max_source_bytes,
        session.config.parser,
        session.config.modules,
    );
    check_loaded_modules(session, loaded, sample_rate)
}

fn check_module_provider<P: ModuleSourceProvider>(
    session: &mut CompileSession,
    provider: &mut P,
    entry: &ModulePath,
    sample_rate: u32,
) -> Result<TypedModuleGraph, ModuleError> {
    let loaded = module::load_module_graph_with(
        provider,
        entry,
        &mut session.sources,
        session.config.max_source_bytes,
        session.config.parser,
        session.config.modules,
    );
    check_loaded_modules(session, loaded, sample_rate)
}

fn compile_typed_modules(
    session: &CompileSession,
    typed_graph: &TypedModuleGraph,
    render_config: RenderConfig,
) -> Result<CompiledProgram, ModuleCompileError> {
    let typed = typed_graph.entry_program();
    let output_origin = typed
        .bindings()
        .into_iter()
        .find(|binding| binding.id == typed.output)
        .expect("typed module output must refer to an entry binding")
        .value
        .span;
    let graph =
        ir::lower_modules_checked(typed_graph, &session.symbols, render_config.sample_rate)?;
    ir::verify(&graph, &session.sources)?;
    ir::verify_delay_budget(&graph, render_config.max_delay_buffer_bytes)?;
    let graph = ir::optimize(
        &graph,
        &session.sources,
        session.config.optimization.ir_config(),
    )?;
    ir::verify_delay_budget(&graph, render_config.max_delay_buffer_bytes)?;
    let bytecode = bytecode::codegen_with_options(
        &graph,
        ir::NodeOrigin::new(output_origin),
        session.config.optimization.codegen_options(),
    )?;
    bytecode::verify(&bytecode)?;
    bytecode::verify_origins(&bytecode, &session.sources)?;

    Ok(CompiledProgram {
        typed,
        ir: graph,
        bytecode,
        config: render_config,
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionError {
    UnknownSource(SourceId),
    InvalidRenderConfiguration(RenderConfigError),
}

impl fmt::Display for SessionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::UnknownSource(source) => {
                write!(formatter, "unknown source ID {}", source.index())
            }
            Self::InvalidRenderConfiguration(error) => error.fmt(formatter),
        }
    }
}

impl Error for SessionError {}

pub fn check(source: &str) -> CheckOutcome {
    check_with_config("input.ln", source, CompileConfig::default())
}

pub fn check_with_config(logical_name: &str, source: &str, config: CompileConfig) -> CheckOutcome {
    let mut session = CompileSession::new(config);
    let stored_source = if source.len() > config.max_source_bytes {
        source_prefix_at_limit(source, config.max_source_bytes)
    } else {
        source
    };
    let source_id = session
        .sources_mut()
        .add_source(logical_name, stored_source);
    let result = if let Some(diagnostic) =
        source_limit_diagnostic(source, source_id, config.max_source_bytes)
    {
        Err(diagnostic)
    } else {
        session
            .check(source_id)
            .expect("a freshly added source must belong to its session")
    };

    CheckOutcome {
        sources: session.sources,
        result,
    }
}

pub fn compile(
    source: &str,
    render_config: RenderConfig,
) -> Result<CompileOutcome, RenderConfigError> {
    compile_with_config("input.ln", source, CompileConfig::default(), render_config)
}

pub fn compile_with_config(
    logical_name: &str,
    source: &str,
    config: CompileConfig,
    render_config: RenderConfig,
) -> Result<CompileOutcome, RenderConfigError> {
    render_config.validate()?;
    let mut session = CompileSession::new(config);
    let stored_source = if source.len() > config.max_source_bytes {
        source_prefix_at_limit(source, config.max_source_bytes)
    } else {
        source
    };
    let source_id = session
        .sources_mut()
        .add_source(logical_name, stored_source);
    let result = if let Some(diagnostic) =
        source_limit_diagnostic(source, source_id, config.max_source_bytes)
    {
        Err(CompileError::Diagnostic(diagnostic))
    } else {
        session
            .compile(source_id, render_config)
            .expect("a freshly added source must belong to its session")
    };

    Ok(CompileOutcome {
        sources: session.sources,
        symbols: session.symbols,
        result,
    })
}

pub fn check_modules(supplied: &ModuleSourceSet, config: CompileConfig) -> ModuleCheckOutcome {
    let mut session = CompileSession::new(config);
    let result = check_module_sources(&mut session, supplied, RenderConfig::default().sample_rate);
    ModuleCheckOutcome {
        sources: session.sources,
        symbols: session.symbols,
        result,
    }
}

pub fn compile_modules(
    supplied: &ModuleSourceSet,
    config: CompileConfig,
    render_config: RenderConfig,
) -> Result<ModuleCompileOutcome, RenderConfigError> {
    render_config.validate()?;
    let mut session = CompileSession::new(config);
    let result = check_module_sources(&mut session, supplied, render_config.sample_rate)
        .map_err(ModuleCompileError::from)
        .and_then(|typed_graph| compile_typed_modules(&session, &typed_graph, render_config));

    Ok(ModuleCompileOutcome {
        sources: session.sources,
        symbols: session.symbols,
        result,
    })
}

pub fn check_modules_with<P: ModuleSourceProvider>(
    provider: &mut P,
    entry: &ModulePath,
    config: CompileConfig,
) -> ModuleCheckOutcome {
    let mut session = CompileSession::new(config);
    let result = check_module_provider(
        &mut session,
        provider,
        entry,
        RenderConfig::default().sample_rate,
    );
    ModuleCheckOutcome {
        sources: session.sources,
        symbols: session.symbols,
        result,
    }
}

pub fn compile_modules_with<P: ModuleSourceProvider>(
    provider: &mut P,
    entry: &ModulePath,
    config: CompileConfig,
    render_config: RenderConfig,
) -> Result<ModuleCompileOutcome, RenderConfigError> {
    render_config.validate()?;
    let mut session = CompileSession::new(config);
    let result = check_module_provider(&mut session, provider, entry, render_config.sample_rate)
        .map_err(ModuleCompileError::from)
        .and_then(|typed_graph| compile_typed_modules(&session, &typed_graph, render_config));

    Ok(ModuleCompileOutcome {
        sources: session.sources,
        symbols: session.symbols,
        result,
    })
}

fn into_executable_outcome(outcome: CompileOutcome) -> CompileOutcome<ExecutableProgram> {
    let CompileOutcome {
        sources,
        symbols,
        result,
    } = outcome;
    CompileOutcome {
        sources,
        symbols,
        result: result.map(ExecutableProgram::from_compiled),
    }
}

fn into_executable_module_outcome(
    outcome: ModuleCompileOutcome,
) -> ModuleCompileOutcome<ExecutableProgram> {
    let ModuleCompileOutcome {
        sources,
        symbols,
        result,
    } = outcome;
    ModuleCompileOutcome {
        sources,
        symbols,
        result: result.map(ExecutableProgram::from_compiled),
    }
}

pub fn compile_executable(
    source: &str,
    render_config: RenderConfig,
) -> Result<CompileOutcome<ExecutableProgram>, RenderConfigError> {
    compile(source, render_config).map(into_executable_outcome)
}

pub fn compile_executable_with_config(
    logical_name: &str,
    source: &str,
    config: CompileConfig,
    render_config: RenderConfig,
) -> Result<CompileOutcome<ExecutableProgram>, RenderConfigError> {
    compile_with_config(logical_name, source, config, render_config).map(into_executable_outcome)
}

pub fn compile_executable_modules(
    supplied: &ModuleSourceSet,
    config: CompileConfig,
    render_config: RenderConfig,
) -> Result<ModuleCompileOutcome<ExecutableProgram>, RenderConfigError> {
    compile_modules(supplied, config, render_config).map(into_executable_module_outcome)
}

pub fn compile_executable_modules_with<P: ModuleSourceProvider>(
    provider: &mut P,
    entry: &ModulePath,
    config: CompileConfig,
    render_config: RenderConfig,
) -> Result<ModuleCompileOutcome<ExecutableProgram>, RenderConfigError> {
    compile_modules_with(provider, entry, config, render_config).map(into_executable_module_outcome)
}

pub fn create_vm(program: &CompiledProgram) -> Result<Vm<'_>, VmCreateError> {
    Vm::new(
        &program.bytecode,
        VmConfig {
            sample_rate: program.config.sample_rate,
            block_size: program.config.block_size,
            max_delay_buffer_bytes: program.config.max_delay_buffer_bytes,
            max_vm_memory_bytes: program.config.max_vm_memory_bytes,
            max_event_memory_bytes: program.config.max_event_memory_bytes,
        },
    )
}
