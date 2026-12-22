use std::{
    error::Error,
    fmt,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::Duration,
};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::{
    EngineConfig, EngineCreateError, ErrorCode, ExecutableProgram, OwnedEngine,
    bytecode::{OutputLayout, StateId},
    event::{EventError, EventPolicy, EventPolicyReason, QueueId},
    vm::{VmCreateError, VmRuntimeError},
};

const ERROR_NONE: usize = 0;
const ERROR_HOST_LAYOUT: usize = 1;
const ERROR_ENGINE_POISONED: usize = 2;
const ERROR_ENGINE_BLOCK_TOO_LARGE: usize = 3;
const ERROR_ENGINE_INVALID_INTERLEAVED: usize = 4;
const ERROR_ENGINE_FREQUENCY: usize = 5;
const ERROR_ENGINE_POSITION: usize = 6;
const ERROR_ENGINE_STATE: usize = 7;
const ERROR_ENGINE_OUTPUT: usize = 8;
const ERROR_ENGINE_INDEX_OVERFLOW: usize = 9;
const ERROR_ENGINE_VALUE: usize = 10;
const ERROR_ENGINE_CHECK: usize = 11;
const ERROR_ENGINE_BOUNDS: usize = 12;
const ERROR_ENGINE_EVENT: usize = 13;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CallbackError {
    InvalidInterleavedBlock { length: usize },
    Engine(VmRuntimeError),
}

impl fmt::Display for CallbackError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInterleavedBlock { length } => write!(
                formatter,
                "realtime host supplied an invalid interleaved block of {length} samples"
            ),
            Self::Engine(error) => error.fmt(formatter),
        }
    }
}

impl Error for CallbackError {}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CallbackStats {
    pub callbacks: u64,
    pub frames: u64,
    pub stream_errors: u64,
    pub xruns: u64,
    pub underruns: u64,
}

#[derive(Debug, Default)]
struct SharedCallbackState {
    stop: Arc<AtomicBool>,
    callbacks: AtomicU64,
    frames: AtomicU64,
    stream_errors: AtomicU64,
    xruns: AtomicU64,
    underruns: AtomicU64,
    fatal_stream_error: AtomicBool,
    error_kind: AtomicUsize,
    error_first: AtomicUsize,
    error_second: AtomicUsize,
    error_sample: AtomicU64,
    error_third: AtomicU64,
    error_fourth: AtomicU64,
    error_fifth: AtomicU64,
    error_sixth: AtomicU64,
    stream_error: Mutex<Option<cpal::Error>>,
}

impl SharedCallbackState {
    fn stats(&self) -> CallbackStats {
        CallbackStats {
            callbacks: self.callbacks.load(Ordering::Relaxed),
            frames: self.frames.load(Ordering::Relaxed),
            stream_errors: self.stream_errors.load(Ordering::Relaxed),
            xruns: self.xruns.load(Ordering::Relaxed),
            underruns: self.underruns.load(Ordering::Relaxed),
        }
    }

    fn record_event_error(&self, error: EventError) {
        let sample_index = error.sample_index();
        let mut operation = None;
        let mut queue = None;
        let mut at = sample_index;
        let mut id = None;
        let mut capacity = None;
        let flags = match error {
            EventError::Direction {
                operation: event_operation,
                queue: event_queue,
                ..
            } => {
                operation = event_operation;
                queue = Some(event_queue);
                0
            }
            EventError::Payload {
                queue: event_queue, ..
            } => {
                queue = Some(event_queue);
                1
            }
            EventError::Rejected {
                operation: event_operation,
                queue: event_queue,
                reason,
                policy,
                at: event_at,
                id: event_id,
                capacity: event_capacity,
                ..
            } => {
                operation = event_operation;
                queue = Some(event_queue);
                at = event_at;
                id = event_id;
                capacity = event_capacity;
                2 | (reason.tag() << 8)
                    | ((match policy {
                        EventPolicy::Reject => 0,
                        EventPolicy::Clamp => 1,
                        EventPolicy::Drop => 2,
                    }) << 12)
            }
            EventError::MutationLimit {
                operation: event_operation,
                queue: event_queue,
                at: event_at,
                ..
            } => {
                operation = event_operation;
                queue = event_queue;
                at = event_at;
                3
            }
            EventError::IdentityExhausted {
                operation: event_operation,
                queue: event_queue,
                at: event_at,
                id: event_id,
                sequence,
                ..
            } => {
                operation = event_operation;
                queue = Some(event_queue);
                at = event_at;
                id = event_id;
                4 | (u64::from(sequence) << 16)
            }
            EventError::UnsupportedExecutor { .. } => 5,
        };
        self.error_first
            .store(operation.unwrap_or(usize::MAX), Ordering::Relaxed);
        self.error_second
            .store(queue.map_or(usize::MAX, QueueId::index), Ordering::Relaxed);
        self.error_third.store(at, Ordering::Relaxed);
        self.error_fourth
            .store(id.unwrap_or(u64::MAX), Ordering::Relaxed);
        self.error_fifth
            .store(capacity.unwrap_or(u64::MAX), Ordering::Relaxed);
        self.error_sixth.store(flags, Ordering::Relaxed);
        self.error_sample.store(sample_index, Ordering::Relaxed);
    }

