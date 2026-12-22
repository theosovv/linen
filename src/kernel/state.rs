use std::{error::Error, fmt};

use crate::{
    bytecode::{BytecodeSequence, FeedbackInitial, StateId, StoreValueType},
    dsp::{Delay, Feedback, Phase, WideFeedback, WordFeedback},
    event::{EventConfig, EventConfigError, EventError, EventScalar, EventState},
    ir::StateGroupId,
    vm::{VmConfig, VmConfigError},
};

use super::{
    FrameKernelIr, KernelOp, KernelVerifyError, OperationId, ScalarType, ScalarValue,
    StateDescriptor, ValueId, verify,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum KernelCreateError {
    InvalidConfiguration(VmConfigError),
    InvalidKernel(KernelVerifyError),
    SizeOverflow,
    DelayMemoryLimit { requested: usize, limit: usize },
    KernelMemoryLimit { requested: usize, limit: usize },
    EventMemoryLimit { requested: usize, limit: usize },
    EventConfiguration(EventConfigError),
}

impl fmt::Display for KernelCreateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfiguration(error) => error.fmt(formatter),
            Self::InvalidKernel(error) => error.fmt(formatter),
            Self::SizeOverflow => formatter.write_str("kernel buffer sizes overflow usize"),
            Self::DelayMemoryLimit { requested, limit } => write!(
                formatter,
                "kernel delay buffers require {requested} bytes, exceeding the configured limit {limit}"
            ),
            Self::KernelMemoryLimit { requested, limit } => write!(
                formatter,
                "kernel working memory requires {requested} bytes, exceeding the configured limit {limit}"
            ),
            Self::EventMemoryLimit { requested, limit } => write!(
                formatter,
                "event working memory requires {requested} bytes, exceeding the configured limit {limit}"
            ),
            Self::EventConfiguration(error) => error.fmt(formatter),
        }
    }
}

impl Error for KernelCreateError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidConfiguration(error) => Some(error),
            Self::InvalidKernel(error) => Some(error),
            Self::EventConfiguration(error) => Some(error),
            Self::SizeOverflow
            | Self::DelayMemoryLimit { .. }
            | Self::KernelMemoryLimit { .. }
            | Self::EventMemoryLimit { .. } => None,
        }
    }
}

impl From<VmConfigError> for KernelCreateError {
    fn from(error: VmConfigError) -> Self {
        Self::InvalidConfiguration(error)
    }
}

impl From<KernelVerifyError> for KernelCreateError {
    fn from(error: KernelVerifyError) -> Self {
        Self::InvalidKernel(error)
    }
}

