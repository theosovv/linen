use std::{collections::BTreeMap, error::Error, fmt};

use crate::{
    Diagnostic, DiagnosticLabel, ErrorCode, SourceMap, SourceSpan,
    event::{EventDirection, EventScalarType},
    ir::{ControlId, Node, NodeOp, StateGroupId},
};

use super::{Graph, LazyRegion, NodeId, ValueType, graph::const_float_value};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum IrVerifyError {
    NodeIdMismatch {
        index: usize,
        actual: NodeId,
    },
    UnknownInput {
        node: NodeId,
        input: NodeId,
    },
    NonTopologicalInput {
        node: NodeId,
        input: NodeId,
    },
    InputTypeMismatch {
        node: NodeId,
        input: NodeId,
        expected: ValueType,
        actual: ValueType,
    },
    ResultTypeMismatch {
        node: NodeId,
        expected: ValueType,
        actual: ValueType,
    },
    NonFiniteConstant {
        node: NodeId,
    },
    InvalidNoiseSeed {
        node: NodeId,
    },
    InvalidDelay {
        node: NodeId,
    },
    InvalidFeedbackInitial {
        node: NodeId,
    },
    InvalidFeedbackState {
        node: NodeId,
        state: NodeId,
    },
    DuplicateFeedbackWrite {
        node: NodeId,
        state: NodeId,
    },
    MissingFeedbackWrite {
        read: NodeId,
    },
    InvalidFeedbackGroup {
        node: NodeId,
        group: StateGroupId,
    },
    InvalidStore {
        node: NodeId,
        store: usize,
    },
    InvalidSequence {
        node: NodeId,
        sequence: usize,
    },
    InvalidControl {
        node: NodeId,
        control: ControlId,
    },
    InvalidEvent {
        node: NodeId,
        stream: usize,
    },
    InvalidEmit {
        node: NodeId,
        call: usize,
    },
    MissingFeedbackGroupCommit {
        group: StateGroupId,
    },
    UnsupportedStereoOperation {
        node: NodeId,
    },
    EmptyRoots,
    UnknownRoot {
        root_index: usize,
        root: NodeId,
    },
    UnknownOutput(NodeId),
    OutputNotRoot(NodeId),
    OutputTypeMismatch(ValueType),
    UnreachableNode(NodeId),
    InvalidOrigin {
        node: NodeId,
        span: SourceSpan,
    },
    InvalidInlineOrigin {
        node: NodeId,
        inline_index: usize,
        span: SourceSpan,
    },
}

impl fmt::Display for IrVerifyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid signal IR: {self:?}")
    }
}

impl Error for IrVerifyError {}

fn input_type(graph: &Graph, node: &Node, input: NodeId) -> Result<ValueType, IrVerifyError> {
    let input_node = graph
        .nodes
        .get(input.index())
        .ok_or(IrVerifyError::UnknownInput {
            node: node.id,
            input,
        })?;

    if input.index() >= node.id.index() {
        return Err(IrVerifyError::NonTopologicalInput {
            node: node.id,
            input,
        });
    }

    Ok(input_node.result_type)
}

fn expect_input(
    graph: &Graph,
    node: &Node,
    input: NodeId,
    expected: ValueType,
) -> Result<(), IrVerifyError> {
    let actual = input_type(graph, node, input)?;
    if actual != expected {
        return Err(IrVerifyError::InputTypeMismatch {
            node: node.id,
            input,
            expected,
            actual,
        });
    }
    Ok(())
}

fn event_value_type(ty: EventScalarType) -> ValueType {
    match ty {
        EventScalarType::Sig => ValueType::Sig,
        EventScalarType::Sig64 => ValueType::Sig64,
        EventScalarType::U64 => ValueType::U64,
        EventScalarType::Bool => ValueType::Bool,
    }
}

fn expect_result(node: &Node, expected: ValueType) -> Result<(), IrVerifyError> {
    if node.result_type != expected {
        return Err(IrVerifyError::ResultTypeMismatch {
            node: node.id,
            expected,
            actual: node.result_type,
        });
    }
    Ok(())
}

fn expect_feedback_initial(
    graph: &Graph,
    node: &Node,
    initial: NodeId,
) -> Result<(), IrVerifyError> {
    let initial_type = input_type(graph, node, initial)?;
    match (node.result_type, initial_type) {
        (ValueType::Sig | ValueType::Sig64, ValueType::Float) => {
            let Some(initial) = const_float_value(&graph.nodes, initial) else {
                return Err(IrVerifyError::InvalidFeedbackInitial { node: node.id });
            };
            if !initial.is_finite()
                || (node.result_type == ValueType::Sig && !(initial as f32).is_finite())
            {
                return Err(IrVerifyError::InvalidFeedbackInitial { node: node.id });
            }
            Ok(())
        }
        (ValueType::U64, ValueType::U64) => {
            let initial_node = &graph.nodes[initial.index()];
            let valid = match &initial_node.op {
                NodeOp::ConstU64(_) => true,
                NodeOp::U64FromFloat(seed) => {
                    const_float_value(&graph.nodes, *seed).is_some_and(valid_noise_seed)
                }
                _ => false,
            };
            if valid {
                Ok(())
            } else {
                Err(IrVerifyError::InvalidFeedbackInitial { node: node.id })
            }
        }
        _ => Err(IrVerifyError::InvalidFeedbackInitial { node: node.id }),
    }
}

fn origin_is_valid(sources: &SourceMap, span: SourceSpan) -> bool {
    let Some(source) = sources.get(span.source()) else {
        return false;
    };
    let text = source.text();

    span.start() <= span.end()
        && span.end() <= text.len()
        && text.is_char_boundary(span.start())
        && text.is_char_boundary(span.end())
}

