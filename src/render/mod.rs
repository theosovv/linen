mod wav;

use std::{
    error::Error,
    fmt,
    io::{self, Write},
};

use crate::{
    Diagnostic, DiagnosticLabel, ErrorCode, SourceSpan,
    bytecode::OutputLayout,
    engine::{Engine, EngineConfig, EngineCreateError},
    vm::{VmCreateError, VmRuntimeError},
};

pub use crate::engine::{CompiledProgram, RenderConfig, RenderConfigError};
pub use wav::{
    NonFiniteSample, WavError, quantize_pcm16, write_wav_header, write_wav_header_with_channels,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderReport {
    pub samples: u64,
    pub sample_rate: u32,
    pub duration_seconds: f64,
    pub channels: u16,
}

#[derive(Debug)]
pub enum RenderError {
    Diagnostic(Diagnostic),
    Io(io::Error),
    EngineCreate(EngineCreateError),
    VmCreate(VmCreateError),
    VmMemoryLimit { requested: usize, limit: usize },
    VmRuntime(VmRuntimeError),
    MissingDebugOrigin { instruction: usize },
    InvalidChannelLayout { channels: u16 },
}

impl fmt::Display for RenderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Diagnostic(diagnostic) => write!(formatter, "{diagnostic}"),
            Self::Io(error) => write!(formatter, "could not write rendered audio: {error}"),
            Self::EngineCreate(error) => {
                write!(formatter, "could not initialize Engine: {error}")
            }
            Self::VmCreate(error) => write!(formatter, "could not initialize VM: {error}"),
            Self::VmMemoryLimit { requested, limit } => write!(
                formatter,
                "VM working memory requires {requested} bytes, exceeding the configured limit {limit}"
            ),
            Self::VmRuntime(error) => error.fmt(formatter),
            Self::MissingDebugOrigin { instruction } => write!(
                formatter,
                "missing debug origin for VM instruction {instruction}"
            ),
            Self::InvalidChannelLayout { channels } => {
                write!(formatter, "invalid render channel count {channels}")
            }
        }
    }
}

impl Error for RenderError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Diagnostic(diagnostic) => Some(diagnostic),
            Self::Io(error) => Some(error),
            Self::EngineCreate(error) => Some(error),
            Self::VmCreate(error) => Some(error),
            Self::VmRuntime(error) => Some(error),
            Self::VmMemoryLimit { .. }
            | Self::MissingDebugOrigin { .. }
            | Self::InvalidChannelLayout { .. } => None,
        }
    }
}

impl From<io::Error> for RenderError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub fn check_offline_limit(
    program: &CompiledProgram,
    max_output_seconds: u64,
) -> Result<(), Diagnostic> {
    let render = &program.typed.render;
    if render.duration_seconds > max_output_seconds as f64 {
        return Err(Diagnostic::error(
            ErrorCode::RenderLimitExceeded,
            "render exceeds the configured duration limit",
            DiagnosticLabel::new(
                render.duration.span,
                format!(
                    "requested {} seconds, but max_output_seconds is {max_output_seconds}",
                    render.duration_seconds
                ),
            ),
        ));
    }
    Ok(())
}

pub fn render<W: io::Write>(
    program: &CompiledProgram,
    writer: &mut W,
) -> Result<RenderReport, RenderError> {
    let config = program.config;
    check_offline_limit(program, config.max_output_seconds).map_err(RenderError::Diagnostic)?;
    let mut engine = Engine::from_compiled(program, EngineConfig::from(config))
        .map_err(map_engine_create_error)?;
    render_offline(&mut engine, writer, config.max_output_seconds)
}

fn map_engine_create_error(error: EngineCreateError) -> RenderError {
    match error {
        EngineCreateError::InvalidConfiguration(error) => {
            RenderError::VmCreate(VmCreateError::InvalidConfiguration(error))
        }
        EngineCreateError::Diagnostic(diagnostic) => RenderError::Diagnostic(diagnostic),
        EngineCreateError::VmCreate(VmCreateError::VmMemoryLimit { requested, limit }) => {
            RenderError::VmMemoryLimit { requested, limit }
        }
        EngineCreateError::VmCreate(error) => RenderError::VmCreate(error),
        mismatch @ EngineCreateError::SampleRateMismatch { .. } => {
            RenderError::EngineCreate(mismatch)
        }
        EngineCreateError::EventConfiguration(error) => {
            RenderError::VmCreate(VmCreateError::EventConfiguration(error))
        }
    }
}

