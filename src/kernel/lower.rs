use std::{collections::BTreeMap, error::Error, fmt};

use crate::{
    bytecode::{
        self, BinaryOp, Bytecode, BytecodeVerifyError, ControlBlock, FeedbackInitial,
        FeedbackOperand, GroupOperand, Instruction, LazyBlock, Operand, OutputLayout,
        PredicateRegister, StateId,
    },
    ir::NodeOrigin,
};

use super::{
    BlockId, ConversionOp, FrameKernelIr, KernelBlock, KernelGroupField, KernelMatchArm, KernelOp,
    KernelOperation, KernelOutput, KernelVerifyError, OperationId, ScalarType, ScalarValue,
    StateDescriptor, ValueCounts, ValueId, verify,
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

struct Lower {
    blocks: Vec<KernelBlock>,
    states: Vec<Option<StateDescriptor>>,
    value_counts: ValueCounts,
    source_instructions: Vec<usize>,
    origins: Option<Vec<NodeOrigin>>,
    control_source_base: usize,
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
            0,
            None,
            &lazy.instructions,
            origins,
            &mut registers,
        )?;
        let output = registers.get(lazy.output);
        self.blocks[id.index()].output = Some(output);
        Ok(id)
    }

    fn lower_control_block(
        &mut self,
        source_instruction: usize,
        outer: &Registers,
        block: &ControlBlock,
        keep_origins: bool,
    ) -> Result<(BlockId, Vec<ValueId>), KernelLowerError> {
        let id = BlockId::new(self.blocks.len());
        self.blocks.push(KernelBlock {
            operations: Vec::new(),
            output: None,
        });
        let mut registers = outer.clone();
        let origins = keep_origins.then_some(block.origins.as_slice());
        self.lower_instructions(
            id,
            source_instruction,
            self.control_source_base,
            Some(&block.sources),
            &block.instructions,
            origins,
            &mut registers,
        )?;
        let outputs = block
            .outputs
            .iter()
            .map(|output| registers.get(*output))
            .collect();
        Ok((id, outputs))
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_bounded_loop(
        &mut self,
        parent: BlockId,
        source_instruction: usize,
        origin: Option<&NodeOrigin>,
        registers: &mut Registers,
        length: crate::bytecode::WordRegister,
        index: crate::bytecode::WordRegister,
        initial: &[FeedbackOperand],
        accumulators: &[GroupOperand],
        next: &[GroupOperand],
        body: &ControlBlock,
        read_only: bool,
        control: usize,
        event: Option<usize>,
    ) -> Result<(), KernelLowerError> {
        let length = registers.word[&length.index()];
        let index_value = self.alloc(ScalarType::U64);
        registers.word.insert(index.index(), index_value);
        let initial = initial
            .iter()
            .map(|value| {
                self.feedback_operand(parent, source_instruction, origin, registers, *value)
            })
            .collect::<Vec<_>>();
        let accumulators = accumulators
            .iter()
            .map(|accumulator| {
                let value = self.alloc(group_operand_type(*accumulator));
                registers.insert(*accumulator, value);
                value
            })
            .collect::<Vec<_>>();
        let next = next
            .iter()
            .map(|next| {
                let value = self.alloc(group_operand_type(*next));
                registers.insert(*next, value);
                value
            })
            .collect::<Vec<_>>();
        let operation = OperationId::new(self.source_instructions.len());
        self.source_instructions.push(source_instruction);
        if let Some(origins) = &mut self.origins {
            origins.push(origin.expect("verified loop origin must exist").clone());
        }
        let keep_origins = self.origins.is_some();
        let (body, body_outputs) =
            self.lower_control_block(source_instruction, registers, body, keep_origins)?;
        self.blocks[parent.index()]
            .operations
            .push(KernelOperation {
                id: operation,
                kind: KernelOp::BoundedLoop {
                    control,
                    length,
                    index: index_value,
                    initial,
                    accumulators,
                    next,
                    body,
                    body_outputs,
                    read_only,
                    event,
                },
            });
        Ok(())
    }

    fn lower_runtime_match(
        &mut self,
        parent: BlockId,
        source_instruction: usize,
        origin: Option<&NodeOrigin>,
        registers: &mut Registers,
        arms: &[crate::bytecode::BytecodeMatchArm],
        results: &[GroupOperand],
    ) -> Result<(), KernelLowerError> {
        let results = results
            .iter()
            .map(|result| {
                let value = self.alloc(group_operand_type(*result));
                registers.insert(*result, value);
                value
            })
            .collect::<Vec<_>>();
        let operation = OperationId::new(self.source_instructions.len());
        self.source_instructions.push(source_instruction);
        if let Some(origins) = &mut self.origins {
            origins.push(origin.expect("verified match origin must exist").clone());
        }
        let keep_origins = self.origins.is_some();
        let mut lowered_arms = Vec::with_capacity(arms.len());
        for arm in arms {
            let condition = arm
                .condition
                .map(|condition| registers.predicate[&condition.index()]);
            let (body, outputs) =
                self.lower_control_block(source_instruction, registers, &arm.body, keep_origins)?;
            lowered_arms.push(KernelMatchArm {
                condition,
                body,
                outputs,
            });
        }
        self.blocks[parent.index()]
            .operations
            .push(KernelOperation {
                id: operation,
                kind: KernelOp::RuntimeMatch {
                    arms: lowered_arms,
                    results,
                },
            });
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_instructions(
        &mut self,
        block: BlockId,
        source_root: usize,
        source_base: usize,
        sources: Option<&[usize]>,
        instructions: &[Instruction],
        origins: Option<&[NodeOrigin]>,
        registers: &mut Registers,
    ) -> Result<(), KernelLowerError> {
        for (nested_index, instruction) in instructions.iter().enumerate() {
            let source_instruction = if let Some(sources) = sources {
                source_base + sources[nested_index]
            } else if source_root == usize::MAX {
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
                Instruction::WideFromWord { dst, src } => {
                    let src = registers.word[&src.index()];
                    let value = self.convert(
                        block,
                        source_instruction,
                        origin,
                        ConversionOp::U64ToF64,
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
                Instruction::Ensure { dst, condition } => {
                    let condition = registers.predicate[&condition.index()];
                    let value = self.alloc(ScalarType::Bool);

                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::Ensure {
                            dst: value,
                            condition,
                        },
                    );

                    registers.predicate.insert(dst.index(), value);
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
                Instruction::PhaseWithReset {
                    dst,
                    reset,
                    freq,
                    state,
                } => {
                    let reset = registers.predicate[&reset.index()];
                    let frequency =
                        self.audio_operand(block, source_instruction, origin, registers, *freq);
                    let value = self.alloc(ScalarType::F64);
                    self.set_state(*state, StateDescriptor::Phase);
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::PhaseWithReset {
                            dst: value,
                            reset,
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
                Instruction::SelectPredicate {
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
                        registers.predicate[&when_true.index()],
                        registers.predicate[&when_false.index()],
                    );
                    registers.predicate.insert(dst.index(), value);
                }
                Instruction::BoundsCheck {
                    dst,
                    index,
                    store,
                    capacity,
                } => {
                    let value = self.alloc(ScalarType::U64);
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::BoundsCheck {
                            dst: value,
                            index: registers.word[&index.index()],
                            store: *store,
                            capacity: *capacity,
                        },
                    );
                    registers.word.insert(dst.index(), value);
                }
                Instruction::StoreGet {
                    dst,
                    store,
                    index,
                    leaf,
                } => {
                    let value = self.alloc(group_operand_type(*dst));
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::StoreGet {
                            dst: value,
                            store: *store,
                            index: registers.word[&index.index()],
                            leaf: *leaf,
                        },
                    );
                    registers.insert(*dst, value);
                }
                Instruction::StoreSet {
                    store,
                    index,
                    values,
                } => {
                    let values = values
                        .iter()
                        .map(|value| {
                            self.feedback_operand(
                                block,
                                source_instruction,
                                origin,
                                registers,
                                *value,
                            )
                        })
                        .collect();
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::StoreSet {
                            store: *store,
                            index: registers.word[&index.index()],
                            values,
                        },
                    );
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
                        FeedbackInitial::Predicate(_) => {
                            panic!("verified group feedback cannot contain Bool")
                        }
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
                Instruction::SeqWrite {
                    sequence,
                    element,
                    values,
                } => {
                    let values = values
                        .iter()
                        .map(|value| {
                            self.feedback_operand(
                                block,
                                source_instruction,
                                origin,
                                registers,
                                *value,
                            )
                        })
                        .collect();
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::SeqWrite {
                            sequence: *sequence,
                            element: *element,
                            values,
                        },
                    );
                }
                Instruction::SeqGet {
                    dst,
                    sequence,
                    index,
                    leaf,
                } => {
                    let index = registers.word[&index.index()];
                    let destination = self.alloc(group_operand_type(*dst));
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::SeqGet {
                            dst: destination,
                            sequence: *sequence,
                            index,
                            leaf: *leaf,
                        },
                    );
                    registers.insert(*dst, destination);
                }
                Instruction::EventLength { dst, stream } => {
                    let destination = self.alloc(ScalarType::U64);
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::EventLength {
                            dst: destination,
                            stream: *stream,
                        },
                    );
                    registers.word.insert(dst.index(), destination);
                }
                Instruction::EventRead {
                    dst,
                    index,
                    control,
                    leaf,
                } => {
                    let destination = self.alloc(group_operand_type(*dst));
                    let index = registers.word[&index.index()];
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::EventRead {
                            dst: destination,
                            index,
                            control: *control,
                            leaf: *leaf,
                        },
                    );
                    registers.insert(*dst, destination);
                }
                Instruction::Emit {
                    call,
                    stream,
                    values,
                } => {
                    let values = values
                        .iter()
                        .map(|value| {
                            self.feedback_operand(
                                block,
                                source_instruction,
                                origin,
                                registers,
                                *value,
                            )
                        })
                        .collect();
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::Emit {
                            call: *call,
                            stream: *stream,
                            values,
                        },
                    );
                }
                Instruction::EmitResult { dst, call, leaf } => {
                    let destination = self.alloc(ScalarType::U64);
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::EmitResult {
                            dst: destination,
                            call: *call,
                            leaf: *leaf,
                        },
                    );
                    registers.word.insert(dst.index(), destination);
                }
                Instruction::Schedule {
                    call,
                    scheduler,
                    at,
                    values,
                } => {
                    let at = registers.word[&at.index()];
                    let values = values
                        .iter()
                        .map(|value| {
                            self.feedback_operand(
                                block,
                                source_instruction,
                                origin,
                                registers,
                                *value,
                            )
                        })
                        .collect();
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::Schedule {
                            call: *call,
                            scheduler: *scheduler,
                            at,
                            values,
                        },
                    );
                }
                Instruction::Cancel { dst, scheduler, id } => {
                    let destination = self.alloc(ScalarType::Bool);
                    let id = registers.word[&id.index()];
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::Cancel {
                            dst: destination,
                            scheduler: *scheduler,
                            id,
                        },
                    );
                    registers.predicate.insert(dst.index(), destination);
                }
                Instruction::Reschedule {
                    call,
                    scheduler,
                    id,
                    new_at,
                } => {
                    let id = registers.word[&id.index()];
                    let new_at = registers.word[&new_at.index()];
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::Reschedule {
                            call: *call,
                            scheduler: *scheduler,
                            id,
                            new_at,
                        },
                    );
                }
                Instruction::Find {
                    call,
                    scheduler,
                    id,
                } => {
                    let id = registers.word[&id.index()];
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::Find {
                            call: *call,
                            scheduler: *scheduler,
                            id,
                        },
                    );
                }
                Instruction::Clear { dst, scheduler } => {
                    let destination = self.alloc(ScalarType::U64);
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::Clear {
                            dst: destination,
                            scheduler: *scheduler,
                        },
                    );
                    registers.word.insert(dst.index(), destination);
                }
                Instruction::EventResultPayload { dst, call, leaf } => {
                    let destination = self.alloc(group_operand_type(*dst));
                    self.push(
                        block,
                        source_instruction,
                        origin,
                        KernelOp::EventResultPayload {
                            dst: destination,
                            call: *call,
                            leaf: *leaf,
                        },
                    );
                    registers.insert(*dst, destination);
                }
                Instruction::BoundedLoop {
                    length,
                    index,
                    initial,
                    accumulators,
                    next,
                    body,
                    read_only,
                    control,
                    event,
                } => {
                    self.lower_bounded_loop(
                        block,
                        source_instruction,
                        origin,
                        registers,
                        *length,
                        *index,
                        initial,
                        accumulators,
                        next,
                        body,
                        *read_only,
                        *control,
                        *event,
                    )?;
                }
                Instruction::RuntimeMatch { arms, results } => {
                    self.lower_runtime_match(
                        block,
                        source_instruction,
                        origin,
                        registers,
                        arms,
                        results,
                    )?;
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
            }
        }
        Ok(())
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
            control_source_base: bytecode.instructions.len(),
        };
        let mut registers = Registers::default();
        lower.lower_instructions(
            BlockId::new(0),
            usize::MAX,
            0,
            None,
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
            stores: bytecode.stores.clone(),
            sequences: bytecode.sequences.clone(),
            events: bytecode.events.clone(),
            event_loops: bytecode.event_loops.clone(),
            emit_payloads: bytecode.emit_payloads.clone(),
            event_memory_bytes: bytecode.event_memory_bytes,
            output,
            source_instruction_count: bytecode.instructions.len() + bytecode.control_source_count,
            source_instructions: lower.source_instructions,
            origins: lower.origins,
        };
        verify(&kernel)?;
        Ok(kernel)
    }
}
