mod codegen;
mod instruction;
mod reuse;
mod verify;

pub use codegen::{CodegenOptions, codegen, codegen_with_options};
pub use instruction::{
    AudioRegister, BinaryOp, Bytecode, BytecodeMatchArm, BytecodeSequence, BytecodeStore,
    ControlBlock, FeedbackGroupField, FeedbackInitial, FeedbackOperand, GroupOperand, Instruction,
    LazyBlock, MinMaxOp, Operand, OutputLayout, PredicateRegister, ScalarRegister, StateId,
    StoreValueType, UnaryMathOp, WideRegister, WordRegister,
};
pub use verify::{BytecodeVerifyError, verify, verify_origins};
pub(crate) use verify::{
    bytecode_event_memory_budget, bytecode_sequence_budget_terms, bytecode_store_budget_terms,
};