pub fn render_offline<W: io::Write>(
    engine: &mut Engine<'_>,
    writer: &mut W,
    max_output_seconds: u64,
) -> Result<RenderReport, RenderError> {
    let program = engine.program();
    check_offline_limit(program, max_output_seconds).map_err(RenderError::Diagnostic)?;
    let render = &program.typed.render;

    let output_span = output_span(program);
    let channels = match program.bytecode.output {
        OutputLayout::Mono(_) => 1_u16,
        OutputLayout::Stereo { .. } => 2_u16,
    };
    let channel_count = usize::from(channels);
    let config = engine.config();
    let scratch_length = config
        .block_size
        .checked_mul(channel_count)
        .ok_or(RenderError::VmCreate(VmCreateError::SizeOverflow))?;
    let mut scratch = vec![0.0; scratch_length];
    let mut writer = io::BufWriter::new(writer);

    write_wav_header_with_channels(
        &mut writer,
        config.sample_rate,
        render.render_samples,
        channels,
    )
    .map_err(|error| match error {
        WavError::Io(error) => RenderError::Io(error),
        WavError::SizeOverflow => RenderError::Diagnostic(Diagnostic::error(
            ErrorCode::RenderOverflow,
            "render duration exceeds WAV size limits",
            DiagnosticLabel::new(
                render.duration.span,
                "sample count or RIFF/PCM size overflows its supported integer range",
            ),
        )),
        WavError::UnsupportedChannelCount(channels) => {
            RenderError::InvalidChannelLayout { channels }
        }
    })?;

    let mut sample_index = 0_u64;
    while sample_index < render.render_samples {
        let remaining = render.render_samples - sample_index;
        let frames = usize::try_from(remaining)
            .unwrap_or(usize::MAX)
            .min(config.block_size);
        let values = frames * channel_count;
        let block_length = u64::try_from(frames)
            .map_err(|_| RenderError::VmRuntime(VmRuntimeError::SampleIndexOverflow))?;

        engine
            .render_into(&mut scratch[..values])
            .map_err(|error| map_vm_runtime_error(program, error, output_span))?;

        for (offset, sample) in scratch[..values].iter().copied().enumerate() {
            let frame_index = sample_index + (offset / channel_count) as u64;
            let sample = quantize_pcm16(sample)
                .map_err(|_| RenderError::Diagnostic(nonfinite_output(output_span, frame_index)))?;
            writer.write_all(&sample.to_le_bytes())?;
        }

        sample_index += block_length;
    }

    writer.flush()?;

    Ok(RenderReport {
        samples: render.render_samples,
        sample_rate: config.sample_rate,
        duration_seconds: render.duration_seconds,
        channels,
    })
}

#[derive(Clone, Copy)]
enum InvalidParameter {
    OscillatorFrequency,
    PanPosition,
    NumericValue,
    NodeState,
    CheckedPredicate,
}

fn output_span(program: &CompiledProgram) -> SourceSpan {
    program
        .typed
        .bindings()
        .into_iter()
        .find(|binding| binding.id == program.typed.output)
        .expect("a compiled program must have its output binding")
        .value
        .span
}

pub fn runtime_error_diagnostic(
    program: &CompiledProgram,
    error: VmRuntimeError,
) -> Result<Diagnostic, RenderError> {
    match map_vm_runtime_error(program, error, output_span(program)) {
        RenderError::Diagnostic(diagnostic) => Ok(diagnostic),
        other => Err(other),
    }
}

