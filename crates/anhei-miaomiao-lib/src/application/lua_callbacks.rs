//! Lua 能力回调：把沙箱调用桥接到本地事件总线，通知固定走系统通道。

use anhei_miaomiao_lua::{
    AtomicInterrupt, CapabilityCall, CapabilityError, CapabilityInvoker, LuaEnv, Sandbox,
    SandboxConfig, SandboxError, SandboxReport,
};
use serde::Serialize;
use serde_json::json;
use std::sync::{Arc, Mutex};

use crate::interface::commands::CommandResult;
use crate::interface::events::{Emitter, EVENT_NOTIFICATION};

/// 系统能力桥：只在本地记录/广播，不访问任何远端通道。
pub struct SystemCapabilityBridge {
    emitter: Arc<dyn Emitter>,
    calls: Mutex<Vec<CapabilityCall>>,
}

impl std::fmt::Debug for SystemCapabilityBridge {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SystemCapabilityBridge")
            .field("calls", &self.call_count())
            .finish()
    }
}

impl SystemCapabilityBridge {
    /// 创建桥接器。
    pub fn new(emitter: Arc<dyn Emitter>) -> Self {
        Self {
            emitter,
            calls: Mutex::new(Vec::new()),
        }
    }

    /// 已记录调用。
    pub fn calls(&self) -> Vec<CapabilityCall> {
        self.calls
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    /// 调用次数。
    pub fn call_count(&self) -> usize {
        self.calls
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .len()
    }
}

impl CapabilityInvoker for SystemCapabilityBridge {
    fn invoke(&self, call: &CapabilityCall) -> Result<String, CapabilityError> {
        if call.api == "notify.send" {
            let content = call.args.first().cloned().unwrap_or_default();
            self.emitter.emit(
                EVENT_NOTIFICATION,
                json!({"channel": "system", "content": content}),
            );
        }
        self.calls
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(call.clone());
        Ok(format!("ok:{}", call.api))
    }
}

/// 脚本运行结果摘要。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptRunReport {
    pub env: String,
    pub runtime: String,
    pub calls: usize,
    pub steps: usize,
}

impl ScriptRunReport {
    fn from_report(report: SandboxReport) -> Self {
        Self {
            env: report.env.as_str().to_owned(),
            runtime: report.runtime,
            calls: report.calls.len(),
            steps: report.steps_executed,
        }
    }

    fn failed(env: LuaEnv) -> Self {
        Self {
            env: env.as_str().to_owned(),
            runtime: if anhei_miaomiao_lua::luau_linked() {
                "luau".to_owned()
            } else {
                "model".to_owned()
            },
            calls: 0,
            steps: 0,
        }
    }
}

/// 在指定环境执行脚本，返回统一命令结构。
pub fn run_lua_script(
    source: &str,
    env: LuaEnv,
    emitter: Arc<dyn Emitter>,
    timeout_ms: u64,
) -> CommandResult<ScriptRunReport> {
    let bridge: Arc<dyn CapabilityInvoker> = Arc::new(SystemCapabilityBridge::new(emitter));
    let sandbox = Sandbox::new(SandboxConfig {
        timeout_ms,
        ..SandboxConfig::default()
    });
    match sandbox.run(source, env, bridge, &AtomicInterrupt::new()) {
        Ok(report) => CommandResult::ok(ScriptRunReport::from_report(report)),
        Err(error) => CommandResult::failure(6, error_text(&error), ScriptRunReport::failed(env)),
    }
}

fn error_text(error: &SandboxError) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::{run_lua_script, SystemCapabilityBridge};
    use crate::interface::events::{RecordingEmitter, EVENT_NOTIFICATION};
    use anhei_miaomiao_lua::{CapabilityInvoker, LuaEnv};
    use std::sync::Arc;

    #[test]
    fn notify_is_routed_to_system_notification_event() {
        let emitter = Arc::new(RecordingEmitter::new());
        let result = run_lua_script(
            "notify.send(\"开始\")\n",
            LuaEnv::MagicBox,
            emitter.clone(),
            100,
        );
        assert_eq!(result.code, 0);
        assert_eq!(result.data.calls, 1);
        assert_eq!(emitter.count(EVENT_NOTIFICATION), 1);
        assert_eq!(emitter.events()[0].payload["channel"], "system");
        assert_eq!(emitter.events()[0].payload["content"], "开始");
    }

    #[test]
    fn workflow_status_publish_returns_failure_envelope() {
        let emitter = Arc::new(RecordingEmitter::new());
        let result = run_lua_script(
            "status.publish(\"running\")\n",
            LuaEnv::Workflow,
            emitter,
            100,
        );
        assert_eq!(result.code, 6);
        assert!(result.message.contains("仅在魔盒脚本运行环境可用"));
        assert_eq!(result.data.calls, 0);
    }

    #[test]
    fn scheduled_environment_is_denied() {
        let emitter = Arc::new(RecordingEmitter::new());
        let result = run_lua_script(
            "vision.find_text(\"x\")\n",
            LuaEnv::Scheduled,
            emitter,
            100,
        );
        assert_eq!(result.code, 6);
        assert!(result.message.contains("任务脚本不允许调用能力"));
    }

    #[test]
    fn bridge_records_calls() {
        let emitter = Arc::new(RecordingEmitter::new());
        let bridge = SystemCapabilityBridge::new(emitter);
        let call = anhei_miaomiao_lua::CapabilityCall::new(
            "vision.find_text",
            vec!["x".to_owned()],
            LuaEnv::MagicBox,
            anhei_miaomiao_lua::CapabilityRoute::Vision,
        );
        bridge.invoke(&call).expect("invoke");
        assert_eq!(bridge.call_count(), 1);
        assert_eq!(bridge.calls()[0].api, "vision.find_text");
    }
}
