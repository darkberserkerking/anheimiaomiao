//! 宏引擎编排：把调度器状态桥接到事件总线，并给出统一命令返回结构。

use anhei_miaomiao_domain::scheme::Workbench;
use anhei_miaomiao_input::{EmergencyStop, InputBackend};
use anhei_miaomiao_macro::{CombatSnapshot, MacroError, MacroPhase, MacroStatus, Scheduler, StatusEmitter};
use serde::Serialize;
use serde_json::json;
use std::sync::Arc;

use crate::interface::commands::CommandResult;
use crate::interface::events::{Emitter, EVENT_MACRO_RUNTIME_STATUS};

/// 把宏状态广播桥接到事件总线。
pub struct StatusBridge {
    emitter: Arc<dyn Emitter>,
}

impl std::fmt::Debug for StatusBridge {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("StatusBridge").finish_non_exhaustive()
    }
}

impl StatusBridge {
    /// 创建桥接器。
    pub fn new(emitter: Arc<dyn Emitter>) -> Self {
        Self { emitter }
    }
}

impl StatusEmitter for StatusBridge {
    fn emit_status(&self, status: &MacroStatus) {
        self.emitter.emit(
            EVENT_MACRO_RUNTIME_STATUS,
            json!({
                "phase": phase_name(status.phase),
                "reason": status.reason,
                "degraded": status.degraded,
            }),
        );
    }
}

fn phase_name(phase: MacroPhase) -> &'static str {
    match phase {
        MacroPhase::Idle => "idle",
        MacroPhase::Running => "running",
        MacroPhase::Paused => "paused",
        MacroPhase::Stopped => "stopped",
    }
}

fn phase_text(phase: MacroPhase) -> String {
    phase_name(phase).to_owned()
}

/// 启动结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MacroStartReport {
    pub phase: String,
    pub scheme_id: String,
    pub degraded: bool,
}

/// 停止结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MacroStopReport {
    pub phase: String,
    pub released: bool,
}

/// 宏引擎：持有纯逻辑调度器并接入命令与事件。
pub struct MacroEngine {
    scheduler: Arc<Scheduler>,
    emitter: Arc<dyn Emitter>,
}

impl std::fmt::Debug for MacroEngine {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MacroEngine")
            .field("scheduler", &self.scheduler)
            .finish()
    }
}

impl MacroEngine {
    /// 创建引擎。
    pub fn new(backend: Arc<dyn InputBackend>, emitter: Arc<dyn Emitter>) -> Self {
        let bridge = Arc::new(StatusBridge::new(Arc::clone(&emitter)));
        Self {
            scheduler: Arc::new(Scheduler::new(backend, bridge)),
            emitter,
        }
    }

    /// 从本地工作台启动，返回统一命令结构。
    pub fn start(&self, workbench: &Workbench) -> CommandResult<MacroStartReport> {
        let scheme_id = workbench.chosen_scheme_id().to_owned();
        match self.scheduler.start_from_workbench(workbench) {
            Ok(status) => CommandResult::ok(MacroStartReport {
                phase: phase_text(status.phase),
                scheme_id,
                degraded: status.degraded,
            }),
            Err(error) => CommandResult::failure(
                3,
                error.to_string(),
                MacroStartReport {
                    phase: phase_text(self.scheduler.phase()),
                    scheme_id,
                    degraded: false,
                },
            ),
        }
    }

    /// 当前阶段。
    pub fn phase(&self) -> MacroPhase {
        self.scheduler.phase()
    }

    /// 设置调度周期毫秒数，供上层按帧率或测试推进。
    pub fn set_tick_ms(&self, tick_ms: u64) {
        self.scheduler.set_tick_ms(tick_ms);
    }

    /// 事件发射器引用，供上层验证广播。
    pub fn emitter(&self) -> &Arc<dyn Emitter> {
        &self.emitter
    }

