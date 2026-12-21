use std::ffi::c_void;

use linen::bytecode::StateId;
use linen::event::{EventError, EventScalar};
use linen::ir::StateGroupId;
use linen::kernel::{KernelRuntimeError, KernelState, OperationId, ScalarValue, StoreOperation};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Failure {
    pub code: u32,
    pub operation: u64,
    pub state: u64,
    pub store: u64,
    pub capacity: u64,
    pub index: u64,
}

pub(crate) struct FrameContext {
    pub state: *mut KernelState,
    pub failure: Option<Failure>,
    pub event_failure: Option<EventError>,
}

impl FrameContext {
    pub fn new(state: &mut KernelState) -> Self {
        Self {
            state,
            failure: None,
            event_failure: None,
        }
    }

    pub fn error(&self, sample_index: u64) -> KernelRuntimeError {
        if let Some(error) = self.event_failure {
            return KernelRuntimeError::Event(error);
        }
        let failure = self.failure.expect("failed frame must record a failure");
        let operation = OperationId::new(failure.operation as usize);
        let state = StateId::new(failure.state as usize);
        match failure.code {
            1 => KernelRuntimeError::NonFiniteValue {
                operation,
                sample_index,
            },
            2 => KernelRuntimeError::NonFiniteFrequency {
                operation,
                state,
                sample_index,
            },
            3 => KernelRuntimeError::NonFiniteState {
                operation,
                state,
                sample_index,
            },
            4 => KernelRuntimeError::NonFiniteOutput { sample_index },
            5 => KernelRuntimeError::NonFinitePosition {
                operation,
                sample_index,
            },
            6 => KernelRuntimeError::CheckFailed {
                operation,
                sample_index,
            },
            7 => KernelRuntimeError::BoundsCheckFailed {
                operation,
                store: (failure.store != u64::MAX).then_some(failure.store as usize),
                capacity: failure.capacity,
                index: failure.index,
                sample_index,
            },
            _ => panic!("generated failure code must be known"),
        }
    }
}

unsafe fn context<'a>(pointer: *mut c_void) -> &'a mut FrameContext {
    unsafe { &mut *pointer.cast::<FrameContext>() }
}

unsafe fn state<'a>(context: *mut c_void) -> &'a mut KernelState {
    let context = unsafe { self::context(context) };
    unsafe { &mut *context.state }
}

unsafe extern "C" fn record_failure(pointer: *mut c_void, code: u32, operation: u64, state: u64) {
    let context = unsafe { self::context(pointer) };
    if context.failure.is_none() {
        context.failure = Some(Failure {
            code,
            operation,
            state,
            store: u64::MAX,
            capacity: 0,
            index: 0,
        });
    }
}

pub(crate) extern "C" fn sin32(value: f32) -> f32 {
    value.sin()
}

pub(crate) extern "C" fn cos32(value: f32) -> f32 {
    value.cos()
}

pub(crate) extern "C" fn sin64(value: f64) -> f64 {
    value.sin()
}

pub(crate) extern "C" fn cos64(value: f64) -> f64 {
    value.cos()
}

pub(crate) extern "C" fn exp64(value: f64) -> f64 {
    value.exp()
}

pub(crate) extern "C" fn abs64(value: f64) -> f64 {
    value.abs()
}

pub(crate) extern "C" fn min32(left: f32, right: f32) -> f32 {
    left.min(right)
}

pub(crate) extern "C" fn max32(left: f32, right: f32) -> f32 {
    left.max(right)
}

pub(crate) extern "C" fn min64(left: f64, right: f64) -> f64 {
    left.min(right)
}

pub(crate) extern "C" fn max64(left: f64, right: f64) -> f64 {
    left.max(right)
}

unsafe extern "C" fn phase(
    pointer: *mut c_void,
    operation: u64,
    state_id: u64,
    frequency: f32,
    sample_index: u64,
    output: *mut f64,
) -> u32 {
    let result = unsafe { state(pointer) }.phase_next(
        OperationId::new(operation as usize),
        StateId::new(state_id as usize),
        frequency,
        sample_index,
    );
    match result {
        Ok(value) => {
            unsafe { output.write(value) };
            0
        }
        Err(_) => 2,
    }
}

