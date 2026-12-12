use crate::{
    bytecode::{
        AudioRegister, BinaryOp, BytecodeVerifyError, Instruction, Operand, OutputLayout,
        ScalarRegister, StateId,
    },
    ir::{Graph, NodeId, NodeOp, NodeOrigin, Rate, ValueType, const_float_value, infer_rates},
};

use super::Bytecode;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CodegenOptions {
    pub scalar_forwarding: bool,
    pub buffer_reuse: bool,
}

impl CodegenOptions {
    pub const fn none() -> Self {
        Self {
            scalar_forwarding: false,
            buffer_reuse: false,
        }
    }

    pub const fn baseline() -> Self {
        Self {
            scalar_forwarding: true,
            buffer_reuse: true,
        }
    }
}

impl Default for CodegenOptions {
    fn default() -> Self {
        Self::baseline()
    }
}

#[derive(Clone, Copy)]
enum ValueRegisters {
    Scalar(ScalarRegister),
    Lift {
        scalar: ScalarRegister,
        audio: Option<AudioRegister>,
    },
    Audio(AudioRegister),
    Stereo {
        left: AudioRegister,
        right: AudioRegister,
    },
}

struct Codegen {
    instructions: Vec<Instruction>,
    registers: Vec<ValueRegisters>,
    debug_origins: Vec<NodeOrigin>,
    scalar_register_count: usize,
    audio_register_count: usize,
    state_count: usize,
    feedback_states: Vec<Option<StateId>>,
}

fn alloc_scalar(codegen: &mut Codegen) -> ScalarRegister {
    let register = ScalarRegister::new(codegen.scalar_register_count);
    codegen.scalar_register_count += 1;
    register
}

fn alloc_audio(codegen: &mut Codegen) -> AudioRegister {
    let register = AudioRegister::new(codegen.audio_register_count);
    codegen.audio_register_count += 1;
    register
}

fn alloc_state(codegen: &mut Codegen) -> StateId {
    let state = StateId::new(codegen.state_count);
    codegen.state_count += 1;
    state
}

fn scalar_input(registers: ValueRegisters) -> ScalarRegister {
    match registers {
        ValueRegisters::Scalar(register) => register,
        _ => panic!("verified scalar input must have a scalar register"),
    }
}

fn audio_input(registers: ValueRegisters) -> AudioRegister {
    match registers {
        ValueRegisters::Audio(register) => register,
        ValueRegisters::Lift {
            audio: Some(register),
            ..
        } => register,
        _ => panic!("verified audio input must have a materialized audio register"),
    }
}

fn audio_operand(registers: ValueRegisters) -> Operand {
    match registers {
        ValueRegisters::Lift { scalar, .. } => Operand::Scalar(scalar),
        ValueRegisters::Audio(register) => Operand::Audio(register),
        _ => panic!("verified audio operand must have scalar or audio representation"),
    }
}

fn lift_audio_requirements(graph: &Graph) -> Vec<bool> {
    let mut required = vec![false; graph.nodes.len()];
    let mut require = |id: NodeId| {
        if matches!(graph.nodes[id.index()].op, NodeOp::LiftFloatToSig(_)) {
            required[id.index()] = true;
        }
    };

    for node in &graph.nodes {
        match &node.op {
            NodeOp::Neg(input) if node.result_type == ValueType::Sig => require(*input),
            NodeOp::Stereo(left, right) => {
                require(*left);
                require(*right);
            }
            _ => {}
        }
    }
    if graph.nodes[graph.output.index()].result_type == ValueType::Sig {
        require(graph.output);
    }
    required
}