    /// 推进一个调度周期，返回本周期下发的事件数量。
    pub fn tick(&self, snapshot: &CombatSnapshot) -> CommandResult<usize> {
        if self.scheduler.phase() != MacroPhase::Running {
            return CommandResult::failure(4, "macro is not running", 0);
        }
        match self.scheduler.tick(snapshot) {
            Ok(applied) => CommandResult::ok(applied.len()),
            Err(error) => CommandResult::failure(4, error.to_string(), 0),
        }
    }

    /// 停止宏并释放按键。
    pub fn stop(&self) -> CommandResult<MacroStopReport> {
        let status = self.scheduler.stop();
        CommandResult::ok(MacroStopReport {
            phase: phase_text(status.phase),
            released: true,
        })
    }

    /// 注册 CTRL+F12 清理：停止宏、逆序执行其他 cleanup 并释放按键。
    pub fn attach_emergency_stop(self: &Arc<Self>, stop: &Arc<EmergencyStop>) {
        self.scheduler.attach_emergency_stop(stop);
    }
}

/// 启动宏命令。
pub fn start_macro(engine: &MacroEngine, workbench: &Workbench) -> CommandResult<MacroStartReport> {
    engine.start(workbench)
}

/// 停止宏命令。
pub fn stop_macro(engine: &MacroEngine) -> CommandResult<MacroStopReport> {
    engine.stop()
}

/// 调度器错误转命令错误码。
pub fn macro_error_code(error: &MacroError) -> i32 {
    match error {
        MacroError::NoActiveScheme => 3,
        MacroError::DisabledScheme => 3,
        MacroError::NotRunning => 4,
        MacroError::Backend(_) => 5,
    }
}

#[cfg(test)]
mod tests {
    use super::{start_macro, stop_macro, MacroEngine, MacroStartReport, MacroStopReport};
    use crate::interface::events::{RecordingEmitter, EVENT_MACRO_RUNTIME_STATUS};
    use anhei_miaomiao_domain::scheme::{Scheme, Workbench};
    use anhei_miaomiao_input::MockBackend;
    use anhei_miaomiao_macro::CombatSnapshot;
    use std::sync::Arc;

    fn workbench() -> Workbench {
        Workbench {
            selected_scheme_id: "s1".to_owned(),
            schemes: vec![Scheme {
                id: "s1".to_owned(),
                enabled: true,
                ..Scheme::default()
            }],
            target_process_name: "game.exe".to_owned(),
            ..Workbench::default()
        }
    }

    #[test]
    fn engine_start_uses_unified_envelope_and_emits_status() {
        let emitter = Arc::new(RecordingEmitter::new());
        let engine = MacroEngine::new(Arc::new(MockBackend::default()), emitter.clone());
        let result = start_macro(&engine, &workbench());
        assert_eq!(result.code, 0);
        assert_eq!(result.message, "ok");
        assert_eq!(
            result.data,
            MacroStartReport {
                phase: "running".to_owned(),
                scheme_id: "s1".to_owned(),
                degraded: false,
            }
        );
        assert_eq!(emitter.count(EVENT_MACRO_RUNTIME_STATUS), 1);
        assert_eq!(emitter.events()[0].payload["phase"], "running");
    }

    #[test]
    fn engine_stop_returns_stopped_report() {
        let emitter = Arc::new(RecordingEmitter::new());
        let engine = MacroEngine::new(Arc::new(MockBackend::default()), emitter);
        engine.start(&workbench());
        let result = stop_macro(&engine);
        assert_eq!(result.code, 0);
        assert_eq!(
            result.data,
            MacroStopReport {
                phase: "stopped".to_owned(),
                released: true,
            }
        );
    }

    #[test]
    fn engine_tick_before_start_returns_failure_envelope() {
        let emitter = Arc::new(RecordingEmitter::new());
        let engine = MacroEngine::new(Arc::new(MockBackend::default()), emitter);
        let result = engine.tick(&CombatSnapshot::new(3, "game.exe", 100));
        assert_eq!(result.code, 4);
        assert_eq!(result.data, 0);
    }
}
