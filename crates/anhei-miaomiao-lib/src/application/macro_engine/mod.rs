//! 宏编排层：连接本地命令、事件总线与 `anhei-miaomiao-macro` 的纯逻辑调度器。

pub mod calibration;
pub mod scheduler;
pub mod smart_combat;
pub mod timeline;

pub use scheduler::{start_macro, stop_macro, MacroEngine, MacroStartReport, MacroStopReport};
