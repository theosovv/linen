use std::{error::Error, fmt, sync::Arc};

use crate::{
    bytecode::{
        self, BinaryOp, Bytecode, BytecodeVerifyError, FeedbackInitial, FeedbackOperand,
        GroupOperand, Instruction, LazyBlock, MinMaxOp, Operand, OutputLayout, StateId,
        UnaryMathOp,
    },
    dsp::{Delay, Feedback, Phase, WideFeedback, WordFeedback},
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
    states: Vec<Option<NodeState>>,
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
        }
    }
}

impl Error for VmCreateError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidConfiguration(error) => Some(error),
            Self::InvalidBytecode(error) => Some(error),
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

struct LazyRuntime<'a> {
    scalar_registers: &'a mut [f64],
    audio_registers: &'a mut [Vec<f32>],
    wide_registers: &'a mut [Vec<f64>],
    word_registers: &'a mut [Vec<u64>],
    predicate_registers: &'a mut [Vec<bool>],
    sample_rate: u32,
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

fn checked_allocation_bytes(count: usize, element_size: usize) -> Result<usize, VmCreateError> {
    let bytes = count
        .checked_mul(element_size)
        .ok_or(VmCreateError::SizeOverflow)?;

    if bytes > isize::MAX as usize {
        return Err(VmCreateError::SizeOverflow);
    }

    Ok(bytes)
}

impl Vm<'static> {
    pub(crate) fn new_owned<P>(program: Arc<P>, config: VmConfig) -> Result<Self, VmCreateError>
    where
        P: SharedBytecode + 'static,
    {
        Self::from_source(BytecodeSource::Shared(program), config)
    }
}

impl<'program> Vm<'program> {
    pub fn new(program: &'program Bytecode, config: VmConfig) -> Result<Self, VmCreateError> {
        Self::from_source(BytecodeSource::Borrowed(program), config)
    }