unsafe extern "C" fn phase_with_reset(
    pointer: *mut c_void,
    operation: u64,
    state_id: u64,
    reset: u32,
    frequency: f32,
    sample_index: u64,
    output: *mut f64,
) -> u32 {
    let result = unsafe { state(pointer) }.phase_next_with_reset(
        OperationId::new(operation as usize),
        StateId::new(state_id as usize),
        reset != 0,
        frequency,
        sample_index,
    );
    match result {
        Ok(value) => {
            unsafe { output.write(value) };
            0
        }
        Err(_) => 2,
    }
}

unsafe extern "C" fn delay(
    pointer: *mut c_void,
    operation: u64,
    state_id: u64,
    input: f32,
    sample_index: u64,
    output: *mut f32,
) -> u32 {
    let result = unsafe { state(pointer) }.delay_next(
        OperationId::new(operation as usize),
        StateId::new(state_id as usize),
        input,
        sample_index,
    );
    match result {
        Ok(value) => {
            unsafe { output.write(value) };
            0
        }
        Err(_) => 3,
    }
}

unsafe extern "C" fn feedback_read32(pointer: *mut c_void, state_id: u64) -> f32 {
    match unsafe { state(pointer) }.feedback_current(StateId::new(state_id as usize)) {
        ScalarValue::F32(value) => value,
        _ => panic!("verified feedback read must be f32"),
    }
}

unsafe extern "C" fn feedback_read64(pointer: *mut c_void, state_id: u64) -> f64 {
    match unsafe { state(pointer) }.feedback_current(StateId::new(state_id as usize)) {
        ScalarValue::F64(value) => value,
        _ => panic!("verified feedback read must be f64"),
    }
}

unsafe extern "C" fn feedback_read_u64(pointer: *mut c_void, state_id: u64) -> u64 {
    match unsafe { state(pointer) }.feedback_current(StateId::new(state_id as usize)) {
        ScalarValue::U64(value) => value,
        _ => panic!("verified feedback read must be u64"),
    }
}

unsafe fn write_feedback(
    pointer: *mut c_void,
    operation: u64,
    state_id: u64,
    value: ScalarValue,
    sample_index: u64,
) -> u32 {
    match unsafe { state(pointer) }.feedback_write(
        OperationId::new(operation as usize),
        StateId::new(state_id as usize),
        value,
        sample_index,
    ) {
        Ok(()) => 0,
        Err(_) => 3,
    }
}

unsafe extern "C" fn feedback_write32(
    pointer: *mut c_void,
    operation: u64,
    state_id: u64,
    sample_index: u64,
    value: f32,
) -> u32 {
    unsafe {
        write_feedback(
            pointer,
            operation,
            state_id,
            ScalarValue::F32(value),
            sample_index,
        )
    }
}

unsafe extern "C" fn feedback_write64(
    pointer: *mut c_void,
    operation: u64,
    state_id: u64,
    sample_index: u64,
    value: f64,
) -> u32 {
    unsafe {
        write_feedback(
            pointer,
            operation,
            state_id,
            ScalarValue::F64(value),
            sample_index,
        )
    }
}

unsafe extern "C" fn feedback_write_u64(
    pointer: *mut c_void,
    operation: u64,
    state_id: u64,
    sample_index: u64,
    value: u64,
) -> u32 {
    unsafe {
        write_feedback(
            pointer,
            operation,
            state_id,
            ScalarValue::U64(value),
            sample_index,
        )
    }
}

unsafe fn stage_group(
    pointer: *mut c_void,
    group: u64,
    index: u64,
    output: u32,
    value: ScalarValue,
) {
    let group = StateGroupId::new(group as usize);
    let state = unsafe { state(pointer) };
    if output == 0 {
        state.set_group_field(group, index as usize, value);
    } else {
        state.set_group_output(group, index as usize, value);
    }
}

unsafe extern "C" fn group_stage32(
    pointer: *mut c_void,
    group: u64,
    index: u64,
    output: u32,
    value: f32,
) {
    unsafe { stage_group(pointer, group, index, output, ScalarValue::F32(value)) }
}

unsafe extern "C" fn group_stage64(
    pointer: *mut c_void,
    group: u64,
    index: u64,
    output: u32,
    value: f64,
) {
    unsafe { stage_group(pointer, group, index, output, ScalarValue::F64(value)) }
}

