//! 急停命令服务：注册清理动作、识别组合键并返回统一命令结构。

use anhei_miaomiao_input::{EmergencyStop, Hotkey, StopState};
use serde::Serialize;
use std::sync::Arc;

use super::commands::CommandResult;

/// 急停结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StopReport {
    pub state: String,
    pub cleanups: Vec<String>,
}

impl StopReport {
    /// 构造结果。
    pub fn new(state: &str, cleanups: Vec<String>) -> Self {
        Self {
            state: state.to_owned(),
            cleanups,
        }
    }
}

/// 急停服务。
#[derive(Debug, Clone, Default)]
pub struct EmergencyStopService {
    stop: Arc<EmergencyStop>,
}

impl EmergencyStopService {
    /// 包装注册中心。
    pub fn new(stop: Arc<EmergencyStop>) -> Self {
        Self { stop }
    }

    /// 注册清理动作。
    pub fn register(&self, name: impl Into<String>, cleanup: impl Fn() + Send + Sync + 'static) {
        self.stop.register(name, cleanup);
    }

    /// 判断组合键是否为急停键。
    pub fn is_hotkey(&self, hotkey: Hotkey) -> bool {
        self.stop.matches(hotkey)
    }

    /// 当前状态。
    pub fn state(&self) -> StopState {
        self.stop.state()
    }

    /// 组合键入口：仅 CTRL+F12 触发急停，其他按键返回当前状态且不产生副作用。
    pub fn handle_hotkey(&self, hotkey: Hotkey) -> CommandResult<StopReport> {
        let cleanups = self.stop.handle_hotkey(hotkey);
        self.report(cleanups)
    }

    /// 触发急停，返回统一命令结构。
    pub fn trigger(&self) -> CommandResult<StopReport> {
        let cleanups = self.stop.fire();
        self.report(cleanups)
    }

    fn report(&self, cleanups: Vec<String>) -> CommandResult<StopReport> {
        let state = match self.stop.state() {
            StopState::Running => "running",
            StopState::Stopped => "stopped",
        };
        CommandResult::ok(StopReport::new(state, cleanups))
    }
}

#[cfg(test)]
mod tests {
    use super::{EmergencyStopService, StopReport};
    use anhei_miaomiao_input::{EmergencyStop, Hotkey, StopState, CTRL_F12};
    use std::sync::Arc;

    #[test]
    fn emergency_stop_service_recognizes_hotkey() {
        let service = EmergencyStopService::default();
        assert!(service.is_hotkey(CTRL_F12));
    }

    #[test]
    fn non_hotkey_keeps_service_running() {
        let service = EmergencyStopService::new(Arc::new(EmergencyStop::new()));
        let result = service.handle_hotkey(Hotkey {
            control: true,
            key_code: 30,
        });
        assert_eq!(result.code, 0);
        assert_eq!(result.data.state, "running");
        assert!(result.data.cleanups.is_empty());
        assert_eq!(service.state(), StopState::Running);
    }

    #[test]
    fn emergency_stop_service_trigger_returns_reverse_order_report() {
        let service = EmergencyStopService::new(Arc::new(EmergencyStop::new()));
        for name in ["宏", "罗盘"] {
            service.register(name, || {});
        }
        let result = service.trigger();
        assert_eq!(result.code, 0);
        assert_eq!(result.message, "ok");
        assert_eq!(
            result.data,
            StopReport::new("stopped", vec!["罗盘".to_owned(), "宏".to_owned()])
        );
    }
}