    fn event_error(&self) -> EventError {
        let first = self.error_first.load(Ordering::Relaxed);
        let second = self.error_second.load(Ordering::Relaxed);
        let sample_index = self.error_sample.load(Ordering::Relaxed);
        let at = self.error_third.load(Ordering::Relaxed);
        let id = self.error_fourth.load(Ordering::Relaxed);
        let capacity = self.error_fifth.load(Ordering::Relaxed);
        let flags = self.error_sixth.load(Ordering::Relaxed);
        let operation = (first != usize::MAX).then_some(first);
        let queue = (second != usize::MAX).then(|| QueueId::new(second as u32));
        match flags & 0xff {
            0 => EventError::Direction {
                operation,
                queue: queue.expect("direction error queue"),
                sample_index,
            },
            1 => EventError::Payload {
                queue: queue.expect("payload error queue"),
                sample_index,
            },
            2 => EventError::Rejected {
                operation,
                queue: queue.expect("rejection queue"),
                reason: match (flags >> 8) & 0x0f {
                    0 => EventPolicyReason::Late,
                    1 => EventPolicyReason::OutOfOrder,
                    2 => EventPolicyReason::CurrentOverflow,
                    3 => EventPolicyReason::PendingOverflow,
                    _ => panic!("recorded event reason must be valid"),
                },
                policy: match (flags >> 12) & 0x0f {
                    0 => EventPolicy::Reject,
                    1 => EventPolicy::Clamp,
                    2 => EventPolicy::Drop,
                    _ => panic!("recorded event policy must be valid"),
                },
                at,
                id: (id != u64::MAX).then_some(id),
                capacity: (capacity != u64::MAX).then_some(capacity),
                sample_index,
            },
            3 => EventError::MutationLimit {
                operation,
                queue,
                at,
                sample_index,
            },
            4 => EventError::IdentityExhausted {
                operation,
                queue: queue.expect("identity error queue"),
                at,
                id: (id != u64::MAX).then_some(id),
                sequence: (flags >> 16) & 1 != 0,
                sample_index,
            },
            5 => EventError::UnsupportedExecutor { sample_index },
            _ => panic!("recorded event error kind must be valid"),
        }
    }

    fn record_callback_error(&self, error: CallbackError) {
        if self.error_kind.load(Ordering::Acquire) != ERROR_NONE {
            self.stop.store(true, Ordering::Release);
            return;
        }

        let kind = match error {
            CallbackError::InvalidInterleavedBlock { length } => {
                self.error_first.store(length, Ordering::Relaxed);
                ERROR_HOST_LAYOUT
            }
            CallbackError::Engine(error) => match error {
                VmRuntimeError::Poisoned => ERROR_ENGINE_POISONED,
                VmRuntimeError::BlockTooLarge { requested, maximum } => {
                    self.error_first.store(requested, Ordering::Relaxed);
                    self.error_second.store(maximum, Ordering::Relaxed);
                    ERROR_ENGINE_BLOCK_TOO_LARGE
                }
                VmRuntimeError::InvalidInterleavedBlock { length } => {
                    self.error_first.store(length, Ordering::Relaxed);
                    ERROR_ENGINE_INVALID_INTERLEAVED
                }
                VmRuntimeError::NonFiniteFrequency {
                    instruction,
                    state,
                    sample_index,
                } => {
                    self.error_first.store(instruction, Ordering::Relaxed);
                    self.error_second.store(state.index(), Ordering::Relaxed);
                    self.error_sample.store(sample_index, Ordering::Relaxed);
                    ERROR_ENGINE_FREQUENCY
                }
                VmRuntimeError::NonFinitePosition {
                    instruction,
                    sample_index,
                } => {
                    self.error_first.store(instruction, Ordering::Relaxed);
                    self.error_sample.store(sample_index, Ordering::Relaxed);
                    ERROR_ENGINE_POSITION
                }
                VmRuntimeError::NonFiniteValue {
                    instruction,
                    sample_index,
                } => {
                    self.error_first.store(instruction, Ordering::Relaxed);
                    self.error_sample.store(sample_index, Ordering::Relaxed);
                    ERROR_ENGINE_VALUE
                }
                VmRuntimeError::NonFiniteState {
                    instruction,
                    state,
                    sample_index,
                } => {
                    self.error_first.store(instruction, Ordering::Relaxed);
                    self.error_second.store(state.index(), Ordering::Relaxed);
                    self.error_sample.store(sample_index, Ordering::Relaxed);
                    ERROR_ENGINE_STATE
                }
                VmRuntimeError::NonFiniteOutput { sample_index } => {
                    self.error_sample.store(sample_index, Ordering::Relaxed);
                    ERROR_ENGINE_OUTPUT
                }
                VmRuntimeError::SampleIndexOverflow => ERROR_ENGINE_INDEX_OVERFLOW,
                VmRuntimeError::CheckFailed {
                    instruction,
                    sample_index,
                } => {
                    self.error_first.store(instruction, Ordering::Relaxed);
                    self.error_sample.store(sample_index, Ordering::Relaxed);
                    ERROR_ENGINE_CHECK
                }
                VmRuntimeError::BoundsCheckFailed {
                    instruction,
                    store,
                    capacity,
                    index,
                    sample_index,
                } => {
                    self.error_first.store(instruction, Ordering::Relaxed);
                    self.error_second
                        .store(store.unwrap_or(usize::MAX), Ordering::Relaxed);
                    self.error_sample.store(sample_index, Ordering::Relaxed);
                    self.error_third.store(capacity, Ordering::Relaxed);
                    self.error_fourth.store(index, Ordering::Relaxed);
                    ERROR_ENGINE_BOUNDS
                }
                VmRuntimeError::Event(error) => {
                    self.record_event_error(error);
                    ERROR_ENGINE_EVENT
                }
            },
        };
        self.error_kind.store(kind, Ordering::Release);
        self.stop.store(true, Ordering::Release);
    }

