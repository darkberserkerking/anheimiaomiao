//! 宏命令：输入后端切换与进程绑定校验，无任何附加条件分支。

use anhei_miaomiao_input::ProcessTarget;
use anhei_miaomiao_platform::input::{select_driver, DriverKind, FallbackReason};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::CommandResult;
use crate::interface::events::{Emitter, EVENT_INPUT_BACKEND_FALLBACK};

/// 后端切换请求。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendSwitchRequest {
    pub kind: DriverKind,
    pub signed: bool,
    pub elevated: bool,
    pub expected_process: String,
    pub observed_process: String,
}

/// 后端切换结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendSwitchReport {
    pub selected: String,
    pub fallback: bool,
    pub reason: Option<String>,
}

impl BackendSwitchReport {
    fn rejected() -> Self {
        Self {
            selected: "none".to_owned(),
            fallback: false,
            reason: Some("process-mismatch".to_owned()),
        }
    }

    fn from_reason(reason: Option<FallbackReason>) -> Option<String> {
        reason.map(|value| match value {
            FallbackReason::Unsigned => "unsigned".to_owned(),
            FallbackReason::NotElevated => "not-elevated".to_owned(),
            FallbackReason::Unavailable => "unavailable".to_owned(),
        })
    }
}

/// 切换输入后端。未满足驱动条件时降级到 Standard 并发事件。
pub fn switch_input_backend(
    request: &BackendSwitchRequest,
    emitter: &impl Emitter,
) -> CommandResult<BackendSwitchReport> {
    let binding = ProcessTarget::new(&request.expected_process, &request.observed_process);
    if let Err(error) = binding.validate() {
        return CommandResult::failure(2, error.to_string(), BackendSwitchReport::rejected());
    }
    let selection = select_driver(request.kind, request.signed, request.elevated);
    if selection.fallback {
        emitter.emit(
            EVENT_INPUT_BACKEND_FALLBACK,
            json!({
                "requested": request.kind,
                "selected": selection.name,
                "reason": BackendSwitchReport::from_reason(selection.reason),
            }),
        );
    }
    CommandResult::ok(BackendSwitchReport {
        selected: selection.name.to_owned(),
        fallback: selection.fallback,
        reason: BackendSwitchReport::from_reason(selection.reason),
    })
}

#[cfg(test)]
mod tests {
    use super::{switch_input_backend, BackendSwitchRequest};
    use crate::interface::events::{
        RecordingEmitter, EVENT_INPUT_BACKEND_FALLBACK, EVENT_LOG,
    };
    use anhei_miaomiao_platform::input::DriverKind;
    use serde_json::json;

    fn request(kind: DriverKind, signed: bool, elevated: bool) -> BackendSwitchRequest {
        BackendSwitchRequest {
            kind,
            signed,
            elevated,
            expected_process: "game.exe".to_owned(),
            observed_process: "GAME.EXE".to_owned(),
        }
    }

    #[test]
    fn unsigned_driver_falls_back_and_emits_event() {
        let emitter = RecordingEmitter::new();
        let result = switch_input_backend(&request(DriverKind::Interception, false, true), &emitter);
        assert_eq!(result.code, 0);
        assert!(result.data.fallback);
        assert_eq!(result.data.selected, "standard");
        assert_eq!(result.data.reason.as_deref(), Some("unsigned"));
        assert_eq!(emitter.count(EVENT_INPUT_BACKEND_FALLBACK), 1);
        assert_eq!(
            emitter.events()[0].payload["reason"],
            json!("unsigned")
        );
        assert_eq!(emitter.count(EVENT_LOG), 0);
    }

    #[test]
    fn standard_backend_does_not_emit_fallback() {
        let emitter = RecordingEmitter::new();
        let result = switch_input_backend(&request(DriverKind::Standard, false, false), &emitter);
        assert!(!result.data.fallback);
        assert_eq!(result.data.selected, "standard");
        assert_eq!(emitter.events().len(), 0);
    }

    #[test]
    fn process_mismatch_is_rejected_before_driver_selection() {
        let emitter = RecordingEmitter::new();
        let mut request = request(DriverKind::Kmhid, false, false);
        request.observed_process = "other.exe".to_owned();
        let result = switch_input_backend(&request, &emitter);
        assert_ne!(result.code, 0);
        assert_eq!(result.data.selected, "none");
        assert!(emitter.events().is_empty());
    }

    #[test]
    fn non_elevated_driver_falls_back() {
        let emitter = RecordingEmitter::new();
        let result = switch_input_backend(&request(DriverKind::Ghub, true, false), &emitter);
        assert!(result.data.fallback);
        assert_eq!(result.data.reason.as_deref(), Some("not-elevated"));
    }
}
