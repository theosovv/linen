use cranelift_codegen::ir::{
    AbiParam, Block, BlockArg, FuncRef, Function, InstBuilder, StackSlot, StackSlotData,
    StackSlotKind, Type, UserFuncName, Value,
    condcodes::{FloatCC, IntCC},
    immediates::{Ieee32, Ieee64},
    types,
};
use cranelift_entity::EntityRef;
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use cranelift_jit::JITModule;
use cranelift_module::{FuncId, Linkage, Module, ModuleError};

type CompileResult<T> = Result<T, Box<ModuleError>>;
use linen::bytecode::{BinaryOp, MinMaxOp, UnaryMathOp};
use linen::ir::{CompareOp, WordOp};
use linen::kernel::{
    BlockId, ConversionOp, FrameKernelIr, KernelOp, OperationId, ScalarType, ScalarValue, ValueId,
};

#[derive(Clone, Copy)]
struct Helpers {
    sin32: FuncId,
    cos32: FuncId,
    sin64: FuncId,
    cos64: FuncId,
    exp64: FuncId,
    abs64: FuncId,
    min32: FuncId,
    max32: FuncId,
    min64: FuncId,
    max64: FuncId,
    phase: FuncId,
    phase_with_reset: FuncId,
    delay: FuncId,
    feedback_read32: FuncId,
    feedback_read64: FuncId,
    feedback_read_u64: FuncId,
    feedback_write32: FuncId,
    feedback_write64: FuncId,
    feedback_write_u64: FuncId,
    group_stage32: FuncId,
    group_stage64: FuncId,
    group_stage_u64: FuncId,
    group_stage_bool: FuncId,
    group_commit: FuncId,
    write_output: FuncId,
    bounds_check: FuncId,
    store_get32: FuncId,
    store_get64: FuncId,
    store_get_u64: FuncId,
    store_get_bool: FuncId,
    store_set32: FuncId,
    store_set64: FuncId,
    store_set_u64: FuncId,
    store_set_bool: FuncId,
    seq_get32: FuncId,
    seq_get64: FuncId,
    seq_get_u64: FuncId,
    seq_get_bool: FuncId,
    seq_set32: FuncId,
    seq_set64: FuncId,
    seq_set_u64: FuncId,
    seq_set_bool: FuncId,
    event_length: FuncId,
    event_begin_loop: FuncId,
    event_read32: FuncId,
    event_read64: FuncId,
    event_read_u64: FuncId,
    event_read_bool: FuncId,
    event_stage32: FuncId,
    event_stage64: FuncId,
    event_stage_u64: FuncId,
    event_stage_bool: FuncId,
    event_emit: FuncId,
    event_emit_result: FuncId,
    event_schedule: FuncId,
    event_cancel: FuncId,
    event_reschedule: FuncId,
    event_find: FuncId,
    event_clear: FuncId,
    event_result_payload32: FuncId,
    event_result_payload64: FuncId,
    event_result_payload_u64: FuncId,
    event_result_payload_bool: FuncId,
    event_store_mutation: FuncId,
    record_failure: FuncId,
}

fn import(
    module: &mut JITModule,
    name: &str,
    params: &[Type],
    result: Option<Type>,
) -> CompileResult<FuncId> {
    let mut signature = module.make_signature();
    signature
        .params
        .extend(params.iter().copied().map(AbiParam::new));
    if let Some(result) = result {
        signature.returns.push(AbiParam::new(result));
    }
    Ok(module.declare_function(name, Linkage::Import, &signature)?)
}

