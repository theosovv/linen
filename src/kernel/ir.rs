use crate::{
    bytecode::{BinaryOp, BytecodeSequence, BytecodeStore, MinMaxOp, StateId, UnaryMathOp},
    event::{EventLoopDescriptor, EventScalarType, EventStreamDescriptor},
    ir::{CompareOp, NodeOrigin, StateGroupId, WordOp},
};

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum ScalarType {
    F32,
    F64,
    U64,
    Bool,
}

impl ScalarType {
    pub const fn size(self) -> usize {
        match self {
            Self::F32 => size_of::<f32>(),
            Self::F64 | Self::U64 => size_of::<u64>(),
            Self::Bool => size_of::<bool>(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ValueId {
    index: usize,
    ty: ScalarType,
}

impl ValueId {
    pub const fn new(index: usize, ty: ScalarType) -> Self {
        Self { index, ty }
    }

    pub const fn index(self) -> usize {
        self.index
    }

    pub const fn ty(self) -> ScalarType {
        self.ty
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct OperationId(usize);

impl OperationId {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct BlockId(usize);

impl BlockId {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ValueCounts {
    pub f32_values: usize,
    pub f64_values: usize,
    pub u64_values: usize,
    pub bool_values: usize,
}

impl ValueCounts {
    pub const fn count(self, ty: ScalarType) -> usize {
        match ty {
            ScalarType::F32 => self.f32_values,
            ScalarType::F64 => self.f64_values,
            ScalarType::U64 => self.u64_values,
            ScalarType::Bool => self.bool_values,
        }
    }

    pub fn allocate(&mut self, ty: ScalarType) -> ValueId {
        let id = ValueId::new(self.count(ty), ty);
        match ty {
            ScalarType::F32 => self.f32_values += 1,
            ScalarType::F64 => self.f64_values += 1,
            ScalarType::U64 => self.u64_values += 1,
            ScalarType::Bool => self.bool_values += 1,
        }
        id
    }

    pub const fn total(self) -> usize {
        self.f32_values + self.f64_values + self.u64_values + self.bool_values
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScalarValue {
    F32(f32),
    F64(f64),
    U64(u64),
    Bool(bool),
}

impl ScalarValue {
    pub const fn ty(self) -> ScalarType {
        match self {
            Self::F32(_) => ScalarType::F32,
            Self::F64(_) => ScalarType::F64,
            Self::U64(_) => ScalarType::U64,
            Self::Bool(_) => ScalarType::Bool,
        }
    }

    pub fn is_finite(self) -> bool {
        match self {
            Self::F32(value) => value.is_finite(),
            Self::F64(value) => value.is_finite(),
            Self::U64(_) | Self::Bool(_) => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ConversionOp {
    Copy,
    F64ToF32,
    F32ToF64,
    U64ToF64,
    F64ToU64,
    U64ToF32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StateDescriptor {
    Phase,
    Delay { frames: usize },
    Feedback { initial: ScalarValue },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KernelOutput {
    Mono,
    Stereo,
}

impl KernelOutput {
    pub const fn channels(self) -> usize {
        match self {
            Self::Mono => 1,
            Self::Stereo => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KernelGroupField {
    pub state: StateId,
    pub value: ValueId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KernelMatchArm {
    pub condition: Option<ValueId>,
    pub body: BlockId,
    pub outputs: Vec<ValueId>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum KernelOp {
    Const {
        dst: ValueId,
        value: ScalarValue,
    },
    Convert {
        op: ConversionOp,
        dst: ValueId,
        src: ValueId,
    },
    Neg {
        dst: ValueId,
        src: ValueId,
    },
    Binary {
        op: BinaryOp,
        dst: ValueId,
        lhs: ValueId,
        rhs: ValueId,
    },
    SampleRate {
        dst: ValueId,
    },
    EnsureFinite {
        dst: ValueId,
        src: ValueId,
    },
    UnaryMath {
        op: UnaryMathOp,
        dst: ValueId,
        src: ValueId,
    },
    MinMax {
        op: MinMaxOp,
        dst: ValueId,
        lhs: ValueId,
        rhs: ValueId,
    },
    Compare {
        op: CompareOp,
        dst: ValueId,
        lhs: ValueId,
        rhs: ValueId,
    },
    WordBinary {
        op: WordOp,
        dst: ValueId,
        lhs: ValueId,
        rhs: ValueId,
    },
    Select {
        condition: ValueId,
        dst: ValueId,
        when_true: ValueId,
        when_false: ValueId,
    },
    LazySelect {
        condition: ValueId,
        dst: ValueId,
        when_true: BlockId,
        when_false: BlockId,
    },
    Phase {
        dst: ValueId,
        frequency: ValueId,
        state: StateId,
    },
    PhaseWithReset {
        dst: ValueId,
        reset: ValueId,
        frequency: ValueId,
        state: StateId,
    },
    PhaseStep {
        dst: ValueId,
        frequency: ValueId,
    },
    Delay {
        dst: ValueId,
        input: ValueId,
        state: StateId,
    },
    FeedbackRead {
        dst: ValueId,
        state: StateId,
    },
    FeedbackWrite {
        dst: ValueId,
        value: ValueId,
        state: StateId,
    },
    FeedbackGroupRead {
        group: StateGroupId,
        field: usize,
        dst: ValueId,
        state: StateId,
    },
    FeedbackGroupWrite {
        group: StateGroupId,
        field: usize,
        dst: ValueId,
        value: ValueId,
        state: StateId,
    },
    FeedbackGroupCommit {
        group: StateGroupId,
        fields: Vec<KernelGroupField>,
        outputs: Vec<ValueId>,
    },
    BoundsCheck {
        dst: ValueId,
        index: ValueId,
        store: Option<usize>,
        capacity: u64,
    },
    StoreGet {
        dst: ValueId,
        store: usize,
        index: ValueId,
        leaf: usize,
    },
    StoreSet {
        store: usize,
        index: ValueId,
        values: Vec<ValueId>,
    },
    SeqWrite {
        sequence: usize,
        element: u64,
        values: Vec<ValueId>,
    },
    SeqGet {
        dst: ValueId,
        sequence: usize,
        index: ValueId,
        leaf: usize,
    },
    BoundedLoop {
        control: usize,
        length: ValueId,
        index: ValueId,
        initial: Vec<ValueId>,
        accumulators: Vec<ValueId>,
        next: Vec<ValueId>,
        body: BlockId,
        body_outputs: Vec<ValueId>,
        read_only: bool,
        event: Option<usize>,
    },
    EventLength {
        dst: ValueId,
        stream: usize,
    },
    EventRead {
        dst: ValueId,
        index: ValueId,
        control: usize,
        leaf: usize,
    },
    Emit {
        call: usize,
        stream: usize,
        values: Vec<ValueId>,
    },
    EmitResult {
        dst: ValueId,
        call: usize,
        leaf: usize,
    },
    Schedule {
        call: usize,
        scheduler: usize,
        at: ValueId,
        values: Vec<ValueId>,
    },
    Cancel {
        dst: ValueId,
        scheduler: usize,
        id: ValueId,
    },
    Reschedule {
        call: usize,
        scheduler: usize,
        id: ValueId,
        new_at: ValueId,
    },
    Find {
        call: usize,
        scheduler: usize,
        id: ValueId,
    },
    Clear {
        dst: ValueId,
        scheduler: usize,
    },
    EventResultPayload {
        dst: ValueId,
        call: usize,
        leaf: usize,
    },
    RuntimeMatch {
        arms: Vec<KernelMatchArm>,
        results: Vec<ValueId>,
    },
    SetOutput {
        src: ValueId,
    },
    SetStereoOutput {
        left: ValueId,
        right: ValueId,
    },
    Ensure {
        dst: ValueId,
        condition: ValueId,
    },
}

impl KernelOp {
    pub const fn is_pure(&self) -> bool {
        matches!(
            self,
            Self::Const { .. }
                | Self::Convert { .. }
                | Self::Neg { .. }
                | Self::Binary { .. }
                | Self::SampleRate { .. }
                | Self::UnaryMath { .. }
                | Self::MinMax { .. }
                | Self::Compare { .. }
                | Self::WordBinary { .. }
                | Self::Select { .. }
                | Self::LazySelect { .. }
        )
    }

    pub const fn destination(&self) -> Option<ValueId> {
        match *self {
            Self::Const { dst, .. }
            | Self::Convert { dst, .. }
            | Self::Neg { dst, .. }
            | Self::Binary { dst, .. }
            | Self::SampleRate { dst }
            | Self::EnsureFinite { dst, .. }
            | Self::UnaryMath { dst, .. }
            | Self::MinMax { dst, .. }
            | Self::Compare { dst, .. }
            | Self::WordBinary { dst, .. }
            | Self::Select { dst, .. }
            | Self::LazySelect { dst, .. }
            | Self::Phase { dst, .. }
            | Self::PhaseWithReset { dst, .. }
            | Self::PhaseStep { dst, .. }
            | Self::Delay { dst, .. }
            | Self::FeedbackRead { dst, .. }
            | Self::FeedbackWrite { dst, .. }
            | Self::FeedbackGroupRead { dst, .. }
            | Self::Ensure { dst, .. }
            | Self::BoundsCheck { dst, .. }
            | Self::StoreGet { dst, .. }
            | Self::SeqGet { dst, .. }
            | Self::EventLength { dst, .. }
            | Self::EventRead { dst, .. }
            | Self::EmitResult { dst, .. }
            | Self::Cancel { dst, .. }
            | Self::Clear { dst, .. }
            | Self::EventResultPayload { dst, .. }
            | Self::FeedbackGroupWrite { dst, .. } => Some(dst),
            Self::FeedbackGroupCommit { .. }
            | Self::StoreSet { .. }
            | Self::SeqWrite { .. }
            | Self::Emit { .. }
            | Self::Schedule { .. }
            | Self::Reschedule { .. }
            | Self::Find { .. }
            | Self::BoundedLoop { .. }
            | Self::RuntimeMatch { .. }
            | Self::SetOutput { .. }
            | Self::SetStereoOutput { .. } => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct KernelOperation {
    pub id: OperationId,
    pub kind: KernelOp,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KernelBlock {
    pub operations: Vec<KernelOperation>,
    pub output: Option<ValueId>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FrameKernelIr {
    pub value_counts: ValueCounts,
    pub entry: BlockId,
    pub blocks: Vec<KernelBlock>,
    pub states: Vec<StateDescriptor>,
    pub stores: Vec<BytecodeStore>,
    pub sequences: Vec<BytecodeSequence>,
    pub events: Vec<EventStreamDescriptor>,
    pub event_loops: Vec<EventLoopDescriptor>,
    pub emit_payloads: Vec<Vec<EventScalarType>>,
    pub event_memory_bytes: usize,
    pub output: KernelOutput,
    pub source_instruction_count: usize,
    pub source_instructions: Vec<usize>,
    pub origins: Option<Vec<NodeOrigin>>,
}

impl FrameKernelIr {
    pub fn strip_debug_info(&mut self) {
        self.origins = None;
    }

    pub const fn operation_count(&self) -> usize {
        self.source_instructions.len()
    }

    pub fn origin(&self, operation: OperationId) -> Option<&NodeOrigin> {
        self.origins.as_ref()?.get(operation.index())
    }

    pub fn source_instruction(&self, operation: OperationId) -> Option<usize> {
        self.source_instructions.get(operation.index()).copied()
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct KernelResources {
    pub values: ValueCounts,
    pub state_slots: usize,
    pub state_bytes: usize,
    pub delay_buffer_frames: usize,
    pub operations: usize,
    pub blocks: usize,
}
