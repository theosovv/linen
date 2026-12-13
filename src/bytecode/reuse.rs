use std::collections::BTreeSet;

use super::{
    AudioRegister, Bytecode, BytecodeVerifyError, FeedbackOperand, GroupOperand, Instruction,
    Operand, OutputLayout,
};

#[derive(Clone, Copy)]
struct Lifetime {
    definition: usize,
    last_read: usize,
}

fn read_register(lifetimes: &mut [Option<Lifetime>], register: AudioRegister, instruction: usize) {
    let lifetime = lifetimes[register.index()]
        .as_mut()
        .expect("verified register read must follow its definition");
    lifetime.last_read = instruction;
}

fn read_operand(lifetimes: &mut [Option<Lifetime>], operand: Operand, instruction: usize) {
    if let Operand::Audio(register) = operand {
        read_register(lifetimes, register, instruction);
    }
}

fn read_feedback_operand(
    lifetimes: &mut [Option<Lifetime>],
    operand: FeedbackOperand,
    instruction: usize,
) {
    if let FeedbackOperand::Audio(operand) = operand {
        read_operand(lifetimes, operand, instruction);
    }
}

fn define_group_dst(lifetimes: &mut [Option<Lifetime>], dst: GroupOperand, instruction: usize) {
    if let GroupOperand::Audio(register) = dst {
        define_register(lifetimes, register, instruction);
    }
}

fn define_register(
    lifetimes: &mut [Option<Lifetime>],
    register: AudioRegister,
    instruction: usize,
) {
    let previous = lifetimes[register.index()].replace(Lifetime {
        definition: instruction,
        last_read: instruction,
    });
    debug_assert!(
        previous.is_none(),
        "fresh codegen defines each register once"
    );
}

