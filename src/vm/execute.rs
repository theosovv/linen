use std::{error::Error, fmt, sync::Arc};

use crate::{
    bytecode::{
        self, BinaryOp, Bytecode, BytecodeSequence, BytecodeVerifyError, ControlBlock,
        FeedbackInitial, FeedbackOperand, GroupOperand, Instruction, LazyBlock, MinMaxOp, Operand,
        OutputLayout, StateId, StoreValueType, UnaryMathOp,
    },
    dsp::{Delay, Feedback, Phase, WideFeedback, WordFeedback},
    event::{
        EventConfig, EventConfigError, EventError, EventScalar, EventState, OfflineEventInput,
    },
    ir::{CompareOp, WordOp},
};

use super::{VmConfig, VmConfigError, state::NodeState};

pub(crate) trait SharedBytecode: fmt::Debug + Send + Sync {
    fn bytecode(&self) -> &Bytecode;
}

#[derive(Debug)]
enum BytecodeSource<'program> {
    Borrowed(&'program Bytecode),
    Shared(Arc<dyn SharedBytecode>),
}

impl BytecodeSource<'_> {
    fn get(&self) -> &Bytecode {
        match self {
            Self::Borrowed(program) => program,
            Self::Shared(program) => program.bytecode(),
        }
    }
}

#[derive(Debug)]
pub struct Vm<'program> {
    program: BytecodeSource<'program>,
    config: VmConfig,
    scalar_registers: Vec<f64>,
    audio_registers: Vec<Vec<f32>>,
    wide_registers: Vec<Vec<f64>>,
    word_registers: Vec<Vec<u64>>,
    predicate_registers: Vec<Vec<bool>>,
    stores: Vec<Vec<StoreValue>>,
    store_checkpoints: Vec<Vec<StoreValue>>,
    store_checkpoint_touched: Vec<bool>,
    sequences: Vec<Vec<StoreValue>>,
    states: Vec<Option<NodeState>>,
    events: EventState,
    sample_index: u64,
    poisoned: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VmCreateError {
    InvalidConfiguration(VmConfigError),
    InvalidBytecode(BytecodeVerifyError),
    SizeOverflow,
    DelayMemoryLimit { requested: usize, limit: usize },
    VmMemoryLimit { requested: usize, limit: usize },
    EventMemoryLimit { requested: usize, limit: usize },
    EventConfiguration(EventConfigError),
}

impl fmt::Display for VmCreateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfiguration(error) => error.fmt(formatter),
            Self::InvalidBytecode(error) => error.fmt(formatter),
            Self::SizeOverflow => formatter.write_str("VM buffer sizes overflow usize"),
            Self::DelayMemoryLimit { requested, limit } => write!(
                formatter,
                "delay buffers require {requested} bytes, exceeding the configured limit {limit}"
            ),
            Self::VmMemoryLimit { requested, limit } => write!(
                formatter,
                "VM working memory requires {requested} bytes, exceeding the configured limit {limit}"
            ),
            Self::EventMemoryLimit { requested, limit } => write!(
                formatter,
                "event working memory requires {requested} bytes, exceeding the configured limit {limit}"
            ),
            Self::EventConfiguration(error) => error.fmt(formatter),
        }
    }
}

impl Error for VmCreateError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidConfiguration(error) => Some(error),
            Self::InvalidBytecode(error) => Some(error),
            Self::EventConfiguration(error) => Some(error),
            Self::SizeOverflow
            | Self::DelayMemoryLimit { .. }
            | Self::VmMemoryLimit { .. }
            | Self::EventMemoryLimit { .. } => None,
        }
    }
}

impl From<VmConfigError> for VmCreateError {
    fn from(error: VmConfigError) -> Self {
        Self::InvalidConfiguration(error)
    }
}

impl From<BytecodeVerifyError> for VmCreateError {
    fn from(error: BytecodeVerifyError) -> Self {
        Self::InvalidBytecode(error)
    }
}

impl From<EventConfigError> for VmCreateError {
    fn from(error: EventConfigError) -> Self {
        Self::EventConfiguration(error)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VmRuntimeError {
    Poisoned,
    BlockTooLarge {
        requested: usize,
        maximum: usize,
    },
    InvalidInterleavedBlock {
        length: usize,
    },
    NonFiniteFrequency {
        instruction: usize,
        state: StateId,
        sample_index: u64,
    },
    NonFinitePosition {
        instruction: usize,
        sample_index: u64,
    },
    NonFiniteValue {
        instruction: usize,
        sample_index: u64,
    },
    NonFiniteState {
        instruction: usize,
        state: StateId,
        sample_index: u64,
    },
    NonFiniteOutput {
        sample_index: u64,
    },
    SampleIndexOverflow,
    CheckFailed {
        instruction: usize,
        sample_index: u64,
    },
    BoundsCheckFailed {
        instruction: usize,
        store: Option<usize>,
        capacity: u64,
        index: u64,
        sample_index: u64,
    },
    Event(EventError),
}

impl fmt::Display for VmRuntimeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "VM execution failed: {self:?}")
    }
}

impl Error for VmRuntimeError {}

fn operand_at(
    operand: Operand,
    sample_offset: usize,
    scalar_registers: &[f64],
    audio_registers: &[Vec<f32>],
) -> f32 {
    match operand {
        Operand::Scalar(register) => scalar_registers[register.index()] as f32,
        Operand::Audio(register) => audio_registers[register.index()][sample_offset],
    }
}

#[derive(Clone, Copy, Debug)]
enum StoreValue {
    Audio(f32),
    Wide(f64),
    Word(u64),
    Predicate(bool),
}

impl StoreValue {
    fn zero(ty: StoreValueType) -> Self {
        match ty {
            StoreValueType::Audio => Self::Audio(0.0),
            StoreValueType::Wide => Self::Wide(0.0),
            StoreValueType::Word => Self::Word(0),
            StoreValueType::Predicate => Self::Predicate(false),
        }
    }

    fn zeroed(&mut self) {
        *self = match self {
            Self::Audio(_) => Self::Audio(0.0),
            Self::Wide(_) => Self::Wide(0.0),
            Self::Word(_) => Self::Word(0),
            Self::Predicate(_) => Self::Predicate(false),
        };
    }

    fn from_initial(initial: FeedbackInitial) -> Self {
        match initial {
            FeedbackInitial::Audio(value) => Self::Audio(value),
            FeedbackInitial::Wide(value) => Self::Wide(value),
            FeedbackInitial::Word(value) => Self::Word(value),
            FeedbackInitial::Predicate(value) => Self::Predicate(value),
        }
    }

    fn from_feedback(value: GroupValue) -> Self {
        match value {
            GroupValue::Audio(value) => Self::Audio(value),
            GroupValue::Wide(value) => Self::Wide(value),
            GroupValue::Word(value) => Self::Word(value),
            GroupValue::Predicate(value) => Self::Predicate(value),
            GroupValue::Scalar(_) => panic!("Store values never use compile-time scalar registers"),
        }
    }
}

#[derive(Clone, Copy)]
enum GroupValue {
    Scalar(f64),
    Audio(f32),
    Wide(f64),
    Word(u64),
    Predicate(bool),
}

fn event_group_value(value: EventScalar) -> GroupValue {
    match value {
        EventScalar::Sig(value) => GroupValue::Audio(f32::from_bits(value)),
        EventScalar::Sig64(value) => GroupValue::Wide(f64::from_bits(value)),
        EventScalar::U64(value) => GroupValue::Word(value),
        EventScalar::Bool(value) => GroupValue::Predicate(value),
    }
}

fn group_event_value(value: GroupValue) -> EventScalar {
    match value {
        GroupValue::Scalar(value) => EventScalar::sig(value as f32),
        GroupValue::Audio(value) => EventScalar::sig(value),
        GroupValue::Wide(value) => EventScalar::sig64(value),
        GroupValue::Word(value) => EventScalar::U64(value),
        GroupValue::Predicate(value) => EventScalar::Bool(value),
    }
}

struct LazyRuntime<'a> {
    scalar_registers: &'a mut [f64],
    audio_registers: &'a mut [Vec<f32>],
    wide_registers: &'a mut [Vec<f64>],
    word_registers: &'a mut [Vec<u64>],
    predicate_registers: &'a mut [Vec<bool>],
    sample_rate: u32,
}

struct ExecutionRuntime<'a> {
    scalar_registers: &'a mut [f64],
    audio_registers: &'a mut [Vec<f32>],
    wide_registers: &'a mut [Vec<f64>],
    word_registers: &'a mut [Vec<u64>],
    predicate_registers: &'a mut [Vec<bool>],
    stores: &'a mut [Vec<StoreValue>],
    store_checkpoints: &'a mut [Vec<StoreValue>],
    store_checkpoint_touched: &'a mut [bool],
    sequences: &'a mut [Vec<StoreValue>],
    states: &'a mut [Option<NodeState>],
    events: &'a mut EventState,
    config: VmConfig,
}

fn execution_group_read(
    runtime: &ExecutionRuntime<'_>,
    operand: GroupOperand,
    sample_offset: usize,
) -> GroupValue {
    match operand {
        GroupOperand::Scalar(register) => {
            GroupValue::Scalar(runtime.scalar_registers[register.index()])
        }
        GroupOperand::Audio(register) => {
            GroupValue::Audio(runtime.audio_registers[register.index()][sample_offset])
        }
        GroupOperand::Wide(register) => {
            GroupValue::Wide(runtime.wide_registers[register.index()][sample_offset])
        }
        GroupOperand::Word(register) => {
            GroupValue::Word(runtime.word_registers[register.index()][sample_offset])
        }
        GroupOperand::Predicate(register) => {
            GroupValue::Predicate(runtime.predicate_registers[register.index()][sample_offset])
        }
    }
}

