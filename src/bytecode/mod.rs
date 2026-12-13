mod codegen;
mod instruction;
mod reuse;
mod verify;

pub use codegen::{CodegenOptions, codegen, codegen_with_options};
pub use instruction::{
    AudioRegister, BinaryOp, Bytecode, FeedbackGroupField, FeedbackInitial, FeedbackOperand,
    GroupOperand, Instruction, LazyBlock, MinMaxOp, Operand, OutputLayout, PredicateRegister,
    ScalarRegister, StateId, UnaryMathOp, WideRegister, WordRegister,
};
pub use verify::{BytecodeVerifyError, verify, verify_origins};