fn collect_lifetimes(bytecode: &Bytecode) -> Vec<Option<Lifetime>> {
    let mut lifetimes = vec![None; bytecode.audio_register_count];
    for (index, instruction) in bytecode.instructions.iter().enumerate() {
        match instruction {
            Instruction::ConstScalar { .. }
            | Instruction::NegScalar { .. }
            | Instruction::BinaryScalar { .. } => {}
            Instruction::Lift { dst, .. } | Instruction::Noise { dst, .. } => {
                define_register(&mut lifetimes, *dst, index);
            }
            Instruction::NegAudio { dst, src } => {
                read_register(&mut lifetimes, *src, index);
                define_register(&mut lifetimes, *dst, index);
            }
            Instruction::BinaryAudio { dst, lhs, rhs, .. } => {
                read_operand(&mut lifetimes, *lhs, index);
                read_operand(&mut lifetimes, *rhs, index);
                define_register(&mut lifetimes, *dst, index);
            }
            Instruction::Sine { dst, freq, .. }
            | Instruction::Phasor { dst, freq, .. }
            | Instruction::Saw { dst, freq, .. }
            | Instruction::Square { dst, freq, .. }
            | Instruction::SawPolyblep { dst, freq, .. }
            | Instruction::SquarePolyblep { dst, freq, .. }
            | Instruction::Triangle { dst, freq, .. } => {
                read_operand(&mut lifetimes, *freq, index);
                define_register(&mut lifetimes, *dst, index);
            }
            Instruction::MakeStereo {
                dst_left,
                dst_right,
                src_left,
                src_right,
            } => {
                read_register(&mut lifetimes, *src_left, index);
                read_register(&mut lifetimes, *src_right, index);
                define_register(&mut lifetimes, *dst_left, index);
                define_register(&mut lifetimes, *dst_right, index);
            }
            Instruction::Pan {
                dst_left,
                dst_right,
                input,
                position,
            } => {
                read_operand(&mut lifetimes, *input, index);
                read_operand(&mut lifetimes, *position, index);
                define_register(&mut lifetimes, *dst_left, index);
                define_register(&mut lifetimes, *dst_right, index);
            }
            Instruction::OnePoleLowpass {
                dst, input, cutoff, ..
            } => {
                read_operand(&mut lifetimes, *input, index);
                read_operand(&mut lifetimes, *cutoff, index);
                define_register(&mut lifetimes, *dst, index);
            }
            Instruction::BiquadLowpass {
                dst,
                input,
                cutoff,
                q,
                ..
            } => {
                read_operand(&mut lifetimes, *input, index);
                read_operand(&mut lifetimes, *cutoff, index);
                read_operand(&mut lifetimes, *q, index);
                define_register(&mut lifetimes, *dst, index);
            }
            Instruction::Delay { dst, input, .. } => {
                read_operand(&mut lifetimes, *input, index);
                define_register(&mut lifetimes, *dst, index);
            }
            Instruction::FeedbackRead { dst, .. } => {
                define_register(&mut lifetimes, *dst, index);
            }
            Instruction::FeedbackWrite { dst, value, .. } => {
                read_operand(&mut lifetimes, *value, index);
                define_register(&mut lifetimes, *dst, index);
            }
            Instruction::NarrowToAudio { dst, .. } | Instruction::NarrowWordToAudio { dst, .. } => {
                define_register(&mut lifetimes, *dst, index);
            }
            Instruction::EnsureFiniteAudio { dst, src }
            | Instruction::UnaryAudioMath { dst, src, .. } => {
                read_operand(&mut lifetimes, *src, index);
                define_register(&mut lifetimes, *dst, index);
            }
            Instruction::BinaryAudioMath { dst, lhs, rhs, .. } => {
                read_operand(&mut lifetimes, *lhs, index);
                read_operand(&mut lifetimes, *rhs, index);
                define_register(&mut lifetimes, *dst, index);
            }
            Instruction::SelectAudio {
                dst,
                when_true,
                when_false,
                ..
            } => {
                read_operand(&mut lifetimes, *when_true, index);
                read_operand(&mut lifetimes, *when_false, index);
                define_register(&mut lifetimes, *dst, index);
            }
            Instruction::WideFromAudio { src, .. } | Instruction::PhaseStep { freq: src, .. } => {
                read_operand(&mut lifetimes, *src, index);
            }
            Instruction::Phase { freq, .. } => {
                read_operand(&mut lifetimes, *freq, index);
            }
            Instruction::CompareAudio { lhs, rhs, .. } => {
                read_operand(&mut lifetimes, *lhs, index);
                read_operand(&mut lifetimes, *rhs, index);
            }
            Instruction::ConstWide { .. }
            | Instruction::ConstWord { .. }
            | Instruction::ConstPredicate { .. }
            | Instruction::LiftWide { .. }
            | Instruction::WordFromScalar { .. }
            | Instruction::SampleRate { .. }
            | Instruction::EnsureFiniteWide { .. }
            | Instruction::UnaryWideMath { .. }
            | Instruction::BinaryWideMath { .. }
            | Instruction::SelectWide { .. }
            | Instruction::SelectWord { .. }
            | Instruction::NegWide { .. }
            | Instruction::BinaryWide { .. }
            | Instruction::NegWord { .. }
            | Instruction::BinaryWord { .. }
            | Instruction::WordBinary { .. }
            | Instruction::CompareWide { .. }
            | Instruction::CompareWord { .. }
            | Instruction::FeedbackWideRead { .. }
            | Instruction::FeedbackWideWrite { .. }
            | Instruction::FeedbackWordRead { .. }
            | Instruction::FeedbackWordWrite { .. } => {}
            Instruction::FeedbackGroupRead { dst, .. } => {
                define_group_dst(&mut lifetimes, *dst, index);
            }
            Instruction::FeedbackGroupWrite { dst, value, .. } => {
                read_feedback_operand(&mut lifetimes, *value, index);
                define_group_dst(&mut lifetimes, *dst, index);
            }
            Instruction::FeedbackGroupCommit {
                fields, outputs, ..
            } => {
                for output in outputs {
                    read_feedback_operand(&mut lifetimes, *output, index);
                }
                for field in fields {
                    read_feedback_operand(&mut lifetimes, field.value, index);
                }
            }
            Instruction::LazySelect { .. } => {}
            Instruction::SetOutput { src } => {
                read_register(&mut lifetimes, *src, index);
            }
            Instruction::SetStereoOutput {
                src_left,
                src_right,
            } => {
                read_register(&mut lifetimes, *src_left, index);
                read_register(&mut lifetimes, *src_right, index);
            }
        }
    }
    lifetimes
}