fn execution_group_write(
    runtime: &mut ExecutionRuntime<'_>,
    operand: GroupOperand,
    sample_offset: usize,
    value: GroupValue,
) {
    match (operand, value) {
        (GroupOperand::Scalar(register), GroupValue::Scalar(value)) => {
            runtime.scalar_registers[register.index()] = value;
        }
        (GroupOperand::Audio(register), GroupValue::Audio(value)) => {
            runtime.audio_registers[register.index()][sample_offset] = value;
        }
        (GroupOperand::Wide(register), GroupValue::Wide(value)) => {
            runtime.wide_registers[register.index()][sample_offset] = value;
        }
        (GroupOperand::Word(register), GroupValue::Word(value)) => {
            runtime.word_registers[register.index()][sample_offset] = value;
        }
        (GroupOperand::Predicate(register), GroupValue::Predicate(value)) => {
            runtime.predicate_registers[register.index()][sample_offset] = value;
        }
        _ => panic!("verified control value types must match"),
    }
}

fn execution_feedback_read(
    runtime: &ExecutionRuntime<'_>,
    operand: FeedbackOperand,
    sample_offset: usize,
) -> GroupValue {
    match operand {
        FeedbackOperand::Audio(operand) => GroupValue::Audio(operand_at(
            operand,
            sample_offset,
            runtime.scalar_registers,
            runtime.audio_registers,
        )),
        FeedbackOperand::Wide(register) => {
            execution_group_read(runtime, GroupOperand::Wide(register), sample_offset)
        }
        FeedbackOperand::Word(register) => {
            execution_group_read(runtime, GroupOperand::Word(register), sample_offset)
        }
        FeedbackOperand::Predicate(register) => {
            execution_group_read(runtime, GroupOperand::Predicate(register), sample_offset)
        }
    }
}

fn store_group_value(value: StoreValue) -> GroupValue {
    match value {
        StoreValue::Audio(value) => GroupValue::Audio(value),
        StoreValue::Wide(value) => GroupValue::Wide(value),
        StoreValue::Word(value) => GroupValue::Word(value),
        StoreValue::Predicate(value) => GroupValue::Predicate(value),
    }
}

fn group_read(
    runtime: &LazyRuntime<'_>,
    operand: GroupOperand,
    sample_offset: usize,
) -> GroupValue {
    match operand {
        GroupOperand::Scalar(register) => {
            GroupValue::Scalar(runtime.scalar_registers[register.index()])
        }
        GroupOperand::Audio(register) => {
            GroupValue::Audio(runtime.audio_registers[register.index()][sample_offset])
        }
        GroupOperand::Wide(register) => {
            GroupValue::Wide(runtime.wide_registers[register.index()][sample_offset])
        }
        GroupOperand::Word(register) => {
            GroupValue::Word(runtime.word_registers[register.index()][sample_offset])
        }
        GroupOperand::Predicate(register) => {
            GroupValue::Predicate(runtime.predicate_registers[register.index()][sample_offset])
        }
    }
}

fn feedback_read(
    runtime: &LazyRuntime<'_>,
    operand: FeedbackOperand,
    sample_offset: usize,
) -> GroupValue {
    match operand {
        FeedbackOperand::Audio(operand) => GroupValue::Audio(operand_at(
            operand,
            sample_offset,
            runtime.scalar_registers,
            runtime.audio_registers,
        )),
        FeedbackOperand::Wide(register) => {
            group_read(runtime, GroupOperand::Wide(register), sample_offset)
        }
        FeedbackOperand::Word(register) => {
            group_read(runtime, GroupOperand::Word(register), sample_offset)
        }
        FeedbackOperand::Predicate(register) => {
            group_read(runtime, GroupOperand::Predicate(register), sample_offset)
        }
    }
}

fn group_value_is_nonfinite(value: GroupValue) -> bool {
    match value {
        GroupValue::Scalar(value) | GroupValue::Wide(value) => !value.is_finite(),
        GroupValue::Audio(value) => !value.is_finite(),
        GroupValue::Word(_) | GroupValue::Predicate(_) => false,
    }
}

fn group_write(
    runtime: &mut LazyRuntime<'_>,
    operand: GroupOperand,
    sample_offset: usize,
    value: GroupValue,
) {
    match (operand, value) {
        (GroupOperand::Scalar(register), GroupValue::Scalar(value)) => {
            runtime.scalar_registers[register.index()] = value;
        }
        (GroupOperand::Audio(register), GroupValue::Audio(value)) => {
            runtime.audio_registers[register.index()][sample_offset] = value;
        }
        (GroupOperand::Wide(register), GroupValue::Wide(value)) => {
            runtime.wide_registers[register.index()][sample_offset] = value;
        }
        (GroupOperand::Word(register), GroupValue::Word(value)) => {
            runtime.word_registers[register.index()][sample_offset] = value;
        }
        (GroupOperand::Predicate(register), GroupValue::Predicate(value)) => {
            runtime.predicate_registers[register.index()][sample_offset] = value;
        }
        _ => panic!("verified lazy output type must match its destination"),
    }
}

fn compare_values<T: PartialEq + PartialOrd>(op: CompareOp, left: T, right: T) -> bool {
    match op {
        CompareOp::Less => left < right,
        CompareOp::LessEqual => left <= right,
        CompareOp::Greater => left > right,
        CompareOp::GreaterEqual => left >= right,
        CompareOp::EqualEqual => left == right,
        CompareOp::NotEqual => left != right,
    }
}

fn unary_math_f32(op: UnaryMathOp, value: f32) -> f32 {
    match op {
        UnaryMathOp::Sin => value.sin(),
        UnaryMathOp::Cos => value.cos(),
        UnaryMathOp::Exp => value.exp(),
        UnaryMathOp::Abs => value.abs(),
    }
}

fn unary_math_f64(op: UnaryMathOp, value: f64) -> f64 {
    match op {
        UnaryMathOp::Sin => value.sin(),
        UnaryMathOp::Cos => value.cos(),
        UnaryMathOp::Exp => value.exp(),
        UnaryMathOp::Abs => value.abs(),
    }
}

fn min_max_f32(op: MinMaxOp, left: f32, right: f32) -> f32 {
    match op {
        MinMaxOp::Min => left.min(right),
        MinMaxOp::Max => left.max(right),
    }
}

fn min_max_f64(op: MinMaxOp, left: f64, right: f64) -> f64 {
    match op {
        MinMaxOp::Min => left.min(right),
        MinMaxOp::Max => left.max(right),
    }
}

fn visit_instructions(instructions: &[Instruction], visit: &mut impl FnMut(&Instruction)) {
    for instruction in instructions {
        visit(instruction);
        match instruction {
            Instruction::LazySelect {
                when_true,
                when_false,
                ..
            } => {
                visit_instructions(&when_true.instructions, visit);
                visit_instructions(&when_false.instructions, visit);
            }
            Instruction::BoundedLoop { body, .. } => {
                visit_instructions(&body.instructions, visit);
            }
            Instruction::RuntimeMatch { arms, .. } => {
                for arm in arms {
                    visit_instructions(&arm.body.instructions, visit);
                }
            }
            _ => {}
        }
    }
}

fn checked_allocation_bytes(count: usize, element_size: usize) -> Result<usize, VmCreateError> {
    let bytes = count
        .checked_mul(element_size)
        .ok_or(VmCreateError::SizeOverflow)?;

    if bytes > isize::MAX as usize {
        return Err(VmCreateError::SizeOverflow);
    }

    Ok(bytes)
}

fn allocate_sequences(
    descriptors: &[BytecodeSequence],
) -> Result<Vec<Vec<StoreValue>>, VmCreateError> {
    descriptors
        .iter()
        .map(|descriptor| {
            let capacity =
                usize::try_from(descriptor.capacity).map_err(|_| VmCreateError::SizeOverflow)?;
            let length = capacity
                .checked_mul(descriptor.leaves_per_element)
                .ok_or(VmCreateError::SizeOverflow)?;
            let mut values = Vec::with_capacity(length);
            for _ in 0..capacity {
                for ty in &descriptor.leaf_types {
                    values.push(StoreValue::zero(*ty));
                }
            }
            Ok(values)
        })
        .collect()
}

impl Vm<'static> {
    pub(crate) fn new_owned_with_event_config<P>(
        program: Arc<P>,
        config: VmConfig,
        event_config: &EventConfig,
    ) -> Result<Self, VmCreateError>
    where
        P: SharedBytecode + 'static,
    {
        Self::from_source(BytecodeSource::Shared(program), config, event_config)
    }
}

impl<'program> Vm<'program> {
    pub fn new(program: &'program Bytecode, config: VmConfig) -> Result<Self, VmCreateError> {
        Self::from_source(
            BytecodeSource::Borrowed(program),
            config,
            &EventConfig::default(),
        )
    }

    pub fn new_with_event_config(
        program: &'program Bytecode,
        config: VmConfig,
        event_config: &EventConfig,
    ) -> Result<Self, VmCreateError> {
        Self::from_source(BytecodeSource::Borrowed(program), config, event_config)
    }

