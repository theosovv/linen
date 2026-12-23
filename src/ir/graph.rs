use crate::{
    SourceSpan,
    event::EventStreamDescriptor,
    sema::{FunctionId, ResourceModel, RuntimeCapability},
};

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct NodeId(usize);

impl NodeId {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct StateGroupId(usize);

impl StateGroupId {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ControlId(usize);

impl ControlId {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ValueType {
    Float,
    Sig,
    Sig64,
    U64,
    Bool,
    Stereo,
    Unit,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CallOrigin {
    pub function: FunctionId,
    pub call_span: SourceSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NodeOrigin {
    pub primary: SourceSpan,
    pub inlined_from: Vec<CallOrigin>,
}

impl NodeOrigin {
    pub const fn new(primary: SourceSpan) -> Self {
        Self {
            primary,
            inlined_from: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: NodeId,
    pub op: NodeOp,
    pub result_type: ValueType,
    pub origin: NodeOrigin,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OptimizationClass {
    Pure,
    Checked,
    Stateful,
    StateMutation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CompareOp {
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    EqualEqual,
    NotEqual,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WordOp {
    Xor,
    ShiftLeft,
    ShiftRight,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LazyRegion {
    pub nodes: Vec<Node>,
    pub output: NodeId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ControlRegion {
    pub nodes: Vec<Node>,
    pub roots: Vec<NodeId>,
    pub outputs: Vec<NodeId>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RuntimeMatchArm {
    pub condition: Option<NodeId>,
    pub region: ControlRegion,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NodeOp {
    ConstFloat(f64),
    ConstBool(bool),
    ConstU64(u64),
    LiftFloatToSig(NodeId),
    LiftFloatToSig64(NodeId),
    Wide(NodeId),
    WideU64(NodeId),
    Narrow(NodeId),
    NarrowU64(NodeId),
    U64FromFloat(NodeId),
    SampleRate,
    EnsureFinite(NodeId),
    Sin(NodeId),
    Cos(NodeId),
    Exp(NodeId),
    Abs(NodeId),
    Min(NodeId, NodeId),
    Max(NodeId, NodeId),
    Phase(NodeId),
    PhaseWithReset {
        reset: NodeId,
        frequency: NodeId,
    },
    PhaseStep(NodeId),
    Select {
        condition: NodeId,
        when_true: NodeId,
        when_false: NodeId,
    },
    LazySelect {
        condition: NodeId,
        when_true: LazyRegion,
        when_false: LazyRegion,
    },
    Compare {
        operator: CompareOp,
        left: NodeId,
        right: NodeId,
    },
    WordBinary {
        operator: WordOp,
        left: NodeId,
        right: NodeId,
    },
    Neg(NodeId),
    Add(NodeId, NodeId),
    Sub(NodeId, NodeId),
    Mul(NodeId, NodeId),
    Div(NodeId, NodeId),
    Stereo(NodeId, NodeId),
    Delay {
        input: NodeId,
        seconds: NodeId,
        seconds_span: SourceSpan,
        frames: usize,
    },
    FeedbackRead {
        initial: NodeId,
    },
    FeedbackWrite {
        state: NodeId,
        value: NodeId,
    },
    FeedbackGroupRead {
        group: StateGroupId,
        field: usize,
        initial: NodeId,
    },
    FeedbackGroupWrite {
        group: StateGroupId,
        field: usize,
        state: NodeId,
        value: NodeId,
    },
    FeedbackGroupCommit {
        group: StateGroupId,
        fields: Vec<NodeId>,
        outputs: Vec<NodeId>,
    },
    Ensure(NodeId),
    BoundsCheck {
        index: NodeId,
        store: Option<usize>,
        capacity: u64,
    },
    StoreGet {
        store: usize,
        index: NodeId,
        leaf: usize,
    },
    StoreSet {
        store: usize,
        index: NodeId,
        values: Vec<NodeId>,
    },
    SeqWrite {
        sequence: usize,
        element: u64,
        values: Vec<NodeId>,
    },
    SeqGet {
        sequence: usize,
        index: NodeId,
        leaf: usize,
    },
    BoundedLoop {
        control: ControlId,
        length: NodeId,
        initial: Vec<NodeId>,
        body: ControlRegion,
        read_only: bool,
        event: Option<usize>,
    },
    EventLength {
        stream: usize,
    },
    EventRead {
        control: ControlId,
        leaf: usize,
    },
    Emit {
        call: usize,
        stream: usize,
        values: Vec<NodeId>,
    },
    EmitResult {
        call: usize,
        leaf: usize,
    },
    Schedule {
        call: usize,
        scheduler: usize,
        at: NodeId,
        values: Vec<NodeId>,
    },
    Cancel {
        scheduler: usize,
        id: NodeId,
    },
    Reschedule {
        call: usize,
        scheduler: usize,
        id: NodeId,
        new_at: NodeId,
    },
    Find {
        call: usize,
        scheduler: usize,
        id: NodeId,
    },
    Clear {
        scheduler: usize,
    },
    EventResultPayload {
        call: usize,
        leaf: usize,
    },
    LoopIndex {
        control: ControlId,
    },
    LoopAccumulator {
        control: ControlId,
        leaf: usize,
    },
    LoopResult {
        control: ControlId,
        leaf: usize,
    },
    RuntimeMatch {
        control: ControlId,
        arms: Vec<RuntimeMatchArm>,
    },
    MatchResult {
        control: ControlId,
        leaf: usize,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NodeDescriptor {
    pub capability: RuntimeCapability,
    pub resources: ResourceModel,
    pub delay_buffer_frames: usize,
}

impl NodeOp {
    pub const fn optimization_class(&self) -> OptimizationClass {
        match self {
            Self::ConstFloat(_)
            | Self::ConstBool(_)
            | Self::ConstU64(_)
            | Self::LiftFloatToSig(_)
            | Self::LiftFloatToSig64(_)
            | Self::Wide(_)
            | Self::WideU64(_)
            | Self::Narrow(_)
            | Self::NarrowU64(_)
            | Self::U64FromFloat(_)
            | Self::SampleRate
            | Self::Sin(_)
            | Self::Cos(_)
            | Self::Exp(_)
            | Self::Abs(_)
            | Self::Min(..)
            | Self::Max(..)
            | Self::Select { .. }
            | Self::LazySelect { .. }
            | Self::Compare { .. }
            | Self::WordBinary { .. }
            | Self::Neg(_)
            | Self::Add(..)
            | Self::Sub(..)
            | Self::Mul(..)
            | Self::Div(..)
            | Self::Stereo(..) => OptimizationClass::Pure,
            Self::EnsureFinite(_)
            | Self::PhaseStep(_)
            | Self::Ensure(_)
            | Self::BoundsCheck { .. } => OptimizationClass::Checked,
            Self::Phase(_)
            | Self::PhaseWithReset { .. }
            | Self::StoreGet { .. }
            | Self::SeqGet { .. }
            | Self::EventLength { .. }
            | Self::EventRead { .. }
            | Self::EmitResult { .. }
            | Self::EventResultPayload { .. } => OptimizationClass::Stateful,
            Self::Delay { .. } | Self::FeedbackRead { .. } | Self::FeedbackGroupRead { .. } => {
                OptimizationClass::Stateful
            }
            Self::LoopIndex { .. } | Self::LoopAccumulator { .. } => OptimizationClass::Stateful,
            Self::LoopResult { .. } | Self::MatchResult { .. } => OptimizationClass::Stateful,
            Self::FeedbackWrite { .. }
            | Self::FeedbackGroupWrite { .. }
            | Self::FeedbackGroupCommit { .. }
            | Self::StoreSet { .. }
            | Self::SeqWrite { .. }
            | Self::BoundedLoop { .. }
            | Self::RuntimeMatch { .. }
            | Self::Emit { .. }
            | Self::Schedule { .. }
            | Self::Cancel { .. }
            | Self::Reschedule { .. }
            | Self::Find { .. }
            | Self::Clear { .. } => OptimizationClass::StateMutation,
        }
    }

    pub fn descriptor(&self, result_type: ValueType) -> NodeDescriptor {
        let scalar = ResourceModel {
            scalar_registers: 1,
            audio_registers: 0,
            wide_registers: 0,
            word_registers: 0,
            predicate_registers: 0,
            state_slots: 0,
            state_bytes: 0,
        };
        let audio = ResourceModel {
            scalar_registers: 0,
            audio_registers: 1,
            wide_registers: 0,
            word_registers: 0,
            predicate_registers: 0,
            state_slots: 0,
            state_bytes: 0,
        };
        let stereo = ResourceModel {
            scalar_registers: 0,
            audio_registers: 2,
            wide_registers: 0,
            word_registers: 0,
            predicate_registers: 0,
            state_slots: 0,
            state_bytes: 0,
        };
        let wide = ResourceModel {
            scalar_registers: 0,
            audio_registers: 0,
            wide_registers: 1,
            word_registers: 0,
            predicate_registers: 0,
            state_slots: 0,
            state_bytes: 0,
        };
        let word = ResourceModel {
            wide_registers: 0,
            word_registers: 1,
            ..wide
        };
        let predicate = ResourceModel {
            wide_registers: 0,
            word_registers: 0,
            predicate_registers: 1,
            ..wide
        };
        let for_result = |state_slots, state_bytes| ResourceModel {
            scalar_registers: usize::from(result_type == ValueType::Float),
            audio_registers: match result_type {
                ValueType::Sig => 1,
                ValueType::Stereo => 2,
                _ => 0,
            },
            wide_registers: usize::from(result_type == ValueType::Sig64),
            word_registers: usize::from(result_type == ValueType::U64),
            predicate_registers: usize::from(result_type == ValueType::Bool),
            state_slots,
            state_bytes,
        };
        let mut delay_buffer_frames = 0;
        let resources = match self {
            Self::ConstFloat(_) => scalar,
            Self::ConstBool(_) | Self::ConstU64(_) => for_result(0, 0),
            Self::LiftFloatToSig(_) => audio,
            Self::LiftFloatToSig64(_)
            | Self::Wide(_)
            | Self::WideU64(_)
            | Self::PhaseStep(_)
            | Self::SampleRate => wide,
            Self::Narrow(_) | Self::NarrowU64(_) => audio,
            Self::U64FromFloat(_) | Self::WordBinary { .. } | Self::BoundsCheck { .. } => word,
            Self::EnsureFinite(_)
            | Self::Sin(_)
            | Self::Cos(_)
            | Self::Exp(_)
            | Self::Abs(_)
            | Self::Min(..)
            | Self::Max(..)
            | Self::Select { .. }
            | Self::LazySelect { .. }
            | Self::Ensure { .. } => for_result(0, 0),
            Self::Compare { .. } => predicate,
            Self::Phase(_) | Self::PhaseWithReset { .. } => ResourceModel {
                state_slots: 1,
                state_bytes: size_of::<f64>(),
                ..wide
            },
            Self::Neg(_) | Self::Add(..) | Self::Sub(..) | Self::Mul(..) | Self::Div(..) => {
                for_result(0, 0)
            }
            Self::Stereo(..) => stereo,
            Self::Delay { frames, .. } => {
                delay_buffer_frames = *frames;
                ResourceModel {
                    state_slots: 1,
                    state_bytes: size_of::<usize>(),
                    ..audio
                }
            }
            Self::FeedbackRead { .. } => {
                let state_bytes = match result_type {
                    ValueType::Sig => size_of::<f32>(),
                    ValueType::Sig64 => size_of::<f64>(),
                    ValueType::U64 => 2 * size_of::<u64>(),
                    _ => panic!("verified feedback has a numeric state type"),
                };
                for_result(1, state_bytes)
            }
            Self::FeedbackWrite { .. } => for_result(0, 0),
            Self::FeedbackGroupRead { .. } => {
                let state_bytes = match result_type {
                    ValueType::Sig => size_of::<f32>(),
                    ValueType::Sig64 => size_of::<f64>(),
                    ValueType::U64 => 2 * size_of::<u64>(),
                    _ => panic!("verified group feedback has a numeric state type"),
                };
                for_result(1, state_bytes)
            }
            Self::FeedbackGroupWrite { .. } | Self::FeedbackGroupCommit { .. } => for_result(0, 0),
            Self::StoreGet { .. }
            | Self::SeqGet { .. }
            | Self::EventLength { .. }
            | Self::EventRead { .. }
            | Self::EmitResult { .. }
            | Self::EventResultPayload { .. } => for_result(0, 0),
            Self::StoreSet { .. }
            | Self::SeqWrite { .. }
            | Self::Emit { .. }
            | Self::Schedule { .. }
            | Self::Reschedule { .. }
            | Self::Find { .. } => for_result(0, 0),
            Self::Cancel { .. } | Self::Clear { .. } => for_result(0, 0),
            Self::BoundedLoop { .. } | Self::RuntimeMatch { .. } => for_result(0, 0),
            Self::LoopIndex { .. }
            | Self::LoopAccumulator { .. }
            | Self::LoopResult { .. }
            | Self::MatchResult { .. } => for_result(0, 0),
        };
        let capability = match self {
            Self::Stereo(..) => RuntimeCapability::Multichannel,
            Self::Delay { .. }
            | Self::FeedbackRead { .. }
            | Self::FeedbackWrite { .. }
            | Self::FeedbackGroupRead { .. }
            | Self::FeedbackGroupWrite { .. }
            | Self::FeedbackGroupCommit { .. } => RuntimeCapability::Delay,
            _ => RuntimeCapability::CoreAudio,
        };

        NodeDescriptor {
            capability,
            resources,
            delay_buffer_frames,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StoreDescriptor {
    pub capacity: u64,
    pub leaves_per_element: usize,
    pub leaf_types: Vec<ValueType>,
    pub initial: Vec<NodeId>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SequenceDescriptor {
    pub capacity: u64,
    pub leaves_per_element: usize,
    pub leaf_types: Vec<ValueType>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub roots: Vec<NodeId>,
    pub output: NodeId,
    pub render_samples: u64,
    pub stores: Vec<StoreDescriptor>,
    pub sequences: Vec<SequenceDescriptor>,
    pub events: Vec<EventStreamDescriptor>,
    pub event_memory_bytes: usize,
}

pub(crate) fn const_float_value(nodes: &[Node], id: NodeId) -> Option<f64> {
    let node = nodes.iter().find(|node| node.id == id)?;
    if node.result_type != ValueType::Float {
        return None;
    }

    match &node.op {
        NodeOp::ConstFloat(value) => Some(*value),
        NodeOp::Neg(input) => Some(-const_float_value(nodes, *input)?),
        NodeOp::Add(left, right) => {
            Some(const_float_value(nodes, *left)? + const_float_value(nodes, *right)?)
        }
        NodeOp::Sub(left, right) => {
            Some(const_float_value(nodes, *left)? - const_float_value(nodes, *right)?)
        }
        NodeOp::Mul(left, right) => {
            Some(const_float_value(nodes, *left)? * const_float_value(nodes, *right)?)
        }
        NodeOp::Div(left, right) => {
            Some(const_float_value(nodes, *left)? / const_float_value(nodes, *right)?)
        }
        _ => None,
    }
}
