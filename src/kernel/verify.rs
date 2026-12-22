use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt,
};

use crate::{
    SourceMap, SourceSpan,
    bytecode::{
        BinaryOp, FeedbackInitial, StateId, StoreValueType, UnaryMathOp,
        bytecode_sequence_budget_terms, bytecode_store_budget_terms,
    },
    event::{
        EventDirection, EventScalarType, event_budget_sum, loop_frame_budget_bytes,
        loop_snapshot_budget_bytes, scalar_budget_layout,
    },
    ir::{NodeOrigin, StateGroupId},
};

use super::{
    BlockId, ConversionOp, FrameKernelIr, KernelOp, KernelOutput, KernelResources, OperationId,
    ScalarType, ScalarValue, StateDescriptor, ValueId,
};

const MAX_LAZY_DEPTH: usize = 128;

fn event_scalar_type(ty: EventScalarType) -> ScalarType {
    match ty {
        EventScalarType::Sig => ScalarType::F32,
        EventScalarType::Sig64 => ScalarType::F64,
        EventScalarType::U64 => ScalarType::U64,
        EventScalarType::Bool => ScalarType::Bool,
    }
}

fn store_scalar_type(ty: StoreValueType) -> ScalarType {
    match ty {
        StoreValueType::Audio => ScalarType::F32,
        StoreValueType::Wide => ScalarType::F64,
        StoreValueType::Word => ScalarType::U64,
        StoreValueType::Predicate => ScalarType::Bool,
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum KernelVerifyError {
    UnknownValue {
        operation: OperationId,
        value: ValueId,
    },
    UninitializedValue {
        operation: OperationId,
        value: ValueId,
    },
    DuplicateValue {
        operation: OperationId,
        value: ValueId,
    },
    MissingValueDefinition(ValueId),
    TypeMismatch {
        operation: OperationId,
        expected: ScalarType,
        actual: ScalarType,
    },
    NonFiniteConstant {
        operation: OperationId,
    },
    InvalidConversion {
        operation: OperationId,
    },
    InvalidMathOperation {
        operation: OperationId,
    },
    UnknownState {
        operation: OperationId,
        state: StateId,
    },
    DuplicateState {
        operation: OperationId,
        state: StateId,
    },
    MissingState(StateId),
    InvalidFeedback {
        operation: OperationId,
        state: StateId,
    },
    InvalidGroup {
        operation: OperationId,
        group: StateGroupId,
    },
    InvalidStore {
        operation: OperationId,
        store: usize,
    },
    InvalidSequence {
        operation: OperationId,
        sequence: usize,
    },
    MissingGroupCommit {
        group: StateGroupId,
    },
    UnknownBlock {
        operation: OperationId,
        block: BlockId,
    },
    InvalidControlFlow {
        operation: OperationId,
    },
    InvalidEvent {
        operation: OperationId,
        stream: usize,
    },
    InvalidEmit {
        operation: OperationId,
        call: usize,
    },
    LazyDepthLimit,
    InvalidLazyBlock {
        operation: OperationId,
    },
    InvalidOperationId {
        expected: usize,
        actual: OperationId,
    },
    SourceInstructionCount {
        instructions: usize,
        mappings: usize,
    },
    InvalidSourceInstruction {
        operation: OperationId,
        instruction: usize,
    },
    OriginCount {
        operations: usize,
        origins: usize,
    },
    InvalidOrigin {
        operation: OperationId,
    },
    OutputLayoutMismatch,
    MissingOutput,
    NonFinalOutput {
        operation: OperationId,
    },
    ResourceOverflow,
}

impl fmt::Display for KernelVerifyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid FrameKernelIr: {self:?}")
    }
}

impl Error for KernelVerifyError {}

#[derive(Clone, Default)]
struct Scope {
    initialized: BTreeSet<ValueId>,
    known_f64: BTreeMap<usize, Option<f64>>,
}

#[derive(Clone, Default)]
struct StateProtocol {
    used: bool,
    read: Option<OperationId>,
    write: Option<OperationId>,
    group: Option<StateGroupId>,
    field: Option<usize>,
}

#[derive(Clone, Default)]
struct GroupProtocol {
    fields: BTreeMap<usize, StateId>,
    commit: Option<OperationId>,
}

struct Verifier<'a> {
    kernel: &'a FrameKernelIr,
    defined: BTreeSet<ValueId>,
    visited: BTreeSet<usize>,
    states: Vec<StateProtocol>,
    groups: BTreeMap<StateGroupId, GroupProtocol>,
    event_loops: BTreeMap<usize, usize>,
    active_event_loops: Vec<(usize, ValueId)>,
    kernel_event_loop_controls: BTreeSet<usize>,
    emits: BTreeSet<usize>,
    find_calls: BTreeMap<usize, usize>,
    expected_operation: usize,
    outputs: usize,
}

impl<'a> Verifier<'a> {
    fn block_read_only(&self, block: BlockId) -> bool {
        self.kernel.blocks[block.index()]
            .operations
            .iter()
            .all(|operation| match &operation.kind {
                KernelOp::Phase { .. }
                | KernelOp::PhaseWithReset { .. }
                | KernelOp::Delay { .. }
                | KernelOp::FeedbackRead { .. }
                | KernelOp::FeedbackWrite { .. }
                | KernelOp::FeedbackGroupRead { .. }
                | KernelOp::FeedbackGroupWrite { .. }
                | KernelOp::FeedbackGroupCommit { .. }
                | KernelOp::StoreSet { .. }
                | KernelOp::Emit { .. }
                | KernelOp::Schedule { .. }
                | KernelOp::Cancel { .. }
                | KernelOp::Reschedule { .. }
                | KernelOp::Clear { .. } => false,
                KernelOp::BoundedLoop {
                    body, read_only, ..
                } => *read_only && self.block_read_only(*body),
                KernelOp::RuntimeMatch { arms, .. } => {
                    arms.iter().all(|arm| self.block_read_only(arm.body))
                }
                _ => true,
            })
    }

    fn new(kernel: &'a FrameKernelIr) -> Self {
        Self {
            kernel,
            defined: BTreeSet::new(),
            visited: BTreeSet::new(),
            states: vec![StateProtocol::default(); kernel.states.len()],
            groups: BTreeMap::new(),
            event_loops: kernel
                .event_loops
                .iter()
                .enumerate()
                .map(|(index, descriptor)| (descriptor.control, index))
                .collect(),
            active_event_loops: Vec::new(),
            kernel_event_loop_controls: BTreeSet::new(),
            emits: BTreeSet::new(),
            find_calls: BTreeMap::new(),
            expected_operation: 0,
            outputs: 0,
        }
    }

