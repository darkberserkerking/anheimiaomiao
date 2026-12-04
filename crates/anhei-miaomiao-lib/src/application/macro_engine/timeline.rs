//! 时间线编排：复用宏 crate 的纯逻辑类型，并提供 HUD 可消费的状态负载。

pub use anhei_miaomiao_macro::timeline::{
    key_code, Timeline, TimelineAction, TimelineEntry,
};

use serde_json::{json, Value};

/// 生成时间线状态负载。
pub fn timeline_payload(timeline: &Timeline) -> Value {
    json!({
        "count": timeline.len(),
        "cursor": timeline.cursor(),
        "sources": timeline.sources(),
    })
}