fn for_each_input(op: &NodeOp, mut visit: impl FnMut(NodeId)) {
    match op {
        NodeOp::ConstFloat(_) | NodeOp::ConstBool(_) | NodeOp::ConstU64(_) | NodeOp::SampleRate => {
        }
        NodeOp::LiftFloatToSig(input)
        | NodeOp::LiftFloatToSig64(input)
        | NodeOp::Wide(input)
        | NodeOp::WideU64(input)
        | NodeOp::Narrow(input)
        | NodeOp::NarrowU64(input)
        | NodeOp::U64FromFloat(input)
        | NodeOp::EnsureFinite(input)
        | NodeOp::Sin(input)
        | NodeOp::Cos(input)
        | NodeOp::Exp(input)
        | NodeOp::Abs(input)
        | NodeOp::Phase(input)
        | NodeOp::PhaseStep(input)
        | NodeOp::Neg(input)
        | NodeOp::Ensure(input)
        | NodeOp::BoundsCheck { index: input, .. }
        | NodeOp::StoreGet { index: input, .. }
        | NodeOp::FeedbackGroupRead { initial: input, .. } => visit(*input),
        NodeOp::PhaseWithReset { reset, frequency } => {
            visit(*reset);
            visit(*frequency);
        }
        NodeOp::Min(left, right)
        | NodeOp::Max(left, right)
        | NodeOp::Compare { left, right, .. }
        | NodeOp::WordBinary { left, right, .. }
        | NodeOp::Add(left, right)
        | NodeOp::Sub(left, right)
        | NodeOp::Mul(left, right)
        | NodeOp::Div(left, right)
        | NodeOp::Stereo(left, right)
        | NodeOp::FeedbackWrite {
            state: left,
            value: right,
        } => {
            visit(*left);
            visit(*right);
        }
        NodeOp::FeedbackGroupWrite { state, value, .. } => {
            visit(*state);
            visit(*value);
        }
        NodeOp::StoreSet { index, values, .. } => {
            visit(*index);
            for value in values {
                visit(*value);
            }
        }
        NodeOp::SeqWrite { values, .. } => {
            for value in values {
                visit(*value);
            }
        }
        NodeOp::SeqGet { index, .. } => visit(*index),
        NodeOp::Emit { values, .. } => {
            for value in values {
                visit(*value);
            }
        }
        NodeOp::Schedule { at, values, .. } => {
            visit(*at);
            for value in values {
                visit(*value);
            }
        }
        NodeOp::Cancel { id, .. } | NodeOp::Find { id, .. } => visit(*id),
        NodeOp::Reschedule { id, new_at, .. } => {
            visit(*id);
            visit(*new_at);
        }
        NodeOp::EventLength { .. }
        | NodeOp::EventRead { .. }
        | NodeOp::EmitResult { .. }
        | NodeOp::Clear { .. }
        | NodeOp::EventResultPayload { .. } => {}
        NodeOp::BoundedLoop {
            length,
            initial,
            body,
            ..
        } => {
            visit(*length);
            for input in initial.iter().chain(&body.roots).chain(&body.outputs) {
                visit(*input);
            }
        }
        NodeOp::RuntimeMatch { arms, .. } => {
            for arm in arms {
                if let Some(condition) = arm.condition {
                    visit(condition);
                }
                for input in arm.region.roots.iter().chain(&arm.region.outputs) {
                    visit(*input);
                }
            }
        }
        NodeOp::LoopIndex { .. }
        | NodeOp::LoopAccumulator { .. }
        | NodeOp::LoopResult { .. }
        | NodeOp::MatchResult { .. } => {}
        NodeOp::FeedbackGroupCommit {
            fields, outputs, ..
        } => {
            for input in fields.iter().chain(outputs) {
                visit(*input);
            }
        }
        NodeOp::Select {
            condition,
            when_true,
            when_false,
        } => {
            visit(*condition);
            visit(*when_true);
            visit(*when_false);
        }
        NodeOp::LazySelect {
            condition,
            when_true,
            when_false,
        } => {
            visit(*condition);
            visit(when_true.output);
            visit(when_false.output);
        }
        NodeOp::Delay { input, seconds, .. } => {
            visit(*input);
            visit(*seconds);
        }
        NodeOp::FeedbackRead { initial } => visit(*initial),
    }
}

fn flatten_region(
    region: &LazyRegion,
    nodes: &mut Vec<super::Node>,
    seen: &mut std::collections::BTreeSet<NodeId>,
) {
    for node in &region.nodes {
        flatten_node_regions(node, nodes, seen);
    }
}

fn flatten_control_region(
    region: &super::ControlRegion,
    nodes: &mut Vec<super::Node>,
    seen: &mut std::collections::BTreeSet<NodeId>,
) {
    for node in &region.nodes {
        flatten_node_regions(node, nodes, seen);
    }
}

fn flatten_node_regions(
    node: &super::Node,
    nodes: &mut Vec<super::Node>,
    seen: &mut std::collections::BTreeSet<NodeId>,
) {
    match &node.op {
        NodeOp::LazySelect {
            when_true,
            when_false,
            ..
        } => {
            flatten_region(when_true, nodes, seen);
            flatten_region(when_false, nodes, seen);
        }
        NodeOp::BoundedLoop { body, .. } => flatten_control_region(body, nodes, seen),
        NodeOp::RuntimeMatch { arms, .. } => {
            for arm in arms {
                flatten_control_region(&arm.region, nodes, seen);
            }
        }
        _ => {}
    }
    if seen.insert(node.id) {
        nodes.push(node.clone());
    }
}

