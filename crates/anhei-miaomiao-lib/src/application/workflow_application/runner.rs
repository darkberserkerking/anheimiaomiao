//! 工作流应用编排：事件桥接、运行/演练命令与急停中断。

use anhei_miaomiao_ai::AiEngine;
use anhei_miaomiao_domain::workflow::WorkflowIR;
use anhei_miaomiao_input::{EmergencyStop, InputBackend};
use anhei_miaomiao_vision::VisionBackend;
use anhei_miaomiao_workflow::{
    InterruptFlag, RunMode, RunReport, Runner, RuntimeStateDelta, WorkflowSink,
};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::interface::commands::CommandResult;
use crate::interface::events::{Emitter, EVENT_NOTIFICATION, EVENT_RUNTIME_STATE_DELTA};

/// 把工作流运行状态桥接到本地事件总线。
pub struct SystemWorkflowSink {
    emitter: Arc<dyn Emitter>,
}

impl SystemWorkflowSink {
    pub fn new(emitter: Arc<dyn Emitter>) -> Self {
        Self { emitter }
    }
}

impl WorkflowSink for SystemWorkflowSink {
    fn emit_delta(&self, delta: &RuntimeStateDelta) {
        self.emitter.emit(
            EVENT_RUNTIME_STATE_DELTA,
            json!({
                "nodeId": delta.node_id,
                "kind": delta.kind,
                "phase": delta.phase,
                "detail": delta.detail,
            }),
        );
    }

    fn emit_notification(&self, content: &str) {
        self.emitter.emit(
            EVENT_NOTIFICATION,
            json!({"channel": "system", "content": content}),
        );
    }
}

/// 可共享的中断标志。
#[derive(Debug, Clone, Default)]
pub struct SharedInterrupt {
    flag: Arc<AtomicBool>,
}

impl SharedInterrupt {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn interrupt(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }

    pub fn clear(&self) {
        self.flag.store(false, Ordering::SeqCst);
    }
}

impl InterruptFlag for SharedInterrupt {
    fn is_interrupted(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

/// 工作流服务。
pub struct WorkflowService {
    runner: Runner,
    interrupt: SharedInterrupt,
    input: Arc<dyn InputBackend>,
    emitter: Arc<dyn Emitter>,
}

impl WorkflowService {
    /// 创建服务。
    pub fn new(
        vision: Arc<dyn VisionBackend>,
        ai: Arc<dyn AiEngine>,
        input: Arc<dyn InputBackend>,
        emitter: Arc<dyn Emitter>,
    ) -> Self {
        let sink = Arc::new(SystemWorkflowSink::new(Arc::clone(&emitter)));
        Self {
            runner: Runner::new(vision, ai, Arc::clone(&input), sink),
            interrupt: SharedInterrupt::new(),
            input,
            emitter,
        }
    }

    /// 运行工作流。
    pub fn run(&self, workflow: &WorkflowIR, mode: RunMode) -> CommandResult<RunReport> {
        let report = self
            .runner
            .run_with_interrupt(workflow, mode, &self.interrupt);
        command_result(report)
    }

    /// 演练模式。
    pub fn dry_run(&self, workflow: &WorkflowIR) -> CommandResult<RunReport> {
        self.run(workflow, RunMode::DryRun)
    }

    /// 中断当前运行。
    pub fn interrupt(&self) {
        self.interrupt.interrupt();
    }

    /// 注册急停清理：设置中断标志并立即释放输入，避免悬挂按键。
    pub fn attach_emergency_stop(&self, stop: &Arc<EmergencyStop>, name: &'static str) {
        let interrupt = self.interrupt.clone();
        let input = Arc::clone(&self.input);
        stop.register(name, move || {
            interrupt.interrupt();
            let _ = input.release_all();
        });
    }

    /// 事件发射器引用。
    pub fn emitter(&self) -> &Arc<dyn Emitter> {
        &self.emitter
    }
}

fn command_result(report: RunReport) -> CommandResult<RunReport> {
    if report.status == anhei_miaomiao_workflow::RunStatus::Failed {
        CommandResult::failure(7, report.errors.join("；"), report)
    } else {
        CommandResult::ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::WorkflowService;
    use crate::interface::events::{RecordingEmitter, EVENT_NOTIFICATION, EVENT_RUNTIME_STATE_DELTA};
    use anhei_miaomiao_ai::MockAi;
    use anhei_miaomiao_domain::workflow::{NodeKind, WorkflowEdge, WorkflowIR, WorkflowNode};
    use anhei_miaomiao_input::MockBackend;
    use anhei_miaomiao_vision::{Found, StubResponses, StubVision};
    use anhei_miaomiao_workflow::RunMode;
    use serde_json::json;
    use std::sync::Arc;

    fn node(id: &str, kind: NodeKind, config: serde_json::Value) -> WorkflowNode {
        WorkflowNode {
            id: id.to_owned(),
            kind,
            name: id.to_owned(),
            config,
            timeout_ms: 100,
        }
    }

    fn workflow() -> WorkflowIR {
        WorkflowIR {
            nodes: vec![
                node("timer", NodeKind::Timer, json!({})),
                node("vision", NodeKind::VisionFindText, json!({"text": "确认"})),
                node("notify", NodeKind::Notify, json!({"content": "完成"})),
                node("stop", NodeKind::Stop, json!({})),
            ],
            edges: vec![
                WorkflowEdge {
                    from: "timer".to_owned(),
                    to: "vision".to_owned(),
                    from_port: String::new(),
                    to_port: String::new(),
                                    back_edge: false,
                    max_retries: 0,
                },
                WorkflowEdge {
                    from: "vision".to_owned(),
                    to: "notify".to_owned(),
                    from_port: String::new(),
                    to_port: String::new(),
                                    back_edge: false,
                    max_retries: 0,
                },
                WorkflowEdge {
                    from: "notify".to_owned(),
                    to: "stop".to_owned(),
                    from_port: String::new(),
                    to_port: String::new(),
                                    back_edge: false,
                    max_retries: 0,
                },
            ],
            ..WorkflowIR::default()
        }
    }

    fn service() -> (Arc<RecordingEmitter>, WorkflowService) {
        let emitter = Arc::new(RecordingEmitter::new());
        let service = WorkflowService::new(
            Arc::new(StubVision::new(StubResponses {
                text: Some(Found::at(1.0, 2.0, 1.0)),
                ..StubResponses::default()
            })),
            Arc::new(MockAi::new()),
            Arc::new(MockBackend::default()),
            emitter.clone(),
        );
        (emitter, service)
    }

    #[test]
    fn service_emits_runtime_state_and_notification() {
        let (emitter, service) = service();
        let result = service.run(&workflow(), RunMode::Normal);
        assert_eq!(result.code, 0);
        assert_eq!(result.data.status, anhei_miaomiao_workflow::RunStatus::Completed);
        assert!(emitter.count(EVENT_RUNTIME_STATE_DELTA) >= 4);
        assert_eq!(emitter.count(EVENT_NOTIFICATION), 1);
    }

    #[test]
    fn dry_run_emits_nothing_and_calls_no_ai() {
        let (emitter, service) = service();
        let result = service.dry_run(&workflow());
        assert_eq!(result.code, 0);
        assert!(result.data.dry_run.is_some());
        assert_eq!(emitter.events().len(), 0);
    }
}