impl Helpers {
    fn declare(module: &mut JITModule) -> CompileResult<Self> {
        let pointer = module.target_config().pointer_type();
        let unary32 = &[types::F32];
        let unary64 = &[types::F64];
        let binary32 = &[types::F32, types::F32];
        let binary64 = &[types::F64, types::F64];
        let read = &[pointer, types::I64];
        let write32 = &[pointer, types::I64, types::I64, types::I64, types::F32];
        let write64 = &[pointer, types::I64, types::I64, types::I64, types::F64];
        let write_u64 = &[pointer, types::I64, types::I64, types::I64, types::I64];
        let phase = &[
            pointer,
            types::I64,
            types::I64,
            types::F32,
            types::I64,
            pointer,
        ];
        let phase_with_reset = &[
            pointer,
            types::I64,
            types::I64,
            types::I32,
            types::F32,
            types::I64,
            pointer,
        ];
        let stage32 = &[pointer, types::I64, types::I64, types::I32, types::F32];
        let stage64 = &[pointer, types::I64, types::I64, types::I32, types::F64];
        let stage_u64 = &[pointer, types::I64, types::I64, types::I32, types::I64];
        let stage_bool = &[pointer, types::I64, types::I64, types::I32, types::I32];
        let commit = &[pointer, types::I64, types::I64, types::I64];
        let output = &[
            pointer,
            types::I64,
            types::F32,
            types::I32,
            types::F32,
            types::I64,
        ];
        let failure = &[pointer, types::I32, types::I64, types::I64];
        let bounds = &[pointer, types::I64, types::I64, types::I64, types::I64];
        let store_get = &[
            pointer,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            pointer,
        ];
        let store_set32 = &[
            pointer,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            types::F32,
            types::I64,
        ];
        let store_set64 = &[
            pointer,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            types::F64,
            types::I64,
        ];
        let store_set_u64 = &[
            pointer,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
        ];
        let store_set_bool = &[
            pointer,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            types::I8,
            types::I64,
        ];
        let event_word = &[pointer, types::I64];
        let event_read = &[pointer, types::I64, types::I64, types::I64];
        let event_result = &[pointer, types::I64, types::I64];
        let event_stage32 = &[pointer, types::I64, types::I64, types::F32];
        let event_stage64 = &[pointer, types::I64, types::I64, types::F64];
        let event_stage_u64 = &[pointer, types::I64, types::I64, types::I64];
        let event_stage_bool = &[pointer, types::I64, types::I64, types::I8];
        let event_emit = &[pointer, types::I64, types::I64, types::I64, types::I64];
        let event_schedule = &[
            pointer,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
        ];
        let event_reschedule = &[
            pointer,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
        ];
        let event_cancel = &[
            pointer,
            types::I64,
            types::I64,
            types::I64,
            types::I64,
            pointer,
        ];
        let event_clear = &[pointer, types::I64, types::I64, types::I64, pointer];
        let event_store_mutation = &[pointer, types::I64, types::I64, types::I64];
        Ok(Self {
            sin32: import(module, "linen_sin32", unary32, Some(types::F32))?,
            cos32: import(module, "linen_cos32", unary32, Some(types::F32))?,
            sin64: import(module, "linen_sin64", unary64, Some(types::F64))?,
            cos64: import(module, "linen_cos64", unary64, Some(types::F64))?,
            exp64: import(module, "linen_exp64", unary64, Some(types::F64))?,
            abs64: import(module, "linen_abs64", unary64, Some(types::F64))?,
            min32: import(module, "linen_min32", binary32, Some(types::F32))?,
            max32: import(module, "linen_max32", binary32, Some(types::F32))?,
            min64: import(module, "linen_min64", binary64, Some(types::F64))?,
            max64: import(module, "linen_max64", binary64, Some(types::F64))?,
            phase: import(module, "linen_phase", phase, Some(types::I32))?,
            phase_with_reset: import(
                module,
                "linen_phase_with_reset",
                phase_with_reset,
                Some(types::I32),
            )?,
            delay: import(module, "linen_delay", phase, Some(types::I32))?,
            feedback_read32: import(module, "linen_feedback_read32", read, Some(types::F32))?,
            feedback_read64: import(module, "linen_feedback_read64", read, Some(types::F64))?,
            feedback_read_u64: import(module, "linen_feedback_read_u64", read, Some(types::I64))?,
            feedback_write32: import(module, "linen_feedback_write32", write32, Some(types::I32))?,
            feedback_write64: import(module, "linen_feedback_write64", write64, Some(types::I32))?,
            feedback_write_u64: import(
                module,
                "linen_feedback_write_u64",
                write_u64,
                Some(types::I32),
            )?,
            group_stage32: import(module, "linen_group_stage32", stage32, None)?,
            group_stage64: import(module, "linen_group_stage64", stage64, None)?,
            group_stage_u64: import(module, "linen_group_stage_u64", stage_u64, None)?,
            group_stage_bool: import(module, "linen_group_stage_bool", stage_bool, None)?,
            group_commit: import(module, "linen_group_commit", commit, Some(types::I32))?,
            write_output: import(module, "linen_write_output", output, Some(types::I32))?,
            bounds_check: import(module, "linen_bounds_check", bounds, Some(types::I32))?,
            store_get32: import(module, "linen_store_get32", store_get, Some(types::I32))?,
            store_get64: import(module, "linen_store_get64", store_get, Some(types::I32))?,
            store_get_u64: import(module, "linen_store_get_u64", store_get, Some(types::I32))?,
            store_get_bool: import(module, "linen_store_get_bool", store_get, Some(types::I32))?,
            store_set32: import(module, "linen_store_set32", store_set32, Some(types::I32))?,
            store_set64: import(module, "linen_store_set64", store_set64, Some(types::I32))?,
            store_set_u64: import(
                module,
                "linen_store_set_u64",
                store_set_u64,
                Some(types::I32),
            )?,
            store_set_bool: import(
                module,
                "linen_store_set_bool",
                store_set_bool,
                Some(types::I32),
            )?,
            seq_get32: import(module, "linen_seq_get32", store_get, Some(types::I32))?,
            seq_get64: import(module, "linen_seq_get64", store_get, Some(types::I32))?,
            seq_get_u64: import(module, "linen_seq_get_u64", store_get, Some(types::I32))?,
            seq_get_bool: import(module, "linen_seq_get_bool", store_get, Some(types::I32))?,
            seq_set32: import(module, "linen_seq_set32", store_set32, Some(types::I32))?,
            seq_set64: import(module, "linen_seq_set64", store_set64, Some(types::I32))?,
            seq_set_u64: import(module, "linen_seq_set_u64", store_set_u64, Some(types::I32))?,
            seq_set_bool: import(
                module,
                "linen_seq_set_bool",
                store_set_bool,
                Some(types::I32),
            )?,
            event_length: import(module, "linen_event_length", event_word, Some(types::I64))?,
            event_begin_loop: import(
                module,
                "linen_event_begin_loop",
                event_word,
                Some(types::I64),
            )?,
            event_read32: import(module, "linen_event_read32", event_read, Some(types::F32))?,
            event_read64: import(module, "linen_event_read64", event_read, Some(types::F64))?,
            event_read_u64: import(module, "linen_event_read_u64", event_read, Some(types::I64))?,
            event_read_bool: import(module, "linen_event_read_bool", event_read, Some(types::I8))?,
            event_stage32: import(module, "linen_event_stage32", event_stage32, None)?,
            event_stage64: import(module, "linen_event_stage64", event_stage64, None)?,
            event_stage_u64: import(module, "linen_event_stage_u64", event_stage_u64, None)?,
            event_stage_bool: import(module, "linen_event_stage_bool", event_stage_bool, None)?,
            event_emit: import(module, "linen_event_emit", event_emit, Some(types::I32))?,
            event_emit_result: import(
                module,
                "linen_event_emit_result",
                event_result,
                Some(types::I64),
            )?,
            event_schedule: import(
                module,
                "linen_event_schedule",
                event_schedule,
                Some(types::I32),
            )?,
            event_cancel: import(module, "linen_event_cancel", event_cancel, Some(types::I32))?,
            event_reschedule: import(
                module,
                "linen_event_reschedule",
                event_reschedule,
                Some(types::I32),
            )?,
            event_find: import(module, "linen_event_find", event_schedule, Some(types::I32))?,
            event_clear: import(module, "linen_event_clear", event_clear, Some(types::I32))?,
            event_result_payload32: import(
                module,
                "linen_event_result_payload32",
                event_result,
                Some(types::F32),
            )?,
            event_result_payload64: import(
                module,
                "linen_event_result_payload64",
                event_result,
                Some(types::F64),
            )?,
            event_result_payload_u64: import(
                module,
                "linen_event_result_payload_u64",
                event_result,
                Some(types::I64),
            )?,
            event_result_payload_bool: import(
                module,
                "linen_event_result_payload_bool",
                event_result,
                Some(types::I8),
            )?,
            event_store_mutation: import(
                module,
                "linen_event_store_mutation",
                event_store_mutation,
                Some(types::I32),
            )?,
            record_failure: import(module, "linen_record_failure", failure, None)?,
        })
    }
}

struct Compiler<'module, 'builder, 'ir> {
    module: &'module mut JITModule,
    builder: FunctionBuilder<'builder>,
    ir: &'ir FrameKernelIr,
    helpers: Helpers,
    error_block: Block,
    context: Value,
    frame: Value,
    sample_index: Value,
    sample_rate: Value,
    f32_slot: StackSlot,
    f64_slot: StackSlot,
    u64_slot: StackSlot,
    bool_slot: StackSlot,
}

impl<'module, 'builder, 'ir> Compiler<'module, 'builder, 'ir> {
    fn variable(&self, value: ValueId) -> Variable {
        let counts = self.ir.value_counts;
        let index = match value.ty() {
            ScalarType::F32 => value.index(),
            ScalarType::F64 => counts.f32_values + value.index(),
            ScalarType::U64 => counts.f32_values + counts.f64_values + value.index(),
            ScalarType::Bool => {
                counts.f32_values + counts.f64_values + counts.u64_values + value.index()
            }
        };
        Variable::new(index)
    }

    fn use_value(&mut self, value: ValueId) -> Value {
        let variable = self.variable(value);
        self.builder.use_var(variable)
    }

    fn define(&mut self, destination: ValueId, value: Value) {
        let variable = self.variable(destination);
        self.builder.def_var(variable, value);
    }

    fn local(&mut self, function: FuncId) -> FuncRef {
        self.module
            .declare_func_in_func(function, self.builder.func)
    }

    fn call(&mut self, function: FuncId, arguments: &[Value]) -> Option<Value> {
        let local = self.local(function);
        let instruction = self.builder.ins().call(local, arguments);
        self.builder.inst_results(instruction).first().copied()
    }

    fn operation(&mut self, operation: OperationId) -> Value {
        self.builder
            .ins()
            .iconst(types::I64, operation.index() as i64)
    }