    fn check_value(
        &self,
        scope: &Scope,
        operation: OperationId,
        value: ValueId,
        expected: Option<ScalarType>,
    ) -> Result<(), KernelVerifyError> {
        if value.index() >= self.kernel.value_counts.count(value.ty()) {
            return Err(KernelVerifyError::UnknownValue { operation, value });
        }
        if let Some(expected) = expected
            && value.ty() != expected
        {
            return Err(KernelVerifyError::TypeMismatch {
                operation,
                expected,
                actual: value.ty(),
            });
        }
        if !scope.initialized.contains(&value) {
            return Err(KernelVerifyError::UninitializedValue { operation, value });
        }
        Ok(())
    }

    fn check_same_type(
        &self,
        scope: &Scope,
        operation: OperationId,
        left: ValueId,
        right: ValueId,
    ) -> Result<ScalarType, KernelVerifyError> {
        self.check_value(scope, operation, left, None)?;
        self.check_value(scope, operation, right, Some(left.ty()))?;
        Ok(left.ty())
    }

    fn reserve_definition(
        &mut self,
        operation: OperationId,
        value: ValueId,
    ) -> Result<(), KernelVerifyError> {
        if value.index() >= self.kernel.value_counts.count(value.ty()) {
            return Err(KernelVerifyError::UnknownValue { operation, value });
        }
        if !self.defined.insert(value) {
            return Err(KernelVerifyError::DuplicateValue { operation, value });
        }
        Ok(())
    }

    fn define(
        &mut self,
        scope: &mut Scope,
        operation: OperationId,
        value: ValueId,
        known_f64: Option<f64>,
    ) -> Result<(), KernelVerifyError> {
        self.reserve_definition(operation, value)?;
        scope.initialized.insert(value);
        if value.ty() == ScalarType::F64 {
            scope.known_f64.insert(value.index(), known_f64);
        }
        Ok(())
    }

    fn state(
        &mut self,
        operation: OperationId,
        state: StateId,
    ) -> Result<&mut StateProtocol, KernelVerifyError> {
        self.states
            .get_mut(state.index())
            .ok_or(KernelVerifyError::UnknownState { operation, state })
    }

    fn descriptor(
        &self,
        operation: OperationId,
        state: StateId,
    ) -> Result<&StateDescriptor, KernelVerifyError> {
        self.kernel
            .states
            .get(state.index())
            .ok_or(KernelVerifyError::UnknownState { operation, state })
    }

    fn use_unique_state(
        &mut self,
        operation: OperationId,
        state: StateId,
    ) -> Result<(), KernelVerifyError> {
        let protocol = self.state(operation, state)?;
        if protocol.used {
            return Err(KernelVerifyError::DuplicateState { operation, state });
        }
        protocol.used = true;
        Ok(())
    }

    fn verify_group_read(
        &mut self,
        operation: OperationId,
        group: StateGroupId,
        field: usize,
        dst: ValueId,
        state: StateId,
    ) -> Result<(), KernelVerifyError> {
        if self.groups.get(&group).is_some_and(|g| g.commit.is_some())
            || group.index() >= self.kernel.states.len()
        {
            return Err(KernelVerifyError::InvalidGroup { operation, group });
        }
        self.use_unique_state(operation, state)?;
        let initial_ty = match self.descriptor(operation, state)? {
            StateDescriptor::Feedback { initial } => initial.ty(),
            _ => return Err(KernelVerifyError::InvalidFeedback { operation, state }),
        };
        if initial_ty != dst.ty() || initial_ty == ScalarType::Bool {
            return Err(KernelVerifyError::InvalidFeedback { operation, state });
        }
        let protocol = self.state(operation, state)?;
        protocol.read = Some(operation);
        protocol.group = Some(group);
        protocol.field = Some(field);
        let group_protocol = self.groups.entry(group).or_default();
        if group_protocol.fields.insert(field, state).is_some() {
            return Err(KernelVerifyError::InvalidGroup { operation, group });
        }
        Ok(())
    }

    fn verify_group_write(
        &mut self,
        operation: OperationId,
        group: StateGroupId,
        field: usize,
        value: ValueId,
        state: StateId,
    ) -> Result<(), KernelVerifyError> {
        let Some(group_protocol) = self.groups.get(&group) else {
            return Err(KernelVerifyError::InvalidGroup { operation, group });
        };
        if group_protocol.commit.is_some() || group_protocol.fields.get(&field) != Some(&state) {
            return Err(KernelVerifyError::InvalidGroup { operation, group });
        }
        let protocol = self.state(operation, state)?;
        if protocol.read.is_none()
            || protocol.write.is_some()
            || protocol.group != Some(group)
            || protocol.field != Some(field)
        {
            return Err(KernelVerifyError::InvalidFeedback { operation, state });
        }
        let initial_ty = match self.descriptor(operation, state)? {
            StateDescriptor::Feedback { initial } => initial.ty(),
            _ => return Err(KernelVerifyError::InvalidFeedback { operation, state }),
        };
        if initial_ty != value.ty() {
            return Err(KernelVerifyError::InvalidFeedback { operation, state });
        }
        self.state(operation, state)?.write = Some(operation);
        Ok(())
    }

    fn verify_group_commit(
        &mut self,
        scope: &Scope,
        operation: OperationId,
        group: StateGroupId,
        fields: &[super::KernelGroupField],
        outputs: &[ValueId],
    ) -> Result<(), KernelVerifyError> {
        if fields.is_empty() || outputs.is_empty() {
            return Err(KernelVerifyError::InvalidGroup { operation, group });
        }
        for output in outputs {
            self.check_value(scope, operation, *output, None)?;
        }
        let Some(group_protocol) = self.groups.get(&group) else {
            return Err(KernelVerifyError::InvalidGroup { operation, group });
        };
        if group_protocol.commit.is_some() || fields.len() != group_protocol.fields.len() {
            return Err(KernelVerifyError::InvalidGroup { operation, group });
        }
        let group_fields = group_protocol.fields.clone();
        let mut seen = BTreeSet::new();
        for (position, field) in fields.iter().enumerate() {
            self.check_value(scope, operation, field.value, None)?;
            let state = field.state;
            let protocol = self.state(operation, state)?;
            if protocol.group != Some(group)
                || protocol.field != Some(position)
                || protocol.write.is_none()
                || !seen.insert(position)
                || group_fields.get(&position) != Some(&state)
            {
                return Err(KernelVerifyError::InvalidGroup { operation, group });
            }
            let initial_ty = match self.descriptor(operation, state)? {
                StateDescriptor::Feedback { initial } => initial.ty(),
                _ => return Err(KernelVerifyError::InvalidFeedback { operation, state }),
            };
            if field.value.ty() != initial_ty {
                return Err(KernelVerifyError::InvalidGroup { operation, group });
            }
        }
        self.groups.entry(group).or_default().commit = Some(operation);
        Ok(())
    }