    fn from_source(
        source: BytecodeSource<'program>,
        config: VmConfig,
        event_config: &EventConfig,
    ) -> Result<Self, VmCreateError> {
        config.validate()?;
        let program = source.get();
        crate::event::validate_event_config(&program.events, event_config)?;
        let event_memory_bytes = crate::bytecode::bytecode_event_memory_budget(program)
            .ok_or(VmCreateError::SizeOverflow)?;
        let scalar_bytes =
            checked_allocation_bytes(program.scalar_register_count, size_of::<f64>())?;
        let audio_buffer_bytes = checked_allocation_bytes(config.block_size, size_of::<f32>())?;
        let audio_payload_bytes =
            checked_allocation_bytes(program.audio_register_count, audio_buffer_bytes)?;
        let audio_header_bytes =
            checked_allocation_bytes(program.audio_register_count, size_of::<Vec<f32>>())?;
        let wide_buffer_bytes = checked_allocation_bytes(config.block_size, size_of::<f64>())?;
        let wide_payload_bytes =
            checked_allocation_bytes(program.wide_register_count, wide_buffer_bytes)?;
        let wide_header_bytes =
            checked_allocation_bytes(program.wide_register_count, size_of::<Vec<f64>>())?;
        let word_buffer_bytes = checked_allocation_bytes(config.block_size, size_of::<u64>())?;
        let word_payload_bytes =
            checked_allocation_bytes(program.word_register_count, word_buffer_bytes)?;
        let word_header_bytes =
            checked_allocation_bytes(program.word_register_count, size_of::<Vec<u64>>())?;
        let predicate_buffer_bytes =
            checked_allocation_bytes(config.block_size, size_of::<bool>())?;
        let predicate_payload_bytes =
            checked_allocation_bytes(program.predicate_register_count, predicate_buffer_bytes)?;
        let predicate_header_bytes =
            checked_allocation_bytes(program.predicate_register_count, size_of::<Vec<bool>>())?;
        let state_bytes =
            checked_allocation_bytes(program.state_count, size_of::<Option<NodeState>>())?;
        let store_header_bytes =
            checked_allocation_bytes(program.stores.len(), size_of::<Vec<StoreValue>>())?;
        let store_checkpoint_header_bytes =
            checked_allocation_bytes(program.stores.len(), size_of::<Vec<StoreValue>>())?;
        let store_checkpoint_touched_bytes =
            checked_allocation_bytes(program.stores.len(), size_of::<bool>())?;
        let sequence_header_bytes =
            checked_allocation_bytes(program.sequences.len(), size_of::<Vec<StoreValue>>())?;
        if event_memory_bytes > config.max_event_memory_bytes {
            return Err(VmCreateError::EventMemoryLimit {
                requested: event_memory_bytes,
                limit: config.max_event_memory_bytes,
            });
        }
        let vm_memory_bytes = [
            scalar_bytes,
            audio_payload_bytes,
            audio_header_bytes,
            wide_payload_bytes,
            wide_header_bytes,
            word_payload_bytes,
            word_header_bytes,
            predicate_payload_bytes,
            predicate_header_bytes,
            state_bytes,
            store_header_bytes,
            store_checkpoint_header_bytes,
            store_checkpoint_touched_bytes,
            sequence_header_bytes,
            event_memory_bytes,
        ]
        .into_iter()
        .try_fold(0_usize, |total, bytes| total.checked_add(bytes))
        .ok_or(VmCreateError::SizeOverflow)?;
        if vm_memory_bytes > config.max_vm_memory_bytes {
            return Err(VmCreateError::VmMemoryLimit {
                requested: vm_memory_bytes,
                limit: config.max_vm_memory_bytes,
            });
        }
        config
            .block_size
            .checked_mul(program.output.channels())
            .ok_or(VmCreateError::SizeOverflow)?;

        bytecode::verify(program)?;

        let mut delay_buffer_bytes = 0_usize;
        let mut delay_error = None;
        visit_instructions(&program.instructions, &mut |instruction| {
            if delay_error.is_some() {
                return;
            }
            if let Instruction::Delay { frames, .. } = instruction {
                let result =
                    checked_allocation_bytes(*frames, size_of::<f32>()).and_then(|bytes| {
                        delay_buffer_bytes = delay_buffer_bytes
                            .checked_add(bytes)
                            .ok_or(VmCreateError::SizeOverflow)?;
                        Ok(())
                    });
                if let Err(error) = result {
                    delay_error = Some(error);
                }
            }
        });
        if let Some(error) = delay_error {
            return Err(error);
        }
        if delay_buffer_bytes > config.max_delay_buffer_bytes {
            return Err(VmCreateError::DelayMemoryLimit {
                requested: delay_buffer_bytes,
                limit: config.max_delay_buffer_bytes,
            });
        }

        let scalar_registers = vec![0.0; program.scalar_register_count];
        let mut audio_registers = Vec::with_capacity(program.audio_register_count);
        for _ in 0..program.audio_register_count {
            audio_registers.push(vec![0.0; config.block_size]);
        }
        let mut wide_registers = Vec::with_capacity(program.wide_register_count);
        for _ in 0..program.wide_register_count {
            wide_registers.push(vec![0.0; config.block_size]);
        }
        let mut word_registers = Vec::with_capacity(program.word_register_count);
        for _ in 0..program.word_register_count {
            word_registers.push(vec![0; config.block_size]);
        }
        let mut predicate_registers = Vec::with_capacity(program.predicate_register_count);
        for _ in 0..program.predicate_register_count {
            predicate_registers.push(vec![false; config.block_size]);
        }

        let mut states = Vec::with_capacity(program.state_count);
        states.resize_with(program.state_count, || None);
        visit_instructions(
            &program.instructions,
            &mut |instruction| match instruction {
                Instruction::Delay { frames, state, .. } => {
                    states[state.index()] = Some(NodeState::Delay(Delay::new(*frames)));
                }
                Instruction::FeedbackRead { initial, state, .. } => {
                    states[state.index()] = Some(NodeState::Feedback(Feedback::new(*initial)));
                }
                Instruction::Phase { state, .. } | Instruction::PhaseWithReset { state, .. } => {
                    states[state.index()] = Some(NodeState::Phase(Phase::new()));
                }
                Instruction::FeedbackWideRead { initial, state, .. } => {
                    states[state.index()] =
                        Some(NodeState::WideFeedback(WideFeedback::new(*initial)));
                }
                Instruction::FeedbackWordRead { initial, state, .. } => {
                    states[state.index()] =
                        Some(NodeState::WordFeedback(WordFeedback::new(*initial)));
                }
                Instruction::FeedbackGroupRead {
                    dst,
                    initial,
                    state,
                    ..
                } => {
                    states[state.index()] = Some(match (dst, initial) {
                        (GroupOperand::Audio(_), FeedbackInitial::Audio(initial)) => {
                            NodeState::Feedback(Feedback::new(*initial))
                        }
                        (GroupOperand::Wide(_), FeedbackInitial::Wide(initial)) => {
                            NodeState::WideFeedback(WideFeedback::new(*initial))
                        }
                        (GroupOperand::Word(_), FeedbackInitial::Word(initial)) => {
                            NodeState::WordFeedback(WordFeedback::new(*initial))
                        }
                        _ => panic!("verified group feedback initial must match its destination"),
                    });
                }
                _ => {}
            },
        );

        let sequences = allocate_sequences(&program.sequences)?;
        let stores: Vec<Vec<StoreValue>> = program
            .stores
            .iter()
            .map(|store| {
                store
                    .initial
                    .iter()
                    .map(|initial| StoreValue::from_initial(*initial))
                    .collect()
            })
            .collect();
        let events = EventState::new(
            &program.events,
            &program.emit_payloads,
            &program.event_loops,
            event_config,
        )?;

        Ok(Self {
            program: source,
            config,
            scalar_registers,
            audio_registers,
            wide_registers,
            word_registers,
            predicate_registers,
            store_checkpoints: stores.clone(),
            store_checkpoint_touched: vec![false; stores.len()],
            stores,
            sequences,
            states,
            events,
            sample_index: 0,
            poisoned: false,
        })
    }

    pub fn bytecode(&self) -> &Bytecode {
        self.program.get()
    }

    pub const fn config(&self) -> VmConfig {
        self.config
    }

    pub const fn sample_index(&self) -> u64 {
        self.sample_index
    }

    pub const fn event_state(&self) -> &EventState {
        &self.events
    }

    pub fn event_state_mut(&mut self) -> &mut EventState {
        &mut self.events
    }

    pub fn reset(&mut self) {
        self.scalar_registers.fill(0.0);
        for buffer in &mut self.audio_registers {
            buffer.fill(0.0);
        }
        for buffer in &mut self.wide_registers {
            buffer.fill(0.0);
        }
        for buffer in &mut self.word_registers {
            buffer.fill(0);
        }
        for buffer in &mut self.predicate_registers {
            buffer.fill(false);
        }
        for state in self.states.iter_mut().flatten() {
            state.reset();
        }
        for ((current, checkpoint), descriptor) in self
            .stores
            .iter_mut()
            .zip(&mut self.store_checkpoints)
            .zip(&self.program.get().stores)
        {
            for ((value, checkpoint), initial) in current
                .iter_mut()
                .zip(checkpoint.iter_mut())
                .zip(&descriptor.initial)
            {
                *value = StoreValue::from_initial(*initial);
                *checkpoint = *value;
            }
        }
        self.store_checkpoint_touched.fill(false);
        for value in self.sequences.iter_mut().flatten() {
            value.zeroed();
        }
        self.events.reset();
        self.sample_index = 0;
        self.poisoned = false;
    }

    fn execute_lazy_block(
        runtime: &mut LazyRuntime<'_>,
        block: &LazyBlock,
        sample_offset: usize,
        sample_index: u64,
    ) -> Result<(), VmRuntimeError> {
        for (instruction_index, instruction) in block.instructions.iter().enumerate() {
            Self::execute_pure_instruction(
                runtime,
                instruction_index,
                instruction,
                sample_offset,
                sample_index,
            )?;
        }
        Ok(())
    }