    fn state(&mut self, state: linen::bytecode::StateId) -> Value {
        self.builder.ins().iconst(types::I64, state.index() as i64)
    }

    fn code(&mut self, code: u32) -> Value {
        self.builder.ins().iconst(types::I32, i64::from(code))
    }

    fn branch_status(
        &mut self,
        status: Value,
        code: u32,
        operation: OperationId,
        state: linen::bytecode::StateId,
    ) {
        let success = self.builder.create_block();
        let code_value = self.code(code);
        let operation_value = self.operation(operation);
        let state_value = self.state(state);
        self.builder.ins().brif(
            status,
            self.error_block,
            &[
                BlockArg::Value(code_value),
                BlockArg::Value(operation_value),
                BlockArg::Value(state_value),
            ],
            success,
            &[],
        );
        self.builder.switch_to_block(success);
    }

    fn branch_finite(
        &mut self,
        finite: Value,
        code: u32,
        operation: OperationId,
        state: linen::bytecode::StateId,
    ) {
        let success = self.builder.create_block();
        let code_value = self.code(code);
        let operation_value = self.operation(operation);
        let state_value = self.state(state);
        self.builder.ins().brif(
            finite,
            success,
            &[],
            self.error_block,
            &[
                BlockArg::Value(code_value),
                BlockArg::Value(operation_value),
                BlockArg::Value(state_value),
            ],
        );
        self.builder.switch_to_block(success);
    }

    fn is_finite(&mut self, value: Value, ty: ScalarType) -> Value {
        let absolute = self.builder.ins().fabs(value);
        let infinity = match ty {
            ScalarType::F32 => self
                .builder
                .ins()
                .f32const(Ieee32::with_bits(f32::INFINITY.to_bits())),
            ScalarType::F64 => self
                .builder
                .ins()
                .f64const(Ieee64::with_bits(f64::INFINITY.to_bits())),
            _ => panic!("finite check requires float"),
        };
        self.builder
            .ins()
            .fcmp(FloatCC::LessThan, absolute, infinity)
    }

    fn scalar_type(ty: ScalarType) -> Type {
        match ty {
            ScalarType::F32 => types::F32,
            ScalarType::F64 => types::F64,
            ScalarType::U64 => types::I64,
            ScalarType::Bool => types::I8,
        }
    }

    fn compile_const(&mut self, destination: ValueId, constant: ScalarValue) {
        let value = match constant {
            ScalarValue::F32(value) => self
                .builder
                .ins()
                .f32const(Ieee32::with_bits(value.to_bits())),
            ScalarValue::F64(value) => self
                .builder
                .ins()
                .f64const(Ieee64::with_bits(value.to_bits())),
            ScalarValue::U64(value) => self.builder.ins().iconst(types::I64, value as i64),
            ScalarValue::Bool(value) => self.builder.ins().iconst(types::I8, i64::from(value)),
        };
        self.define(destination, value);
    }

    fn compile_binary(
        &mut self,
        op: BinaryOp,
        destination: ValueId,
        left: ValueId,
        right: ValueId,
    ) {
        let left = self.use_value(left);
        let right = self.use_value(right);
        let value = match destination.ty() {
            ScalarType::F32 | ScalarType::F64 => match op {
                BinaryOp::Add => self.builder.ins().fadd(left, right),
                BinaryOp::Subtract => self.builder.ins().fsub(left, right),
                BinaryOp::Multiply => self.builder.ins().fmul(left, right),
                BinaryOp::Divide => self.builder.ins().fdiv(left, right),
            },
            ScalarType::U64 => match op {
                BinaryOp::Add => self.builder.ins().iadd(left, right),
                BinaryOp::Subtract => self.builder.ins().isub(left, right),
                BinaryOp::Multiply => self.builder.ins().imul(left, right),
                BinaryOp::Divide => panic!("verified U64 division cannot compile"),
            },
            ScalarType::Bool => panic!("verified Bool binary cannot compile"),
        };
        self.define(destination, value);
    }

    fn compile_math(&mut self, op: UnaryMathOp, destination: ValueId, source: ValueId) {
        let source = self.use_value(source);
        let helper = match (destination.ty(), op) {
            (ScalarType::F32, UnaryMathOp::Sin) => self.helpers.sin32,
            (ScalarType::F32, UnaryMathOp::Cos) => self.helpers.cos32,
            (ScalarType::F64, UnaryMathOp::Sin) => self.helpers.sin64,
            (ScalarType::F64, UnaryMathOp::Cos) => self.helpers.cos64,
            (ScalarType::F64, UnaryMathOp::Exp) => self.helpers.exp64,
            (ScalarType::F64, UnaryMathOp::Abs) => self.helpers.abs64,
            _ => panic!("verified unary math operation must be supported"),
        };
        let value = self
            .call(helper, &[source])
            .expect("math helper returns a value");
        self.define(destination, value);
    }

    fn compile_min_max(
        &mut self,
        op: MinMaxOp,
        destination: ValueId,
        left: ValueId,
        right: ValueId,
    ) {
        let left = self.use_value(left);
        let right = self.use_value(right);
        let helper = match (destination.ty(), op) {
            (ScalarType::F32, MinMaxOp::Min) => self.helpers.min32,
            (ScalarType::F32, MinMaxOp::Max) => self.helpers.max32,
            (ScalarType::F64, MinMaxOp::Min) => self.helpers.min64,
            (ScalarType::F64, MinMaxOp::Max) => self.helpers.max64,
            _ => panic!("verified min/max operation must be supported"),
        };
        let value = self
            .call(helper, &[left, right])
            .expect("min/max helper returns a value");
        self.define(destination, value);
    }

    fn compile_compare(
        &mut self,
        op: CompareOp,
        destination: ValueId,
        left: ValueId,
        right: ValueId,
    ) {
        let ty = left.ty();
        let left = self.use_value(left);
        let right = self.use_value(right);
        let value = match ty {
            ScalarType::F32 | ScalarType::F64 => {
                let condition = match op {
                    CompareOp::Less => FloatCC::LessThan,
                    CompareOp::LessEqual => FloatCC::LessThanOrEqual,
                    CompareOp::Greater => FloatCC::GreaterThan,
                    CompareOp::GreaterEqual => FloatCC::GreaterThanOrEqual,
                    CompareOp::EqualEqual => FloatCC::Equal,
                    CompareOp::NotEqual => FloatCC::NotEqual,
                };
                self.builder.ins().fcmp(condition, left, right)
            }
            ScalarType::U64 => {
                let condition = match op {
                    CompareOp::Less => IntCC::UnsignedLessThan,
                    CompareOp::LessEqual => IntCC::UnsignedLessThanOrEqual,
                    CompareOp::Greater => IntCC::UnsignedGreaterThan,
                    CompareOp::GreaterEqual => IntCC::UnsignedGreaterThanOrEqual,
                    CompareOp::EqualEqual => IntCC::Equal,
                    CompareOp::NotEqual => IntCC::NotEqual,
                };
                self.builder.ins().icmp(condition, left, right)
            }
            ScalarType::Bool => panic!("verified Bool comparison cannot compile"),
        };
        self.define(destination, value);
    }