    fn callback_error(&self) -> Option<CallbackError> {
        let kind = self.error_kind.load(Ordering::Acquire);
        if kind == ERROR_NONE {
            return None;
        }
        let first = self.error_first.load(Ordering::Relaxed);
        let second = self.error_second.load(Ordering::Relaxed);
        let sample_index = self.error_sample.load(Ordering::Relaxed);
        let third = self.error_third.load(Ordering::Relaxed);
        let fourth = self.error_fourth.load(Ordering::Relaxed);
        let error = match kind {
            ERROR_NONE => return None,
            ERROR_HOST_LAYOUT => CallbackError::InvalidInterleavedBlock { length: first },
            ERROR_ENGINE_POISONED => CallbackError::Engine(VmRuntimeError::Poisoned),
            ERROR_ENGINE_BLOCK_TOO_LARGE => CallbackError::Engine(VmRuntimeError::BlockTooLarge {
                requested: first,
                maximum: second,
            }),
            ERROR_ENGINE_INVALID_INTERLEAVED => {
                CallbackError::Engine(VmRuntimeError::InvalidInterleavedBlock { length: first })
            }
            ERROR_ENGINE_FREQUENCY => CallbackError::Engine(VmRuntimeError::NonFiniteFrequency {
                instruction: first,
                state: StateId::new(second),
                sample_index,
            }),
            ERROR_ENGINE_POSITION => CallbackError::Engine(VmRuntimeError::NonFinitePosition {
                instruction: first,
                sample_index,
            }),
            ERROR_ENGINE_VALUE => CallbackError::Engine(VmRuntimeError::NonFiniteValue {
                instruction: first,
                sample_index,
            }),
            ERROR_ENGINE_STATE => CallbackError::Engine(VmRuntimeError::NonFiniteState {
                instruction: first,
                state: StateId::new(second),
                sample_index,
            }),
            ERROR_ENGINE_OUTPUT => {
                CallbackError::Engine(VmRuntimeError::NonFiniteOutput { sample_index })
            }
            ERROR_ENGINE_INDEX_OVERFLOW => {
                CallbackError::Engine(VmRuntimeError::SampleIndexOverflow)
            }
            ERROR_ENGINE_CHECK => CallbackError::Engine(VmRuntimeError::CheckFailed {
                instruction: first,
                sample_index,
            }),
            ERROR_ENGINE_BOUNDS => CallbackError::Engine(VmRuntimeError::BoundsCheckFailed {
                instruction: first,
                store: (second != usize::MAX).then_some(second),
                capacity: third,
                index: fourth,
                sample_index,
            }),
            ERROR_ENGINE_EVENT => CallbackError::Engine(VmRuntimeError::Event(self.event_error())),
            _ => return None,
        };
        Some(error)
    }

    fn record_stream_error(&self, error: cpal::Error) {
        self.stream_errors.fetch_add(1, Ordering::Relaxed);
        if error.kind() == cpal::ErrorKind::Xrun {
            self.xruns.fetch_add(1, Ordering::Relaxed);
            self.underruns.fetch_add(1, Ordering::Relaxed);
            return;
        }

        self.fatal_stream_error.store(true, Ordering::Release);
        if let Ok(mut slot) = self.stream_error.try_lock()
            && slot.is_none()
        {
            *slot = Some(error);
        }
        self.stop.store(true, Ordering::Release);
    }

    fn take_stream_error(&self) -> Option<cpal::Error> {
        self.stream_error
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
    }

    fn reset(&self) {
        self.stop.store(false, Ordering::Release);
        self.callbacks.store(0, Ordering::Relaxed);
        self.frames.store(0, Ordering::Relaxed);
        self.stream_errors.store(0, Ordering::Relaxed);
        self.xruns.store(0, Ordering::Relaxed);
        self.underruns.store(0, Ordering::Relaxed);
        self.fatal_stream_error.store(false, Ordering::Release);
        self.error_first.store(0, Ordering::Relaxed);
        self.error_second.store(0, Ordering::Relaxed);
        self.error_sample.store(0, Ordering::Relaxed);
        self.error_kind.store(ERROR_NONE, Ordering::Release);
        self.take_stream_error();
    }
}

#[derive(Clone, Debug)]
pub struct CallbackMonitor {
    shared: Arc<SharedCallbackState>,
}

impl CallbackMonitor {
    pub fn request_stop(&self) {
        self.shared.stop.store(true, Ordering::Release);
    }

    pub fn is_stop_requested(&self) -> bool {
        self.shared.stop.load(Ordering::Acquire)
    }

    pub fn stats(&self) -> CallbackStats {
        self.shared.stats()
    }

    pub fn callback_error(&self) -> Option<CallbackError> {
        self.shared.callback_error()
    }

    pub fn has_fatal_stream_error(&self) -> bool {
        self.shared.fatal_stream_error.load(Ordering::Acquire)
    }