    fn execute_pure_instruction(
        runtime: &mut LazyRuntime<'_>,
        instruction_index: usize,
        instruction: &Instruction,
        sample_offset: usize,
        sample_index: u64,
    ) -> Result<(), VmRuntimeError> {
        match instruction {
            Instruction::ConstScalar { dst, value } => {
                runtime.scalar_registers[dst.index()] = *value;
            }
            Instruction::Lift { dst, src } => {
                runtime.audio_registers[dst.index()][sample_offset] =
                    runtime.scalar_registers[src.index()] as f32;
            }
            Instruction::NegScalar { dst, src } => {
                runtime.scalar_registers[dst.index()] = -runtime.scalar_registers[src.index()];
            }
            Instruction::NegAudio { dst, src } => {
                runtime.audio_registers[dst.index()][sample_offset] =
                    -runtime.audio_registers[src.index()][sample_offset];
            }
            Instruction::BinaryScalar { op, dst, lhs, rhs } => {
                let lhs = runtime.scalar_registers[lhs.index()];
                let rhs = runtime.scalar_registers[rhs.index()];
                runtime.scalar_registers[dst.index()] = match op {
                    BinaryOp::Add => lhs + rhs,
                    BinaryOp::Subtract => lhs - rhs,
                    BinaryOp::Multiply => lhs * rhs,
                    BinaryOp::Divide => lhs / rhs,
                };
            }
            Instruction::BinaryAudio { op, dst, lhs, rhs } => {
                let lhs = operand_at(
                    *lhs,
                    sample_offset,
                    runtime.scalar_registers,
                    runtime.audio_registers,
                );
                let rhs = operand_at(
                    *rhs,
                    sample_offset,
                    runtime.scalar_registers,
                    runtime.audio_registers,
                );
                runtime.audio_registers[dst.index()][sample_offset] = match op {
                    BinaryOp::Add => lhs + rhs,
                    BinaryOp::Subtract => lhs - rhs,
                    BinaryOp::Multiply => lhs * rhs,
                    BinaryOp::Divide => lhs / rhs,
                };
            }
            Instruction::ConstWide { dst, value } => {
                runtime.wide_registers[dst.index()][sample_offset] = *value;
            }
            Instruction::ConstWord { dst, value } => {
                runtime.word_registers[dst.index()][sample_offset] = *value;
            }
            Instruction::ConstPredicate { dst, value } => {
                runtime.predicate_registers[dst.index()][sample_offset] = *value;
            }
            Instruction::LiftWide { dst, src } => {
                runtime.wide_registers[dst.index()][sample_offset] =
                    runtime.scalar_registers[src.index()];
            }
            Instruction::WideFromAudio { dst, src } => {
                runtime.wide_registers[dst.index()][sample_offset] = f64::from(operand_at(
                    *src,
                    sample_offset,
                    runtime.scalar_registers,
                    runtime.audio_registers,
                ));
            }
            Instruction::WideFromWord { dst, src } => {
                runtime.wide_registers[dst.index()][sample_offset] =
                    runtime.word_registers[src.index()][sample_offset] as f64;
            }
            Instruction::NarrowToAudio { dst, src } => {
                runtime.audio_registers[dst.index()][sample_offset] =
                    runtime.wide_registers[src.index()][sample_offset] as f32;
            }
            Instruction::NarrowWordToAudio { dst, src } => {
                runtime.audio_registers[dst.index()][sample_offset] =
                    runtime.word_registers[src.index()][sample_offset] as f32;
            }
            Instruction::WordFromScalar { dst, src } => {
                runtime.word_registers[dst.index()][sample_offset] =
                    runtime.scalar_registers[src.index()] as u64;
            }
            Instruction::SampleRate { dst } => {
                runtime.wide_registers[dst.index()][sample_offset] = f64::from(runtime.sample_rate);
            }
            Instruction::UnaryWideMath { op, dst, src } => {
                let value = runtime.wide_registers[src.index()][sample_offset];
                runtime.wide_registers[dst.index()][sample_offset] = unary_math_f64(*op, value);
            }
            Instruction::UnaryAudioMath { op, dst, src } => {
                let value = operand_at(
                    *src,
                    sample_offset,
                    runtime.scalar_registers,
                    runtime.audio_registers,
                );
                runtime.audio_registers[dst.index()][sample_offset] = unary_math_f32(*op, value);
            }
            Instruction::BinaryWideMath { op, dst, lhs, rhs } => {
                let lhs = runtime.wide_registers[lhs.index()][sample_offset];
                let rhs = runtime.wide_registers[rhs.index()][sample_offset];
                runtime.wide_registers[dst.index()][sample_offset] = min_max_f64(*op, lhs, rhs);
            }
            Instruction::BinaryAudioMath { op, dst, lhs, rhs } => {
                let lhs = operand_at(
                    *lhs,
                    sample_offset,
                    runtime.scalar_registers,
                    runtime.audio_registers,
                );
                let rhs = operand_at(
                    *rhs,
                    sample_offset,
                    runtime.scalar_registers,
                    runtime.audio_registers,
                );
                runtime.audio_registers[dst.index()][sample_offset] = min_max_f32(*op, lhs, rhs);
            }
            Instruction::SelectWide {
                condition,
                dst,
                when_true,
                when_false,
            } => {
                let source = if runtime.predicate_registers[condition.index()][sample_offset] {
                    when_true
                } else {
                    when_false
                };
                runtime.wide_registers[dst.index()][sample_offset] =
                    runtime.wide_registers[source.index()][sample_offset];
            }
            Instruction::SelectAudio {
                condition,
                dst,
                when_true,
                when_false,
            } => {
                let source = if runtime.predicate_registers[condition.index()][sample_offset] {
                    *when_true
                } else {
                    *when_false
                };
                runtime.audio_registers[dst.index()][sample_offset] = operand_at(
                    source,
                    sample_offset,
                    runtime.scalar_registers,
                    runtime.audio_registers,
                );
            }
            Instruction::SelectWord {
                condition,
                dst,
                when_true,
                when_false,
            } => {
                let source = if runtime.predicate_registers[condition.index()][sample_offset] {
                    when_true
                } else {
                    when_false
                };
                runtime.word_registers[dst.index()][sample_offset] =
                    runtime.word_registers[source.index()][sample_offset];
            }
            Instruction::NegWide { dst, src } => {
                runtime.wide_registers[dst.index()][sample_offset] =
                    -runtime.wide_registers[src.index()][sample_offset];
            }
            Instruction::BinaryWide { op, dst, lhs, rhs } => {
                let lhs = runtime.wide_registers[lhs.index()][sample_offset];
                let rhs = runtime.wide_registers[rhs.index()][sample_offset];
                runtime.wide_registers[dst.index()][sample_offset] = match op {
                    BinaryOp::Add => lhs + rhs,
                    BinaryOp::Subtract => lhs - rhs,
                    BinaryOp::Multiply => lhs * rhs,
                    BinaryOp::Divide => lhs / rhs,
                };
            }
            Instruction::NegWord { dst, src } => {
                runtime.word_registers[dst.index()][sample_offset] =
                    runtime.word_registers[src.index()][sample_offset].wrapping_neg();
            }
            Instruction::BinaryWord { op, dst, lhs, rhs } => {
                let lhs = runtime.word_registers[lhs.index()][sample_offset];
                let rhs = runtime.word_registers[rhs.index()][sample_offset];
                runtime.word_registers[dst.index()][sample_offset] = match op {
                    BinaryOp::Add => lhs.wrapping_add(rhs),
                    BinaryOp::Subtract => lhs.wrapping_sub(rhs),
                    BinaryOp::Multiply => lhs.wrapping_mul(rhs),
                    BinaryOp::Divide => panic!("verified U64 bytecode cannot contain division"),
                };
            }
            Instruction::WordBinary { op, dst, lhs, rhs } => {
                let lhs = runtime.word_registers[lhs.index()][sample_offset];
                let rhs = runtime.word_registers[rhs.index()][sample_offset];
                runtime.word_registers[dst.index()][sample_offset] = match op {
                    WordOp::Xor => lhs ^ rhs,
                    WordOp::ShiftLeft => lhs.wrapping_shl(rhs as u32),
                    WordOp::ShiftRight => lhs.wrapping_shr(rhs as u32),
                };
            }
            Instruction::CompareWide { op, dst, lhs, rhs } => {
                let lhs = runtime.wide_registers[lhs.index()][sample_offset];
                let rhs = runtime.wide_registers[rhs.index()][sample_offset];
                runtime.predicate_registers[dst.index()][sample_offset] =
                    compare_values(*op, lhs, rhs);
            }
            Instruction::CompareAudio { op, dst, lhs, rhs } => {
                let lhs = operand_at(
                    *lhs,
                    sample_offset,
                    runtime.scalar_registers,
                    runtime.audio_registers,
                );
                let rhs = operand_at(
                    *rhs,
                    sample_offset,
                    runtime.scalar_registers,
                    runtime.audio_registers,
                );
                runtime.predicate_registers[dst.index()][sample_offset] =
                    compare_values(*op, lhs, rhs);
            }
            Instruction::CompareWord { op, dst, lhs, rhs } => {
                let lhs = runtime.word_registers[lhs.index()][sample_offset];
                let rhs = runtime.word_registers[rhs.index()][sample_offset];
                runtime.predicate_registers[dst.index()][sample_offset] =
                    compare_values(*op, lhs, rhs);
            }
            Instruction::LazySelect {
                condition,
                dst,
                when_true,
                when_false,
            } => {
                let block = if runtime.predicate_registers[condition.index()][sample_offset] {
                    when_true
                } else {
                    when_false
                };
                Self::execute_lazy_block(runtime, block, sample_offset, sample_index)?;
                let value = group_read(runtime, block.output, sample_offset);
                group_write(runtime, *dst, sample_offset, value);
            }
            _ => panic!("verified lazy region must contain only pure instructions"),
        }
        let _ = instruction_index;
        Ok(())
    }

    fn execute_control_block(
        runtime: &mut ExecutionRuntime<'_>,
        program: &Bytecode,
        block: &ControlBlock,
        sample_offset: usize,
        sample_index: u64,
    ) -> Result<(), VmRuntimeError> {
        for instruction_index in 0..block.instructions.len() {
            let source = program.instructions.len() + block.sources[instruction_index];
            Self::execute_instruction(
                runtime,
                program,
                source,
                &block.instructions[instruction_index],
                sample_offset,
                sample_index,
            )?;
        }
        Ok(())
    }