    fn verify_operation(
        &mut self,
        scope: &mut Scope,
        operation: OperationId,
        kind: &KernelOp,
        pure: bool,
        depth: usize,
    ) -> Result<(), KernelVerifyError> {
        if pure && !kind.is_pure() {
            return Err(KernelVerifyError::InvalidLazyBlock { operation });
        }
        match kind {
            KernelOp::Const { dst, value } => {
                if value.ty() != dst.ty() {
                    return Err(KernelVerifyError::TypeMismatch {
                        operation,
                        expected: dst.ty(),
                        actual: value.ty(),
                    });
                }
                if !value.is_finite() {
                    return Err(KernelVerifyError::NonFiniteConstant { operation });
                }
                let known = match value {
                    ScalarValue::F64(value) => Some(*value),
                    _ => None,
                };
                self.define(scope, operation, *dst, known)?;
            }
            KernelOp::Convert { op, dst, src } => {
                self.check_value(scope, operation, *src, None)?;
                let valid = match op {
                    ConversionOp::Copy => dst.ty() == src.ty(),
                    ConversionOp::F64ToF32 => {
                        src.ty() == ScalarType::F64 && dst.ty() == ScalarType::F32
                    }
                    ConversionOp::F32ToF64 => {
                        src.ty() == ScalarType::F32 && dst.ty() == ScalarType::F64
                    }
                    ConversionOp::U64ToF64 => {
                        src.ty() == ScalarType::U64 && dst.ty() == ScalarType::F64
                    }
                    ConversionOp::F64ToU64 => {
                        src.ty() == ScalarType::F64 && dst.ty() == ScalarType::U64
                    }
                    ConversionOp::U64ToF32 => {
                        src.ty() == ScalarType::U64 && dst.ty() == ScalarType::F32
                    }
                };
                if !valid {
                    return Err(KernelVerifyError::InvalidConversion { operation });
                }
                let known = if src.ty() == ScalarType::F64 {
                    scope.known_f64.get(&src.index()).copied().flatten()
                } else {
                    None
                };
                if *op == ConversionOp::F64ToU64 {
                    let Some(value) = known else {
                        return Err(KernelVerifyError::InvalidConversion { operation });
                    };
                    if !value.is_finite()
                        || !(0.0..=9_007_199_254_740_991.0).contains(&value)
                        || value.fract() != 0.0
                    {
                        return Err(KernelVerifyError::InvalidConversion { operation });
                    }
                }
                self.define(
                    scope,
                    operation,
                    *dst,
                    known.filter(|_| *op == ConversionOp::Copy),
                )?;
            }
            KernelOp::Neg { dst, src } => {
                self.check_value(scope, operation, *src, Some(dst.ty()))?;
                if dst.ty() == ScalarType::Bool {
                    return Err(KernelVerifyError::InvalidMathOperation { operation });
                }
                let known = if src.ty() == ScalarType::F64 {
                    scope
                        .known_f64
                        .get(&src.index())
                        .copied()
                        .flatten()
                        .map(|value| -value)
                } else {
                    None
                };
                self.define(scope, operation, *dst, known)?;
            }
            KernelOp::Binary { op, dst, lhs, rhs } => {
                let ty = self.check_same_type(scope, operation, *lhs, *rhs)?;
                if ty != dst.ty()
                    || ty == ScalarType::Bool
                    || (ty == ScalarType::U64 && *op == BinaryOp::Divide)
                {
                    return Err(KernelVerifyError::InvalidMathOperation { operation });
                }
                let known = if ty == ScalarType::F64 {
                    let lhs = scope.known_f64.get(&lhs.index()).copied().flatten();
                    let rhs = scope.known_f64.get(&rhs.index()).copied().flatten();
                    match (lhs, rhs) {
                        (Some(lhs), Some(rhs)) => Some(match op {
                            BinaryOp::Add => lhs + rhs,
                            BinaryOp::Subtract => lhs - rhs,
                            BinaryOp::Multiply => lhs * rhs,
                            BinaryOp::Divide => lhs / rhs,
                        }),
                        _ => None,
                    }
                } else {
                    None
                };
                self.define(scope, operation, *dst, known)?;
            }
            KernelOp::SampleRate { dst } => {
                if dst.ty() != ScalarType::F64 {
                    return Err(KernelVerifyError::TypeMismatch {
                        operation,
                        expected: ScalarType::F64,
                        actual: dst.ty(),
                    });
                }
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::EnsureFinite { dst, src } => {
                self.check_value(scope, operation, *src, Some(dst.ty()))?;
                if !matches!(dst.ty(), ScalarType::F32 | ScalarType::F64) {
                    return Err(KernelVerifyError::InvalidMathOperation { operation });
                }
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::Ensure { dst, condition } => {
                self.check_value(scope, operation, *condition, Some(ScalarType::Bool))?;
                if dst.ty() != ScalarType::Bool {
                    return Err(KernelVerifyError::TypeMismatch {
                        operation,
                        expected: ScalarType::Bool,
                        actual: dst.ty(),
                    });
                }
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::UnaryMath { op, dst, src } => {
                self.check_value(scope, operation, *src, Some(dst.ty()))?;
                if !matches!(dst.ty(), ScalarType::F32 | ScalarType::F64)
                    || (dst.ty() == ScalarType::F32
                        && matches!(op, UnaryMathOp::Exp | UnaryMathOp::Abs))
                {
                    return Err(KernelVerifyError::InvalidMathOperation { operation });
                }
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::MinMax { dst, lhs, rhs, .. } => {
                let ty = self.check_same_type(scope, operation, *lhs, *rhs)?;
                if ty != dst.ty() || !matches!(ty, ScalarType::F32 | ScalarType::F64) {
                    return Err(KernelVerifyError::InvalidMathOperation { operation });
                }
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::Compare {
                op: _,
                dst,
                lhs,
                rhs,
            } => {
                let ty = self.check_same_type(scope, operation, *lhs, *rhs)?;
                if dst.ty() != ScalarType::Bool || ty == ScalarType::Bool {
                    return Err(KernelVerifyError::InvalidMathOperation { operation });
                }
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::WordBinary { dst, lhs, rhs, .. } => {
                self.check_value(scope, operation, *lhs, Some(ScalarType::U64))?;
                self.check_value(scope, operation, *rhs, Some(ScalarType::U64))?;
                if dst.ty() != ScalarType::U64 {
                    return Err(KernelVerifyError::InvalidMathOperation { operation });
                }
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::Select {
                condition,
                dst,
                when_true,
                when_false,
            } => {
                self.check_value(scope, operation, *condition, Some(ScalarType::Bool))?;
                self.check_same_type(scope, operation, *when_true, *when_false)?;
                self.check_value(scope, operation, *when_true, Some(dst.ty()))?;
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::LazySelect {
                condition,
                dst,
                when_true,
                when_false,
            } => {
                self.check_value(scope, operation, *condition, Some(ScalarType::Bool))?;
                self.reserve_definition(operation, *dst)?;
                let true_output = self
                    .verify_block(*when_true, scope, operation, true, depth + 1)?
                    .0;
                let false_output = self
                    .verify_block(*when_false, scope, operation, true, depth + 1)?
                    .0;
                if true_output.ty() != dst.ty() || false_output.ty() != dst.ty() {
                    return Err(KernelVerifyError::InvalidLazyBlock { operation });
                }
                scope.initialized.insert(*dst);
                if dst.ty() == ScalarType::F64 {
                    scope.known_f64.insert(dst.index(), None);
                }
            }
            KernelOp::Phase {
                dst,
                frequency,
                state,
            } => {
                self.check_value(scope, operation, *frequency, Some(ScalarType::F32))?;
                if dst.ty() != ScalarType::F64
                    || !matches!(self.descriptor(operation, *state)?, StateDescriptor::Phase)
                {
                    return Err(KernelVerifyError::InvalidFeedback {
                        operation,
                        state: *state,
                    });
                }
                self.use_unique_state(operation, *state)?;
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::PhaseWithReset {
                dst,
                reset,
                frequency,
                state,
            } => {
                self.check_value(scope, operation, *reset, Some(ScalarType::Bool))?;
                self.check_value(scope, operation, *frequency, Some(ScalarType::F32))?;
                if dst.ty() != ScalarType::F64
                    || !matches!(self.descriptor(operation, *state)?, StateDescriptor::Phase)
                {
                    return Err(KernelVerifyError::InvalidFeedback {
                        operation,
                        state: *state,
                    });
                }
                self.use_unique_state(operation, *state)?;
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::PhaseStep { dst, frequency } => {
                self.check_value(scope, operation, *frequency, Some(ScalarType::F32))?;
                if dst.ty() != ScalarType::F64 {
                    return Err(KernelVerifyError::InvalidMathOperation { operation });
                }
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::Delay { dst, input, state } => {
                self.check_value(scope, operation, *input, Some(ScalarType::F32))?;
                if dst.ty() != ScalarType::F32
                    || !matches!(
                        self.descriptor(operation, *state)?,
                        StateDescriptor::Delay { frames: 1.. }
                    )
                {
                    return Err(KernelVerifyError::InvalidFeedback {
                        operation,
                        state: *state,
                    });
                }
                self.use_unique_state(operation, *state)?;
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::FeedbackRead { dst, state } => {
                self.use_unique_state(operation, *state)?;
                let initial_ty = match self.descriptor(operation, *state)? {
                    StateDescriptor::Feedback { initial } => initial.ty(),
                    _ => {
                        return Err(KernelVerifyError::InvalidFeedback {
                            operation,
                            state: *state,
                        });
                    }
                };
                if initial_ty != dst.ty() || initial_ty == ScalarType::Bool {
                    return Err(KernelVerifyError::InvalidFeedback {
                        operation,
                        state: *state,
                    });
                }
                let protocol = self.state(operation, *state)?;
                protocol.read = Some(operation);
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::FeedbackWrite { dst, value, state } => {
                self.check_value(scope, operation, *value, Some(dst.ty()))?;
                let protocol = self.state(operation, *state)?;
                if protocol.read.is_none()
                    || protocol.write.is_some()
                    || protocol.group.is_some()
                    || protocol.field.is_some()
                {
                    return Err(KernelVerifyError::InvalidFeedback {
                        operation,
                        state: *state,
                    });
                }
                let initial_ty = match self.descriptor(operation, *state)? {
                    StateDescriptor::Feedback { initial } => initial.ty(),
                    _ => {
                        return Err(KernelVerifyError::InvalidFeedback {
                            operation,
                            state: *state,
                        });
                    }
                };
                if initial_ty != value.ty() {
                    return Err(KernelVerifyError::InvalidFeedback {
                        operation,
                        state: *state,
                    });
                }
                self.state(operation, *state)?.write = Some(operation);
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::FeedbackGroupRead {
                group,
                field,
                dst,
                state,
            } => {
                self.verify_group_read(operation, *group, *field, *dst, *state)?;
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::FeedbackGroupWrite {
                group,
                field,
                dst,
                value,
                state,
            } => {
                self.check_value(scope, operation, *value, Some(dst.ty()))?;
                self.verify_group_write(operation, *group, *field, *value, *state)?;
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::FeedbackGroupCommit {
                group,
                fields,
                outputs,
            } => {
                self.verify_group_commit(scope, operation, *group, fields, outputs)?;
            }
            KernelOp::BoundsCheck { dst, index, .. } => {
                self.check_value(scope, operation, *index, Some(ScalarType::U64))?;
                if dst.ty() != ScalarType::U64 {
                    return Err(KernelVerifyError::TypeMismatch {
                        operation,
                        expected: ScalarType::U64,
                        actual: dst.ty(),
                    });
                }
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::StoreGet {
                dst,
                store,
                index,
                leaf,
            } => {
                self.check_value(scope, operation, *index, Some(ScalarType::U64))?;
                let Some(descriptor) = self.kernel.stores.get(*store) else {
                    return Err(KernelVerifyError::InvalidStore {
                        operation,
                        store: *store,
                    });
                };
                let Some(expected) = descriptor.leaf_types.get(*leaf) else {
                    return Err(KernelVerifyError::InvalidStore {
                        operation,
                        store: *store,
                    });
                };
                let expected = store_scalar_type(*expected);
                if dst.ty() != expected {
                    return Err(KernelVerifyError::TypeMismatch {
                        operation,
                        expected,
                        actual: dst.ty(),
                    });
                }
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::StoreSet {
                store,
                index,
                values,
            } => {
                self.check_value(scope, operation, *index, Some(ScalarType::U64))?;
                let Some(descriptor) = self.kernel.stores.get(*store) else {
                    return Err(KernelVerifyError::InvalidStore {
                        operation,
                        store: *store,
                    });
                };
                if values.len() != descriptor.leaf_types.len() {
                    return Err(KernelVerifyError::InvalidStore {
                        operation,
                        store: *store,
                    });
                }
                for (value, expected) in values.iter().zip(&descriptor.leaf_types) {
                    self.check_value(scope, operation, *value, Some(store_scalar_type(*expected)))?;
                }
            }
            KernelOp::SeqWrite {
                sequence,
                element,
                values,
            } => {
                let Some(descriptor) = self.kernel.sequences.get(*sequence) else {
                    return Err(KernelVerifyError::InvalidSequence {
                        operation,
                        sequence: *sequence,
                    });
                };
                if *element >= descriptor.capacity || values.len() != descriptor.leaf_types.len() {
                    return Err(KernelVerifyError::InvalidSequence {
                        operation,
                        sequence: *sequence,
                    });
                }
                for (value, expected) in values.iter().zip(&descriptor.leaf_types) {
                    self.check_value(scope, operation, *value, Some(store_scalar_type(*expected)))?;
                }
            }
            KernelOp::SeqGet {
                dst,
                sequence,
                index,
                leaf,
            } => {
                self.check_value(scope, operation, *index, Some(ScalarType::U64))?;
                let Some(descriptor) = self.kernel.sequences.get(*sequence) else {
                    return Err(KernelVerifyError::InvalidSequence {
                        operation,
                        sequence: *sequence,
                    });
                };
                let Some(expected) = descriptor.leaf_types.get(*leaf) else {
                    return Err(KernelVerifyError::InvalidSequence {
                        operation,
                        sequence: *sequence,
                    });
                };
                let expected = store_scalar_type(*expected);
                if dst.ty() != expected {
                    return Err(KernelVerifyError::TypeMismatch {
                        operation,
                        expected,
                        actual: dst.ty(),
                    });
                }
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::EventLength { dst, stream } => {
                if stream >= &self.kernel.events.len() || dst.ty() != ScalarType::U64 {
                    return Err(KernelVerifyError::InvalidEvent {
                        operation,
                        stream: *stream,
                    });
                }
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::EventRead {
                dst,
                index,
                control,
                leaf,
            } => {
                self.check_value(scope, operation, *index, Some(ScalarType::U64))?;
                let Some(descriptor) = self
                    .event_loops
                    .get(control)
                    .map(|index| &self.kernel.event_loops[*index])
                else {
                    return Err(KernelVerifyError::InvalidEvent {
                        operation,
                        stream: usize::MAX,
                    });
                };
                if !self
                    .active_event_loops
                    .iter()
                    .any(|(loop_control, loop_index)| {
                        *loop_control == *control && *loop_index == *index
                    })
                {
                    return Err(KernelVerifyError::InvalidEvent {
                        operation,
                        stream: descriptor.stream,
                    });
                }
                let Some(expected) = descriptor.leaf_types.get(*leaf) else {
                    return Err(KernelVerifyError::InvalidEvent {
                        operation,
                        stream: descriptor.stream,
                    });
                };
                let expected = event_scalar_type(*expected);
                if dst.ty() != expected {
                    return Err(KernelVerifyError::TypeMismatch {
                        operation,
                        expected,
                        actual: dst.ty(),
                    });
                }
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::Emit {
                call,
                stream,
                values,
            } => {
                let Some(descriptor) = self.kernel.events.get(*stream) else {
                    return Err(KernelVerifyError::InvalidEvent {
                        operation,
                        stream: *stream,
                    });
                };
                let Some(payload) = self.kernel.emit_payloads.get(*call) else {
                    return Err(KernelVerifyError::InvalidEmit {
                        operation,
                        call: *call,
                    });
                };
                if !self.emits.insert(*call)
                    || values.len() != payload.len()
                    || payload.as_slice() != descriptor.payload_leaves.as_slice()
                {
                    return Err(KernelVerifyError::InvalidEmit {
                        operation,
                        call: *call,
                    });
                }
                for (value, ty) in values.iter().zip(payload) {
                    self.check_value(scope, operation, *value, Some(event_scalar_type(*ty)))?;
                }
            }
            KernelOp::EmitResult { dst, call, leaf } => {
                if *leaf >= crate::event::EVENT_RESULT_LEAVES || !self.emits.contains(call) {
                    return Err(KernelVerifyError::InvalidEmit {
                        operation,
                        call: *call,
                    });
                }
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::Schedule {
                call,
                scheduler,
                at,
                values,
            } => {
                self.check_value(scope, operation, *at, Some(ScalarType::U64))?;
                let Some(descriptor) = self.kernel.events.get(*scheduler) else {
                    return Err(KernelVerifyError::InvalidEvent {
                        operation,
                        stream: *scheduler,
                    });
                };
                let Some(payload) = self.kernel.emit_payloads.get(*call) else {
                    return Err(KernelVerifyError::InvalidEmit {
                        operation,
                        call: *call,
                    });
                };
                if descriptor.direction != EventDirection::Scheduler
                    || !self.emits.insert(*call)
                    || values.len() != payload.len()
                    || payload.as_slice() != descriptor.payload_leaves.as_slice()
                {
                    return Err(KernelVerifyError::InvalidEmit {
                        operation,
                        call: *call,
                    });
                }
                for (value, ty) in values.iter().zip(payload) {
                    self.check_value(scope, operation, *value, Some(event_scalar_type(*ty)))?;
                }
            }
            KernelOp::Cancel { dst, scheduler, id } => {
                self.check_value(scope, operation, *id, Some(ScalarType::U64))?;
                if self
                    .kernel
                    .events
                    .get(*scheduler)
                    .is_none_or(|descriptor| descriptor.direction != EventDirection::Scheduler)
                {
                    return Err(KernelVerifyError::InvalidEvent {
                        operation,
                        stream: *scheduler,
                    });
                }
                if dst.ty() != ScalarType::Bool {
                    return Err(KernelVerifyError::TypeMismatch {
                        operation,
                        expected: ScalarType::Bool,
                        actual: dst.ty(),
                    });
                }
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::Reschedule {
                call,
                scheduler,
                id,
                new_at,
            } => {
                self.check_value(scope, operation, *id, Some(ScalarType::U64))?;
                self.check_value(scope, operation, *new_at, Some(ScalarType::U64))?;
                if self
                    .kernel
                    .events
                    .get(*scheduler)
                    .is_none_or(|descriptor| descriptor.direction != EventDirection::Scheduler)
                    || self
                        .kernel
                        .emit_payloads
                        .get(*call)
                        .is_none_or(|payload| !payload.is_empty())
                    || !self.emits.insert(*call)
                {
                    return Err(KernelVerifyError::InvalidEmit {
                        operation,
                        call: *call,
                    });
                }
            }
            KernelOp::Find {
                call,
                scheduler,
                id,
            } => {
                self.check_value(scope, operation, *id, Some(ScalarType::U64))?;
                let Some(descriptor) = self.kernel.events.get(*scheduler) else {
                    return Err(KernelVerifyError::InvalidEvent {
                        operation,
                        stream: *scheduler,
                    });
                };
                let Some(payload) = self.kernel.emit_payloads.get(*call) else {
                    return Err(KernelVerifyError::InvalidEmit {
                        operation,
                        call: *call,
                    });
                };
                if descriptor.direction != EventDirection::Scheduler
                    || !self.emits.insert(*call)
                    || payload.as_slice() != descriptor.payload_leaves.as_slice()
                {
                    return Err(KernelVerifyError::InvalidEmit {
                        operation,
                        call: *call,
                    });
                }
                self.find_calls.insert(*call, *scheduler);
            }
            KernelOp::Clear { dst, scheduler } => {
                if self
                    .kernel
                    .events
                    .get(*scheduler)
                    .is_none_or(|descriptor| descriptor.direction != EventDirection::Scheduler)
                {
                    return Err(KernelVerifyError::InvalidEvent {
                        operation,
                        stream: *scheduler,
                    });
                }
                if dst.ty() != ScalarType::U64 {
                    return Err(KernelVerifyError::TypeMismatch {
                        operation,
                        expected: ScalarType::U64,
                        actual: dst.ty(),
                    });
                }
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::EventResultPayload { dst, call, leaf } => {
                let Some(scheduler) = self.find_calls.get(call).copied() else {
                    return Err(KernelVerifyError::InvalidEmit {
                        operation,
                        call: *call,
                    });
                };
                let Some(expected) = self.kernel.events[scheduler]
                    .payload_leaves
                    .get(*leaf)
                    .copied()
                    .map(event_scalar_type)
                else {
                    return Err(KernelVerifyError::InvalidEmit {
                        operation,
                        call: *call,
                    });
                };
                if dst.ty() != expected {
                    return Err(KernelVerifyError::TypeMismatch {
                        operation,
                        expected,
                        actual: dst.ty(),
                    });
                }
                self.define(scope, operation, *dst, None)?;
            }
            KernelOp::BoundedLoop {
                length,
                index,
                initial,
                accumulators,
                next,
                body,
                body_outputs,
                read_only,
                control,
                event,
            } => {
                match event {
                    Some(stream)
                        if self.event_loops.get(control).is_some_and(|index| {
                            self.kernel.event_loops[*index].stream == *stream
                        }) => {}
                    Some(stream) => {
                        return Err(KernelVerifyError::InvalidEvent {
                            operation,
                            stream: *stream,
                        });
                    }
                    None if self.event_loops.contains_key(control) => {
                        return Err(KernelVerifyError::InvalidEvent {
                            operation,
                            stream: usize::MAX,
                        });
                    }
                    None => {}
                }
                if let Some(stream) = event
                    && !self.kernel_event_loop_controls.insert(*control)
                {
                    return Err(KernelVerifyError::InvalidEvent {
                        operation,
                        stream: *stream,
                    });
                }
                if index.ty() != ScalarType::U64 {
                    return Err(KernelVerifyError::TypeMismatch {
                        operation,
                        expected: ScalarType::U64,
                        actual: index.ty(),
                    });
                }
                self.check_value(scope, operation, *length, Some(ScalarType::U64))?;
                if initial.len() != accumulators.len()
                    || accumulators.len() != next.len()
                    || next.len() != body_outputs.len()
                    || (*read_only && !self.block_read_only(*body))
                {
                    return Err(KernelVerifyError::InvalidControlFlow { operation });
                }
                self.reserve_definition(operation, *index)?;
                for accumulator in accumulators.iter().chain(next) {
                    self.reserve_definition(operation, *accumulator)?;
                }
                for (initial, accumulator) in initial.iter().zip(accumulators) {
                    self.check_value(scope, operation, *initial, Some(accumulator.ty()))?;
                }
                let mut body_scope = scope.clone();
                body_scope.initialized.insert(*index);
                body_scope.initialized.extend(accumulators.iter().copied());
                if event.is_some() {
                    self.active_event_loops.push((*control, *index));
                }
                let body_result =
                    self.verify_block(*body, &body_scope, operation, false, depth + 1);
                if event.is_some() {
                    self.active_event_loops.pop();
                }
                let body_scope = body_result?.1;
                for ((output, accumulator), next) in body_outputs.iter().zip(accumulators).zip(next)
                {
                    self.check_value(&body_scope, operation, *output, Some(accumulator.ty()))?;
                    if next.ty() != accumulator.ty() {
                        return Err(KernelVerifyError::TypeMismatch {
                            operation,
                            expected: accumulator.ty(),
                            actual: next.ty(),
                        });
                    }
                }
                scope.initialized.insert(*index);
                scope.initialized.extend(accumulators.iter().copied());
                scope.initialized.extend(next.iter().copied());
            }
            KernelOp::RuntimeMatch { arms, results } => {
                if arms.is_empty() {
                    return Err(KernelVerifyError::InvalidControlFlow { operation });
                }
                for result in results {
                    self.reserve_definition(operation, *result)?;
                }
                for arm in arms {
                    if let Some(condition) = arm.condition {
                        self.check_value(scope, operation, condition, Some(ScalarType::Bool))?;
                    }
                    if arm.outputs.len() != results.len() {
                        return Err(KernelVerifyError::InvalidControlFlow { operation });
                    }
                    let arm_scope = self
                        .verify_block(arm.body, scope, operation, false, depth + 1)?
                        .1;
                    for (output, result) in arm.outputs.iter().zip(results) {
                        self.check_value(&arm_scope, operation, *output, Some(result.ty()))?;
                    }
                }
                scope.initialized.extend(results.iter().copied());
            }
            KernelOp::SetOutput { src } => {
                self.check_value(scope, operation, *src, Some(ScalarType::F32))?;
                if self.kernel.output != KernelOutput::Mono {
                    return Err(KernelVerifyError::OutputLayoutMismatch);
                }
                self.outputs += 1;
            }
            KernelOp::SetStereoOutput { left, right } => {
                self.check_value(scope, operation, *left, Some(ScalarType::F32))?;
                self.check_value(scope, operation, *right, Some(ScalarType::F32))?;
                if self.kernel.output != KernelOutput::Stereo {
                    return Err(KernelVerifyError::OutputLayoutMismatch);
                }
                self.outputs += 1;
            }
        }
        Ok(())
    }

    fn verify_block(
        &mut self,
        block: BlockId,
        outer: &Scope,
        parent_operation: OperationId,
        pure: bool,
        depth: usize,
    ) -> Result<(ValueId, Scope), KernelVerifyError> {
        if depth > MAX_LAZY_DEPTH {
            return Err(KernelVerifyError::LazyDepthLimit);
        }
        if !self.visited.insert(block.index()) {
            return Err(KernelVerifyError::InvalidControlFlow {
                operation: parent_operation,
            });
        }
        let Some(operations) = self
            .kernel
            .blocks
            .get(block.index())
            .map(|block| block.operations.clone())
        else {
            return Err(KernelVerifyError::UnknownBlock {
                operation: parent_operation,
                block,
            });
        };
        let mut scope = outer.clone();
        for operation in operations {
            if operation.id.index() != self.expected_operation {
                return Err(KernelVerifyError::InvalidOperationId {
                    expected: self.expected_operation,
                    actual: operation.id,
                });
            }
            let source = self
                .kernel
                .source_instructions
                .get(self.expected_operation)
                .copied()
                .ok_or(KernelVerifyError::SourceInstructionCount {
                    instructions: self.expected_operation + 1,
                    mappings: self.kernel.source_instructions.len(),
                })?;
            if source >= self.kernel.source_instruction_count {
                return Err(KernelVerifyError::InvalidSourceInstruction {
                    operation: operation.id,
                    instruction: source,
                });
            }
            self.expected_operation += 1;
            self.verify_operation(&mut scope, operation.id, &operation.kind, pure, depth)?;
        }
        let output = self.kernel.blocks[block.index()].output;
        let output = match (pure, output) {
            (true, Some(output)) => {
                if !scope.initialized.contains(&output) {
                    return Err(KernelVerifyError::InvalidLazyBlock {
                        operation: parent_operation,
                    });
                }
                output
            }
            (false, None) => ValueId::new(0, ScalarType::F32),
            _ => {
                return Err(KernelVerifyError::InvalidLazyBlock {
                    operation: parent_operation,
                });
            }
        };
        Ok((output, scope))
    }

    fn finish(self) -> Result<(), KernelVerifyError> {
        if self.visited.len() != self.kernel.blocks.len()
            || self.expected_operation != self.kernel.source_instructions.len()
        {
            return Err(KernelVerifyError::InvalidControlFlow {
                operation: OperationId::new(self.expected_operation),
            });
        }
        for ty in [
            ScalarType::F32,
            ScalarType::F64,
            ScalarType::U64,
            ScalarType::Bool,
        ] {
            let defined = self.defined.iter().filter(|value| value.ty() == ty).count();
            let declared = self.kernel.value_counts.count(ty);
            if defined != declared {
                let value = ValueId::new(defined, ty);
                return Err(KernelVerifyError::MissingValueDefinition(value));
            }
        }
        if self.outputs == 0 {
            return Err(KernelVerifyError::MissingOutput);
        }
        if self.outputs != 1 {
            return Err(KernelVerifyError::OutputLayoutMismatch);
        }
        let last = self
            .kernel
            .blocks
            .get(self.kernel.entry.index())
            .and_then(|block| block.operations.last());
        if !matches!(
            last.map(|operation| &operation.kind),
            Some(KernelOp::SetOutput { .. } | KernelOp::SetStereoOutput { .. })
        ) {
            return Err(KernelVerifyError::NonFinalOutput {
                operation: last
                    .map(|operation| operation.id)
                    .unwrap_or(OperationId::new(0)),
            });
        }
        for (index, protocol) in self.states.iter().enumerate() {
            let state = StateId::new(index);
            if !protocol.used {
                return Err(KernelVerifyError::MissingState(state));
            }
            match self.kernel.states[index] {
                StateDescriptor::Feedback { .. } => {
                    if protocol.read.is_none() || protocol.write.is_none() {
                        return Err(KernelVerifyError::InvalidFeedback {
                            operation: protocol.read.unwrap_or(OperationId::new(0)),
                            state,
                        });
                    }
                }
                StateDescriptor::Phase | StateDescriptor::Delay { .. } => {}
            }
        }
        for (index, (group, protocol)) in self.groups.into_iter().enumerate() {
            if group.index() != index {
                return Err(KernelVerifyError::InvalidGroup {
                    operation: OperationId::new(self.expected_operation),
                    group,
                });
            }
            if protocol.commit.is_none() {
                return Err(KernelVerifyError::MissingGroupCommit { group });
            }
        }
        Ok(())
    }
}

fn verify_events(kernel: &FrameKernelIr) -> Result<(), KernelVerifyError> {
    let mut queues = BTreeSet::new();
    for descriptor in &kernel.events {
        if !queues.insert(descriptor.id) {
            return Err(KernelVerifyError::InvalidEvent {
                operation: OperationId::new(0),
                stream: descriptor.id.index(),
            });
        }
    }
    let mut loops = BTreeMap::new();
    for descriptor in &kernel.event_loops {
        let valid_stream = kernel.events.get(descriptor.stream).is_some_and(|stream| {
            stream.capacity == descriptor.capacity
                && stream.leaves_per_event() == descriptor.leaves_per_event
                && stream.leaf_types().collect::<Vec<_>>() == descriptor.leaf_types
        });
        if !valid_stream || loops.insert(descriptor.control, ()).is_some() {
            return Err(KernelVerifyError::InvalidEvent {
                operation: OperationId::new(0),
                stream: descriptor.stream,
            });
        }
    }
    Ok(())
}

pub fn verify(kernel: &FrameKernelIr) -> Result<(), KernelVerifyError> {
    verify_events(kernel)?;
    if kernel.entry.index() >= kernel.blocks.len() {
        return Err(KernelVerifyError::UnknownBlock {
            operation: OperationId::new(0),
            block: kernel.entry,
        });
    }
    if let Some(origins) = &kernel.origins
        && origins.len() != kernel.source_instructions.len()
    {
        return Err(KernelVerifyError::OriginCount {
            operations: kernel.source_instructions.len(),
            origins: origins.len(),
        });
    }
    for ty in [
        ScalarType::F32,
        ScalarType::F64,
        ScalarType::U64,
        ScalarType::Bool,
    ] {
        checked_bytes(kernel.value_counts.count(ty), ty.size())?;
    }
    let mut delay_frames = 0_usize;
    for state in &kernel.states {
        match state {
            StateDescriptor::Phase => {}
            StateDescriptor::Delay { frames } => {
                if *frames == 0 {
                    return Err(KernelVerifyError::ResourceOverflow);
                }
                checked_bytes(*frames, size_of::<f32>())?;
                delay_frames = delay_frames
                    .checked_add(*frames)
                    .ok_or(KernelVerifyError::ResourceOverflow)?;
            }
            StateDescriptor::Feedback { initial } => {
                if !initial.is_finite() || initial.ty() == ScalarType::Bool {
                    return Err(KernelVerifyError::InvalidFeedback {
                        operation: OperationId::new(0),
                        state: StateId::new(0),
                    });
                }
            }
        }
    }
    checked_bytes(delay_frames, size_of::<f32>())?;
    checked_bytes(kernel.event_memory_bytes, 1)?;
    for (store_index, store) in kernel.stores.iter().enumerate() {
        let expected = usize::try_from(store.capacity)
            .ok()
            .and_then(|capacity| capacity.checked_mul(store.leaves_per_element));
        if store.leaves_per_element != store.leaf_types.len()
            || expected != Some(store.initial.len())
        {
            return Err(KernelVerifyError::InvalidStore {
                operation: OperationId::new(0),
                store: store_index,
            });
        }
        for (leaf, initial) in store.initial.iter().enumerate() {
            let ty = store.leaf_types[leaf % store.leaves_per_element.max(1)];
            let matches = matches!(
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
            if !matches || !finite {
                return Err(KernelVerifyError::InvalidStore {
                    operation: OperationId::new(0),
                    store: store_index,
                });
            }
        }
    }

    for (sequence_index, sequence) in kernel.sequences.iter().enumerate() {
        let expected = usize::try_from(sequence.capacity)
            .ok()
            .and_then(|capacity| capacity.checked_mul(sequence.leaves_per_element));
        if sequence.leaves_per_element != sequence.leaf_types.len() || expected.is_none() {
            return Err(KernelVerifyError::InvalidSequence {
                operation: OperationId::new(0),
                sequence: sequence_index,
            });
        }
    }

    let mut verifier = Verifier::new(kernel);
    verifier.verify_block(
        kernel.entry,
        &Scope::default(),
        OperationId::new(0),
        false,
        0,
    )?;
    let emit_count = verifier.emits.len();
    let loop_control_count = verifier.kernel_event_loop_controls.len();
    verifier.finish()?;
    if emit_count != kernel.emit_payloads.len() {
        return Err(KernelVerifyError::InvalidEmit {
            operation: OperationId::new(0),
            call: kernel.emit_payloads.len(),
        });
    }
    if loop_control_count != kernel.event_loops.len() {
        return Err(KernelVerifyError::InvalidEvent {
            operation: OperationId::new(0),
            stream: usize::MAX,
        });
    }
    if kernel_event_memory_budget(kernel) != Some(kernel.event_memory_bytes) {
        return Err(KernelVerifyError::InvalidEvent {
            operation: OperationId::new(0),
            stream: usize::MAX,
        });
    }
    Ok(())
}

fn scalar_event_budget_type(ty: ScalarType) -> EventScalarType {
    match ty {
        ScalarType::F32 => EventScalarType::Sig,
        ScalarType::F64 => EventScalarType::Sig64,
        ScalarType::U64 => EventScalarType::U64,
        ScalarType::Bool => EventScalarType::Bool,
    }
}

fn kernel_block_loop_control_bytes(
    ir: &FrameKernelIr,
    block: BlockId,
    memo: &mut [Option<usize>],
    depth: usize,
) -> Option<usize> {
    if depth > ir.blocks.len() {
        return None;
    }
    if let Some(cached) = memo.get(block.index()).copied().flatten() {
        return Some(cached);
    }
    let mut maximum = 0_usize;
    for operation in &ir.blocks.get(block.index())?.operations {
        match &operation.kind {
            KernelOp::BoundedLoop {
                accumulators,
                next,
                body,
                event,
                ..
            } => {
                let acc_pairs = accumulators
                    .iter()
                    .map(|value| scalar_budget_layout(scalar_event_budget_type(value.ty())))
                    .collect::<Vec<_>>();
                let next_sizes = next.iter().try_fold(0_usize, |sum, value| {
                    sum.checked_add(scalar_budget_layout(scalar_event_budget_type(value.ty())).0)
                })?;
                let snapshot = match event {
                    Some(stream) => loop_snapshot_budget_bytes(ir.events.get(*stream)?)?,
                    None => 0,
                };
                let frame = loop_frame_budget_bytes(snapshot, &acc_pairs, next_sizes)?;
                let nested = kernel_block_loop_control_bytes(ir, *body, memo, depth + 1)?;
                maximum = maximum.max(frame.checked_add(nested)?);
            }
            KernelOp::RuntimeMatch { arms, .. } => {
                for arm in arms {
                    maximum = maximum.max(kernel_block_loop_control_bytes(
                        ir,
                        arm.body,
                        memo,
                        depth + 1,
                    )?);
                }
            }
            KernelOp::LazySelect {
                when_true,
                when_false,
                ..
            } => {
                let left = kernel_block_loop_control_bytes(ir, *when_true, memo, depth + 1)?;
                let right = kernel_block_loop_control_bytes(ir, *when_false, memo, depth + 1)?;
                maximum = maximum.max(left.max(right));
            }
            _ => {}
        }
    }
    if let Some(slot) = memo.get_mut(block.index()) {
        *slot = Some(maximum);
    }
    Some(maximum)
}

pub(crate) fn kernel_event_memory_budget(ir: &FrameKernelIr) -> Option<usize> {
    ir.blocks.get(ir.entry.index())?;
    let mut memo = vec![None; ir.blocks.len()];
    let control_bytes = kernel_block_loop_control_bytes(ir, ir.entry, &mut memo, 0)?;
    event_budget_sum(
        &ir.events,
        bytecode_store_budget_terms(&ir.stores).into_iter(),
        bytecode_sequence_budget_terms(&ir.sequences).into_iter(),
        ir.emit_payloads.len(),
        control_bytes,
    )
}

pub fn resources(kernel: &FrameKernelIr) -> Result<KernelResources, KernelVerifyError> {
    verify(kernel)?;
    let mut state_bytes = 0_usize;
    let mut delay_buffer_frames = 0_usize;
    for state in &kernel.states {
        let bytes = match state {
            StateDescriptor::Phase => size_of::<f64>(),
            StateDescriptor::Delay { frames } => {
                delay_buffer_frames = delay_buffer_frames
                    .checked_add(*frames)
                    .ok_or(KernelVerifyError::ResourceOverflow)?;
                size_of::<usize>()
            }
            StateDescriptor::Feedback { initial } => initial.ty().size() * 2,
        };
        state_bytes = state_bytes
            .checked_add(bytes)
            .ok_or(KernelVerifyError::ResourceOverflow)?;
    }
    Ok(KernelResources {
        values: kernel.value_counts,
        state_slots: kernel.states.len(),
        state_bytes,
        delay_buffer_frames,
        operations: kernel.operation_count(),
        blocks: kernel.blocks.len(),
    })
}

fn checked_bytes(count: usize, size: usize) -> Result<usize, KernelVerifyError> {
    let bytes = count
        .checked_mul(size)
        .ok_or(KernelVerifyError::ResourceOverflow)?;
    if bytes > isize::MAX as usize {
        return Err(KernelVerifyError::ResourceOverflow);
    }
    Ok(bytes)
}

pub fn verify_origins(
    kernel: &FrameKernelIr,
    sources: &SourceMap,
) -> Result<(), KernelVerifyError> {
    verify(kernel)?;
    if let Some(origins) = &kernel.origins {
        for (index, origin) in origins.iter().enumerate() {
            if !origin_is_valid(sources, origin) {
                return Err(KernelVerifyError::InvalidOrigin {
                    operation: OperationId::new(index),
                });
            }
        }
    }
    Ok(())
}

fn origin_is_valid(sources: &SourceMap, origin: &NodeOrigin) -> bool {
    span_is_valid(sources, origin.primary)
        && origin
            .inlined_from
            .iter()
            .all(|call| span_is_valid(sources, call.call_span))
}

fn span_is_valid(sources: &SourceMap, span: SourceSpan) -> bool {
    let Some(source) = sources.get(span.source()) else {
        return false;
    };
    let text = source.text();
    span.start() <= span.end()
        && span.end() <= text.len()
        && text.is_char_boundary(span.start())
        && text.is_char_boundary(span.end())
}
