//! 事件常量白名单与可测试的事件收集器。
//!
//! 仅包含本地运行时事件；不含任何与账号、权益、交易、社区或远端服务相关的事件。

use parking_lot::Mutex;
use serde_json::Value;

/// 应用就绪。
pub const EVENT_APP_READY: &str = "app-ready";
/// 运行时状态变化。
pub const EVENT_RUNTIME_STATE_DELTA: &str = "runtime-state-delta";
/// 宏运行状态。
pub const EVENT_MACRO_RUNTIME_STATUS: &str = "macro-runtime-status";
/// 本地系统通知。
pub const EVENT_NOTIFICATION: &str = "notification";
/// 离线数据变更。
pub const EVENT_OFFLINE_DATA_CHANGED: &str = "offline-data-changed";
/// 本地回环工具审计。
pub const EVENT_MCP_TOOL_AUDIT: &str = "mcp-tool-audit";
/// 急停已触发。
pub const EVENT_EMERGENCY_STOP: &str = "emergency-stop";
/// 日志记录。
pub const EVENT_LOG: &str = "log";
/// 驱动后端降级到默认后端。
pub const EVENT_INPUT_BACKEND_FALLBACK: &str = "input-backend-fallback";
/// 覆盖层面板状态变化。
pub const EVENT_OVERLAY_STATE_CHANGED: &str = "overlay-state-changed";

/// 全部允许的事件名。
pub const ALL_EVENTS: &[&str] = &[
    EVENT_APP_READY,
    EVENT_RUNTIME_STATE_DELTA,
    EVENT_MACRO_RUNTIME_STATUS,
    EVENT_NOTIFICATION,
    EVENT_OFFLINE_DATA_CHANGED,
    EVENT_MCP_TOOL_AUDIT,
    EVENT_EMERGENCY_STOP,
    EVENT_LOG,
    EVENT_INPUT_BACKEND_FALLBACK,
    EVENT_OVERLAY_STATE_CHANGED,
];

/// 判断事件名是否在白名单内。
pub fn is_known_event(event: &str) -> bool {
    ALL_EVENTS.contains(&event)
}

/// 事件发射器抽象；实现必须可跨线程共享，供宏引擎的清理闭包使用。
pub trait Emitter: Send + Sync {
    /// 发射一个事件及其负载。
    fn emit(&self, event: &str, payload: Value);
}

/// 一次被记录的事件。
#[derive(Debug, Clone, PartialEq)]
pub struct EmittedEvent {
    pub name: String,
    pub payload: Value,
}

/// 用于测试的事件收集器。
#[derive(Debug, Default)]
pub struct RecordingEmitter {
    events: Mutex<Vec<EmittedEvent>>,
}

impl RecordingEmitter {
    /// 创建空收集器。
    pub fn new() -> Self {
        Self::default()
    }

    /// 返回已收集事件的快照。
    pub fn events(&self) -> Vec<EmittedEvent> {
        self.events.lock().clone()
    }

    /// 统计指定事件的发射次数。
    pub fn count(&self, event: &str) -> usize {
        self.events.lock().iter().filter(|item| item.name == event).count()
    }
}

impl Emitter for RecordingEmitter {
    fn emit(&self, event: &str, payload: Value) {
        self.events.lock().push(EmittedEvent {
            name: event.to_owned(),
            payload,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{is_known_event, Emitter, RecordingEmitter, EVENT_APP_READY, EVENT_LOG};
    use serde_json::json;

    #[test]
    fn all_event_names_are_unique() {
        for (index, event) in super::ALL_EVENTS.iter().enumerate() {
            assert!(is_known_event(event));
            assert!(!super::ALL_EVENTS[..index].contains(event));
        }
    }

    #[test]
    fn recorder_captures_payload() {
        let emitter = RecordingEmitter::new();
        emitter.emit(EVENT_APP_READY, json!({"view": "main"}));
        assert_eq!(emitter.count(EVENT_APP_READY), 1);
        assert_eq!(emitter.events()[0].payload["view"], "main");
    }

    #[test]
    fn recorder_separates_event_types() {
        let emitter = RecordingEmitter::new();
        emitter.emit(EVENT_LOG, json!({"level": "INFO"}));
        emitter.emit(EVENT_APP_READY, json!({}));
        assert_eq!(emitter.count(EVENT_LOG), 1);
        assert_eq!(emitter.count(EVENT_APP_READY), 1);
        assert_eq!(emitter.events().len(), 2);
    }
}