    fn compile_lazy(
        &mut self,
        condition: ValueId,
        destination: ValueId,
        when_true: BlockId,
        when_false: BlockId,
    ) {
        let condition = self.use_value(condition);
        let true_block = self.builder.create_block();
        let false_block = self.builder.create_block();
        let merge = self.builder.create_block();
        self.builder
            .append_block_param(merge, Self::scalar_type(destination.ty()));
        self.builder
            .ins()
            .brif(condition, true_block, &[], false_block, &[]);

        self.builder.switch_to_block(true_block);
        self.compile_block(when_true);
        let output = self.ir.blocks[when_true.index()]
            .output
            .expect("verified true lazy output");
        let value = self.use_value(output);
        self.builder.ins().jump(merge, &[BlockArg::Value(value)]);

        self.builder.switch_to_block(false_block);
        self.compile_block(when_false);
        let output = self.ir.blocks[when_false.index()]
            .output
            .expect("verified false lazy output");
        let value = self.use_value(output);
        self.builder.ins().jump(merge, &[BlockArg::Value(value)]);

        self.builder.switch_to_block(merge);
        let value = self.builder.block_params(merge)[0];
        self.define(destination, value);
    }

    fn read_feedback(&mut self, destination: ValueId, state: linen::bytecode::StateId) {
        let state = self.state(state);
        let helper = match destination.ty() {
            ScalarType::F32 => self.helpers.feedback_read32,
            ScalarType::F64 => self.helpers.feedback_read64,
            ScalarType::U64 => self.helpers.feedback_read_u64,
            ScalarType::Bool => panic!("verified Bool feedback cannot compile"),
        };
        let value = self
            .call(helper, &[self.context, state])
            .expect("feedback helper returns a value");
        self.define(destination, value);
    }

    fn write_feedback(
        &mut self,
        operation: OperationId,
        state: linen::bytecode::StateId,
        value: ValueId,
    ) {
        let ty = value.ty();
        let value = self.use_value(value);
        let operation_value = self.operation(operation);
        let state_value = self.state(state);
        let helper = match ty {
            ScalarType::F32 => self.helpers.feedback_write32,
            ScalarType::F64 => self.helpers.feedback_write64,
            ScalarType::U64 => self.helpers.feedback_write_u64,
            ScalarType::Bool => panic!("verified Bool feedback cannot compile"),
        };
        let status = self
            .call(
                helper,
                &[
                    self.context,
                    operation_value,
                    state_value,
                    self.sample_index,
                    value,
                ],
            )
            .expect("feedback write helper returns status");
        self.branch_status(status, 3, operation, state);
    }

    fn word(&mut self, value: u64) -> Value {
        self.builder.ins().iconst(types::I64, value as i64)
    }

    fn compile_store_check(
        &mut self,
        operation: OperationId,
        store: u64,
        index: Value,
        capacity: u64,
    ) {
        let operation_value = self.operation(operation);
        let store = self.word(store);
        let capacity = self.word(capacity);
        let status = self
            .call(
                self.helpers.bounds_check,
                &[self.context, operation_value, store, index, capacity],
            )
            .expect("bounds check helper returns status");
        self.branch_status(status, 7, operation, linen::bytecode::StateId::new(0));
    }

    fn compile_store_get(
        &mut self,
        operation: OperationId,
        dst: ValueId,
        store: usize,
        index: ValueId,
        leaf: usize,
    ) {
        let descriptor = &self.ir.stores[store];
        let capacity = descriptor.capacity;
        let leaves_per_element = descriptor.leaves_per_element;
        let (helper, slot, ty) = match dst.ty() {
            ScalarType::F32 => (self.helpers.store_get32, self.f32_slot, types::F32),
            ScalarType::F64 => (self.helpers.store_get64, self.f64_slot, types::F64),
            ScalarType::U64 => (self.helpers.store_get_u64, self.u64_slot, types::I64),
            ScalarType::Bool => (self.helpers.store_get_bool, self.bool_slot, types::I8),
        };
        let output =
            self.builder
                .ins()
                .stack_addr(self.module.target_config().pointer_type(), slot, 0);
        let operation_value = self.operation(operation);
        let store = self.word(store as u64);
        let index = self.use_value(index);
        let leaf = self.word(leaf as u64);
        let capacity = self.word(capacity);
        let leaves_per_element = self.word(leaves_per_element as u64);
        let status = self
            .call(
                helper,
                &[
                    self.context,
                    operation_value,
                    store,
                    index,
                    leaf,
                    capacity,
                    leaves_per_element,
                    self.sample_index,
                    output,
                ],
            )
            .expect("StoreGet helper returns status");
        self.branch_status(status, 7, operation, linen::bytecode::StateId::new(0));
        let value =
            self.builder
                .ins()
                .stack_load(self.module.target_config().pointer_type(), ty, slot, 0);
        self.define(dst, value);
    }

    fn compile_store_set(
        &mut self,
        operation: OperationId,
        store: usize,
        index: ValueId,
        values: &[ValueId],
    ) {
        let descriptor = &self.ir.stores[store];
        let capacity = descriptor.capacity;
        let leaves_per_element = descriptor.leaves_per_element;
        let index = self.use_value(index);
        self.compile_store_check(operation, store as u64, index, capacity);
        self.compile_store_mutation(operation, index);
        for (leaf, value) in values.iter().enumerate() {
            let source = self.use_value(*value);
            let helper = match value.ty() {
                ScalarType::F32 => self.helpers.store_set32,
                ScalarType::F64 => self.helpers.store_set64,
                ScalarType::U64 => self.helpers.store_set_u64,
                ScalarType::Bool => self.helpers.store_set_bool,
            };
            let operation_value = self.operation(operation);
            let store = self.word(store as u64);
            let leaf = self.word(leaf as u64);
            let capacity = self.word(capacity);
            let leaves_per_element = self.word(leaves_per_element as u64);
            let status = self
                .call(
                    helper,
                    &[
                        self.context,
                        operation_value,
                        store,
                        index,
                        leaf,
                        capacity,
                        leaves_per_element,
                        source,
                        self.sample_index,
                    ],
                )
                .expect("StoreSet helper returns status");
            self.branch_status(status, 7, operation, linen::bytecode::StateId::new(0));
        }
    }

    fn compile_seq_get(
        &mut self,
        operation: OperationId,
        dst: ValueId,
        sequence: usize,
        index: ValueId,
        leaf: usize,
    ) {
        let descriptor = &self.ir.sequences[sequence];
        let capacity = descriptor.capacity;
        let leaves_per_element = descriptor.leaves_per_element;
        let (helper, slot, ty) = match dst.ty() {
            ScalarType::F32 => (self.helpers.seq_get32, self.f32_slot, types::F32),
            ScalarType::F64 => (self.helpers.seq_get64, self.f64_slot, types::F64),
            ScalarType::U64 => (self.helpers.seq_get_u64, self.u64_slot, types::I64),
            ScalarType::Bool => (self.helpers.seq_get_bool, self.bool_slot, types::I8),
        };
        let output =
            self.builder
                .ins()
                .stack_addr(self.module.target_config().pointer_type(), slot, 0);
        let operation_value = self.operation(operation);
        let store = self.word(sequence as u64);
        let index = self.use_value(index);
        let leaf = self.word(leaf as u64);
        let capacity = self.word(capacity);
        let leaves_per_element = self.word(leaves_per_element as u64);
        let status = self
            .call(
                helper,
                &[
                    self.context,
                    operation_value,
                    store,
                    index,
                    leaf,
                    capacity,
                    leaves_per_element,
                    self.sample_index,
                    output,
                ],
            )
            .expect("SeqGet helper returns status");
        self.branch_status(status, 7, operation, linen::bytecode::StateId::new(0));
        let value =
            self.builder
                .ins()
                .stack_load(self.module.target_config().pointer_type(), ty, slot, 0);
        self.define(dst, value);
    }