    fn execute_instruction(
        runtime: &mut ExecutionRuntime<'_>,
        program: &Bytecode,
        instruction_index: usize,
        instruction: &Instruction,
        sample_offset: usize,
        sample_index: u64,
    ) -> Result<(), VmRuntimeError> {
        match instruction {
            Instruction::ConstScalar { dst, value } => {
                runtime.scalar_registers[dst.index()] = *value;
            }
            Instruction::NegScalar { dst, src } => {
                runtime.scalar_registers[dst.index()] = -runtime.scalar_registers[src.index()];
            }
            Instruction::BinaryScalar { op, dst, lhs, rhs } => {
                let lhs = runtime.scalar_registers[lhs.index()];
                let rhs = runtime.scalar_registers[rhs.index()];
                runtime.scalar_registers[dst.index()] = match op {
                    BinaryOp::Add => lhs + rhs,
                    BinaryOp::Subtract => lhs - rhs,
                    BinaryOp::Multiply => lhs * rhs,
                    BinaryOp::Divide => lhs / rhs,
                };
            }
            Instruction::Lift { dst, src } => {
                runtime.audio_registers[dst.index()][sample_offset] =
                    runtime.scalar_registers[src.index()] as f32;
            }
            Instruction::NegAudio { dst, src } => {
                runtime.audio_registers[dst.index()][sample_offset] =
                    -runtime.audio_registers[src.index()][sample_offset];
            }
            Instruction::BinaryAudio { op, dst, lhs, rhs } => {
                let lhs = operand_at(
                    *lhs,
                    sample_offset,
                    &*runtime.scalar_registers,
                    &*runtime.audio_registers,
                );
                let rhs = operand_at(
                    *rhs,
                    sample_offset,
                    &*runtime.scalar_registers,
                    &*runtime.audio_registers,
                );
                runtime.audio_registers[dst.index()][sample_offset] = match op {
                    BinaryOp::Add => lhs + rhs,
                    BinaryOp::Subtract => lhs - rhs,
                    BinaryOp::Multiply => lhs * rhs,
                    BinaryOp::Divide => lhs / rhs,
                };
            }
            Instruction::MakeStereo {
                dst_left,
                dst_right,
                src_left,
                src_right,
            } => {
                let left = runtime.audio_registers[src_left.index()][sample_offset];
                let right = runtime.audio_registers[src_right.index()][sample_offset];
                runtime.audio_registers[dst_left.index()][sample_offset] = left;
                runtime.audio_registers[dst_right.index()][sample_offset] = right;
            }
            Instruction::Delay {
                dst, input, state, ..
            } => {
                let input = operand_at(
                    *input,
                    sample_offset,
                    &*runtime.scalar_registers,
                    &*runtime.audio_registers,
                );
                let node_state = runtime.states[state.index()]
                    .as_mut()
                    .expect("verified state slot must be initialized");
                let NodeState::Delay(delay) = node_state else {
                    panic!("verified delay instruction must match its state");
                };
                let sample =
                    delay
                        .next_sample(input)
                        .map_err(|_| VmRuntimeError::NonFiniteState {
                            instruction: instruction_index,
                            state: *state,
                            sample_index,
                        })?;
                runtime.audio_registers[dst.index()][sample_offset] = sample;
            }
            Instruction::FeedbackRead { dst, state, .. } => {
                let node_state = runtime.states[state.index()]
                    .as_ref()
                    .expect("verified state slot must be initialized");
                let NodeState::Feedback(feedback) = node_state else {
                    panic!("verified feedback read must match its state");
                };
                runtime.audio_registers[dst.index()][sample_offset] = feedback.read();
            }
            Instruction::FeedbackWrite { dst, value, state } => {
                let value = operand_at(
                    *value,
                    sample_offset,
                    &*runtime.scalar_registers,
                    &*runtime.audio_registers,
                );
                let node_state = runtime.states[state.index()]
                    .as_mut()
                    .expect("verified state slot must be initialized");
                let NodeState::Feedback(feedback) = node_state else {
                    panic!("verified feedback write must match its state");
                };
                feedback
                    .write(value)
                    .map_err(|_| VmRuntimeError::NonFiniteState {
                        instruction: instruction_index,
                        state: *state,
                        sample_index,
                    })?;
                runtime.audio_registers[dst.index()][sample_offset] = value;
            }
            Instruction::ConstWide { dst, value } => {
                runtime.wide_registers[dst.index()][sample_offset] = *value;
            }
            Instruction::ConstWord { dst, value } => {
                runtime.word_registers[dst.index()][sample_offset] = *value;
            }
            Instruction::ConstPredicate { dst, value } => {
                runtime.predicate_registers[dst.index()][sample_offset] = *value;
            }
            Instruction::LiftWide { dst, src } => {
                runtime.wide_registers[dst.index()][sample_offset] =
                    runtime.scalar_registers[src.index()];
            }
            Instruction::WideFromAudio { dst, src } => {
                runtime.wide_registers[dst.index()][sample_offset] = f64::from(operand_at(
                    *src,
                    sample_offset,
                    &*runtime.scalar_registers,
                    &*runtime.audio_registers,
                ));
            }
            Instruction::WideFromWord { dst, src } => {
                runtime.wide_registers[dst.index()][sample_offset] =
                    runtime.word_registers[src.index()][sample_offset] as f64;
            }
            Instruction::NarrowToAudio { dst, src } => {
                runtime.audio_registers[dst.index()][sample_offset] =
                    runtime.wide_registers[src.index()][sample_offset] as f32;
            }
            Instruction::NarrowWordToAudio { dst, src } => {
                runtime.audio_registers[dst.index()][sample_offset] =
                    runtime.word_registers[src.index()][sample_offset] as f32;
            }
            Instruction::WordFromScalar { dst, src } => {
                runtime.word_registers[dst.index()][sample_offset] =
                    runtime.scalar_registers[src.index()] as u64;
            }
            Instruction::SampleRate { dst } => {
                runtime.wide_registers[dst.index()][sample_offset] =
                    f64::from(runtime.config.sample_rate);
            }
            Instruction::EnsureFiniteWide { dst, src } => {
                let value = runtime.wide_registers[src.index()][sample_offset];
                if !value.is_finite() {
                    return Err(VmRuntimeError::NonFiniteValue {
                        instruction: instruction_index,
                        sample_index,
                    });
                }
                runtime.wide_registers[dst.index()][sample_offset] = value;
            }
            Instruction::Ensure { dst, condition } => {
                let condition = runtime.predicate_registers[condition.index()][sample_offset];

                if !condition {
                    return Err(VmRuntimeError::CheckFailed {
                        instruction: instruction_index,
                        sample_index,
                    });
                }

                runtime.predicate_registers[dst.index()][sample_offset] = true;
            }
            Instruction::EnsureFiniteAudio { dst, src } => {
                let value = operand_at(
                    *src,
                    sample_offset,
                    &*runtime.scalar_registers,
                    &*runtime.audio_registers,
                );
                if !value.is_finite() {
                    return Err(VmRuntimeError::NonFiniteValue {
                        instruction: instruction_index,
                        sample_index,
                    });
                }
                runtime.audio_registers[dst.index()][sample_offset] = value;
            }
            Instruction::UnaryWideMath { op, dst, src } => {
                let value = runtime.wide_registers[src.index()][sample_offset];
                runtime.wide_registers[dst.index()][sample_offset] = unary_math_f64(*op, value);
            }
            Instruction::UnaryAudioMath { op, dst, src } => {
                let value = operand_at(
                    *src,
                    sample_offset,
                    &*runtime.scalar_registers,
                    &*runtime.audio_registers,
                );
                runtime.audio_registers[dst.index()][sample_offset] = unary_math_f32(*op, value);
            }
            Instruction::BinaryWideMath { op, dst, lhs, rhs } => {
                let lhs = runtime.wide_registers[lhs.index()][sample_offset];
                let rhs = runtime.wide_registers[rhs.index()][sample_offset];
                runtime.wide_registers[dst.index()][sample_offset] = min_max_f64(*op, lhs, rhs);
            }
            Instruction::BinaryAudioMath { op, dst, lhs, rhs } => {
                let lhs = operand_at(
                    *lhs,
                    sample_offset,
                    &*runtime.scalar_registers,
                    &*runtime.audio_registers,
                );
                let rhs = operand_at(
                    *rhs,
                    sample_offset,
                    &*runtime.scalar_registers,
                    &*runtime.audio_registers,
                );
                runtime.audio_registers[dst.index()][sample_offset] = min_max_f32(*op, lhs, rhs);
            }
            Instruction::Phase { dst, freq, state } => {
                let frequency = operand_at(
                    *freq,
                    sample_offset,
                    &*runtime.scalar_registers,
                    &*runtime.audio_registers,
                );
                let node_state = runtime.states[state.index()]
                    .as_mut()
                    .expect("verified state slot must be initialized");
                let NodeState::Phase(phase) = node_state else {
                    panic!("verified phase instruction must match its state");
                };
                let sample = phase
                    .next_sample(f64::from(frequency), runtime.config.sample_rate)
                    .map_err(|_| VmRuntimeError::NonFiniteFrequency {
                        instruction: instruction_index,
                        state: *state,
                        sample_index,
                    })?;
                runtime.wide_registers[dst.index()][sample_offset] = sample;
            }
            Instruction::PhaseWithReset {
                dst,
                reset,
                freq,
                state,
            } => {
                let frequency = operand_at(
                    *freq,
                    sample_offset,
                    &*runtime.scalar_registers,
                    &*runtime.audio_registers,
                );
                let reset = runtime.predicate_registers[reset.index()][sample_offset];
                let node_state = runtime.states[state.index()]
                    .as_mut()
                    .expect("verified state slot must be initialized");
                let NodeState::Phase(phase) = node_state else {
                    panic!("verified phase instruction must match its state");
                };
                let sample = phase
                    .next_sample_with_reset(reset, f64::from(frequency), runtime.config.sample_rate)
                    .map_err(|_| VmRuntimeError::NonFiniteFrequency {
                        instruction: instruction_index,
                        state: *state,
                        sample_index,
                    })?;
                runtime.wide_registers[dst.index()][sample_offset] = sample;
            }
            Instruction::PhaseStep { dst, freq } => {
                let frequency = operand_at(
                    *freq,
                    sample_offset,
                    &*runtime.scalar_registers,
                    &*runtime.audio_registers,
                );
                if !frequency.is_finite() {
                    return Err(VmRuntimeError::NonFiniteValue {
                        instruction: instruction_index,
                        sample_index,
                    });
                }
                runtime.wide_registers[dst.index()][sample_offset] =
                    f64::from(frequency) / f64::from(runtime.config.sample_rate);
            }
            Instruction::SelectWide {
                condition,
                dst,
                when_true,
                when_false,
            } => {
                let source = if runtime.predicate_registers[condition.index()][sample_offset] {
                    when_true
                } else {
                    when_false
                };
                runtime.wide_registers[dst.index()][sample_offset] =
                    runtime.wide_registers[source.index()][sample_offset];
            }
            Instruction::SelectAudio {
                condition,
                dst,
                when_true,
                when_false,
            } => {
                let source = if runtime.predicate_registers[condition.index()][sample_offset] {
                    *when_true
                } else {
                    *when_false
                };
                runtime.audio_registers[dst.index()][sample_offset] = operand_at(
                    source,
                    sample_offset,
                    &*runtime.scalar_registers,
                    &*runtime.audio_registers,
                );
            }
            Instruction::SelectWord {
                condition,
                dst,
                when_true,
                when_false,
            } => {
                let source = if runtime.predicate_registers[condition.index()][sample_offset] {
                    when_true
                } else {
                    when_false
                };
                runtime.word_registers[dst.index()][sample_offset] =
                    runtime.word_registers[source.index()][sample_offset];
            }
            Instruction::SelectPredicate {
                condition,
                dst,
                when_true,
                when_false,
            } => {
                let source = if runtime.predicate_registers[condition.index()][sample_offset] {
                    when_true
                } else {
                    when_false
                };
                runtime.predicate_registers[dst.index()][sample_offset] =
                    runtime.predicate_registers[source.index()][sample_offset];
            }
            Instruction::BoundsCheck {
                dst,
                index,
                store,
                capacity,
            } => {
                let index = runtime.word_registers[index.index()][sample_offset];
                if index >= *capacity {
                    return Err(VmRuntimeError::BoundsCheckFailed {
                        instruction: instruction_index,
                        store: *store,
                        capacity: *capacity,
                        index,
                        sample_index,
                    });
                }
                runtime.word_registers[dst.index()][sample_offset] = index;
            }
            Instruction::StoreGet {
                dst,
                store,
                index,
                leaf,
            } => {
                let index = runtime.word_registers[index.index()][sample_offset];
                let descriptor = &program.stores[*store];
                if index >= descriptor.capacity {
                    return Err(VmRuntimeError::BoundsCheckFailed {
                        instruction: instruction_index,
                        store: Some(*store),
                        capacity: descriptor.capacity,
                        index,
                        sample_index,
                    });
                }
                let position = index as usize * descriptor.leaves_per_element + leaf;
                let value = runtime.stores[*store][position];
                match (dst, value) {
                    (GroupOperand::Audio(dst), StoreValue::Audio(value)) => {
                        runtime.audio_registers[dst.index()][sample_offset] = value;
                    }
                    (GroupOperand::Wide(dst), StoreValue::Wide(value)) => {
                        runtime.wide_registers[dst.index()][sample_offset] = value;
                    }
                    (GroupOperand::Word(dst), StoreValue::Word(value)) => {
                        runtime.word_registers[dst.index()][sample_offset] = value;
                    }
                    (GroupOperand::Predicate(dst), StoreValue::Predicate(value)) => {
                        runtime.predicate_registers[dst.index()][sample_offset] = value;
                    }
                    _ => panic!("verified StoreGet type must match its descriptor"),
                }
            }
            Instruction::StoreSet {
                store,
                index,
                values,
            } => {
                if !runtime.store_checkpoint_touched[*store] {
                    runtime.store_checkpoints[*store].clone_from_slice(&runtime.stores[*store]);
                    runtime.store_checkpoint_touched[*store] = true;
                }
                let index = runtime.word_registers[index.index()][sample_offset];
                let descriptor = &program.stores[*store];
                if index >= descriptor.capacity {
                    return Err(VmRuntimeError::BoundsCheckFailed {
                        instruction: instruction_index,
                        store: Some(*store),
                        capacity: descriptor.capacity,
                        index,
                        sample_index,
                    });
                }
                runtime
                    .events
                    .consume_store_mutation(instruction_index, index, sample_index)
                    .map_err(VmRuntimeError::Event)?;
                let base = index as usize * descriptor.leaves_per_element;
                for (leaf, value) in values.iter().enumerate() {
                    let value = execution_feedback_read(runtime, *value, sample_offset);
                    runtime.stores[*store][base + leaf] = StoreValue::from_feedback(value);
                }
            }
            Instruction::NegWide { dst, src } => {
                runtime.wide_registers[dst.index()][sample_offset] =
                    -runtime.wide_registers[src.index()][sample_offset];
            }
            Instruction::BinaryWide { op, dst, lhs, rhs } => {
                let lhs = runtime.wide_registers[lhs.index()][sample_offset];
                let rhs = runtime.wide_registers[rhs.index()][sample_offset];
                runtime.wide_registers[dst.index()][sample_offset] = match op {
                    BinaryOp::Add => lhs + rhs,
                    BinaryOp::Subtract => lhs - rhs,
                    BinaryOp::Multiply => lhs * rhs,
                    BinaryOp::Divide => lhs / rhs,
                };
            }
            Instruction::NegWord { dst, src } => {
                runtime.word_registers[dst.index()][sample_offset] =
                    runtime.word_registers[src.index()][sample_offset].wrapping_neg();
            }
            Instruction::BinaryWord { op, dst, lhs, rhs } => {
                let lhs = runtime.word_registers[lhs.index()][sample_offset];
                let rhs = runtime.word_registers[rhs.index()][sample_offset];
                runtime.word_registers[dst.index()][sample_offset] = match op {
                    BinaryOp::Add => lhs.wrapping_add(rhs),
                    BinaryOp::Subtract => lhs.wrapping_sub(rhs),
                    BinaryOp::Multiply => lhs.wrapping_mul(rhs),
                    BinaryOp::Divide => {
                        panic!("verified U64 bytecode cannot contain division")
                    }
                };
            }
            Instruction::WordBinary { op, dst, lhs, rhs } => {
                let lhs = runtime.word_registers[lhs.index()][sample_offset];
                let rhs = runtime.word_registers[rhs.index()][sample_offset];
                runtime.word_registers[dst.index()][sample_offset] = match op {
                    WordOp::Xor => lhs ^ rhs,
                    WordOp::ShiftLeft => lhs.wrapping_shl(rhs as u32),
                    WordOp::ShiftRight => lhs.wrapping_shr(rhs as u32),
                };
            }
            Instruction::CompareWide { op, dst, lhs, rhs } => {
                let lhs = runtime.wide_registers[lhs.index()][sample_offset];
                let rhs = runtime.wide_registers[rhs.index()][sample_offset];
                runtime.predicate_registers[dst.index()][sample_offset] =
                    compare_values(*op, lhs, rhs);
            }
            Instruction::CompareAudio { op, dst, lhs, rhs } => {
                let lhs = operand_at(
                    *lhs,
                    sample_offset,
                    &*runtime.scalar_registers,
                    &*runtime.audio_registers,
                );
                let rhs = operand_at(
                    *rhs,
                    sample_offset,
                    &*runtime.scalar_registers,
                    &*runtime.audio_registers,
                );
                runtime.predicate_registers[dst.index()][sample_offset] =
                    compare_values(*op, lhs, rhs);
            }
            Instruction::CompareWord { op, dst, lhs, rhs } => {
                let lhs = runtime.word_registers[lhs.index()][sample_offset];
                let rhs = runtime.word_registers[rhs.index()][sample_offset];
                runtime.predicate_registers[dst.index()][sample_offset] =
                    compare_values(*op, lhs, rhs);
            }
            Instruction::FeedbackWideRead { dst, state, .. } => {
                let node_state = runtime.states[state.index()]
                    .as_ref()
                    .expect("verified state slot must be initialized");
                let NodeState::WideFeedback(feedback) = node_state else {
                    panic!("verified wide feedback read must match its state");
                };
                runtime.wide_registers[dst.index()][sample_offset] = feedback.current();
            }
            Instruction::FeedbackWideWrite { dst, value, state } => {
                let value = runtime.wide_registers[value.index()][sample_offset];
                let node_state = runtime.states[state.index()]
                    .as_mut()
                    .expect("verified state slot must be initialized");
                let NodeState::WideFeedback(feedback) = node_state else {
                    panic!("verified wide feedback write must match its state");
                };
                feedback
                    .write(value)
                    .map_err(|_| VmRuntimeError::NonFiniteState {
                        instruction: instruction_index,
                        state: *state,
                        sample_index,
                    })?;
                runtime.wide_registers[dst.index()][sample_offset] = value;
            }
            Instruction::FeedbackWordRead { dst, state, .. } => {
                let node_state = runtime.states[state.index()]
                    .as_ref()
                    .expect("verified state slot must be initialized");
                let NodeState::WordFeedback(feedback) = node_state else {
                    panic!("verified word feedback read must match its state");
                };
                runtime.word_registers[dst.index()][sample_offset] = feedback.current();
            }
            Instruction::FeedbackWordWrite { dst, value, state } => {
                let value = runtime.word_registers[value.index()][sample_offset];
                let node_state = runtime.states[state.index()]
                    .as_mut()
                    .expect("verified state slot must be initialized");
                let NodeState::WordFeedback(feedback) = node_state else {
                    panic!("verified word feedback write must match its state");
                };
                feedback.write(value);
                runtime.word_registers[dst.index()][sample_offset] = value;
            }
            Instruction::FeedbackGroupRead { dst, state, .. } => {
                let node_state = runtime.states[state.index()]
                    .as_ref()
                    .expect("verified group state slot must be initialized");
                let value = match node_state {
                    NodeState::Feedback(feedback) => GroupValue::Audio(feedback.read()),
                    NodeState::WideFeedback(feedback) => GroupValue::Wide(feedback.current()),
                    NodeState::WordFeedback(feedback) => GroupValue::Word(feedback.current()),
                    _ => panic!("verified group read must match its state"),
                };
                let mut runtime = LazyRuntime {
                    scalar_registers: &mut *runtime.scalar_registers,
                    audio_registers: &mut *runtime.audio_registers,
                    wide_registers: &mut *runtime.wide_registers,
                    word_registers: &mut *runtime.word_registers,
                    predicate_registers: &mut *runtime.predicate_registers,
                    sample_rate: runtime.config.sample_rate,
                };
                group_write(&mut runtime, *dst, sample_offset, value);
            }
            Instruction::FeedbackGroupWrite { dst, value, .. } => {
                let mut runtime = LazyRuntime {
                    scalar_registers: &mut *runtime.scalar_registers,
                    audio_registers: &mut *runtime.audio_registers,
                    wide_registers: &mut *runtime.wide_registers,
                    word_registers: &mut *runtime.word_registers,
                    predicate_registers: &mut *runtime.predicate_registers,
                    sample_rate: runtime.config.sample_rate,
                };
                let value = feedback_read(&runtime, *value, sample_offset);
                group_write(&mut runtime, *dst, sample_offset, value);
            }
            Instruction::FeedbackGroupCommit {
                fields, outputs, ..
            } => {
                {
                    let runtime = LazyRuntime {
                        scalar_registers: &mut *runtime.scalar_registers,
                        audio_registers: &mut *runtime.audio_registers,
                        wide_registers: &mut *runtime.wide_registers,
                        word_registers: &mut *runtime.word_registers,
                        predicate_registers: &mut *runtime.predicate_registers,
                        sample_rate: runtime.config.sample_rate,
                    };
                    for output in outputs {
                        let value = feedback_read(&runtime, *output, sample_offset);
                        if group_value_is_nonfinite(value) {
                            return Err(VmRuntimeError::NonFiniteState {
                                instruction: instruction_index,
                                state: fields[0].state,
                                sample_index,
                            });
                        }
                    }
                    for field in fields {
                        let value = feedback_read(&runtime, field.value, sample_offset);
                        if group_value_is_nonfinite(value) {
                            return Err(VmRuntimeError::NonFiniteState {
                                instruction: instruction_index,
                                state: field.state,
                                sample_index,
                            });
                        }
                    }
                }
                for field in fields {
                    let value = {
                        let runtime = LazyRuntime {
                            scalar_registers: &mut *runtime.scalar_registers,
                            audio_registers: &mut *runtime.audio_registers,
                            wide_registers: &mut *runtime.wide_registers,
                            word_registers: &mut *runtime.word_registers,
                            predicate_registers: &mut *runtime.predicate_registers,
                            sample_rate: runtime.config.sample_rate,
                        };
                        feedback_read(&runtime, field.value, sample_offset)
                    };
                    let node_state = runtime.states[field.state.index()]
                        .as_mut()
                        .expect("verified group state slot must be initialized");
                    match (node_state, value) {
                        (NodeState::Feedback(feedback), GroupValue::Audio(value)) => {
                            feedback
                                .write(value)
                                .expect("validated group audio value must commit successfully");
                        }
                        (NodeState::WideFeedback(feedback), GroupValue::Wide(value)) => {
                            feedback
                                .write(value)
                                .expect("validated group wide value must commit successfully");
                        }
                        (NodeState::WordFeedback(feedback), GroupValue::Word(value)) => {
                            feedback.write(value);
                        }
                        _ => panic!("verified group commit must match its state"),
                    }
                }
            }
            Instruction::LazySelect {
                condition,
                dst,
                when_true,
                when_false,
            } => {
                let block = if runtime.predicate_registers[condition.index()][sample_offset] {
                    when_true
                } else {
                    when_false
                };
                let runtime = &mut LazyRuntime {
                    scalar_registers: &mut *runtime.scalar_registers,
                    audio_registers: &mut *runtime.audio_registers,
                    wide_registers: &mut *runtime.wide_registers,
                    word_registers: &mut *runtime.word_registers,
                    predicate_registers: &mut *runtime.predicate_registers,
                    sample_rate: runtime.config.sample_rate,
                };
                Self::execute_lazy_block(runtime, block, sample_offset, sample_index)?;
                let value = group_read(runtime, block.output, sample_offset);
                group_write(runtime, *dst, sample_offset, value);
            }
            Instruction::SeqWrite {
                sequence,
                element,
                values,
            } => {
                let descriptor = &program.sequences[*sequence];
                if *element >= descriptor.capacity {
                    return Err(VmRuntimeError::BoundsCheckFailed {
                        instruction: instruction_index,
                        store: None,
                        capacity: descriptor.capacity,
                        index: *element,
                        sample_index,
                    });
                }
                for (leaf, value) in values.iter().enumerate() {
                    let value = execution_feedback_read(runtime, *value, sample_offset);
                    let position = *element as usize * descriptor.leaves_per_element + leaf;
                    runtime.sequences[*sequence][position] = StoreValue::from_feedback(value);
                }
            }
            Instruction::SeqGet {
                dst,
                sequence,
                index,
                leaf,
            } => {
                let index = runtime.word_registers[index.index()][sample_offset];
                let descriptor = &program.sequences[*sequence];
                if index >= descriptor.capacity {
                    return Err(VmRuntimeError::BoundsCheckFailed {
                        instruction: instruction_index,
                        store: None,
                        capacity: descriptor.capacity,
                        index,
                        sample_index,
                    });
                }
                let position = index as usize * descriptor.leaves_per_element + leaf;
                let value = store_group_value(runtime.sequences[*sequence][position]);
                execution_group_write(runtime, *dst, sample_offset, value);
            }
            Instruction::EventLength { dst, stream } => {
                runtime.word_registers[dst.index()][sample_offset] =
                    runtime.events.current_len(*stream) as u64;
            }
            Instruction::EventRead {
                dst,
                index,
                control,
                leaf,
            } => {
                let loop_index = runtime.word_registers[index.index()][sample_offset];
                let value = runtime.events.loop_read(*control, loop_index, *leaf);
                execution_group_write(runtime, *dst, sample_offset, event_group_value(value));
            }
            Instruction::Emit {
                call,
                stream,
                values,
            } => {
                for (leaf, value) in values.iter().enumerate() {
                    let value = execution_feedback_read(runtime, *value, sample_offset);
                    runtime
                        .events
                        .stage_emit_payload(*call, leaf, group_event_value(value));
                }
                runtime
                    .events
                    .emit(*call, *stream, instruction_index, sample_index)
                    .map_err(VmRuntimeError::Event)?;
            }
            Instruction::EmitResult { dst, call, leaf } => {
                runtime.word_registers[dst.index()][sample_offset] =
                    runtime.events.emit_result(*call, *leaf);
            }
            Instruction::Schedule {
                call,
                scheduler,
                at,
                values,
            } => {
                for (leaf, value) in values.iter().enumerate() {
                    let value = execution_feedback_read(runtime, *value, sample_offset);
                    runtime
                        .events
                        .stage_emit_payload(*call, leaf, group_event_value(value));
                }
                let at = runtime.word_registers[at.index()][sample_offset];
                runtime
                    .events
                    .schedule(*call, *scheduler, at, instruction_index, sample_index)
                    .map_err(VmRuntimeError::Event)?;
            }
            Instruction::Cancel { dst, scheduler, id } => {
                let id = runtime.word_registers[id.index()][sample_offset];
                runtime.predicate_registers[dst.index()][sample_offset] = runtime
                    .events
                    .cancel(*scheduler, id, instruction_index, sample_index)
                    .map_err(VmRuntimeError::Event)?;
            }
            Instruction::Reschedule {
                call,
                scheduler,
                id,
                new_at,
            } => {
                let id = runtime.word_registers[id.index()][sample_offset];
                let new_at = runtime.word_registers[new_at.index()][sample_offset];
                runtime
                    .events
                    .reschedule(
                        *call,
                        *scheduler,
                        id,
                        new_at,
                        instruction_index,
                        sample_index,
                    )
                    .map_err(VmRuntimeError::Event)?;
            }
            Instruction::Find {
                call,
                scheduler,
                id,
            } => {
                let id = runtime.word_registers[id.index()][sample_offset];
                runtime
                    .events
                    .find(*call, *scheduler, id, instruction_index, sample_index)
                    .map_err(VmRuntimeError::Event)?;
            }
            Instruction::Clear { dst, scheduler } => {
                runtime.word_registers[dst.index()][sample_offset] = runtime
                    .events
                    .clear(*scheduler, instruction_index, sample_index)
                    .map_err(VmRuntimeError::Event)?;
            }
            Instruction::EventResultPayload { dst, call, leaf } => {
                let value = runtime.events.result_payload(*call, *leaf);
                execution_group_write(runtime, *dst, sample_offset, event_group_value(value));
            }
            Instruction::BoundedLoop {
                control,
                length,
                index,
                initial,
                accumulators,
                next,
                body,
                read_only: _,
                event,
            } => {
                for (initial, accumulator) in initial.iter().zip(accumulators) {
                    let value = execution_feedback_read(runtime, *initial, sample_offset);
                    execution_group_write(runtime, *accumulator, sample_offset, value);
                }
                if event.is_some() {
                    runtime.events.begin_loop(*control);
                }
                let length = if event.is_some() {
                    runtime.events.loop_len(*control) as u64
                } else {
                    runtime.word_registers[length.index()][sample_offset]
                };
                for iteration in 0..length {
                    runtime.word_registers[index.index()][sample_offset] = iteration;
                    Self::execute_control_block(
                        runtime,
                        program,
                        body,
                        sample_offset,
                        sample_index,
                    )?;
                    for (next, output) in next.iter().zip(&body.outputs) {
                        let value = execution_group_read(runtime, *output, sample_offset);
                        execution_group_write(runtime, *next, sample_offset, value);
                    }
                    for (accumulator, next) in accumulators.iter().zip(next.iter()) {
                        let value = execution_group_read(runtime, *next, sample_offset);
                        execution_group_write(runtime, *accumulator, sample_offset, value);
                    }
                }
            }
            Instruction::RuntimeMatch { arms, results } => {
                let mut selected = None;
                for arm in arms {
                    if arm.condition.is_none_or(|condition| {
                        runtime.predicate_registers[condition.index()][sample_offset]
                    }) {
                        selected = Some(arm);
                        break;
                    }
                }
                let Some(selected) = selected else {
                    return Err(VmRuntimeError::CheckFailed {
                        instruction: instruction_index,
                        sample_index,
                    });
                };
                Self::execute_control_block(
                    runtime,
                    program,
                    &selected.body,
                    sample_offset,
                    sample_index,
                )?;
                for (result, output) in results.iter().zip(&selected.body.outputs) {
                    let value = execution_group_read(runtime, *output, sample_offset);
                    execution_group_write(runtime, *result, sample_offset, value);
                }
            }
            Instruction::SetOutput { src } => {
                let OutputLayout::Mono(output) = program.output else {
                    panic!("verified mono output must have mono layout");
                };
                let value = runtime.audio_registers[src.index()][sample_offset];
                if !value.is_finite() {
                    return Err(VmRuntimeError::NonFiniteOutput { sample_index });
                }
                runtime.audio_registers[output.index()][sample_offset] = value;
            }
            Instruction::SetStereoOutput {
                src_left,
                src_right,
            } => {
                let OutputLayout::Stereo { left, right } = program.output else {
                    panic!("verified stereo output must have stereo layout");
                };
                let left_value = runtime.audio_registers[src_left.index()][sample_offset];
                let right_value = runtime.audio_registers[src_right.index()][sample_offset];
                if !left_value.is_finite() || !right_value.is_finite() {
                    return Err(VmRuntimeError::NonFiniteOutput { sample_index });
                }
                runtime.audio_registers[left.index()][sample_offset] = left_value;
                runtime.audio_registers[right.index()][sample_offset] = right_value;
            }
        }
        Ok(())
    }