unsafe extern "C" fn group_stage_u64(
    pointer: *mut c_void,
    group: u64,
    index: u64,
    output: u32,
    value: u64,
) {
    unsafe { stage_group(pointer, group, index, output, ScalarValue::U64(value)) }
}

unsafe extern "C" fn group_stage_bool(
    pointer: *mut c_void,
    group: u64,
    index: u64,
    output: u32,
    value: u32,
) {
    unsafe { stage_group(pointer, group, index, output, ScalarValue::Bool(value != 0)) }
}

unsafe extern "C" fn group_commit(
    pointer: *mut c_void,
    operation: u64,
    group: u64,
    sample_index: u64,
) -> u32 {
    match unsafe { state(pointer) }.commit_group(
        OperationId::new(operation as usize),
        StateGroupId::new(group as usize),
        sample_index,
    ) {
        Ok(()) => 0,
        Err(KernelRuntimeError::NonFiniteState {
            operation, state, ..
        }) => {
            unsafe { self::context(pointer) }.failure = Some(Failure {
                code: 3,
                operation: operation.index() as u64,
                state: state.index() as u64,
                store: u64::MAX,
                capacity: 0,
                index: 0,
            });
            3
        }
        Err(_) => 3,
    }
}

unsafe extern "C" fn write_output(
    pointer: *mut c_void,
    frame: u64,
    left: f32,
    has_right: u32,
    right: f32,
    sample_index: u64,
) -> u32 {
    let right = (has_right != 0).then_some(right);
    match unsafe { state(pointer) }.write_output(frame as usize, left, right, sample_index) {
        Ok(()) => 0,
        Err(_) => 4,
    }
}

unsafe fn record_bounds_failure(
    pointer: *mut c_void,
    operation: u64,
    store: u64,
    capacity: u64,
    index: u64,
) {
    let context = unsafe { self::context(pointer) };
    if context.failure.is_none() {
        context.failure = Some(Failure {
            code: 7,
            operation,
            state: store,
            store,
            capacity,
            index,
        });
    }
}

unsafe extern "C" fn bounds_check(
    pointer: *mut c_void,
    operation: u64,
    store: u64,
    index: u64,
    capacity: u64,
) -> u32 {
    if index >= capacity {
        unsafe { record_bounds_failure(pointer, operation, store, capacity, index) };
        7
    } else {
        0
    }
}

macro_rules! store_helpers {
    ($get:ident, $set:ident, $ty:ty, $variant:ident) => {
        unsafe extern "C" fn $get(
            pointer: *mut c_void,
            operation: u64,
            store: u64,
            index: u64,
            leaf: u64,
            capacity: u64,
            leaves_per_element: u64,
            sample_index: u64,
            output: *mut $ty,
        ) -> u32 {
            let result = unsafe { state(pointer) }.store_get(
                StoreOperation {
                    operation: OperationId::new(operation as usize),
                    store: store as usize,
                    index,
                    capacity,
                    leaves_per_element: leaves_per_element as usize,
                    sample_index,
                },
                leaf as usize,
            );
            match result {
                Ok(ScalarValue::$variant(value)) => {
                    unsafe { *output = value };
                    0
                }
                Ok(_) => panic!("verified StoreGet type must match"),
                Err(_) => {
                    unsafe { record_bounds_failure(pointer, operation, store, capacity, index) };
                    7
                }
            }
        }

        unsafe extern "C" fn $set(
            pointer: *mut c_void,
            operation: u64,
            store: u64,
            index: u64,
            leaf: u64,
            capacity: u64,
            leaves_per_element: u64,
            value: $ty,
            sample_index: u64,
        ) -> u32 {
            let result = unsafe { state(pointer) }.store_set(
                StoreOperation {
                    operation: OperationId::new(operation as usize),
                    store: store as usize,
                    index,
                    capacity,
                    leaves_per_element: leaves_per_element as usize,
                    sample_index,
                },
                leaf as usize,
                ScalarValue::$variant(value),
            );
            if result.is_err() {
                unsafe { record_bounds_failure(pointer, operation, store, capacity, index) };
                7
            } else {
                0
            }
        }
    };
}

store_helpers!(store_get32, store_set32, f32, F32);
store_helpers!(store_get64, store_set64, f64, F64);
store_helpers!(store_get_u64, store_set_u64, u64, U64);