    fn compile_seq_write(
        &mut self,
        operation: OperationId,
        sequence: usize,
        element: u64,
        values: &[ValueId],
    ) {
        let descriptor = &self.ir.sequences[sequence];
        let capacity = descriptor.capacity;
        let leaves_per_element = descriptor.leaves_per_element;
        let index = self.word(element);
        self.compile_store_check(operation, u64::MAX, index, capacity);
        for (leaf, value) in values.iter().enumerate() {
            let source = self.use_value(*value);
            let helper = match value.ty() {
                ScalarType::F32 => self.helpers.seq_set32,
                ScalarType::F64 => self.helpers.seq_set64,
                ScalarType::U64 => self.helpers.seq_set_u64,
                ScalarType::Bool => self.helpers.seq_set_bool,
            };
            let operation_value = self.operation(operation);
            let store = self.word(sequence as u64);
            let leaf = self.word(leaf as u64);
            let capacity = self.word(capacity);
            let leaves_per_element = self.word(leaves_per_element as u64);
            let status = self
                .call(
                    helper,
                    &[
                        self.context,
                        operation_value,
                        store,
                        index,
                        leaf,
                        capacity,
                        leaves_per_element,
                        source,
                        self.sample_index,
                    ],
                )
                .expect("SeqWrite helper returns status");
            self.branch_status(status, 7, operation, linen::bytecode::StateId::new(0));
        }
    }

    fn compile_event_length(&mut self, dst: ValueId, stream: usize) {
        let stream = self.word(stream as u64);
        let value = self
            .call(self.helpers.event_length, &[self.context, stream])
            .expect("event length helper returns a value");
        self.define(dst, value);
    }

    fn compile_event_read(&mut self, dst: ValueId, index: ValueId, control: usize, leaf: usize) {
        let control = self.word(control as u64);
        let index = self.use_value(index);
        let leaf = self.word(leaf as u64);
        let helper = match dst.ty() {
            ScalarType::F32 => self.helpers.event_read32,
            ScalarType::F64 => self.helpers.event_read64,
            ScalarType::U64 => self.helpers.event_read_u64,
            ScalarType::Bool => self.helpers.event_read_bool,
        };
        let value = self
            .call(helper, &[self.context, control, index, leaf])
            .expect("event read helper returns a value");
        self.define(dst, value);
    }

    fn compile_emit(
        &mut self,
        operation: OperationId,
        call: usize,
        stream: usize,
        values: &[ValueId],
    ) {
        for (leaf, value) in values.iter().enumerate() {
            let source = self.use_value(*value);
            let call_value = self.word(call as u64);
            let leaf = self.word(leaf as u64);
            let helper = match value.ty() {
                ScalarType::F32 => self.helpers.event_stage32,
                ScalarType::F64 => self.helpers.event_stage64,
                ScalarType::U64 => self.helpers.event_stage_u64,
                ScalarType::Bool => self.helpers.event_stage_bool,
            };
            let _ = self.call(helper, &[self.context, call_value, leaf, source]);
        }
        let call = self.word(call as u64);
        let stream = self.word(stream as u64);
        let operation_value = self.operation(operation);
        let status = self
            .call(
                self.helpers.event_emit,
                &[
                    self.context,
                    call,
                    stream,
                    operation_value,
                    self.sample_index,
                ],
            )
            .expect("event emit helper returns status");
        self.branch_status(status, 8, operation, linen::bytecode::StateId::new(0));
    }

    fn compile_emit_result(&mut self, dst: ValueId, call: usize, leaf: usize) {
        let call = self.word(call as u64);
        let leaf = self.word(leaf as u64);
        let value = self
            .call(self.helpers.event_emit_result, &[self.context, call, leaf])
            .expect("emit result helper returns a value");
        self.define(dst, value);
    }

    fn compile_schedule(
        &mut self,
        operation: OperationId,
        call: usize,
        scheduler: usize,
        at: ValueId,
        values: &[ValueId],
    ) {
        for (leaf, value) in values.iter().enumerate() {
            let source = self.use_value(*value);
            let call_value = self.word(call as u64);
            let leaf = self.word(leaf as u64);
            let helper = match value.ty() {
                ScalarType::F32 => self.helpers.event_stage32,
                ScalarType::F64 => self.helpers.event_stage64,
                ScalarType::U64 => self.helpers.event_stage_u64,
                ScalarType::Bool => self.helpers.event_stage_bool,
            };
            let _ = self.call(helper, &[self.context, call_value, leaf, source]);
        }
        let call = self.word(call as u64);
        let scheduler = self.word(scheduler as u64);
        let at = self.use_value(at);
        let operation_value = self.operation(operation);
        let status = self
            .call(
                self.helpers.event_schedule,
                &[
                    self.context,
                    call,
                    scheduler,
                    at,
                    operation_value,
                    self.sample_index,
                ],
            )
            .expect("event schedule helper returns status");
        self.branch_status(status, 8, operation, linen::bytecode::StateId::new(0));
    }

    fn compile_cancel(
        &mut self,
        operation: OperationId,
        dst: ValueId,
        scheduler: usize,
        id: ValueId,
    ) {
        let scheduler = self.word(scheduler as u64);
        let id = self.use_value(id);
        let operation_value = self.operation(operation);
        let output = self.builder.ins().stack_addr(
            self.module.target_config().pointer_type(),
            self.bool_slot,
            0,
        );
        let status = self
            .call(
                self.helpers.event_cancel,
                &[
                    self.context,
                    scheduler,
                    id,
                    operation_value,
                    self.sample_index,
                    output,
                ],
            )
            .expect("event cancel helper returns status");
        self.branch_status(status, 8, operation, linen::bytecode::StateId::new(0));
        let value = self.builder.ins().stack_load(
            self.module.target_config().pointer_type(),
            types::I8,
            self.bool_slot,
            0,
        );
        self.define(dst, value);
    }

    fn compile_reschedule(
        &mut self,
        operation: OperationId,
        call: usize,
        scheduler: usize,
        id: ValueId,
        new_at: ValueId,
    ) {
        let call = self.word(call as u64);
        let scheduler = self.word(scheduler as u64);
        let id = self.use_value(id);
        let new_at = self.use_value(new_at);
        let operation_value = self.operation(operation);
        let status = self
            .call(
                self.helpers.event_reschedule,
                &[
                    self.context,
                    call,
                    scheduler,
                    id,
                    new_at,
                    operation_value,
                    self.sample_index,
                ],
            )
            .expect("event reschedule helper returns status");
        self.branch_status(status, 8, operation, linen::bytecode::StateId::new(0));
    }