    pub fn render_into(&mut self, output: &mut [f32]) -> Result<(), VmRuntimeError> {
        self.render_internal(output, None)
    }

    pub fn render_with_events_into(
        &mut self,
        input: &mut OfflineEventInput,
        output: &mut [f32],
    ) -> Result<(), VmRuntimeError> {
        self.render_internal(output, Some(input))
    }

    fn render_internal(
        &mut self,
        output: &mut [f32],
        mut input: Option<&mut OfflineEventInput>,
    ) -> Result<(), VmRuntimeError> {
        if self.poisoned {
            return Err(VmRuntimeError::Poisoned);
        }
        if output.is_empty() {
            return Ok(());
        }

        let program = self.program.get();
        let channels = program.output.channels();
        if channels == 2 && !output.len().is_multiple_of(2) {
            return Err(VmRuntimeError::InvalidInterleavedBlock {
                length: output.len(),
            });
        }
        let frames = output.len() / channels;
        if frames > self.config.block_size {
            return Err(VmRuntimeError::BlockTooLarge {
                requested: frames,
                maximum: self.config.block_size,
            });
        }

        let block_start = self.sample_index;
        let block_length =
            u64::try_from(frames).map_err(|_| VmRuntimeError::SampleIndexOverflow)?;
        let next_sample_index = block_start
            .checked_add(block_length)
            .ok_or(VmRuntimeError::SampleIndexOverflow)?;

        let mut pre_dispatch_failure = false;
        let dispatch = (|| -> Result<(), VmRuntimeError> {
            for sample_offset in 0..frames {
                let sample_index = block_start + sample_offset as u64;
                self.store_checkpoint_touched.fill(false);
                if let Err(error) = self.events.begin_frame(input.as_deref_mut(), sample_index) {
                    pre_dispatch_failure = error.pre_dispatch;
                    return Err(VmRuntimeError::Event(error.error));
                }

                let mut runtime = ExecutionRuntime {
                    scalar_registers: &mut self.scalar_registers,
                    audio_registers: &mut self.audio_registers,
                    wide_registers: &mut self.wide_registers,
                    word_registers: &mut self.word_registers,
                    predicate_registers: &mut self.predicate_registers,
                    stores: &mut self.stores,
                    store_checkpoints: &mut self.store_checkpoints,
                    store_checkpoint_touched: &mut self.store_checkpoint_touched,
                    sequences: &mut self.sequences,
                    states: &mut self.states,
                    events: &mut self.events,
                    config: self.config,
                };
                for instruction_index in 0..program.instructions.len() {
                    Self::execute_instruction(
                        &mut runtime,
                        program,
                        instruction_index,
                        &program.instructions[instruction_index],
                        sample_offset,
                        sample_index,
                    )?;
                }
                self.events.commit_frame();
            }
            Ok(())
        })();
        if let Err(error) = dispatch {
            if !pre_dispatch_failure {
                for (store, touched) in self.store_checkpoint_touched.iter().copied().enumerate() {
                    if touched {
                        self.stores[store].clone_from_slice(&self.store_checkpoints[store]);
                    }
                }
                self.store_checkpoint_touched.fill(false);
                self.events.rollback();
                self.poisoned = true;
            }
            return Err(error);
        }

        match program.output {
            OutputLayout::Mono(register) => {
                output.copy_from_slice(&self.audio_registers[register.index()][..frames]);
            }
            OutputLayout::Stereo { left, right } => {
                for frame in 0..frames {
                    output[frame * 2] = self.audio_registers[left.index()][frame];
                    output[frame * 2 + 1] = self.audio_registers[right.index()][frame];
                }
            }
        }

        self.sample_index = next_sample_index;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RenderConfig, compile};

