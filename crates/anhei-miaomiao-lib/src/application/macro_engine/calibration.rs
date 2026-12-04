//! 校准编排：复用 F9 校准状态机并提供状态负载。

pub use anhei_miaomiao_macro::calibration::{
    Calibration, CalibrationMode, CalibrationState, SKILL_CALIBRATION_BINDING,
};

use serde_json::{json, Value};

/// 生成校准状态负载。
pub fn calibration_payload(state: &CalibrationState) -> Value {
    match state {
        CalibrationState::Idle => json!({"state": "idle"}),
        CalibrationState::Sampling => json!({"state": "sampling"}),
        CalibrationState::Ready { baseline_ms } => {
            json!({"state": "ready", "baselineMs": baseline_ms})
        }
        CalibrationState::Failed(reason) => json!({"state": "failed", "reason": reason}),
    }
}