    pub fn record_stream_error(&self, error: cpal::Error) {
        self.shared.record_stream_error(error);
    }

    pub fn take_stream_error(&self) -> Option<cpal::Error> {
        self.shared.take_stream_error()
    }
}

#[derive(Debug)]
pub struct RealtimeCallback {
    engine: OwnedEngine,
    channels: usize,
    chunk_samples: usize,
    failure: Option<CallbackError>,
    monitor: CallbackMonitor,
}

impl RealtimeCallback {
    pub fn new(
        program: &Arc<ExecutableProgram>,
        config: EngineConfig,
    ) -> Result<(Self, CallbackMonitor), EngineCreateError> {
        let engine = program.create_owned_engine(config)?;
        Self::with_stop(engine, Arc::new(AtomicBool::new(false)))
    }

    pub fn from_engine(engine: OwnedEngine) -> Result<(Self, CallbackMonitor), EngineCreateError> {
        Self::with_stop(engine, Arc::new(AtomicBool::new(false)))
    }

    fn with_stop(
        engine: OwnedEngine,
        stop: Arc<AtomicBool>,
    ) -> Result<(Self, CallbackMonitor), EngineCreateError> {
        let config = engine.config();
        let channels = engine.program().bytecode.output.channels();
        let chunk_samples = config
            .block_size
            .checked_mul(channels)
            .ok_or(EngineCreateError::VmCreate(VmCreateError::SizeOverflow))?;
        let monitor = CallbackMonitor {
            shared: Arc::new(SharedCallbackState {
                stop,
                ..SharedCallbackState::default()
            }),
        };
        Ok((
            Self {
                engine,
                channels,
                chunk_samples,
                failure: None,
                monitor: monitor.clone(),
            },
            monitor,
        ))
    }

    pub fn monitor(&self) -> &CallbackMonitor {
        &self.monitor
    }

    pub fn event_trace(&self) -> Option<&crate::event::EventTrace> {
        self.engine.event_trace()
    }

    pub fn event_report(&self) -> Option<&crate::event::EventReport> {
        self.engine.event_report()
    }

    pub fn reset(&mut self) {
        self.engine.reset();
        self.failure = None;
        self.monitor.shared.reset();
    }

    fn fail(&mut self, error: CallbackError, output: &mut [f32]) {
        output.fill(0.0);
        self.monitor
            .shared
            .frames
            .store(self.engine.sample_index(), Ordering::Relaxed);
        self.failure = Some(error);
        self.monitor.shared.record_callback_error(error);
    }

    pub fn render_output(&mut self, output: &mut [f32]) {
        self.monitor
            .shared
            .callbacks
            .fetch_add(1, Ordering::Relaxed);
        if self.failure.is_some() {
            output.fill(0.0);
            return;
        }
        if self.channels == 2 && !output.len().is_multiple_of(2) {
            self.fail(
                CallbackError::InvalidInterleavedBlock {
                    length: output.len(),
                },
                output,
            );
            return;
        }

        for chunk in output.chunks_mut(self.chunk_samples) {
            if let Err(error) = self.engine.render_into(chunk) {
                self.fail(CallbackError::Engine(error), output);
                return;
            }
        }
        self.monitor
            .shared
            .frames
            .store(self.engine.sample_index(), Ordering::Relaxed);
    }
}

#[derive(Debug)]
pub enum RealtimeError {
    NoDefaultOutputDevice,
    ConfigurationMismatch,
    UnsupportedConfiguration {
        sample_rate: u32,
        channels: u16,
        block_size: usize,
    },
    Backend {
        operation: &'static str,
        error: cpal::Error,
    },
    EngineCreate(EngineCreateError),
}

impl RealtimeError {
    pub const fn code(&self) -> ErrorCode {
        match self {
            Self::EngineCreate(EngineCreateError::InvalidConfiguration(_))
            | Self::EngineCreate(EngineCreateError::SampleRateMismatch { .. })
            | Self::EngineCreate(EngineCreateError::VmCreate(
                VmCreateError::InvalidConfiguration(_),
            )) => ErrorCode::InvalidRenderConfiguration,
            Self::EngineCreate(EngineCreateError::Diagnostic(diagnostic)) => diagnostic.code(),
            Self::EngineCreate(EngineCreateError::VmCreate(VmCreateError::SizeOverflow)) => {
                ErrorCode::RenderOverflow
            }
            Self::EngineCreate(EngineCreateError::VmCreate(VmCreateError::DelayMemoryLimit {
                ..
            })) => ErrorCode::DelayMemoryLimit,
            Self::EngineCreate(EngineCreateError::VmCreate(VmCreateError::VmMemoryLimit {
                ..
            })) => ErrorCode::VmMemoryLimit,
            _ => ErrorCode::RealtimeHost,
        }
    }
}

impl fmt::Display for RealtimeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDefaultOutputDevice => formatter.write_str("no default output audio device"),
            Self::ConfigurationMismatch => formatter.write_str(
                "Engine configuration does not match the negotiated realtime device configuration",
            ),
            Self::UnsupportedConfiguration {
                sample_rate,
                channels,
                block_size,
            } => write!(
                formatter,
                "unsupported realtime output configuration: {sample_rate} Hz, {channels} channels, block size {block_size}; expected interleaved f32 and a supported fixed buffer range"
            ),
            Self::Backend { operation, error } => write!(formatter, "{operation}: {error}"),
            Self::EngineCreate(error) => error.fmt(formatter),
        }
    }
}