fn expand_lazy_graph(graph: &Graph) -> Result<Graph, IrVerifyError> {
    let mut nodes = graph.nodes.clone();
    let mut seen = nodes.iter().map(|node| node.id).collect();
    for node in &graph.nodes {
        flatten_node_regions(node, &mut nodes, &mut seen);
    }
    if nodes.len() == graph.nodes.len() {
        return Ok(graph.clone());
    }

    nodes.sort_by_key(|node| node.id);
    let replacements: BTreeMap<_, _> = nodes
        .iter()
        .enumerate()
        .map(|(index, node)| (node.id, NodeId::new(index)))
        .collect();
    let mut remapped = Vec::with_capacity(nodes.len());
    for node in &nodes {
        let op = super::optimize::remap_op(&node.op, &mut |input| {
            replacements
                .get(&input)
                .copied()
                .ok_or(IrVerifyError::UnknownInput {
                    node: node.id,
                    input,
                })
        })?;
        remapped.push(super::Node {
            id: replacements[&node.id],
            op,
            result_type: node.result_type,
            origin: node.origin.clone(),
        });
    }
    let mut roots = Vec::with_capacity(graph.roots.len());
    for (root_index, root) in graph.roots.iter().enumerate() {
        roots.push(
            replacements
                .get(root)
                .copied()
                .ok_or(IrVerifyError::UnknownRoot {
                    root_index,
                    root: *root,
                })?,
        );
    }
    let output = replacements
        .get(&graph.output)
        .copied()
        .ok_or(IrVerifyError::UnknownOutput(graph.output))?;
    let stores = graph
        .stores
        .iter()
        .map(|store| {
            Ok(super::StoreDescriptor {
                capacity: store.capacity,
                leaves_per_element: store.leaves_per_element,
                leaf_types: store.leaf_types.clone(),
                initial: store
                    .initial
                    .iter()
                    .map(|initial| {
                        replacements
                            .get(initial)
                            .copied()
                            .ok_or(IrVerifyError::UnknownInput {
                                node: output,
                                input: *initial,
                            })
                    })
                    .collect::<Result<_, IrVerifyError>>()?,
            })
        })
        .collect::<Result<_, IrVerifyError>>()?;
    Ok(Graph {
        nodes: remapped,
        roots,
        output,
        render_samples: graph.render_samples,
        stores,
        sequences: graph.sequences.clone(),
        events: graph.events.clone(),
        event_memory_bytes: graph.event_memory_bytes,
    })
}

#[derive(Default)]
struct GroupProtocol {
    reads: Vec<(usize, NodeId)>,
    writes: Vec<(usize, NodeId, NodeId)>,
    commits: Vec<(NodeId, Vec<NodeId>, Vec<NodeId>)>,
    commit_position: Option<usize>,
}

pub(crate) fn graph_has_lazy_select(graph: &Graph) -> bool {
    graph
        .nodes
        .iter()
        .any(|node| matches!(node.op, NodeOp::LazySelect { .. }))
}

pub(crate) fn graph_has_bounded_control(graph: &Graph) -> bool {
    graph.nodes.iter().any(|node| {
        matches!(
            node.op,
            NodeOp::BoundedLoop { .. } | NodeOp::RuntimeMatch { .. }
        )
    })
}

#[derive(Clone, Copy)]
enum ControlKind {
    Loop(usize, Option<usize>),
    Match(usize),
}

fn read_only_region(region: &super::ControlRegion) -> bool {
    region.nodes.iter().all(|node| match &node.op {
        NodeOp::Phase(_)
        | NodeOp::PhaseWithReset { .. }
        | NodeOp::Delay { .. }
        | NodeOp::FeedbackRead { .. }
        | NodeOp::FeedbackWrite { .. }
        | NodeOp::FeedbackGroupRead { .. }
        | NodeOp::FeedbackGroupWrite { .. }
        | NodeOp::FeedbackGroupCommit { .. }
        | NodeOp::StoreSet { .. }
        | NodeOp::Emit { .. }
        | NodeOp::Schedule { .. }
        | NodeOp::Cancel { .. }
        | NodeOp::Reschedule { .. }
        | NodeOp::Clear { .. } => false,
        NodeOp::BoundedLoop {
            body, read_only, ..
        } => *read_only && read_only_region(body),
        NodeOp::RuntimeMatch { arms, .. } => arms.iter().all(|arm| read_only_region(&arm.region)),
        _ => true,
    })
}