    fn compile_find(&mut self, operation: OperationId, call: usize, scheduler: usize, id: ValueId) {
        let call = self.word(call as u64);
        let scheduler = self.word(scheduler as u64);
        let id = self.use_value(id);
        let operation_value = self.operation(operation);
        let status = self
            .call(
                self.helpers.event_find,
                &[
                    self.context,
                    call,
                    scheduler,
                    id,
                    operation_value,
                    self.sample_index,
                ],
            )
            .expect("event find helper returns status");
        self.branch_status(status, 8, operation, linen::bytecode::StateId::new(0));
    }

    fn compile_clear(&mut self, operation: OperationId, dst: ValueId, scheduler: usize) {
        let scheduler = self.word(scheduler as u64);
        let operation_value = self.operation(operation);
        let output = self.builder.ins().stack_addr(
            self.module.target_config().pointer_type(),
            self.u64_slot,
            0,
        );
        let status = self
            .call(
                self.helpers.event_clear,
                &[
                    self.context,
                    scheduler,
                    operation_value,
                    self.sample_index,
                    output,
                ],
            )
            .expect("event clear helper returns status");
        self.branch_status(status, 8, operation, linen::bytecode::StateId::new(0));
        let value = self.builder.ins().stack_load(
            self.module.target_config().pointer_type(),
            types::I64,
            self.u64_slot,
            0,
        );
        self.define(dst, value);
    }

    fn compile_event_result_payload(&mut self, dst: ValueId, call: usize, leaf: usize) {
        let call = self.word(call as u64);
        let leaf = self.word(leaf as u64);
        let helper = match dst.ty() {
            ScalarType::F32 => self.helpers.event_result_payload32,
            ScalarType::F64 => self.helpers.event_result_payload64,
            ScalarType::U64 => self.helpers.event_result_payload_u64,
            ScalarType::Bool => self.helpers.event_result_payload_bool,
        };
        let value = self
            .call(helper, &[self.context, call, leaf])
            .expect("event result payload helper returns a value");
        self.define(dst, value);
    }

    fn compile_store_mutation(
        &mut self,
        operation: OperationId,
        index: cranelift_codegen::ir::Value,
    ) {
        let operation_value = self.operation(operation);
        let status = self
            .call(
                self.helpers.event_store_mutation,
                &[self.context, operation_value, index, self.sample_index],
            )
            .expect("event store mutation helper returns status");
        self.branch_status(status, 8, operation, linen::bytecode::StateId::new(0));
    }

    #[allow(clippy::too_many_arguments)]
    fn compile_bounded_loop(
        &mut self,
        _operation: OperationId,
        length: ValueId,
        index: ValueId,
        initial: &[ValueId],
        accumulators: &[ValueId],
        next: &[ValueId],
        body: BlockId,
        body_outputs: &[ValueId],
        control: usize,
        event: Option<usize>,
    ) {
        let length = if event.is_some() {
            let control = self.word(control as u64);
            self.call(self.helpers.event_begin_loop, &[self.context, control])
                .expect("event begin loop helper returns a length")
        } else {
            self.use_value(length)
        };
        let zero = self.builder.ins().iconst(types::I64, 0);
        self.define(index, zero);
        for (initial, accumulator) in initial.iter().zip(accumulators) {
            let value = self.use_value(*initial);
            self.define(*accumulator, value);
        }
        let header = self.builder.create_block();
        let body_block = self.builder.create_block();
        let exit = self.builder.create_block();
        self.builder.ins().jump(header, &[]);

        self.builder.switch_to_block(header);
        let current = self.use_value(index);
        let condition = self
            .builder
            .ins()
            .icmp(IntCC::UnsignedLessThan, current, length);
        self.builder
            .ins()
            .brif(condition, body_block, &[], exit, &[]);

        self.builder.switch_to_block(body_block);
        self.compile_block(body);
        for (next, output) in next.iter().zip(body_outputs) {
            let value = self.use_value(*output);
            self.define(*next, value);
        }
        for (accumulator, next) in accumulators.iter().zip(next) {
            let value = self.use_value(*next);
            self.define(*accumulator, value);
        }
        let current = self.use_value(index);
        let one = self.builder.ins().iconst(types::I64, 1);
        let following = self.builder.ins().iadd(current, one);
        self.define(index, following);
        self.builder.ins().jump(header, &[]);
        self.builder.switch_to_block(exit);
    }

    fn compile_runtime_match(
        &mut self,
        operation: OperationId,
        arms: &[linen::kernel::KernelMatchArm],
        results: &[ValueId],
    ) {
        let merge = self.builder.create_block();
        for arm in arms {
            let arm_block = self.builder.create_block();
            let next = self.builder.create_block();
            if let Some(condition) = arm.condition {
                let condition = self.use_value(condition);
                self.builder
                    .ins()
                    .brif(condition, arm_block, &[], next, &[]);
            } else {
                self.builder.ins().jump(arm_block, &[]);
            }
            self.builder.switch_to_block(arm_block);
            self.compile_block(arm.body);
            for (result, output) in results.iter().zip(&arm.outputs) {
                let value = self.use_value(*output);
                self.define(*result, value);
            }
            self.builder.ins().jump(merge, &[]);
            self.builder.switch_to_block(next);
        }
        let code = self.code(6);
        let operation_value = self.operation(operation);
        let state = self.state(linen::bytecode::StateId::new(0));
        self.builder.ins().jump(
            self.error_block,
            &[
                BlockArg::Value(code),
                BlockArg::Value(operation_value),
                BlockArg::Value(state),
            ],
        );
        self.builder.switch_to_block(merge);
    }

