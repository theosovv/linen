use crate::{
    bytecode::{BytecodeVerifyError, GroupOperand, Instruction},
    ir::NodeOrigin,
};

use super::{Bytecode, verify::lazy_instruction_is_pure};

pub(crate) fn instruction_output(instruction: &Instruction) -> Option<GroupOperand> {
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
        | Instruction::SelectWord { dst, .. } => Some(GroupOperand::Word(*dst)),
        Instruction::ConstPredicate { dst, .. }
        | Instruction::CompareWide { dst, .. }
        | Instruction::CompareAudio { dst, .. }
        | Instruction::CompareWord { dst, .. } => Some(GroupOperand::Predicate(*dst)),
        Instruction::LazySelect { dst, .. } => Some(*dst),
        _ => None,
    }
}

fn flush_group(
    group: &mut Vec<(Instruction, NodeOrigin)>,
    instructions: &mut Vec<Instruction>,
    origins: &mut Vec<NodeOrigin>,
) {
    if group.is_empty() {
        return;
    }
    if group.len() == 1 {
        let (instruction, origin) = group.pop().expect("one instruction belongs to group");
        instructions.push(instruction);
        origins.push(origin);
        return;
    }

    let output = instruction_output(&group.last().expect("nonempty group").0)
        .expect("fused group must have typed output");
    let origin = group[0].1.clone();
    let block = std::mem::take(group);
    instructions.push(Instruction::FusedBlock {
        instructions: block
            .iter()
            .map(|(instruction, _)| instruction.clone())
            .collect(),
        origins: block.iter().map(|(_, origin)| origin.clone()).collect(),
        output,
    });
    origins.push(origin);
}

pub(super) fn fuse_pure_blocks(bytecode: &mut Bytecode) -> Result<(), BytecodeVerifyError> {
    if bytecode.debug_origins.is_none() {
        return Ok(());
    }
    let mut instructions = Vec::with_capacity(bytecode.instructions.len());
    let mut origins = Vec::with_capacity(bytecode.instructions.len());
    let mut group = Vec::new();
    let original_origins = bytecode.debug_origins.clone().unwrap_or_default();

    for (index, instruction) in bytecode.instructions.iter().enumerate() {
        let origin = original_origins[index].clone();
        if lazy_instruction_is_pure(instruction) && instruction_output(instruction).is_some() {
            group.push((instruction.clone(), origin));
        } else {
            flush_group(&mut group, &mut instructions, &mut origins);
            instructions.push(instruction.clone());
            origins.push(origin);
        }
    }
    flush_group(&mut group, &mut instructions, &mut origins);

    bytecode.instructions = instructions;
    if bytecode.debug_origins.is_some() {
        bytecode.debug_origins = Some(origins);
    }
    super::verify(bytecode)
}