fn remap_instruction(
    instruction: &Instruction,
    registers: &[Option<AudioRegister>],
) -> Instruction {
    let register = |register: AudioRegister| {
        registers[register.index()].expect("every verified register must be allocated")
    };
    let operand = |operand| match operand {
        Operand::Scalar(scalar) => Operand::Scalar(scalar),
        Operand::Audio(audio) => Operand::Audio(register(audio)),
    };
    let feedback_operand = |value| match value {
        FeedbackOperand::Audio(value) => FeedbackOperand::Audio(operand(value)),
        FeedbackOperand::Wide(register) => FeedbackOperand::Wide(register),
        FeedbackOperand::Word(register) => FeedbackOperand::Word(register),
        FeedbackOperand::Predicate(register) => FeedbackOperand::Predicate(register),
    };
    let group_dst = |dst| match dst {
        GroupOperand::Audio(audio) => GroupOperand::Audio(register(audio)),
        GroupOperand::Scalar(scalar) => GroupOperand::Scalar(scalar),
        GroupOperand::Wide(wide) => GroupOperand::Wide(wide),
        GroupOperand::Word(word) => GroupOperand::Word(word),
        GroupOperand::Predicate(predicate) => GroupOperand::Predicate(predicate),
    };

    match instruction {
        Instruction::ConstScalar { dst, value } => Instruction::ConstScalar {
            dst: *dst,
            value: *value,
        },
        Instruction::Lift { dst, src } => Instruction::Lift {
            dst: register(*dst),
            src: *src,
        },
        Instruction::NegScalar { dst, src } => Instruction::NegScalar {
            dst: *dst,
            src: *src,
        },
        Instruction::NegAudio { dst, src } => Instruction::NegAudio {
            dst: register(*dst),
            src: register(*src),
        },
        Instruction::BinaryScalar { op, dst, lhs, rhs } => Instruction::BinaryScalar {
            op: *op,
            dst: *dst,
            lhs: *lhs,
            rhs: *rhs,
        },
        Instruction::BinaryAudio { op, dst, lhs, rhs } => Instruction::BinaryAudio {
            op: *op,
            dst: register(*dst),
            lhs: operand(*lhs),
            rhs: operand(*rhs),
        },
        Instruction::Sine { dst, freq, state } => Instruction::Sine {
            dst: register(*dst),
            freq: operand(*freq),
            state: *state,
        },
        Instruction::Phasor { dst, freq, state } => Instruction::Phasor {
            dst: register(*dst),
            freq: operand(*freq),
            state: *state,
        },
        Instruction::Saw { dst, freq, state } => Instruction::Saw {
            dst: register(*dst),
            freq: operand(*freq),
            state: *state,
        },
        Instruction::Square { dst, freq, state } => Instruction::Square {
            dst: register(*dst),
            freq: operand(*freq),
            state: *state,
        },
        Instruction::SawPolyblep { dst, freq, state } => Instruction::SawPolyblep {
            dst: register(*dst),
            freq: operand(*freq),
            state: *state,
        },
        Instruction::SquarePolyblep { dst, freq, state } => Instruction::SquarePolyblep {
            dst: register(*dst),
            freq: operand(*freq),
            state: *state,
        },
        Instruction::Triangle { dst, freq, state } => Instruction::Triangle {
            dst: register(*dst),
            freq: operand(*freq),
            state: *state,
        },
        Instruction::MakeStereo {
            dst_left,
            dst_right,
            src_left,
            src_right,
        } => Instruction::MakeStereo {
            dst_left: register(*dst_left),
            dst_right: register(*dst_right),
            src_left: register(*src_left),
            src_right: register(*src_right),
        },
        Instruction::Pan {
            dst_left,
            dst_right,
            input,
            position,
        } => Instruction::Pan {
            dst_left: register(*dst_left),
            dst_right: register(*dst_right),
            input: operand(*input),
            position: operand(*position),
        },
        Instruction::Noise { dst, stream, state } => Instruction::Noise {
            dst: register(*dst),
            stream: *stream,
            state: *state,
        },
        Instruction::OnePoleLowpass {
            dst,
            input,
            cutoff,
            state,
        } => Instruction::OnePoleLowpass {
            dst: register(*dst),
            input: operand(*input),
            cutoff: operand(*cutoff),
            state: *state,
        },
        Instruction::BiquadLowpass {
            dst,
            input,
            cutoff,
            q,
            state,
        } => Instruction::BiquadLowpass {
            dst: register(*dst),
            input: operand(*input),
            cutoff: operand(*cutoff),
            q: operand(*q),
            state: *state,
        },
        Instruction::Delay {
            dst,
            input,
            frames,
            state,
        } => Instruction::Delay {
            dst: register(*dst),
            input: operand(*input),
            frames: *frames,
            state: *state,
        },
        Instruction::FeedbackRead {
            dst,
            initial,
            state,
        } => Instruction::FeedbackRead {
            dst: register(*dst),
            initial: *initial,
            state: *state,
        },
        Instruction::FeedbackWrite { dst, value, state } => Instruction::FeedbackWrite {
            dst: register(*dst),
            value: operand(*value),
            state: *state,
        },
        Instruction::NarrowToAudio { dst, src } => Instruction::NarrowToAudio {
            dst: register(*dst),
            src: *src,
        },
        Instruction::NarrowWordToAudio { dst, src } => Instruction::NarrowWordToAudio {
            dst: register(*dst),
            src: *src,
        },
        Instruction::EnsureFiniteAudio { dst, src } => Instruction::EnsureFiniteAudio {
            dst: register(*dst),
            src: operand(*src),
        },
        Instruction::UnaryAudioMath { op, dst, src } => Instruction::UnaryAudioMath {
            op: *op,
            dst: register(*dst),
            src: operand(*src),
        },
        Instruction::BinaryAudioMath { op, dst, lhs, rhs } => Instruction::BinaryAudioMath {
            op: *op,
            dst: register(*dst),
            lhs: operand(*lhs),
            rhs: operand(*rhs),
        },
        Instruction::SelectAudio {
            condition,
            dst,
            when_true,
            when_false,
        } => Instruction::SelectAudio {
            condition: *condition,
            dst: register(*dst),
            when_true: operand(*when_true),
            when_false: operand(*when_false),
        },
        Instruction::WideFromAudio { dst, src } => Instruction::WideFromAudio {
            dst: *dst,
            src: operand(*src),
        },
        Instruction::Phase { dst, freq, state } => Instruction::Phase {
            dst: *dst,
            freq: operand(*freq),
            state: *state,
        },
        Instruction::PhaseStep { dst, freq } => Instruction::PhaseStep {
            dst: *dst,
            freq: operand(*freq),
        },
        Instruction::CompareAudio { op, dst, lhs, rhs } => Instruction::CompareAudio {
            op: *op,
            dst: *dst,
            lhs: operand(*lhs),
            rhs: operand(*rhs),
        },
        Instruction::FeedbackGroupRead {
            group,
            field,
            dst,
            initial,
            state,
        } => Instruction::FeedbackGroupRead {
            group: *group,
            field: *field,
            dst: group_dst(*dst),
            initial: *initial,
            state: *state,
        },
        Instruction::FeedbackGroupWrite {
            group,
            field,
            dst,
            value,
            state,
        } => Instruction::FeedbackGroupWrite {
            group: *group,
            field: *field,
            dst: group_dst(*dst),
            value: feedback_operand(*value),
            state: *state,
        },
        Instruction::FeedbackGroupCommit {
            group,
            fields,
            outputs,
        } => Instruction::FeedbackGroupCommit {
            group: *group,
            fields: fields
                .iter()
                .map(|field| super::FeedbackGroupField {
                    state: field.state,
                    value: feedback_operand(field.value),
                })
                .collect(),
            outputs: outputs
                .iter()
                .map(|output| feedback_operand(*output))
                .collect(),
        },
        Instruction::SetOutput { src } => Instruction::SetOutput {
            src: register(*src),
        },
        Instruction::SetStereoOutput {
            src_left,
            src_right,
        } => Instruction::SetStereoOutput {
            src_left: register(*src_left),
            src_right: register(*src_right),
        },
        _ => instruction.clone(),
    }
}