fn generate(graph: &Graph, output_origin: NodeOrigin, options: CodegenOptions) -> Bytecode {
    let mut codegen = Codegen {
        instructions: Vec::new(),
        registers: Vec::new(),
        debug_origins: Vec::new(),
        scalar_register_count: 0,
        audio_register_count: 0,
        state_count: 0,
        feedback_states: vec![None; graph.nodes.len()],
    };

    let rates = infer_rates(graph);
    let lift_audio = lift_audio_requirements(graph);

    for node in &graph.nodes {
        if options.scalar_forwarding
            && rates[node.id.index()] == Rate::Constant
            && matches!(node.op, NodeOp::LiftFloatToSig(_))
            && !lift_audio[node.id.index()]
        {
            let NodeOp::LiftFloatToSig(input) = &node.op else {
                continue;
            };
            let scalar = scalar_input(codegen.registers[input.index()]);
            codegen.registers.push(ValueRegisters::Lift {
                scalar,
                audio: None,
            });
            continue;
        }

        let (result, instruction) = match &node.op {
            NodeOp::ConstFloat(value) => {
                let dst = alloc_scalar(&mut codegen);
                (
                    ValueRegisters::Scalar(dst),
                    Instruction::ConstScalar { dst, value: *value },
                )
            }
            NodeOp::LiftFloatToSig(input) => {
                let src = scalar_input(codegen.registers[input.index()]);
                let dst = alloc_audio(&mut codegen);
                let result = if options.scalar_forwarding {
                    ValueRegisters::Lift {
                        scalar: src,
                        audio: Some(dst),
                    }
                } else {
                    ValueRegisters::Audio(dst)
                };
                (result, Instruction::Lift { dst, src })
            }
            NodeOp::Neg(input) => {
                let (instruction, result) = match node.result_type {
                    ValueType::Float => {
                        let src = scalar_input(codegen.registers[input.index()]);
                        let dst = alloc_scalar(&mut codegen);
                        (
                            Instruction::NegScalar { dst, src },
                            ValueRegisters::Scalar(dst),
                        )
                    }
                    ValueType::Sig => {
                        let src = audio_input(codegen.registers[input.index()]);
                        let dst = alloc_audio(&mut codegen);
                        (
                            Instruction::NegAudio { dst, src },
                            ValueRegisters::Audio(dst),
                        )
                    }
                    ValueType::Stereo => panic!("verified unary nodes cannot produce Stereo"),
                };
                (result, instruction)
            }
            NodeOp::Add(left, right)
            | NodeOp::Sub(left, right)
            | NodeOp::Mul(left, right)
            | NodeOp::Div(left, right) => {
                let op = match &node.op {
                    NodeOp::Add(_, _) => BinaryOp::Add,
                    NodeOp::Sub(_, _) => BinaryOp::Subtract,
                    NodeOp::Mul(_, _) => BinaryOp::Multiply,
                    NodeOp::Div(_, _) => BinaryOp::Divide,
                    _ => panic!("invalid operator"),
                };
                let (instruction, result) = match node.result_type {
                    ValueType::Float => {
                        let lhs = scalar_input(codegen.registers[left.index()]);
                        let rhs = scalar_input(codegen.registers[right.index()]);
                        let dst = alloc_scalar(&mut codegen);
                        (
                            Instruction::BinaryScalar { op, dst, lhs, rhs },
                            ValueRegisters::Scalar(dst),
                        )
                    }
                    ValueType::Sig => {
                        let lhs = codegen.registers[left.index()];
                        let rhs = codegen.registers[right.index()];
                        let lhs = audio_operand(lhs);
                        let rhs = audio_operand(rhs);
                        let dst = alloc_audio(&mut codegen);
                        (
                            Instruction::BinaryAudio { op, dst, lhs, rhs },
                            ValueRegisters::Audio(dst),
                        )
                    }
                    ValueType::Stereo => panic!("verified binary nodes cannot produce Stereo"),
                };
                (result, instruction)
            }
            NodeOp::Sine(_)
            | NodeOp::Phasor(_)
            | NodeOp::Saw(_)
            | NodeOp::Square(_)
            | NodeOp::SawPolyblep(_)
            | NodeOp::SquarePolyblep(_)
            | NodeOp::Triangle(_) => {
                let frequency = match &node.op {
                    NodeOp::Sine(frequency)
                    | NodeOp::Phasor(frequency)
                    | NodeOp::Saw(frequency)
                    | NodeOp::Square(frequency)
                    | NodeOp::SawPolyblep(frequency)
                    | NodeOp::SquarePolyblep(frequency)
                    | NodeOp::Triangle(frequency) => *frequency,
                    _ => panic!("matched phase operation"),
                };
                let freq = audio_operand(codegen.registers[frequency.index()]);
                let dst = alloc_audio(&mut codegen);
                let state = alloc_state(&mut codegen);
                let instruction = match &node.op {
                    NodeOp::Sine(_) => Instruction::Sine { dst, freq, state },
                    NodeOp::Phasor(_) => Instruction::Phasor { dst, freq, state },
                    NodeOp::Saw(_) => Instruction::Saw { dst, freq, state },
                    NodeOp::Square(_) => Instruction::Square { dst, freq, state },
                    NodeOp::SawPolyblep(_) => Instruction::SawPolyblep { dst, freq, state },
                    NodeOp::SquarePolyblep(_) => Instruction::SquarePolyblep { dst, freq, state },
                    NodeOp::Triangle(_) => Instruction::Triangle { dst, freq, state },
                    _ => panic!("matched phase operation"),
                };
                (ValueRegisters::Audio(dst), instruction)
            }
            NodeOp::Stereo(left, right) => {
                let src_left = audio_input(codegen.registers[left.index()]);
                let src_right = audio_input(codegen.registers[right.index()]);
                let dst_left = alloc_audio(&mut codegen);
                let dst_right = alloc_audio(&mut codegen);
                (
                    ValueRegisters::Stereo {
                        left: dst_left,
                        right: dst_right,
                    },
                    Instruction::MakeStereo {
                        dst_left,
                        dst_right,
                        src_left,
                        src_right,
                    },
                )
            }
            NodeOp::Pan(input, position) => {
                let input = audio_operand(codegen.registers[input.index()]);
                let position = audio_operand(codegen.registers[position.index()]);
                let dst_left = alloc_audio(&mut codegen);
                let dst_right = alloc_audio(&mut codegen);
                (
                    ValueRegisters::Stereo {
                        left: dst_left,
                        right: dst_right,
                    },
                    Instruction::Pan {
                        dst_left,
                        dst_right,
                        input,
                        position,
                    },
                )
            }
            NodeOp::Noise { stream, .. } => {
                let dst = alloc_audio(&mut codegen);
                let state = alloc_state(&mut codegen);
                (
                    ValueRegisters::Audio(dst),
                    Instruction::Noise {
                        dst,
                        stream: *stream,
                        state,
                    },
                )
            }
            NodeOp::OnePoleLowpass { input, cutoff } => {
                let input = audio_operand(codegen.registers[input.index()]);
                let cutoff = audio_operand(codegen.registers[cutoff.index()]);
                let dst = alloc_audio(&mut codegen);
                let state = alloc_state(&mut codegen);
                (
                    ValueRegisters::Audio(dst),
                    Instruction::OnePoleLowpass {
                        dst,
                        input,
                        cutoff,
                        state,
                    },
                )
            }
            NodeOp::BiquadLowpass { input, cutoff, q } => {
                let input = audio_operand(codegen.registers[input.index()]);
                let cutoff = audio_operand(codegen.registers[cutoff.index()]);
                let q = audio_operand(codegen.registers[q.index()]);
                let dst = alloc_audio(&mut codegen);
                let state = alloc_state(&mut codegen);
                (
                    ValueRegisters::Audio(dst),
                    Instruction::BiquadLowpass {
                        dst,
                        input,
                        cutoff,
                        q,
                        state,
                    },
                )
            }
            NodeOp::Delay { input, frames, .. } => {
                let input = audio_operand(codegen.registers[input.index()]);
                let dst = alloc_audio(&mut codegen);
                let state = alloc_state(&mut codegen);
                (
                    ValueRegisters::Audio(dst),
                    Instruction::Delay {
                        dst,
                        input,
                        frames: *frames,
                        state,
                    },
                )
            }
            NodeOp::FeedbackRead { initial } => {
                let initial = const_float_value(&graph.nodes, *initial)
                    .expect("verified feedback initial must be a constant")
                    as f32;
                let dst = alloc_audio(&mut codegen);
                let state = alloc_state(&mut codegen);
                codegen.feedback_states[node.id.index()] = Some(state);
                (
                    ValueRegisters::Audio(dst),
                    Instruction::FeedbackRead {
                        dst,
                        initial,
                        state,
                    },
                )
            }
            NodeOp::FeedbackWrite { state, value } => {
                let state = codegen.feedback_states[state.index()]
                    .expect("verified feedback write must follow its read");
                let value = audio_operand(codegen.registers[value.index()]);
                let dst = alloc_audio(&mut codegen);
                (
                    ValueRegisters::Audio(dst),
                    Instruction::FeedbackWrite { dst, value, state },
                )
            }
        };

        codegen.registers.push(result);
        codegen.instructions.push(instruction);
        codegen.debug_origins.push(node.origin.clone());
    }

    let (output, output_instruction) = match codegen.registers[graph.output.index()] {
        value @ (ValueRegisters::Audio(_) | ValueRegisters::Lift { .. }) => {
            let src = audio_input(value);
            let output = alloc_audio(&mut codegen);
            (OutputLayout::Mono(output), Instruction::SetOutput { src })
        }
        ValueRegisters::Stereo { left, right } => {
            let output_left = alloc_audio(&mut codegen);
            let output_right = alloc_audio(&mut codegen);
            (
                OutputLayout::Stereo {
                    left: output_left,
                    right: output_right,
                },
                Instruction::SetStereoOutput {
                    src_left: left,
                    src_right: right,
                },
            )
        }
        ValueRegisters::Scalar(_) => panic!("verified output must be audio"),
    };

    codegen.instructions.push(output_instruction);
    codegen.debug_origins.push(output_origin);

    Bytecode {
        instructions: codegen.instructions,
        scalar_register_count: codegen.scalar_register_count,
        audio_register_count: codegen.audio_register_count,
        state_count: codegen.state_count,
        output,
        debug_origins: Some(codegen.debug_origins),
    }
}

pub fn codegen(graph: &Graph, output_origin: NodeOrigin) -> Bytecode {
    generate(graph, output_origin, CodegenOptions::none())
}

pub fn codegen_with_options(
    graph: &Graph,
    output_origin: NodeOrigin,
    options: CodegenOptions,
) -> Result<Bytecode, BytecodeVerifyError> {
    let mut bytecode = generate(graph, output_origin, options);
    super::verify(&bytecode)?;
    if options.buffer_reuse {
        super::reuse::reuse_audio_registers(&mut bytecode)?;
    }
    super::verify(&bytecode)?;
    Ok(bytecode)
}
