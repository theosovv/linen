use crate::{
    bytecode::{BinaryOp, MinMaxOp, UnaryMathOp},
    event::{EventConfig, OfflineEventInput},
    ir::{CompareOp, WordOp},
    vm::{VmConfig, VmRuntimeError},
};

use super::{
    BlockId, ConversionOp, FrameKernelIr, KernelCreateError, KernelOp, KernelState, OperationId,
    ScalarValue, StoreOperation, ValueId, event_to_scalar, scalar_to_event, verify,
};

#[derive(Clone, Debug)]
pub struct FrameKernel {
    ir: FrameKernelIr,
    state: KernelState,
}

impl FrameKernel {
    pub fn new(ir: &FrameKernelIr, config: VmConfig) -> Result<Self, KernelCreateError> {
        Self::new_with_event_config(ir, config, &EventConfig::default())
    }

    pub fn new_with_event_config(
        ir: &FrameKernelIr,
        config: VmConfig,
        event_config: &EventConfig,
    ) -> Result<Self, KernelCreateError> {
        verify(ir)?;
        let state = KernelState::new_with_event_config(ir, config, event_config)?;
        Ok(Self {
            ir: ir.clone(),
            state,
        })
    }

    pub fn from_ir(ir: FrameKernelIr, config: VmConfig) -> Result<Self, KernelCreateError> {
        Self::from_ir_with_event_config(ir, config, &EventConfig::default())
    }

    pub fn from_ir_with_event_config(
        ir: FrameKernelIr,
        config: VmConfig,
        event_config: &EventConfig,
    ) -> Result<Self, KernelCreateError> {
        verify(&ir)?;
        let state = KernelState::new_with_event_config(&ir, config, event_config)?;
        Ok(Self { ir, state })
    }

    pub const fn ir(&self) -> &FrameKernelIr {
        &self.ir
    }

    pub const fn state(&self) -> &KernelState {
        &self.state
    }

    pub const fn event_state(&self) -> &crate::event::EventState {
        self.state.event_state()
    }

    pub fn event_state_mut(&mut self) -> &mut crate::event::EventState {
        self.state.event_state_mut()
    }

    pub const fn config(&self) -> VmConfig {
        self.state.config()
    }

    pub const fn sample_index(&self) -> u64 {
        self.state.sample_index()
    }

    pub fn reset(&mut self) {
        self.state.reset();
    }

    pub fn render_into(&mut self, output: &mut [f32]) -> Result<(), super::KernelRuntimeError> {
        let ir = &self.ir;
        render_with_state(
            ir,
            &mut self.state,
            output,
            None,
            |state, frame, sample_index| {
                execute_block(ir, self.ir.entry, state, frame, sample_index)
            },
        )
    }

    pub fn render_with_events_into(
        &mut self,
        input: &mut OfflineEventInput,
        output: &mut [f32],
    ) -> Result<(), super::KernelRuntimeError> {
        let ir = &self.ir;
        render_with_state(
            ir,
            &mut self.state,
            output,
            Some(input),
            |state, frame, sample_index| {
                execute_block(ir, self.ir.entry, state, frame, sample_index)
            },
        )
    }

    pub fn render_with<F>(
        &mut self,
        output: &mut [f32],
        execute: F,
    ) -> Result<(), super::KernelRuntimeError>
    where
        F: FnMut(&mut KernelState, usize, u64) -> Result<(), super::KernelRuntimeError>,
    {
        render_with_state(&self.ir, &mut self.state, output, None, execute)
    }

    pub fn render_with_events<F>(
        &mut self,
        input: &mut OfflineEventInput,
        output: &mut [f32],
        execute: F,
    ) -> Result<(), super::KernelRuntimeError>
    where
        F: FnMut(&mut KernelState, usize, u64) -> Result<(), super::KernelRuntimeError>,
    {
        render_with_state(&self.ir, &mut self.state, output, Some(input), execute)
    }

