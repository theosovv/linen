mod execute;
mod ir;
mod lower;
mod state;
mod verify;

pub use execute::{FrameKernel, map_runtime_error};
pub use ir::{
    BlockId, ConversionOp, FrameKernelIr, KernelBlock, KernelGroupField, KernelMatchArm, KernelOp,
    KernelOperation, KernelOutput, KernelResources, OperationId, ScalarType, ScalarValue,
    StateDescriptor, ValueCounts, ValueId,
};
pub use lower::KernelLowerError;
pub use state::{
    KernelCreateError, KernelMemoryRequirements, KernelRuntimeError, KernelState, StoreOperation,
    event_to_scalar, scalar_to_event,
};
pub(crate) use verify::kernel_event_memory_budget;
pub use verify::{KernelVerifyError, resources, verify, verify_origins};