pub fn verify(graph: &Graph, sources: &SourceMap) -> Result<(), IrVerifyError> {
    let expanded = expand_lazy_graph(graph)?;
    let graph = &expanded;
    for (store_index, store) in graph.stores.iter().enumerate() {
        let expected = usize::try_from(store.capacity)
            .ok()
            .and_then(|capacity| capacity.checked_mul(store.leaves_per_element));
        if store.leaves_per_element != store.leaf_types.len()
            || expected != Some(store.initial.len())
        {
            return Err(IrVerifyError::InvalidStore {
                node: graph.output,
                store: store_index,
            });
        }
        for (index, initial) in store.initial.iter().enumerate() {
            let leaf = index % store.leaves_per_element.max(1);
            let expected_type = store.leaf_types[leaf];
            if expected_type == ValueType::Bool {
                if !matches!(graph.nodes[initial.index()].op, NodeOp::ConstBool(_)) {
                    return Err(IrVerifyError::InvalidStore {
                        node: *initial,
                        store: store_index,
                    });
                }
                continue;
            }
            let verification_node = Node {
                id: NodeId::new(graph.nodes.len()),
                result_type: expected_type,
                ..graph.nodes[graph.output.index()].clone()
            };
            if expect_feedback_initial(graph, &verification_node, *initial).is_err() {
                return Err(IrVerifyError::InvalidStore {
                    node: *initial,
                    store: store_index,
                });
            }
        }
    }
    for (sequence_index, sequence) in graph.sequences.iter().enumerate() {
        if sequence.leaves_per_element != sequence.leaf_types.len()
            || sequence.leaf_types.iter().any(|ty| {
                !matches!(
                    ty,
                    ValueType::Sig | ValueType::Sig64 | ValueType::U64 | ValueType::Bool
                )
            })
        {
            return Err(IrVerifyError::InvalidSequence {
                node: graph.output,
                sequence: sequence_index,
            });
        }
    }
    let mut event_ids = BTreeMap::new();
    for (stream, descriptor) in graph.events.iter().enumerate() {
        let valid_capacity = usize::try_from(descriptor.capacity)
            .ok()
            .and_then(|capacity| capacity.checked_mul(descriptor.leaves_per_event()));
        if valid_capacity.is_none() || event_ids.insert(descriptor.id, stream).is_some() {
            return Err(IrVerifyError::InvalidEvent {
                node: graph.output,
                stream,
            });
        }
    }
    let mut controls = BTreeMap::new();
    for node in &graph.nodes {
        let (control, kind) = match &node.op {
            NodeOp::BoundedLoop {
                control,
                initial,
                event,
                ..
            } => (*control, ControlKind::Loop(initial.len(), *event)),
            NodeOp::RuntimeMatch { control, arms } => (
                *control,
                ControlKind::Match(arms.first().map_or(0, |arm| arm.region.outputs.len())),
            ),
            _ => continue,
        };
        if controls.insert(control, kind).is_some() {
            return Err(IrVerifyError::InvalidControl {
                node: node.id,
                control,
            });
        }
    }
    if controls
        .keys()
        .enumerate()
        .any(|(index, control)| control.index() != index)
    {
        let node = graph
            .nodes
            .iter()
            .find(|node| {
                matches!(
                    node.op,
                    NodeOp::BoundedLoop { .. } | NodeOp::RuntimeMatch { .. }
                )
            })
            .map_or(graph.output, |node| node.id);
        let control = controls.keys().next().copied().unwrap_or(ControlId::new(0));
        return Err(IrVerifyError::InvalidControl { node, control });
    }
    let mut feedback_writes = Vec::new();
    let mut emits = BTreeMap::new();
    let mut find_calls = BTreeMap::new();
    let mut groups: BTreeMap<StateGroupId, GroupProtocol> = BTreeMap::new();
    for (index, node) in graph.nodes.iter().enumerate() {
        let expected = NodeId::new(index);

        if node.id != expected {
            return Err(IrVerifyError::NodeIdMismatch {
                index,
                actual: node.id,
            });
        }

        match &node.op {
            NodeOp::ConstFloat(value) => {
                if !value.is_finite() {
                    return Err(IrVerifyError::NonFiniteConstant { node: node.id });
                }
                expect_result(node, ValueType::Float)?;
            }
            NodeOp::ConstBool(_) => expect_result(node, ValueType::Bool)?,
            NodeOp::ConstU64(_) => expect_result(node, ValueType::U64)?,
            NodeOp::LiftFloatToSig64(input) => {
                expect_input(graph, node, *input, ValueType::Float)?;
                expect_result(node, ValueType::Sig64)?;
            }
            NodeOp::Wide(input) => {
                expect_input(graph, node, *input, ValueType::Sig)?;
                expect_result(node, ValueType::Sig64)?;
            }
            NodeOp::WideU64(input) => {
                expect_input(graph, node, *input, ValueType::U64)?;
                expect_result(node, ValueType::Sig64)?;
            }
            NodeOp::Narrow(input) => {
                expect_input(graph, node, *input, ValueType::Sig64)?;
                expect_result(node, ValueType::Sig)?;
            }
            NodeOp::NarrowU64(input) => {
                expect_input(graph, node, *input, ValueType::U64)?;
                expect_result(node, ValueType::Sig)?;
            }
            NodeOp::U64FromFloat(seed) => {
                expect_input(graph, node, *seed, ValueType::Float)?;
                expect_result(node, ValueType::U64)?;
                let Some(value) = const_float_value(&graph.nodes, *seed) else {
                    return Err(IrVerifyError::InvalidNoiseSeed { node: node.id });
                };
                if !valid_noise_seed(value) {
                    return Err(IrVerifyError::InvalidNoiseSeed { node: node.id });
                }
            }
            NodeOp::SampleRate => expect_result(node, ValueType::Sig64)?,
            NodeOp::EnsureFinite(input) => {
                let input = input_type(graph, node, *input)?;
                if !matches!(input, ValueType::Sig | ValueType::Sig64) {
                    return Err(IrVerifyError::UnsupportedStereoOperation { node: node.id });
                }
                expect_result(node, input)?;
            }
            NodeOp::Ensure(input) => {
                expect_input(graph, node, *input, ValueType::Bool)?;
                expect_result(node, ValueType::Bool)?;
            }
            NodeOp::Sin(input) | NodeOp::Cos(input) => {
                let input = input_type(graph, node, *input)?;
                if !matches!(input, ValueType::Sig | ValueType::Sig64) {
                    return Err(IrVerifyError::UnsupportedStereoOperation { node: node.id });
                }
                expect_result(node, input)?;
            }
            NodeOp::Exp(input) | NodeOp::Abs(input) => {
                expect_input(graph, node, *input, ValueType::Sig64)?;
                expect_result(node, ValueType::Sig64)?;
            }
            NodeOp::Min(left, right) | NodeOp::Max(left, right) => {
                let left_type = input_type(graph, node, *left)?;
                if !matches!(left_type, ValueType::Sig | ValueType::Sig64) {
                    return Err(IrVerifyError::UnsupportedStereoOperation { node: node.id });
                }
                expect_input(graph, node, *right, left_type)?;
                expect_result(node, left_type)?;
            }
            NodeOp::Phase(frequency) | NodeOp::PhaseStep(frequency) => {
                expect_input(graph, node, *frequency, ValueType::Sig)?;
                expect_result(node, ValueType::Sig64)?;
            }
            NodeOp::PhaseWithReset { reset, frequency } => {
                expect_input(graph, node, *reset, ValueType::Bool)?;
                expect_input(graph, node, *frequency, ValueType::Sig)?;
                expect_result(node, ValueType::Sig64)?;
            }
            NodeOp::Select {
                condition,
                when_true,
                when_false,
            } => {
                expect_input(graph, node, *condition, ValueType::Bool)?;
                let result = input_type(graph, node, *when_true)?;
                if !matches!(
                    result,
                    ValueType::Sig | ValueType::Sig64 | ValueType::U64 | ValueType::Bool
                ) {
                    return Err(IrVerifyError::UnsupportedStereoOperation { node: node.id });
                }
                expect_input(graph, node, *when_false, result)?;
                expect_result(node, result)?;
            }
            NodeOp::LazySelect {
                condition,
                when_true,
                when_false,
            } => {
                expect_input(graph, node, *condition, ValueType::Bool)?;
                if !matches!(
                    node.result_type,
                    ValueType::Sig | ValueType::Sig64 | ValueType::U64
                ) {
                    return Err(IrVerifyError::UnsupportedStereoOperation { node: node.id });
                }
                expect_input(graph, node, when_true.output, node.result_type)?;
                expect_input(graph, node, when_false.output, node.result_type)?;
                for region in [when_true, when_false] {
                    for region_node in &region.nodes {
                        if region_node.op.optimization_class() != super::OptimizationClass::Pure {
                            return Err(IrVerifyError::UnsupportedStereoOperation {
                                node: region_node.id,
                            });
                        }
                    }
                }
            }
            NodeOp::Compare { left, right, .. } => {
                let left_type = input_type(graph, node, *left)?;
                if !matches!(
                    left_type,
                    ValueType::Sig | ValueType::Sig64 | ValueType::U64
                ) {
                    return Err(IrVerifyError::UnsupportedStereoOperation { node: node.id });
                }
                expect_input(graph, node, *right, left_type)?;
                expect_result(node, ValueType::Bool)?;
            }
            NodeOp::WordBinary { left, right, .. } => {
                expect_input(graph, node, *left, ValueType::U64)?;
                expect_input(graph, node, *right, ValueType::U64)?;
                expect_result(node, ValueType::U64)?;
            }
            NodeOp::LiftFloatToSig(input) => {
                expect_input(graph, node, *input, ValueType::Float)?;
                expect_result(node, ValueType::Sig)?;
            }
            NodeOp::Neg(input) => {
                let input_type = input_type(graph, node, *input)?;
                if matches!(
                    input_type,
                    ValueType::Stereo | ValueType::Bool | ValueType::Unit
                ) {
                    return Err(IrVerifyError::UnsupportedStereoOperation { node: node.id });
                }
                expect_result(node, input_type)?;
            }
            NodeOp::Add(left, right)
            | NodeOp::Sub(left, right)
            | NodeOp::Mul(left, right)
            | NodeOp::Div(left, right) => {
                let left_input = input_type(graph, node, *left)?;
                let right_input = input_type(graph, node, *right)?;

                if matches!(
                    left_input,
                    ValueType::Stereo | ValueType::Bool | ValueType::Unit
                ) || matches!(
                    right_input,
                    ValueType::Stereo | ValueType::Bool | ValueType::Unit
                ) || (matches!(&node.op, NodeOp::Div(..)) && left_input == ValueType::U64)
                {
                    return Err(IrVerifyError::UnsupportedStereoOperation { node: node.id });
                }
                if left_input != right_input {
                    return Err(IrVerifyError::InputTypeMismatch {
                        node: node.id,
                        input: *right,
                        expected: left_input,
                        actual: right_input,
                    });
                }
                expect_result(node, left_input)?;
            }
            NodeOp::Stereo(left, right) => {
                expect_input(graph, node, *left, ValueType::Sig)?;
                expect_input(graph, node, *right, ValueType::Sig)?;
                expect_result(node, ValueType::Stereo)?;
            }
            NodeOp::Delay {
                input,
                seconds,
                seconds_span,
                frames,
            } => {
                expect_input(graph, node, *input, ValueType::Sig)?;
                expect_input(graph, node, *seconds, ValueType::Float)?;
                expect_result(node, ValueType::Sig)?;
                let Some(seconds) = const_float_value(&graph.nodes, *seconds) else {
                    return Err(IrVerifyError::InvalidDelay { node: node.id });
                };
                if *frames == 0 || !seconds.is_finite() || seconds <= 0.0 {
                    return Err(IrVerifyError::InvalidDelay { node: node.id });
                }
                if !origin_is_valid(sources, *seconds_span) {
                    return Err(IrVerifyError::InvalidOrigin {
                        node: node.id,
                        span: *seconds_span,
                    });
                }
            }
            NodeOp::BoundsCheck { index, .. } => {
                expect_input(graph, node, *index, ValueType::U64)?;
                expect_result(node, ValueType::U64)?;
            }
            NodeOp::StoreGet { store, index, leaf } => {
                let Some(descriptor) = graph.stores.get(*store) else {
                    return Err(IrVerifyError::InvalidStore {
                        node: node.id,
                        store: *store,
                    });
                };
                expect_input(graph, node, *index, ValueType::U64)?;
                let Some(expected) = descriptor.leaf_types.get(*leaf) else {
                    return Err(IrVerifyError::InvalidStore {
                        node: node.id,
                        store: *store,
                    });
                };
                expect_result(node, *expected)?;
            }
            NodeOp::StoreSet {
                store,
                index,
                values,
            } => {
                let Some(descriptor) = graph.stores.get(*store) else {
                    return Err(IrVerifyError::InvalidStore {
                        node: node.id,
                        store: *store,
                    });
                };
                expect_input(graph, node, *index, ValueType::U64)?;
                expect_result(node, ValueType::Unit)?;
                if values.len() != descriptor.leaf_types.len()
                    || descriptor.leaves_per_element != descriptor.leaf_types.len()
                {
                    return Err(IrVerifyError::InvalidStore {
                        node: node.id,
                        store: *store,
                    });
                }
                for (value, expected) in values.iter().zip(&descriptor.leaf_types) {
                    expect_input(graph, node, *value, *expected)?;
                }
            }
            NodeOp::SeqWrite {
                sequence,
                element,
                values,
            } => {
                let Some(descriptor) = graph.sequences.get(*sequence) else {
                    return Err(IrVerifyError::InvalidSequence {
                        node: node.id,
                        sequence: *sequence,
                    });
                };
                expect_result(node, ValueType::Unit)?;
                if *element >= descriptor.capacity
                    || values.len() != descriptor.leaf_types.len()
                    || descriptor.leaves_per_element != descriptor.leaf_types.len()
                {
                    return Err(IrVerifyError::InvalidSequence {
                        node: node.id,
                        sequence: *sequence,
                    });
                }
                for (value, expected) in values.iter().zip(&descriptor.leaf_types) {
                    expect_input(graph, node, *value, *expected)?;
                }
            }
            NodeOp::SeqGet {
                sequence,
                index,
                leaf,
            } => {
                let Some(descriptor) = graph.sequences.get(*sequence) else {
                    return Err(IrVerifyError::InvalidSequence {
                        node: node.id,
                        sequence: *sequence,
                    });
                };
                expect_input(graph, node, *index, ValueType::U64)?;
                let Some(expected) = descriptor.leaf_types.get(*leaf) else {
                    return Err(IrVerifyError::InvalidSequence {
                        node: node.id,
                        sequence: *sequence,
                    });
                };
                expect_result(node, *expected)?;
            }
            NodeOp::BoundedLoop {
                control,
                length,
                initial,
                body,
                read_only,
                event,
            } => {
                expect_result(node, ValueType::Unit)?;
                expect_input(graph, node, *length, ValueType::U64)?;
                if initial.len() != body.outputs.len()
                    || (*read_only && !read_only_region(body))
                    || !matches!(controls.get(control), Some(ControlKind::Loop(..)))
                {
                    return Err(IrVerifyError::InvalidControl {
                        node: node.id,
                        control: *control,
                    });
                }
                if let Some(stream) = event {
                    if !event_ids.values().any(|candidate| candidate == stream) {
                        return Err(IrVerifyError::InvalidEvent {
                            node: node.id,
                            stream: *stream,
                        });
                    }
                    let length_node = graph
                        .nodes
                        .get(length.index())
                        .expect("length input was checked");
                    if !matches!(length_node.op, NodeOp::EventLength { stream: length_stream } if length_stream == *stream)
                    {
                        return Err(IrVerifyError::InvalidEvent {
                            node: node.id,
                            stream: *stream,
                        });
                    }
                }
                for (initial, output) in initial.iter().zip(&body.outputs) {
                    let ty = input_type(graph, node, *initial)?;
                    expect_input(graph, node, *output, ty)?;
                }
                for root in &body.roots {
                    input_type(graph, node, *root)?;
                }
            }
            NodeOp::EventLength { stream } => {
                expect_result(node, ValueType::U64)?;
                if !event_ids.values().any(|candidate| candidate == stream) {
                    return Err(IrVerifyError::InvalidEvent {
                        node: node.id,
                        stream: *stream,
                    });
                }
            }
            NodeOp::EventRead { control, leaf } => {
                let Some(ControlKind::Loop(_, Some(stream))) = controls.get(control) else {
                    return Err(IrVerifyError::InvalidControl {
                        node: node.id,
                        control: *control,
                    });
                };
                let descriptor = &graph.events[*stream];
                let expected = descriptor.leaf_types().nth(*leaf).map(event_value_type);
                if expected != Some(node.result_type) {
                    return Err(IrVerifyError::InvalidEvent {
                        node: node.id,
                        stream: *stream,
                    });
                }
            }
            NodeOp::Emit {
                call,
                stream,
                values,
            } => {
                expect_result(node, ValueType::Unit)?;
                let Some(descriptor) = graph.events.get(*stream) else {
                    return Err(IrVerifyError::InvalidEvent {
                        node: node.id,
                        stream: *stream,
                    });
                };
                if values.len() != descriptor.payload_leaves.len()
                    || emits.insert(*call, node.id).is_some()
                {
                    return Err(IrVerifyError::InvalidEmit {
                        node: node.id,
                        call: *call,
                    });
                }
                for (value, ty) in values.iter().zip(&descriptor.payload_leaves) {
                    expect_input(graph, node, *value, event_value_type(*ty))?;
                }
            }
            NodeOp::EmitResult { call, leaf } => {
                expect_result(node, ValueType::U64)?;
                if *leaf >= crate::event::EVENT_RESULT_LEAVES || !emits.contains_key(call) {
                    return Err(IrVerifyError::InvalidEmit {
                        node: node.id,
                        call: *call,
                    });
                }
            }
            NodeOp::Schedule {
                call,
                scheduler,
                at,
                values,
            } => {
                expect_result(node, ValueType::Unit)?;
                expect_input(graph, node, *at, ValueType::U64)?;
                let Some(descriptor) = graph.events.get(*scheduler) else {
                    return Err(IrVerifyError::InvalidEvent {
                        node: node.id,
                        stream: *scheduler,
                    });
                };
                if descriptor.direction != EventDirection::Scheduler
                    || values.len() != descriptor.payload_leaves.len()
                    || emits.insert(*call, node.id).is_some()
                {
                    return Err(IrVerifyError::InvalidEmit {
                        node: node.id,
                        call: *call,
                    });
                }
                for (value, ty) in values.iter().zip(&descriptor.payload_leaves) {
                    expect_input(graph, node, *value, event_value_type(*ty))?;
                }
            }
            NodeOp::Cancel { scheduler, id } => {
                expect_result(node, ValueType::Bool)?;
                expect_input(graph, node, *id, ValueType::U64)?;
                if graph
                    .events
                    .get(*scheduler)
                    .is_none_or(|descriptor| descriptor.direction != EventDirection::Scheduler)
                {
                    return Err(IrVerifyError::InvalidEvent {
                        node: node.id,
                        stream: *scheduler,
                    });
                }
            }
            NodeOp::Reschedule {
                call,
                scheduler,
                id,
                new_at,
            } => {
                expect_result(node, ValueType::Unit)?;
                expect_input(graph, node, *id, ValueType::U64)?;
                expect_input(graph, node, *new_at, ValueType::U64)?;
                if graph
                    .events
                    .get(*scheduler)
                    .is_none_or(|descriptor| descriptor.direction != EventDirection::Scheduler)
                    || emits.insert(*call, node.id).is_some()
                {
                    return Err(IrVerifyError::InvalidEmit {
                        node: node.id,
                        call: *call,
                    });
                }
            }
            NodeOp::Find {
                call,
                scheduler,
                id,
            } => {
                expect_result(node, ValueType::Unit)?;
                expect_input(graph, node, *id, ValueType::U64)?;
                if graph
                    .events
                    .get(*scheduler)
                    .is_none_or(|descriptor| descriptor.direction != EventDirection::Scheduler)
                    || emits.insert(*call, node.id).is_some()
                {
                    return Err(IrVerifyError::InvalidEmit {
                        node: node.id,
                        call: *call,
                    });
                }
                find_calls.insert(*call, *scheduler);
            }
            NodeOp::Clear { scheduler } => {
                expect_result(node, ValueType::U64)?;
                if graph
                    .events
                    .get(*scheduler)
                    .is_none_or(|descriptor| descriptor.direction != EventDirection::Scheduler)
                {
                    return Err(IrVerifyError::InvalidEvent {
                        node: node.id,
                        stream: *scheduler,
                    });
                }
            }
            NodeOp::EventResultPayload { call, leaf } => {
                let Some(scheduler) = find_calls.get(call).copied() else {
                    return Err(IrVerifyError::InvalidEmit {
                        node: node.id,
                        call: *call,
                    });
                };
                let expected = graph.events[scheduler]
                    .payload_leaves
                    .get(*leaf)
                    .copied()
                    .map(event_value_type);
                if expected != Some(node.result_type) {
                    return Err(IrVerifyError::InvalidEmit {
                        node: node.id,
                        call: *call,
                    });
                }
            }
            NodeOp::LoopIndex { control } => {
                expect_result(node, ValueType::U64)?;
                if !matches!(controls.get(control), Some(ControlKind::Loop(..))) {
                    return Err(IrVerifyError::InvalidControl {
                        node: node.id,
                        control: *control,
                    });
                }
            }
            NodeOp::LoopAccumulator { control, leaf } | NodeOp::LoopResult { control, leaf } => {
                if !matches!(
                    node.result_type,
                    ValueType::Sig | ValueType::Sig64 | ValueType::U64 | ValueType::Bool
                ) || !matches!(controls.get(control), Some(ControlKind::Loop(count, _)) if leaf < count)
                {
                    return Err(IrVerifyError::InvalidControl {
                        node: node.id,
                        control: *control,
                    });
                }
            }
            NodeOp::RuntimeMatch { control, arms } => {
                expect_result(node, ValueType::Unit)?;
                let Some(first) = arms.first() else {
                    return Err(IrVerifyError::InvalidControl {
                        node: node.id,
                        control: *control,
                    });
                };
                if !matches!(controls.get(control), Some(ControlKind::Match(_))) {
                    return Err(IrVerifyError::InvalidControl {
                        node: node.id,
                        control: *control,
                    });
                }
                let mut result_types = Vec::new();
                for output in &first.region.outputs {
                    result_types.push(input_type(graph, node, *output)?);
                }
                for arm in arms {
                    if let Some(condition) = arm.condition {
                        expect_input(graph, node, condition, ValueType::Bool)?;
                    }
                    if arm.region.outputs.len() != result_types.len() {
                        return Err(IrVerifyError::InvalidControl {
                            node: node.id,
                            control: *control,
                        });
                    }
                    for (output, expected) in arm.region.outputs.iter().zip(&result_types) {
                        expect_input(graph, node, *output, *expected)?;
                    }
                    for root in &arm.region.roots {
                        input_type(graph, node, *root)?;
                    }
                }
            }
            NodeOp::MatchResult { control, leaf } => {
                if !matches!(
                    node.result_type,
                    ValueType::Sig | ValueType::Sig64 | ValueType::U64 | ValueType::Bool
                ) || !matches!(controls.get(control), Some(ControlKind::Match(count)) if leaf < count)
                {
                    return Err(IrVerifyError::InvalidControl {
                        node: node.id,
                        control: *control,
                    });
                }
            }
            NodeOp::FeedbackRead { initial } => {
                expect_feedback_initial(graph, node, *initial)?;
            }
            NodeOp::FeedbackWrite { state, value } => {
                let state_type = input_type(graph, node, *state)?;
                expect_input(graph, node, *value, state_type)?;
                expect_result(node, state_type)?;
                let state_node = &graph.nodes[state.index()];
                if !matches!(state_node.op, NodeOp::FeedbackRead { .. }) {
                    return Err(IrVerifyError::InvalidFeedbackState {
                        node: node.id,
                        state: *state,
                    });
                }
                if feedback_writes.contains(&state.index()) {
                    return Err(IrVerifyError::DuplicateFeedbackWrite {
                        node: node.id,
                        state: *state,
                    });
                }
                feedback_writes.push(state.index());
            }
            NodeOp::FeedbackGroupRead {
                group,
                field,
                initial,
            } => {
                let protocol = groups.entry(*group).or_default();
                if protocol.commit_position.is_some() {
                    return Err(IrVerifyError::InvalidFeedbackGroup {
                        node: node.id,
                        group: *group,
                    });
                }
                if !matches!(
                    node.result_type,
                    ValueType::Sig | ValueType::Sig64 | ValueType::U64
                ) {
                    return Err(IrVerifyError::InvalidFeedbackGroup {
                        node: node.id,
                        group: *group,
                    });
                }
                expect_feedback_initial(graph, node, *initial)?;
                protocol.reads.push((*field, node.id));
            }
            NodeOp::FeedbackGroupWrite {
                group,
                field,
                state,
                value,
            } => {
                let protocol = groups.entry(*group).or_default();
                if protocol.commit_position.is_some() {
                    return Err(IrVerifyError::InvalidFeedbackGroup {
                        node: node.id,
                        group: *group,
                    });
                }
                let state_type = input_type(graph, node, *state)?;
                expect_input(graph, node, *value, state_type)?;
                expect_result(node, state_type)?;
                let NodeOp::FeedbackGroupRead {
                    group: read_group,
                    field: read_field,
                    ..
                } = &graph.nodes[state.index()].op
                else {
                    return Err(IrVerifyError::InvalidFeedbackGroup {
                        node: node.id,
                        group: *group,
                    });
                };
                if read_group != group || read_field != field {
                    return Err(IrVerifyError::InvalidFeedbackGroup {
                        node: node.id,
                        group: *group,
                    });
                }
                protocol.writes.push((*field, node.id, *state));
            }
            NodeOp::FeedbackGroupCommit {
                group,
                fields,
                outputs,
            } => {
                let protocol = groups.entry(*group).or_default();
                if protocol.commit_position.is_some() || fields.is_empty() || outputs.is_empty() {
                    return Err(IrVerifyError::InvalidFeedbackGroup {
                        node: node.id,
                        group: *group,
                    });
                }
                expect_result(node, ValueType::Unit)?;
                for field in fields {
                    input_type(graph, node, *field)?;
                }
                for output in outputs {
                    let output_type = input_type(graph, node, *output)?;
                    if !matches!(
                        output_type,
                        ValueType::Sig
                            | ValueType::Sig64
                            | ValueType::U64
                            | ValueType::Bool
                            | ValueType::Stereo
                    ) {
                        return Err(IrVerifyError::InvalidFeedbackGroup {
                            node: node.id,
                            group: *group,
                        });
                    }
                }
                protocol
                    .commits
                    .push((node.id, fields.clone(), outputs.clone()));
                protocol.commit_position = Some(index);
            }
        }

        if !origin_is_valid(sources, node.origin.primary) {
            return Err(IrVerifyError::InvalidOrigin {
                node: node.id,
                span: node.origin.primary,
            });
        }

        for (inline_index, call) in node.origin.inlined_from.iter().enumerate() {
            if !origin_is_valid(sources, call.call_span) {
                return Err(IrVerifyError::InvalidInlineOrigin {
                    node: node.id,
                    inline_index,
                    span: call.call_span,
                });
            }
        }
    }

    for (expected, (group, protocol)) in groups.iter().enumerate() {
        let error_node = protocol
            .commits
            .first()
            .map(|(node, _, _)| *node)
            .or_else(|| protocol.reads.first().map(|(_, node)| *node))
            .or_else(|| protocol.writes.first().map(|(_, node, _)| *node))
            .expect("a group protocol must contain an operation");
        if group.index() != expected {
            return Err(IrVerifyError::InvalidFeedbackGroup {
                node: error_node,
                group: *group,
            });
        }
        let Some((commit, fields, _)) = protocol.commits.first() else {
            return Err(IrVerifyError::MissingFeedbackGroupCommit { group: *group });
        };
        if protocol.commits.len() != 1 {
            return Err(IrVerifyError::InvalidFeedbackGroup {
                node: protocol.commits[1].0,
                group: *group,
            });
        }
        if protocol.reads.is_empty()
            || protocol.reads.len() != protocol.writes.len()
            || protocol.reads.len() != fields.len()
        {
            return Err(IrVerifyError::InvalidFeedbackGroup {
                node: *commit,
                group: *group,
            });
        }
        for (field, (read_field, read)) in protocol.reads.iter().copied().enumerate() {
            let (write_field, write, state) = protocol.writes[field];
            if read_field != field
                || write_field != field
                || fields[field] != write
                || state != read
            {
                return Err(IrVerifyError::InvalidFeedbackGroup {
                    node: *commit,
                    group: *group,
                });
            }
        }
    }

    for node in &graph.nodes {
        if matches!(node.op, NodeOp::FeedbackRead { .. })
            && !feedback_writes.contains(&node.id.index())
        {
            return Err(IrVerifyError::MissingFeedbackWrite { read: node.id });
        }
    }

    if graph.roots.is_empty() {
        return Err(IrVerifyError::EmptyRoots);
    }

    for (root_index, &root) in graph.roots.iter().enumerate() {
        if root.index() >= graph.nodes.len() {
            return Err(IrVerifyError::UnknownRoot { root_index, root });
        }
    }

    let output_node = graph
        .nodes
        .get(graph.output.index())
        .ok_or(IrVerifyError::UnknownOutput(graph.output))?;

    if !graph.roots.contains(&graph.output) {
        return Err(IrVerifyError::OutputNotRoot(graph.output));
    }

    if !matches!(output_node.result_type, ValueType::Sig | ValueType::Stereo) {
        return Err(IrVerifyError::OutputTypeMismatch(output_node.result_type));
    }

    let mut reachable = vec![false; graph.nodes.len()];

    for &root in &graph.roots {
        reachable[root.index()] = true;
    }

    for node in graph.nodes.iter().rev() {
        if !reachable[node.id.index()] {
            continue;
        }

        for_each_input(&node.op, |input| {
            reachable[input.index()] = true;
        });
    }

    for node in &graph.nodes {
        if !reachable[node.id.index()] {
            return Err(IrVerifyError::UnreachableNode(node.id));
        }
    }

    Ok(())
}