    pub fn map_runtime_error(&self, error: super::KernelRuntimeError) -> VmRuntimeError {
        map_runtime_error(&self.ir, error)
    }
}

fn render_with_state<F>(
    ir: &FrameKernelIr,
    state: &mut KernelState,
    output: &mut [f32],
    mut input: Option<&mut OfflineEventInput>,
    mut execute: F,
) -> Result<(), super::KernelRuntimeError>
where
    F: FnMut(&mut KernelState, usize, u64) -> Result<(), super::KernelRuntimeError>,
{
    use super::KernelRuntimeError;

    if state.poisoned {
        return Err(KernelRuntimeError::Poisoned);
    }
    if output.is_empty() {
        return Ok(());
    }
    let channels = ir.output.channels();
    if channels == 2 && !output.len().is_multiple_of(2) {
        return Err(KernelRuntimeError::InvalidInterleavedBlock {
            length: output.len(),
        });
    }
    let frames = output.len() / channels;
    if frames > state.config.block_size {
        return Err(KernelRuntimeError::BlockTooLarge {
            requested: frames,
            maximum: state.config.block_size,
        });
    }
    let block_start = state.sample_index;
    let block_length =
        u64::try_from(frames).map_err(|_| KernelRuntimeError::SampleIndexOverflow)?;
    let next_sample_index = block_start
        .checked_add(block_length)
        .ok_or(KernelRuntimeError::SampleIndexOverflow)?;
    let mut pre_dispatch_failure = false;
    let dispatch = (|| {
        for frame in 0..frames {
            let sample_index = block_start + frame as u64;
            state.begin_frame();
            if let Err(error) = state.events.begin_frame(input.as_deref_mut(), sample_index) {
                pre_dispatch_failure = error.pre_dispatch;
                return Err(super::KernelRuntimeError::Event(error.error));
            }
            execute(state, frame, sample_index)?;
            state.events.commit_frame();
        }
        Ok(())
    })();
    if let Err(error) = dispatch {
        if !pre_dispatch_failure {
            state.rollback_stores();
            state.events.rollback();
            state.poisoned = true;
        }
        return Err(error);
    }
    output.copy_from_slice(&state.output[..output.len()]);
    state.sample_index = next_sample_index;
    Ok(())
}

pub fn map_runtime_error(ir: &FrameKernelIr, error: super::KernelRuntimeError) -> VmRuntimeError {
    use super::KernelRuntimeError;

    let instruction = |operation: OperationId| {
        ir.source_instructions
            .get(operation.index())
            .copied()
            .expect("verified operation must have a source instruction")
    };
    match error {
        KernelRuntimeError::Poisoned => VmRuntimeError::Poisoned,
        KernelRuntimeError::BlockTooLarge { requested, maximum } => {
            VmRuntimeError::BlockTooLarge { requested, maximum }
        }
        KernelRuntimeError::InvalidInterleavedBlock { length } => {
            VmRuntimeError::InvalidInterleavedBlock { length }
        }
        KernelRuntimeError::NonFiniteFrequency {
            operation,
            state,
            sample_index,
        } => VmRuntimeError::NonFiniteFrequency {
            instruction: instruction(operation),
            state,
            sample_index,
        },
        KernelRuntimeError::NonFiniteValue {
            operation,
            sample_index,
        } => VmRuntimeError::NonFiniteValue {
            instruction: instruction(operation),
            sample_index,
        },
        KernelRuntimeError::NonFinitePosition {
            operation,
            sample_index,
        } => VmRuntimeError::NonFinitePosition {
            instruction: instruction(operation),
            sample_index,
        },
        KernelRuntimeError::NonFiniteState {
            operation,
            state,
            sample_index,
        } => VmRuntimeError::NonFiniteState {
            instruction: instruction(operation),
            state,
            sample_index,
        },
        KernelRuntimeError::NonFiniteOutput { sample_index } => {
            VmRuntimeError::NonFiniteOutput { sample_index }
        }
        KernelRuntimeError::SampleIndexOverflow => VmRuntimeError::SampleIndexOverflow,
        KernelRuntimeError::CheckFailed {
            operation,
            sample_index,
        } => VmRuntimeError::CheckFailed {
            instruction: instruction(operation),
            sample_index,
        },
        KernelRuntimeError::BoundsCheckFailed {
            operation,
            store,
            capacity,
            index,
            sample_index,
        } => VmRuntimeError::BoundsCheckFailed {
            instruction: instruction(operation),
            store,
            capacity,
            index,
            sample_index,
        },
        KernelRuntimeError::Event(error) => {
            let operation = error.operation().map(|operation| {
                ir.source_instructions
                    .get(operation)
                    .copied()
                    .unwrap_or(operation)
            });
            VmRuntimeError::Event(error.with_operation(operation))
        }
    }
}

