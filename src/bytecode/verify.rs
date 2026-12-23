use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt,
};

use crate::{
    SourceMap,
    bytecode::{
        FeedbackGroupField, FeedbackInitial, FeedbackOperand, Instruction, Operand, OutputLayout,
        StoreValueType,
    },
    event::{
        EventDirection, EventScalarType, EventStreamDescriptor, event_budget_sum,
        loop_frame_budget_bytes, loop_snapshot_budget_bytes, record_budget_layout,
        scalar_budget_layout, seq_budget_bytes, store_budget_bytes,
    },
    ir::{NodeOrigin, StateGroupId},
};

use super::{
    AudioRegister, BinaryOp, Bytecode, ControlBlock, GroupOperand, LazyBlock, PredicateRegister,
    ScalarRegister, StateId, UnaryMathOp, WideRegister, WordRegister,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BytecodeVerifyError {
    UnknownScalarRegister {
        instruction: usize,
        register: ScalarRegister,
    },
    UnknownAudioRegister {
        instruction: usize,
        register: AudioRegister,
    },
    UninitializedScalarRegister {
        instruction: usize,
        register: ScalarRegister,
    },
    UninitializedAudioRegister {
        instruction: usize,
        register: AudioRegister,
    },
    UnknownWideRegister {
        instruction: usize,
        register: WideRegister,
    },
    UninitializedWideRegister {
        instruction: usize,
        register: WideRegister,
    },
    UnknownWordRegister {
        instruction: usize,
        register: WordRegister,
    },
    UninitializedWordRegister {
        instruction: usize,
        register: WordRegister,
    },
    UnknownPredicateRegister {
        instruction: usize,
        register: PredicateRegister,
    },
    UninitializedPredicateRegister {
        instruction: usize,
        register: PredicateRegister,
    },
    NonFiniteConstant {
        instruction: usize,
    },
    UnknownState {
        instruction: usize,
        state: StateId,
    },
    DuplicateState {
        instruction: usize,
        state: StateId,
    },
    InvalidDelayFrames {
        instruction: usize,
    },
    DelayBufferSizeOverflow {
        instruction: usize,
    },
    NonFiniteFeedbackInitial {
        instruction: usize,
    },
    InvalidFeedbackState {
        instruction: usize,
        state: StateId,
    },
    DuplicateFeedbackWrite {
        instruction: usize,
        state: StateId,
    },
    MissingFeedbackWrite(StateId),
    InvalidFeedbackGroup {
        instruction: usize,
        group: StateGroupId,
    },
    InvalidStore {
        instruction: usize,
        store: usize,
    },
    InvalidSequence {
        instruction: usize,
        sequence: usize,
    },
    InvalidControlFlow {
        instruction: usize,
    },
    InvalidEvent {
        instruction: usize,
        stream: usize,
    },
    InvalidEmit {
        instruction: usize,
        call: usize,
    },
    MissingFeedbackGroupCommit {
        group: StateGroupId,
    },
    MissingState(StateId),
    InvalidWordConversion {
        instruction: usize,
    },
    InvalidMathOperation {
        instruction: usize,
    },
    InvalidLazySelect {
        instruction: usize,
    },
    OutputOutOfRange(AudioRegister),
    OutputWritten {
        instruction: usize,
    },
    MissingSetOutput,
    NonFinalSetOutput {
        instruction: usize,
    },
    OutputLayoutMismatch,
    DuplicateStereoDestination {
        instruction: usize,
        register: AudioRegister,
    },
    DebugOriginCount {
        instructions: usize,
        origins: usize,
    },
    InvalidOrigin {
        instruction: usize,
    },
}

impl fmt::Display for BytecodeVerifyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid bytecode: {self:?}")
    }
}

impl Error for BytecodeVerifyError {}

fn check_scalar(
    bytecode: &Bytecode,
    initialized: &BTreeSet<usize>,
    instruction: usize,
    register: ScalarRegister,
) -> Result<(), BytecodeVerifyError> {
    if register.index() >= bytecode.scalar_register_count {
        return Err(BytecodeVerifyError::UnknownScalarRegister {
            instruction,
            register,
        });
    }
    if !initialized.contains(&register.index()) {
        return Err(BytecodeVerifyError::UninitializedScalarRegister {
            instruction,
            register,
        });
    }
    Ok(())
}

fn check_scalar_dst(
    bytecode: &Bytecode,
    instruction: usize,
    dst: ScalarRegister,
) -> Result<(), BytecodeVerifyError> {
    if dst.index() >= bytecode.scalar_register_count {
        return Err(BytecodeVerifyError::UnknownScalarRegister {
            instruction,
            register: dst,
        });
    }
    Ok(())
}

fn check_audio_dst(
    bytecode: &Bytecode,
    instruction: usize,
    dst: AudioRegister,
) -> Result<(), BytecodeVerifyError> {
    if dst.index() >= bytecode.audio_register_count {
        return Err(BytecodeVerifyError::UnknownAudioRegister {
            instruction,
            register: dst,
        });
    }
    if bytecode.output.contains(dst) {
        return Err(BytecodeVerifyError::OutputWritten { instruction });
    }
    Ok(())
}

fn check_audio(
    bytecode: &Bytecode,
    initialized: &BTreeSet<usize>,
    instruction: usize,
    register: AudioRegister,
) -> Result<(), BytecodeVerifyError> {
    if register.index() >= bytecode.audio_register_count {
        return Err(BytecodeVerifyError::UnknownAudioRegister {
            instruction,
            register,
        });
    }
    if !initialized.contains(&register.index()) {
        return Err(BytecodeVerifyError::UninitializedAudioRegister {
            instruction,
            register,
        });
    }
    Ok(())
}

fn check_wide_dst(
    bytecode: &Bytecode,
    instruction: usize,
    dst: WideRegister,
) -> Result<(), BytecodeVerifyError> {
    if dst.index() >= bytecode.wide_register_count {
        return Err(BytecodeVerifyError::UnknownWideRegister {
            instruction,
            register: dst,
        });
    }
    Ok(())
}

fn check_wide(
    bytecode: &Bytecode,
    initialized: &BTreeSet<usize>,
    instruction: usize,
    register: WideRegister,
) -> Result<(), BytecodeVerifyError> {
    check_wide_dst(bytecode, instruction, register)?;
    if !initialized.contains(&register.index()) {
        return Err(BytecodeVerifyError::UninitializedWideRegister {
            instruction,
            register,
        });
    }
    Ok(())
}

fn check_word_dst(
    bytecode: &Bytecode,
    instruction: usize,
    dst: WordRegister,
) -> Result<(), BytecodeVerifyError> {
    if dst.index() >= bytecode.word_register_count {
        return Err(BytecodeVerifyError::UnknownWordRegister {
            instruction,
            register: dst,
        });
    }
    Ok(())
}

fn check_word(
    bytecode: &Bytecode,
    initialized: &BTreeSet<usize>,
    instruction: usize,
    register: WordRegister,
) -> Result<(), BytecodeVerifyError> {
    check_word_dst(bytecode, instruction, register)?;
    if !initialized.contains(&register.index()) {
        return Err(BytecodeVerifyError::UninitializedWordRegister {
            instruction,
            register,
        });
    }
    Ok(())
}

fn check_predicate_dst(
    bytecode: &Bytecode,
    instruction: usize,
    dst: PredicateRegister,
) -> Result<(), BytecodeVerifyError> {
    if dst.index() >= bytecode.predicate_register_count {
        return Err(BytecodeVerifyError::UnknownPredicateRegister {
            instruction,
            register: dst,
        });
    }
    Ok(())
}

fn check_predicate(
    bytecode: &Bytecode,
    initialized: &BTreeSet<usize>,
    instruction: usize,
    register: PredicateRegister,
) -> Result<(), BytecodeVerifyError> {
    check_predicate_dst(bytecode, instruction, register)?;
    if !initialized.contains(&register.index()) {
        return Err(BytecodeVerifyError::UninitializedPredicateRegister {
            instruction,
            register,
        });
    }
    Ok(())
}

fn check_operand(
    bytecode: &Bytecode,
    scalar_initialized: &BTreeSet<usize>,
    audio_initialized: &BTreeSet<usize>,
    instruction: usize,
    operand: Operand,
) -> Result<(), BytecodeVerifyError> {
    match operand {
        Operand::Scalar(register) => {
            check_scalar(bytecode, scalar_initialized, instruction, register)
        }
        Operand::Audio(register) => check_audio(bytecode, audio_initialized, instruction, register),
    }
}

fn check_state(
    bytecode: &Bytecode,
    state_used: &mut BTreeSet<usize>,
    instruction: usize,
    state: StateId,
) -> Result<(), BytecodeVerifyError> {
    if state.index() >= bytecode.state_count {
        return Err(BytecodeVerifyError::UnknownState { instruction, state });
    }
    if state_used.contains(&state.index()) {
        return Err(BytecodeVerifyError::DuplicateState { instruction, state });
    }
    state_used.insert(state.index());
    Ok(())
}

fn check_output_registers(bytecode: &Bytecode) -> Result<(), BytecodeVerifyError> {
    match bytecode.output {
        OutputLayout::Mono(output) => {
            if output.index() >= bytecode.audio_register_count {
                return Err(BytecodeVerifyError::OutputOutOfRange(output));
            }
        }
        OutputLayout::Stereo { left, right } => {
            if left.index() >= bytecode.audio_register_count {
                return Err(BytecodeVerifyError::OutputOutOfRange(left));
            }
            if right.index() >= bytecode.audio_register_count {
                return Err(BytecodeVerifyError::OutputOutOfRange(right));
            }
            if left == right {
                return Err(BytecodeVerifyError::OutputLayoutMismatch);
            }
        }
    }
    Ok(())
}

fn check_final_output(bytecode: &Bytecode) -> Result<(), BytecodeVerifyError> {
    match (bytecode.output, bytecode.instructions.last()) {
        (OutputLayout::Mono(_), Some(Instruction::SetOutput { .. }))
        | (OutputLayout::Stereo { .. }, Some(Instruction::SetStereoOutput { .. })) => Ok(()),
        (OutputLayout::Mono(_), Some(Instruction::SetStereoOutput { .. }))
        | (OutputLayout::Stereo { .. }, Some(Instruction::SetOutput { .. })) => {
            Err(BytecodeVerifyError::OutputLayoutMismatch)
        }
        _ => Err(BytecodeVerifyError::MissingSetOutput),
    }
}

fn check_group_dst(
    bytecode: &Bytecode,
    instruction: usize,
    dst: GroupOperand,
) -> Result<(), BytecodeVerifyError> {
    match dst {
        GroupOperand::Scalar(register) => check_scalar_dst(bytecode, instruction, register),
        GroupOperand::Audio(register) => check_audio_dst(bytecode, instruction, register),
        GroupOperand::Wide(register) => check_wide_dst(bytecode, instruction, register),
        GroupOperand::Word(register) => check_word_dst(bytecode, instruction, register),
        GroupOperand::Predicate(register) => check_predicate_dst(bytecode, instruction, register),
    }
}

fn group_store_type(operand: GroupOperand) -> Option<StoreValueType> {
    match operand {
        GroupOperand::Audio(_) => Some(StoreValueType::Audio),
        GroupOperand::Wide(_) => Some(StoreValueType::Wide),
        GroupOperand::Word(_) => Some(StoreValueType::Word),
        GroupOperand::Predicate(_) => Some(StoreValueType::Predicate),
        GroupOperand::Scalar(_) => None,
    }
}

fn same_group_type(left: GroupOperand, right: GroupOperand) -> bool {
    group_store_type(left).is_some() && group_store_type(left) == group_store_type(right)
}

fn feedback_store_type(operand: FeedbackOperand) -> StoreValueType {
    match operand {
        FeedbackOperand::Audio(_) => StoreValueType::Audio,
        FeedbackOperand::Wide(_) => StoreValueType::Wide,
        FeedbackOperand::Word(_) => StoreValueType::Word,
        FeedbackOperand::Predicate(_) => StoreValueType::Predicate,
    }
}

