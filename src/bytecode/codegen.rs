use std::collections::BTreeMap;

use crate::{
    bytecode::{
        AudioRegister, BinaryOp, BytecodeMatchArm, BytecodeSequence, BytecodeStore,
        BytecodeVerifyError, ControlBlock, FeedbackGroupField, FeedbackInitial, FeedbackOperand,
        GroupOperand, Instruction, LazyBlock, MinMaxOp, Operand, OutputLayout, PredicateRegister,
        ScalarRegister, StateId, StoreValueType, UnaryMathOp, WideRegister, WordRegister,
    },
    event::{EventLoopDescriptor, EventScalarType, EventStreamDescriptor},
    ir::{
        ControlId, ControlRegion, Graph, LazyRegion, Node, NodeId, NodeOp, NodeOrigin, Rate,
        ValueType, const_float_value, infer_rates,
    },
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
    Wide(WideRegister),
    Word(WordRegister),
    Predicate(PredicateRegister),
    Stereo {
        left: AudioRegister,
        right: AudioRegister,
    },
    Unit,
}

#[derive(Clone, Copy, Default)]
struct RegisterCounts {
    scalar: usize,
    audio: usize,
    wide: usize,
    word: usize,
    predicate: usize,
    state: usize,
}

struct Codegen {
    instructions: Vec<Instruction>,
    registers: BTreeMap<NodeId, ValueRegisters>,
    debug_origins: Vec<NodeOrigin>,
    control_origins: Vec<NodeOrigin>,
    scalar_register_count: usize,
    audio_register_count: usize,
    wide_register_count: usize,
    word_register_count: usize,
    predicate_register_count: usize,
    state_count: usize,
    feedback_states: Vec<Option<StateId>>,
    loop_indexes: BTreeMap<ControlId, WordRegister>,
    control_results: BTreeMap<(ControlId, usize), ValueRegisters>,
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

fn alloc_wide(codegen: &mut Codegen) -> WideRegister {
    let register = WideRegister::new(codegen.wide_register_count);
    codegen.wide_register_count += 1;
    register
}

fn alloc_word(codegen: &mut Codegen) -> WordRegister {
    let register = WordRegister::new(codegen.word_register_count);
    codegen.word_register_count += 1;
    register
}

fn alloc_predicate(codegen: &mut Codegen) -> PredicateRegister {
    let register = PredicateRegister::new(codegen.predicate_register_count);
    codegen.predicate_register_count += 1;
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

fn value_register_type(registers: ValueRegisters) -> ValueType {
    match registers {
        ValueRegisters::Scalar(_) => ValueType::Float,
        ValueRegisters::Lift { .. } | ValueRegisters::Audio(_) => ValueType::Sig,
        ValueRegisters::Wide(_) => ValueType::Sig64,
        ValueRegisters::Word(_) => ValueType::U64,
        ValueRegisters::Predicate(_) => ValueType::Bool,
        ValueRegisters::Stereo { .. } => ValueType::Stereo,
        ValueRegisters::Unit => ValueType::Unit,
    }
}

fn feedback_operand(ty: ValueType, registers: ValueRegisters) -> FeedbackOperand {
    match ty {
        ValueType::Sig => FeedbackOperand::Audio(audio_operand(registers)),
        ValueType::Sig64 => match registers {
            ValueRegisters::Wide(register) => FeedbackOperand::Wide(register),
            _ => panic!("verified wide feedback operand must have a wide register"),
        },
        ValueType::U64 => match registers {
            ValueRegisters::Word(register) => FeedbackOperand::Word(register),
            _ => panic!("verified word feedback operand must have a word register"),
        },
        ValueType::Bool => match registers {
            ValueRegisters::Predicate(register) => FeedbackOperand::Predicate(register),
            _ => panic!("verified predicate feedback operand must have a predicate register"),
        },
        _ => panic!("feedback operand must have a primitive runtime type"),
    }
}

fn lift_audio_requirements(graph: &Graph) -> std::collections::BTreeSet<NodeId> {
    let mut required = std::collections::BTreeSet::new();
    let mut require = |id: NodeId| {
        if graph
            .nodes
            .iter()
            .find(|node| node.id == id)
            .is_some_and(|node| matches!(node.op, NodeOp::LiftFloatToSig(_)))
        {
            required.insert(id);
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
    if graph
        .nodes
        .iter()
        .find(|node| node.id == graph.output)
        .is_some_and(|node| node.result_type == ValueType::Sig)
    {
        require(graph.output);
    }
    required
}

fn event_loop_index(graph: &Graph, control: &ControlId, codegen: &Codegen) -> WordRegister {
    if let Some(index) = codegen.loop_indexes.get(control) {
        return *index;
    }
    let node = graph
        .nodes
        .iter()
        .find(|node| matches!(node.op, NodeOp::LoopIndex { control: candidate } if candidate == *control))
        .expect("event read must belong to its loop");
    match codegen.registers[&node.id] {
        ValueRegisters::Word(register) => register,
        _ => panic!("event loop index must have a word register"),
    }
}

fn generate(
    graph: &Graph,
    output_origin: NodeOrigin,
    options: CodegenOptions,
    base: RegisterCounts,
    emit_output: bool,
    initial_registers: BTreeMap<NodeId, ValueRegisters>,
) -> (Bytecode, ValueRegisters, BTreeMap<NodeId, ValueRegisters>) {
    let node_slots = graph
        .nodes
        .iter()
        .map(|node| node.id.index() + 1)
        .max()
        .unwrap_or(0);
    let mut codegen = Codegen {
        instructions: Vec::new(),
        registers: initial_registers,
        debug_origins: Vec::new(),
        control_origins: Vec::new(),
        scalar_register_count: base.scalar,
        audio_register_count: base.audio,
        wide_register_count: base.wide,
        word_register_count: base.word,
        predicate_register_count: base.predicate,
        state_count: base.state,
        feedback_states: vec![None; node_slots],
        loop_indexes: BTreeMap::new(),
        control_results: BTreeMap::new(),
    };

    let has_lazy = graph.nodes.iter().any(|node| {
        matches!(
            node.op,
            NodeOp::LazySelect { .. } | NodeOp::BoundedLoop { .. } | NodeOp::RuntimeMatch { .. }
        )
    });
    let inferred_rates = infer_rates(graph);
    let mut rates = vec![Rate::Audio; node_slots];
    for (position, node) in graph.nodes.iter().enumerate() {
        rates[node.id.index()] = inferred_rates[position];
    }
    let lift_audio = lift_audio_requirements(graph);

    for node in &graph.nodes {
        let projected = match &node.op {
            NodeOp::LoopIndex { control } => codegen
                .loop_indexes
                .get(control)
                .copied()
                .map(ValueRegisters::Word)
                .or_else(|| codegen.registers.get(&node.id).copied()),
            NodeOp::LoopAccumulator { control, leaf }
            | NodeOp::LoopResult { control, leaf }
            | NodeOp::MatchResult { control, leaf } => codegen
                .control_results
                .get(&(*control, *leaf))
                .copied()
                .or_else(|| codegen.registers.get(&node.id).copied()),
            _ => None,
        };
        if let Some(result) = projected {
            codegen.registers.insert(node.id, result);
            continue;
        }
        if options.scalar_forwarding
            && !has_lazy
            && rates[node.id.index()] == Rate::Constant
            && matches!(node.op, NodeOp::LiftFloatToSig(_))
            && !lift_audio.contains(&node.id)
        {
            let NodeOp::LiftFloatToSig(input) = &node.op else {
                continue;
            };
            let scalar = scalar_input(codegen.registers[input]);
            codegen.registers.insert(
                node.id,
                ValueRegisters::Lift {
                    scalar,
                    audio: None,
                },
            );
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
                let src = scalar_input(codegen.registers[input]);
                let dst = alloc_audio(&mut codegen);
                let result = if options.scalar_forwarding && !has_lazy {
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
                        let src = scalar_input(codegen.registers[input]);
                        let dst = alloc_scalar(&mut codegen);
                        (
                            Instruction::NegScalar { dst, src },
                            ValueRegisters::Scalar(dst),
                        )
                    }
                    ValueType::Sig => {
                        let src = audio_input(codegen.registers[input]);
                        let dst = alloc_audio(&mut codegen);
                        (
                            Instruction::NegAudio { dst, src },
                            ValueRegisters::Audio(dst),
                        )
                    }
                    ValueType::Stereo => panic!("verified unary nodes cannot produce Stereo"),
                    _ => {
                        let (result, instruction) =
                            generate_stage7g_node(graph, node, &mut codegen);
                        (instruction, result)
                    }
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
                        let lhs = scalar_input(codegen.registers[left]);
                        let rhs = scalar_input(codegen.registers[right]);
                        let dst = alloc_scalar(&mut codegen);
                        (
                            Instruction::BinaryScalar { op, dst, lhs, rhs },
                            ValueRegisters::Scalar(dst),
                        )
                    }
                    ValueType::Sig => {
                        let lhs = codegen.registers[left];
                        let rhs = codegen.registers[right];
                        let lhs = audio_operand(lhs);
                        let rhs = audio_operand(rhs);
                        let dst = alloc_audio(&mut codegen);
                        (
                            Instruction::BinaryAudio { op, dst, lhs, rhs },
                            ValueRegisters::Audio(dst),
                        )
                    }
                    ValueType::Stereo => panic!("verified binary nodes cannot produce Stereo"),
                    _ => {
                        let (result, instruction) =
                            generate_stage7g_node(graph, node, &mut codegen);
                        (instruction, result)
                    }
                };
                (result, instruction)
            }
            NodeOp::Stereo(left, right) => {
                let src_left = audio_input(codegen.registers[left]);
                let src_right = audio_input(codegen.registers[right]);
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
            NodeOp::Delay { input, frames, .. } => {
                let input = audio_operand(codegen.registers[input]);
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
            NodeOp::FeedbackRead { initial } if node.result_type == ValueType::Sig => {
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
            NodeOp::FeedbackWrite { state, value } if node.result_type == ValueType::Sig => {
                let state = codegen.feedback_states[state.index()]
                    .expect("verified feedback write must follow its read");
                let value = audio_operand(codegen.registers[value]);
                let dst = alloc_audio(&mut codegen);
                (
                    ValueRegisters::Audio(dst),
                    Instruction::FeedbackWrite { dst, value, state },
                )
            }
            NodeOp::FeedbackGroupRead {
                group,
                field,
                initial,
            } => {
                let state = alloc_state(&mut codegen);
                codegen.feedback_states[node.id.index()] = Some(state);
                match node.result_type {
                    ValueType::Sig => {
                        let initial = const_float_value(&graph.nodes, *initial)
                            .expect("verified group feedback initial must be constant")
                            as f32;
                        let dst = alloc_audio(&mut codegen);
                        (
                            ValueRegisters::Audio(dst),
                            Instruction::FeedbackGroupRead {
                                group: *group,
                                field: *field,
                                dst: GroupOperand::Audio(dst),
                                initial: FeedbackInitial::Audio(initial),
                                state,
                            },
                        )
                    }
                    ValueType::Sig64 => {
                        let initial = const_float_value(&graph.nodes, *initial)
                            .expect("verified wide group feedback initial must be constant");
                        let dst = alloc_wide(&mut codegen);
                        (
                            ValueRegisters::Wide(dst),
                            Instruction::FeedbackGroupRead {
                                group: *group,
                                field: *field,
                                dst: GroupOperand::Wide(dst),
                                initial: FeedbackInitial::Wide(initial),
                                state,
                            },
                        )
                    }
                    ValueType::U64 => {
                        let initial = const_u64_value(&graph.nodes, *initial)
                            .expect("verified word group feedback initial must be constant");
                        let dst = alloc_word(&mut codegen);
                        (
                            ValueRegisters::Word(dst),
                            Instruction::FeedbackGroupRead {
                                group: *group,
                                field: *field,
                                dst: GroupOperand::Word(dst),
                                initial: FeedbackInitial::Word(initial),
                                state,
                            },
                        )
                    }
                    _ => panic!("verified group feedback read must have numeric result"),
                }
            }
            NodeOp::FeedbackGroupWrite {
                group,
                field,
                state: read,
                value,
            } => {
                let state = codegen.feedback_states[read.index()]
                    .expect("verified group feedback write must follow its read");
                codegen.feedback_states[node.id.index()] = Some(state);
                let value = feedback_operand(node.result_type, codegen.registers[value]);
                match node.result_type {
                    ValueType::Sig => {
                        let dst = alloc_audio(&mut codegen);
                        (
                            ValueRegisters::Audio(dst),
                            Instruction::FeedbackGroupWrite {
                                group: *group,
                                field: *field,
                                dst: GroupOperand::Audio(dst),
                                value,
                                state,
                            },
                        )
                    }
                    ValueType::Sig64 => {
                        let dst = alloc_wide(&mut codegen);
                        (
                            ValueRegisters::Wide(dst),
                            Instruction::FeedbackGroupWrite {
                                group: *group,
                                field: *field,
                                dst: GroupOperand::Wide(dst),
                                value,
                                state,
                            },
                        )
                    }
                    ValueType::U64 => {
                        let dst = alloc_word(&mut codegen);
                        (
                            ValueRegisters::Word(dst),
                            Instruction::FeedbackGroupWrite {
                                group: *group,
                                field: *field,
                                dst: GroupOperand::Word(dst),
                                value,
                                state,
                            },
                        )
                    }
                    _ => panic!("verified group feedback write must have numeric result"),
                }
            }
            NodeOp::FeedbackGroupCommit {
                group,
                fields,
                outputs,
            } => {
                let fields = fields
                    .iter()
                    .map(|write| {
                        let write_node = graph
                            .nodes
                            .iter()
                            .find(|candidate| candidate.id == *write)
                            .expect("verified group write must have a node");
                        let state = codegen.feedback_states[write.index()]
                            .expect("verified group commit must follow its writes");
                        let value =
                            feedback_operand(write_node.result_type, codegen.registers[write]);
                        FeedbackGroupField { state, value }
                    })
                    .collect();
                let mut commit_outputs = Vec::new();
                for output in outputs {
                    let output_node = graph
                        .nodes
                        .iter()
                        .find(|candidate| candidate.id == *output)
                        .expect("verified group output must have a node");
                    if output_node.result_type == ValueType::Stereo {
                        let ValueRegisters::Stereo { left, right } = codegen.registers[output]
                        else {
                            panic!("verified stereo output must have two audio registers");
                        };
                        commit_outputs.push(FeedbackOperand::Audio(Operand::Audio(left)));
                        commit_outputs.push(FeedbackOperand::Audio(Operand::Audio(right)));
                    } else {
                        commit_outputs.push(feedback_operand(
                            output_node.result_type,
                            codegen.registers[output],
                        ));
                    }
                }
                (
                    ValueRegisters::Unit,
                    Instruction::FeedbackGroupCommit {
                        group: *group,
                        fields,
                        outputs: commit_outputs,
                    },
                )
            }
            NodeOp::BoundedLoop {
                control,
                length,
                initial,
                body,
                read_only,
                event,
            } => generate_bounded_loop(
                graph,
                *control,
                *length,
                initial,
                body,
                *read_only,
                *event,
                &mut codegen,
            ),
            NodeOp::EventLength { stream } => {
                let dst = alloc_word(&mut codegen);
                (
                    ValueRegisters::Word(dst),
                    Instruction::EventLength {
                        dst,
                        stream: *stream,
                    },
                )
            }
            NodeOp::EventRead { control, leaf } => {
                let dst = alloc_group(&mut codegen, node.result_type);
                (
                    group_registers(node.result_type, dst),
                    Instruction::EventRead {
                        dst,
                        index: event_loop_index(graph, control, &codegen),
                        control: control.index(),
                        leaf: *leaf,
                    },
                )
            }
            NodeOp::Emit {
                call,
                stream,
                values,
            } => {
                let values = values
                    .iter()
                    .map(|value| {
                        let registers = codegen.registers[value];
                        let ty = value_register_type(registers);
                        feedback_operand(ty, registers)
                    })
                    .collect();
                (
                    ValueRegisters::Unit,
                    Instruction::Emit {
                        call: *call,
                        stream: *stream,
                        values,
                    },
                )
            }
            NodeOp::EmitResult { call, leaf } => {
                let dst = alloc_word(&mut codegen);
                (
                    ValueRegisters::Word(dst),
                    Instruction::EmitResult {
                        dst,
                        call: *call,
                        leaf: *leaf,
                    },
                )
            }
            NodeOp::Schedule {
                call,
                scheduler,
                at,
                values,
            } => {
                let at = word_input(codegen.registers[at]);
                let values = values
                    .iter()
                    .map(|value| {
                        let registers = codegen.registers[value];
                        let ty = value_register_type(registers);
                        feedback_operand(ty, registers)
                    })
                    .collect();
                (
                    ValueRegisters::Unit,
                    Instruction::Schedule {
                        call: *call,
                        scheduler: *scheduler,
                        at,
                        values,
                    },
                )
            }
            NodeOp::Cancel { scheduler, id } => {
                let dst = alloc_predicate(&mut codegen);
                (
                    ValueRegisters::Predicate(dst),
                    Instruction::Cancel {
                        dst,
                        scheduler: *scheduler,
                        id: word_input(codegen.registers[id]),
                    },
                )
            }
            NodeOp::Reschedule {
                call,
                scheduler,
                id,
                new_at,
            } => (
                ValueRegisters::Unit,
                Instruction::Reschedule {
                    call: *call,
                    scheduler: *scheduler,
                    id: word_input(codegen.registers[id]),
                    new_at: word_input(codegen.registers[new_at]),
                },
            ),
            NodeOp::Find {
                call,
                scheduler,
                id,
            } => (
                ValueRegisters::Unit,
                Instruction::Find {
                    call: *call,
                    scheduler: *scheduler,
                    id: word_input(codegen.registers[id]),
                },
            ),
            NodeOp::Clear { scheduler } => {
                let dst = alloc_word(&mut codegen);
                (
                    ValueRegisters::Word(dst),
                    Instruction::Clear {
                        dst,
                        scheduler: *scheduler,
                    },
                )
            }
            NodeOp::EventResultPayload { call, leaf } => {
                let dst = alloc_group(&mut codegen, node.result_type);
                (
                    group_registers(node.result_type, dst),
                    Instruction::EventResultPayload {
                        dst,
                        call: *call,
                        leaf: *leaf,
                    },
                )
            }
            NodeOp::RuntimeMatch { control, arms } => {
                generate_runtime_match(graph, *control, arms, &mut codegen)
            }
            _ => generate_stage7g_node(graph, node, &mut codegen),
        };

        codegen.registers.insert(node.id, result);
        codegen.instructions.push(instruction);
        codegen.debug_origins.push(node.origin.clone());
    }

    let output_value = codegen.registers[&graph.output];
    if !emit_output {
        let (event_loops, emit_payloads) = event_metadata(&codegen.instructions, &graph.events);
        let bytecode = Bytecode {
            instructions: codegen.instructions,
            scalar_register_count: codegen.scalar_register_count,
            audio_register_count: codegen.audio_register_count,
            wide_register_count: codegen.wide_register_count,
            word_register_count: codegen.word_register_count,
            predicate_register_count: codegen.predicate_register_count,
            state_count: codegen.state_count,
            stores: bytecode_stores(graph),
            sequences: bytecode_sequences(graph),
            events: graph.events.clone(),
            event_loops,
            emit_payloads,
            event_memory_bytes: graph.event_memory_bytes,
            output: OutputLayout::Mono(AudioRegister::new(0)),
            debug_origins: Some(codegen.debug_origins),
            control_source_count: codegen.control_origins.len(),
            control_origins: codegen.control_origins,
        };
        return (bytecode, output_value, codegen.registers);
    }

    let (output, output_instruction) = match output_value {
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
        _ => panic!("verified output must be audio"),
    };

    codegen.instructions.push(output_instruction);
    codegen.debug_origins.push(output_origin);
    let (event_loops, emit_payloads) = event_metadata(&codegen.instructions, &graph.events);

    (
        Bytecode {
            instructions: codegen.instructions,
            scalar_register_count: codegen.scalar_register_count,
            audio_register_count: codegen.audio_register_count,
            wide_register_count: codegen.wide_register_count,
            word_register_count: codegen.word_register_count,
            predicate_register_count: codegen.predicate_register_count,
            state_count: codegen.state_count,
            stores: bytecode_stores(graph),
            sequences: bytecode_sequences(graph),
            events: graph.events.clone(),
            event_loops,
            emit_payloads,
            event_memory_bytes: graph.event_memory_bytes,
            output,
            debug_origins: Some(codegen.debug_origins),
            control_source_count: codegen.control_origins.len(),
            control_origins: codegen.control_origins,
        },
        output_value,
        codegen.registers,
    )
}

fn wide_input(registers: ValueRegisters) -> WideRegister {
    match registers {
        ValueRegisters::Wide(register) => register,
        _ => panic!("verified wide input must have a wide register"),
    }
}

fn word_input(registers: ValueRegisters) -> WordRegister {
    match registers {
        ValueRegisters::Word(register) => register,
        _ => panic!("verified word input must have a word register"),
    }
}

fn predicate_input(registers: ValueRegisters) -> PredicateRegister {
    match registers {
        ValueRegisters::Predicate(register) => register,
        _ => panic!("verified predicate input must have a predicate register"),
    }
}

fn const_u64_value(nodes: &[Node], id: NodeId) -> Option<u64> {
    match &nodes
        .iter()
        .find(|node| node.id == id)
        .expect("word feedback initial belongs to graph")
        .op
    {
        NodeOp::ConstU64(value) => Some(*value),
        NodeOp::U64FromFloat(seed) => {
            let value = const_float_value(nodes, *seed)?;
            (value.is_finite()
                && (0.0..=9_007_199_254_740_991.0).contains(&value)
                && value.fract() == 0.0)
                .then_some(value as u64)
        }
        _ => None,
    }
}

fn store_value_type(ty: ValueType) -> StoreValueType {
    match ty {
        ValueType::Sig => StoreValueType::Audio,
        ValueType::Sig64 => StoreValueType::Wide,
        ValueType::U64 => StoreValueType::Word,
        ValueType::Bool => StoreValueType::Predicate,
        _ => panic!("Store leaves must have runtime scalar types"),
    }
}

fn all_graph_nodes(graph: &Graph) -> Vec<Node> {
    fn append(nodes: &[Node], output: &mut Vec<Node>) {
        for node in nodes {
            output.push(node.clone());
            match &node.op {
                NodeOp::LazySelect {
                    when_true,
                    when_false,
                    ..
                } => {
                    append(&when_true.nodes, output);
                    append(&when_false.nodes, output);
                }
                NodeOp::BoundedLoop { body, .. } => append(&body.nodes, output),
                NodeOp::RuntimeMatch { arms, .. } => {
                    for arm in arms {
                        append(&arm.region.nodes, output);
                    }
                }
                _ => {}
            }
        }
    }

    let mut nodes = Vec::new();
    append(&graph.nodes, &mut nodes);
    nodes
}

fn bytecode_stores(graph: &Graph) -> Vec<BytecodeStore> {
    let nodes = all_graph_nodes(graph);
    graph
        .stores
        .iter()
        .map(|store| {
            let leaf_types = store
                .leaf_types
                .iter()
                .map(|ty| store_value_type(*ty))
                .collect::<Vec<_>>();
            let initial = store
                .initial
                .iter()
                .enumerate()
                .map(|(index, initial)| {
                    match store.leaf_types[index % store.leaves_per_element.max(1)] {
                        ValueType::Sig => FeedbackInitial::Audio(
                            const_float_value(&nodes, *initial).expect("verified Store initial")
                                as f32,
                        ),
                        ValueType::Sig64 => FeedbackInitial::Wide(
                            const_float_value(&nodes, *initial).expect("verified Store initial"),
                        ),
                        ValueType::U64 => FeedbackInitial::Word(
                            const_u64_value(&nodes, *initial).expect("verified Store initial"),
                        ),
                        ValueType::Bool => {
                            let NodeOp::ConstBool(value) = nodes
                                .iter()
                                .find(|node| node.id == *initial)
                                .expect("verified Bool Store initial belongs to graph")
                                .op
                            else {
                                panic!("verified Bool Store initial")
                            };
                            FeedbackInitial::Predicate(value)
                        }
                        _ => panic!("Store leaves must have runtime scalar types"),
                    }
                })
                .collect();
            BytecodeStore {
                capacity: store.capacity,
                leaves_per_element: store.leaves_per_element,
                leaf_types,
                initial,
            }
        })
        .collect()
}

fn bytecode_sequences(graph: &Graph) -> Vec<BytecodeSequence> {
    graph
        .sequences
        .iter()
        .map(|sequence| BytecodeSequence {
            capacity: sequence.capacity,
            leaves_per_element: sequence.leaves_per_element,
            leaf_types: sequence
                .leaf_types
                .iter()
                .map(|ty| store_value_type(*ty))
                .collect(),
        })
        .collect()
}

fn feedback_event_type(operand: FeedbackOperand) -> EventScalarType {
    match operand {
        FeedbackOperand::Audio(_) => EventScalarType::Sig,
        FeedbackOperand::Wide(_) => EventScalarType::Sig64,
        FeedbackOperand::Word(_) => EventScalarType::U64,
        FeedbackOperand::Predicate(_) => EventScalarType::Bool,
    }
}

fn collect_event_metadata(
    instructions: &[Instruction],
    events: &[EventStreamDescriptor],
    loops: &mut Vec<EventLoopDescriptor>,
    emits: &mut Vec<(usize, Vec<EventScalarType>)>,
) {
    for instruction in instructions {
        match instruction {
            Instruction::BoundedLoop {
                control,
                event,
                body,
                ..
            } => {
                if let Some(stream) = event {
                    let descriptor = &events[*stream];
                    loops.push(EventLoopDescriptor {
                        control: *control,
                        stream: *stream,
                        capacity: descriptor.capacity,
                        leaves_per_event: descriptor.leaves_per_event(),
                        leaf_types: descriptor.leaf_types().collect(),
                    });
                }
                collect_event_metadata(&body.instructions, events, loops, emits);
            }
            Instruction::RuntimeMatch { arms, .. } => {
                for arm in arms {
                    collect_event_metadata(&arm.body.instructions, events, loops, emits);
                }
            }
            Instruction::LazySelect {
                when_true,
                when_false,
                ..
            } => {
                collect_event_metadata(&when_true.instructions, events, loops, emits);
                collect_event_metadata(&when_false.instructions, events, loops, emits);
            }
            Instruction::Emit {
                call,
                stream,
                values,
            } => {
                let descriptor = &events[*stream];
                debug_assert_eq!(values.len(), descriptor.payload_leaves.len());
                emits.push((
                    *call,
                    values
                        .iter()
                        .map(|value| feedback_event_type(*value))
                        .collect(),
                ));
            }
            Instruction::Schedule {
                call,
                scheduler,
                values,
                ..
            } => {
                let descriptor = &events[*scheduler];
                debug_assert_eq!(values.len(), descriptor.payload_leaves.len());
                emits.push((
                    *call,
                    values
                        .iter()
                        .map(|value| feedback_event_type(*value))
                        .collect(),
                ));
            }
            Instruction::Reschedule { call, .. } => emits.push((*call, Vec::new())),
            Instruction::Find {
                call, scheduler, ..
            } => {
                emits.push((*call, events[*scheduler].payload_leaves.clone()));
            }
            _ => {}
        }
    }
}

fn event_metadata(
    instructions: &[Instruction],
    events: &[EventStreamDescriptor],
) -> (Vec<EventLoopDescriptor>, Vec<Vec<EventScalarType>>) {
    let mut loops = Vec::new();
    let mut emits = Vec::new();
    collect_event_metadata(instructions, events, &mut loops, &mut emits);
    loops.sort_by_key(|descriptor| descriptor.control);
    emits.sort_by_key(|(call, _)| *call);
    let emit_payloads = emits.into_iter().map(|(_, payload)| payload).collect();
    (loops, emit_payloads)
}

fn register_counts(codegen: &Codegen) -> RegisterCounts {
    RegisterCounts {
        scalar: codegen.scalar_register_count,
        audio: codegen.audio_register_count,
        wide: codegen.wide_register_count,
        word: codegen.word_register_count,
        predicate: codegen.predicate_register_count,
        state: codegen.state_count,
    }
}

fn apply_register_counts(codegen: &mut Codegen, bytecode: &Bytecode) {
    codegen.scalar_register_count = bytecode.scalar_register_count;
    codegen.audio_register_count = bytecode.audio_register_count;
    codegen.wide_register_count = bytecode.wide_register_count;
    codegen.word_register_count = bytecode.word_register_count;
    codegen.predicate_register_count = bytecode.predicate_register_count;
    codegen.state_count = bytecode.state_count;
}

fn generate_lazy_block(graph: &Graph, region: &LazyRegion, codegen: &mut Codegen) -> LazyBlock {
    let region_graph = Graph {
        nodes: region.nodes.clone(),
        roots: vec![region.output],
        output: region.output,
        render_samples: graph.render_samples,
        stores: Vec::new(),
        sequences: Vec::new(),
        events: graph.events.clone(),
        event_memory_bytes: 0,
    };
    let origin = region.nodes.last().map_or_else(
        || {
            graph
                .nodes
                .iter()
                .find(|node| node.id == graph.output)
                .expect("lazy output belongs to graph")
                .origin
                .clone()
        },
        |node| node.origin.clone(),
    );
    let base = register_counts(codegen);
    let (bytecode, output_value, registers) = generate(
        &region_graph,
        origin,
        CodegenOptions::none(),
        base,
        false,
        codegen.registers.clone(),
    );
    let output = match output_value {
        ValueRegisters::Audio(register)
        | ValueRegisters::Lift {
            audio: Some(register),
            ..
        } => GroupOperand::Audio(register),
        ValueRegisters::Wide(register) => GroupOperand::Wide(register),
        ValueRegisters::Word(register) => GroupOperand::Word(register),
        _ => panic!("lazy output must have a materialized numeric register"),
    };
    let instructions = bytecode.instructions.clone();
    let origins = bytecode.debug_origins.clone().unwrap();
    apply_register_counts(codegen, &bytecode);
    codegen.registers.extend(registers);
    LazyBlock {
        instructions,
        origins,
        output,
    }
}

fn alloc_group(codegen: &mut Codegen, ty: ValueType) -> GroupOperand {
    match ty {
        ValueType::Sig => GroupOperand::Audio(alloc_audio(codegen)),
        ValueType::Sig64 => GroupOperand::Wide(alloc_wide(codegen)),
        ValueType::U64 => GroupOperand::Word(alloc_word(codegen)),
        ValueType::Bool => GroupOperand::Predicate(alloc_predicate(codegen)),
        _ => panic!("control values must have runtime scalar leaves"),
    }
}

fn group_registers(ty: ValueType, operand: GroupOperand) -> ValueRegisters {
    match (ty, operand) {
        (ValueType::Float, GroupOperand::Scalar(register)) => ValueRegisters::Scalar(register),
        (ValueType::Sig, GroupOperand::Audio(register)) => ValueRegisters::Audio(register),
        (ValueType::Sig64, GroupOperand::Wide(register)) => ValueRegisters::Wide(register),
        (ValueType::U64, GroupOperand::Word(register)) => ValueRegisters::Word(register),
        (ValueType::Bool, GroupOperand::Predicate(register)) => ValueRegisters::Predicate(register),
        _ => panic!("control register type must match its operand"),
    }
}

fn group_value(ty: ValueType, registers: ValueRegisters) -> GroupOperand {
    match ty {
        ValueType::Sig => match registers {
            ValueRegisters::Audio(register) => GroupOperand::Audio(register),
            ValueRegisters::Lift {
                scalar,
                audio: None,
                ..
            } => GroupOperand::Scalar(scalar),
            ValueRegisters::Lift {
                audio: Some(register),
                ..
            } => GroupOperand::Audio(register),
            _ => panic!("verified audio control value"),
        },
        ValueType::Sig64 => GroupOperand::Wide(wide_input(registers)),
        ValueType::U64 => GroupOperand::Word(word_input(registers)),
        ValueType::Bool => GroupOperand::Predicate(predicate_input(registers)),
        _ => panic!("control values must have runtime scalar leaves"),
    }
}

fn region_node_type(graph: &Graph, region: &ControlRegion, id: NodeId) -> ValueType {
    region
        .nodes
        .iter()
        .chain(&graph.nodes)
        .find(|node| node.id == id)
        .expect("control output belongs to its region or parent graph")
        .result_type
}

fn rebase_control_block(block: &mut ControlBlock, offset: usize) {
    for source in &mut block.sources {
        *source += offset;
    }
    for instruction in &mut block.instructions {
        match instruction {
            Instruction::BoundedLoop { body, .. } => rebase_control_block(body, offset),
            Instruction::RuntimeMatch { arms, .. } => {
                for arm in arms {
                    rebase_control_block(&mut arm.body, offset);
                }
            }
            _ => {}
        }
    }
}

fn generate_control_block(
    graph: &Graph,
    region: &ControlRegion,
    codegen: &mut Codegen,
) -> ControlBlock {
    let output = region
        .outputs
        .last()
        .or_else(|| region.roots.last())
        .copied()
        .expect("control region must have an evaluation root");
    let region_graph = Graph {
        nodes: region.nodes.clone(),
        roots: region.roots.clone(),
        output,
        render_samples: graph.render_samples,
        stores: Vec::new(),
        sequences: Vec::new(),
        events: graph.events.clone(),
        event_memory_bytes: 0,
    };
    let origin = region
        .nodes
        .last()
        .map(|node| node.origin.clone())
        .unwrap_or_else(|| {
            graph
                .nodes
                .iter()
                .find(|node| node.id == graph.output)
                .expect("graph output must have an origin")
                .origin
                .clone()
        });
    let base = register_counts(codegen);
    let (bytecode, _, registers) = generate(
        &region_graph,
        origin,
        CodegenOptions::none(),
        base,
        false,
        codegen.registers.clone(),
    );
    let outputs = region
        .outputs
        .iter()
        .map(|output| group_value(region_node_type(graph, region, *output), registers[output]))
        .collect();
    let mut instructions = bytecode.instructions.clone();
    let origins = bytecode.debug_origins.clone().unwrap();
    for instruction in &mut instructions {
        if let Instruction::BoundedLoop { body, .. } = instruction {
            rebase_control_block(body, codegen.control_origins.len());
        } else if let Instruction::RuntimeMatch { arms, .. } = instruction {
            for arm in arms {
                rebase_control_block(&mut arm.body, codegen.control_origins.len());
            }
        }
    }
    codegen
        .control_origins
        .extend(bytecode.control_origins.clone());
    let mut sources = Vec::with_capacity(origins.len());
    for origin in origins.iter().cloned() {
        sources.push(codegen.control_origins.len());
        codegen.control_origins.push(origin);
    }
    apply_register_counts(codegen, &bytecode);
    codegen.registers.extend(registers);
    ControlBlock {
        instructions,
        origins,
        sources,
        outputs,
    }
}

#[allow(clippy::too_many_arguments)]
fn generate_bounded_loop(
    graph: &Graph,
    control: ControlId,
    length: NodeId,
    initial: &[NodeId],
    body: &ControlRegion,
    read_only: bool,
    event: Option<usize>,
    codegen: &mut Codegen,
) -> (ValueRegisters, Instruction) {
    let length = word_input(codegen.registers[&length]);
    let index = alloc_word(codegen);
    codegen.loop_indexes.insert(control, index);
    let accumulators = initial
        .iter()
        .map(|initial| {
            let ty = graph
                .nodes
                .iter()
                .find(|node| node.id == *initial)
                .expect("loop initial belongs to graph")
                .result_type;
            alloc_group(codegen, ty)
        })
        .collect::<Vec<_>>();
    for (leaf, accumulator) in accumulators.iter().enumerate() {
        codegen.control_results.insert(
            (control, leaf),
            match accumulator {
                GroupOperand::Scalar(register) => ValueRegisters::Scalar(*register),
                GroupOperand::Audio(register) => ValueRegisters::Audio(*register),
                GroupOperand::Wide(register) => ValueRegisters::Wide(*register),
                GroupOperand::Word(register) => ValueRegisters::Word(*register),
                GroupOperand::Predicate(register) => ValueRegisters::Predicate(*register),
            },
        );
    }
    for node in &body.nodes {
        match &node.op {
            NodeOp::LoopIndex { .. } => {
                codegen
                    .registers
                    .insert(node.id, ValueRegisters::Word(index));
            }
            NodeOp::LoopAccumulator { control, leaf } => {
                let registers = codegen.control_results[&(*control, *leaf)];
                codegen.registers.insert(node.id, registers);
            }
            _ => {}
        }
    }
    let next = accumulators
        .iter()
        .map(|accumulator| match accumulator {
            GroupOperand::Scalar(_) => GroupOperand::Scalar(alloc_scalar(codegen)),
            GroupOperand::Audio(_) => alloc_group(codegen, ValueType::Sig),
            GroupOperand::Wide(_) => alloc_group(codegen, ValueType::Sig64),
            GroupOperand::Word(_) => alloc_group(codegen, ValueType::U64),
            GroupOperand::Predicate(_) => alloc_group(codegen, ValueType::Bool),
        })
        .collect::<Vec<_>>();
    let body = generate_control_block(graph, body, codegen);
    let initial = initial
        .iter()
        .map(|initial| {
            let ty = graph
                .nodes
                .iter()
                .find(|node| node.id == *initial)
                .expect("loop initial belongs to graph")
                .result_type;
            feedback_operand(ty, codegen.registers[initial])
        })
        .collect();
    (
        ValueRegisters::Unit,
        Instruction::BoundedLoop {
            control: control.index(),
            length,
            index,
            initial,
            accumulators,
            next,
            body,
            read_only,
            event,
        },
    )
}

fn generate_runtime_match(
    graph: &Graph,
    control: ControlId,
    arms: &[crate::ir::RuntimeMatchArm],
    codegen: &mut Codegen,
) -> (ValueRegisters, Instruction) {
    let first = arms.first().expect("runtime match must have arms");
    let results = first
        .region
        .outputs
        .iter()
        .map(|output| alloc_group(codegen, region_node_type(graph, &first.region, *output)))
        .collect::<Vec<_>>();
    for (leaf, result) in results.iter().enumerate() {
        codegen.control_results.insert(
            (control, leaf),
            match result {
                GroupOperand::Scalar(register) => ValueRegisters::Scalar(*register),
                GroupOperand::Audio(register) => ValueRegisters::Audio(*register),
                GroupOperand::Wide(register) => ValueRegisters::Wide(*register),
                GroupOperand::Word(register) => ValueRegisters::Word(*register),
                GroupOperand::Predicate(register) => ValueRegisters::Predicate(*register),
            },
        );
    }
    let arms = arms
        .iter()
        .map(|arm| BytecodeMatchArm {
            condition: arm
                .condition
                .map(|condition| predicate_input(codegen.registers[&condition])),
            body: generate_control_block(graph, &arm.region, codegen),
        })
        .collect();
    (
        ValueRegisters::Unit,
        Instruction::RuntimeMatch { arms, results },
    )
}

fn generate_stage7g_node(
    graph: &Graph,
    node: &Node,
    codegen: &mut Codegen,
) -> (ValueRegisters, Instruction) {
    match &node.op {
        NodeOp::ConstBool(value) => {
            let dst = alloc_predicate(codegen);
            (
                ValueRegisters::Predicate(dst),
                Instruction::ConstPredicate { dst, value: *value },
            )
        }
        NodeOp::ConstU64(value) => {
            let dst = alloc_word(codegen);
            (
                ValueRegisters::Word(dst),
                Instruction::ConstWord { dst, value: *value },
            )
        }
        NodeOp::LiftFloatToSig64(input) => {
            let src = scalar_input(codegen.registers[input]);
            let dst = alloc_wide(codegen);
            (
                ValueRegisters::Wide(dst),
                Instruction::LiftWide { dst, src },
            )
        }
        NodeOp::Wide(input) => {
            let src = audio_operand(codegen.registers[input]);
            let dst = alloc_wide(codegen);
            (
                ValueRegisters::Wide(dst),
                Instruction::WideFromAudio { dst, src },
            )
        }
        NodeOp::WideU64(input) => {
            let src = word_input(codegen.registers[input]);
            let dst = alloc_wide(codegen);
            (
                ValueRegisters::Wide(dst),
                Instruction::WideFromWord { dst, src },
            )
        }
        NodeOp::Narrow(input) => {
            let src = wide_input(codegen.registers[input]);
            let dst = alloc_audio(codegen);
            (
                ValueRegisters::Audio(dst),
                Instruction::NarrowToAudio { dst, src },
            )
        }
        NodeOp::NarrowU64(input) => {
            let src = word_input(codegen.registers[input]);
            let dst = alloc_audio(codegen);
            (
                ValueRegisters::Audio(dst),
                Instruction::NarrowWordToAudio { dst, src },
            )
        }
        NodeOp::U64FromFloat(seed) => {
            let src = scalar_input(codegen.registers[seed]);
            let dst = alloc_word(codegen);
            (
                ValueRegisters::Word(dst),
                Instruction::WordFromScalar { dst, src },
            )
        }
        NodeOp::SampleRate => {
            let dst = alloc_wide(codegen);
            (ValueRegisters::Wide(dst), Instruction::SampleRate { dst })
        }
        NodeOp::Ensure(input) => {
            let dst = alloc_predicate(codegen);
            let condition = predicate_input(codegen.registers[input]);

            (
                ValueRegisters::Predicate(dst),
                Instruction::Ensure { dst, condition },
            )
        }
        NodeOp::EnsureFinite(input) => match node.result_type {
            ValueType::Sig64 => {
                let src = wide_input(codegen.registers[input]);
                let dst = alloc_wide(codegen);
                (
                    ValueRegisters::Wide(dst),
                    Instruction::EnsureFiniteWide { dst, src },
                )
            }
            ValueType::Sig => {
                let src = audio_operand(codegen.registers[input]);
                let dst = alloc_audio(codegen);
                (
                    ValueRegisters::Audio(dst),
                    Instruction::EnsureFiniteAudio { dst, src },
                )
            }
            _ => panic!("verified finite check must have floating result"),
        },
        NodeOp::Sin(input) | NodeOp::Cos(input) | NodeOp::Exp(input) | NodeOp::Abs(input) => {
            let op = match &node.op {
                NodeOp::Sin(_) => UnaryMathOp::Sin,
                NodeOp::Cos(_) => UnaryMathOp::Cos,
                NodeOp::Exp(_) => UnaryMathOp::Exp,
                NodeOp::Abs(_) => UnaryMathOp::Abs,
                _ => panic!("unary math operator was already matched"),
            };
            match node.result_type {
                ValueType::Sig64 => {
                    let src = wide_input(codegen.registers[input]);
                    let dst = alloc_wide(codegen);
                    (
                        ValueRegisters::Wide(dst),
                        Instruction::UnaryWideMath { op, dst, src },
                    )
                }
                ValueType::Sig => {
                    let src = audio_operand(codegen.registers[input]);
                    let dst = alloc_audio(codegen);
                    (
                        ValueRegisters::Audio(dst),
                        Instruction::UnaryAudioMath { op, dst, src },
                    )
                }
                _ => panic!("verified math must have floating result"),
            }
        }
        NodeOp::Min(left, right) | NodeOp::Max(left, right) => {
            let op = if matches!(&node.op, NodeOp::Min(..)) {
                MinMaxOp::Min
            } else {
                MinMaxOp::Max
            };
            match node.result_type {
                ValueType::Sig64 => {
                    let lhs = wide_input(codegen.registers[left]);
                    let rhs = wide_input(codegen.registers[right]);
                    let dst = alloc_wide(codegen);
                    (
                        ValueRegisters::Wide(dst),
                        Instruction::BinaryWideMath { op, dst, lhs, rhs },
                    )
                }
                ValueType::Sig => {
                    let lhs = audio_operand(codegen.registers[left]);
                    let rhs = audio_operand(codegen.registers[right]);
                    let dst = alloc_audio(codegen);
                    (
                        ValueRegisters::Audio(dst),
                        Instruction::BinaryAudioMath { op, dst, lhs, rhs },
                    )
                }
                _ => panic!("verified min/max must have floating result"),
            }
        }
        NodeOp::Phase(frequency) => {
            let freq = audio_operand(
                *codegen
                    .registers
                    .get(&NodeId::new(frequency.index()))
                    .expect("verified frequency input must have a register"),
            );
            let dst = alloc_wide(codegen);
            let state = alloc_state(codegen);
            (
                ValueRegisters::Wide(dst),
                Instruction::Phase { dst, freq, state },
            )
        }
        NodeOp::PhaseWithReset { reset, frequency } => {
            let reset = predicate_input(codegen.registers[reset]);
            let freq = audio_operand(codegen.registers[frequency]);
            let dst = alloc_wide(codegen);
            let state = alloc_state(codegen);
            (
                ValueRegisters::Wide(dst),
                Instruction::PhaseWithReset {
                    dst,
                    reset,
                    freq,
                    state,
                },
            )
        }
        NodeOp::PhaseStep(frequency) => {
            let freq = audio_operand(
                *codegen
                    .registers
                    .get(&NodeId::new(frequency.index()))
                    .expect("verified frequency input must have a register"),
            );
            let dst = alloc_wide(codegen);
            (
                ValueRegisters::Wide(dst),
                Instruction::PhaseStep { dst, freq },
            )
        }
        NodeOp::Select {
            condition,
            when_true,
            when_false,
        } => {
            let condition = predicate_input(codegen.registers[condition]);
            match node.result_type {
                ValueType::Sig64 => {
                    let when_true = wide_input(codegen.registers[when_true]);
                    let when_false = wide_input(codegen.registers[when_false]);
                    let dst = alloc_wide(codegen);
                    (
                        ValueRegisters::Wide(dst),
                        Instruction::SelectWide {
                            condition,
                            dst,
                            when_true,
                            when_false,
                        },
                    )
                }
                ValueType::Sig => {
                    let when_true = audio_operand(codegen.registers[when_true]);
                    let when_false = audio_operand(codegen.registers[when_false]);
                    let dst = alloc_audio(codegen);
                    (
                        ValueRegisters::Audio(dst),
                        Instruction::SelectAudio {
                            condition,
                            dst,
                            when_true,
                            when_false,
                        },
                    )
                }
                ValueType::U64 => {
                    let when_true = word_input(codegen.registers[when_true]);
                    let when_false = word_input(codegen.registers[when_false]);
                    let dst = alloc_word(codegen);
                    (
                        ValueRegisters::Word(dst),
                        Instruction::SelectWord {
                            condition,
                            dst,
                            when_true,
                            when_false,
                        },
                    )
                }
                ValueType::Bool => {
                    let when_true = predicate_input(codegen.registers[when_true]);
                    let when_false = predicate_input(codegen.registers[when_false]);
                    let dst = alloc_predicate(codegen);
                    (
                        ValueRegisters::Predicate(dst),
                        Instruction::SelectPredicate {
                            condition,
                            dst,
                            when_true,
                            when_false,
                        },
                    )
                }
                _ => panic!("verified select must have runtime scalar result"),
            }
        }
        NodeOp::BoundsCheck {
            index,
            store,
            capacity,
        } => {
            let index = word_input(codegen.registers[index]);
            let dst = alloc_word(codegen);
            (
                ValueRegisters::Word(dst),
                Instruction::BoundsCheck {
                    dst,
                    index,
                    store: *store,
                    capacity: *capacity,
                },
            )
        }
        NodeOp::SeqWrite {
            sequence,
            element,
            values,
        } => {
            let values = values
                .iter()
                .map(|value| {
                    let ty = graph
                        .nodes
                        .iter()
                        .find(|node| node.id == *value)
                        .expect("SeqWrite input belongs to graph")
                        .result_type;
                    feedback_operand(ty, codegen.registers[value])
                })
                .collect();
            (
                ValueRegisters::Unit,
                Instruction::SeqWrite {
                    sequence: *sequence,
                    element: *element,
                    values,
                },
            )
        }
        NodeOp::SeqGet {
            sequence,
            index,
            leaf,
        } => {
            let index = word_input(codegen.registers[index]);
            let (result, dst) = match node.result_type {
                ValueType::Sig => {
                    let dst = alloc_audio(codegen);
                    (ValueRegisters::Audio(dst), GroupOperand::Audio(dst))
                }
                ValueType::Sig64 => {
                    let dst = alloc_wide(codegen);
                    (ValueRegisters::Wide(dst), GroupOperand::Wide(dst))
                }
                ValueType::U64 => {
                    let dst = alloc_word(codegen);
                    (ValueRegisters::Word(dst), GroupOperand::Word(dst))
                }
                ValueType::Bool => {
                    let dst = alloc_predicate(codegen);
                    (ValueRegisters::Predicate(dst), GroupOperand::Predicate(dst))
                }
                _ => panic!("SeqGet must return a runtime scalar"),
            };
            (
                result,
                Instruction::SeqGet {
                    dst,
                    sequence: *sequence,
                    index,
                    leaf: *leaf,
                },
            )
        }
        NodeOp::StoreGet { store, index, leaf } => {
            let index = word_input(codegen.registers[index]);
            let (result, dst) = match node.result_type {
                ValueType::Sig => {
                    let dst = alloc_audio(codegen);
                    (ValueRegisters::Audio(dst), GroupOperand::Audio(dst))
                }
                ValueType::Sig64 => {
                    let dst = alloc_wide(codegen);
                    (ValueRegisters::Wide(dst), GroupOperand::Wide(dst))
                }
                ValueType::U64 => {
                    let dst = alloc_word(codegen);
                    (ValueRegisters::Word(dst), GroupOperand::Word(dst))
                }
                ValueType::Bool => {
                    let dst = alloc_predicate(codegen);
                    (ValueRegisters::Predicate(dst), GroupOperand::Predicate(dst))
                }
                _ => panic!("StoreGet must return a runtime scalar"),
            };
            (
                result,
                Instruction::StoreGet {
                    dst,
                    store: *store,
                    index,
                    leaf: *leaf,
                },
            )
        }
        NodeOp::StoreSet {
            store,
            index,
            values,
        } => {
            let index = word_input(codegen.registers[index]);
            let values = values
                .iter()
                .map(|value| {
                    let registers = codegen.registers[value];
                    let ty = value_register_type(registers);
                    feedback_operand(ty, registers)
                })
                .collect();
            (
                ValueRegisters::Unit,
                Instruction::StoreSet {
                    store: *store,
                    index,
                    values,
                },
            )
        }
        NodeOp::LazySelect {
            condition,
            when_true,
            when_false,
        } => {
            let condition = predicate_input(codegen.registers[condition]);
            let when_true = generate_lazy_block(graph, when_true, codegen);
            let when_false = generate_lazy_block(graph, when_false, codegen);
            match node.result_type {
                ValueType::Sig => {
                    let dst = alloc_audio(codegen);
                    (
                        ValueRegisters::Audio(dst),
                        Instruction::LazySelect {
                            condition,
                            dst: GroupOperand::Audio(dst),
                            when_true,
                            when_false,
                        },
                    )
                }
                ValueType::Sig64 => {
                    let dst = alloc_wide(codegen);
                    (
                        ValueRegisters::Wide(dst),
                        Instruction::LazySelect {
                            condition,
                            dst: GroupOperand::Wide(dst),
                            when_true,
                            when_false,
                        },
                    )
                }
                ValueType::U64 => {
                    let dst = alloc_word(codegen);
                    (
                        ValueRegisters::Word(dst),
                        Instruction::LazySelect {
                            condition,
                            dst: GroupOperand::Word(dst),
                            when_true,
                            when_false,
                        },
                    )
                }
                _ => panic!("lazy select must have numeric result"),
            }
        }
        NodeOp::Compare {
            operator,
            left,
            right,
        } => {
            let dst = alloc_predicate(codegen);
            match codegen.registers[left] {
                ValueRegisters::Wide(_) => {
                    let lhs = wide_input(codegen.registers[left]);
                    let rhs = wide_input(codegen.registers[right]);
                    (
                        ValueRegisters::Predicate(dst),
                        Instruction::CompareWide {
                            op: *operator,
                            dst,
                            lhs,
                            rhs,
                        },
                    )
                }
                ValueRegisters::Audio(_) | ValueRegisters::Lift { .. } => {
                    let lhs = audio_operand(codegen.registers[left]);
                    let rhs = audio_operand(codegen.registers[right]);
                    (
                        ValueRegisters::Predicate(dst),
                        Instruction::CompareAudio {
                            op: *operator,
                            dst,
                            lhs,
                            rhs,
                        },
                    )
                }
                ValueRegisters::Word(_) => {
                    let lhs = word_input(codegen.registers[left]);
                    let rhs = word_input(codegen.registers[right]);
                    (
                        ValueRegisters::Predicate(dst),
                        Instruction::CompareWord {
                            op: *operator,
                            dst,
                            lhs,
                            rhs,
                        },
                    )
                }
                _ => panic!("verified comparison must have numeric inputs"),
            }
        }
        NodeOp::WordBinary {
            operator,
            left,
            right,
        } => {
            let lhs = word_input(codegen.registers[left]);
            let rhs = word_input(codegen.registers[right]);
            let dst = alloc_word(codegen);
            (
                ValueRegisters::Word(dst),
                Instruction::WordBinary {
                    op: *operator,
                    dst,
                    lhs,
                    rhs,
                },
            )
        }
        NodeOp::Neg(input) => match node.result_type {
            ValueType::Sig64 => {
                let src = wide_input(codegen.registers[input]);
                let dst = alloc_wide(codegen);
                (ValueRegisters::Wide(dst), Instruction::NegWide { dst, src })
            }
            ValueType::U64 => {
                let src = word_input(codegen.registers[input]);
                let dst = alloc_word(codegen);
                (ValueRegisters::Word(dst), Instruction::NegWord { dst, src })
            }
            _ => panic!("stage-7G negation must have wide or word result"),
        },
        NodeOp::Add(left, right)
        | NodeOp::Sub(left, right)
        | NodeOp::Mul(left, right)
        | NodeOp::Div(left, right) => {
            let op = match &node.op {
                NodeOp::Add(..) => BinaryOp::Add,
                NodeOp::Sub(..) => BinaryOp::Subtract,
                NodeOp::Mul(..) => BinaryOp::Multiply,
                NodeOp::Div(..) => BinaryOp::Divide,
                _ => panic!("binary operator was already matched"),
            };
            match node.result_type {
                ValueType::Sig64 => {
                    let lhs = wide_input(codegen.registers[left]);
                    let rhs = wide_input(codegen.registers[right]);
                    let dst = alloc_wide(codegen);
                    (
                        ValueRegisters::Wide(dst),
                        Instruction::BinaryWide { op, dst, lhs, rhs },
                    )
                }
                ValueType::U64 => {
                    let lhs = word_input(codegen.registers[left]);
                    let rhs = word_input(codegen.registers[right]);
                    let dst = alloc_word(codegen);
                    (
                        ValueRegisters::Word(dst),
                        Instruction::BinaryWord { op, dst, lhs, rhs },
                    )
                }
                _ => panic!("stage-7G arithmetic must have wide or word result"),
            }
        }
        NodeOp::FeedbackRead { initial } => {
            let state = alloc_state(codegen);
            codegen.feedback_states[node.id.index()] = Some(state);
            match node.result_type {
                ValueType::Sig64 => {
                    let initial = const_float_value(&graph.nodes, *initial)
                        .expect("verified wide feedback initial must be constant");
                    let dst = alloc_wide(codegen);
                    (
                        ValueRegisters::Wide(dst),
                        Instruction::FeedbackWideRead {
                            dst,
                            initial,
                            state,
                        },
                    )
                }
                ValueType::U64 => {
                    let initial = const_u64_value(&graph.nodes, *initial)
                        .expect("verified word feedback initial must be constant");
                    let dst = alloc_word(codegen);
                    (
                        ValueRegisters::Word(dst),
                        Instruction::FeedbackWordRead {
                            dst,
                            initial,
                            state,
                        },
                    )
                }
                _ => panic!("stage-7G feedback must have wide or word result"),
            }
        }
        NodeOp::FeedbackWrite { state, value } => {
            let state = codegen.feedback_states[state.index()]
                .expect("verified feedback write must follow its read");
            match node.result_type {
                ValueType::Sig64 => {
                    let value = wide_input(codegen.registers[value]);
                    let dst = alloc_wide(codegen);
                    (
                        ValueRegisters::Wide(dst),
                        Instruction::FeedbackWideWrite { dst, value, state },
                    )
                }
                ValueType::U64 => {
                    let value = word_input(codegen.registers[value]);
                    let dst = alloc_word(codegen);
                    (
                        ValueRegisters::Word(dst),
                        Instruction::FeedbackWordWrite { dst, value, state },
                    )
                }
                _ => panic!("stage-7G feedback must have wide or word result"),
            }
        }
        _ => panic!("codegen received an unsupported kernel operation"),
    }
}

pub fn codegen(graph: &Graph, output_origin: NodeOrigin) -> Bytecode {
    generate(
        graph,
        output_origin,
        CodegenOptions::none(),
        RegisterCounts::default(),
        true,
        BTreeMap::new(),
    )
    .0
}

pub fn codegen_with_options(
    graph: &Graph,
    output_origin: NodeOrigin,
    options: CodegenOptions,
) -> Result<Bytecode, BytecodeVerifyError> {
    let mut bytecode = generate(
        graph,
        output_origin,
        options,
        RegisterCounts::default(),
        true,
        BTreeMap::new(),
    )
    .0;
    super::verify(&bytecode)?;
    let has_control = graph.nodes.iter().any(|node| {
        matches!(
            node.op,
            NodeOp::BoundedLoop { .. } | NodeOp::RuntimeMatch { .. }
        )
    });
    if options.buffer_reuse && !has_control {
        super::reuse::reuse_audio_registers(&mut bytecode)?;
    }
    super::verify(&bytecode)?;
    Ok(bytecode)
}