impl From<EventConfigError> for KernelCreateError {
    fn from(error: EventConfigError) -> Self {
        Self::EventConfiguration(error)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct KernelMemoryRequirements {
    pub working_bytes: usize,
    pub delay_bytes: usize,
}

impl KernelMemoryRequirements {
    pub fn for_ir(ir: &FrameKernelIr, config: VmConfig) -> Result<Self, KernelCreateError> {
        config.validate()?;
        verify(ir)?;
        Self::verified(ir, config)
    }

    fn verified(ir: &FrameKernelIr, config: VmConfig) -> Result<Self, KernelCreateError> {
        let event_memory_bytes =
            super::kernel_event_memory_budget(ir).ok_or(KernelCreateError::SizeOverflow)?;
        let values_bytes = [
            (ir.value_counts.f32_values, size_of::<f32>()),
            (ir.value_counts.f64_values, size_of::<f64>()),
            (ir.value_counts.u64_values, size_of::<u64>()),
            (ir.value_counts.bool_values, size_of::<bool>()),
        ]
        .into_iter()
        .try_fold(0_usize, |total, (count, size)| {
            let bytes = checked_bytes(count, size)?;
            total
                .checked_add(bytes)
                .ok_or(KernelCreateError::SizeOverflow)
        })?;
        let state_payload = checked_bytes(ir.states.len(), size_of::<KernelNodeState>())?;
        let output_values = config
            .block_size
            .checked_mul(ir.output.channels())
            .ok_or(KernelCreateError::SizeOverflow)?;
        let output_bytes = checked_bytes(output_values, size_of::<f32>())?;
        let mut group_headers = 0_usize;
        let mut group_payloads = 0_usize;
        let mut delay_bytes = 0_usize;
        for state in &ir.states {
            if let StateDescriptor::Delay { frames } = state {
                delay_bytes = delay_bytes
                    .checked_add(checked_bytes(*frames, size_of::<f32>())?)
                    .ok_or(KernelCreateError::SizeOverflow)?;
            }
        }
        for block in &ir.blocks {
            for operation in &block.operations {
                if let KernelOp::FeedbackGroupCommit {
                    fields, outputs, ..
                } = &operation.kind
                {
                    group_headers = group_headers
                        .checked_add(size_of::<GroupScratch>())
                        .ok_or(KernelCreateError::SizeOverflow)?;
                    let values = fields
                        .len()
                        .checked_add(outputs.len())
                        .ok_or(KernelCreateError::SizeOverflow)?;
                    let value_bytes = checked_bytes(values, size_of::<ScalarValue>())?;
                    let state_bytes = checked_bytes(fields.len(), size_of::<StateId>())?;
                    let payload = value_bytes
                        .checked_add(state_bytes)
                        .ok_or(KernelCreateError::SizeOverflow)?;
                    group_payloads = group_payloads
                        .checked_add(payload)
                        .ok_or(KernelCreateError::SizeOverflow)?;
                }
            }
        }
        if event_memory_bytes > config.max_event_memory_bytes {
            return Err(KernelCreateError::EventMemoryLimit {
                requested: event_memory_bytes,
                limit: config.max_event_memory_bytes,
            });
        }
        let store_headers = checked_bytes(ir.stores.len(), size_of::<Vec<ScalarValue>>())?;
        let store_checkpoint_headers =
            checked_bytes(ir.stores.len(), size_of::<Vec<ScalarValue>>())?;
        let store_checkpoint_touched = checked_bytes(ir.stores.len(), size_of::<bool>())?;
        let sequence_headers = checked_bytes(ir.sequences.len(), size_of::<Vec<ScalarValue>>())?;
        let working_bytes = [
            size_of::<KernelState>(),
            values_bytes,
            state_payload,
            output_bytes,
            group_headers,
            group_payloads,
            store_headers,
            store_checkpoint_headers,
            store_checkpoint_touched,
            sequence_headers,
            event_memory_bytes,
        ]
        .into_iter()
        .try_fold(0_usize, |total, bytes| {
            total
                .checked_add(bytes)
                .ok_or(KernelCreateError::SizeOverflow)
        })?;
        Ok(Self {
            working_bytes,
            delay_bytes,
        })
    }
}

fn checked_bytes(count: usize, size: usize) -> Result<usize, KernelCreateError> {
    let bytes = count
        .checked_mul(size)
        .ok_or(KernelCreateError::SizeOverflow)?;
    if bytes > isize::MAX as usize {
        return Err(KernelCreateError::SizeOverflow);
    }
    Ok(bytes)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KernelRuntimeError {
    Poisoned,
    BlockTooLarge {
        requested: usize,
        maximum: usize,
    },
    InvalidInterleavedBlock {
        length: usize,
    },
    NonFiniteFrequency {
        operation: OperationId,
        state: StateId,
        sample_index: u64,
    },
    NonFiniteValue {
        operation: OperationId,
        sample_index: u64,
    },
    NonFinitePosition {
        operation: OperationId,
        sample_index: u64,
    },
    NonFiniteState {
        operation: OperationId,
        state: StateId,
        sample_index: u64,
    },
    NonFiniteOutput {
        sample_index: u64,
    },
    SampleIndexOverflow,
    CheckFailed {
        operation: OperationId,
        sample_index: u64,
    },
    BoundsCheckFailed {
        operation: OperationId,
        store: Option<usize>,
        capacity: u64,
        index: u64,
        sample_index: u64,
    },
    Event(EventError),
}

impl fmt::Display for KernelRuntimeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "kernel execution failed: {self:?}")
    }
}