    fn compile_operation(&mut self, operation: OperationId, kind: &KernelOp) {
        match kind {
            KernelOp::Const { dst, value } => self.compile_const(*dst, *value),
            KernelOp::Convert { op, dst, src } => {
                let source = self.use_value(*src);
                let value = match op {
                    ConversionOp::Copy => source,
                    ConversionOp::F64ToF32 => self.builder.ins().fdemote(types::F32, source),
                    ConversionOp::F32ToF64 => self.builder.ins().fpromote(types::F64, source),
                    ConversionOp::U64ToF64 => self.builder.ins().fcvt_from_uint(types::F64, source),
                    ConversionOp::F64ToU64 => self.builder.ins().fcvt_to_uint(types::I64, source),
                    ConversionOp::U64ToF32 => self.builder.ins().fcvt_from_uint(types::F32, source),
                };
                self.define(*dst, value);
            }
            KernelOp::Neg { dst, src } => {
                let source = self.use_value(*src);
                let value = match dst.ty() {
                    ScalarType::F32 | ScalarType::F64 => self.builder.ins().fneg(source),
                    ScalarType::U64 => self.builder.ins().ineg(source),
                    ScalarType::Bool => panic!("verified Bool negation cannot compile"),
                };
                self.define(*dst, value);
            }
            KernelOp::Binary { op, dst, lhs, rhs } => {
                self.compile_binary(*op, *dst, *lhs, *rhs);
            }
            KernelOp::SampleRate { dst } => {
                let value = self
                    .builder
                    .ins()
                    .fcvt_from_uint(types::F64, self.sample_rate);
                self.define(*dst, value);
            }
            KernelOp::EnsureFinite { dst, src } => {
                let source = self.use_value(*src);
                let finite = self.is_finite(source, src.ty());
                self.branch_finite(finite, 1, operation, linen::bytecode::StateId::new(0));
                self.define(*dst, source);
            }
            KernelOp::Ensure { dst, condition } => {
                let condition = self.use_value(*condition);
                self.branch_finite(condition, 6, operation, linen::bytecode::StateId::new(0));
                self.define(*dst, condition);
            }
            KernelOp::UnaryMath { op, dst, src } => self.compile_math(*op, *dst, *src),
            KernelOp::MinMax { op, dst, lhs, rhs } => {
                self.compile_min_max(*op, *dst, *lhs, *rhs);
            }
            KernelOp::Compare { op, dst, lhs, rhs } => {
                self.compile_compare(*op, *dst, *lhs, *rhs);
            }
            KernelOp::WordBinary { op, dst, lhs, rhs } => {
                let left = self.use_value(*lhs);
                let right = self.use_value(*rhs);
                let value = match op {
                    WordOp::Xor => self.builder.ins().bxor(left, right),
                    WordOp::ShiftLeft => {
                        let right = self.builder.ins().band_imm_u(right, 63);
                        self.builder.ins().ishl(left, right)
                    }
                    WordOp::ShiftRight => {
                        let right = self.builder.ins().band_imm_u(right, 63);
                        self.builder.ins().ushr(left, right)
                    }
                };
                self.define(*dst, value);
            }
            KernelOp::Select {
                condition,
                dst,
                when_true,
                when_false,
            } => {
                let condition = self.use_value(*condition);
                let when_true = self.use_value(*when_true);
                let when_false = self.use_value(*when_false);
                let value = self.builder.ins().select(condition, when_true, when_false);
                self.define(*dst, value);
            }
            KernelOp::LazySelect {
                condition,
                dst,
                when_true,
                when_false,
            } => self.compile_lazy(*condition, *dst, *when_true, *when_false),
            KernelOp::Phase {
                dst,
                frequency,
                state,
            } => {
                let frequency = self.use_value(*frequency);
                let operation_value = self.operation(operation);
                let state_value = self.state(*state);
                let output = self.builder.ins().stack_addr(
                    self.module.target_config().pointer_type(),
                    self.f64_slot,
                    0,
                );
                let status = self
                    .call(
                        self.helpers.phase,
                        &[
                            self.context,
                            operation_value,
                            state_value,
                            frequency,
                            self.sample_index,
                            output,
                        ],
                    )
                    .expect("phase helper returns status");
                self.branch_status(status, 2, operation, *state);
                let value = self.builder.ins().stack_load(
                    self.module.target_config().pointer_type(),
                    types::F64,
                    self.f64_slot,
                    0,
                );
                self.define(*dst, value);
            }
            KernelOp::PhaseWithReset {
                dst,
                reset,
                frequency,
                state,
            } => {
                let reset = self.use_value(*reset);
                let reset = self.builder.ins().uextend(types::I32, reset);
                let frequency = self.use_value(*frequency);
                let operation_value = self.operation(operation);
                let state_value = self.state(*state);
                let output = self.builder.ins().stack_addr(
                    self.module.target_config().pointer_type(),
                    self.f64_slot,
                    0,
                );
                let status = self
                    .call(
                        self.helpers.phase_with_reset,
                        &[
                            self.context,
                            operation_value,
                            state_value,
                            reset,
                            frequency,
                            self.sample_index,
                            output,
                        ],
                    )
                    .expect("phase-with-reset helper returns status");
                self.branch_status(status, 2, operation, *state);
                let value = self.builder.ins().stack_load(
                    self.module.target_config().pointer_type(),
                    types::F64,
                    self.f64_slot,
                    0,
                );
                self.define(*dst, value);
            }
            KernelOp::PhaseStep { dst, frequency } => {
                let frequency = self.use_value(*frequency);
                let finite = self.is_finite(frequency, ScalarType::F32);
                self.branch_finite(finite, 1, operation, linen::bytecode::StateId::new(0));
                let frequency = self.builder.ins().fpromote(types::F64, frequency);
                let rate = self
                    .builder
                    .ins()
                    .fcvt_from_uint(types::F64, self.sample_rate);
                let value = self.builder.ins().fdiv(frequency, rate);
                self.define(*dst, value);
            }
            KernelOp::Delay { dst, input, state } => {
                let input = self.use_value(*input);
                let operation_value = self.operation(operation);
                let state_value = self.state(*state);
                let output = self.builder.ins().stack_addr(
                    self.module.target_config().pointer_type(),
                    self.f32_slot,
                    0,
                );
                let status = self
                    .call(
                        self.helpers.delay,
                        &[
                            self.context,
                            operation_value,
                            state_value,
                            input,
                            self.sample_index,
                            output,
                        ],
                    )
                    .expect("delay helper returns status");
                self.branch_status(status, 3, operation, *state);
                let value = self.builder.ins().stack_load(
                    self.module.target_config().pointer_type(),
                    types::F32,
                    self.f32_slot,
                    0,
                );
                self.define(*dst, value);
            }
            KernelOp::FeedbackRead { dst, state }
            | KernelOp::FeedbackGroupRead { dst, state, .. } => {
                self.read_feedback(*dst, *state);
            }
            KernelOp::FeedbackWrite { dst, value, state } => {
                self.write_feedback(operation, *state, *value);
                let value = self.use_value(*value);
                self.define(*dst, value);
            }
            KernelOp::FeedbackGroupWrite { dst, value, .. } => {
                let value = self.use_value(*value);
                self.define(*dst, value);
            }
            KernelOp::FeedbackGroupCommit {
                group,
                fields,
                outputs,
            } => {
                for (index, output) in outputs.iter().enumerate() {
                    self.compile_stage(*group, index, true, *output);
                }
                for (index, field) in fields.iter().enumerate() {
                    self.compile_stage(*group, index, false, field.value);
                }
                let operation_value = self.operation(operation);
                let group_value = self.builder.ins().iconst(types::I64, group.index() as i64);
                let status = self
                    .call(
                        self.helpers.group_commit,
                        &[
                            self.context,
                            operation_value,
                            group_value,
                            self.sample_index,
                        ],
                    )
                    .expect("group commit helper returns status");
                let state = fields[0].state;
                self.branch_status(status, 3, operation, state);
            }
            KernelOp::BoundsCheck {
                dst,
                index,
                store,
                capacity,
            } => {
                let index_value = self.use_value(*index);
                let store = store.map_or(u64::MAX, |store| store as u64);
                self.compile_store_check(operation, store, index_value, *capacity);
                self.define(*dst, index_value);
            }
            KernelOp::StoreGet {
                dst,
                store,
                index,
                leaf,
            } => self.compile_store_get(operation, *dst, *store, *index, *leaf),
            KernelOp::StoreSet {
                store,
                index,
                values,
            } => self.compile_store_set(operation, *store, *index, values),
            KernelOp::SeqWrite {
                sequence,
                element,
                values,
            } => self.compile_seq_write(operation, *sequence, *element, values),
            KernelOp::SeqGet {
                dst,
                sequence,
                index,
                leaf,
            } => self.compile_seq_get(operation, *dst, *sequence, *index, *leaf),
            KernelOp::EventLength { dst, stream } => self.compile_event_length(*dst, *stream),
            KernelOp::EventRead {
                dst,
                index,
                control,
                leaf,
            } => self.compile_event_read(*dst, *index, *control, *leaf),
            KernelOp::Emit {
                call,
                stream,
                values,
            } => self.compile_emit(operation, *call, *stream, values),
            KernelOp::EmitResult { dst, call, leaf } => {
                self.compile_emit_result(*dst, *call, *leaf)
            }
            KernelOp::Schedule {
                call,
                scheduler,
                at,
                values,
            } => self.compile_schedule(operation, *call, *scheduler, *at, values),
            KernelOp::Cancel { dst, scheduler, id } => {
                self.compile_cancel(operation, *dst, *scheduler, *id)
            }
            KernelOp::Reschedule {
                call,
                scheduler,
                id,
                new_at,
            } => self.compile_reschedule(operation, *call, *scheduler, *id, *new_at),
            KernelOp::Find {
                call,
                scheduler,
                id,
            } => self.compile_find(operation, *call, *scheduler, *id),
            KernelOp::Clear { dst, scheduler } => self.compile_clear(operation, *dst, *scheduler),
            KernelOp::EventResultPayload { dst, call, leaf } => {
                self.compile_event_result_payload(*dst, *call, *leaf)
            }
            KernelOp::BoundedLoop {
                length,
                index,
                initial,
                accumulators,
                next,
                body,
                body_outputs,
                control,
                event,
                ..
            } => self.compile_bounded_loop(
                operation,
                *length,
                *index,
                initial,
                accumulators,
                next,
                *body,
                body_outputs,
                *control,
                *event,
            ),
            KernelOp::RuntimeMatch { arms, results } => {
                self.compile_runtime_match(operation, arms, results)
            }
            KernelOp::SetOutput { src } => {
                self.compile_output(operation, *src, None);
            }
            KernelOp::SetStereoOutput { left, right } => {
                self.compile_output(operation, *left, Some(*right));
            }
        }
    }