#[derive(Clone, Copy)]
struct FeedbackRegisters<'a> {
    scalar: &'a BTreeSet<usize>,
    audio: &'a BTreeSet<usize>,
    wide: &'a BTreeSet<usize>,
    word: &'a BTreeSet<usize>,
    predicate: &'a BTreeSet<usize>,
}

fn check_feedback_operand(
    bytecode: &Bytecode,
    registers: FeedbackRegisters<'_>,
    instruction: usize,
    operand: FeedbackOperand,
) -> Result<(), BytecodeVerifyError> {
    match operand {
        FeedbackOperand::Audio(operand) => check_operand(
            bytecode,
            registers.scalar,
            registers.audio,
            instruction,
            operand,
        ),
        FeedbackOperand::Wide(register) => {
            check_wide(bytecode, registers.wide, instruction, register)
        }
        FeedbackOperand::Word(register) => {
            check_word(bytecode, registers.word, instruction, register)
        }
        FeedbackOperand::Predicate(register) => {
            check_predicate(bytecode, registers.predicate, instruction, register)
        }
    }
}

fn materialized_feedback_operand(dst: GroupOperand) -> Option<FeedbackOperand> {
    match dst {
        GroupOperand::Audio(register) => Some(FeedbackOperand::Audio(Operand::Audio(register))),
        GroupOperand::Wide(register) => Some(FeedbackOperand::Wide(register)),
        GroupOperand::Word(register) => Some(FeedbackOperand::Word(register)),
        GroupOperand::Scalar(_) | GroupOperand::Predicate(_) => None,
    }
}

pub(crate) fn lazy_instruction_is_pure(instruction: &Instruction) -> bool {
    matches!(
        instruction,
        Instruction::ConstScalar { .. }
            | Instruction::Lift { .. }
            | Instruction::NegScalar { .. }
            | Instruction::NegAudio { .. }
            | Instruction::BinaryScalar { .. }
            | Instruction::BinaryAudio { .. }
            | Instruction::ConstWide { .. }
            | Instruction::ConstWord { .. }
            | Instruction::ConstPredicate { .. }
            | Instruction::LiftWide { .. }
            | Instruction::WideFromAudio { .. }
            | Instruction::NarrowToAudio { .. }
            | Instruction::NarrowWordToAudio { .. }
            | Instruction::WordFromScalar { .. }
            | Instruction::SampleRate { .. }
            | Instruction::UnaryWideMath { .. }
            | Instruction::UnaryAudioMath { .. }
            | Instruction::BinaryWideMath { .. }
            | Instruction::BinaryAudioMath { .. }
            | Instruction::SelectWide { .. }
            | Instruction::SelectAudio { .. }
            | Instruction::SelectWord { .. }
            | Instruction::SelectPredicate { .. }
            | Instruction::NegWide { .. }
            | Instruction::BinaryWide { .. }
            | Instruction::NegWord { .. }
            | Instruction::BinaryWord { .. }
            | Instruction::WordBinary { .. }
            | Instruction::CompareWide { .. }
            | Instruction::CompareAudio { .. }
            | Instruction::CompareWord { .. }
            | Instruction::LazySelect { .. }
    )
}

#[derive(Clone, Default)]
struct RegisterInitialization {
    scalar: BTreeSet<usize>,
    audio: BTreeSet<usize>,
    wide: BTreeSet<usize>,
    word: BTreeSet<usize>,
    predicate: BTreeSet<usize>,
    scalar_values: BTreeMap<usize, Option<f64>>,
}

fn verify_lazy_block(
    bytecode: &Bytecode,
    block: &LazyBlock,
    initialization: &RegisterInitialization,
) -> Result<(), BytecodeVerifyError> {
    if block.origins.len() != block.instructions.len() {
        return Err(BytecodeVerifyError::DebugOriginCount {
            instructions: block.instructions.len(),
            origins: block.origins.len(),
        });
    }
    if let Some((index, _)) = block
        .instructions
        .iter()
        .enumerate()
        .find(|(_, instruction)| !lazy_instruction_is_pure(instruction))
    {
        return Err(BytecodeVerifyError::InvalidMathOperation { instruction: index });
    }
    if let Some((index, _)) = block
        .instructions
        .iter()
        .enumerate()
        .find(|(_, instruction)| lazy_instruction_overwrites_input(instruction, initialization))
    {
        return Err(BytecodeVerifyError::InvalidLazySelect { instruction: index });
    }

    let mut instructions = block.instructions.clone();
    let narrowed = AudioRegister::new(bytecode.audio_register_count);
    let mut output_registers = 1;
    let mut scalar_registers = bytecode.scalar_register_count;
    let output = match block.output {
        GroupOperand::Scalar(register) => {
            instructions.push(Instruction::Lift {
                dst: narrowed,
                src: register,
            });
            instructions.push(Instruction::SetOutput { src: narrowed });
            output_registers += 1;
            AudioRegister::new(narrowed.index() + 1)
        }
        GroupOperand::Predicate(register) => {
            let zero = ScalarRegister::new(scalar_registers);
            let one = ScalarRegister::new(scalar_registers + 1);
            scalar_registers += 2;
            instructions.push(Instruction::ConstScalar {
                dst: zero,
                value: 0.0,
            });
            instructions.push(Instruction::ConstScalar {
                dst: one,
                value: 1.0,
            });
            instructions.push(Instruction::SelectAudio {
                condition: register,
                dst: narrowed,
                when_true: Operand::Scalar(one),
                when_false: Operand::Scalar(zero),
            });
            instructions.push(Instruction::SetOutput { src: narrowed });
            output_registers += 1;
            AudioRegister::new(narrowed.index() + 1)
        }
        GroupOperand::Audio(register) => {
            instructions.push(Instruction::SetOutput { src: register });
            narrowed
        }
        GroupOperand::Wide(register) => {
            instructions.push(Instruction::NarrowToAudio {
                dst: narrowed,
                src: register,
            });
            instructions.push(Instruction::SetOutput { src: narrowed });
            output_registers += 1;
            AudioRegister::new(narrowed.index() + 1)
        }
        GroupOperand::Word(register) => {
            instructions.push(Instruction::NarrowWordToAudio {
                dst: narrowed,
                src: register,
            });
            instructions.push(Instruction::SetOutput { src: narrowed });
            output_registers += 1;
            AudioRegister::new(narrowed.index() + 1)
        }
    };
    let nested = Bytecode {
        instructions,
        scalar_register_count: scalar_registers,
        audio_register_count: bytecode.audio_register_count + output_registers,
        wide_register_count: bytecode.wide_register_count,
        word_register_count: bytecode.word_register_count,
        predicate_register_count: bytecode.predicate_register_count,
        state_count: 0,
        stores: Vec::new(),
        sequences: Vec::new(),
        events: bytecode.events.clone(),
        event_loops: bytecode.event_loops.clone(),
        emit_payloads: bytecode.emit_payloads.clone(),
        event_memory_bytes: 0,
        output: OutputLayout::Mono(output),
        debug_origins: None,
        control_source_count: 0,
        control_origins: Vec::new(),
    };
    verify_with_initializers(&nested, initialization, true)
}

fn instruction_output(instruction: &Instruction) -> Option<GroupOperand> {
    match instruction {
        Instruction::ConstScalar { dst, .. }
        | Instruction::NegScalar { dst, .. }
        | Instruction::BinaryScalar { dst, .. } => Some(GroupOperand::Scalar(*dst)),
        Instruction::Lift { dst, .. }
        | Instruction::NegAudio { dst, .. }
        | Instruction::BinaryAudio { dst, .. }
        | Instruction::NarrowToAudio { dst, .. }
        | Instruction::NarrowWordToAudio { dst, .. }
        | Instruction::UnaryAudioMath { dst, .. }
        | Instruction::BinaryAudioMath { dst, .. }
        | Instruction::SelectAudio { dst, .. } => Some(GroupOperand::Audio(*dst)),
        Instruction::ConstWide { dst, .. }
        | Instruction::LiftWide { dst, .. }
        | Instruction::WideFromAudio { dst, .. }
        | Instruction::SampleRate { dst }
        | Instruction::UnaryWideMath { dst, .. }
        | Instruction::BinaryWideMath { dst, .. }
        | Instruction::SelectWide { dst, .. }
        | Instruction::NegWide { dst, .. }
        | Instruction::BinaryWide { dst, .. } => Some(GroupOperand::Wide(*dst)),
        Instruction::ConstWord { dst, .. }
        | Instruction::WordFromScalar { dst, .. }
        | Instruction::NegWord { dst, .. }
        | Instruction::BinaryWord { dst, .. }
        | Instruction::WordBinary { dst, .. }
        | Instruction::SelectWord { dst, .. }
        | Instruction::BoundsCheck { dst, .. }
        | Instruction::EventLength { dst, .. }
        | Instruction::EmitResult { dst, .. }
        | Instruction::Clear { dst, .. } => Some(GroupOperand::Word(*dst)),
        Instruction::ConstPredicate { dst, .. }
        | Instruction::Ensure { dst, .. }
        | Instruction::CompareWide { dst, .. }
        | Instruction::CompareAudio { dst, .. }
        | Instruction::CompareWord { dst, .. }
        | Instruction::SelectPredicate { dst, .. }
        | Instruction::Cancel { dst, .. } => Some(GroupOperand::Predicate(*dst)),
        Instruction::LazySelect { dst, .. } => Some(*dst),
        Instruction::FeedbackGroupRead { dst, .. }
        | Instruction::FeedbackGroupWrite { dst, .. }
        | Instruction::StoreGet { dst, .. }
        | Instruction::SeqGet { dst, .. }
        | Instruction::EventRead { dst, .. }
        | Instruction::EventResultPayload { dst, .. } => Some(*dst),
        _ => None,
    }
}

fn lazy_instruction_overwrites_input(
    instruction: &Instruction,
    initialization: &RegisterInitialization,
) -> bool {
    match instruction_output(instruction) {
        Some(GroupOperand::Scalar(register)) => initialization.scalar.contains(&register.index()),
        Some(GroupOperand::Audio(register)) => initialization.audio.contains(&register.index()),
        Some(GroupOperand::Wide(register)) => initialization.wide.contains(&register.index()),
        Some(GroupOperand::Word(register)) => initialization.word.contains(&register.index()),
        Some(GroupOperand::Predicate(register)) => {
            initialization.predicate.contains(&register.index())
        }
        None => false,
    }
}

fn initialize_group_operand(
    output: GroupOperand,
    scalar_initialized: &mut BTreeSet<usize>,
    audio_initialized: &mut BTreeSet<usize>,
    wide_initialized: &mut BTreeSet<usize>,
    word_initialized: &mut BTreeSet<usize>,
    predicate_initialized: &mut BTreeSet<usize>,
) {
    match output {
        GroupOperand::Scalar(register) => {
            scalar_initialized.insert(register.index());
        }
        GroupOperand::Audio(register) => {
            audio_initialized.insert(register.index());
        }
        GroupOperand::Wide(register) => {
            wide_initialized.insert(register.index());
        }
        GroupOperand::Word(register) => {
            word_initialized.insert(register.index());
        }
        GroupOperand::Predicate(register) => {
            predicate_initialized.insert(register.index());
        }
    }
}

fn initialize_instruction_outputs(
    instruction: &Instruction,
    scalar_initialized: &mut BTreeSet<usize>,
    audio_initialized: &mut BTreeSet<usize>,
    wide_initialized: &mut BTreeSet<usize>,
    word_initialized: &mut BTreeSet<usize>,
    predicate_initialized: &mut BTreeSet<usize>,
) {
    if let Some(output) = instruction_output(instruction) {
        initialize_group_operand(
            output,
            scalar_initialized,
            audio_initialized,
            wide_initialized,
            word_initialized,
            predicate_initialized,
        );
    }
}

#[derive(Default)]
struct BytecodeGroupProtocol {
    reads: BTreeMap<usize, StateId>,
    writes: BTreeMap<usize, (StateId, GroupOperand)>,
    commits: Vec<(usize, Vec<FeedbackGroupField>)>,
    commit_position: Option<usize>,
}

pub fn verify(bytecode: &Bytecode) -> Result<(), BytecodeVerifyError> {
    verify_with_initializers(bytecode, &RegisterInitialization::default(), true)?;
    verify_event_loop_scoping_and_metadata(bytecode)
}