    fn from_source(
        source: BytecodeSource<'program>,
        config: VmConfig,
    ) -> Result<Self, VmCreateError> {
        config.validate()?;
        let program = source.get();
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
        if program.event_memory_bytes > config.max_event_memory_bytes {
            return Err(VmCreateError::EventMemoryLimit {
                requested: program.event_memory_bytes,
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
            program.event_memory_bytes,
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
        for instruction in &program.instructions {
            if let Instruction::Delay { frames, .. } = instruction {
                let bytes = checked_allocation_bytes(*frames, size_of::<f32>())?;
                delay_buffer_bytes = delay_buffer_bytes
                    .checked_add(bytes)
                    .ok_or(VmCreateError::SizeOverflow)?;
            }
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
        for instruction in &program.instructions {
            match instruction {
                Instruction::Delay { frames, state, .. } => {
                    states[state.index()] = Some(NodeState::Delay(Delay::new(*frames)));
                }
                Instruction::FeedbackRead { initial, state, .. } => {
                    states[state.index()] = Some(NodeState::Feedback(Feedback::new(*initial)));
                }
                Instruction::Phase { state, .. } => {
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
            }
        }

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
            states,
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

    pub fn render_into(&mut self, output: &mut [f32]) -> Result<(), VmRuntimeError> {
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

        let dispatch = (|| -> Result<(), VmRuntimeError> {
            for sample_offset in 0..frames {
                let sample_index = block_start + sample_offset as u64;
                self.store_checkpoint_touched.fill(false);

                for (instruction_index, instruction) in program.instructions.iter().enumerate() {
                    match instruction {
                        Instruction::ConstScalar { dst, value } => {
                            self.scalar_registers[dst.index()] = *value;
                        }
                        Instruction::NegScalar { dst, src } => {
                            self.scalar_registers[dst.index()] =
                                -self.scalar_registers[src.index()];
                        }
                        Instruction::BinaryScalar { op, dst, lhs, rhs } => {
                            let lhs = self.scalar_registers[lhs.index()];
                            let rhs = self.scalar_registers[rhs.index()];
                            self.scalar_registers[dst.index()] = match op {
                                BinaryOp::Add => lhs + rhs,
                                BinaryOp::Subtract => lhs - rhs,
                                BinaryOp::Multiply => lhs * rhs,
                                BinaryOp::Divide => lhs / rhs,
                            };
                        }
                        Instruction::Lift { dst, src } => {
                            self.audio_registers[dst.index()][sample_offset] =
                                self.scalar_registers[src.index()] as f32;
                        }
                        Instruction::NegAudio { dst, src } => {
                            self.audio_registers[dst.index()][sample_offset] =
                                -self.audio_registers[src.index()][sample_offset];
                        }
                        Instruction::BinaryAudio { op, dst, lhs, rhs } => {
                            let lhs = operand_at(
                                *lhs,
                                sample_offset,
                                &self.scalar_registers,
                                &self.audio_registers,
                            );
                            let rhs = operand_at(
                                *rhs,
                                sample_offset,
                                &self.scalar_registers,
                                &self.audio_registers,
                            );
                            self.audio_registers[dst.index()][sample_offset] = match op {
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
                            let left = self.audio_registers[src_left.index()][sample_offset];
                            let right = self.audio_registers[src_right.index()][sample_offset];
                            self.audio_registers[dst_left.index()][sample_offset] = left;
                            self.audio_registers[dst_right.index()][sample_offset] = right;
                        }
                        Instruction::Delay {
                            dst, input, state, ..
                        } => {
                            let input = operand_at(
                                *input,
                                sample_offset,
                                &self.scalar_registers,
                                &self.audio_registers,
                            );
                            let node_state = self.states[state.index()]
                                .as_mut()
                                .expect("verified state slot must be initialized");
                            let NodeState::Delay(delay) = node_state else {
                                panic!("verified delay instruction must match its state");
                            };
                            let sample = delay.next_sample(input).map_err(|_| {
                                VmRuntimeError::NonFiniteState {
                                    instruction: instruction_index,
                                    state: *state,
                                    sample_index,
                                }
                            })?;
                            self.audio_registers[dst.index()][sample_offset] = sample;
                        }
                        Instruction::FeedbackRead { dst, state, .. } => {
                            let node_state = self.states[state.index()]
                                .as_ref()
                                .expect("verified state slot must be initialized");
                            let NodeState::Feedback(feedback) = node_state else {
                                panic!("verified feedback read must match its state");
                            };
                            self.audio_registers[dst.index()][sample_offset] = feedback.read();
                        }
                        Instruction::FeedbackWrite { dst, value, state } => {
                            let value = operand_at(
                                *value,
                                sample_offset,
                                &self.scalar_registers,
                                &self.audio_registers,
                            );
                            let node_state = self.states[state.index()]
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
                            self.audio_registers[dst.index()][sample_offset] = value;
                        }
                        Instruction::ConstWide { dst, value } => {
                            self.wide_registers[dst.index()][sample_offset] = *value;
                        }
                        Instruction::ConstWord { dst, value } => {
                            self.word_registers[dst.index()][sample_offset] = *value;
                        }
                        Instruction::ConstPredicate { dst, value } => {
                            self.predicate_registers[dst.index()][sample_offset] = *value;
                        }
                        Instruction::LiftWide { dst, src } => {
                            self.wide_registers[dst.index()][sample_offset] =
                                self.scalar_registers[src.index()];
                        }
                        Instruction::WideFromAudio { dst, src } => {
                            self.wide_registers[dst.index()][sample_offset] =
                                f64::from(operand_at(
                                    *src,
                                    sample_offset,
                                    &self.scalar_registers,
                                    &self.audio_registers,
                                ));
                        }
                        Instruction::NarrowToAudio { dst, src } => {
                            self.audio_registers[dst.index()][sample_offset] =
                                self.wide_registers[src.index()][sample_offset] as f32;
                        }
                        Instruction::NarrowWordToAudio { dst, src } => {
                            self.audio_registers[dst.index()][sample_offset] =
                                self.word_registers[src.index()][sample_offset] as f32;
                        }
                        Instruction::WordFromScalar { dst, src } => {
                            self.word_registers[dst.index()][sample_offset] =
                                self.scalar_registers[src.index()] as u64;
                        }
                        Instruction::SampleRate { dst } => {
                            self.wide_registers[dst.index()][sample_offset] =
                                f64::from(self.config.sample_rate);
                        }
                        Instruction::EnsureFiniteWide { dst, src } => {
                            let value = self.wide_registers[src.index()][sample_offset];
                            if !value.is_finite() {
                                return Err(VmRuntimeError::NonFiniteValue {
                                    instruction: instruction_index,
                                    sample_index,
                                });
                            }
                            self.wide_registers[dst.index()][sample_offset] = value;
                        }
                        Instruction::Ensure { dst, condition } => {
                            let condition =
                                self.predicate_registers[condition.index()][sample_offset];

                            if !condition {
                                return Err(VmRuntimeError::CheckFailed {
                                    instruction: instruction_index,
                                    sample_index,
                                });
                            }

                            self.predicate_registers[dst.index()][sample_offset] = true;
                        }
                        Instruction::EnsureFiniteAudio { dst, src } => {
                            let value = operand_at(
                                *src,
                                sample_offset,
                                &self.scalar_registers,
                                &self.audio_registers,
                            );
                            if !value.is_finite() {
                                return Err(VmRuntimeError::NonFiniteValue {
                                    instruction: instruction_index,
                                    sample_index,
                                });
                            }
                            self.audio_registers[dst.index()][sample_offset] = value;
                        }
                        Instruction::UnaryWideMath { op, dst, src } => {
                            let value = self.wide_registers[src.index()][sample_offset];
                            self.wide_registers[dst.index()][sample_offset] =
                                unary_math_f64(*op, value);
                        }
                        Instruction::UnaryAudioMath { op, dst, src } => {
                            let value = operand_at(
                                *src,
                                sample_offset,
                                &self.scalar_registers,
                                &self.audio_registers,
                            );
                            self.audio_registers[dst.index()][sample_offset] =
                                unary_math_f32(*op, value);
                        }
                        Instruction::BinaryWideMath { op, dst, lhs, rhs } => {
                            let lhs = self.wide_registers[lhs.index()][sample_offset];
                            let rhs = self.wide_registers[rhs.index()][sample_offset];
                            self.wide_registers[dst.index()][sample_offset] =
                                min_max_f64(*op, lhs, rhs);
                        }
                        Instruction::BinaryAudioMath { op, dst, lhs, rhs } => {
                            let lhs = operand_at(
                                *lhs,
                                sample_offset,
                                &self.scalar_registers,
                                &self.audio_registers,
                            );
                            let rhs = operand_at(
                                *rhs,
                                sample_offset,
                                &self.scalar_registers,
                                &self.audio_registers,
                            );
                            self.audio_registers[dst.index()][sample_offset] =
                                min_max_f32(*op, lhs, rhs);
                        }
                        Instruction::Phase { dst, freq, state } => {
                            let frequency = operand_at(
                                *freq,
                                sample_offset,
                                &self.scalar_registers,
                                &self.audio_registers,
                            );
                            let node_state = self.states[state.index()]
                                .as_mut()
                                .expect("verified state slot must be initialized");
                            let NodeState::Phase(phase) = node_state else {
                                panic!("verified phase instruction must match its state");
                            };
                            let sample = phase
                                .next_sample(f64::from(frequency), self.config.sample_rate)
                                .map_err(|_| VmRuntimeError::NonFiniteFrequency {
                                    instruction: instruction_index,
                                    state: *state,
                                    sample_index,
                                })?;
                            self.wide_registers[dst.index()][sample_offset] = sample;
                        }
                        Instruction::PhaseStep { dst, freq } => {
                            let frequency = operand_at(
                                *freq,
                                sample_offset,
                                &self.scalar_registers,
                                &self.audio_registers,
                            );
                            if !frequency.is_finite() {
                                return Err(VmRuntimeError::NonFiniteValue {
                                    instruction: instruction_index,
                                    sample_index,
                                });
                            }
                            self.wide_registers[dst.index()][sample_offset] =
                                f64::from(frequency) / f64::from(self.config.sample_rate);
                        }
                        Instruction::SelectWide {
                            condition,
                            dst,
                            when_true,
                            when_false,
                        } => {
                            let source =
                                if self.predicate_registers[condition.index()][sample_offset] {
                                    when_true
                                } else {
                                    when_false
                                };
                            self.wide_registers[dst.index()][sample_offset] =
                                self.wide_registers[source.index()][sample_offset];
                        }
                        Instruction::SelectAudio {
                            condition,
                            dst,
                            when_true,
                            when_false,
                        } => {
                            let source =
                                if self.predicate_registers[condition.index()][sample_offset] {
                                    *when_true
                                } else {
                                    *when_false
                                };
                            self.audio_registers[dst.index()][sample_offset] = operand_at(
                                source,
                                sample_offset,
                                &self.scalar_registers,
                                &self.audio_registers,
                            );
                        }
                        Instruction::SelectWord {
                            condition,
                            dst,
                            when_true,
                            when_false,
                        } => {
                            let source =
                                if self.predicate_registers[condition.index()][sample_offset] {
                                    when_true
                                } else {
                                    when_false
                                };
                            self.word_registers[dst.index()][sample_offset] =
                                self.word_registers[source.index()][sample_offset];
                        }
                        Instruction::SelectPredicate {
                            condition,
                            dst,
                            when_true,
                            when_false,
                        } => {
                            let source =
                                if self.predicate_registers[condition.index()][sample_offset] {
                                    when_true
                                } else {
                                    when_false
                                };
                            self.predicate_registers[dst.index()][sample_offset] =
                                self.predicate_registers[source.index()][sample_offset];
                        }
                        Instruction::BoundsCheck {
                            dst,
                            index,
                            store,
                            capacity,
                        } => {
                            let index = self.word_registers[index.index()][sample_offset];
                            if index >= *capacity {
                                return Err(VmRuntimeError::BoundsCheckFailed {
                                    instruction: instruction_index,
                                    store: *store,
                                    capacity: *capacity,
                                    index,
                                    sample_index,
                                });
                            }
                            self.word_registers[dst.index()][sample_offset] = index;
                        }
                        Instruction::StoreGet {
                            dst,
                            store,
                            index,
                            leaf,
                        } => {
                            let index = self.word_registers[index.index()][sample_offset];
                            let descriptor = &self.program.get().stores[*store];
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
                            let value = self.stores[*store][position];
                            match (dst, value) {
                                (GroupOperand::Audio(dst), StoreValue::Audio(value)) => {
                                    self.audio_registers[dst.index()][sample_offset] = value;
                                }
                                (GroupOperand::Wide(dst), StoreValue::Wide(value)) => {
                                    self.wide_registers[dst.index()][sample_offset] = value;
                                }
                                (GroupOperand::Word(dst), StoreValue::Word(value)) => {
                                    self.word_registers[dst.index()][sample_offset] = value;
                                }
                                (GroupOperand::Predicate(dst), StoreValue::Predicate(value)) => {
                                    self.predicate_registers[dst.index()][sample_offset] = value;
                                }
                                _ => panic!("verified StoreGet type must match its descriptor"),
                            }
                        }
                        Instruction::StoreSet {
                            store,
                            index,
                            values,
                        } => {
                            if !self.store_checkpoint_touched[*store] {
                                self.store_checkpoints[*store]
                                    .clone_from_slice(&self.stores[*store]);
                                self.store_checkpoint_touched[*store] = true;
                            }
                            let index = self.word_registers[index.index()][sample_offset];
                            let descriptor = &self.program.get().stores[*store];
                            if index >= descriptor.capacity {
                                return Err(VmRuntimeError::BoundsCheckFailed {
                                    instruction: instruction_index,
                                    store: Some(*store),
                                    capacity: descriptor.capacity,
                                    index,
                                    sample_index,
                                });
                            }
                            let base = index as usize * descriptor.leaves_per_element;
                            for (leaf, value) in values.iter().enumerate() {
                                let runtime = LazyRuntime {
                                    scalar_registers: &mut self.scalar_registers,
                                    audio_registers: &mut self.audio_registers,
                                    wide_registers: &mut self.wide_registers,
                                    word_registers: &mut self.word_registers,
                                    predicate_registers: &mut self.predicate_registers,
                                    sample_rate: self.config.sample_rate,
                                };
                                let value = feedback_read(&runtime, *value, sample_offset);
                                self.stores[*store][base + leaf] = StoreValue::from_feedback(value);
                            }
                        }
                        Instruction::NegWide { dst, src } => {
                            self.wide_registers[dst.index()][sample_offset] =
                                -self.wide_registers[src.index()][sample_offset];
                        }
                        Instruction::BinaryWide { op, dst, lhs, rhs } => {
                            let lhs = self.wide_registers[lhs.index()][sample_offset];
                            let rhs = self.wide_registers[rhs.index()][sample_offset];
                            self.wide_registers[dst.index()][sample_offset] = match op {
                                BinaryOp::Add => lhs + rhs,
                                BinaryOp::Subtract => lhs - rhs,
                                BinaryOp::Multiply => lhs * rhs,
                                BinaryOp::Divide => lhs / rhs,
                            };
                        }
                        Instruction::NegWord { dst, src } => {
                            self.word_registers[dst.index()][sample_offset] =
                                self.word_registers[src.index()][sample_offset].wrapping_neg();
                        }
                        Instruction::BinaryWord { op, dst, lhs, rhs } => {
                            let lhs = self.word_registers[lhs.index()][sample_offset];
                            let rhs = self.word_registers[rhs.index()][sample_offset];
                            self.word_registers[dst.index()][sample_offset] = match op {
                                BinaryOp::Add => lhs.wrapping_add(rhs),
                                BinaryOp::Subtract => lhs.wrapping_sub(rhs),
                                BinaryOp::Multiply => lhs.wrapping_mul(rhs),
                                BinaryOp::Divide => {
                                    panic!("verified U64 bytecode cannot contain division")
                                }
                            };
                        }
                        Instruction::WordBinary { op, dst, lhs, rhs } => {
                            let lhs = self.word_registers[lhs.index()][sample_offset];
                            let rhs = self.word_registers[rhs.index()][sample_offset];
                            self.word_registers[dst.index()][sample_offset] = match op {
                                WordOp::Xor => lhs ^ rhs,
                                WordOp::ShiftLeft => lhs.wrapping_shl(rhs as u32),
                                WordOp::ShiftRight => lhs.wrapping_shr(rhs as u32),
                            };
                        }
                        Instruction::CompareWide { op, dst, lhs, rhs } => {
                            let lhs = self.wide_registers[lhs.index()][sample_offset];
                            let rhs = self.wide_registers[rhs.index()][sample_offset];
                            self.predicate_registers[dst.index()][sample_offset] =
                                compare_values(*op, lhs, rhs);
                        }
                        Instruction::CompareAudio { op, dst, lhs, rhs } => {
                            let lhs = operand_at(
                                *lhs,
                                sample_offset,
                                &self.scalar_registers,
                                &self.audio_registers,
                            );
                            let rhs = operand_at(
                                *rhs,
                                sample_offset,
                                &self.scalar_registers,
                                &self.audio_registers,
                            );
                            self.predicate_registers[dst.index()][sample_offset] =
                                compare_values(*op, lhs, rhs);
                        }
                        Instruction::CompareWord { op, dst, lhs, rhs } => {
                            let lhs = self.word_registers[lhs.index()][sample_offset];
                            let rhs = self.word_registers[rhs.index()][sample_offset];
                            self.predicate_registers[dst.index()][sample_offset] =
                                compare_values(*op, lhs, rhs);
                        }
                        Instruction::FeedbackWideRead { dst, state, .. } => {
                            let node_state = self.states[state.index()]
                                .as_ref()
                                .expect("verified state slot must be initialized");
                            let NodeState::WideFeedback(feedback) = node_state else {
                                panic!("verified wide feedback read must match its state");
                            };
                            self.wide_registers[dst.index()][sample_offset] = feedback.current();
                        }
                        Instruction::FeedbackWideWrite { dst, value, state } => {
                            let value = self.wide_registers[value.index()][sample_offset];
                            let node_state = self.states[state.index()]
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
                            self.wide_registers[dst.index()][sample_offset] = value;
                        }
                        Instruction::FeedbackWordRead { dst, state, .. } => {
                            let node_state = self.states[state.index()]
                                .as_ref()
                                .expect("verified state slot must be initialized");
                            let NodeState::WordFeedback(feedback) = node_state else {
                                panic!("verified word feedback read must match its state");
                            };
                            self.word_registers[dst.index()][sample_offset] = feedback.current();
                        }
                        Instruction::FeedbackWordWrite { dst, value, state } => {
                            let value = self.word_registers[value.index()][sample_offset];
                            let node_state = self.states[state.index()]
                                .as_mut()
                                .expect("verified state slot must be initialized");
                            let NodeState::WordFeedback(feedback) = node_state else {
                                panic!("verified word feedback write must match its state");
                            };
                            feedback.write(value);
                            self.word_registers[dst.index()][sample_offset] = value;
                        }
                        Instruction::FeedbackGroupRead { dst, state, .. } => {
                            let node_state = self.states[state.index()]
                                .as_ref()
                                .expect("verified group state slot must be initialized");
                            let value = match node_state {
                                NodeState::Feedback(feedback) => GroupValue::Audio(feedback.read()),
                                NodeState::WideFeedback(feedback) => {
                                    GroupValue::Wide(feedback.current())
                                }
                                NodeState::WordFeedback(feedback) => {
                                    GroupValue::Word(feedback.current())
                                }
                                _ => panic!("verified group read must match its state"),
                            };
                            let mut runtime = LazyRuntime {
                                scalar_registers: &mut self.scalar_registers,
                                audio_registers: &mut self.audio_registers,
                                wide_registers: &mut self.wide_registers,
                                word_registers: &mut self.word_registers,
                                predicate_registers: &mut self.predicate_registers,
                                sample_rate: self.config.sample_rate,
                            };
                            group_write(&mut runtime, *dst, sample_offset, value);
                        }
                        Instruction::FeedbackGroupWrite { dst, value, .. } => {
                            let mut runtime = LazyRuntime {
                                scalar_registers: &mut self.scalar_registers,
                                audio_registers: &mut self.audio_registers,
                                wide_registers: &mut self.wide_registers,
                                word_registers: &mut self.word_registers,
                                predicate_registers: &mut self.predicate_registers,
                                sample_rate: self.config.sample_rate,
                            };
                            let value = feedback_read(&runtime, *value, sample_offset);
                            group_write(&mut runtime, *dst, sample_offset, value);
                        }
                        Instruction::FeedbackGroupCommit {
                            fields, outputs, ..
                        } => {
                            {
                                let runtime = LazyRuntime {
                                    scalar_registers: &mut self.scalar_registers,
                                    audio_registers: &mut self.audio_registers,
                                    wide_registers: &mut self.wide_registers,
                                    word_registers: &mut self.word_registers,
                                    predicate_registers: &mut self.predicate_registers,
                                    sample_rate: self.config.sample_rate,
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
                                        scalar_registers: &mut self.scalar_registers,
                                        audio_registers: &mut self.audio_registers,
                                        wide_registers: &mut self.wide_registers,
                                        word_registers: &mut self.word_registers,
                                        predicate_registers: &mut self.predicate_registers,
                                        sample_rate: self.config.sample_rate,
                                    };
                                    feedback_read(&runtime, field.value, sample_offset)
                                };
                                let node_state = self.states[field.state.index()]
                                    .as_mut()
                                    .expect("verified group state slot must be initialized");
                                match (node_state, value) {
                                    (NodeState::Feedback(feedback), GroupValue::Audio(value)) => {
                                        feedback.write(value).expect(
                                            "validated group audio value must commit successfully",
                                        );
                                    }
                                    (
                                        NodeState::WideFeedback(feedback),
                                        GroupValue::Wide(value),
                                    ) => {
                                        feedback.write(value).expect(
                                            "validated group wide value must commit successfully",
                                        );
                                    }
                                    (
                                        NodeState::WordFeedback(feedback),
                                        GroupValue::Word(value),
                                    ) => {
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
                            let block =
                                if self.predicate_registers[condition.index()][sample_offset] {
                                    when_true
                                } else {
                                    when_false
                                };
                            let runtime = &mut LazyRuntime {
                                scalar_registers: &mut self.scalar_registers,
                                audio_registers: &mut self.audio_registers,
                                wide_registers: &mut self.wide_registers,
                                word_registers: &mut self.word_registers,
                                predicate_registers: &mut self.predicate_registers,
                                sample_rate: self.config.sample_rate,
                            };
                            Self::execute_lazy_block(runtime, block, sample_offset, sample_index)?;
                            let value = group_read(runtime, block.output, sample_offset);
                            group_write(runtime, *dst, sample_offset, value);
                        }
                        Instruction::SetOutput { src } => {
                            let OutputLayout::Mono(output) = program.output else {
                                panic!("verified mono output must have mono layout");
                            };
                            let value = self.audio_registers[src.index()][sample_offset];
                            if !value.is_finite() {
                                return Err(VmRuntimeError::NonFiniteOutput { sample_index });
                            }
                            self.audio_registers[output.index()][sample_offset] = value;
                        }
                        Instruction::SetStereoOutput {
                            src_left,
                            src_right,
                        } => {
                            let OutputLayout::Stereo { left, right } = program.output else {
                                panic!("verified stereo output must have stereo layout");
                            };
                            let left_value = self.audio_registers[src_left.index()][sample_offset];
                            let right_value =
                                self.audio_registers[src_right.index()][sample_offset];
                            if !left_value.is_finite() || !right_value.is_finite() {
                                return Err(VmRuntimeError::NonFiniteOutput { sample_index });
                            }
                            self.audio_registers[left.index()][sample_offset] = left_value;
                            self.audio_registers[right.index()][sample_offset] = right_value;
                        }
                    }
                }
            }
            Ok(())
        })();
        if let Err(error) = dispatch {
            for (store, touched) in self.store_checkpoint_touched.iter().copied().enumerate() {
                if touched {
                    self.stores[store].clone_from_slice(&self.store_checkpoints[store]);
                }
            }
            self.store_checkpoint_touched.fill(false);
            self.poisoned = true;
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
}