unsafe extern "C" fn store_get_bool(
    pointer: *mut c_void,
    operation: u64,
    store: u64,
    index: u64,
    leaf: u64,
    capacity: u64,
    leaves_per_element: u64,
    sample_index: u64,
    output: *mut u8,
) -> u32 {
    let result = unsafe { state(pointer) }.store_get(
        StoreOperation {
            operation: OperationId::new(operation as usize),
            store: store as usize,
            index,
            capacity,
            leaves_per_element: leaves_per_element as usize,
            sample_index,
        },
        leaf as usize,
    );
    match result {
        Ok(ScalarValue::Bool(value)) => {
            unsafe { *output = u8::from(value) };
            0
        }
        Ok(_) => panic!("verified StoreGet type must match"),
        Err(_) => {
            unsafe { record_bounds_failure(pointer, operation, store, capacity, index) };
            7
        }
    }
}

unsafe extern "C" fn store_set_bool(
    pointer: *mut c_void,
    operation: u64,
    store: u64,
    index: u64,
    leaf: u64,
    capacity: u64,
    leaves_per_element: u64,
    value: u8,
    sample_index: u64,
) -> u32 {
    let result = unsafe { state(pointer) }.store_set(
        StoreOperation {
            operation: OperationId::new(operation as usize),
            store: store as usize,
            index,
            capacity,
            leaves_per_element: leaves_per_element as usize,
            sample_index,
        },
        leaf as usize,
        ScalarValue::Bool(value != 0),
    );
    if result.is_err() {
        unsafe { record_bounds_failure(pointer, operation, store, capacity, index) };
        7
    } else {
        0
    }
}

macro_rules! seq_helpers {
    ($get:ident, $set:ident, $ty:ty, $variant:ident) => {
        unsafe extern "C" fn $get(
            pointer: *mut c_void,
            operation: u64,
            store: u64,
            index: u64,
            leaf: u64,
            capacity: u64,
            leaves_per_element: u64,
            sample_index: u64,
            output: *mut $ty,
        ) -> u32 {
            let result = unsafe { state(pointer) }.seq_get(
                StoreOperation {
                    operation: OperationId::new(operation as usize),
                    store: store as usize,
                    index,
                    capacity,
                    leaves_per_element: leaves_per_element as usize,
                    sample_index,
                },
                leaf as usize,
            );
            match result {
                Ok(ScalarValue::$variant(value)) => {
                    unsafe { *output = value };
                    0
                }
                Ok(_) => panic!("verified SeqGet type must match"),
                Err(_) => {
                    unsafe { record_bounds_failure(pointer, operation, u64::MAX, capacity, index) };
                    7
                }
            }
        }

        unsafe extern "C" fn $set(
            pointer: *mut c_void,
            operation: u64,
            store: u64,
            index: u64,
            leaf: u64,
            capacity: u64,
            leaves_per_element: u64,
            value: $ty,
            sample_index: u64,
        ) -> u32 {
            let result = unsafe { state(pointer) }.seq_set(
                StoreOperation {
                    operation: OperationId::new(operation as usize),
                    store: store as usize,
                    index,
                    capacity,
                    leaves_per_element: leaves_per_element as usize,
                    sample_index,
                },
                leaf as usize,
                ScalarValue::$variant(value),
            );
            if result.is_err() {
                unsafe { record_bounds_failure(pointer, operation, u64::MAX, capacity, index) };
                7
            } else {
                0
            }
        }
    };
}

seq_helpers!(seq_get32, seq_set32, f32, F32);
seq_helpers!(seq_get64, seq_set64, f64, F64);
seq_helpers!(seq_get_u64, seq_set_u64, u64, U64);

unsafe extern "C" fn seq_get_bool(
    pointer: *mut c_void,
    operation: u64,
    store: u64,
    index: u64,
    leaf: u64,
    capacity: u64,
    leaves_per_element: u64,
    sample_index: u64,
    output: *mut u8,
) -> u32 {
    let result = unsafe { state(pointer) }.seq_get(
        StoreOperation {
            operation: OperationId::new(operation as usize),
            store: store as usize,
            index,
            capacity,
            leaves_per_element: leaves_per_element as usize,
            sample_index,
        },
        leaf as usize,
    );
    match result {
        Ok(ScalarValue::Bool(value)) => {
            unsafe { *output = u8::from(value) };
            0
        }
        Ok(_) => panic!("verified SeqGet type must match"),
        Err(_) => {
            unsafe { record_bounds_failure(pointer, operation, u64::MAX, capacity, index) };
            7
        }
    }
}

