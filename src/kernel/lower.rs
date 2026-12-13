use std::{collections::BTreeMap, error::Error, fmt};

use crate::{
    bytecode::{
        self, AudioRegister, BinaryOp, Bytecode, BytecodeVerifyError, FeedbackInitial,
        FeedbackOperand, GroupOperand, Instruction, LazyBlock, Operand, OutputLayout,
        PredicateRegister, StateId,
    },
    ir::NodeOrigin,
};

use super::{
    BlockId, ConversionOp, FrameKernelIr, KernelBlock, KernelGroupField, KernelOp, KernelOperation,
    KernelOutput, KernelVerifyError, OperationId, ScalarType, ScalarValue, StateDescriptor,
    ValueCounts, ValueId, verify,
};

#[derive(Clone, Debug, PartialEq)]
pub enum KernelLowerError {
    InvalidBytecode(BytecodeVerifyError),
    MissingState(StateId),
    InvalidKernel(KernelVerifyError),
}

impl fmt::Display for KernelLowerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidBytecode(error) => error.fmt(formatter),
            Self::MissingState(state) => {
                write!(formatter, "missing kernel state {}", state.index())
            }
            Self::InvalidKernel(error) => error.fmt(formatter),
        }
    }
}

impl Error for KernelLowerError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidBytecode(error) => Some(error),
            Self::InvalidKernel(error) => Some(error),
            Self::MissingState(_) => None,
        }
    }
}

impl From<BytecodeVerifyError> for KernelLowerError {
    fn from(error: BytecodeVerifyError) -> Self {
        Self::InvalidBytecode(error)
    }
}

impl From<KernelVerifyError> for KernelLowerError {
    fn from(error: KernelVerifyError) -> Self {
        Self::InvalidKernel(error)
    }
}

#[derive(Clone, Default)]
struct Registers {
    scalar: BTreeMap<usize, ValueId>,
    audio: BTreeMap<usize, ValueId>,
    wide: BTreeMap<usize, ValueId>,
    word: BTreeMap<usize, ValueId>,
    predicate: BTreeMap<usize, ValueId>,
}

impl Registers {
    fn get(&self, value: GroupOperand) -> ValueId {
        match value {
            GroupOperand::Scalar(register) => self.scalar[&register.index()],
            GroupOperand::Audio(register) => self.audio[&register.index()],
            GroupOperand::Wide(register) => self.wide[&register.index()],
            GroupOperand::Word(register) => self.word[&register.index()],
            GroupOperand::Predicate(register) => self.predicate[&register.index()],
        }
    }

    fn insert(&mut self, register: GroupOperand, value: ValueId) {
        match register {
            GroupOperand::Scalar(register) => self.scalar.insert(register.index(), value),
            GroupOperand::Audio(register) => self.audio.insert(register.index(), value),
            GroupOperand::Wide(register) => self.wide.insert(register.index(), value),
            GroupOperand::Word(register) => self.word.insert(register.index(), value),
            GroupOperand::Predicate(register) => self.predicate.insert(register.index(), value),
        };
    }
}

struct LazyOperands<'a> {
    condition: PredicateRegister,
    dst: GroupOperand,
    when_true: &'a LazyBlock,
    when_false: &'a LazyBlock,
}

#[derive(Clone, Copy)]
enum LegacyOscillator {
    Sine,
    Phasor,
    Saw,
    Square,
    Triangle,
    SawPolyblep,
    SquarePolyblep,
}

struct Lower {
    blocks: Vec<KernelBlock>,
    states: Vec<Option<StateDescriptor>>,
    value_counts: ValueCounts,
    source_instructions: Vec<usize>,
    origins: Option<Vec<NodeOrigin>>,
}

impl Lower {
    fn alloc(&mut self, ty: ScalarType) -> ValueId {
        self.value_counts.allocate(ty)
    }

    fn push(
        &mut self,
        block: BlockId,
        source_instruction: usize,
        origin: Option<&NodeOrigin>,
        kind: KernelOp,
    ) -> OperationId {
        let id = OperationId::new(self.source_instructions.len());
        self.source_instructions.push(source_instruction);
        if let Some(origins) = &mut self.origins {
            origins.push(
                origin
                    .expect("verified bytecode origin must exist for every lowered operation")
                    .clone(),
            );
        }
        self.blocks[block.index()]
            .operations
            .push(KernelOperation { id, kind });
        id
    }

    fn audio_operand(
        &mut self,
        block: BlockId,
        source_instruction: usize,
        origin: Option<&NodeOrigin>,
        registers: &Registers,
        operand: Operand,
    ) -> ValueId {
        match operand {
            Operand::Audio(register) => registers.audio[&register.index()],
            Operand::Scalar(register) => {
                let src = registers.scalar[&register.index()];
                let dst = self.alloc(ScalarType::F32);
                self.push(
                    block,
                    source_instruction,
                    origin,
                    KernelOp::Convert {
                        op: ConversionOp::F64ToF32,
                        dst,
                        src,
                    },
                );
                dst
            }
        }
    }

    fn feedback_operand(
        &mut self,
        block: BlockId,
        source_instruction: usize,
        origin: Option<&NodeOrigin>,
        registers: &Registers,
        operand: FeedbackOperand,
    ) -> ValueId {
        match operand {
            FeedbackOperand::Audio(operand) => {
                self.audio_operand(block, source_instruction, origin, registers, operand)
            }
            FeedbackOperand::Wide(register) => registers.wide[&register.index()],
            FeedbackOperand::Word(register) => registers.word[&register.index()],
            FeedbackOperand::Predicate(register) => registers.predicate[&register.index()],
        }
    }

    fn set_state(&mut self, state: StateId, descriptor: StateDescriptor) {
        self.states[state.index()] = Some(descriptor);
    }

    fn allocate_state(&mut self, descriptor: StateDescriptor) -> StateId {
        let state = StateId::new(self.states.len());
        self.states.push(Some(descriptor));
        state
    }

    fn lower_lazy(
        &mut self,
        parent: BlockId,
        source_instruction: usize,
        origin: Option<&NodeOrigin>,
        registers: &mut Registers,
        lazy: LazyOperands<'_>,
    ) -> Result<(), KernelLowerError> {
        let LazyOperands {
            condition,
            dst,
            when_true,
            when_false,
        } = lazy;
        let condition = registers.predicate[&condition.index()];
        let dst_type = group_operand_type(dst);
        let destination = self.alloc(dst_type);
        let operation = OperationId::new(self.source_instructions.len());
        self.source_instructions.push(source_instruction);
        if let Some(origins) = &mut self.origins {
            origins.push(origin.expect("verified lazy origin must exist").clone());
        }
        let keep_origins = self.origins.is_some();
        let true_block =
            self.lower_lazy_block(source_instruction, registers, when_true, keep_origins)?;
        let false_block =
            self.lower_lazy_block(source_instruction, registers, when_false, keep_origins)?;
        self.blocks[parent.index()]
            .operations
            .push(KernelOperation {
                id: operation,
                kind: KernelOp::LazySelect {
                    condition,
                    dst: destination,
                    when_true: true_block,
                    when_false: false_block,
                },
            });
        registers.insert(dst, destination);
        Ok(())
    }

