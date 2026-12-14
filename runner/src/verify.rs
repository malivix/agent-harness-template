//! The parts of `cargo xtask verify`: the planner, the step runner, rendering, logs and the
//! merge-base run (harness.md sections 4.3 and 15.1).

pub mod base;
pub mod cancellation;
pub mod crates;
pub(crate) mod failure;
pub mod gate_record;
pub use gate_record::GateRecord;
pub mod logs;
pub mod packages;
pub mod plan;
pub mod render;
pub mod run_step;
pub mod uses;