unsafe extern "C" fn seq_set_bool(
    pointer: *mut c_void,
    operation: u64,
    store: u64,
    index: u64,
    leaf: u64,
    capacity: u64,
    leaves_per_element: u64,
    value: u8,
    sample_index: u64,
) -> u32 {
    let result = unsafe { state(pointer) }.seq_set(
        StoreOperation {
            operation: OperationId::new(operation as usize),
            store: store as usize,
            index,
            capacity,
            leaves_per_element: leaves_per_element as usize,
            sample_index,
        },
        leaf as usize,
        ScalarValue::Bool(value != 0),
    );
    if result.is_err() {
        unsafe { record_bounds_failure(pointer, operation, u64::MAX, capacity, index) };
        7
    } else {
        0
    }
}

unsafe extern "C" fn event_length(pointer: *mut c_void, stream: u64) -> u64 {
    unsafe { state(pointer) }
        .event_state()
        .current_len(stream as usize) as u64
}

unsafe extern "C" fn event_begin_loop(pointer: *mut c_void, control: u64) -> u64 {
    let state = unsafe { state(pointer) };
    state.event_state_mut().begin_loop(control as usize);
    state.event_state().loop_len(control as usize) as u64
}

macro_rules! event_read_helpers {
    ($name:ident, $ty:ty, $variant:ident, $convert:path) => {
        unsafe extern "C" fn $name(
            pointer: *mut c_void,
            control: u64,
            index: u64,
            leaf: u64,
        ) -> $ty {
            match unsafe { state(pointer) }.event_state().loop_read(
                control as usize,
                index,
                leaf as usize,
            ) {
                EventScalar::$variant(value) => $convert(value),
                _ => panic!("verified event read type must match"),
            }
        }
    };
}

event_read_helpers!(event_read32, f32, Sig, f32::from_bits);
event_read_helpers!(event_read64, f64, Sig64, f64::from_bits);
event_read_helpers!(event_read_u64, u64, U64, std::convert::identity);

unsafe extern "C" fn event_read_bool(
    pointer: *mut c_void,
    control: u64,
    index: u64,
    leaf: u64,
) -> u8 {
    match unsafe { state(pointer) }
        .event_state()
        .loop_read(control as usize, index, leaf as usize)
    {
        EventScalar::Bool(value) => u8::from(value),
        _ => panic!("verified event read type must match"),
    }
}

macro_rules! event_stage_helpers {
    ($name:ident, $ty:ty, $constructor:path) => {
        unsafe extern "C" fn $name(pointer: *mut c_void, call: u64, leaf: u64, value: $ty) {
            unsafe { state(pointer) }
                .event_state_mut()
                .stage_emit_payload(call as usize, leaf as usize, $constructor(value));
        }
    };
}

event_stage_helpers!(event_stage32, f32, EventScalar::sig);
event_stage_helpers!(event_stage64, f64, EventScalar::sig64);
event_stage_helpers!(event_stage_u64, u64, EventScalar::U64);

unsafe extern "C" fn event_stage_bool(pointer: *mut c_void, call: u64, leaf: u64, value: u8) {
    unsafe { state(pointer) }
        .event_state_mut()
        .stage_emit_payload(call as usize, leaf as usize, EventScalar::Bool(value != 0));
}

unsafe fn record_event_result(pointer: *mut c_void, result: Result<(), EventError>) -> u32 {
    if let Err(error) = result {
        let context = unsafe { self::context(pointer) };
        if context.event_failure.is_none() {
            context.event_failure = Some(error);
        }
        8
    } else {
        0
    }
}

unsafe extern "C" fn event_emit(
    pointer: *mut c_void,
    call: u64,
    stream: u64,
    operation: u64,
    sample_index: u64,
) -> u32 {
    let result = unsafe { state(pointer) }.event_state_mut().emit(
        call as usize,
        stream as usize,
        operation as usize,
        sample_index,
    );
    unsafe { record_event_result(pointer, result) }
}

unsafe extern "C" fn event_emit_result(pointer: *mut c_void, call: u64, leaf: u64) -> u64 {
    unsafe { state(pointer) }
        .event_state()
        .emit_result(call as usize, leaf as usize)
}

