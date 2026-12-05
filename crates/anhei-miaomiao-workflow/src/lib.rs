//! 本地工作流引擎：IR 校验、执行/演练、观察器与本地模板。
//!
//! 只依赖视觉/输入/AI 的 trait 桩；无真实驱动、GPU、模型或网络。

pub mod debug;
pub mod ir;
pub mod observer;
pub mod runner;
pub mod templates;
pub mod text;
pub mod timing;

pub use debug::{DebugEntry, DebugLog, DryRunReport};
pub use ir::{config_region, config_string, config_strings, config_u64, validate, IrError};
pub use observer::{Observer, TriggerEvent, TriggerKind, TriggerSpec};
pub use runner::{
    default_region, kind_name, InterruptFlag, NeverInterrupted, NodeOutput, RecordingSink,
    RunMode, RunReport, RunStatus, Runner, RuntimeStateDelta, WorkflowSink,
};
pub use templates::{TemplateStore, WorkflowTemplate};
pub use text::{extract_first_number, render_template};
pub use timing::{random_delay_ms, TriggerLimit};

/// crate 标识。
pub const CRATE_ID: &str = "anhei-miaomiao-workflow";