    #[test]
    fn spec_4_8_9_failed_last_group_field_leaves_all_current_slots_unchanged() {
        let source = r#"
type State = { a: Sig64, b: Sig64 };
let invalid = wide(1 / narrow(phase(0)));
let out = narrow(feedback(previous: State, State { a: 1, b: 2 }) {
  step(previous.a, State { a: previous.a + 1, b: invalid })
});
render 1ms;
"#;
        let program = compile(source, RenderConfig::default())
            .unwrap()
            .result
            .expect("record feedback source must compile");
        let states: Vec<_> = program
            .bytecode
            .instructions
            .iter()
            .filter_map(|instruction| match instruction {
                Instruction::FeedbackGroupRead { field, state, .. } => Some((*field, *state)),
                _ => None,
            })
            .collect();
        assert_eq!(states.len(), 2);
        let mut vm = Vm::new(&program.bytecode, VmConfig::default()).unwrap();
        assert_eq!(
            vm.render_into(&mut [0.0]),
            Err(VmRuntimeError::NonFiniteState {
                instruction: program
                    .bytecode
                    .instructions
                    .iter()
                    .position(|instruction| matches!(
                        instruction,
                        Instruction::FeedbackGroupCommit { .. }
                    ))
                    .unwrap(),
                state: states[1].1,
                sample_index: 0,
            })
        );
        for (field, state) in states {
            let NodeState::WideFeedback(feedback) = vm.states[state.index()]
                .as_ref()
                .expect("group state must remain initialized")
            else {
                panic!("Sig64 group field must use wide feedback");
            };
            assert_eq!(feedback.current(), if field == 0 { 1.0 } else { 2.0 });
        }
    }