impl Error for RealtimeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Backend { error, .. } => Some(error),
            Self::EngineCreate(error) => Some(error),
            Self::NoDefaultOutputDevice
            | Self::ConfigurationMismatch
            | Self::UnsupportedConfiguration { .. } => None,
        }
    }
}

impl From<EngineCreateError> for RealtimeError {
    fn from(error: EngineCreateError) -> Self {
        Self::EngineCreate(error)
    }
}

fn start_configuration_matches(
    negotiated: &cpal::StreamConfig,
    channels: u16,
    config: EngineConfig,
) -> bool {
    let block_matches = match negotiated.buffer_size {
        cpal::BufferSize::Fixed(frames) => u32::try_from(config.block_size).ok() == Some(frames),
        cpal::BufferSize::Default => false,
    };
    config.sample_rate == negotiated.sample_rate && channels == negotiated.channels && block_matches
}

#[derive(Debug)]
pub struct RealtimeDevice {
    device: cpal::Device,
    name: String,
    backend: String,
    config: cpal::StreamConfig,
}

impl RealtimeDevice {
    fn validate_output_config(
        program: &ExecutableProgram,
        config: EngineConfig,
    ) -> Result<(u16, u32), RealtimeError> {
        config
            .validate()
            .map_err(EngineCreateError::InvalidConfiguration)?;
        let channels = match program.as_compiled().bytecode.output {
            OutputLayout::Mono(_) => 1,
            OutputLayout::Stereo { .. } => 2,
        };
        let block_size = u32::try_from(config.block_size).map_err(|_| {
            RealtimeError::UnsupportedConfiguration {
                sample_rate: config.sample_rate,
                channels,
                block_size: config.block_size,
            }
        })?;
        Ok((channels, block_size))
    }

    pub fn default_output(
        program: &ExecutableProgram,
        config: EngineConfig,
    ) -> Result<Self, RealtimeError> {
        Self::validate_output_config(program, config)?;
        let host = cpal::default_host();
        let backend = format!("{:?}", host.id());
        let device = host
            .default_output_device()
            .ok_or(RealtimeError::NoDefaultOutputDevice)?;
        Self::from_device(device, backend, program, config)
    }

    fn from_device(
        device: cpal::Device,
        backend: String,
        program: &ExecutableProgram,
        config: EngineConfig,
    ) -> Result<Self, RealtimeError> {
        let (channels, block_size) = Self::validate_output_config(program, config)?;
        let name = device.to_string();
        let supported = device
            .supported_output_configs()
            .map_err(|error| RealtimeError::Backend {
                operation: "could not enumerate output configurations",
                error,
            })?
            .any(|candidate| {
                candidate.sample_format() == cpal::SampleFormat::F32
                    && candidate.channels() == channels
                    && candidate.min_sample_rate() <= config.sample_rate
                    && config.sample_rate <= candidate.max_sample_rate()
                    && matches!(
                        candidate.buffer_size(),
                        cpal::SupportedBufferSize::Range { min, max }
                            if *min <= block_size && block_size <= *max
                    )
            });
        if !supported {
            return Err(RealtimeError::UnsupportedConfiguration {
                sample_rate: config.sample_rate,
                channels,
                block_size: config.block_size,
            });
        }

        Ok(Self {
            device,
            name,
            backend,
            config: cpal::StreamConfig {
                channels,
                sample_rate: config.sample_rate,
                buffer_size: cpal::BufferSize::Fixed(block_size),
            },
        })
    }

    pub fn start(
        self,
        program: &Arc<ExecutableProgram>,
        config: EngineConfig,
        stop: Arc<AtomicBool>,
    ) -> Result<RealtimeStream, RealtimeError> {
        let channels = match program.as_compiled().bytecode.output {
            crate::bytecode::OutputLayout::Mono(_) => 1,
            crate::bytecode::OutputLayout::Stereo { .. } => 2,
        };
        if !start_configuration_matches(&self.config, channels, config) {
            return Err(RealtimeError::ConfigurationMismatch);
        }
        let engine = program.create_owned_engine(config)?;
        self.start_with_engine(engine, stop)
    }

    pub fn start_with_engine(
        self,
        engine: OwnedEngine,
        stop: Arc<AtomicBool>,
    ) -> Result<RealtimeStream, RealtimeError> {
        let config = engine.config();
        let requested_block_size = config.block_size;
        let channels = match engine.program().bytecode.output {
            crate::bytecode::OutputLayout::Mono(_) => 1,
            crate::bytecode::OutputLayout::Stereo { .. } => 2,
        };
        if !start_configuration_matches(&self.config, channels, config) {
            return Err(RealtimeError::ConfigurationMismatch);
        }
        let (mut callback, monitor) = RealtimeCallback::with_stop(engine, stop)?;
        let error_monitor = monitor.clone();
        let stream = self
            .device
            .build_output_stream::<f32, _, _>(
                self.config,
                move |output, _| callback.render_output(output),
                move |error| error_monitor.record_stream_error(error),
                Some(Duration::from_secs(5)),
            )
            .map_err(|error| RealtimeError::Backend {
                operation: "could not build output stream",
                error,
            })?;
        let negotiated_block_size =
            Some(
                stream
                    .buffer_size()
                    .map_err(|error| RealtimeError::Backend {
                        operation: "could not query negotiated output buffer size",
                        error,
                    })?,
            );
        stream.play().map_err(|error| RealtimeError::Backend {
            operation: "could not start output stream",
            error,
        })?;

        Ok(RealtimeStream {
            stream: Some(stream),
            monitor,
            name: self.name,
            backend: self.backend,
            config: self.config,
            requested_block_size,
            negotiated_block_size,
        })
    }
}