unsafe extern "C" fn event_schedule(
    pointer: *mut c_void,
    call: u64,
    scheduler: u64,
    at: u64,
    operation: u64,
    sample_index: u64,
) -> u32 {
    let result = unsafe { state(pointer) }.event_state_mut().schedule(
        call as usize,
        scheduler as usize,
        at,
        operation as usize,
        sample_index,
    );
    unsafe { record_event_result(pointer, result) }
}

unsafe extern "C" fn event_cancel(
    pointer: *mut c_void,
    scheduler: u64,
    id: u64,
    operation: u64,
    sample_index: u64,
    output: *mut u8,
) -> u32 {
    match unsafe { state(pointer) }.event_state_mut().cancel(
        scheduler as usize,
        id,
        operation as usize,
        sample_index,
    ) {
        Ok(value) => {
            unsafe { output.write(u8::from(value)) };
            0
        }
        Err(error) => unsafe { record_event_result(pointer, Err(error)) },
    }
}

unsafe extern "C" fn event_reschedule(
    pointer: *mut c_void,
    call: u64,
    scheduler: u64,
    id: u64,
    new_at: u64,
    operation: u64,
    sample_index: u64,
) -> u32 {
    let result = unsafe { state(pointer) }.event_state_mut().reschedule(
        call as usize,
        scheduler as usize,
        id,
        new_at,
        operation as usize,
        sample_index,
    );
    unsafe { record_event_result(pointer, result) }
}

unsafe extern "C" fn event_find(
    pointer: *mut c_void,
    call: u64,
    scheduler: u64,
    id: u64,
    operation: u64,
    sample_index: u64,
) -> u32 {
    let result = unsafe { state(pointer) }.event_state_mut().find(
        call as usize,
        scheduler as usize,
        id,
        operation as usize,
        sample_index,
    );
    unsafe { record_event_result(pointer, result) }
}

unsafe extern "C" fn event_clear(
    pointer: *mut c_void,
    scheduler: u64,
    operation: u64,
    sample_index: u64,
    output: *mut u64,
) -> u32 {
    match unsafe { state(pointer) }.event_state_mut().clear(
        scheduler as usize,
        operation as usize,
        sample_index,
    ) {
        Ok(value) => {
            unsafe { output.write(value) };
            0
        }
        Err(error) => unsafe { record_event_result(pointer, Err(error)) },
    }
}

macro_rules! event_result_payload_helpers {
    ($name:ident, $ty:ty, $variant:ident, $convert:path) => {
        unsafe extern "C" fn $name(pointer: *mut c_void, call: u64, leaf: u64) -> $ty {
            match unsafe { state(pointer) }
                .event_state()
                .result_payload(call as usize, leaf as usize)
            {
                EventScalar::$variant(value) => $convert(value),
                _ => panic!("verified event result payload type must match"),
            }
        }
    };
}

event_result_payload_helpers!(event_result_payload32, f32, Sig, f32::from_bits);
event_result_payload_helpers!(event_result_payload64, f64, Sig64, f64::from_bits);
event_result_payload_helpers!(event_result_payload_u64, u64, U64, std::convert::identity);

unsafe extern "C" fn event_result_payload_bool(pointer: *mut c_void, call: u64, leaf: u64) -> u8 {
    match unsafe { state(pointer) }
        .event_state()
        .result_payload(call as usize, leaf as usize)
    {
        EventScalar::Bool(value) => u8::from(value),
        _ => panic!("verified event result payload type must match"),
    }
}

unsafe extern "C" fn event_store_mutation(
    pointer: *mut c_void,
    operation: u64,
    index: u64,
    sample_index: u64,
) -> u32 {
    let result = unsafe { state(pointer) }
        .event_state_mut()
        .consume_store_mutation(operation as usize, index, sample_index);
    unsafe { record_event_result(pointer, result) }
}

