use std::collections::BTreeMap;

use crate::{
    SourceMap,
    ir::{Graph, IrVerifyError, Node, NodeId, NodeOp, OptimizationClass, ValueType},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IrOptimizationConfig {
    pub constant_folding: bool,
    pub common_subexpression_elimination: bool,
}

impl IrOptimizationConfig {
    pub const fn none() -> Self {
        Self {
            constant_folding: false,
            common_subexpression_elimination: false,
        }
    }

    pub const fn baseline() -> Self {
        Self {
            constant_folding: true,
            common_subexpression_elimination: true,
        }
    }
}

impl Default for IrOptimizationConfig {
    fn default() -> Self {
        Self::baseline()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rate {
    Constant,
    Audio,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum PureKey {
    ConstFloat(u64),
    Lift(ValueType, NodeId),
    Neg(ValueType, NodeId),
    Add(ValueType, NodeId, NodeId),
    Sub(ValueType, NodeId, NodeId),
    Mul(ValueType, NodeId, NodeId),
    Div(ValueType, NodeId, NodeId),
    Stereo(ValueType, NodeId, NodeId),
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
        | NodeOp::Ensure(input)
        | NodeOp::Sin(input)
        | NodeOp::Cos(input)
        | NodeOp::Exp(input)
        | NodeOp::Abs(input)
        | NodeOp::Phase(input)
        | NodeOp::PhaseStep(input)
        | NodeOp::Neg(input)
        | NodeOp::FeedbackRead { initial: input }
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
    }
}

fn remap_control_region(
    region: &super::ControlRegion,
    remap: &mut dyn FnMut(NodeId) -> Result<NodeId, IrVerifyError>,
) -> Result<super::ControlRegion, IrVerifyError> {
    let mut nodes = Vec::with_capacity(region.nodes.len());
    for node in &region.nodes {
        nodes.push(Node {
            id: remap(node.id)?,
            op: remap_op(&node.op, &mut *remap)?,
            result_type: node.result_type,
            origin: node.origin.clone(),
        });
    }
    Ok(super::ControlRegion {
        nodes,
        roots: region
            .roots
            .iter()
            .map(|root| remap(*root))
            .collect::<Result<_, _>>()?,
        outputs: region
            .outputs
            .iter()
            .map(|output| remap(*output))
            .collect::<Result<_, _>>()?,
    })
}

pub(crate) fn remap_op(
    op: &NodeOp,
    mut remap: impl FnMut(NodeId) -> Result<NodeId, IrVerifyError>,
) -> Result<NodeOp, IrVerifyError> {
    let remapped = match op {
        NodeOp::ConstFloat(value) => NodeOp::ConstFloat(*value),
        NodeOp::ConstBool(value) => NodeOp::ConstBool(*value),
        NodeOp::ConstU64(value) => NodeOp::ConstU64(*value),
        NodeOp::LiftFloatToSig(input) => NodeOp::LiftFloatToSig(remap(*input)?),
        NodeOp::LiftFloatToSig64(input) => NodeOp::LiftFloatToSig64(remap(*input)?),
        NodeOp::Wide(input) => NodeOp::Wide(remap(*input)?),
        NodeOp::WideU64(input) => NodeOp::WideU64(remap(*input)?),
        NodeOp::Narrow(input) => NodeOp::Narrow(remap(*input)?),
        NodeOp::NarrowU64(input) => NodeOp::NarrowU64(remap(*input)?),
        NodeOp::U64FromFloat(input) => NodeOp::U64FromFloat(remap(*input)?),
        NodeOp::SampleRate => NodeOp::SampleRate,
        NodeOp::EnsureFinite(input) => NodeOp::EnsureFinite(remap(*input)?),
        NodeOp::Ensure(input) => NodeOp::Ensure(remap(*input)?),
        NodeOp::Sin(input) => NodeOp::Sin(remap(*input)?),
        NodeOp::Cos(input) => NodeOp::Cos(remap(*input)?),
        NodeOp::Exp(input) => NodeOp::Exp(remap(*input)?),
        NodeOp::Abs(input) => NodeOp::Abs(remap(*input)?),
        NodeOp::Min(left, right) => NodeOp::Min(remap(*left)?, remap(*right)?),
        NodeOp::Max(left, right) => NodeOp::Max(remap(*left)?, remap(*right)?),
        NodeOp::Phase(input) => NodeOp::Phase(remap(*input)?),
        NodeOp::PhaseWithReset { reset, frequency } => NodeOp::PhaseWithReset {
            reset: remap(*reset)?,
            frequency: remap(*frequency)?,
        },
        NodeOp::PhaseStep(input) => NodeOp::PhaseStep(remap(*input)?),
        NodeOp::Select {
            condition,
            when_true,
            when_false,
        } => NodeOp::Select {
            condition: remap(*condition)?,
            when_true: remap(*when_true)?,
            when_false: remap(*when_false)?,
        },
        NodeOp::LazySelect {
            condition,
            when_true,
            when_false,
        } => NodeOp::LazySelect {
            condition: remap(*condition)?,
            when_true: super::lower::remap_lazy_region(when_true, &mut remap)?,
            when_false: super::lower::remap_lazy_region(when_false, &mut remap)?,
        },
        NodeOp::Compare {
            operator,
            left,
            right,
        } => NodeOp::Compare {
            operator: *operator,
            left: remap(*left)?,
            right: remap(*right)?,
        },
        NodeOp::WordBinary {
            operator,
            left,
            right,
        } => NodeOp::WordBinary {
            operator: *operator,
            left: remap(*left)?,
            right: remap(*right)?,
        },
        NodeOp::Neg(input) => NodeOp::Neg(remap(*input)?),
        NodeOp::Add(left, right) => NodeOp::Add(remap(*left)?, remap(*right)?),
        NodeOp::Sub(left, right) => NodeOp::Sub(remap(*left)?, remap(*right)?),
        NodeOp::Mul(left, right) => NodeOp::Mul(remap(*left)?, remap(*right)?),
        NodeOp::Div(left, right) => NodeOp::Div(remap(*left)?, remap(*right)?),
        NodeOp::Stereo(left, right) => NodeOp::Stereo(remap(*left)?, remap(*right)?),
        NodeOp::Delay {
            input,
            seconds,
            seconds_span,
            frames,
        } => NodeOp::Delay {
            input: remap(*input)?,
            seconds: remap(*seconds)?,
            seconds_span: *seconds_span,
            frames: *frames,
        },
        NodeOp::FeedbackRead { initial } => NodeOp::FeedbackRead {
            initial: remap(*initial)?,
        },
        NodeOp::FeedbackWrite { state, value } => NodeOp::FeedbackWrite {
            state: remap(*state)?,
            value: remap(*value)?,
        },
        NodeOp::FeedbackGroupRead {
            group,
            field,
            initial,
        } => NodeOp::FeedbackGroupRead {
            group: *group,
            field: *field,
            initial: remap(*initial)?,
        },
        NodeOp::FeedbackGroupWrite {
            group,
            field,
            state,
            value,
        } => NodeOp::FeedbackGroupWrite {
            group: *group,
            field: *field,
            state: remap(*state)?,
            value: remap(*value)?,
        },
        NodeOp::BoundsCheck {
            index,
            store,
            capacity,
        } => NodeOp::BoundsCheck {
            index: remap(*index)?,
            store: *store,
            capacity: *capacity,
        },
        NodeOp::StoreGet { store, index, leaf } => NodeOp::StoreGet {
            store: *store,
            index: remap(*index)?,
            leaf: *leaf,
        },
        NodeOp::StoreSet {
            store,
            index,
            values,
        } => NodeOp::StoreSet {
            store: *store,
            index: remap(*index)?,
            values: values
                .iter()
                .map(|value| remap(*value))
                .collect::<Result<_, _>>()?,
        },
        NodeOp::SeqWrite {
            sequence,
            element,
            values,
        } => NodeOp::SeqWrite {
            sequence: *sequence,
            element: *element,
            values: values
                .iter()
                .map(|value| remap(*value))
                .collect::<Result<_, _>>()?,
        },
        NodeOp::SeqGet {
            sequence,
            index,
            leaf,
        } => NodeOp::SeqGet {
            sequence: *sequence,
            index: remap(*index)?,
            leaf: *leaf,
        },
        NodeOp::BoundedLoop {
            control,
            length,
            initial,
            body,
            read_only,
            event,
        } => NodeOp::BoundedLoop {
            control: *control,
            length: remap(*length)?,
            initial: initial
                .iter()
                .map(|initial| remap(*initial))
                .collect::<Result<_, _>>()?,
            body: remap_control_region(body, &mut remap)?,
            read_only: *read_only,
            event: *event,
        },
        NodeOp::EventLength { stream } => NodeOp::EventLength { stream: *stream },
        NodeOp::EventRead { control, leaf } => NodeOp::EventRead {
            control: *control,
            leaf: *leaf,
        },
        NodeOp::Emit {
            call,
            stream,
            values,
        } => NodeOp::Emit {
            call: *call,
            stream: *stream,
            values: values
                .iter()
                .map(|value| remap(*value))
                .collect::<Result<_, _>>()?,
        },
        NodeOp::EmitResult { call, leaf } => NodeOp::EmitResult {
            call: *call,
            leaf: *leaf,
        },
        NodeOp::Schedule {
            call,
            scheduler,
            at,
            values,
        } => NodeOp::Schedule {
            call: *call,
            scheduler: *scheduler,
            at: remap(*at)?,
            values: values
                .iter()
                .map(|value| remap(*value))
                .collect::<Result<_, _>>()?,
        },
        NodeOp::Cancel { scheduler, id } => NodeOp::Cancel {
            scheduler: *scheduler,
            id: remap(*id)?,
        },
        NodeOp::Reschedule {
            call,
            scheduler,
            id,
            new_at,
        } => NodeOp::Reschedule {
            call: *call,
            scheduler: *scheduler,
            id: remap(*id)?,
            new_at: remap(*new_at)?,
        },
        NodeOp::Find {
            call,
            scheduler,
            id,
        } => NodeOp::Find {
            call: *call,
            scheduler: *scheduler,
            id: remap(*id)?,
        },
        NodeOp::Clear { scheduler } => NodeOp::Clear {
            scheduler: *scheduler,
        },
        NodeOp::EventResultPayload { call, leaf } => NodeOp::EventResultPayload {
            call: *call,
            leaf: *leaf,
        },
        NodeOp::LoopIndex { control } => NodeOp::LoopIndex { control: *control },
        NodeOp::LoopAccumulator { control, leaf } => NodeOp::LoopAccumulator {
            control: *control,
            leaf: *leaf,
        },
        NodeOp::LoopResult { control, leaf } => NodeOp::LoopResult {
            control: *control,
            leaf: *leaf,
        },
        NodeOp::RuntimeMatch { control, arms } => NodeOp::RuntimeMatch {
            control: *control,
            arms: arms
                .iter()
                .map(|arm| {
                    Ok(super::RuntimeMatchArm {
                        condition: arm.condition.map(&mut remap).transpose()?,
                        region: remap_control_region(&arm.region, &mut remap)?,
                    })
                })
                .collect::<Result<_, IrVerifyError>>()?,
        },
        NodeOp::MatchResult { control, leaf } => NodeOp::MatchResult {
            control: *control,
            leaf: *leaf,
        },
        NodeOp::FeedbackGroupCommit {
            group,
            fields,
            outputs,
        } => NodeOp::FeedbackGroupCommit {
            group: *group,
            fields: fields
                .iter()
                .map(|field| remap(*field))
                .collect::<Result<_, _>>()?,
            outputs: outputs
                .iter()
                .map(|output| remap(*output))
                .collect::<Result<_, _>>()?,
        },
    };
    Ok(remapped)
}

fn compact(graph: Graph) -> Result<Graph, IrVerifyError> {
    let mut reachable = vec![false; graph.nodes.len()];
    for &root in &graph.roots {
        reachable[root.index()] = true;
    }
    for node in graph.nodes.iter().rev() {
        if reachable[node.id.index()] {
            for_each_input(&node.op, |input| reachable[input.index()] = true);
        }
    }
    for node in &graph.nodes {
        if !reachable[node.id.index()] && node.op.optimization_class() != OptimizationClass::Pure {
            return Err(IrVerifyError::UnreachableNode(node.id));
        }
    }

    let mut replacements = vec![None; graph.nodes.len()];
    let mut nodes = Vec::new();
    for node in &graph.nodes {
        if !reachable[node.id.index()] {
            continue;
        }
        let id = NodeId::new(nodes.len());
        replacements[node.id.index()] = Some(id);
        let op = remap_op(&node.op, |input| {
            replacements[input.index()].ok_or(IrVerifyError::UnknownInput {
                node: node.id,
                input,
            })
        })?;
        nodes.push(Node {
            id,
            op,
            result_type: node.result_type,
            origin: node.origin.clone(),
        });
    }

    let mut roots = Vec::with_capacity(graph.roots.len());
    for (root_index, root) in graph.roots.into_iter().enumerate() {
        roots.push(
            replacements[root.index()].ok_or(IrVerifyError::UnknownRoot { root_index, root })?,
        );
    }
    let output =
        replacements[graph.output.index()].ok_or(IrVerifyError::UnknownOutput(graph.output))?;
    let stores = graph
        .stores
        .into_iter()
        .map(|store| {
            Ok(super::StoreDescriptor {
                capacity: store.capacity,
                leaves_per_element: store.leaves_per_element,
                leaf_types: store.leaf_types,
                initial: store
                    .initial
                    .into_iter()
                    .map(|initial| {
                        replacements[initial.index()].ok_or(IrVerifyError::UnknownInput {
                            node: output,
                            input: initial,
                        })
                    })
                    .collect::<Result<_, IrVerifyError>>()?,
            })
        })
        .collect::<Result<_, IrVerifyError>>()?;

    Ok(Graph {
        nodes,
        roots,
        output,
        render_samples: graph.render_samples,
        stores,
        sequences: graph.sequences,
        events: graph.events,
        event_memory_bytes: graph.event_memory_bytes,
    })
}

fn constant_input(nodes: &[Node], id: NodeId) -> Option<f64> {
    match &nodes[id.index()].op {
        NodeOp::ConstFloat(value) => Some(*value),
        _ => None,
    }
}

fn folded_value(nodes: &[Node], node: &Node) -> Option<f64> {
    if node.result_type != ValueType::Float {
        return None;
    }
    let value = match &node.op {
        NodeOp::Neg(input) => -constant_input(nodes, *input)?,
        NodeOp::Add(left, right) => constant_input(nodes, *left)? + constant_input(nodes, *right)?,
        NodeOp::Sub(left, right) => constant_input(nodes, *left)? - constant_input(nodes, *right)?,
        NodeOp::Mul(left, right) => constant_input(nodes, *left)? * constant_input(nodes, *right)?,
        NodeOp::Div(left, right) => constant_input(nodes, *left)? / constant_input(nodes, *right)?,
        _ => return None,
    };
    value.is_finite().then_some(value)
}

fn fold_constants(mut graph: Graph) -> Result<Graph, IrVerifyError> {
    for index in 0..graph.nodes.len() {
        let value = folded_value(&graph.nodes, &graph.nodes[index]);
        if let Some(value) = value {
            graph.nodes[index].op = NodeOp::ConstFloat(value);
        }
    }
    compact(graph)
}

fn pure_key(node: &Node, replacements: &[NodeId]) -> Option<PureKey> {
    let input = |id: NodeId| replacements[id.index()];
    let ty = node.result_type;
    match &node.op {
        NodeOp::ConstFloat(value) => Some(PureKey::ConstFloat(value.to_bits())),
        NodeOp::LiftFloatToSig(input_id) => Some(PureKey::Lift(ty, input(*input_id))),
        NodeOp::Neg(input_id) => Some(PureKey::Neg(ty, input(*input_id))),
        NodeOp::Add(left, right) => Some(PureKey::Add(ty, input(*left), input(*right))),
        NodeOp::Sub(left, right) => Some(PureKey::Sub(ty, input(*left), input(*right))),
        NodeOp::Mul(left, right) => Some(PureKey::Mul(ty, input(*left), input(*right))),
        NodeOp::Div(left, right) => Some(PureKey::Div(ty, input(*left), input(*right))),
        NodeOp::Stereo(left, right) => Some(PureKey::Stereo(ty, input(*left), input(*right))),
        _ => None,
    }
}

fn eliminate_common_subexpressions(graph: Graph) -> Result<Graph, IrVerifyError> {
    let mut representatives = BTreeMap::new();
    let mut replacements: Vec<_> = graph.nodes.iter().map(|node| node.id).collect();

    for node in &graph.nodes {
        let Some(key) = pure_key(node, &replacements) else {
            continue;
        };
        if let Some(representative) = representatives.get(&key) {
            replacements[node.id.index()] = *representative;
        } else {
            representatives.insert(key, node.id);
        }
    }

    let mut nodes = Vec::new();
    for node in &graph.nodes {
        let op = remap_op(&node.op, |input| Ok(replacements[input.index()]))?;
        nodes.push(Node { op, ..node.clone() });
    }
    let roots = graph
        .roots
        .iter()
        .map(|root| replacements[root.index()])
        .collect();
    let output = replacements[graph.output.index()];
    let stores = graph
        .stores
        .iter()
        .map(|store| super::StoreDescriptor {
            capacity: store.capacity,
            leaves_per_element: store.leaves_per_element,
            leaf_types: store.leaf_types.clone(),
            initial: store
                .initial
                .iter()
                .map(|initial| replacements[initial.index()])
                .collect(),
        })
        .collect();

    compact(Graph {
        nodes,
        roots,
        output,
        render_samples: graph.render_samples,
        stores,
        sequences: graph.sequences,
        events: graph.events,
        event_memory_bytes: graph.event_memory_bytes,
    })
}

pub fn optimize(
    graph: &Graph,
    sources: &SourceMap,
    config: IrOptimizationConfig,
) -> Result<Graph, IrVerifyError> {
    super::verify(graph, sources)?;
    if super::verify::graph_has_lazy_select(graph)
        || super::verify::graph_has_bounded_control(graph)
    {
        return Ok(graph.clone());
    }
    let mut optimized = graph.clone();
    if config.constant_folding {
        optimized = fold_constants(optimized)?;
        super::verify(&optimized, sources)?;
    }
    if config.common_subexpression_elimination {
        optimized = eliminate_common_subexpressions(optimized)?;
        super::verify(&optimized, sources)?;
    }
    Ok(optimized)
}

pub fn constant_fold(graph: &Graph, sources: &SourceMap) -> Result<Graph, IrVerifyError> {
    optimize(
        graph,
        sources,
        IrOptimizationConfig {
            constant_folding: true,
            common_subexpression_elimination: false,
        },
    )
}

pub fn common_subexpression_elimination(
    graph: &Graph,
    sources: &SourceMap,
) -> Result<Graph, IrVerifyError> {
    optimize(
        graph,
        sources,
        IrOptimizationConfig {
            constant_folding: false,
            common_subexpression_elimination: true,
        },
    )
}

pub fn infer_rates(graph: &Graph) -> Vec<Rate> {
    if graph
        .nodes
        .iter()
        .any(|node| matches!(node.op, NodeOp::LazySelect { .. }))
    {
        return vec![Rate::Audio; graph.nodes.len()];
    }
    let mut rates = Vec::with_capacity(graph.nodes.len());
    for node in &graph.nodes {
        let rate = match (&node.op, node.result_type) {
            (_, ValueType::Float) => Rate::Constant,
            (NodeOp::LiftFloatToSig(_), _) => Rate::Constant,
            _ => Rate::Audio,
        };
        rates.push(rate);
    }
    rates
}