#[derive(Debug)]
pub struct RealtimeReport {
    pub device: String,
    pub backend: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub requested_block_size: usize,
    pub negotiated_block_size: Option<u32>,
    pub stats: CallbackStats,
    pub callback_error: Option<CallbackError>,
    pub fatal_stream_error: bool,
    pub stream_error: Option<cpal::Error>,
    pub pause_error: Option<cpal::Error>,
}

pub struct RealtimeStream {
    stream: Option<cpal::Stream>,
    monitor: CallbackMonitor,
    name: String,
    backend: String,
    config: cpal::StreamConfig,
    requested_block_size: usize,
    negotiated_block_size: Option<u32>,
}

impl RealtimeStream {
    pub fn device(&self) -> &str {
        &self.name
    }

    pub fn backend(&self) -> &str {
        &self.backend
    }

    pub const fn config(&self) -> cpal::StreamConfig {
        self.config
    }

    pub fn is_stop_requested(&self) -> bool {
        self.monitor.is_stop_requested()
    }

    pub fn stop(mut self) -> RealtimeReport {
        let pause_error = self.stream.as_ref().and_then(|stream| stream.pause().err());
        drop(self.stream.take());
        RealtimeReport {
            device: self.name,
            backend: self.backend,
            sample_rate: self.config.sample_rate,
            channels: self.config.channels,
            requested_block_size: self.requested_block_size,
            negotiated_block_size: self.negotiated_block_size,
            stats: self.monitor.stats(),
            callback_error: self.monitor.callback_error(),
            fatal_stream_error: self.monitor.has_fatal_stream_error(),
            stream_error: self.monitor.take_stream_error(),
            pause_error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpal::{
        Data, DeviceDescription, DeviceDescriptionBuilder, DeviceId, ErrorKind, FrameCount,
        InputCallbackInfo, OutputCallbackInfo, SampleFormat, StreamConfig, StreamInstant,
        SupportedBufferSize, SupportedStreamConfig, SupportedStreamConfigRange,
        traits::{DeviceTrait, StreamTrait},
    };
    use std::{
        fmt,
        hash::{Hash, Hasher},
    };

    #[derive(Clone, Copy, Debug, Default)]
    struct FakeFaults {
        buffer_size: Option<ErrorKind>,
        pause: Option<ErrorKind>,
    }

    #[derive(Debug)]
    struct FakeStreamState {
        faults: FakeFaults,
        events: Mutex<Vec<&'static str>>,
        config: Mutex<Option<StreamConfig>>,
        sample_format: Mutex<Option<SampleFormat>>,
    }

    impl FakeStreamState {
        fn record(&self, event: &'static str) {
            self.events.lock().unwrap().push(event);
        }

        fn events(&self) -> Vec<&'static str> {
            self.events.lock().unwrap().clone()
        }
    }

    #[derive(Clone, Debug)]
    struct FakeDevice {
        supported: SupportedStreamConfigRange,
        state: Arc<FakeStreamState>,
    }

    impl PartialEq for FakeDevice {
        fn eq(&self, other: &Self) -> bool {
            self.supported == other.supported
        }
    }

    impl Eq for FakeDevice {}

    impl Hash for FakeDevice {
        fn hash<H: Hasher>(&self, state: &mut H) {
            self.supported.channels().hash(state);
            self.supported.min_sample_rate().hash(state);
            self.supported.max_sample_rate().hash(state);
        }
    }

    impl fmt::Display for FakeDevice {
        fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("fake device")
        }
    }

    #[derive(Debug)]
    struct FakeStream {
        state: Arc<FakeStreamState>,
    }

    impl Drop for FakeStream {
        fn drop(&mut self) {
            self.state.record("drop");
        }
    }

    impl StreamTrait for FakeStream {
        fn play(&self) -> Result<(), cpal::Error> {
            self.state.record("play");
            Ok(())
        }

        fn pause(&self) -> Result<(), cpal::Error> {
            self.state.record("pause");
            match self.state.faults.pause {
                Some(kind) => Err(cpal::Error::new(kind)),
                None => Ok(()),
            }
        }

        fn now(&self) -> StreamInstant {
            StreamInstant::new(0, 0)
        }

        fn buffer_size(&self) -> Result<FrameCount, cpal::Error> {
            self.state.record("buffer_size");
            match self.state.faults.buffer_size {
                Some(kind) => Err(cpal::Error::new(kind)),
                None => Ok(128),
            }
        }
    }

    impl DeviceTrait for FakeDevice {
        type SupportedInputConfigs = std::iter::Empty<SupportedStreamConfigRange>;
        type SupportedOutputConfigs = std::iter::Once<SupportedStreamConfigRange>;
        type Stream = FakeStream;

        fn description(&self) -> Result<DeviceDescription, cpal::Error> {
            Ok(DeviceDescriptionBuilder::new("fake device").build())
        }

        fn id(&self) -> Result<DeviceId, cpal::Error> {
            Ok(DeviceId::new(cpal::platform::HostId::Custom, "fake"))
        }