pub fn verify_delay_budget(graph: &Graph, limit: usize) -> Result<(), Diagnostic> {
    fn visit(nodes: &[Node], remaining: &mut usize, limit: usize) -> Result<(), Diagnostic> {
        for node in nodes {
            if let NodeOp::Delay {
                frames,
                seconds_span,
                ..
            } = &node.op
            {
                let Some(bytes) = frames.checked_mul(size_of::<f32>()) else {
                    let diagnostic = delay_buffer_overflow(*seconds_span);
                    return Err(with_delay_origins(diagnostic, node));
                };

                if bytes > *remaining {
                    let diagnostic = delay_budget_exceeded(*seconds_span, bytes, *remaining, limit);
                    return Err(with_delay_origins(diagnostic, node));
                }

                *remaining -= bytes;
            }
            match &node.op {
                NodeOp::LazySelect {
                    when_true,
                    when_false,
                    ..
                } => {
                    visit(&when_true.nodes, remaining, limit)?;
                    visit(&when_false.nodes, remaining, limit)?;
                }
                NodeOp::BoundedLoop { body, .. } => visit(&body.nodes, remaining, limit)?,
                NodeOp::RuntimeMatch { arms, .. } => {
                    for arm in arms {
                        visit(&arm.region.nodes, remaining, limit)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    let mut remaining = limit;
    visit(&graph.nodes, &mut remaining, limit)
}

fn delay_buffer_overflow(span: SourceSpan) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::RenderOverflow,
        "delay buffer size overflows usize",
        DiagnosticLabel::new(
            span,
            "delay frame count multiplied by f32 size exceeds supported range",
        ),
    )
}

fn delay_budget_exceeded(
    span: SourceSpan,
    bytes: usize,
    remaining: usize,
    limit: usize,
) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::DelayMemoryLimit,
        "total delay buffer memory limit exceeded",
        DiagnosticLabel::new(
            span,
            format!(
                "this delay requires {bytes} bytes, but only {remaining} bytes remain within the {limit}-byte budget"
            ),
        ),
    )
}

fn with_delay_origins(mut diagnostic: Diagnostic, node: &Node) -> Diagnostic {
    for call in &node.origin.inlined_from {
        diagnostic = diagnostic.with_secondary(DiagnosticLabel::new(
            call.call_span,
            "inlined from this function call",
        ));
    }

    diagnostic
}

fn valid_noise_seed(value: f64) -> bool {
    value.is_finite() && (0.0..=9_007_199_254_740_991.0).contains(&value) && value.fract() == 0.0
}
