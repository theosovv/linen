mod graph;
mod lower;
mod optimize;
mod verify;

pub(crate) use graph::const_float_value;
pub use graph::{
    CallOrigin, CompareOp, Graph, LazyRegion, Node, NodeDescriptor, NodeId, NodeOp, NodeOrigin,
    OptimizationClass, StateGroupId, StoreDescriptor, ValueType, WordOp,
};
pub use lower::{lower, lower_modules};
pub use optimize::{
    IrOptimizationConfig, Rate, common_subexpression_elimination, constant_fold, infer_rates,
    optimize,
};
pub use verify::{IrVerifyError, verify, verify_delay_budget};