    fn lower_lazy_block(
        &mut self,
        source_instruction: usize,
        outer: &Registers,
        lazy: &LazyBlock,
        keep_origins: bool,
    ) -> Result<BlockId, KernelLowerError> {
        let id = BlockId::new(self.blocks.len());
        self.blocks.push(KernelBlock {
            operations: Vec::new(),
            output: None,
        });
        let mut registers = outer.clone();
        let origins = keep_origins.then_some(lazy.origins.as_slice());
        self.lower_instructions(
            id,
            source_instruction,
            &lazy.instructions,
            origins,
            &mut registers,
        )?;
        let output = registers.get(lazy.output);
        self.blocks[id.index()].output = Some(output);
        Ok(id)
    }

    fn lower_instructions(
        &mut self,
        block: BlockId,
        source_root: usize,
        instructions: &[Instruction],
        origins: Option<&[NodeOrigin]>,
        registers: &mut Registers,
    ) -> Result<(), KernelLowerError> {
        for (nested_index, instruction) in instructions.iter().enumerate() {
            let source_instruction = if source_root == usize::MAX {
                nested_index
            } else {
                source_root
            };
            let origin = origins.and_then(|origins| origins.get(nested_index));
            match instruction {
                Instruction::ConstScalar { dst, value } => {
                    let value_id = self.const_value(
                        block,
                        source_instruction,
                        origin,
                        ScalarValue::F64(*value),
                    );
                    registers.scalar.insert(dst.index(), value_id);
                }
                Instruction::Lift { dst, src } => {
                    let src = registers.scalar[&src.index()];
                    let value = self.convert(
                        block,
                        source_instruction,
                        origin,
                        ConversionOp::F64ToF32,
                        src,
                        ScalarType::F32,
                    );
                    registers.audio.insert(dst.index(), value);
                }
                Instruction::NegScalar { dst, src } => {
                    let src = registers.scalar[&src.index()];
                    let value =
                        self.negate(block, source_instruction, origin, src, ScalarType::F64);
                    registers.scalar.insert(dst.index(), value);
                }
                Instruction::NegAudio { dst, src } => {
                    let src = registers.audio[&src.index()];
                    let value =
                        self.negate(block, source_instruction, origin, src, ScalarType::F32);
                    registers.audio.insert(dst.index(), value);
                }
                Instruction::BinaryScalar { op, dst, lhs, rhs } => {
                    let lhs = registers.scalar[&lhs.index()];
                    let rhs = registers.scalar[&rhs.index()];
                    let value = self.binary(block, source_instruction, origin, *op, lhs, rhs);
                    registers.scalar.insert(dst.index(), value);
                }
                Instruction::BinaryAudio { op, dst, lhs, rhs } => {
                    let lhs =
                        self.audio_operand(block, source_instruction, origin, registers, *lhs);
                    let rhs =
                        self.audio_operand(block, source_instruction, origin, registers, *rhs);
                    let value = self.binary(block, source_instruction, origin, *op, lhs, rhs);
                    registers.audio.insert(dst.index(), value);
                }
                Instruction::MakeStereo {
                    dst_left,
                    dst_right,
                    src_left,
                    src_right,
                } => {
                    let left = registers.audio[&src_left.index()];
                    let right = registers.audio[&src_right.index()];
                    let left_value = self.convert(
                        block,
                        source_instruction,
                        origin,
                        ConversionOp::Copy,
                        left,
                        ScalarType::F32,
                    );
                    let right_value = self.convert(
                        block,
                        source_instruction,
                        origin,
                        ConversionOp::Copy,
                        right,
                        ScalarType::F32,
                    );
                    registers.audio.insert(dst_left.index(), left_value);
                    registers.audio.insert(dst_right.index(), right_value);
                }
                Instruction::Delay {
                    dst,
                    input,
                    frames,
                    state,
                } => {
                    let input =
                        self.audio_operand(block, source_instruction, origin, registers, *input);
                    let value = self.alloc(ScalarType::F32);
                    self.set_state(*state, StateDescriptor::Delay { frames: *frames });
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::Delay {
                            dst: value,
                            input,
                            state: *state,
                        },
                    );
                    registers.audio.insert(dst.index(), value);
                }
                Instruction::FeedbackRead {
                    dst,
                    initial,
                    state,
                } => {
                    let value = self.alloc(ScalarType::F32);
                    self.set_state(
                        *state,
                        StateDescriptor::Feedback {
                            initial: ScalarValue::F32(*initial),
                        },
                    );
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::FeedbackRead {
                            dst: value,
                            state: *state,
                        },
                    );
                    registers.audio.insert(dst.index(), value);
                }
                Instruction::FeedbackWrite { dst, value, state } => {
                    let value =
                        self.audio_operand(block, source_instruction, origin, registers, *value);
                    let destination = self.alloc(ScalarType::F32);
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::FeedbackWrite {
                            dst: destination,
                            value,
                            state: *state,
                        },
                    );
                    registers.audio.insert(dst.index(), destination);
                }
                Instruction::ConstWide { dst, value } => {
                    let value_id = self.const_value(
                        block,
                        source_instruction,
                        origin,
                        ScalarValue::F64(*value),
                    );
                    registers.wide.insert(dst.index(), value_id);
                }
                Instruction::ConstWord { dst, value } => {
                    let value_id = self.const_value(
                        block,
                        source_instruction,
                        origin,
                        ScalarValue::U64(*value),
                    );
                    registers.word.insert(dst.index(), value_id);
                }
                Instruction::ConstPredicate { dst, value } => {
                    let value_id = self.const_value(
                        block,
                        source_instruction,
                        origin,
                        ScalarValue::Bool(*value),
                    );
                    registers.predicate.insert(dst.index(), value_id);
                }
                Instruction::LiftWide { dst, src } => {
                    let src = registers.scalar[&src.index()];
                    let value = self.convert(
                        block,
                        source_instruction,
                        origin,
                        ConversionOp::Copy,
                        src,
                        ScalarType::F64,
                    );
                    registers.wide.insert(dst.index(), value);
                }
                Instruction::WideFromAudio { dst, src } => {
                    let src =
                        self.audio_operand(block, source_instruction, origin, registers, *src);
                    let value = self.convert(
                        block,
                        source_instruction,
                        origin,
                        ConversionOp::F32ToF64,
                        src,
                        ScalarType::F64,
                    );
                    registers.wide.insert(dst.index(), value);
                }
                Instruction::NarrowToAudio { dst, src } => {
                    let src = registers.wide[&src.index()];
                    let value = self.convert(
                        block,
                        source_instruction,
                        origin,
                        ConversionOp::F64ToF32,
                        src,
                        ScalarType::F32,
                    );
                    registers.audio.insert(dst.index(), value);
                }
                Instruction::NarrowWordToAudio { dst, src } => {
                    let src = registers.word[&src.index()];
                    let value = self.convert(
                        block,
                        source_instruction,
                        origin,
                        ConversionOp::U64ToF32,
                        src,
                        ScalarType::F32,
                    );
                    registers.audio.insert(dst.index(), value);
                }
                Instruction::WordFromScalar { dst, src } => {
                    let src = registers.scalar[&src.index()];
                    let value = self.convert(
                        block,
                        source_instruction,
                        origin,
                        ConversionOp::F64ToU64,
                        src,
                        ScalarType::U64,
                    );
                    registers.word.insert(dst.index(), value);
                }
                Instruction::SampleRate { dst } => {
                    let value = self.alloc(ScalarType::F64);
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::SampleRate { dst: value },
                    );
                    registers.wide.insert(dst.index(), value);
                }
                Instruction::EnsureFiniteWide { dst, src } => {
                    let src = registers.wide[&src.index()];
                    let value =
                        self.ensure_finite(block, source_instruction, origin, src, ScalarType::F64);
                    registers.wide.insert(dst.index(), value);
                }
                Instruction::EnsureFiniteAudio { dst, src } => {
                    let src =
                        self.audio_operand(block, source_instruction, origin, registers, *src);
                    let value =
                        self.ensure_finite(block, source_instruction, origin, src, ScalarType::F32);
                    registers.audio.insert(dst.index(), value);
                }
                Instruction::UnaryWideMath { op, dst, src } => {
                    let src = registers.wide[&src.index()];
                    let value = self.unary_math(
                        block,
                        source_instruction,
                        origin,
                        *op,
                        src,
                        ScalarType::F64,
                    );
                    registers.wide.insert(dst.index(), value);
                }
                Instruction::UnaryAudioMath { op, dst, src } => {
                    let src =
                        self.audio_operand(block, source_instruction, origin, registers, *src);
                    let value = self.unary_math(
                        block,
                        source_instruction,
                        origin,
                        *op,
                        src,
                        ScalarType::F32,
                    );
                    registers.audio.insert(dst.index(), value);
                }
                Instruction::BinaryWideMath { op, dst, lhs, rhs } => {
                    let lhs = registers.wide[&lhs.index()];
                    let rhs = registers.wide[&rhs.index()];
                    let value = self.min_max(block, source_instruction, origin, *op, lhs, rhs);
                    registers.wide.insert(dst.index(), value);
                }
                Instruction::BinaryAudioMath { op, dst, lhs, rhs } => {
                    let lhs =
                        self.audio_operand(block, source_instruction, origin, registers, *lhs);
                    let rhs =
                        self.audio_operand(block, source_instruction, origin, registers, *rhs);
                    let value = self.min_max(block, source_instruction, origin, *op, lhs, rhs);
                    registers.audio.insert(dst.index(), value);
                }
                Instruction::Phase { dst, freq, state } => {
                    let frequency =
                        self.audio_operand(block, source_instruction, origin, registers, *freq);
                    let value = self.alloc(ScalarType::F64);
                    self.set_state(*state, StateDescriptor::Phase);
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::Phase {
                            dst: value,
                            frequency,
                            state: *state,
                        },
                    );
                    registers.wide.insert(dst.index(), value);
                }
                Instruction::PhaseStep { dst, freq } => {
                    let frequency =
                        self.audio_operand(block, source_instruction, origin, registers, *freq);
                    let value = self.alloc(ScalarType::F64);
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::PhaseStep {
                            dst: value,
                            frequency,
                        },
                    );
                    registers.wide.insert(dst.index(), value);
                }
                Instruction::SelectWide {
                    condition,
                    dst,
                    when_true,
                    when_false,
                } => {
                    let value = self.select(
                        block,
                        source_instruction,
                        origin,
                        registers.predicate[&condition.index()],
                        registers.wide[&when_true.index()],
                        registers.wide[&when_false.index()],
                    );
                    registers.wide.insert(dst.index(), value);
                }
                Instruction::SelectAudio {
                    condition,
                    dst,
                    when_true,
                    when_false,
                } => {
                    let when_true = self.audio_operand(
                        block,
                        source_instruction,
                        origin,
                        registers,
                        *when_true,
                    );
                    let when_false = self.audio_operand(
                        block,
                        source_instruction,
                        origin,
                        registers,
                        *when_false,
                    );
                    let value = self.select(
                        block,
                        source_instruction,
                        origin,
                        registers.predicate[&condition.index()],
                        when_true,
                        when_false,
                    );
                    registers.audio.insert(dst.index(), value);
                }
                Instruction::SelectWord {
                    condition,
                    dst,
                    when_true,
                    when_false,
                } => {
                    let value = self.select(
                        block,
                        source_instruction,
                        origin,
                        registers.predicate[&condition.index()],
                        registers.word[&when_true.index()],
                        registers.word[&when_false.index()],
                    );
                    registers.word.insert(dst.index(), value);
                }
                Instruction::NegWide { dst, src } => {
                    let src = registers.wide[&src.index()];
                    let value =
                        self.negate(block, source_instruction, origin, src, ScalarType::F64);
                    registers.wide.insert(dst.index(), value);
                }
                Instruction::BinaryWide { op, dst, lhs, rhs } => {
                    let value = self.binary(
                        block,
                        source_instruction,
                        origin,
                        *op,
                        registers.wide[&lhs.index()],
                        registers.wide[&rhs.index()],
                    );
                    registers.wide.insert(dst.index(), value);
                }
                Instruction::NegWord { dst, src } => {
                    let src = registers.word[&src.index()];
                    let value =
                        self.negate(block, source_instruction, origin, src, ScalarType::U64);
                    registers.word.insert(dst.index(), value);
                }
                Instruction::BinaryWord { op, dst, lhs, rhs } => {
                    let value = self.binary(
                        block,
                        source_instruction,
                        origin,
                        *op,
                        registers.word[&lhs.index()],
                        registers.word[&rhs.index()],
                    );
                    registers.word.insert(dst.index(), value);
                }
                Instruction::WordBinary { op, dst, lhs, rhs } => {
                    let value = self.alloc(ScalarType::U64);
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::WordBinary {
                            op: *op,
                            dst: value,
                            lhs: registers.word[&lhs.index()],
                            rhs: registers.word[&rhs.index()],
                        },
                    );
                    registers.word.insert(dst.index(), value);
                }
                Instruction::CompareWide { op, dst, lhs, rhs } => {
                    let value = self.compare(
                        block,
                        source_instruction,
                        origin,
                        *op,
                        registers.wide[&lhs.index()],
                        registers.wide[&rhs.index()],
                    );
                    registers.predicate.insert(dst.index(), value);
                }
                Instruction::CompareAudio { op, dst, lhs, rhs } => {
                    let lhs =
                        self.audio_operand(block, source_instruction, origin, registers, *lhs);
                    let rhs =
                        self.audio_operand(block, source_instruction, origin, registers, *rhs);
                    let value = self.compare(block, source_instruction, origin, *op, lhs, rhs);
                    registers.predicate.insert(dst.index(), value);
                }
                Instruction::CompareWord { op, dst, lhs, rhs } => {
                    let value = self.compare(
                        block,
                        source_instruction,
                        origin,
                        *op,
                        registers.word[&lhs.index()],
                        registers.word[&rhs.index()],
                    );
                    registers.predicate.insert(dst.index(), value);
                }
                Instruction::FeedbackWideRead {
                    dst,
                    initial,
                    state,
                } => {
                    let value = self.feedback_read(
                        block,
                        source_instruction,
                        origin,
                        ScalarValue::F64(*initial),
                        *state,
                    );
                    registers.wide.insert(dst.index(), value);
                }
                Instruction::FeedbackWideWrite { dst, value, state } => {
                    let source_value = registers.wide[&value.index()];
                    let destination = self.feedback_write(
                        block,
                        source_instruction,
                        origin,
                        source_value,
                        *state,
                    );
                    registers.wide.insert(dst.index(), destination);
                }
                Instruction::FeedbackWordRead {
                    dst,
                    initial,
                    state,
                } => {
                    let value = self.feedback_read(
                        block,
                        source_instruction,
                        origin,
                        ScalarValue::U64(*initial),
                        *state,
                    );
                    registers.word.insert(dst.index(), value);
                }
                Instruction::FeedbackWordWrite { dst, value, state } => {
                    let source_value = registers.word[&value.index()];
                    let destination = self.feedback_write(
                        block,
                        source_instruction,
                        origin,
                        source_value,
                        *state,
                    );
                    registers.word.insert(dst.index(), destination);
                }
                Instruction::FeedbackGroupRead {
                    group,
                    field,
                    dst,
                    initial,
                    state,
                } => {
                    let (initial, ty) = match initial {
                        FeedbackInitial::Audio(value) => {
                            (ScalarValue::F32(*value), ScalarType::F32)
                        }
                        FeedbackInitial::Wide(value) => (ScalarValue::F64(*value), ScalarType::F64),
                        FeedbackInitial::Word(value) => (ScalarValue::U64(*value), ScalarType::U64),
                    };
                    let value = self.alloc(ty);
                    self.set_state(*state, StateDescriptor::Feedback { initial });
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::FeedbackGroupRead {
                            group: *group,
                            field: *field,
                            dst: value,
                            state: *state,
                        },
                    );
                    registers.insert(*dst, value);
                }
                Instruction::FeedbackGroupWrite {
                    group,
                    field,
                    dst,
                    value,
                    state,
                } => {
                    let value =
                        self.feedback_operand(block, source_instruction, origin, registers, *value);
                    let destination = self.alloc(value.ty());
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::FeedbackGroupWrite {
                            group: *group,
                            field: *field,
                            dst: destination,
                            value,
                            state: *state,
                        },
                    );
                    registers.insert(*dst, destination);
                }
                Instruction::FeedbackGroupCommit {
                    group,
                    fields,
                    outputs,
                } => {
                    let fields = fields
                        .iter()
                        .map(|field| KernelGroupField {
                            state: field.state,
                            value: self.feedback_operand(
                                block,
                                source_instruction,
                                origin,
                                registers,
                                field.value,
                            ),
                        })
                        .collect();
                    let outputs = outputs
                        .iter()
                        .map(|output| {
                            self.feedback_operand(
                                block,
                                source_instruction,
                                origin,
                                registers,
                                *output,
                            )
                        })
                        .collect();
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::FeedbackGroupCommit {
                            group: *group,
                            fields,
                            outputs,
                        },
                    );
                }
                Instruction::LazySelect {
                    condition,
                    dst,
                    when_true,
                    when_false,
                } => {
                    self.lower_lazy(
                        block,
                        source_instruction,
                        origin,
                        registers,
                        LazyOperands {
                            condition: *condition,
                            dst: *dst,
                            when_true,
                            when_false,
                        },
                    )?;
                }
                Instruction::SetOutput { src } => {
                    let src = registers.audio[&src.index()];
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::SetOutput { src },
                    );
                }
                Instruction::SetStereoOutput {
                    src_left,
                    src_right,
                } => {
                    let left = registers.audio[&src_left.index()];
                    let right = registers.audio[&src_right.index()];
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::SetStereoOutput { left, right },
                    );
                }
                Instruction::Sine { dst, freq, state } => self.lower_legacy_oscillator(
                    block,
                    source_instruction,
                    origin,
                    registers,
                    LegacyOscillator::Sine,
                    *dst,
                    *freq,
                    *state,
                ),
                Instruction::Phasor { dst, freq, state } => self.lower_legacy_oscillator(
                    block,
                    source_instruction,
                    origin,
                    registers,
                    LegacyOscillator::Phasor,
                    *dst,
                    *freq,
                    *state,
                ),
                Instruction::Saw { dst, freq, state } => self.lower_legacy_oscillator(
                    block,
                    source_instruction,
                    origin,
                    registers,
                    LegacyOscillator::Saw,
                    *dst,
                    *freq,
                    *state,
                ),
                Instruction::Square { dst, freq, state } => self.lower_legacy_oscillator(
                    block,
                    source_instruction,
                    origin,
                    registers,
                    LegacyOscillator::Square,
                    *dst,
                    *freq,
                    *state,
                ),
                Instruction::SawPolyblep { dst, freq, state } => self.lower_legacy_oscillator(
                    block,
                    source_instruction,
                    origin,
                    registers,
                    LegacyOscillator::SawPolyblep,
                    *dst,
                    *freq,
                    *state,
                ),
                Instruction::SquarePolyblep { dst, freq, state } => self.lower_legacy_oscillator(
                    block,
                    source_instruction,
                    origin,
                    registers,
                    LegacyOscillator::SquarePolyblep,
                    *dst,
                    *freq,
                    *state,
                ),
                Instruction::Triangle { dst, freq, state } => self.lower_legacy_oscillator(
                    block,
                    source_instruction,
                    origin,
                    registers,
                    LegacyOscillator::Triangle,
                    *dst,
                    *freq,
                    *state,
                ),
                Instruction::Pan {
                    dst_left,
                    dst_right,
                    input,
                    position,
                } => self.lower_legacy_pan(
                    block,
                    source_instruction,
                    origin,
                    registers,
                    *dst_left,
                    *dst_right,
                    *input,
                    *position,
                ),
                Instruction::Noise { dst, stream, state } => self.lower_legacy_noise(
                    block,
                    source_instruction,
                    origin,
                    registers,
                    *dst,
                    stream.seed(),
                    *state,
                ),
                Instruction::OnePoleLowpass {
                    dst,
                    input,
                    cutoff,
                    state,
                } => self.lower_legacy_one_pole(
                    block,
                    source_instruction,
                    origin,
                    registers,
                    *dst,
                    *input,
                    *cutoff,
                    *state,
                ),
                Instruction::BiquadLowpass {
                    dst,
                    input,
                    cutoff,
                    q,
                    state,
                } => self.lower_legacy_biquad(
                    block,
                    source_instruction,
                    origin,
                    registers,
                    *dst,
                    *input,
                    *cutoff,
                    *q,
                    *state,
                ),
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_legacy_oscillator(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        registers: &mut Registers,
        kind: LegacyOscillator,
        dst: AudioRegister,
        freq: Operand,
        state: StateId,
    ) {
        let frequency = self.audio_operand(block, source, origin, registers, freq);
        let phase = self.alloc(ScalarType::F64);
        self.set_state(state, StateDescriptor::Phase);
        self.push(
            block,
            source,
            origin,
            KernelOp::Phase {
                dst: phase,
                frequency,
                state,
            },
        );
        let sample = match kind {
            LegacyOscillator::Sine => {
                let tau = self.const_value(
                    block,
                    source,
                    origin,
                    ScalarValue::F64(2.0 * std::f64::consts::PI),
                );
                let angle = self.binary(block, source, origin, BinaryOp::Multiply, tau, phase);
                self.unary_math(
                    block,
                    source,
                    origin,
                    crate::bytecode::UnaryMathOp::Sin,
                    angle,
                    ScalarType::F64,
                )
            }
            LegacyOscillator::Phasor => phase,
            LegacyOscillator::Saw => {
                let two = self.const_value(block, source, origin, ScalarValue::F64(2.0));
                let one = self.const_value(block, source, origin, ScalarValue::F64(1.0));
                let doubled = self.binary(block, source, origin, BinaryOp::Multiply, two, phase);
                self.binary(block, source, origin, BinaryOp::Subtract, doubled, one)
            }
            LegacyOscillator::Square => {
                let half = self.const_value(block, source, origin, ScalarValue::F64(0.5));
                let one = self.const_value(block, source, origin, ScalarValue::F64(1.0));
                let minus_one = self.const_value(block, source, origin, ScalarValue::F64(-1.0));
                let before_half = self.compare(
                    block,
                    source,
                    origin,
                    crate::ir::CompareOp::Less,
                    phase,
                    half,
                );
                self.select(block, source, origin, before_half, one, minus_one)
            }
            LegacyOscillator::Triangle => {
                let half = self.const_value(block, source, origin, ScalarValue::F64(0.5));
                let one = self.const_value(block, source, origin, ScalarValue::F64(1.0));
                let three = self.const_value(block, source, origin, ScalarValue::F64(3.0));
                let four = self.const_value(block, source, origin, ScalarValue::F64(4.0));
                let before_half = self.compare(
                    block,
                    source,
                    origin,
                    crate::ir::CompareOp::Less,
                    phase,
                    half,
                );
                let four_phase =
                    self.binary(block, source, origin, BinaryOp::Multiply, four, phase);
                let rising =
                    self.binary(block, source, origin, BinaryOp::Subtract, four_phase, one);
                let falling =
                    self.binary(block, source, origin, BinaryOp::Subtract, three, four_phase);
                self.select(block, source, origin, before_half, rising, falling)
            }
            LegacyOscillator::SawPolyblep | LegacyOscillator::SquarePolyblep => {
                let step = self.alloc(ScalarType::F64);
                self.push(
                    block,
                    source,
                    origin,
                    KernelOp::PhaseStep {
                        dst: step,
                        frequency,
                    },
                );
                let dt = self.unary_math(
                    block,
                    source,
                    origin,
                    crate::bytecode::UnaryMathOp::Abs,
                    step,
                    ScalarType::F64,
                );
                let correction = self.lower_legacy_polyblep(block, source, origin, phase, dt);
                let two = self.const_value(block, source, origin, ScalarValue::F64(2.0));
                let one = self.const_value(block, source, origin, ScalarValue::F64(1.0));
                let half = self.const_value(block, source, origin, ScalarValue::F64(0.5));
                if matches!(kind, LegacyOscillator::SawPolyblep) {
                    let doubled =
                        self.binary(block, source, origin, BinaryOp::Multiply, two, phase);
                    let naive =
                        self.binary(block, source, origin, BinaryOp::Subtract, doubled, one);
                    self.binary(block, source, origin, BinaryOp::Subtract, naive, correction)
                } else {
                    let before_half = self.compare(
                        block,
                        source,
                        origin,
                        crate::ir::CompareOp::Less,
                        phase,
                        half,
                    );
                    let minus_one = self.const_value(block, source, origin, ScalarValue::F64(-1.0));
                    let naive = self.select(block, source, origin, before_half, one, minus_one);
                    let forward = self.binary(block, source, origin, BinaryOp::Add, phase, half);
                    let backward =
                        self.binary(block, source, origin, BinaryOp::Subtract, phase, half);
                    let shifted =
                        self.select(block, source, origin, before_half, forward, backward);
                    let shifted_correction =
                        self.lower_legacy_polyblep(block, source, origin, shifted, dt);
                    let corrected =
                        self.binary(block, source, origin, BinaryOp::Add, naive, correction);
                    self.binary(
                        block,
                        source,
                        origin,
                        BinaryOp::Subtract,
                        corrected,
                        shifted_correction,
                    )
                }
            }
        };
        let sample = self.convert(
            block,
            source,
            origin,
            ConversionOp::F64ToF32,
            sample,
            ScalarType::F32,
        );
        registers.audio.insert(dst.index(), sample);
    }

    fn lower_legacy_polyblep(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        phase: ValueId,
        dt: ValueId,
    ) -> ValueId {
        let zero = self.const_value(block, source, origin, ScalarValue::F64(0.0));
        let one = self.const_value(block, source, origin, ScalarValue::F64(1.0));
        let two = self.const_value(block, source, origin, ScalarValue::F64(2.0));
        let half = self.const_value(block, source, origin, ScalarValue::F64(0.5));

        let end_x = self.binary(block, source, origin, BinaryOp::Subtract, phase, one);
        let end_x = self.binary(block, source, origin, BinaryOp::Divide, end_x, dt);
        let end_square = self.binary(block, source, origin, BinaryOp::Multiply, end_x, end_x);
        let end_double = self.binary(block, source, origin, BinaryOp::Multiply, two, end_x);
        let end_sum = self.binary(block, source, origin, BinaryOp::Add, end_square, end_double);
        let end_correction = self.binary(block, source, origin, BinaryOp::Add, end_sum, one);
        let one_minus_dt = self.binary(block, source, origin, BinaryOp::Subtract, one, dt);
        let after_end = self.compare(
            block,
            source,
            origin,
            crate::ir::CompareOp::Greater,
            phase,
            one_minus_dt,
        );
        let tail = self.select(block, source, origin, after_end, end_correction, zero);

        let start_x = self.binary(block, source, origin, BinaryOp::Divide, phase, dt);
        let start_double = self.binary(block, source, origin, BinaryOp::Multiply, two, start_x);
        let start_square = self.binary(block, source, origin, BinaryOp::Multiply, start_x, start_x);
        let start_difference = self.binary(
            block,
            source,
            origin,
            BinaryOp::Subtract,
            start_double,
            start_square,
        );
        let start_correction = self.binary(
            block,
            source,
            origin,
            BinaryOp::Subtract,
            start_difference,
            one,
        );
        let before_start =
            self.compare(block, source, origin, crate::ir::CompareOp::Less, phase, dt);
        let correction = self.select(block, source, origin, before_start, start_correction, tail);
        let above_half = self.compare(
            block,
            source,
            origin,
            crate::ir::CompareOp::Greater,
            dt,
            half,
        );
        let correction = self.select(block, source, origin, above_half, zero, correction);
        let zero_dt = self.compare(
            block,
            source,
            origin,
            crate::ir::CompareOp::EqualEqual,
            dt,
            zero,
        );
        self.select(block, source, origin, zero_dt, zero, correction)
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_legacy_pan(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        registers: &mut Registers,
        dst_left: AudioRegister,
        dst_right: AudioRegister,
        input: Operand,
        position: Operand,
    ) {
        let input = self.audio_operand(block, source, origin, registers, input);
        let position = self.audio_operand(block, source, origin, registers, position);
        let position = self.ensure_finite_position(block, source, origin, position);
        let minus_one = self.const_value(block, source, origin, ScalarValue::F32(-1.0));
        let one = self.const_value(block, source, origin, ScalarValue::F32(1.0));
        let below = self.compare(
            block,
            source,
            origin,
            crate::ir::CompareOp::Less,
            position,
            minus_one,
        );
        let above = self.compare(
            block,
            source,
            origin,
            crate::ir::CompareOp::Greater,
            position,
            one,
        );
        let upper = self.select(block, source, origin, above, one, position);
        let clamped = self.select(block, source, origin, below, minus_one, upper);
        let shifted = self.binary(block, source, origin, BinaryOp::Add, clamped, one);
        let pi = self.const_value(
            block,
            source,
            origin,
            ScalarValue::F32(std::f32::consts::PI),
        );
        let scaled = self.binary(block, source, origin, BinaryOp::Multiply, shifted, pi);
        let four = self.const_value(block, source, origin, ScalarValue::F32(4.0));
        let angle = self.binary(block, source, origin, BinaryOp::Divide, scaled, four);
        let cos = self.unary_math(
            block,
            source,
            origin,
            crate::bytecode::UnaryMathOp::Cos,
            angle,
            ScalarType::F32,
        );
        let left = self.binary(block, source, origin, BinaryOp::Multiply, input, cos);
        let sin = self.unary_math(
            block,
            source,
            origin,
            crate::bytecode::UnaryMathOp::Sin,
            angle,
            ScalarType::F32,
        );
        let right = self.binary(block, source, origin, BinaryOp::Multiply, input, sin);
        registers.audio.insert(dst_left.index(), left);
        registers.audio.insert(dst_right.index(), right);
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_legacy_noise(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        registers: &mut Registers,
        dst: AudioRegister,
        seed: u64,
        state: StateId,
    ) {
        let previous = self.feedback_read(block, source, origin, ScalarValue::U64(seed), state);
        let increment =
            self.const_value(block, source, origin, ScalarValue::U64(0x9E3779B97F4A7C15));
        let next = self.binary(block, source, origin, BinaryOp::Add, previous, increment);
        let next = self.feedback_write(block, source, origin, next, state);

        let shift_30 = self.const_value(block, source, origin, ScalarValue::U64(30));
        let shifted = self.word_binary(
            block,
            source,
            origin,
            crate::ir::WordOp::ShiftRight,
            next,
            shift_30,
        );
        let first = self.word_binary(block, source, origin, crate::ir::WordOp::Xor, next, shifted);
        let multiplier =
            self.const_value(block, source, origin, ScalarValue::U64(0xBF58476D1CE4E5B9));
        let first = self.binary(block, source, origin, BinaryOp::Multiply, first, multiplier);

        let shift_27 = self.const_value(block, source, origin, ScalarValue::U64(27));
        let shifted = self.word_binary(
            block,
            source,
            origin,
            crate::ir::WordOp::ShiftRight,
            first,
            shift_27,
        );
        let second = self.word_binary(
            block,
            source,
            origin,
            crate::ir::WordOp::Xor,
            first,
            shifted,
        );
        let multiplier =
            self.const_value(block, source, origin, ScalarValue::U64(0x94D049BB133111EB));
        let second = self.binary(
            block,
            source,
            origin,
            BinaryOp::Multiply,
            second,
            multiplier,
        );
        let shift_31 = self.const_value(block, source, origin, ScalarValue::U64(31));
        let shifted = self.word_binary(
            block,
            source,
            origin,
            crate::ir::WordOp::ShiftRight,
            second,
            shift_31,
        );
        let mixed = self.word_binary(
            block,
            source,
            origin,
            crate::ir::WordOp::Xor,
            second,
            shifted,
        );
        let shift_40 = self.const_value(block, source, origin, ScalarValue::U64(40));
        let upper = self.word_binary(
            block,
            source,
            origin,
            crate::ir::WordOp::ShiftRight,
            mixed,
            shift_40,
        );
        let upper = self.convert(
            block,
            source,
            origin,
            ConversionOp::U64ToF32,
            upper,
            ScalarType::F32,
        );
        let scale = self.const_value(block, source, origin, ScalarValue::F32(8_388_608.0));
        let one = self.const_value(block, source, origin, ScalarValue::F32(1.0));
        let scaled = self.binary(block, source, origin, BinaryOp::Divide, upper, scale);
        let sample = self.binary(block, source, origin, BinaryOp::Subtract, scaled, one);
        registers.audio.insert(dst.index(), sample);
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_legacy_one_pole(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        registers: &mut Registers,
        dst: AudioRegister,
        input: Operand,
        cutoff: Operand,
        state: StateId,
    ) {
        let input = self.audio_operand(block, source, origin, registers, input);
        let input = self.ensure_finite_state(block, source, origin, input, state);
        let cutoff = self.audio_operand(block, source, origin, registers, cutoff);
        let cutoff = self.ensure_finite_state(block, source, origin, cutoff, state);
        let input = self.convert(
            block,
            source,
            origin,
            ConversionOp::F32ToF64,
            input,
            ScalarType::F64,
        );
        let cutoff = self.convert(
            block,
            source,
            origin,
            ConversionOp::F32ToF64,
            cutoff,
            ScalarType::F64,
        );
        let rate = self.alloc(ScalarType::F64);
        self.push(block, source, origin, KernelOp::SampleRate { dst: rate });
        let two = self.const_value(block, source, origin, ScalarValue::F64(2.0));
        let nyquist = self.binary(block, source, origin, BinaryOp::Divide, rate, two);
        let previous = self.feedback_read(block, source, origin, ScalarValue::F64(0.0), state);

        let minus_tau = self.const_value(
            block,
            source,
            origin,
            ScalarValue::F64(-2.0 * std::f64::consts::PI),
        );
        let exponent = self.binary(block, source, origin, BinaryOp::Multiply, minus_tau, cutoff);
        let exponent = self.binary(block, source, origin, BinaryOp::Divide, exponent, rate);
        let exponent = self.unary_math(
            block,
            source,
            origin,
            crate::bytecode::UnaryMathOp::Exp,
            exponent,
            ScalarType::F64,
        );
        let one = self.const_value(block, source, origin, ScalarValue::F64(1.0));
        let coefficient = self.binary(block, source, origin, BinaryOp::Subtract, one, exponent);
        let difference = self.binary(block, source, origin, BinaryOp::Subtract, input, previous);
        let change = self.binary(
            block,
            source,
            origin,
            BinaryOp::Multiply,
            coefficient,
            difference,
        );
        let interior = self.binary(block, source, origin, BinaryOp::Add, previous, change);
        let zero = self.const_value(block, source, origin, ScalarValue::F64(0.0));
        let nonpositive = self.compare(
            block,
            source,
            origin,
            crate::ir::CompareOp::LessEqual,
            cutoff,
            zero,
        );
        let above_nyquist = self.compare(
            block,
            source,
            origin,
            crate::ir::CompareOp::GreaterEqual,
            cutoff,
            nyquist,
        );
        let output = self.select(block, source, origin, above_nyquist, input, interior);
        let output = self.select(block, source, origin, nonpositive, zero, output);
        let next = self.select(block, source, origin, above_nyquist, zero, interior);
        let next = self.select(block, source, origin, nonpositive, zero, next);
        let output = self.ensure_finite_state(block, source, origin, output, state);
        let next = self.ensure_finite_state(block, source, origin, next, state);
        let sample = self.convert(
            block,
            source,
            origin,
            ConversionOp::F64ToF32,
            output,
            ScalarType::F32,
        );
        let sample = self.ensure_finite_state(block, source, origin, sample, state);
        self.feedback_write(block, source, origin, next, state);
        registers.audio.insert(dst.index(), sample);
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_legacy_biquad(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        registers: &mut Registers,
        dst: AudioRegister,
        input: Operand,
        cutoff: Operand,
        q: Operand,
        state: StateId,
    ) {
        let input = self.audio_operand(block, source, origin, registers, input);
        let input = self.ensure_finite_state(block, source, origin, input, state);
        let cutoff = self.audio_operand(block, source, origin, registers, cutoff);
        let cutoff = self.ensure_finite_state(block, source, origin, cutoff, state);
        let q = self.audio_operand(block, source, origin, registers, q);
        let q = self.ensure_finite_state(block, source, origin, q, state);
        let input = self.convert(
            block,
            source,
            origin,
            ConversionOp::F32ToF64,
            input,
            ScalarType::F64,
        );
        let cutoff = self.convert(
            block,
            source,
            origin,
            ConversionOp::F32ToF64,
            cutoff,
            ScalarType::F64,
        );
        let q = self.convert(
            block,
            source,
            origin,
            ConversionOp::F32ToF64,
            q,
            ScalarType::F64,
        );
        let epsilon = self.const_value(
            block,
            source,
            origin,
            ScalarValue::F64(f64::from(f32::EPSILON)),
        );
        let q = self.min_max(
            block,
            source,
            origin,
            crate::bytecode::MinMaxOp::Max,
            q,
            epsilon,
        );
        let rate = self.alloc(ScalarType::F64);
        self.push(block, source, origin, KernelOp::SampleRate { dst: rate });
        let two = self.const_value(block, source, origin, ScalarValue::F64(2.0));
        let nyquist = self.binary(block, source, origin, BinaryOp::Divide, rate, two);

        let x2_state = self.allocate_state(StateDescriptor::Feedback {
            initial: ScalarValue::F64(0.0),
        });
        let y1_state = self.allocate_state(StateDescriptor::Feedback {
            initial: ScalarValue::F64(0.0),
        });
        let y2_state = self.allocate_state(StateDescriptor::Feedback {
            initial: ScalarValue::F64(0.0),
        });
        let x1 = self.feedback_read(block, source, origin, ScalarValue::F64(0.0), state);
        let x2 = self.feedback_read(block, source, origin, ScalarValue::F64(0.0), x2_state);
        let y1 = self.feedback_read(block, source, origin, ScalarValue::F64(0.0), y1_state);
        let y2 = self.feedback_read(block, source, origin, ScalarValue::F64(0.0), y2_state);

        let tau = self.const_value(
            block,
            source,
            origin,
            ScalarValue::F64(2.0 * std::f64::consts::PI),
        );
        let w0 = self.binary(block, source, origin, BinaryOp::Multiply, tau, cutoff);
        let w0 = self.binary(block, source, origin, BinaryOp::Divide, w0, rate);
        let sin_w0 = self.unary_math(
            block,
            source,
            origin,
            crate::bytecode::UnaryMathOp::Sin,
            w0,
            ScalarType::F64,
        );
        let two_q = self.binary(block, source, origin, BinaryOp::Multiply, two, q);
        let alpha = self.binary(block, source, origin, BinaryOp::Divide, sin_w0, two_q);
        let cos_w0 = self.unary_math(
            block,
            source,
            origin,
            crate::bytecode::UnaryMathOp::Cos,
            w0,
            ScalarType::F64,
        );
        let one = self.const_value(block, source, origin, ScalarValue::F64(1.0));
        let a0 = self.binary(block, source, origin, BinaryOp::Add, one, alpha);
        let one_minus_cos = self.binary(block, source, origin, BinaryOp::Subtract, one, cos_w0);
        let b0 = self.binary(block, source, origin, BinaryOp::Divide, one_minus_cos, two);
        let b0 = self.binary(block, source, origin, BinaryOp::Divide, b0, a0);
        let b1 = self.binary(block, source, origin, BinaryOp::Divide, one_minus_cos, a0);
        let minus_two = self.const_value(block, source, origin, ScalarValue::F64(-2.0));
        let a1 = self.binary(block, source, origin, BinaryOp::Multiply, minus_two, cos_w0);
        let a1 = self.binary(block, source, origin, BinaryOp::Divide, a1, a0);
        let one_minus_alpha = self.binary(block, source, origin, BinaryOp::Subtract, one, alpha);
        let a2 = self.binary(block, source, origin, BinaryOp::Divide, one_minus_alpha, a0);

        let b0_input = self.binary(block, source, origin, BinaryOp::Multiply, b0, input);
        let b1_x1 = self.binary(block, source, origin, BinaryOp::Multiply, b1, x1);
        let b2_x2 = self.binary(block, source, origin, BinaryOp::Multiply, b0, x2);
        let a1_y1 = self.binary(block, source, origin, BinaryOp::Multiply, a1, y1);
        let a2_y2 = self.binary(block, source, origin, BinaryOp::Multiply, a2, y2);
        let filtered = self.binary(block, source, origin, BinaryOp::Add, b0_input, b1_x1);
        let filtered = self.binary(block, source, origin, BinaryOp::Add, filtered, b2_x2);
        let filtered = self.binary(block, source, origin, BinaryOp::Subtract, filtered, a1_y1);
        let filtered = self.binary(block, source, origin, BinaryOp::Subtract, filtered, a2_y2);

        let zero = self.const_value(block, source, origin, ScalarValue::F64(0.0));
        let nonpositive = self.compare(
            block,
            source,
            origin,
            crate::ir::CompareOp::LessEqual,
            cutoff,
            zero,
        );
        let above_nyquist = self.compare(
            block,
            source,
            origin,
            crate::ir::CompareOp::GreaterEqual,
            cutoff,
            nyquist,
        );
        let output = self.select(block, source, origin, above_nyquist, input, filtered);
        let output = self.select(block, source, origin, nonpositive, zero, output);
        let next_x1 = self.select(block, source, origin, above_nyquist, zero, input);
        let next_x1 = self.select(block, source, origin, nonpositive, zero, next_x1);
        let next_x2 = self.select(block, source, origin, above_nyquist, zero, x1);
        let next_x2 = self.select(block, source, origin, nonpositive, zero, next_x2);
        let next_y1 = self.select(block, source, origin, above_nyquist, zero, output);
        let next_y1 = self.select(block, source, origin, nonpositive, zero, next_y1);
        let next_y2 = self.select(block, source, origin, above_nyquist, zero, y1);
        let next_y2 = self.select(block, source, origin, nonpositive, zero, next_y2);

        let output = self.ensure_finite_state(block, source, origin, output, state);
        let sample = self.convert(
            block,
            source,
            origin,
            ConversionOp::F64ToF32,
            output,
            ScalarType::F32,
        );
        let sample = self.ensure_finite_state(block, source, origin, sample, state);
        let next_x1 = self.ensure_finite_state(block, source, origin, next_x1, state);
        let next_x2 = self.ensure_finite_state(block, source, origin, next_x2, state);
        let next_y1 = self.ensure_finite_state(block, source, origin, next_y1, state);
        let next_y2 = self.ensure_finite_state(block, source, origin, next_y2, state);
        self.feedback_write(block, source, origin, next_x1, state);
        self.feedback_write(block, source, origin, next_x2, x2_state);
        self.feedback_write(block, source, origin, next_y1, y1_state);
        self.feedback_write(block, source, origin, next_y2, y2_state);
        registers.audio.insert(dst.index(), sample);
    }

    fn const_value(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        value: ScalarValue,
    ) -> ValueId {
        let dst = self.alloc(value.ty());
        self.push(block, source, origin, KernelOp::Const { dst, value });
        dst
    }

    fn convert(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        op: ConversionOp,
        src: ValueId,
        ty: ScalarType,
    ) -> ValueId {
        let dst = self.alloc(ty);
        self.push(block, source, origin, KernelOp::Convert { op, dst, src });
        dst
    }

    fn negate(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        src: ValueId,
        ty: ScalarType,
    ) -> ValueId {
        let dst = self.alloc(ty);
        self.push(block, source, origin, KernelOp::Neg { dst, src });
        dst
    }

    fn binary(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        op: BinaryOp,
        lhs: ValueId,
        rhs: ValueId,
    ) -> ValueId {
        let dst = self.alloc(lhs.ty());
        self.push(
            block,
            source,
            origin,
            KernelOp::Binary { op, dst, lhs, rhs },
        );
        dst
    }

    fn word_binary(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        op: crate::ir::WordOp,
        lhs: ValueId,
        rhs: ValueId,
    ) -> ValueId {
        let dst = self.alloc(ScalarType::U64);
        self.push(
            block,
            source,
            origin,
            KernelOp::WordBinary { op, dst, lhs, rhs },
        );
        dst
    }

    fn ensure_finite(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        src: ValueId,
        ty: ScalarType,
    ) -> ValueId {
        let dst = self.alloc(ty);
        self.push(block, source, origin, KernelOp::EnsureFinite { dst, src });
        dst
    }

    fn ensure_finite_position(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        src: ValueId,
    ) -> ValueId {
        let dst = self.alloc(src.ty());
        self.push(
            block,
            source,
            origin,
            KernelOp::EnsureFinitePosition { dst, src },
        );
        dst
    }

    fn ensure_finite_state(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        src: ValueId,
        state: StateId,
    ) -> ValueId {
        let dst = self.alloc(src.ty());
        self.push(
            block,
            source,
            origin,
            KernelOp::EnsureFiniteState { dst, src, state },
        );
        dst
    }

    fn unary_math(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        op: crate::bytecode::UnaryMathOp,
        src: ValueId,
        ty: ScalarType,
    ) -> ValueId {
        let dst = self.alloc(ty);
        self.push(block, source, origin, KernelOp::UnaryMath { op, dst, src });
        dst
    }

    fn min_max(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        op: crate::bytecode::MinMaxOp,
        lhs: ValueId,
        rhs: ValueId,
    ) -> ValueId {
        let dst = self.alloc(lhs.ty());
        self.push(
            block,
            source,
            origin,
            KernelOp::MinMax { op, dst, lhs, rhs },
        );
        dst
    }

    fn compare(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        op: crate::ir::CompareOp,
        lhs: ValueId,
        rhs: ValueId,
    ) -> ValueId {
        let dst = self.alloc(ScalarType::Bool);
        self.push(
            block,
            source,
            origin,
            KernelOp::Compare { op, dst, lhs, rhs },
        );
        dst
    }

    fn select(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        condition: ValueId,
        when_true: ValueId,
        when_false: ValueId,
    ) -> ValueId {
        let dst = self.alloc(when_true.ty());
        self.push(
            block,
            source,
            origin,
            KernelOp::Select {
                condition,
                dst,
                when_true,
                when_false,
            },
        );
        dst
    }

    fn feedback_read(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        initial: ScalarValue,
        state: StateId,
    ) -> ValueId {
        let dst = self.alloc(initial.ty());
        self.set_state(state, StateDescriptor::Feedback { initial });
        self.push(block, source, origin, KernelOp::FeedbackRead { dst, state });
        dst
    }

    fn feedback_write(
        &mut self,
        block: BlockId,
        source: usize,
        origin: Option<&NodeOrigin>,
        value: ValueId,
        state: StateId,
    ) -> ValueId {
        let dst = self.alloc(value.ty());
        self.push(
            block,
            source,
            origin,
            KernelOp::FeedbackWrite { dst, value, state },
        );
        dst
    }
}

fn group_operand_type(value: GroupOperand) -> ScalarType {
    match value {
        GroupOperand::Scalar(_) => ScalarType::F64,
        GroupOperand::Audio(_) => ScalarType::F32,
        GroupOperand::Wide(_) => ScalarType::F64,
        GroupOperand::Word(_) => ScalarType::U64,
        GroupOperand::Predicate(_) => ScalarType::Bool,
    }
}

impl FrameKernelIr {
    pub fn lower(bytecode: &Bytecode) -> Result<Self, KernelLowerError> {
        bytecode::verify(bytecode)?;

        let mut lower = Lower {
            blocks: vec![KernelBlock {
                operations: Vec::new(),
                output: None,
            }],
            states: vec![None; bytecode.state_count],
            value_counts: ValueCounts::default(),
            source_instructions: Vec::new(),
            origins: bytecode.debug_origins.as_ref().map(|_| Vec::new()),
        };
        let mut registers = Registers::default();
        lower.lower_instructions(
            BlockId::new(0),
            usize::MAX,
            &bytecode.instructions,
            bytecode.debug_origins.as_deref(),
            &mut registers,
        )?;
        let states = lower
            .states
            .into_iter()
            .enumerate()
            .map(|(index, state)| state.ok_or(KernelLowerError::MissingState(StateId::new(index))))
            .collect::<Result<Vec<_>, _>>()?;
        let output = match bytecode.output {
            OutputLayout::Mono(_) => KernelOutput::Mono,
            OutputLayout::Stereo { .. } => KernelOutput::Stereo,
        };
        let kernel = Self {
            value_counts: lower.value_counts,
            entry: BlockId::new(0),
            blocks: lower.blocks,
            states,
            output,
            source_instruction_count: bytecode.instructions.len(),
            source_instructions: lower.source_instructions,
            origins: lower.origins,
        };
        verify(&kernel)?;
        Ok(kernel)
    }
}
