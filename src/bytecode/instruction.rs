use crate::ir::{CompareOp, NodeOrigin, RandomStreamId, StateGroupId, WordOp};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ScalarRegister(usize);

impl ScalarRegister {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct AudioRegister(usize);

impl AudioRegister {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct WideRegister(usize);

impl WideRegister {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct WordRegister(usize);

impl WordRegister {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct PredicateRegister(usize);

impl PredicateRegister {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct StateId(usize);

impl StateId {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GroupOperand {
    Scalar(ScalarRegister),
    Audio(AudioRegister),
    Wide(WideRegister),
    Word(WordRegister),
    Predicate(PredicateRegister),
}

#[derive(Clone, Debug, PartialEq)]
pub struct LazyBlock {
    pub instructions: Vec<Instruction>,
    pub origins: Vec<NodeOrigin>,
    pub output: GroupOperand,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FeedbackOperand {
    Audio(Operand),
    Wide(WideRegister),
    Word(WordRegister),
    Predicate(PredicateRegister),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FeedbackInitial {
    Audio(f32),
    Wide(f64),
    Word(u64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FeedbackGroupField {
    pub state: StateId,
    pub value: FeedbackOperand,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutputLayout {
    Mono(AudioRegister),
    Stereo {
        left: AudioRegister,
        right: AudioRegister,
    },
}

impl OutputLayout {
    pub const fn channels(self) -> usize {
        match self {
            Self::Mono(_) => 1,
            Self::Stereo { .. } => 2,
        }
    }

    pub const fn contains(self, register: AudioRegister) -> bool {
        match self {
            Self::Mono(output) => output.index() == register.index(),
            Self::Stereo { left, right } => {
                left.index() == register.index() || right.index() == register.index()
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operand {
    Scalar(ScalarRegister),
    Audio(AudioRegister),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnaryMathOp {
    Sin,
    Cos,
    Exp,
    Abs,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MinMaxOp {
    Min,
    Max,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Instruction {
    ConstScalar {
        dst: ScalarRegister,
        value: f64,
    },
    Lift {
        dst: AudioRegister,
        src: ScalarRegister,
    },
    NegScalar {
        dst: ScalarRegister,
        src: ScalarRegister,
    },
    NegAudio {
        dst: AudioRegister,
        src: AudioRegister,
    },
    BinaryScalar {
        op: BinaryOp,
        dst: ScalarRegister,
        lhs: ScalarRegister,
        rhs: ScalarRegister,
    },
    BinaryAudio {
        op: BinaryOp,
        dst: AudioRegister,
        lhs: Operand,
        rhs: Operand,
    },
    Sine {
        dst: AudioRegister,
        freq: Operand,
        state: StateId,
    },
    Phasor {
        dst: AudioRegister,
        freq: Operand,
        state: StateId,
    },
    Saw {
        dst: AudioRegister,
        freq: Operand,
        state: StateId,
    },
    Square {
        dst: AudioRegister,
        freq: Operand,
        state: StateId,
    },
    SawPolyblep {
        dst: AudioRegister,
        freq: Operand,
        state: StateId,
    },
    SquarePolyblep {
        dst: AudioRegister,
        freq: Operand,
        state: StateId,
    },
    Triangle {
        dst: AudioRegister,
        freq: Operand,
        state: StateId,
    },
    MakeStereo {
        dst_left: AudioRegister,
        dst_right: AudioRegister,
        src_left: AudioRegister,
        src_right: AudioRegister,
    },
    Pan {
        dst_left: AudioRegister,
        dst_right: AudioRegister,
        input: Operand,
        position: Operand,
    },
    Noise {
        dst: AudioRegister,
        stream: RandomStreamId,
        state: StateId,
    },
    OnePoleLowpass {
        dst: AudioRegister,
        input: Operand,
        cutoff: Operand,
        state: StateId,
    },
    BiquadLowpass {
        dst: AudioRegister,
        input: Operand,
        cutoff: Operand,
        q: Operand,
        state: StateId,
    },
    Delay {
        dst: AudioRegister,
        input: Operand,
        frames: usize,
        state: StateId,
    },
    FeedbackRead {
        dst: AudioRegister,
        initial: f32,
        state: StateId,
    },
    FeedbackWrite {
        dst: AudioRegister,
        value: Operand,
        state: StateId,
    },
    ConstWide {
        dst: WideRegister,
        value: f64,
    },
    ConstWord {
        dst: WordRegister,
        value: u64,
    },
    ConstPredicate {
        dst: PredicateRegister,
        value: bool,
    },
    LiftWide {
        dst: WideRegister,
        src: ScalarRegister,
    },
    WideFromAudio {
        dst: WideRegister,
        src: Operand,
    },
    NarrowToAudio {
        dst: AudioRegister,
        src: WideRegister,
    },
    NarrowWordToAudio {
        dst: AudioRegister,
        src: WordRegister,
    },
    WordFromScalar {
        dst: WordRegister,
        src: ScalarRegister,
    },
    SampleRate {
        dst: WideRegister,
    },
    EnsureFiniteWide {
        dst: WideRegister,
        src: WideRegister,
    },
    EnsureFiniteAudio {
        dst: AudioRegister,
        src: Operand,
    },
    UnaryWideMath {
        op: UnaryMathOp,
        dst: WideRegister,
        src: WideRegister,
    },
    UnaryAudioMath {
        op: UnaryMathOp,
        dst: AudioRegister,
        src: Operand,
    },
    BinaryWideMath {
        op: MinMaxOp,
        dst: WideRegister,
        lhs: WideRegister,
        rhs: WideRegister,
    },
    BinaryAudioMath {
        op: MinMaxOp,
        dst: AudioRegister,
        lhs: Operand,
        rhs: Operand,
    },
    Phase {
        dst: WideRegister,
        freq: Operand,
        state: StateId,
    },
    PhaseStep {
        dst: WideRegister,
        freq: Operand,
    },
    SelectWide {
        condition: PredicateRegister,
        dst: WideRegister,
        when_true: WideRegister,
        when_false: WideRegister,
    },
    SelectAudio {
        condition: PredicateRegister,
        dst: AudioRegister,
        when_true: Operand,
        when_false: Operand,
    },
    SelectWord {
        condition: PredicateRegister,
        dst: WordRegister,
        when_true: WordRegister,
        when_false: WordRegister,
    },
    NegWide {
        dst: WideRegister,
        src: WideRegister,
    },
    BinaryWide {
        op: BinaryOp,
        dst: WideRegister,
        lhs: WideRegister,
        rhs: WideRegister,
    },
    NegWord {
        dst: WordRegister,
        src: WordRegister,
    },
    BinaryWord {
        op: BinaryOp,
        dst: WordRegister,
        lhs: WordRegister,
        rhs: WordRegister,
    },
    WordBinary {
        op: WordOp,
        dst: WordRegister,
        lhs: WordRegister,
        rhs: WordRegister,
    },
    CompareWide {
        op: CompareOp,
        dst: PredicateRegister,
        lhs: WideRegister,
        rhs: WideRegister,
    },
    CompareAudio {
        op: CompareOp,
        dst: PredicateRegister,
        lhs: Operand,
        rhs: Operand,
    },
    CompareWord {
        op: CompareOp,
        dst: PredicateRegister,
        lhs: WordRegister,
        rhs: WordRegister,
    },
    FeedbackWideRead {
        dst: WideRegister,
        initial: f64,
        state: StateId,
    },
    FeedbackWideWrite {
        dst: WideRegister,
        value: WideRegister,
        state: StateId,
    },
    FeedbackWordRead {
        dst: WordRegister,
        initial: u64,
        state: StateId,
    },
    FeedbackWordWrite {
        dst: WordRegister,
        value: WordRegister,
        state: StateId,
    },
    FeedbackGroupRead {
        group: StateGroupId,
        field: usize,
        dst: GroupOperand,
        initial: FeedbackInitial,
        state: StateId,
    },
    FeedbackGroupWrite {
        group: StateGroupId,
        field: usize,
        dst: GroupOperand,
        value: FeedbackOperand,
        state: StateId,
    },
    FeedbackGroupCommit {
        group: StateGroupId,
        fields: Vec<FeedbackGroupField>,
        outputs: Vec<FeedbackOperand>,
    },
    LazySelect {
        condition: PredicateRegister,
        dst: GroupOperand,
        when_true: LazyBlock,
        when_false: LazyBlock,
    },
    SetOutput {
        src: AudioRegister,
    },
    SetStereoOutput {
        src_left: AudioRegister,
        src_right: AudioRegister,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bytecode {
    pub instructions: Vec<Instruction>,
    pub scalar_register_count: usize,
    pub audio_register_count: usize,
    pub wide_register_count: usize,
    pub word_register_count: usize,
    pub predicate_register_count: usize,
    pub state_count: usize,
    pub output: OutputLayout,
    pub debug_origins: Option<Vec<NodeOrigin>>,
}

impl Bytecode {
    pub fn strip_debug_info(&mut self) {
        self.debug_origins = None;
    }
}