pub(crate) fn register_symbols(builder: &mut cranelift_jit::JITBuilder) {
    builder
        .symbol("linen_sin32", sin32 as *const u8)
        .symbol("linen_cos32", cos32 as *const u8)
        .symbol("linen_sin64", sin64 as *const u8)
        .symbol("linen_cos64", cos64 as *const u8)
        .symbol("linen_exp64", exp64 as *const u8)
        .symbol("linen_abs64", abs64 as *const u8)
        .symbol("linen_min32", min32 as *const u8)
        .symbol("linen_max32", max32 as *const u8)
        .symbol("linen_min64", min64 as *const u8)
        .symbol("linen_max64", max64 as *const u8)
        .symbol("linen_phase", phase as *const u8)
        .symbol("linen_phase_with_reset", phase_with_reset as *const u8)
        .symbol("linen_delay", delay as *const u8)
        .symbol("linen_feedback_read32", feedback_read32 as *const u8)
        .symbol("linen_feedback_read64", feedback_read64 as *const u8)
        .symbol("linen_feedback_read_u64", feedback_read_u64 as *const u8)
        .symbol("linen_feedback_write32", feedback_write32 as *const u8)
        .symbol("linen_feedback_write64", feedback_write64 as *const u8)
        .symbol("linen_feedback_write_u64", feedback_write_u64 as *const u8)
        .symbol("linen_group_stage32", group_stage32 as *const u8)
        .symbol("linen_group_stage64", group_stage64 as *const u8)
        .symbol("linen_group_stage_u64", group_stage_u64 as *const u8)
        .symbol("linen_group_stage_bool", group_stage_bool as *const u8)
        .symbol("linen_group_commit", group_commit as *const u8)
        .symbol("linen_write_output", write_output as *const u8)
        .symbol("linen_bounds_check", bounds_check as *const u8)
        .symbol("linen_store_get32", store_get32 as *const u8)
        .symbol("linen_store_get64", store_get64 as *const u8)
        .symbol("linen_store_get_u64", store_get_u64 as *const u8)
        .symbol("linen_store_get_bool", store_get_bool as *const u8)
        .symbol("linen_store_set32", store_set32 as *const u8)
        .symbol("linen_store_set64", store_set64 as *const u8)
        .symbol("linen_store_set_u64", store_set_u64 as *const u8)
        .symbol("linen_store_set_bool", store_set_bool as *const u8)
        .symbol("linen_seq_get32", seq_get32 as *const u8)
        .symbol("linen_seq_get64", seq_get64 as *const u8)
        .symbol("linen_seq_get_u64", seq_get_u64 as *const u8)
        .symbol("linen_seq_get_bool", seq_get_bool as *const u8)
        .symbol("linen_seq_set32", seq_set32 as *const u8)
        .symbol("linen_seq_set64", seq_set64 as *const u8)
        .symbol("linen_seq_set_u64", seq_set_u64 as *const u8)
        .symbol("linen_seq_set_bool", seq_set_bool as *const u8)
        .symbol("linen_event_length", event_length as *const u8)
        .symbol("linen_event_begin_loop", event_begin_loop as *const u8)
        .symbol("linen_event_read32", event_read32 as *const u8)
        .symbol("linen_event_read64", event_read64 as *const u8)
        .symbol("linen_event_read_u64", event_read_u64 as *const u8)
        .symbol("linen_event_read_bool", event_read_bool as *const u8)
        .symbol("linen_event_stage32", event_stage32 as *const u8)
        .symbol("linen_event_stage64", event_stage64 as *const u8)
        .symbol("linen_event_stage_u64", event_stage_u64 as *const u8)
        .symbol("linen_event_stage_bool", event_stage_bool as *const u8)
        .symbol("linen_event_emit", event_emit as *const u8)
        .symbol("linen_event_emit_result", event_emit_result as *const u8)
        .symbol("linen_event_schedule", event_schedule as *const u8)
        .symbol("linen_event_cancel", event_cancel as *const u8)
        .symbol("linen_event_reschedule", event_reschedule as *const u8)
        .symbol("linen_event_find", event_find as *const u8)
        .symbol("linen_event_clear", event_clear as *const u8)
        .symbol(
            "linen_event_result_payload32",
            event_result_payload32 as *const u8,
        )
        .symbol(
            "linen_event_result_payload64",
            event_result_payload64 as *const u8,
        )
        .symbol(
            "linen_event_result_payload_u64",
            event_result_payload_u64 as *const u8,
        )
        .symbol(
            "linen_event_result_payload_bool",
            event_result_payload_bool as *const u8,
        )
        .symbol(
            "linen_event_store_mutation",
            event_store_mutation as *const u8,
        )
        .symbol("linen_record_failure", record_failure as *const u8);
}
