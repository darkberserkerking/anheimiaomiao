//! 调试日志编排：本地记录与文本导出。

pub use anhei_miaomiao_workflow::debug::{DebugEntry, DebugLog, DryRunReport};

use serde_json::Value;

/// 把调试日志转换为命令负载。
pub fn debug_payload(log: &DebugLog) -> Value {
    serde_json::json!({
        "lines": log.to_text(),
        "count": log.entries().len(),
    })
}