fn event_store_type(ty: EventScalarType) -> StoreValueType {
    match ty {
        EventScalarType::Sig => StoreValueType::Audio,
        EventScalarType::Sig64 => StoreValueType::Wide,
        EventScalarType::U64 => StoreValueType::Word,
        EventScalarType::Bool => StoreValueType::Predicate,
    }
}

fn verify_event_instructions(
    bytecode: &Bytecode,
    instructions: &[Instruction],
    loops: &BTreeMap<usize, usize>,
    emits: &mut BTreeSet<usize>,
    find_calls: &mut BTreeMap<usize, usize>,
) -> Result<(), BytecodeVerifyError> {
    for (instruction, operation) in instructions.iter().enumerate() {
        match operation {
            Instruction::EventLength { stream, .. } => {
                if stream >= &bytecode.events.len() {
                    return Err(BytecodeVerifyError::InvalidEvent {
                        instruction,
                        stream: *stream,
                    });
                }
            }
            Instruction::EventRead {
                dst, control, leaf, ..
            } => {
                let Some(descriptor) = loops
                    .get(control)
                    .map(|index| &bytecode.event_loops[*index])
                else {
                    return Err(BytecodeVerifyError::InvalidEvent {
                        instruction,
                        stream: usize::MAX,
                    });
                };
                if descriptor
                    .leaf_types
                    .get(*leaf)
                    .copied()
                    .map(event_store_type)
                    != group_store_type(*dst)
                {
                    return Err(BytecodeVerifyError::InvalidEvent {
                        instruction,
                        stream: descriptor.stream,
                    });
                }
            }
            Instruction::Emit {
                call,
                stream,
                values,
            } => {
                let Some(descriptor) = bytecode.events.get(*stream) else {
                    return Err(BytecodeVerifyError::InvalidEvent {
                        instruction,
                        stream: *stream,
                    });
                };
                let Some(payload) = bytecode.emit_payloads.get(*call) else {
                    return Err(BytecodeVerifyError::InvalidEmit {
                        instruction,
                        call: *call,
                    });
                };
                if !emits.insert(*call)
                    || values.len() != payload.len()
                    || payload.as_slice() != descriptor.payload_leaves.as_slice()
                    || values
                        .iter()
                        .zip(payload)
                        .any(|(value, ty)| feedback_store_type(*value) != event_store_type(*ty))
                {
                    return Err(BytecodeVerifyError::InvalidEmit {
                        instruction,
                        call: *call,
                    });
                }
            }
            Instruction::EmitResult { call, leaf, .. } => {
                if *leaf >= crate::event::EVENT_RESULT_LEAVES || !emits.contains(call) {
                    return Err(BytecodeVerifyError::InvalidEmit {
                        instruction,
                        call: *call,
                    });
                }
            }
            Instruction::Schedule {
                call,
                scheduler,
                values,
                ..
            } => {
                let Some(descriptor) = bytecode.events.get(*scheduler) else {
                    return Err(BytecodeVerifyError::InvalidEvent {
                        instruction,
                        stream: *scheduler,
                    });
                };
                let Some(payload) = bytecode.emit_payloads.get(*call) else {
                    return Err(BytecodeVerifyError::InvalidEmit {
                        instruction,
                        call: *call,
                    });
                };
                if descriptor.direction != EventDirection::Scheduler
                    || !emits.insert(*call)
                    || values.len() != payload.len()
                    || payload.as_slice() != descriptor.payload_leaves.as_slice()
                    || values
                        .iter()
                        .zip(payload)
                        .any(|(value, ty)| feedback_store_type(*value) != event_store_type(*ty))
                {
                    return Err(BytecodeVerifyError::InvalidEmit {
                        instruction,
                        call: *call,
                    });
                }
            }
            Instruction::Cancel { scheduler, .. } | Instruction::Clear { scheduler, .. } => {
                if bytecode
                    .events
                    .get(*scheduler)
                    .is_none_or(|descriptor| descriptor.direction != EventDirection::Scheduler)
                {
                    return Err(BytecodeVerifyError::InvalidEvent {
                        instruction,
                        stream: *scheduler,
                    });
                }
            }
            Instruction::Reschedule {
                call, scheduler, ..
            } => {
                if bytecode
                    .events
                    .get(*scheduler)
                    .is_none_or(|descriptor| descriptor.direction != EventDirection::Scheduler)
                    || bytecode
                        .emit_payloads
                        .get(*call)
                        .is_none_or(|payload| !payload.is_empty())
                    || !emits.insert(*call)
                {
                    return Err(BytecodeVerifyError::InvalidEmit {
                        instruction,
                        call: *call,
                    });
                }
            }
            Instruction::Find {
                call, scheduler, ..
            } => {
                let Some(descriptor) = bytecode.events.get(*scheduler) else {
                    return Err(BytecodeVerifyError::InvalidEvent {
                        instruction,
                        stream: *scheduler,
                    });
                };
                let Some(payload) = bytecode.emit_payloads.get(*call) else {
                    return Err(BytecodeVerifyError::InvalidEmit {
                        instruction,
                        call: *call,
                    });
                };
                if descriptor.direction != EventDirection::Scheduler
                    || !emits.insert(*call)
                    || payload.as_slice() != descriptor.payload_leaves.as_slice()
                {
                    return Err(BytecodeVerifyError::InvalidEmit {
                        instruction,
                        call: *call,
                    });
                }
                find_calls.insert(*call, *scheduler);
            }
            Instruction::EventResultPayload { dst, call, leaf } => {
                let Some(scheduler) = find_calls.get(call).copied() else {
                    return Err(BytecodeVerifyError::InvalidEmit {
                        instruction,
                        call: *call,
                    });
                };
                let expected = bytecode.events[scheduler]
                    .payload_leaves
                    .get(*leaf)
                    .copied()
                    .map(event_store_type);
                if expected != group_store_type(*dst) {
                    return Err(BytecodeVerifyError::InvalidEmit {
                        instruction,
                        call: *call,
                    });
                }
            }
            Instruction::BoundedLoop {
                control,
                event,
                body,
                ..
            } => {
                match event {
                    Some(stream) => {
                        let Some(descriptor) = loops
                            .get(control)
                            .map(|index| &bytecode.event_loops[*index])
                        else {
                            return Err(BytecodeVerifyError::InvalidEvent {
                                instruction,
                                stream: *stream,
                            });
                        };
                        if descriptor.stream != *stream
                            || descriptor.control != *control
                            || bytecode.events.get(*stream).is_none_or(|event| {
                                event.capacity != descriptor.capacity
                                    || event.leaves_per_event() != descriptor.leaves_per_event
                                    || event.leaf_types().collect::<Vec<_>>()
                                        != descriptor.leaf_types
                            })
                        {
                            return Err(BytecodeVerifyError::InvalidEvent {
                                instruction,
                                stream: *stream,
                            });
                        }
                    }
                    None if loops.contains_key(control) => {
                        return Err(BytecodeVerifyError::InvalidEvent {
                            instruction,
                            stream: usize::MAX,
                        });
                    }
                    None => {}
                }
                verify_event_instructions(bytecode, &body.instructions, loops, emits, find_calls)?;
            }
            Instruction::RuntimeMatch { arms, .. } => {
                for arm in arms {
                    verify_event_instructions(
                        bytecode,
                        &arm.body.instructions,
                        loops,
                        emits,
                        find_calls,
                    )?;
                }
            }
            Instruction::LazySelect {
                when_true,
                when_false,
                ..
            } => {
                verify_event_instructions(
                    bytecode,
                    &when_true.instructions,
                    loops,
                    emits,
                    find_calls,
                )?;
                verify_event_instructions(
                    bytecode,
                    &when_false.instructions,
                    loops,
                    emits,
                    find_calls,
                )?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn verify_events(bytecode: &Bytecode) -> Result<(), BytecodeVerifyError> {
    let mut queues = BTreeSet::new();
    for descriptor in &bytecode.events {
        if !queues.insert(descriptor.id) {
            return Err(BytecodeVerifyError::InvalidEvent {
                instruction: 0,
                stream: descriptor.id.index(),
            });
        }
    }
    let mut loops = BTreeMap::new();
    for (index, descriptor) in bytecode.event_loops.iter().enumerate() {
        if loops.insert(descriptor.control, index).is_some()
            || descriptor.stream >= bytecode.events.len()
            || descriptor.leaves_per_event != descriptor.leaf_types.len()
            || bytecode.events.get(descriptor.stream).is_none_or(|stream| {
                stream.capacity != descriptor.capacity
                    || stream.leaves_per_event() != descriptor.leaves_per_event
                    || stream.leaf_types().collect::<Vec<_>>() != descriptor.leaf_types
            })
        {
            return Err(BytecodeVerifyError::InvalidEvent {
                instruction: 0,
                stream: descriptor.stream,
            });
        }
    }
    verify_event_instructions(
        bytecode,
        &bytecode.instructions,
        &loops,
        &mut BTreeSet::new(),
        &mut BTreeMap::new(),
    )
}

pub(crate) fn store_value_budget_pair(ty: StoreValueType) -> (usize, usize) {
    let scalar = match ty {
        StoreValueType::Audio => EventScalarType::Sig,
        StoreValueType::Wide => EventScalarType::Sig64,
        StoreValueType::Word => EventScalarType::U64,
        StoreValueType::Predicate => EventScalarType::Bool,
    };
    scalar_budget_layout(scalar)
}

pub(crate) fn group_operand_budget_pair(operand: GroupOperand) -> (usize, usize) {
    match operand {
        GroupOperand::Scalar(_) => (8, 8),
        GroupOperand::Audio(_) => scalar_budget_layout(EventScalarType::Sig),
        GroupOperand::Wide(_) => scalar_budget_layout(EventScalarType::Sig64),
        GroupOperand::Word(_) => scalar_budget_layout(EventScalarType::U64),
        GroupOperand::Predicate(_) => scalar_budget_layout(EventScalarType::Bool),
    }
}

pub(crate) fn bytecode_store_budget_terms(stores: &[super::BytecodeStore]) -> Vec<Option<usize>> {
    stores
        .iter()
        .map(|store| {
            let pairs = store
                .leaf_types
                .iter()
                .map(|ty| store_value_budget_pair(*ty))
                .collect::<Vec<_>>();
            record_budget_layout(&pairs).and_then(|pair| store_budget_bytes(pair.0, store.capacity))
        })
        .collect()
}

pub(crate) fn bytecode_sequence_budget_terms(
    sequences: &[super::BytecodeSequence],
) -> Vec<Option<usize>> {
    sequences
        .iter()
        .map(|sequence| {
            let pairs = sequence
                .leaf_types
                .iter()
                .map(|ty| store_value_budget_pair(*ty))
                .collect::<Vec<_>>();
            record_budget_layout(&pairs)
                .and_then(|pair| seq_budget_bytes(pair.0, sequence.capacity))
        })
        .collect()
}

pub(crate) fn bytecode_loop_control_bytes(
    instructions: &[Instruction],
    events: &[EventStreamDescriptor],
) -> Option<usize> {
    let mut maximum = 0_usize;
    for instruction in instructions {
        match instruction {
            Instruction::BoundedLoop {
                accumulators,
                next,
                body,
                event,
                ..
            } => {
                let acc_pairs = accumulators
                    .iter()
                    .map(|operand| group_operand_budget_pair(*operand))
                    .collect::<Vec<_>>();
                let next_sizes = next.iter().try_fold(0_usize, |sum, operand| {
                    sum.checked_add(group_operand_budget_pair(*operand).0)
                })?;
                let snapshot = match event {
                    Some(stream) => loop_snapshot_budget_bytes(events.get(*stream)?)?,
                    None => 0,
                };
                let frame = loop_frame_budget_bytes(snapshot, &acc_pairs, next_sizes)?;
                let nested = bytecode_loop_control_bytes(&body.instructions, events)?;
                maximum = maximum.max(frame.checked_add(nested)?);
            }
            Instruction::RuntimeMatch { arms, .. } => {
                let mut match_max = 0_usize;
                for arm in arms {
                    match_max =
                        match_max.max(bytecode_loop_control_bytes(&arm.body.instructions, events)?);
                }
                maximum = maximum.max(match_max);
            }
            Instruction::LazySelect {
                when_true,
                when_false,
                ..
            } => {
                let left = bytecode_loop_control_bytes(&when_true.instructions, events)?;
                let right = bytecode_loop_control_bytes(&when_false.instructions, events)?;
                maximum = maximum.max(left.max(right));
            }
            _ => {}
        }
    }
    Some(maximum)
}

pub(crate) fn bytecode_event_memory_budget(bytecode: &Bytecode) -> Option<usize> {
    let control_bytes = bytecode_loop_control_bytes(&bytecode.instructions, &bytecode.events)?;
    let store_terms = bytecode_store_budget_terms(&bytecode.stores);
    let sequence_terms = bytecode_sequence_budget_terms(&bytecode.sequences);
    event_budget_sum(
        &bytecode.events,
        store_terms.into_iter(),
        sequence_terms.into_iter(),
        bytecode.emit_payloads.len(),
        control_bytes,
    )
}

struct EventLoopScope {
    control: usize,
    index_word: usize,
    stream: usize,
}

fn operand_writes_active_word(operand: GroupOperand, active_indices: &[usize]) -> bool {
    matches!(operand, GroupOperand::Word(register) if active_indices.contains(&register.index()))
}

fn instruction_writes_active_word(instruction: &Instruction, active_indices: &[usize]) -> bool {
    match instruction {
        Instruction::ConstWord { dst, .. }
        | Instruction::WordFromScalar { dst, .. }
        | Instruction::SelectWord { dst, .. }
        | Instruction::NegWord { dst, .. }
        | Instruction::BinaryWord { dst, .. }
        | Instruction::WordBinary { dst, .. }
        | Instruction::FeedbackWordRead { dst, .. }
        | Instruction::FeedbackWordWrite { dst, .. }
        | Instruction::BoundsCheck { dst, .. }
        | Instruction::EventLength { dst, .. }
        | Instruction::EmitResult { dst, .. }
        | Instruction::Clear { dst, .. } => active_indices.contains(&dst.index()),
        Instruction::FeedbackGroupRead { dst, .. }
        | Instruction::FeedbackGroupWrite { dst, .. }
        | Instruction::LazySelect { dst, .. }
        | Instruction::StoreGet { dst, .. }
        | Instruction::SeqGet { dst, .. }
        | Instruction::EventRead { dst, .. }
        | Instruction::EventResultPayload { dst, .. } => {
            operand_writes_active_word(*dst, active_indices)
        }
        _ => false,
    }
}

fn verify_real_event_tree(
    instructions: &[Instruction],
    loops_map: &BTreeMap<usize, usize>,
    active_loops: &mut Vec<EventLoopScope>,
    active_indices: &mut Vec<usize>,
    seen_controls: &mut BTreeSet<usize>,
    result_instructions: &mut usize,
) -> Result<(), BytecodeVerifyError> {
    for instruction in instructions {
        match instruction {
            Instruction::BoundedLoop {
                control,
                index,
                accumulators,
                next,
                body,
                event,
                ..
            } => {
                if active_indices.contains(&index.index())
                    || accumulators
                        .iter()
                        .chain(next)
                        .any(|operand| operand_writes_active_word(*operand, active_indices))
                {
                    return Err(BytecodeVerifyError::InvalidControlFlow { instruction: 0 });
                }
                match event {
                    Some(stream) => {
                        if !seen_controls.insert(*control) || !loops_map.contains_key(control) {
                            return Err(BytecodeVerifyError::InvalidEvent {
                                instruction: 0,
                                stream: *stream,
                            });
                        }
                        active_loops.push(EventLoopScope {
                            control: *control,
                            index_word: index.index(),
                            stream: *stream,
                        });
                        active_indices.push(index.index());
                        let nested = verify_real_event_tree(
                            &body.instructions,
                            loops_map,
                            active_loops,
                            active_indices,
                            seen_controls,
                            result_instructions,
                        );
                        active_loops.pop();
                        active_indices.pop();
                        nested?;
                    }
                    None => {
                        active_indices.push(index.index());
                        let nested = verify_real_event_tree(
                            &body.instructions,
                            loops_map,
                            active_loops,
                            active_indices,
                            seen_controls,
                            result_instructions,
                        );
                        active_indices.pop();
                        nested?;
                    }
                }
            }
            Instruction::RuntimeMatch { arms, results } => {
                if results
                    .iter()
                    .any(|operand| operand_writes_active_word(*operand, active_indices))
                {
                    return Err(BytecodeVerifyError::InvalidControlFlow { instruction: 0 });
                }
                for arm in arms {
                    verify_real_event_tree(
                        &arm.body.instructions,
                        loops_map,
                        active_loops,
                        active_indices,
                        seen_controls,
                        result_instructions,
                    )?;
                }
            }
            Instruction::LazySelect {
                when_true,
                when_false,
                ..
            } => {
                verify_real_event_tree(
                    &when_true.instructions,
                    loops_map,
                    active_loops,
                    active_indices,
                    seen_controls,
                    result_instructions,
                )?;
                verify_real_event_tree(
                    &when_false.instructions,
                    loops_map,
                    active_loops,
                    active_indices,
                    seen_controls,
                    result_instructions,
                )?;
            }
            other => {
                if instruction_writes_active_word(other, active_indices) {
                    return Err(BytecodeVerifyError::InvalidControlFlow { instruction: 0 });
                }
                if matches!(
                    other,
                    Instruction::Emit { .. }
                        | Instruction::Schedule { .. }
                        | Instruction::Reschedule { .. }
                        | Instruction::Find { .. }
                ) {
                    *result_instructions += 1;
                }
                if let Instruction::EventRead { control, index, .. } = other {
                    let matching = active_loops.iter().find(|entry| entry.control == *control);
                    let Some(entry) = matching else {
                        return Err(BytecodeVerifyError::InvalidEvent {
                            instruction: 0,
                            stream: *control,
                        });
                    };
                    if entry.index_word != index.index() {
                        return Err(BytecodeVerifyError::InvalidEvent {
                            instruction: 0,
                            stream: entry.stream,
                        });
                    }
                }
            }
        }
    }
    Ok(())
}

fn verify_event_loop_scoping_and_metadata(bytecode: &Bytecode) -> Result<(), BytecodeVerifyError> {
    let loops_map = bytecode
        .event_loops
        .iter()
        .enumerate()
        .map(|(index, descriptor)| (descriptor.control, index))
        .collect::<BTreeMap<_, _>>();
    let mut active_loops = Vec::new();
    let mut active_indices = Vec::new();
    let mut seen_controls = BTreeSet::new();
    let mut result_instructions = 0_usize;
    verify_real_event_tree(
        &bytecode.instructions,
        &loops_map,
        &mut active_loops,
        &mut active_indices,
        &mut seen_controls,
        &mut result_instructions,
    )?;
    if seen_controls.len() != bytecode.event_loops.len() {
        return Err(BytecodeVerifyError::InvalidEvent {
            instruction: 0,
            stream: usize::MAX,
        });
    }
    if result_instructions != bytecode.emit_payloads.len() {
        return Err(BytecodeVerifyError::InvalidEmit {
            instruction: 0,
            call: bytecode.emit_payloads.len(),
        });
    }
    if bytecode_event_memory_budget(bytecode) != Some(bytecode.event_memory_bytes) {
        return Err(BytecodeVerifyError::InvalidEvent {
            instruction: 0,
            stream: usize::MAX,
        });
    }
    Ok(())
}

fn verify_sequences(bytecode: &Bytecode) -> Result<(), BytecodeVerifyError> {
    for (sequence_index, sequence) in bytecode.sequences.iter().enumerate() {
        if sequence.leaves_per_element != sequence.leaf_types.len() {
            return Err(BytecodeVerifyError::InvalidSequence {
                instruction: 0,
                sequence: sequence_index,
            });
        }
    }
    Ok(())
}

fn initial_for_store_type(ty: StoreValueType) -> FeedbackInitial {
    match ty {
        StoreValueType::Audio => FeedbackInitial::Audio(0.0),
        StoreValueType::Wide => FeedbackInitial::Wide(0.0),
        StoreValueType::Word => FeedbackInitial::Word(0),
        StoreValueType::Predicate => FeedbackInitial::Predicate(false),
    }
}

fn group_feedback_operand(operand: GroupOperand) -> Option<FeedbackOperand> {
    match operand {
        GroupOperand::Audio(register) => Some(FeedbackOperand::Audio(Operand::Audio(register))),
        GroupOperand::Wide(register) => Some(FeedbackOperand::Wide(register)),
        GroupOperand::Word(register) => Some(FeedbackOperand::Word(register)),
        GroupOperand::Predicate(register) => Some(FeedbackOperand::Predicate(register)),
        GroupOperand::Scalar(_) => None,
    }
}

fn initialize_group(initialization: &mut RegisterInitialization, operand: GroupOperand) {
    match operand {
        GroupOperand::Scalar(register) => {
            initialization.scalar.insert(register.index());
        }
        GroupOperand::Audio(register) => {
            initialization.audio.insert(register.index());
        }
        GroupOperand::Wide(register) => {
            initialization.wide.insert(register.index());
        }
        GroupOperand::Word(register) => {
            initialization.word.insert(register.index());
        }
        GroupOperand::Predicate(register) => {
            initialization.predicate.insert(register.index());
        }
    }
}

fn read_only_instruction(instruction: &Instruction) -> bool {
    match instruction {
        Instruction::Phase { .. }
        | Instruction::PhaseWithReset { .. }
        | Instruction::Delay { .. }
        | Instruction::FeedbackRead { .. }
        | Instruction::FeedbackWrite { .. }
        | Instruction::FeedbackWideRead { .. }
        | Instruction::FeedbackWideWrite { .. }
        | Instruction::FeedbackWordRead { .. }
        | Instruction::FeedbackWordWrite { .. }
        | Instruction::FeedbackGroupRead { .. }
        | Instruction::FeedbackGroupWrite { .. }
        | Instruction::FeedbackGroupCommit { .. }
        | Instruction::StoreSet { .. }
        | Instruction::Emit { .. }
        | Instruction::Schedule { .. }
        | Instruction::Cancel { .. }
        | Instruction::Reschedule { .. }
        | Instruction::Clear { .. } => false,
        Instruction::BoundedLoop {
            body, read_only, ..
        } => *read_only && body.instructions.iter().all(read_only_instruction),
        Instruction::RuntimeMatch { arms, .. } => arms
            .iter()
            .all(|arm| arm.body.instructions.iter().all(read_only_instruction)),
        _ => true,
    }
}

fn verify_control_block(
    bytecode: &Bytecode,
    block: &ControlBlock,
    initialization: &RegisterInitialization,
) -> Result<(), BytecodeVerifyError> {
    if block.origins.len() != block.instructions.len()
        || block.sources.len() != block.instructions.len()
    {
        return Err(BytecodeVerifyError::DebugOriginCount {
            instructions: block.instructions.len(),
            origins: block.origins.len().max(block.sources.len()),
        });
    }
    let mut instructions = block.instructions.clone();
    let mut stores = bytecode.stores.clone();
    let mut output_values = Vec::with_capacity(block.outputs.len());
    let mut output_types = Vec::with_capacity(block.outputs.len());
    for output in &block.outputs {
        let Some(value) = group_feedback_operand(*output) else {
            return Err(BytecodeVerifyError::InvalidControlFlow { instruction: 0 });
        };
        let Some(ty) = group_store_type(*output) else {
            return Err(BytecodeVerifyError::InvalidControlFlow { instruction: 0 });
        };
        output_values.push(value);
        output_types.push(ty);
    }
    let output_store = stores.len();
    stores.push(super::BytecodeStore {
        capacity: 1,
        leaves_per_element: output_types.len(),
        initial: output_types
            .iter()
            .map(|ty| initial_for_store_type(*ty))
            .collect(),
        leaf_types: output_types,
    });
    let zero = WordRegister::new(bytecode.word_register_count);
    instructions.push(Instruction::ConstWord {
        dst: zero,
        value: 0,
    });
    instructions.push(Instruction::StoreSet {
        store: output_store,
        index: zero,
        values: output_values,
    });
    let scalar = ScalarRegister::new(bytecode.scalar_register_count);
    let audio = AudioRegister::new(bytecode.audio_register_count);
    instructions.push(Instruction::ConstScalar {
        dst: scalar,
        value: 0.0,
    });
    instructions.push(Instruction::Lift {
        dst: audio,
        src: scalar,
    });
    instructions.push(Instruction::SetOutput { src: audio });
    let nested = Bytecode {
        instructions,
        scalar_register_count: bytecode.scalar_register_count + 1,
        audio_register_count: bytecode.audio_register_count + 2,
        wide_register_count: bytecode.wide_register_count,
        word_register_count: bytecode.word_register_count + 1,
        predicate_register_count: bytecode.predicate_register_count,
        state_count: bytecode.state_count,
        stores,
        sequences: bytecode.sequences.clone(),
        events: bytecode.events.clone(),
        event_loops: bytecode.event_loops.clone(),
        emit_payloads: bytecode.emit_payloads.clone(),
        event_memory_bytes: 0,
        output: OutputLayout::Mono(AudioRegister::new(audio.index() + 1)),
        debug_origins: None,
        control_source_count: 0,
        control_origins: Vec::new(),
    };
    verify_with_initializers(&nested, initialization, false)
}

fn verify_stores(bytecode: &Bytecode) -> Result<(), BytecodeVerifyError> {
    for (store_index, store) in bytecode.stores.iter().enumerate() {
        let expected = usize::try_from(store.capacity)
            .ok()
            .and_then(|capacity| capacity.checked_mul(store.leaves_per_element));
        if store.leaves_per_element != store.leaf_types.len()
            || expected != Some(store.initial.len())
        {
            return Err(BytecodeVerifyError::InvalidStore {
                instruction: 0,
                store: store_index,
            });
        }
        for (leaf, initial) in store.initial.iter().enumerate() {
            let ty = store.leaf_types[leaf % store.leaves_per_element.max(1)];
            let type_matches = matches!(
                (ty, initial),
                (StoreValueType::Audio, FeedbackInitial::Audio(_))
                    | (StoreValueType::Wide, FeedbackInitial::Wide(_))
                    | (StoreValueType::Word, FeedbackInitial::Word(_))
                    | (StoreValueType::Predicate, FeedbackInitial::Predicate(_))
            );
            let finite = match initial {
                FeedbackInitial::Audio(value) => value.is_finite(),
                FeedbackInitial::Wide(value) => value.is_finite(),
                FeedbackInitial::Word(_) | FeedbackInitial::Predicate(_) => true,
            };
            if !type_matches || !finite {
                return Err(BytecodeVerifyError::InvalidStore {
                    instruction: 0,
                    store: store_index,
                });
            }
        }
    }
    Ok(())
}

fn collect_state_uses(instructions: &[Instruction], states: &mut BTreeSet<usize>) {
    for instruction in instructions {
        match instruction {
            Instruction::Delay { state, .. }
            | Instruction::FeedbackRead { state, .. }
            | Instruction::FeedbackWideRead { state, .. }
            | Instruction::FeedbackWordRead { state, .. }
            | Instruction::FeedbackGroupRead { state, .. }
            | Instruction::Phase { state, .. }
            | Instruction::PhaseWithReset { state, .. } => {
                states.insert(state.index());
            }
            Instruction::LazySelect {
                when_true,
                when_false,
                ..
            } => {
                collect_state_uses(&when_true.instructions, states);
                collect_state_uses(&when_false.instructions, states);
            }
            Instruction::BoundedLoop { body, .. } => {
                collect_state_uses(&body.instructions, states);
            }
            Instruction::RuntimeMatch { arms, .. } => {
                for arm in arms {
                    collect_state_uses(&arm.body.instructions, states);
                }
            }
            _ => {}
        }
    }
}

fn verify_with_initializers(
    bytecode: &Bytecode,
    initialization: &RegisterInitialization,
    require_all_states: bool,
) -> Result<(), BytecodeVerifyError> {
    let mut scalar_initialized = initialization.scalar.clone();
    let mut audio_initialized = initialization.audio.clone();
    let mut wide_initialized = initialization.wide.clone();
    let mut word_initialized = initialization.word.clone();
    let mut predicate_initialized = initialization.predicate.clone();
    let mut scalar_values = initialization.scalar_values.clone();
    let mut state_used = BTreeSet::new();
    let mut feedback_reads = Vec::new();
    let mut wide_feedback_reads = Vec::new();
    let mut word_feedback_reads = Vec::new();
    let mut feedback_writes = Vec::new();
    let mut groups: BTreeMap<StateGroupId, BytecodeGroupProtocol> = BTreeMap::new();
    let mut group_states = BTreeMap::new();
    let mut delay_buffer_bytes = 0_usize;

    verify_stores(bytecode)?;
    verify_sequences(bytecode)?;
    verify_events(bytecode)?;
    check_output_registers(bytecode)?;
    check_final_output(bytecode)?;

    for (instruction_index, instruction) in bytecode.instructions.iter().enumerate() {
        match instruction {
            Instruction::ConstScalar { dst, value } => {
                check_scalar_dst(bytecode, instruction_index, *dst)?;
                if !value.is_finite() {
                    return Err(BytecodeVerifyError::NonFiniteConstant {
                        instruction: instruction_index,
                    });
                }
                scalar_initialized.insert(dst.index());
                scalar_values.insert(dst.index(), Some(*value));
            }
            Instruction::Lift { dst, src } => {
                check_audio_dst(bytecode, instruction_index, *dst)?;
                check_scalar(bytecode, &scalar_initialized, instruction_index, *src)?;
                audio_initialized.insert(dst.index());
            }
            Instruction::NegScalar { dst, src } => {
                check_scalar_dst(bytecode, instruction_index, *dst)?;
                check_scalar(bytecode, &scalar_initialized, instruction_index, *src)?;
                scalar_initialized.insert(dst.index());
                let value = scalar_values.get(&src.index()).copied().flatten();
                scalar_values.insert(dst.index(), value.map(|value| -value));
            }
            Instruction::NegAudio { dst, src } => {
                check_audio_dst(bytecode, instruction_index, *dst)?;
                check_audio(bytecode, &audio_initialized, instruction_index, *src)?;
                audio_initialized.insert(dst.index());
            }
            Instruction::BinaryScalar { op, dst, lhs, rhs } => {
                check_scalar_dst(bytecode, instruction_index, *dst)?;
                check_scalar(bytecode, &scalar_initialized, instruction_index, *lhs)?;
                check_scalar(bytecode, &scalar_initialized, instruction_index, *rhs)?;
                scalar_initialized.insert(dst.index());
                let lhs_value = scalar_values.get(&lhs.index()).copied().flatten();
                let rhs_value = scalar_values.get(&rhs.index()).copied().flatten();
                let value = match (lhs_value, rhs_value) {
                    (Some(lhs), Some(rhs)) => Some(match op {
                        BinaryOp::Add => lhs + rhs,
                        BinaryOp::Subtract => lhs - rhs,
                        BinaryOp::Multiply => lhs * rhs,
                        BinaryOp::Divide => lhs / rhs,
                    }),
                    _ => None,
                };
                scalar_values.insert(dst.index(), value);
            }
            Instruction::BinaryAudio { dst, lhs, rhs, .. } => {
                check_audio_dst(bytecode, instruction_index, *dst)?;
                check_operand(
                    bytecode,
                    &scalar_initialized,
                    &audio_initialized,
                    instruction_index,
                    *lhs,
                )?;
                check_operand(
                    bytecode,
                    &scalar_initialized,
                    &audio_initialized,
                    instruction_index,
                    *rhs,
                )?;
                audio_initialized.insert(dst.index());
            }
            Instruction::MakeStereo {
                dst_left,
                dst_right,
                src_left,
                src_right,
            } => {
                check_audio_dst(bytecode, instruction_index, *dst_left)?;
                check_audio_dst(bytecode, instruction_index, *dst_right)?;
                if dst_left == dst_right {
                    return Err(BytecodeVerifyError::DuplicateStereoDestination {
                        instruction: instruction_index,
                        register: *dst_left,
                    });
                }
                check_audio(bytecode, &audio_initialized, instruction_index, *src_left)?;
                check_audio(bytecode, &audio_initialized, instruction_index, *src_right)?;
                audio_initialized.insert(dst_left.index());
                audio_initialized.insert(dst_right.index());
            }
            Instruction::Delay {
                dst,
                input,
                frames,
                state,
            } => {
                check_audio_dst(bytecode, instruction_index, *dst)?;
                check_operand(
                    bytecode,
                    &scalar_initialized,
                    &audio_initialized,
                    instruction_index,
                    *input,
                )?;
                if *frames == 0 {
                    return Err(BytecodeVerifyError::InvalidDelayFrames {
                        instruction: instruction_index,
                    });
                }
                let bytes = frames.checked_mul(size_of::<f32>()).ok_or(
                    BytecodeVerifyError::DelayBufferSizeOverflow {
                        instruction: instruction_index,
                    },
                )?;
                delay_buffer_bytes = delay_buffer_bytes.checked_add(bytes).ok_or(
                    BytecodeVerifyError::DelayBufferSizeOverflow {
                        instruction: instruction_index,
                    },
                )?;
                check_state(bytecode, &mut state_used, instruction_index, *state)?;
                audio_initialized.insert(dst.index());
            }
            Instruction::FeedbackRead {
                dst,
                initial,
                state,
            } => {
                check_audio_dst(bytecode, instruction_index, *dst)?;
                if !initial.is_finite() {
                    return Err(BytecodeVerifyError::NonFiniteFeedbackInitial {
                        instruction: instruction_index,
                    });
                }
                check_state(bytecode, &mut state_used, instruction_index, *state)?;
                feedback_reads.push(state.index());
                audio_initialized.insert(dst.index());
            }
            Instruction::FeedbackWrite { dst, value, state } => {
                check_audio_dst(bytecode, instruction_index, *dst)?;
                check_operand(
                    bytecode,
                    &scalar_initialized,
                    &audio_initialized,
                    instruction_index,
                    *value,
                )?;
                if state.index() >= bytecode.state_count {
                    return Err(BytecodeVerifyError::UnknownState {
                        instruction: instruction_index,
                        state: *state,
                    });
                }
                if !feedback_reads.contains(&state.index()) {
                    return Err(BytecodeVerifyError::InvalidFeedbackState {
                        instruction: instruction_index,
                        state: *state,
                    });
                }
                if feedback_writes.contains(&state.index()) {
                    return Err(BytecodeVerifyError::DuplicateFeedbackWrite {
                        instruction: instruction_index,
                        state: *state,
                    });
                }
                feedback_writes.push(state.index());
                audio_initialized.insert(dst.index());
            }
            Instruction::ConstWide { dst, value } => {
                check_wide_dst(bytecode, instruction_index, *dst)?;
                if !value.is_finite() {
                    return Err(BytecodeVerifyError::NonFiniteConstant {
                        instruction: instruction_index,
                    });
                }
                wide_initialized.insert(dst.index());
            }
            Instruction::ConstWord { dst, .. } => {
                check_word_dst(bytecode, instruction_index, *dst)?;
                word_initialized.insert(dst.index());
            }
            Instruction::ConstPredicate { dst, .. } => {
                check_predicate_dst(bytecode, instruction_index, *dst)?;
                predicate_initialized.insert(dst.index());
            }
            Instruction::LiftWide { dst, src } => {
                check_wide_dst(bytecode, instruction_index, *dst)?;
                check_scalar(bytecode, &scalar_initialized, instruction_index, *src)?;
                wide_initialized.insert(dst.index());
            }
            Instruction::WideFromAudio { dst, src } => {
                check_wide_dst(bytecode, instruction_index, *dst)?;
                check_operand(
                    bytecode,
                    &scalar_initialized,
                    &audio_initialized,
                    instruction_index,
                    *src,
                )?;
                wide_initialized.insert(dst.index());
            }
            Instruction::WideFromWord { dst, src } => {
                check_wide_dst(bytecode, instruction_index, *dst)?;
                check_word(bytecode, &word_initialized, instruction_index, *src)?;
                wide_initialized.insert(dst.index());
            }
            Instruction::NarrowToAudio { dst, src } => {
                check_audio_dst(bytecode, instruction_index, *dst)?;
                check_wide(bytecode, &wide_initialized, instruction_index, *src)?;
                audio_initialized.insert(dst.index());
            }
            Instruction::NarrowWordToAudio { dst, src } => {
                check_audio_dst(bytecode, instruction_index, *dst)?;
                check_word(bytecode, &word_initialized, instruction_index, *src)?;
                audio_initialized.insert(dst.index());
            }
            Instruction::WordFromScalar { dst, src } => {
                check_word_dst(bytecode, instruction_index, *dst)?;
                check_scalar(bytecode, &scalar_initialized, instruction_index, *src)?;
                let Some(Some(value)) = scalar_values.get(&src.index()).copied() else {
                    return Err(BytecodeVerifyError::InvalidWordConversion {
                        instruction: instruction_index,
                    });
                };
                if !value.is_finite()
                    || !(0.0..=9_007_199_254_740_991.0).contains(&value)
                    || value.fract() != 0.0
                {
                    return Err(BytecodeVerifyError::InvalidWordConversion {
                        instruction: instruction_index,
                    });
                }
                word_initialized.insert(dst.index());
            }
            Instruction::SampleRate { dst } => {
                check_wide_dst(bytecode, instruction_index, *dst)?;
                wide_initialized.insert(dst.index());
            }
            Instruction::Ensure { dst, condition } => {
                check_predicate_dst(bytecode, instruction_index, *dst)?;
                check_predicate(
                    bytecode,
                    &predicate_initialized,
                    instruction_index,
                    *condition,
                )?;
                predicate_initialized.insert(dst.index());
            }
            Instruction::EnsureFiniteWide { dst, src } => {
                check_wide_dst(bytecode, instruction_index, *dst)?;
                check_wide(bytecode, &wide_initialized, instruction_index, *src)?;
                wide_initialized.insert(dst.index());
            }
            Instruction::EnsureFiniteAudio { dst, src } => {
                check_audio_dst(bytecode, instruction_index, *dst)?;
                check_operand(
                    bytecode,
                    &scalar_initialized,
                    &audio_initialized,
                    instruction_index,
                    *src,
                )?;
                audio_initialized.insert(dst.index());
            }
            Instruction::UnaryWideMath { op: _, dst, src } => {
                check_wide_dst(bytecode, instruction_index, *dst)?;
                check_wide(bytecode, &wide_initialized, instruction_index, *src)?;
                wide_initialized.insert(dst.index());
            }
            Instruction::UnaryAudioMath { op, dst, src } => {
                if matches!(op, UnaryMathOp::Exp | UnaryMathOp::Abs) {
                    return Err(BytecodeVerifyError::InvalidMathOperation {
                        instruction: instruction_index,
                    });
                }
                check_audio_dst(bytecode, instruction_index, *dst)?;
                check_operand(
                    bytecode,
                    &scalar_initialized,
                    &audio_initialized,
                    instruction_index,
                    *src,
                )?;
                audio_initialized.insert(dst.index());
            }
            Instruction::BinaryWideMath { dst, lhs, rhs, .. } => {
                check_wide_dst(bytecode, instruction_index, *dst)?;
                check_wide(bytecode, &wide_initialized, instruction_index, *lhs)?;
                check_wide(bytecode, &wide_initialized, instruction_index, *rhs)?;
                wide_initialized.insert(dst.index());
            }
            Instruction::BinaryAudioMath { dst, lhs, rhs, .. } => {
                check_audio_dst(bytecode, instruction_index, *dst)?;
                for operand in [lhs, rhs] {
                    check_operand(
                        bytecode,
                        &scalar_initialized,
                        &audio_initialized,
                        instruction_index,
                        *operand,
                    )?;
                }
                audio_initialized.insert(dst.index());
            }
            Instruction::Phase { dst, freq, state } => {
                check_wide_dst(bytecode, instruction_index, *dst)?;
                check_operand(
                    bytecode,
                    &scalar_initialized,
                    &audio_initialized,
                    instruction_index,
                    *freq,
                )?;
                check_state(bytecode, &mut state_used, instruction_index, *state)?;
                wide_initialized.insert(dst.index());
            }
            Instruction::PhaseWithReset {
                dst,
                reset,
                freq,
                state,
            } => {
                check_wide_dst(bytecode, instruction_index, *dst)?;
                check_predicate(bytecode, &predicate_initialized, instruction_index, *reset)?;
                check_operand(
                    bytecode,
                    &scalar_initialized,
                    &audio_initialized,
                    instruction_index,
                    *freq,
                )?;
                check_state(bytecode, &mut state_used, instruction_index, *state)?;
                wide_initialized.insert(dst.index());
            }
            Instruction::PhaseStep { dst, freq } => {
                check_wide_dst(bytecode, instruction_index, *dst)?;
                check_operand(
                    bytecode,
                    &scalar_initialized,
                    &audio_initialized,
                    instruction_index,
                    *freq,
                )?;
                wide_initialized.insert(dst.index());
            }
            Instruction::SelectWide {
                condition,
                dst,
                when_true,
                when_false,
            } => {
                check_predicate(
                    bytecode,
                    &predicate_initialized,
                    instruction_index,
                    *condition,
                )?;
                check_wide_dst(bytecode, instruction_index, *dst)?;
                check_wide(bytecode, &wide_initialized, instruction_index, *when_true)?;
                check_wide(bytecode, &wide_initialized, instruction_index, *when_false)?;
                wide_initialized.insert(dst.index());
            }
            Instruction::SelectAudio {
                condition,
                dst,
                when_true,
                when_false,
            } => {
                check_predicate(
                    bytecode,
                    &predicate_initialized,
                    instruction_index,
                    *condition,
                )?;
                check_audio_dst(bytecode, instruction_index, *dst)?;
                for operand in [when_true, when_false] {
                    check_operand(
                        bytecode,
                        &scalar_initialized,
                        &audio_initialized,
                        instruction_index,
                        *operand,
                    )?;
                }
                audio_initialized.insert(dst.index());
            }
            Instruction::SelectWord {
                condition,
                dst,
                when_true,
                when_false,
            } => {
                check_predicate(
                    bytecode,
                    &predicate_initialized,
                    instruction_index,
                    *condition,
                )?;
                check_word_dst(bytecode, instruction_index, *dst)?;
                check_word(bytecode, &word_initialized, instruction_index, *when_true)?;
                check_word(bytecode, &word_initialized, instruction_index, *when_false)?;
                word_initialized.insert(dst.index());
            }
            Instruction::SelectPredicate {
                condition,
                dst,
                when_true,
                when_false,
            } => {
                check_predicate(
                    bytecode,
                    &predicate_initialized,
                    instruction_index,
                    *condition,
                )?;
                check_predicate_dst(bytecode, instruction_index, *dst)?;
                check_predicate(
                    bytecode,
                    &predicate_initialized,
                    instruction_index,
                    *when_true,
                )?;
                check_predicate(
                    bytecode,
                    &predicate_initialized,
                    instruction_index,
                    *when_false,
                )?;
                predicate_initialized.insert(dst.index());
            }
            Instruction::BoundsCheck { dst, index, .. } => {
                check_word_dst(bytecode, instruction_index, *dst)?;
                check_word(bytecode, &word_initialized, instruction_index, *index)?;
                word_initialized.insert(dst.index());
            }
            Instruction::StoreGet {
                dst,
                store,
                index,
                leaf,
            } => {
                let Some(descriptor) = bytecode.stores.get(*store) else {
                    return Err(BytecodeVerifyError::InvalidStore {
                        instruction: instruction_index,
                        store: *store,
                    });
                };
                check_group_dst(bytecode, instruction_index, *dst)?;
                check_word(bytecode, &word_initialized, instruction_index, *index)?;
                if descriptor.leaf_types.get(*leaf).copied() != group_store_type(*dst) {
                    return Err(BytecodeVerifyError::InvalidStore {
                        instruction: instruction_index,
                        store: *store,
                    });
                }
                initialize_instruction_outputs(
                    instruction,
                    &mut scalar_initialized,
                    &mut audio_initialized,
                    &mut wide_initialized,
                    &mut word_initialized,
                    &mut predicate_initialized,
                );
            }
            Instruction::StoreSet {
                store,
                index,
                values,
            } => {
                let Some(descriptor) = bytecode.stores.get(*store) else {
                    return Err(BytecodeVerifyError::InvalidStore {
                        instruction: instruction_index,
                        store: *store,
                    });
                };
                check_word(bytecode, &word_initialized, instruction_index, *index)?;
                if values.len() != descriptor.leaf_types.len() {
                    return Err(BytecodeVerifyError::InvalidStore {
                        instruction: instruction_index,
                        store: *store,
                    });
                }
                for (value, expected) in values.iter().zip(&descriptor.leaf_types) {
                    check_feedback_operand(
                        bytecode,
                        FeedbackRegisters {
                            scalar: &scalar_initialized,
                            audio: &audio_initialized,
                            wide: &wide_initialized,
                            word: &word_initialized,
                            predicate: &predicate_initialized,
                        },
                        instruction_index,
                        *value,
                    )?;
                    if feedback_store_type(*value) != *expected {
                        return Err(BytecodeVerifyError::InvalidStore {
                            instruction: instruction_index,
                            store: *store,
                        });
                    }
                }
            }
            Instruction::SeqWrite {
                sequence,
                element,
                values,
            } => {
                let Some(descriptor) = bytecode.sequences.get(*sequence) else {
                    return Err(BytecodeVerifyError::InvalidSequence {
                        instruction: instruction_index,
                        sequence: *sequence,
                    });
                };
                if *element >= descriptor.capacity || values.len() != descriptor.leaf_types.len() {
                    return Err(BytecodeVerifyError::InvalidSequence {
                        instruction: instruction_index,
                        sequence: *sequence,
                    });
                }
                for (value, expected) in values.iter().zip(&descriptor.leaf_types) {
                    check_feedback_operand(
                        bytecode,
                        FeedbackRegisters {
                            scalar: &scalar_initialized,
                            audio: &audio_initialized,
                            wide: &wide_initialized,
                            word: &word_initialized,
                            predicate: &predicate_initialized,
                        },
                        instruction_index,
                        *value,
                    )?;
                    if feedback_store_type(*value) != *expected {
                        return Err(BytecodeVerifyError::InvalidSequence {
                            instruction: instruction_index,
                            sequence: *sequence,
                        });
                    }
                }
            }
            Instruction::SeqGet {
                dst,
                sequence,
                index,
                leaf,
            } => {
                let Some(descriptor) = bytecode.sequences.get(*sequence) else {
                    return Err(BytecodeVerifyError::InvalidSequence {
                        instruction: instruction_index,
                        sequence: *sequence,
                    });
                };
                check_group_dst(bytecode, instruction_index, *dst)?;
                check_word(bytecode, &word_initialized, instruction_index, *index)?;
                if descriptor.leaf_types.get(*leaf).copied() != group_store_type(*dst) {
                    return Err(BytecodeVerifyError::InvalidSequence {
                        instruction: instruction_index,
                        sequence: *sequence,
                    });
                }
                initialize_instruction_outputs(
                    instruction,
                    &mut scalar_initialized,
                    &mut audio_initialized,
                    &mut wide_initialized,
                    &mut word_initialized,
                    &mut predicate_initialized,
                );
            }
            Instruction::EventLength { dst, .. } => {
                check_word_dst(bytecode, instruction_index, *dst)?;
                initialize_instruction_outputs(
                    instruction,
                    &mut scalar_initialized,
                    &mut audio_initialized,
                    &mut wide_initialized,
                    &mut word_initialized,
                    &mut predicate_initialized,
                );
            }
            Instruction::EventRead { dst, index, .. } => {
                check_group_dst(bytecode, instruction_index, *dst)?;
                check_word(bytecode, &word_initialized, instruction_index, *index)?;
                initialize_instruction_outputs(
                    instruction,
                    &mut scalar_initialized,
                    &mut audio_initialized,
                    &mut wide_initialized,
                    &mut word_initialized,
                    &mut predicate_initialized,
                );
            }
            Instruction::Emit { values, .. } => {
                for value in values {
                    check_feedback_operand(
                        bytecode,
                        FeedbackRegisters {
                            scalar: &scalar_initialized,
                            audio: &audio_initialized,
                            wide: &wide_initialized,
                            word: &word_initialized,
                            predicate: &predicate_initialized,
                        },
                        instruction_index,
                        *value,
                    )?;
                }
            }
            Instruction::EmitResult { dst, .. } => {
                check_word_dst(bytecode, instruction_index, *dst)?;
                initialize_instruction_outputs(
                    instruction,
                    &mut scalar_initialized,
                    &mut audio_initialized,
                    &mut wide_initialized,
                    &mut word_initialized,
                    &mut predicate_initialized,
                );
            }
            Instruction::Schedule { at, values, .. } => {
                check_word(bytecode, &word_initialized, instruction_index, *at)?;
                for value in values {
                    check_feedback_operand(
                        bytecode,
                        FeedbackRegisters {
                            scalar: &scalar_initialized,
                            audio: &audio_initialized,
                            wide: &wide_initialized,
                            word: &word_initialized,
                            predicate: &predicate_initialized,
                        },
                        instruction_index,
                        *value,
                    )?;
                }
            }
            Instruction::Cancel { dst, id, .. } => {
                check_predicate_dst(bytecode, instruction_index, *dst)?;
                check_word(bytecode, &word_initialized, instruction_index, *id)?;
                initialize_instruction_outputs(
                    instruction,
                    &mut scalar_initialized,
                    &mut audio_initialized,
                    &mut wide_initialized,
                    &mut word_initialized,
                    &mut predicate_initialized,
                );
            }
            Instruction::Reschedule { id, new_at, .. } => {
                check_word(bytecode, &word_initialized, instruction_index, *id)?;
                check_word(bytecode, &word_initialized, instruction_index, *new_at)?;
            }
            Instruction::Find { id, .. } => {
                check_word(bytecode, &word_initialized, instruction_index, *id)?;
            }
            Instruction::Clear { dst, .. } => {
                check_word_dst(bytecode, instruction_index, *dst)?;
                initialize_instruction_outputs(
                    instruction,
                    &mut scalar_initialized,
                    &mut audio_initialized,
                    &mut wide_initialized,
                    &mut word_initialized,
                    &mut predicate_initialized,
                );
            }
            Instruction::EventResultPayload { dst, .. } => {
                check_group_dst(bytecode, instruction_index, *dst)?;
                initialize_instruction_outputs(
                    instruction,
                    &mut scalar_initialized,
                    &mut audio_initialized,
                    &mut wide_initialized,
                    &mut word_initialized,
                    &mut predicate_initialized,
                );
            }
            Instruction::BoundedLoop {
                length,
                index,
                initial,
                accumulators,
                next,
                body,
                read_only,
                ..
            } => {
                check_word(bytecode, &word_initialized, instruction_index, *length)?;
                check_word_dst(bytecode, instruction_index, *index)?;
                if initial.len() != accumulators.len()
                    || accumulators.len() != next.len()
                    || next.len() != body.outputs.len()
                    || (*read_only && !body.instructions.iter().all(read_only_instruction))
                {
                    return Err(BytecodeVerifyError::InvalidControlFlow {
                        instruction: instruction_index,
                    });
                }
                let registers = FeedbackRegisters {
                    scalar: &scalar_initialized,
                    audio: &audio_initialized,
                    wide: &wide_initialized,
                    word: &word_initialized,
                    predicate: &predicate_initialized,
                };
                for initial in initial {
                    check_feedback_operand(bytecode, registers, instruction_index, *initial)?;
                }
                for accumulator in accumulators.iter().chain(next) {
                    check_group_dst(bytecode, instruction_index, *accumulator)?;
                }
                for (accumulator, output) in accumulators.iter().zip(&body.outputs) {
                    if !same_group_type(*accumulator, *output) {
                        return Err(BytecodeVerifyError::InvalidControlFlow {
                            instruction: instruction_index,
                        });
                    }
                }
                for (accumulator, next) in accumulators.iter().zip(next) {
                    if !same_group_type(*accumulator, *next) {
                        return Err(BytecodeVerifyError::InvalidControlFlow {
                            instruction: instruction_index,
                        });
                    }
                }
                for (initial, accumulator) in initial.iter().zip(accumulators) {
                    if feedback_store_type(*initial)
                        != group_store_type(*accumulator).expect("runtime accumulator")
                    {
                        return Err(BytecodeVerifyError::InvalidControlFlow {
                            instruction: instruction_index,
                        });
                    }
                }
                let mut nested_initialization = RegisterInitialization {
                    scalar: scalar_initialized.clone(),
                    audio: audio_initialized.clone(),
                    wide: wide_initialized.clone(),
                    word: word_initialized.clone(),
                    predicate: predicate_initialized.clone(),
                    scalar_values: scalar_values.clone(),
                };
                nested_initialization.word.insert(index.index());
                for accumulator in accumulators {
                    initialize_group(&mut nested_initialization, *accumulator);
                }
                verify_control_block(bytecode, body, &nested_initialization)?;
                for accumulator in accumulators.iter().chain(next) {
                    initialize_group_operand(
                        *accumulator,
                        &mut scalar_initialized,
                        &mut audio_initialized,
                        &mut wide_initialized,
                        &mut word_initialized,
                        &mut predicate_initialized,
                    );
                }
            }
            Instruction::RuntimeMatch { arms, results } => {
                if arms.is_empty() {
                    return Err(BytecodeVerifyError::InvalidControlFlow {
                        instruction: instruction_index,
                    });
                }
                let initialization = RegisterInitialization {
                    scalar: scalar_initialized.clone(),
                    audio: audio_initialized.clone(),
                    wide: wide_initialized.clone(),
                    word: word_initialized.clone(),
                    predicate: predicate_initialized.clone(),
                    scalar_values: scalar_values.clone(),
                };
                for arm in arms {
                    if let Some(condition) = arm.condition {
                        check_predicate(
                            bytecode,
                            &predicate_initialized,
                            instruction_index,
                            condition,
                        )?;
                    }
                    if arm.body.outputs.len() != results.len() {
                        return Err(BytecodeVerifyError::InvalidControlFlow {
                            instruction: instruction_index,
                        });
                    }
                    for (result, output) in results.iter().zip(&arm.body.outputs) {
                        check_group_dst(bytecode, instruction_index, *result)?;
                        if !same_group_type(*result, *output) {
                            return Err(BytecodeVerifyError::InvalidControlFlow {
                                instruction: instruction_index,
                            });
                        }
                    }
                    verify_control_block(bytecode, &arm.body, &initialization)?;
                }
                for result in results {
                    initialize_group_operand(
                        *result,
                        &mut scalar_initialized,
                        &mut audio_initialized,
                        &mut wide_initialized,
                        &mut word_initialized,
                        &mut predicate_initialized,
                    );
                }
            }
            Instruction::NegWide { dst, src } => {
                check_wide_dst(bytecode, instruction_index, *dst)?;
                check_wide(bytecode, &wide_initialized, instruction_index, *src)?;
                wide_initialized.insert(dst.index());
            }
            Instruction::BinaryWide { dst, lhs, rhs, .. } => {
                check_wide_dst(bytecode, instruction_index, *dst)?;
                check_wide(bytecode, &wide_initialized, instruction_index, *lhs)?;
                check_wide(bytecode, &wide_initialized, instruction_index, *rhs)?;
                wide_initialized.insert(dst.index());
            }
            Instruction::NegWord { dst, src } => {
                check_word_dst(bytecode, instruction_index, *dst)?;
                check_word(bytecode, &word_initialized, instruction_index, *src)?;
                word_initialized.insert(dst.index());
            }
            Instruction::BinaryWord { op, dst, lhs, rhs } => {
                if *op == BinaryOp::Divide {
                    return Err(BytecodeVerifyError::InvalidMathOperation {
                        instruction: instruction_index,
                    });
                }
                check_word_dst(bytecode, instruction_index, *dst)?;
                check_word(bytecode, &word_initialized, instruction_index, *lhs)?;
                check_word(bytecode, &word_initialized, instruction_index, *rhs)?;
                word_initialized.insert(dst.index());
            }
            Instruction::WordBinary { dst, lhs, rhs, .. } => {
                check_word_dst(bytecode, instruction_index, *dst)?;
                check_word(bytecode, &word_initialized, instruction_index, *lhs)?;
                check_word(bytecode, &word_initialized, instruction_index, *rhs)?;
                word_initialized.insert(dst.index());
            }
            Instruction::CompareWide { dst, lhs, rhs, .. } => {
                check_predicate_dst(bytecode, instruction_index, *dst)?;
                check_wide(bytecode, &wide_initialized, instruction_index, *lhs)?;
                check_wide(bytecode, &wide_initialized, instruction_index, *rhs)?;
                predicate_initialized.insert(dst.index());
            }
            Instruction::CompareAudio { dst, lhs, rhs, .. } => {
                check_predicate_dst(bytecode, instruction_index, *dst)?;
                for operand in [lhs, rhs] {
                    check_operand(
                        bytecode,
                        &scalar_initialized,
                        &audio_initialized,
                        instruction_index,
                        *operand,
                    )?;
                }
                predicate_initialized.insert(dst.index());
            }
            Instruction::CompareWord { dst, lhs, rhs, .. } => {
                check_predicate_dst(bytecode, instruction_index, *dst)?;
                check_word(bytecode, &word_initialized, instruction_index, *lhs)?;
                check_word(bytecode, &word_initialized, instruction_index, *rhs)?;
                predicate_initialized.insert(dst.index());
            }
            Instruction::FeedbackWideRead {
                dst,
                initial,
                state,
            } => {
                check_wide_dst(bytecode, instruction_index, *dst)?;
                if !initial.is_finite() {
                    return Err(BytecodeVerifyError::NonFiniteFeedbackInitial {
                        instruction: instruction_index,
                    });
                }
                check_state(bytecode, &mut state_used, instruction_index, *state)?;
                wide_feedback_reads.push(state.index());
                wide_initialized.insert(dst.index());
            }
            Instruction::FeedbackWideWrite { dst, value, state } => {
                check_wide_dst(bytecode, instruction_index, *dst)?;
                check_wide(bytecode, &wide_initialized, instruction_index, *value)?;
                if !wide_feedback_reads.contains(&state.index()) {
                    return Err(BytecodeVerifyError::InvalidFeedbackState {
                        instruction: instruction_index,
                        state: *state,
                    });
                }
                if feedback_writes.contains(&state.index()) {
                    return Err(BytecodeVerifyError::DuplicateFeedbackWrite {
                        instruction: instruction_index,
                        state: *state,
                    });
                }
                feedback_writes.push(state.index());
                wide_initialized.insert(dst.index());
            }
            Instruction::FeedbackWordRead { dst, state, .. } => {
                check_word_dst(bytecode, instruction_index, *dst)?;
                check_state(bytecode, &mut state_used, instruction_index, *state)?;
                word_feedback_reads.push(state.index());
                word_initialized.insert(dst.index());
            }
            Instruction::FeedbackWordWrite { dst, value, state } => {
                check_word_dst(bytecode, instruction_index, *dst)?;
                check_word(bytecode, &word_initialized, instruction_index, *value)?;
                if !word_feedback_reads.contains(&state.index()) {
                    return Err(BytecodeVerifyError::InvalidFeedbackState {
                        instruction: instruction_index,
                        state: *state,
                    });
                }
                if feedback_writes.contains(&state.index()) {
                    return Err(BytecodeVerifyError::DuplicateFeedbackWrite {
                        instruction: instruction_index,
                        state: *state,
                    });
                }
                feedback_writes.push(state.index());
                word_initialized.insert(dst.index());
            }
            Instruction::FeedbackGroupRead {
                group,
                field,
                dst,
                initial,
                state,
            } => {
                let protocol = groups.entry(*group).or_default();
                if protocol.commit_position.is_some()
                    || *field != protocol.reads.len()
                    || materialized_feedback_operand(*dst).is_none()
                {
                    return Err(BytecodeVerifyError::InvalidFeedbackGroup {
                        instruction: instruction_index,
                        group: *group,
                    });
                }
                check_group_dst(bytecode, instruction_index, *dst)?;
                let type_matches = matches!(
                    (dst, initial),
                    (GroupOperand::Audio(_), FeedbackInitial::Audio(_))
                        | (GroupOperand::Wide(_), FeedbackInitial::Wide(_))
                        | (GroupOperand::Word(_), FeedbackInitial::Word(_))
                );
                if !type_matches {
                    return Err(BytecodeVerifyError::InvalidFeedbackGroup {
                        instruction: instruction_index,
                        group: *group,
                    });
                }
                let finite = match initial {
                    FeedbackInitial::Audio(value) => value.is_finite(),
                    FeedbackInitial::Wide(value) => value.is_finite(),
                    FeedbackInitial::Word(_) | FeedbackInitial::Predicate(_) => true,
                };
                if !finite {
                    return Err(BytecodeVerifyError::NonFiniteFeedbackInitial {
                        instruction: instruction_index,
                    });
                }
                check_state(bytecode, &mut state_used, instruction_index, *state)?;
                if protocol.reads.insert(*field, *state).is_some() {
                    return Err(BytecodeVerifyError::InvalidFeedbackGroup {
                        instruction: instruction_index,
                        group: *group,
                    });
                }
                group_states.insert(state.index(), (*group, *field, *dst));
                initialize_instruction_outputs(
                    instruction,
                    &mut scalar_initialized,
                    &mut audio_initialized,
                    &mut wide_initialized,
                    &mut word_initialized,
                    &mut predicate_initialized,
                );
            }
            Instruction::FeedbackGroupWrite {
                group,
                field,
                dst,
                value,
                state,
            } => {
                let protocol = groups.entry(*group).or_default();
                if protocol.commit_position.is_some()
                    || *field != protocol.writes.len()
                    || materialized_feedback_operand(*dst).is_none()
                    || !matches!(
                        (materialized_feedback_operand(*dst), value),
                        (Some(FeedbackOperand::Audio(_)), FeedbackOperand::Audio(_))
                            | (Some(FeedbackOperand::Wide(_)), FeedbackOperand::Wide(_))
                            | (Some(FeedbackOperand::Word(_)), FeedbackOperand::Word(_))
                    )
                {
                    return Err(BytecodeVerifyError::InvalidFeedbackGroup {
                        instruction: instruction_index,
                        group: *group,
                    });
                }
                check_group_dst(bytecode, instruction_index, *dst)?;
                let registers = FeedbackRegisters {
                    scalar: &scalar_initialized,
                    audio: &audio_initialized,
                    wide: &wide_initialized,
                    word: &word_initialized,
                    predicate: &predicate_initialized,
                };
                check_feedback_operand(bytecode, registers, instruction_index, *value)?;
                let state_matches = group_states.get(&state.index()).is_some_and(
                    |(read_group, read_field, read_dst)| {
                        read_group == group
                            && read_field == field
                            && std::mem::discriminant(read_dst) == std::mem::discriminant(dst)
                    },
                );
                if !state_matches {
                    return Err(BytecodeVerifyError::InvalidFeedbackGroup {
                        instruction: instruction_index,
                        group: *group,
                    });
                }
                if protocol.writes.insert(*field, (*state, *dst)).is_some() {
                    return Err(BytecodeVerifyError::InvalidFeedbackGroup {
                        instruction: instruction_index,
                        group: *group,
                    });
                }
                initialize_instruction_outputs(
                    instruction,
                    &mut scalar_initialized,
                    &mut audio_initialized,
                    &mut wide_initialized,
                    &mut word_initialized,
                    &mut predicate_initialized,
                );
            }
            Instruction::FeedbackGroupCommit {
                group,
                fields,
                outputs,
            } => {
                let protocol = groups.entry(*group).or_default();
                if protocol.commit_position.is_some() || fields.is_empty() || outputs.is_empty() {
                    return Err(BytecodeVerifyError::InvalidFeedbackGroup {
                        instruction: instruction_index,
                        group: *group,
                    });
                }
                let registers = FeedbackRegisters {
                    scalar: &scalar_initialized,
                    audio: &audio_initialized,
                    wide: &wide_initialized,
                    word: &word_initialized,
                    predicate: &predicate_initialized,
                };
                for output in outputs {
                    check_feedback_operand(bytecode, registers, instruction_index, *output)?;
                }
                if protocol.reads.len() != fields.len() || protocol.writes.len() != fields.len() {
                    return Err(BytecodeVerifyError::InvalidFeedbackGroup {
                        instruction: instruction_index,
                        group: *group,
                    });
                }
                for (field_index, field) in fields.iter().enumerate() {
                    let state_matches = group_states.get(&field.state.index()).is_some_and(
                        |(read_group, read_field, _)| {
                            read_group == group && *read_field == field_index
                        },
                    );
                    if !state_matches {
                        return Err(BytecodeVerifyError::InvalidFeedbackGroup {
                            instruction: instruction_index,
                            group: *group,
                        });
                    }
                    check_feedback_operand(bytecode, registers, instruction_index, field.value)?;
                    let Some((write_state, write_dst)) = protocol.writes.get(&field_index) else {
                        return Err(BytecodeVerifyError::InvalidFeedbackGroup {
                            instruction: instruction_index,
                            group: *group,
                        });
                    };
                    if *write_state != field.state
                        || materialized_feedback_operand(*write_dst) != Some(field.value)
                    {
                        return Err(BytecodeVerifyError::InvalidFeedbackGroup {
                            instruction: instruction_index,
                            group: *group,
                        });
                    }
                }
                protocol.commits.push((instruction_index, fields.clone()));
                protocol.commit_position = Some(instruction_index);
            }
            Instruction::LazySelect {
                condition,
                dst,
                when_true,
                when_false,
            } => {
                check_predicate(
                    bytecode,
                    &predicate_initialized,
                    instruction_index,
                    *condition,
                )?;
                check_group_dst(bytecode, instruction_index, *dst)?;
                if !matches!(
                    *dst,
                    GroupOperand::Audio(_) | GroupOperand::Wide(_) | GroupOperand::Word(_)
                ) || std::mem::discriminant(dst) != std::mem::discriminant(&when_true.output)
                    || std::mem::discriminant(dst) != std::mem::discriminant(&when_false.output)
                {
                    return Err(BytecodeVerifyError::InvalidLazySelect {
                        instruction: instruction_index,
                    });
                }
                let initialization = RegisterInitialization {
                    scalar: scalar_initialized.clone(),
                    audio: audio_initialized.clone(),
                    wide: wide_initialized.clone(),
                    word: word_initialized.clone(),
                    predicate: predicate_initialized.clone(),
                    scalar_values: scalar_values.clone(),
                };
                verify_lazy_block(bytecode, when_true, &initialization)?;
                verify_lazy_block(bytecode, when_false, &initialization)?;
                initialize_instruction_outputs(
                    instruction,
                    &mut scalar_initialized,
                    &mut audio_initialized,
                    &mut wide_initialized,
                    &mut word_initialized,
                    &mut predicate_initialized,
                );
            }
            Instruction::SetOutput { src } => {
                if instruction_index + 1 != bytecode.instructions.len() {
                    return Err(BytecodeVerifyError::NonFinalSetOutput {
                        instruction: instruction_index,
                    });
                }
                let OutputLayout::Mono(output) = bytecode.output else {
                    return Err(BytecodeVerifyError::OutputLayoutMismatch);
                };
                check_audio(bytecode, &audio_initialized, instruction_index, *src)?;
                audio_initialized.insert(output.index());
            }
            Instruction::SetStereoOutput {
                src_left,
                src_right,
            } => {
                if instruction_index + 1 != bytecode.instructions.len() {
                    return Err(BytecodeVerifyError::NonFinalSetOutput {
                        instruction: instruction_index,
                    });
                }
                let OutputLayout::Stereo { left, right } = bytecode.output else {
                    return Err(BytecodeVerifyError::OutputLayoutMismatch);
                };
                check_audio(bytecode, &audio_initialized, instruction_index, *src_left)?;
                check_audio(bytecode, &audio_initialized, instruction_index, *src_right)?;
                audio_initialized.insert(left.index());
                audio_initialized.insert(right.index());
            }
        }
    }

    for (expected, (group, protocol)) in groups.iter().enumerate() {
        if group.index() != expected {
            return Err(BytecodeVerifyError::InvalidFeedbackGroup {
                instruction: protocol
                    .commits
                    .first()
                    .map(|(instruction, _)| *instruction)
                    .unwrap_or(0),
                group: *group,
            });
        }
        let Some(_) = protocol.commits.first() else {
            return Err(BytecodeVerifyError::MissingFeedbackGroupCommit { group: *group });
        };
        if protocol.commits.len() != 1 {
            return Err(BytecodeVerifyError::InvalidFeedbackGroup {
                instruction: protocol.commits[1].0,
                group: *group,
            });
        }
    }

    for &state in feedback_reads
        .iter()
        .chain(&wide_feedback_reads)
        .chain(&word_feedback_reads)
    {
        if !feedback_writes.contains(&state) {
            return Err(BytecodeVerifyError::MissingFeedbackWrite(StateId::new(
                state,
            )));
        }
    }

    let mut all_state_uses = BTreeSet::new();
    collect_state_uses(&bytecode.instructions, &mut all_state_uses);
    if require_all_states && all_state_uses.len() != bytecode.state_count {
        for index in 0..bytecode.state_count {
            if !all_state_uses.contains(&index) {
                return Err(BytecodeVerifyError::MissingState(StateId::new(index)));
            }
        }
    }

    Ok(())
}

fn span_is_valid(sources: &SourceMap, span: crate::SourceSpan) -> bool {
    let Some(source) = sources.get(span.source()) else {
        return false;
    };
    let text = source.text();

    span.start() <= span.end()
        && span.end() <= text.len()
        && text.is_char_boundary(span.start())
        && text.is_char_boundary(span.end())
}

fn origin_is_valid(sources: &SourceMap, origin: &NodeOrigin) -> bool {
    span_is_valid(sources, origin.primary)
        && origin
            .inlined_from
            .iter()
            .all(|call| span_is_valid(sources, call.call_span))
}

fn verify_lazy_origins(block: &LazyBlock, sources: &SourceMap) -> Result<(), BytecodeVerifyError> {
    if block.origins.len() != block.instructions.len() {
        return Err(BytecodeVerifyError::DebugOriginCount {
            instructions: block.instructions.len(),
            origins: block.origins.len(),
        });
    }
    for (index, origin) in block.origins.iter().enumerate() {
        if !origin_is_valid(sources, origin) {
            return Err(BytecodeVerifyError::InvalidOrigin { instruction: index });
        }
        if let Instruction::LazySelect {
            when_true,
            when_false,
            ..
        } = &block.instructions[index]
        {
            verify_lazy_origins(when_true, sources)?;
            verify_lazy_origins(when_false, sources)?;
        }
    }
    Ok(())
}

pub fn verify_origins(bytecode: &Bytecode, sources: &SourceMap) -> Result<(), BytecodeVerifyError> {
    let Some(origins) = &bytecode.debug_origins else {
        return Ok(());
    };

    if origins.len() != bytecode.instructions.len() {
        return Err(BytecodeVerifyError::DebugOriginCount {
            instructions: bytecode.instructions.len(),
            origins: origins.len(),
        });
    }

    for (instruction, origin) in origins.iter().enumerate() {
        if !origin_is_valid(sources, origin) {
            return Err(BytecodeVerifyError::InvalidOrigin { instruction });
        }
        if let Instruction::LazySelect {
            when_true,
            when_false,
            ..
        } = &bytecode.instructions[instruction]
        {
            verify_lazy_origins(when_true, sources)?;
            verify_lazy_origins(when_false, sources)?;
        }
    }

    Ok(())
}