    fn compile_stage(
        &mut self,
        group: linen::ir::StateGroupId,
        index: usize,
        output: bool,
        value: ValueId,
    ) {
        let ty = value.ty();
        let mut source = self.use_value(value);
        let helper = match ty {
            ScalarType::F32 => self.helpers.group_stage32,
            ScalarType::F64 => self.helpers.group_stage64,
            ScalarType::U64 => self.helpers.group_stage_u64,
            ScalarType::Bool => {
                source = self.builder.ins().uextend(types::I32, source);
                self.helpers.group_stage_bool
            }
        };
        let group = self.builder.ins().iconst(types::I64, group.index() as i64);
        let index = self.builder.ins().iconst(types::I64, index as i64);
        let output = self.builder.ins().iconst(types::I32, i64::from(output));
        self.call(helper, &[self.context, group, index, output, source]);
    }

    fn compile_output(&mut self, operation: OperationId, left: ValueId, right: Option<ValueId>) {
        let left = self.use_value(left);
        let right = right.map(|right| self.use_value(right));
        let left_finite = self.is_finite(left, ScalarType::F32);
        let finite = if let Some(right) = right {
            let right_finite = self.is_finite(right, ScalarType::F32);
            self.builder.ins().band(left_finite, right_finite)
        } else {
            left_finite
        };
        self.branch_finite(finite, 4, operation, linen::bytecode::StateId::new(0));
        let has_right = self
            .builder
            .ins()
            .iconst(types::I32, i64::from(right.is_some()));
        let right = right.unwrap_or_else(|| self.builder.ins().f32const(Ieee32::with_bits(0)));
        let status = self
            .call(
                self.helpers.write_output,
                &[
                    self.context,
                    self.frame,
                    left,
                    has_right,
                    right,
                    self.sample_index,
                ],
            )
            .expect("output helper returns status");
        self.branch_status(status, 4, operation, linen::bytecode::StateId::new(0));
    }

    fn compile_block(&mut self, block: BlockId) {
        for operation in &self.ir.blocks[block.index()].operations {
            self.compile_operation(operation.id, &operation.kind);
        }
    }

    fn finish(mut self) {
        let zero = self.builder.ins().iconst(types::I32, 0);
        self.builder.ins().return_(&[zero]);

        self.builder.switch_to_block(self.error_block);
        let parameters = self.builder.block_params(self.error_block).to_vec();
        self.call(
            self.helpers.record_failure,
            &[self.context, parameters[0], parameters[1], parameters[2]],
        );
        self.builder.ins().return_(&[parameters[0]]);
        self.builder.seal_all_blocks();
        self.builder.finalize(self.module.target_config());
    }
}

pub(crate) fn compile_function(
    module: &mut JITModule,
    ir: &FrameKernelIr,
    context: &mut cranelift_codegen::Context,
    function: FuncId,
) -> CompileResult<usize> {
    let helpers = Helpers::declare(module)?;
    let mut signature = module.make_signature();
    let pointer = module.target_config().pointer_type();
    signature.params.push(AbiParam::new(pointer));
    signature.params.push(AbiParam::new(types::I64));
    signature.params.push(AbiParam::new(types::I64));
    signature.params.push(AbiParam::new(types::I64));
    signature.returns.push(AbiParam::new(types::I32));
    context.func =
        Function::with_name_signature(UserFuncName::user(0, function.as_u32()), signature);
    let mut function_context = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut context.func, &mut function_context);
        let counts = ir.value_counts;
        for index in 0..counts.f32_values {
            let variable = builder.declare_var(types::F32);
            debug_assert_eq!(variable, Variable::new(index));
        }
        for index in 0..counts.f64_values {
            let variable = builder.declare_var(types::F64);
            debug_assert_eq!(variable, Variable::new(counts.f32_values + index));
        }
        for index in 0..counts.u64_values {
            let variable = builder.declare_var(types::I64);
            debug_assert_eq!(
                variable,
                Variable::new(counts.f32_values + counts.f64_values + index)
            );
        }
        for index in 0..counts.bool_values {
            let variable = builder.declare_var(types::I8);
            debug_assert_eq!(
                variable,
                Variable::new(counts.f32_values + counts.f64_values + counts.u64_values + index)
            );
        }
        let entry = builder.create_block();
        builder.switch_to_block(entry);
        builder.append_block_params_for_function_params(entry);
        let parameters = builder.block_params(entry).to_vec();
        let error_block = builder.create_block();
        builder.append_block_param(error_block, types::I32);
        builder.append_block_param(error_block, types::I64);
        builder.append_block_param(error_block, types::I64);
        let f32_slot = builder.func.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            4,
            2,
        ));
        let f64_slot = builder.func.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            8,
            3,
        ));
        let u64_slot = builder.func.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            8,
            3,
        ));
        let bool_slot = builder.func.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            1,
            0,
        ));
        let mut compiler = Compiler {
            module,
            builder,
            ir,
            helpers,
            error_block,
            context: parameters[0],
            frame: parameters[1],
            sample_index: parameters[2],
            sample_rate: parameters[3],
            f32_slot,
            f64_slot,
            u64_slot,
            bool_slot,
        };
        compiler.compile_block(ir.entry);
        compiler.finish();
    }
    module.define_function(function, context)?;
    let size = context
        .compiled_code()
        .expect("defined function has compiled code")
        .code_buffer()
        .len();
    Ok(size)
}
