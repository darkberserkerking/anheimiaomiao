//! 工作流编排层：运行/演练、观察器、调试与本地模板。

pub mod debug;
pub mod observer;
pub mod runner;
pub mod templates;

pub use runner::{SharedInterrupt, SystemWorkflowSink, WorkflowService};
