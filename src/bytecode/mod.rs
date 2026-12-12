mod codegen;
mod instruction;
mod reuse;
mod verify;

pub use codegen::{CodegenOptions, codegen, codegen_with_options};
pub use instruction::{
    AudioRegister, BinaryOp, Bytecode, Instruction, Operand, OutputLayout, ScalarRegister, StateId,
};
pub use verify::{BytecodeVerifyError, verify, verify_origins};