fn execute_block(
    ir: &FrameKernelIr,
    block: BlockId,
    state: &mut KernelState,
    frame: usize,
    sample_index: u64,
) -> Result<(), super::KernelRuntimeError> {
    for operation in &ir.blocks[block.index()].operations {
        execute_operation(
            ir,
            operation.id,
            &operation.kind,
            state,
            frame,
            sample_index,
        )?;
    }
    Ok(())
}

fn execute_operation(
    ir: &FrameKernelIr,
    operation: OperationId,
    kind: &KernelOp,
    state: &mut KernelState,
    frame: usize,
    sample_index: u64,
) -> Result<(), super::KernelRuntimeError> {
    use super::KernelRuntimeError;

    match kind {
        KernelOp::Const { dst, value } => state.write_value(*dst, *value),
        KernelOp::Convert { op, dst, src } => {
            let value = match (op, state.read_value(*src)) {
                (ConversionOp::Copy, value) => value,
                (ConversionOp::F64ToF32, ScalarValue::F64(value)) => ScalarValue::F32(value as f32),
                (ConversionOp::F32ToF64, ScalarValue::F32(value)) => {
                    ScalarValue::F64(f64::from(value))
                }
                (ConversionOp::U64ToF64, ScalarValue::U64(value)) => ScalarValue::F64(value as f64),
                (ConversionOp::F64ToU64, ScalarValue::F64(value)) => ScalarValue::U64(value as u64),
                (ConversionOp::U64ToF32, ScalarValue::U64(value)) => ScalarValue::F32(value as f32),
                _ => panic!("verified conversion types must match"),
            };
            state.write_value(*dst, value);
        }
        KernelOp::Neg { dst, src } => {
            let value = match state.read_value(*src) {
                ScalarValue::F32(value) => ScalarValue::F32(-value),
                ScalarValue::F64(value) => ScalarValue::F64(-value),
                ScalarValue::U64(value) => ScalarValue::U64(value.wrapping_neg()),
                ScalarValue::Bool(_) => panic!("verified Bool negation cannot occur"),
            };
            state.write_value(*dst, value);
        }
        KernelOp::Binary { op, dst, lhs, rhs } => {
            let left = state.read_value(*lhs);
            let right = state.read_value(*rhs);
            let value = match (left, right) {
                (ScalarValue::F32(left), ScalarValue::F32(right)) => {
                    ScalarValue::F32(binary_f32(*op, left, right))
                }
                (ScalarValue::F64(left), ScalarValue::F64(right)) => {
                    ScalarValue::F64(binary_f64(*op, left, right))
                }
                (ScalarValue::U64(left), ScalarValue::U64(right)) => ScalarValue::U64(match op {
                    BinaryOp::Add => left.wrapping_add(right),
                    BinaryOp::Subtract => left.wrapping_sub(right),
                    BinaryOp::Multiply => left.wrapping_mul(right),
                    BinaryOp::Divide => panic!("verified U64 division cannot occur"),
                }),
                _ => panic!("verified binary types must match"),
            };
            state.write_value(*dst, value);
        }
        KernelOp::SampleRate { dst } => {
            state.write_value(
                *dst,
                ScalarValue::F64(f64::from(state.config().sample_rate)),
            );
        }
        KernelOp::EnsureFinite { dst, src } => {
            let value = state.read_value(*src);
            if !value.is_finite() {
                return Err(KernelRuntimeError::NonFiniteValue {
                    operation,
                    sample_index,
                });
            }
            state.write_value(*dst, value);
        }
        KernelOp::Ensure { dst, condition } => {
            let condition = read_bool(state, *condition);
            if !condition {
                return Err(KernelRuntimeError::CheckFailed {
                    operation,
                    sample_index,
                });
            }
            state.write_value(*dst, ScalarValue::Bool(condition));
        }
        KernelOp::UnaryMath { op, dst, src } => {
            let value = match state.read_value(*src) {
                ScalarValue::F32(value) => ScalarValue::F32(unary_f32(*op, value)),
                ScalarValue::F64(value) => ScalarValue::F64(unary_f64(*op, value)),
                _ => panic!("verified unary math types must match"),
            };
            state.write_value(*dst, value);
        }
        KernelOp::MinMax { op, dst, lhs, rhs } => {
            let value = match (state.read_value(*lhs), state.read_value(*rhs)) {
                (ScalarValue::F32(left), ScalarValue::F32(right)) => ScalarValue::F32(match op {
                    MinMaxOp::Min => left.min(right),
                    MinMaxOp::Max => left.max(right),
                }),
                (ScalarValue::F64(left), ScalarValue::F64(right)) => ScalarValue::F64(match op {
                    MinMaxOp::Min => left.min(right),
                    MinMaxOp::Max => left.max(right),
                }),
                _ => panic!("verified min/max types must match"),
            };
            state.write_value(*dst, value);
        }
        KernelOp::Compare { op, dst, lhs, rhs } => {
            let value = match (state.read_value(*lhs), state.read_value(*rhs)) {
                (ScalarValue::F32(left), ScalarValue::F32(right)) => compare(*op, left, right),
                (ScalarValue::F64(left), ScalarValue::F64(right)) => compare(*op, left, right),
                (ScalarValue::U64(left), ScalarValue::U64(right)) => compare(*op, left, right),
                _ => panic!("verified comparison types must match"),
            };
            state.write_value(*dst, ScalarValue::Bool(value));
        }
        KernelOp::WordBinary { op, dst, lhs, rhs } => {
            let left = read_u64(state, *lhs);
            let right = read_u64(state, *rhs);
            let value = match op {
                WordOp::Xor => left ^ right,
                WordOp::ShiftLeft => left.wrapping_shl(right as u32),
                WordOp::ShiftRight => left.wrapping_shr(right as u32),
            };
            state.write_value(*dst, ScalarValue::U64(value));
        }
        KernelOp::Select {
            condition,
            dst,
            when_true,
            when_false,
        } => {
            let source = if read_bool(state, *condition) {
                *when_true
            } else {
                *when_false
            };
            let value = state.read_value(source);
            state.write_value(*dst, value);
        }
        KernelOp::LazySelect {
            condition,
            dst,
            when_true,
            when_false,
        } => {
            let block = if read_bool(state, *condition) {
                *when_true
            } else {
                *when_false
            };
            execute_block(ir, block, state, frame, sample_index)?;
            let output = ir.blocks[block.index()]
                .output
                .expect("verified lazy block must have output");
            let value = state.read_value(output);
            state.write_value(*dst, value);
        }
        KernelOp::Phase {
            dst,
            frequency,
            state: state_id,
        } => {
            let frequency = read_f32(state, *frequency);
            let value = state.phase_next(operation, *state_id, frequency, sample_index)?;
            state.write_value(*dst, ScalarValue::F64(value));
        }
        KernelOp::PhaseWithReset {
            dst,
            reset,
            frequency,
            state: state_id,
        } => {
            let reset = read_bool(state, *reset);
            let frequency = read_f32(state, *frequency);
            let value = state.phase_next_with_reset(
                operation,
                *state_id,
                reset,
                frequency,
                sample_index,
            )?;
            state.write_value(*dst, ScalarValue::F64(value));
        }
        KernelOp::PhaseStep { dst, frequency } => {
            let frequency = read_f32(state, *frequency);
            let value = state.phase_step(operation, frequency, sample_index)?;
            state.write_value(*dst, ScalarValue::F64(value));
        }
        KernelOp::Delay {
            dst,
            input,
            state: state_id,
        } => {
            let input = read_f32(state, *input);
            let value = state.delay_next(operation, *state_id, input, sample_index)?;
            state.write_value(*dst, ScalarValue::F32(value));
        }
        KernelOp::FeedbackRead {
            dst,
            state: state_id,
        } => {
            let value = state.feedback_current(*state_id);
            state.write_value(*dst, value);
        }
        KernelOp::FeedbackWrite {
            dst,
            value,
            state: state_id,
        } => {
            let value = state.read_value(*value);
            state.feedback_write(operation, *state_id, value, sample_index)?;
            state.write_value(*dst, value);
        }
        KernelOp::FeedbackGroupRead {
            dst,
            state: state_id,
            ..
        } => {
            let value = state.feedback_current(*state_id);
            state.write_value(*dst, value);
        }
        KernelOp::FeedbackGroupWrite { dst, value, .. } => {
            let value = state.read_value(*value);
            state.write_value(*dst, value);
        }
        KernelOp::FeedbackGroupCommit {
            group,
            fields,
            outputs,
        } => {
            for (index, output) in outputs.iter().enumerate() {
                let value = state.read_value(*output);
                state.set_group_output(*group, index, value);
            }
            for (index, field) in fields.iter().enumerate() {
                let value = state.read_value(field.value);
                state.set_group_field(*group, index, value);
            }
            state.commit_group(operation, *group, sample_index)?;
        }
        KernelOp::BoundsCheck {
            dst,
            index,
            store,
            capacity,
        } => {
            let index = read_u64(state, *index);
            if index >= *capacity {
                return Err(KernelRuntimeError::BoundsCheckFailed {
                    operation,
                    store: *store,
                    capacity: *capacity,
                    index,
                    sample_index,
                });
            }
            state.write_value(*dst, ScalarValue::U64(index));
        }
        KernelOp::StoreGet {
            dst,
            store,
            index,
            leaf,
        } => {
            let index = read_u64(state, *index);
            let descriptor = &ir.stores[*store];
            let value = state.store_get(
                StoreOperation {
                    operation,
                    store: *store,
                    index,
                    capacity: descriptor.capacity,
                    leaves_per_element: descriptor.leaves_per_element,
                    sample_index,
                },
                *leaf,
            )?;
            state.write_value(*dst, value);
        }
        KernelOp::StoreSet {
            store,
            index,
            values,
        } => {
            let index = read_u64(state, *index);
            let descriptor = &ir.stores[*store];
            if index >= descriptor.capacity {
                return Err(KernelRuntimeError::BoundsCheckFailed {
                    operation,
                    store: Some(*store),
                    capacity: descriptor.capacity,
                    index,
                    sample_index,
                });
            }
            state
                .events
                .consume_store_mutation(operation.index(), index, sample_index)
                .map_err(KernelRuntimeError::Event)?;
            for (leaf, value) in values.iter().enumerate() {
                let value = state.read_value(*value);
                state.store_set(
                    StoreOperation {
                        operation,
                        store: *store,
                        index,
                        capacity: descriptor.capacity,
                        leaves_per_element: descriptor.leaves_per_element,
                        sample_index,
                    },
                    leaf,
                    value,
                )?;
            }
        }
        KernelOp::SeqWrite {
            sequence,
            element,
            values,
        } => {
            let descriptor = &ir.sequences[*sequence];
            for (leaf, value) in values.iter().enumerate() {
                let value = state.read_value(*value);
                state.seq_set(
                    StoreOperation {
                        operation,
                        store: *sequence,
                        index: *element,
                        capacity: descriptor.capacity,
                        leaves_per_element: descriptor.leaves_per_element,
                        sample_index,
                    },
                    leaf,
                    value,
                )?;
            }
        }
        KernelOp::SeqGet {
            dst,
            sequence,
            index,
            leaf,
        } => {
            let index = read_u64(state, *index);
            let descriptor = &ir.sequences[*sequence];
            let value = state.seq_get(
                StoreOperation {
                    operation,
                    store: *sequence,
                    index,
                    capacity: descriptor.capacity,
                    leaves_per_element: descriptor.leaves_per_element,
                    sample_index,
                },
                *leaf,
            )?;
            state.write_value(*dst, value);
        }
        KernelOp::EventLength { dst, stream } => {
            let length = state.events.current_len(*stream) as u64;
            state.write_value(*dst, ScalarValue::U64(length));
        }
        KernelOp::EventRead {
            dst,
            index,
            control,
            leaf,
        } => {
            let index = read_u64(state, *index);
            let value = state.events.loop_read(*control, index, *leaf);
            state.write_value(*dst, event_to_scalar(value));
        }
        KernelOp::Emit {
            call,
            stream,
            values,
        } => {
            for (leaf, value) in values.iter().enumerate() {
                let value = scalar_to_event(state.read_value(*value));
                state.events.stage_emit_payload(*call, leaf, value);
            }
            state
                .events
                .emit(*call, *stream, operation.index(), sample_index)
                .map_err(KernelRuntimeError::Event)?;
        }
        KernelOp::EmitResult { dst, call, leaf } => {
            let value = state.events.emit_result(*call, *leaf);
            state.write_value(*dst, ScalarValue::U64(value));
        }
        KernelOp::Schedule {
            call,
            scheduler,
            at,
            values,
        } => {
            for (leaf, value) in values.iter().enumerate() {
                let value = scalar_to_event(state.read_value(*value));
                state.events.stage_emit_payload(*call, leaf, value);
            }
            let at = read_u64(state, *at);
            state
                .events
                .schedule(*call, *scheduler, at, operation.index(), sample_index)
                .map_err(KernelRuntimeError::Event)?;
        }
        KernelOp::Cancel { dst, scheduler, id } => {
            let id = read_u64(state, *id);
            let value = state
                .events
                .cancel(*scheduler, id, operation.index(), sample_index)
                .map_err(KernelRuntimeError::Event)?;
            state.write_value(*dst, ScalarValue::Bool(value));
        }
        KernelOp::Reschedule {
            call,
            scheduler,
            id,
            new_at,
        } => {
            let id = read_u64(state, *id);
            let new_at = read_u64(state, *new_at);
            state
                .events
                .reschedule(
                    *call,
                    *scheduler,
                    id,
                    new_at,
                    operation.index(),
                    sample_index,
                )
                .map_err(KernelRuntimeError::Event)?;
        }
        KernelOp::Find {
            call,
            scheduler,
            id,
        } => {
            let id = read_u64(state, *id);
            state
                .events
                .find(*call, *scheduler, id, operation.index(), sample_index)
                .map_err(KernelRuntimeError::Event)?;
        }
        KernelOp::Clear { dst, scheduler } => {
            let value = state
                .events
                .clear(*scheduler, operation.index(), sample_index)
                .map_err(KernelRuntimeError::Event)?;
            state.write_value(*dst, ScalarValue::U64(value));
        }
        KernelOp::EventResultPayload { dst, call, leaf } => {
            let value = state.events.result_payload(*call, *leaf);
            state.write_value(*dst, event_to_scalar(value));
        }
        KernelOp::BoundedLoop {
            control,
            length,
            index,
            initial,
            accumulators,
            next,
            body,
            body_outputs,
            event,
            ..
        } => {
            for (initial, accumulator) in initial.iter().zip(accumulators) {
                let value = state.read_value(*initial);
                state.write_value(*accumulator, value);
            }
            if event.is_some() {
                state.events.begin_loop(*control);
            }
            let length = if event.is_some() {
                state.events.loop_len(*control) as u64
            } else {
                read_u64(state, *length)
            };
            for iteration in 0..length {
                state.write_value(*index, ScalarValue::U64(iteration));
                execute_block(ir, *body, state, frame, sample_index)?;
                for (next, output) in next.iter().zip(body_outputs) {
                    let value = state.read_value(*output);
                    state.write_value(*next, value);
                }
                for (accumulator, next) in accumulators.iter().zip(next.iter()) {
                    let value = state.read_value(*next);
                    state.write_value(*accumulator, value);
                }
            }
        }
        KernelOp::RuntimeMatch { arms, results } => {
            let mut selected = None;
            for arm in arms {
                if arm
                    .condition
                    .is_none_or(|condition| read_bool(state, condition))
                {
                    selected = Some(arm);
                    break;
                }
            }
            let Some(selected) = selected else {
                return Err(KernelRuntimeError::CheckFailed {
                    operation,
                    sample_index,
                });
            };
            execute_block(ir, selected.body, state, frame, sample_index)?;
            for (result, output) in results.iter().zip(&selected.outputs) {
                let value = state.read_value(*output);
                state.write_value(*result, value);
            }
        }
        KernelOp::SetOutput { src } => {
            let value = read_f32(state, *src);
            state.write_output(frame, value, None, sample_index)?;
        }
        KernelOp::SetStereoOutput { left, right } => {
            let left = read_f32(state, *left);
            let right = read_f32(state, *right);
            state.write_output(frame, left, Some(right), sample_index)?;
        }
    }
    Ok(())
}

