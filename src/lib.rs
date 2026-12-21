#![forbid(unsafe_code)]

//! Public library facade for linen.
//!
//! The crate provides structured diagnostics, source-aware compilation and
//! unstable compiler, block VM, offline rendering and reference realtime host APIs.
//!
//! ```
//! use linen::{Diagnostic, DiagnosticLabel, ErrorCode, SourceMap, SourceSpan};
//!
//! let mut sources = SourceMap::new();
//! let source = sources.add_source("input.ln", "let out = 1; render 1s;");
//! let span = SourceSpan::new(source, 4, 7)?;
//! let diagnostic = Diagnostic::error(
//!     ErrorCode::UnknownName,
//!     "unknown name",
//!     DiagnosticLabel::new(span, "this name is not defined"),
//! );
//!
//! assert_eq!(diagnostic.code(), ErrorCode::UnknownName);
//! assert_eq!(diagnostic.primary().span(), span);
//! # Ok::<(), linen::InvalidSpan>(())
//! ```

pub mod api;
pub mod bytecode;
pub mod diagnostic;
pub mod dsp;
pub mod engine;
pub mod event;
pub mod ir;
pub mod kernel;
pub mod module;
pub mod realtime;
pub mod render;
pub mod sema;
pub mod source;
pub mod syntax;
pub mod vm;

pub use api::{
    CheckOutcome, CompileConfig, CompileError, CompileOutcome, CompileSession, ModuleCheckOutcome,
    ModuleCompileError, ModuleCompileOutcome, ModuleError, OptimizationLevel, SessionError, check,
    check_modules, check_modules_with, check_with_config, compile, compile_executable,
    compile_executable_modules, compile_executable_modules_with, compile_executable_with_config,
    compile_modules, compile_modules_with, compile_with_config, create_vm,
};
pub use diagnostic::{
    Diagnostic, DiagnosticLabel, DiagnosticRenderError, ErrorCode, Severity, render_diagnostic,
};
pub use engine::{
    CompiledProgram, Engine, EngineConfig, EngineCreateError, EngineExecutor, EngineRuntimeError,
    ExecutableProgram, OwnedEngine, RenderConfig, RenderConfigError,
};
pub use event::{
    EventAffected, EventConfig, EventConfigError, EventDirection, EventError, EventLoopDescriptor,
    EventPolicy, EventPolicyCounters, EventPolicyEntry, EventPolicyReason, EventReport,
    EventReportEntry, EventScalar, EventScalarType, EventState, EventStreamDescriptor, EventTrace,
    EventTraceRecord, HostEvent, OfflineEventInput, QueueId,
};
pub use module::{ModulePath, ModuleProviderError, ModuleSourceProvider};
pub use realtime::{
    CallbackError, CallbackMonitor, CallbackStats, RealtimeCallback, RealtimeDevice, RealtimeError,
    RealtimeReport, RealtimeStream,
};
pub use render::{RenderError, RenderReport, render, render_offline};
pub use source::{InvalidSpan, LineColumn, SourceFile, SourceId, SourceMap, SourceSpan};
pub use syntax::Program;
