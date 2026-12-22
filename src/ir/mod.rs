mod graph;
mod lower;
mod optimize;
mod verify;

pub(crate) use graph::const_float_value;
pub use graph::{
    CallOrigin, CompareOp, ControlId, ControlRegion, Graph, LazyRegion, Node, NodeDescriptor,
    NodeId, NodeOp, NodeOrigin, OptimizationClass, RuntimeMatchArm, SequenceDescriptor,
    StateGroupId, StoreDescriptor, ValueType, WordOp,
};
pub use lower::{lower, lower_modules};
pub(crate) use lower::{lower_checked, lower_modules_checked};
pub use optimize::{
    IrOptimizationConfig, Rate, common_subexpression_elimination, constant_fold, infer_rates,
    optimize,
};
pub use verify::{IrVerifyError, verify, verify_delay_budget};