fn read_f32(state: &KernelState, value: ValueId) -> f32 {
    match state.read_value(value) {
        ScalarValue::F32(value) => value,
        _ => panic!("verified value must be f32"),
    }
}

fn read_u64(state: &KernelState, value: ValueId) -> u64 {
    match state.read_value(value) {
        ScalarValue::U64(value) => value,
        _ => panic!("verified value must be u64"),
    }
}

fn read_bool(state: &KernelState, value: ValueId) -> bool {
    match state.read_value(value) {
        ScalarValue::Bool(value) => value,
        _ => panic!("verified value must be bool"),
    }
}

fn binary_f32(op: BinaryOp, left: f32, right: f32) -> f32 {
    match op {
        BinaryOp::Add => left + right,
        BinaryOp::Subtract => left - right,
        BinaryOp::Multiply => left * right,
        BinaryOp::Divide => left / right,
    }
}

fn binary_f64(op: BinaryOp, left: f64, right: f64) -> f64 {
    match op {
        BinaryOp::Add => left + right,
        BinaryOp::Subtract => left - right,
        BinaryOp::Multiply => left * right,
        BinaryOp::Divide => left / right,
    }
}

fn unary_f32(op: UnaryMathOp, value: f32) -> f32 {
    match op {
        UnaryMathOp::Sin => value.sin(),
        UnaryMathOp::Cos => value.cos(),
        UnaryMathOp::Exp => value.exp(),
        UnaryMathOp::Abs => value.abs(),
    }
}

fn unary_f64(op: UnaryMathOp, value: f64) -> f64 {
    match op {
        UnaryMathOp::Sin => value.sin(),
        UnaryMathOp::Cos => value.cos(),
        UnaryMathOp::Exp => value.exp(),
        UnaryMathOp::Abs => value.abs(),
    }
}

fn compare<T: PartialEq + PartialOrd>(op: CompareOp, left: T, right: T) -> bool {
    match op {
        CompareOp::Less => left < right,
        CompareOp::LessEqual => left <= right,
        CompareOp::Greater => left > right,
        CompareOp::GreaterEqual => left >= right,
        CompareOp::EqualEqual => left == right,
        CompareOp::NotEqual => left != right,
    }
}