impl Error for KernelRuntimeError {}

#[derive(Clone, Debug)]
enum KernelNodeState {
    Phase(Phase),
    Delay(Delay),
    Feedback(Feedback),
    WideFeedback(WideFeedback),
    WordFeedback(WordFeedback),
}

impl KernelNodeState {
    fn reset(&mut self) {
        match self {
            Self::Phase(state) => state.reset(),
            Self::Delay(state) => state.reset(),
            Self::Feedback(state) => state.reset(),
            Self::WideFeedback(state) => state.reset(),
            Self::WordFeedback(state) => state.reset(),
        }
    }

    fn initial_value(&self) -> ScalarValue {
        match self {
            Self::Feedback(state) => ScalarValue::F32(state.read()),
            Self::WideFeedback(state) => ScalarValue::F64(state.current()),
            Self::WordFeedback(state) => ScalarValue::U64(state.current()),
            Self::Phase(_) | Self::Delay(_) => {
                panic!("phase and delay do not have feedback values")
            }
        }
    }
}

#[derive(Clone, Debug)]
struct GroupScratch {
    outputs: Vec<ScalarValue>,
    fields: Vec<ScalarValue>,
    states: Vec<StateId>,
}

impl GroupScratch {
    fn zero(&mut self) {
        for value in self.outputs.iter_mut().chain(self.fields.iter_mut()) {
            *value = zero_value(value.ty());
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StoreOperation {
    pub operation: OperationId,
    pub store: usize,
    pub index: u64,
    pub capacity: u64,
    pub leaves_per_element: usize,
    pub sample_index: u64,
}

#[derive(Clone, Debug)]
pub struct KernelState {
    pub(super) config: VmConfig,
    f32_values: Vec<f32>,
    f64_values: Vec<f64>,
    u64_values: Vec<u64>,
    bool_values: Vec<bool>,
    states: Vec<KernelNodeState>,
    store_initials: Vec<Vec<ScalarValue>>,
    stores: Vec<Vec<ScalarValue>>,
    store_checkpoints: Vec<Vec<ScalarValue>>,
    store_checkpoint_touched: Vec<bool>,
    sequences: Vec<Vec<ScalarValue>>,
    groups: Vec<GroupScratch>,
    pub(super) events: EventState,
    pub(super) output: Vec<f32>,
    pub(super) sample_index: u64,
    pub(super) poisoned: bool,
    memory: KernelMemoryRequirements,
}

impl KernelState {
    pub(super) fn new_with_event_config(
        ir: &FrameKernelIr,
        config: VmConfig,
        event_config: &EventConfig,
    ) -> Result<Self, KernelCreateError> {
        crate::event::validate_event_config(&ir.events, event_config)?;
        let memory = KernelMemoryRequirements::verified(ir, config)?;
        if memory.delay_bytes > config.max_delay_buffer_bytes {
            return Err(KernelCreateError::DelayMemoryLimit {
                requested: memory.delay_bytes,
                limit: config.max_delay_buffer_bytes,
            });
        }
        if memory.working_bytes > config.max_vm_memory_bytes {
            return Err(KernelCreateError::KernelMemoryLimit {
                requested: memory.working_bytes,
                limit: config.max_vm_memory_bytes,
            });
        }
        let states = ir
            .states
            .iter()
            .map(|state| match state {
                StateDescriptor::Phase => KernelNodeState::Phase(Phase::new()),
                StateDescriptor::Delay { frames } => KernelNodeState::Delay(Delay::new(*frames)),
                StateDescriptor::Feedback { initial } => match initial {
                    ScalarValue::F32(value) => KernelNodeState::Feedback(Feedback::new(*value)),
                    ScalarValue::F64(value) => {
                        KernelNodeState::WideFeedback(WideFeedback::new(*value))
                    }
                    ScalarValue::U64(value) => {
                        KernelNodeState::WordFeedback(WordFeedback::new(*value))
                    }
                    ScalarValue::Bool(_) => {
                        panic!("verified feedback state cannot contain Bool")
                    }
                },
            })
            .collect();
        let stores: Vec<Vec<ScalarValue>> = ir
            .stores
            .iter()
            .map(|store| {
                store
                    .initial
                    .iter()
                    .map(|initial| scalar_from_initial(*initial))
                    .collect()
            })
            .collect();
        let sequences = ir
            .sequences
            .iter()
            .map(sequence_values)
            .collect::<Result<Vec<_>, _>>()?;
        let group_count = ir
            .blocks
            .iter()
            .flat_map(|block| &block.operations)
            .filter_map(|operation| match operation.kind {
                KernelOp::FeedbackGroupCommit { group, .. } => Some(group.index() + 1),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        let mut groups = vec![None; group_count];
        for block in &ir.blocks {
            for operation in &block.operations {
                if let KernelOp::FeedbackGroupCommit {
                    group,
                    fields,
                    outputs,
                } = &operation.kind
                {
                    groups[group.index()] = Some(GroupScratch {
                        outputs: outputs.iter().map(|value| zero_value(value.ty())).collect(),
                        fields: fields
                            .iter()
                            .map(|field| zero_value(field.value.ty()))
                            .collect(),
                        states: fields.iter().map(|field| field.state).collect(),
                    });
                }
            }
        }
        let groups = groups
            .into_iter()
            .map(|group| group.expect("verified groups must be contiguous"))
            .collect();
        let events = EventState::new(&ir.events, &ir.emit_payloads, &ir.event_loops, event_config)?;
        Ok(Self {
            config,
            f32_values: vec![0.0; ir.value_counts.f32_values],
            f64_values: vec![0.0; ir.value_counts.f64_values],
            u64_values: vec![0; ir.value_counts.u64_values],
            bool_values: vec![false; ir.value_counts.bool_values],
            states,
            store_initials: stores.clone(),
            store_checkpoints: stores.clone(),
            store_checkpoint_touched: vec![false; stores.len()],
            stores,
            sequences,
            groups,
            events,
            output: vec![0.0; config.block_size * ir.output.channels()],
            sample_index: 0,
            poisoned: false,
            memory,
        })
    }

    pub const fn config(&self) -> VmConfig {
        self.config
    }

    pub const fn sample_index(&self) -> u64 {
        self.sample_index
    }

    pub const fn memory(&self) -> KernelMemoryRequirements {
        self.memory
    }

    pub const fn event_state(&self) -> &EventState {
        &self.events
    }

    pub fn event_state_mut(&mut self) -> &mut EventState {
        &mut self.events
    }

    pub fn reset(&mut self) {
        self.f32_values.fill(0.0);
        self.f64_values.fill(0.0);
        self.u64_values.fill(0);
        self.bool_values.fill(false);
        for state in &mut self.states {
            state.reset();
        }
        for group in &mut self.groups {
            group.zero();
        }
        for ((current, initial), checkpoint) in self
            .stores
            .iter_mut()
            .zip(&self.store_initials)
            .zip(&mut self.store_checkpoints)
        {
            current.clone_from_slice(initial);
            checkpoint.clone_from_slice(initial);
        }
        self.store_checkpoint_touched.fill(false);
        for value in self.sequences.iter_mut().flatten() {
            *value = zero_value(value.ty());
        }
        self.events.reset();
        self.output.fill(0.0);
        self.sample_index = 0;
        self.poisoned = false;
    }

    pub fn read_value(&self, value: ValueId) -> ScalarValue {
        match value.ty() {
            ScalarType::F32 => ScalarValue::F32(self.f32_values[value.index()]),
            ScalarType::F64 => ScalarValue::F64(self.f64_values[value.index()]),
            ScalarType::U64 => ScalarValue::U64(self.u64_values[value.index()]),
            ScalarType::Bool => ScalarValue::Bool(self.bool_values[value.index()]),
        }
    }

    pub fn write_value(&mut self, value: ValueId, source: ScalarValue) {
        match (value.ty(), source) {
            (ScalarType::F32, ScalarValue::F32(source)) => {
                self.f32_values[value.index()] = source;
            }
            (ScalarType::F64, ScalarValue::F64(source)) => {
                self.f64_values[value.index()] = source;
            }
            (ScalarType::U64, ScalarValue::U64(source)) => {
                self.u64_values[value.index()] = source;
            }
            (ScalarType::Bool, ScalarValue::Bool(source)) => {
                self.bool_values[value.index()] = source;
            }
            _ => panic!("verified kernel value types must match"),
        }
    }

    pub fn phase_next(
        &mut self,
        operation: OperationId,
        state: StateId,
        frequency: f32,
        sample_index: u64,
    ) -> Result<f64, KernelRuntimeError> {
        let KernelNodeState::Phase(phase) = &mut self.states[state.index()] else {
            panic!("verified phase state must match")
        };
        phase
            .next_sample(f64::from(frequency), self.config.sample_rate)
            .map_err(|_| KernelRuntimeError::NonFiniteFrequency {
                operation,
                state,
                sample_index,
            })
    }

    pub fn phase_next_with_reset(
        &mut self,
        operation: OperationId,
        state: StateId,
        reset: bool,
        frequency: f32,
        sample_index: u64,
    ) -> Result<f64, KernelRuntimeError> {
        let KernelNodeState::Phase(phase) = &mut self.states[state.index()] else {
            panic!("verified phase state must match")
        };
        phase
            .next_sample_with_reset(reset, f64::from(frequency), self.config.sample_rate)
            .map_err(|_| KernelRuntimeError::NonFiniteFrequency {
                operation,
                state,
                sample_index,
            })
    }

    pub fn phase_step(
        &self,
        operation: OperationId,
        frequency: f32,
        sample_index: u64,
    ) -> Result<f64, KernelRuntimeError> {
        if !frequency.is_finite() {
            return Err(KernelRuntimeError::NonFiniteValue {
                operation,
                sample_index,
            });
        }
        Ok(f64::from(frequency) / f64::from(self.config.sample_rate))
    }

    pub fn delay_next(
        &mut self,
        operation: OperationId,
        state: StateId,
        input: f32,
        sample_index: u64,
    ) -> Result<f32, KernelRuntimeError> {
        let KernelNodeState::Delay(delay) = &mut self.states[state.index()] else {
            panic!("verified delay state must match")
        };
        delay
            .next_sample(input)
            .map_err(|_| KernelRuntimeError::NonFiniteState {
                operation,
                state,
                sample_index,
            })
    }

    pub fn feedback_current(&self, state: StateId) -> ScalarValue {
        self.states[state.index()].initial_value()
    }

    pub fn feedback_write(
        &mut self,
        operation: OperationId,
        state: StateId,
        value: ScalarValue,
        sample_index: u64,
    ) -> Result<(), KernelRuntimeError> {
        let result = match (&mut self.states[state.index()], value) {
            (KernelNodeState::Feedback(feedback), ScalarValue::F32(value)) => feedback.write(value),
            (KernelNodeState::WideFeedback(feedback), ScalarValue::F64(value)) => {
                feedback.write(value)
            }
            (KernelNodeState::WordFeedback(feedback), ScalarValue::U64(value)) => {
                feedback.write(value);
                Ok(())
            }
            _ => panic!("verified feedback write must match its state"),
        };
        result.map_err(|_| KernelRuntimeError::NonFiniteState {
            operation,
            state,
            sample_index,
        })
    }

    pub fn set_group_output(&mut self, group: StateGroupId, index: usize, value: ScalarValue) {
        self.groups[group.index()].outputs[index] = value;
    }

    pub fn set_group_field(&mut self, group: StateGroupId, index: usize, value: ScalarValue) {
        self.groups[group.index()].fields[index] = value;
    }

    pub fn commit_group(
        &mut self,
        operation: OperationId,
        group: StateGroupId,
        sample_index: u64,
    ) -> Result<(), KernelRuntimeError> {
        let field_count = {
            let scratch = &self.groups[group.index()];
            let first_state = scratch.states[0];
            for output in &scratch.outputs {
                if !output.is_finite() {
                    return Err(KernelRuntimeError::NonFiniteState {
                        operation,
                        state: first_state,
                        sample_index,
                    });
                }
            }
            for (index, value) in scratch.fields.iter().enumerate() {
                if !value.is_finite() {
                    return Err(KernelRuntimeError::NonFiniteState {
                        operation,
                        state: scratch.states[index],
                        sample_index,
                    });
                }
            }
            scratch.fields.len()
        };
        for index in 0..field_count {
            let (value, state) = {
                let scratch = &self.groups[group.index()];
                (scratch.fields[index], scratch.states[index])
            };
            self.feedback_write(operation, state, value, sample_index)
                .expect("validated group values must commit");
        }
        Ok(())
    }

    pub fn begin_frame(&mut self) {
        self.store_checkpoint_touched.fill(false);
    }

    fn checkpoint_store(&mut self, store: usize) {
        if self.store_checkpoint_touched[store] {
            return;
        }
        self.store_checkpoints[store].clone_from_slice(&self.stores[store]);
        self.store_checkpoint_touched[store] = true;
    }

    pub fn rollback_stores(&mut self) {
        for (store, touched) in self.store_checkpoint_touched.iter().copied().enumerate() {
            if touched {
                self.stores[store].clone_from_slice(&self.store_checkpoints[store]);
            }
        }
        self.store_checkpoint_touched.fill(false);
    }

    pub fn store_get(
        &self,
        request: StoreOperation,
        leaf: usize,
    ) -> Result<ScalarValue, KernelRuntimeError> {
        if request.index >= request.capacity {
            return Err(KernelRuntimeError::BoundsCheckFailed {
                operation: request.operation,
                store: Some(request.store),
                capacity: request.capacity,
                index: request.index,
                sample_index: request.sample_index,
            });
        }
        let position = request.index as usize * request.leaves_per_element + leaf;
        Ok(self.stores[request.store][position])
    }

    pub fn store_set(
        &mut self,
        request: StoreOperation,
        leaf: usize,
        value: ScalarValue,
    ) -> Result<(), KernelRuntimeError> {
        self.checkpoint_store(request.store);
        if request.index >= request.capacity {
            return Err(KernelRuntimeError::BoundsCheckFailed {
                operation: request.operation,
                store: Some(request.store),
                capacity: request.capacity,
                index: request.index,
                sample_index: request.sample_index,
            });
        }
        let position = request.index as usize * request.leaves_per_element + leaf;
        self.stores[request.store][position] = value;
        Ok(())
    }

    pub fn seq_get(
        &self,
        request: StoreOperation,
        leaf: usize,
    ) -> Result<ScalarValue, KernelRuntimeError> {
        if request.index >= request.capacity {
            return Err(KernelRuntimeError::BoundsCheckFailed {
                operation: request.operation,
                store: None,
                capacity: request.capacity,
                index: request.index,
                sample_index: request.sample_index,
            });
        }
        let position = request.index as usize * request.leaves_per_element + leaf;
        Ok(self.sequences[request.store][position])
    }

    pub fn seq_set(
        &mut self,
        request: StoreOperation,
        leaf: usize,
        value: ScalarValue,
    ) -> Result<(), KernelRuntimeError> {
        if request.index >= request.capacity {
            return Err(KernelRuntimeError::BoundsCheckFailed {
                operation: request.operation,
                store: None,
                capacity: request.capacity,
                index: request.index,
                sample_index: request.sample_index,
            });
        }
        let position = request.index as usize * request.leaves_per_element + leaf;
        self.sequences[request.store][position] = value;
        Ok(())
    }

    pub fn write_output(
        &mut self,
        frame: usize,
        left: f32,
        right: Option<f32>,
        sample_index: u64,
    ) -> Result<(), KernelRuntimeError> {
        if !left.is_finite() || right.is_some_and(|value| !value.is_finite()) {
            return Err(KernelRuntimeError::NonFiniteOutput { sample_index });
        }
        match right {
            Some(right) => {
                self.output[frame * 2] = left;
                self.output[frame * 2 + 1] = right;
            }
            None => self.output[frame] = left,
        }
        Ok(())
    }
}

fn sequence_values(descriptor: &BytecodeSequence) -> Result<Vec<ScalarValue>, KernelCreateError> {
    let capacity =
        usize::try_from(descriptor.capacity).map_err(|_| KernelCreateError::SizeOverflow)?;
    let length = capacity
        .checked_mul(descriptor.leaves_per_element)
        .ok_or(KernelCreateError::SizeOverflow)?;
    let mut values = Vec::with_capacity(length);
    for _ in 0..capacity {
        for ty in &descriptor.leaf_types {
            let ty = match ty {
                StoreValueType::Audio => ScalarType::F32,
                StoreValueType::Wide => ScalarType::F64,
                StoreValueType::Word => ScalarType::U64,
                StoreValueType::Predicate => ScalarType::Bool,
            };
            values.push(zero_value(ty));
        }
    }
    Ok(values)
}

fn scalar_from_initial(initial: FeedbackInitial) -> ScalarValue {
    match initial {
        FeedbackInitial::Audio(value) => ScalarValue::F32(value),
        FeedbackInitial::Wide(value) => ScalarValue::F64(value),
        FeedbackInitial::Word(value) => ScalarValue::U64(value),
        FeedbackInitial::Predicate(value) => ScalarValue::Bool(value),
    }
}

pub fn event_to_scalar(value: EventScalar) -> ScalarValue {
    match value {
        EventScalar::Sig(value) => ScalarValue::F32(f32::from_bits(value)),
        EventScalar::Sig64(value) => ScalarValue::F64(f64::from_bits(value)),
        EventScalar::U64(value) => ScalarValue::U64(value),
        EventScalar::Bool(value) => ScalarValue::Bool(value),
    }
}

pub fn scalar_to_event(value: ScalarValue) -> EventScalar {
    match value {
        ScalarValue::F32(value) => EventScalar::sig(value),
        ScalarValue::F64(value) => EventScalar::sig64(value),
        ScalarValue::U64(value) => EventScalar::U64(value),
        ScalarValue::Bool(value) => EventScalar::Bool(value),
    }
}

fn zero_value(ty: ScalarType) -> ScalarValue {
    match ty {
        ScalarType::F32 => ScalarValue::F32(0.0),
        ScalarType::F64 => ScalarValue::F64(0.0),
        ScalarType::U64 => ScalarValue::U64(0),
        ScalarType::Bool => ScalarValue::Bool(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RenderConfig, compile};

    #[test]
    fn spec_4_11_kernel_store_checkpoint_restores_only_failed_frame() {
        let source = "let bank: Store<Sig, 1> = store_from_seq([0.1]);\nlet out = store_get(bank, u64(0));\nrender 0.125ms;";
        let program = compile(source, RenderConfig::default())
            .unwrap()
            .result
            .expect("kernel Store source must compile");
        let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
        let descriptor = ir.stores[0].clone();
        let mut state =
            KernelState::new_with_event_config(&ir, VmConfig::default(), &EventConfig::default())
                .unwrap();
        let operation = OperationId::new(0);
        state.begin_frame();
        state
            .store_set(
                StoreOperation {
                    operation,
                    store: 0,
                    index: 0,
                    capacity: descriptor.capacity,
                    leaves_per_element: descriptor.leaves_per_element,
                    sample_index: 0,
                },
                0,
                ScalarValue::F32(1.0),
            )
            .unwrap();
        state.begin_frame();
        state
            .store_set(
                StoreOperation {
                    operation,
                    store: 0,
                    index: 0,
                    capacity: descriptor.capacity,
                    leaves_per_element: descriptor.leaves_per_element,
                    sample_index: 1,
                },
                0,
                ScalarValue::F32(2.0),
            )
            .unwrap();
        state.rollback_stores();
        assert!(matches!(state.stores[0][0], ScalarValue::F32(value) if value == 1.0));
    }
}