pub(super) fn reuse_audio_registers(bytecode: &mut Bytecode) -> Result<(), BytecodeVerifyError> {
    if bytecode
        .instructions
        .iter()
        .any(|instruction| matches!(instruction, Instruction::LazySelect { .. }))
    {
        return super::verify(bytecode);
    }
    super::verify(bytecode)?;
    let lifetimes = collect_lifetimes(bytecode);
    let mut allocated = vec![None; bytecode.audio_register_count];
    let mut active = Vec::new();
    let mut free = BTreeSet::new();
    let mut ordinary_count = 0;

    for (index, lifetime) in lifetimes.iter().enumerate() {
        let register = AudioRegister::new(index);
        if bytecode.output.contains(register) {
            continue;
        }
        let lifetime = lifetime.expect("every ordinary codegen register has a definition");
        let mut remaining = Vec::new();
        for (last_read, physical) in active {
            if last_read < lifetime.definition {
                free.insert(physical);
            } else {
                remaining.push((last_read, physical));
            }
        }
        active = remaining;

        let physical = if let Some(physical) = free.pop_first() {
            physical
        } else {
            let physical = ordinary_count;
            ordinary_count += 1;
            physical
        };
        allocated[index] = Some(AudioRegister::new(physical));
        active.push((lifetime.last_read, physical));
    }

    let output = match bytecode.output {
        OutputLayout::Mono(register) => {
            let physical = AudioRegister::new(ordinary_count);
            allocated[register.index()] = Some(physical);
            OutputLayout::Mono(physical)
        }
        OutputLayout::Stereo { left, right } => {
            let physical_left = AudioRegister::new(ordinary_count);
            let physical_right = AudioRegister::new(ordinary_count + 1);
            allocated[left.index()] = Some(physical_left);
            allocated[right.index()] = Some(physical_right);
            OutputLayout::Stereo {
                left: physical_left,
                right: physical_right,
            }
        }
    };

    for instruction in &mut bytecode.instructions {
        *instruction = remap_instruction(instruction, &allocated);
    }
    bytecode.audio_register_count = ordinary_count + output.channels();
    bytecode.output = output;
    super::verify(bytecode)?;
    Ok(())
}
