//! 观察器编排：采样与事件负载。

pub use anhei_miaomiao_workflow::observer::{
    Observer, TriggerEvent, TriggerKind, TriggerSpec,
};

use anhei_miaomiao_vision::VisionBackend;
use serde_json::{json, Value};

/// 采样一次并返回可广播的事件负载。
pub fn sample_payload(observer: &mut Observer, vision: &dyn VisionBackend) -> Option<Value> {
    observer.sample(vision).map(|event| {
        json!({
            "kind": event.kind,
            "value": event.value,
            "detail": event.detail,
        })
    })
}