        fn supported_input_configs(&self) -> Result<Self::SupportedInputConfigs, cpal::Error> {
            Ok(std::iter::empty())
        }

        fn supported_output_configs(&self) -> Result<Self::SupportedOutputConfigs, cpal::Error> {
            Ok(std::iter::once(self.supported))
        }

        fn default_input_config(&self) -> Result<SupportedStreamConfig, cpal::Error> {
            Err(cpal::Error::new(ErrorKind::UnsupportedOperation))
        }

        fn default_output_config(&self) -> Result<SupportedStreamConfig, cpal::Error> {
            Ok(self
                .supported
                .with_sample_rate(self.supported.min_sample_rate()))
        }

        fn build_input_stream_raw<D, E>(
            &self,
            _config: StreamConfig,
            _sample_format: SampleFormat,
            _data_callback: D,
            _error_callback: E,
            _timeout: Option<Duration>,
        ) -> Result<Self::Stream, cpal::Error>
        where
            D: FnMut(&Data, &InputCallbackInfo) + Send + 'static,
            E: FnMut(cpal::Error) + Send + 'static,
        {
            Err(cpal::Error::new(ErrorKind::UnsupportedOperation))
        }

        fn build_output_stream_raw<D, E>(
            &self,
            config: StreamConfig,
            sample_format: SampleFormat,
            _data_callback: D,
            _error_callback: E,
            _timeout: Option<Duration>,
        ) -> Result<Self::Stream, cpal::Error>
        where
            D: FnMut(&mut Data, &OutputCallbackInfo) + Send + 'static,
            E: FnMut(cpal::Error) + Send + 'static,
        {
            self.state.record("build");
            *self.state.config.lock().unwrap() = Some(config);
            *self.state.sample_format.lock().unwrap() = Some(sample_format);
            Ok(FakeStream {
                state: Arc::clone(&self.state),
            })
        }
    }

    fn supported_config(
        sample_format: SampleFormat,
        channels: u16,
        min_sample_rate: u32,
        max_sample_rate: u32,
        buffer_size: SupportedBufferSize,
    ) -> SupportedStreamConfigRange {
        SupportedStreamConfigRange::new(
            channels,
            min_sample_rate,
            max_sample_rate,
            buffer_size,
            sample_format,
        )
    }

    fn fake_device(
        supported: SupportedStreamConfigRange,
        faults: FakeFaults,
    ) -> (cpal::Device, Arc<FakeStreamState>) {
        let state = Arc::new(FakeStreamState {
            faults,
            events: Mutex::new(Vec::new()),
            config: Mutex::new(None),
            sample_format: Mutex::new(None),
        });
        let device = FakeDevice {
            supported,
            state: Arc::clone(&state),
        };
        let device = cpal::Device::from(cpal::platform::CustomDevice::from_device(device));
        (device, state)
    }

    fn valid_fake_device(faults: FakeFaults) -> (cpal::Device, Arc<FakeStreamState>) {
        fake_device(
            supported_config(
                SampleFormat::F32,
                2,
                48_000,
                48_000,
                SupportedBufferSize::Range { min: 64, max: 256 },
            ),
            faults,
        )
    }

    fn compile_shared(source: &str) -> Arc<ExecutableProgram> {
        Arc::new(
            crate::compile_executable(source, crate::RenderConfig::default())
                .expect("the default render config is valid")
                .result
                .expect("the realtime test source must compile"),
        )
    }

    fn config(program: &ExecutableProgram, block_size: usize) -> EngineConfig {
        EngineConfig {
            sample_rate: program.as_compiled().config.sample_rate,
            block_size,
            ..EngineConfig::default()
        }
    }

    fn device_for_program(
        device: cpal::Device,
        program: &ExecutableProgram,
    ) -> Result<RealtimeDevice, RealtimeError> {
        RealtimeDevice::from_device(device, "fake".to_owned(), program, config(program, 128))
    }

    #[test]
    fn spec_5_8_2_fake_negotiation_checks_exact_config_and_buffer_boundaries() {
        let program = compile_shared("let out = stereo(0.5, -0.25); render 1ms;");
        for buffer_size in [
            SupportedBufferSize::Range { min: 128, max: 128 },
            SupportedBufferSize::Range { min: 128, max: 256 },
            SupportedBufferSize::Range { min: 64, max: 128 },
        ] {
            let (device, _) = fake_device(
                supported_config(SampleFormat::F32, 2, 48_000, 48_000, buffer_size),
                FakeFaults::default(),
            );
            let device = device_for_program(device, &program).expect("boundary must be accepted");
            assert_eq!(device.name, "fake device");
            assert_eq!(device.backend, "fake");
            assert_eq!(
                device.config,
                StreamConfig {
                    channels: 2,
                    sample_rate: 48_000,
                    buffer_size: cpal::BufferSize::Fixed(128),
                }
            );
        }

        for supported in [
            supported_config(
                SampleFormat::I16,
                2,
                48_000,
                48_000,
                SupportedBufferSize::Range { min: 64, max: 256 },
            ),
            supported_config(
                SampleFormat::F32,
                1,
                48_000,
                48_000,
                SupportedBufferSize::Range { min: 64, max: 256 },
            ),
            supported_config(
                SampleFormat::F32,
                2,
                44_100,
                44_100,
                SupportedBufferSize::Range { min: 64, max: 256 },
            ),
            supported_config(
                SampleFormat::F32,
                2,
                48_000,
                48_000,
                SupportedBufferSize::Unknown,
            ),
            supported_config(
                SampleFormat::F32,
                2,
                48_000,
                48_000,
                SupportedBufferSize::Range { min: 129, max: 256 },
            ),
            supported_config(
                SampleFormat::F32,
                2,
                48_000,
                48_000,
                SupportedBufferSize::Range { min: 64, max: 127 },
            ),
        ] {
            let (device, _) = fake_device(supported, FakeFaults::default());
            let error = match device_for_program(device, &program) {
                Err(error) => error,
                Ok(_) => panic!("unsupported configuration must be rejected"),
            };
            match error {
                RealtimeError::UnsupportedConfiguration {
                    sample_rate,
                    channels,
                    block_size,
                } => {
                    assert_eq!(sample_rate, 48_000);
                    assert_eq!(channels, 2);
                    assert_eq!(block_size, 128);
                }
                other => panic!("unexpected negotiation error: {other:?}"),
            }
        }
    }