fn map_vm_runtime_error(
    program: &CompiledProgram,
    error: VmRuntimeError,
    output_span: SourceSpan,
) -> RenderError {
    let (instruction, sample_index, parameter) = match error {
        VmRuntimeError::NonFiniteFrequency {
            instruction,
            sample_index,
            ..
        } => (
            instruction,
            sample_index,
            InvalidParameter::OscillatorFrequency,
        ),
        VmRuntimeError::NonFinitePosition {
            instruction,
            sample_index,
        } => (instruction, sample_index, InvalidParameter::PanPosition),
        VmRuntimeError::CheckFailed {
            instruction,
            sample_index,
        } => (
            instruction,
            sample_index,
            InvalidParameter::CheckedPredicate,
        ),
        VmRuntimeError::NonFiniteValue {
            instruction,
            sample_index,
        } => (instruction, sample_index, InvalidParameter::NumericValue),
        VmRuntimeError::NonFiniteState {
            instruction,
            sample_index,
            ..
        } => (instruction, sample_index, InvalidParameter::NodeState),
        VmRuntimeError::NonFiniteOutput { sample_index } => {
            return RenderError::Diagnostic(nonfinite_output(output_span, sample_index));
        }
        VmRuntimeError::BoundsCheckFailed {
            instruction,
            store,
            capacity,
            index,
            sample_index,
        } => {
            let Some(origin) = program.bytecode.origin(instruction) else {
                return RenderError::MissingDebugOrigin { instruction };
            };
            let identity =
                store.map_or_else(|| "sequence".to_string(), |store| format!("Store {store}"));
            let mut diagnostic = Diagnostic::error(
                ErrorCode::BoundsCheckFailed,
                "bounded sequence/store index is out of bounds",
                DiagnosticLabel::new(
                    origin.primary,
                    format!("{identity} index {index} is outside capacity {capacity}"),
                ),
            )
            .with_sample_index(sample_index);
            for call in &origin.inlined_from {
                diagnostic = diagnostic.with_secondary(DiagnosticLabel::new(
                    call.call_span,
                    "inlined from this function call",
                ));
            }
            return RenderError::Diagnostic(diagnostic);
        }
        VmRuntimeError::Event(error) => {
            if error.code() == ErrorCode::EventConfiguration {
                return RenderError::VmRuntime(VmRuntimeError::Event(error));
            }
            let Some(instruction) = error.operation() else {
                return RenderError::VmRuntime(VmRuntimeError::Event(error));
            };
            let Some(origin) = program.bytecode.origin(instruction) else {
                return RenderError::MissingDebugOrigin { instruction };
            };
            let mut diagnostic = Diagnostic::error(
                error.code(),
                "event operation was rejected",
                DiagnosticLabel::new(origin.primary, error.to_string()),
            )
            .with_sample_index(error.sample_index());
            for call in &origin.inlined_from {
                diagnostic = diagnostic.with_secondary(DiagnosticLabel::new(
                    call.call_span,
                    "inlined from this function call",
                ));
            }
            return RenderError::Diagnostic(diagnostic);
        }
        other => return RenderError::VmRuntime(other),
    };

    let Some(origin) = program.bytecode.origin(instruction) else {
        return RenderError::MissingDebugOrigin { instruction };
    };

    let (message, label) = match parameter {
        InvalidParameter::OscillatorFrequency => (
            "oscillator frequency contains NaN or infinity",
            "this argument produces the invalid frequency",
        ),
        InvalidParameter::PanPosition => (
            "pan position contains NaN or infinity",
            "this argument produces the invalid position",
        ),
        InvalidParameter::NumericValue => (
            "numeric input or intermediate value contains NaN or infinity",
            "this expression must produce a finite numeric value",
        ),
        InvalidParameter::NodeState => (
            "audio node input, parameter, or state contains NaN or infinity",
            "this expression cannot commit a finite audio state",
        ),
        InvalidParameter::CheckedPredicate => (
            "checked predicate is false",
            "this condition must evaluate to true",
        ),
    };
    let mut diagnostic = Diagnostic::error(
        ErrorCode::NonFiniteOutput,
        message,
        DiagnosticLabel::new(origin.primary, label),
    )
    .with_sample_index(sample_index);

    for call in &origin.inlined_from {
        diagnostic = diagnostic.with_secondary(DiagnosticLabel::new(
            call.call_span,
            "inlined from this function call",
        ));
    }

    RenderError::Diagnostic(diagnostic)
}

fn nonfinite_output(span: SourceSpan, sample_index: u64) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::NonFiniteOutput,
        "output signal contains NaN or infinity",
        DiagnosticLabel::new(span, "this out expression produces the invalid sample"),
    )
    .with_sample_index(sample_index)
}