    #[test]
    fn spec_4_11_failed_frame_rolls_back_store_and_preserves_prior_commit() {
        let source = r#"
let bank: Store<Sig, 1> = store_from_seq([0.1]);
let counter = feedback(previous: U64, u64(0)) { previous + 0x1 };
let changed = store_set(bank, u64(0), narrow_u64(counter));
let checked = ensure(counter == 0x1);
let out = store_get(bank, u64(0));
render 0.125ms;
"#;
        let program = compile(source, RenderConfig::default())
            .unwrap()
            .result
            .expect("Store rollback source must compile");
        let mut vm = Vm::new(&program.bytecode, VmConfig::default()).unwrap();
        let error = vm
            .render_into(&mut [0.0, 0.0])
            .expect_err("the second frame must fail");
        assert!(matches!(
            error,
            VmRuntimeError::CheckFailed {
                sample_index: 1,
                ..
            }
        ));
        assert!(matches!(vm.stores[0][0], StoreValue::Audio(value) if value == 1.0));
    }

    #[test]
    fn spec_4_11_failed_loop_rolls_back_store_to_prior_committed_frame() {
        let source = r#"
let values: Seq<Sig, 2> = [0.1, 0.2];
let bank: Store<Sig, 1> = store_from_seq([0.0]);
let counter = feedback(previous: U64, u64(0)) { previous + 0x1 };
let effects = each_seq(values, (element) => {
  let changed = store_set(bank, u64(0), element);
  let checked = ensure(counter == 0x1);
  changed
});
let out = store_get(bank, u64(0));
render 0.125ms;
"#;
        let program = compile(source, RenderConfig::default())
            .unwrap()
            .result
            .expect("bounded loop rollback source must compile");
        let mut vm = Vm::new(&program.bytecode, VmConfig::default()).unwrap();
        vm.render_into(&mut [0.0])
            .expect("the first loop frame must commit");
        let error = vm
            .render_into(&mut [0.0])
            .expect_err("the next loop frame must fail after its first mutation");
        assert!(matches!(
            error,
            VmRuntimeError::CheckFailed {
                sample_index: 1,
                ..
            }
        ));
        assert!(matches!(vm.stores[0][0], StoreValue::Audio(value) if value == 0.2));
    }
}