    #[test]
    fn spec_5_8_2_start_rejects_configuration_mismatch_before_stream_build() {
        let program = compile_shared("let out = stereo(0.5, -0.25); render 1ms;");
        let (device, state) = valid_fake_device(FakeFaults::default());
        for mismatched in [
            EngineConfig {
                sample_rate: 44_100,
                ..config(&program, 128)
            },
            config(&program, 64),
        ] {
            let device = device_for_program(device.clone(), &program).unwrap();
            let result = device.start(&program, mismatched, Arc::new(AtomicBool::new(false)));
            assert!(matches!(result, Err(RealtimeError::ConfigurationMismatch)));
        }
        assert_eq!(state.events(), Vec::<&'static str>::new());
    }

    #[test]
    fn spec_5_8_2_buffer_size_error_stops_start_before_play_and_drops_stream() {
        let program = compile_shared("let out = stereo(0.5, -0.25); render 1ms;");
        let (device, state) = valid_fake_device(FakeFaults {
            buffer_size: Some(ErrorKind::BackendError),
            ..FakeFaults::default()
        });
        let result = device_for_program(device, &program).unwrap().start(
            &program,
            config(&program, 128),
            Arc::new(AtomicBool::new(false)),
        );
        match result {
            Err(RealtimeError::Backend { operation, error }) => {
                assert_eq!(operation, "could not query negotiated output buffer size");
                assert_eq!(error.kind(), ErrorKind::BackendError);
            }
            Err(other) => panic!("unexpected start error: {other:?}"),
            Ok(_) => panic!("buffer-size query failure must reject stream start"),
        }
        assert_eq!(state.events(), ["build", "buffer_size", "drop"]);
        assert_eq!(
            *state.config.lock().unwrap(),
            Some(StreamConfig {
                channels: 2,
                sample_rate: 48_000,
                buffer_size: cpal::BufferSize::Fixed(128),
            })
        );
        assert_eq!(
            *state.sample_format.lock().unwrap(),
            Some(SampleFormat::F32)
        );
    }

    #[test]
    fn spec_5_8_2_pause_error_is_reported_after_drop() {
        let program = compile_shared("let out = stereo(0.5, -0.25); render 1ms;");
        let (device, state) = valid_fake_device(FakeFaults {
            pause: Some(ErrorKind::DeviceNotAvailable),
            ..FakeFaults::default()
        });
        let stream = device_for_program(device, &program)
            .unwrap()
            .start(
                &program,
                config(&program, 128),
                Arc::new(AtomicBool::new(false)),
            )
            .expect("the fake stream must start");
        let report = stream.stop();
        assert_eq!(
            report.pause_error.map(|error| error.kind()),
            Some(ErrorKind::DeviceNotAvailable)
        );
        assert_eq!(report.negotiated_block_size, Some(128));
        assert_eq!(report.device, "fake device");
        assert_eq!(report.backend, "fake");
        assert_eq!(report.sample_rate, 48_000);
        assert_eq!(report.channels, 2);
        assert_eq!(report.requested_block_size, 128);
        assert_eq!(report.stats, CallbackStats::default());
        assert!(report.callback_error.is_none());
        assert!(!report.fatal_stream_error);
        assert!(report.stream_error.is_none());
        assert_eq!(
            state.events(),
            ["build", "buffer_size", "play", "pause", "drop"]
        );
    }

    #[test]
    fn spec_7_12_fake_stream_restart_repeats_clean_pause_drop_lifecycle() {
        let program = compile_shared("let out = stereo(0.5, -0.25); render 1ms;");
        let (device, state) = valid_fake_device(FakeFaults::default());
        for _ in 0..2 {
            let stream = device_for_program(device.clone(), &program)
                .unwrap()
                .start(
                    &program,
                    config(&program, 128),
                    Arc::new(AtomicBool::new(false)),
                )
                .expect("the fake stream must restart");
            let report = stream.stop();
            assert!(report.pause_error.is_none());
            assert_eq!(report.negotiated_block_size, Some(128));
            assert_eq!(report.stats, CallbackStats::default());
        }
        assert_eq!(
            state.events(),
            [
                "build",
                "buffer_size",
                "play",
                "pause",
                "drop",
                "build",
                "buffer_size",
                "play",
                "pause",
                "drop",
            ]
        );
    }
}
