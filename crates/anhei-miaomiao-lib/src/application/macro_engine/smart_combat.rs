//! 智能战斗编排：快照转换与视觉采样辅助。

pub use anhei_miaomiao_macro::smart_combat::{
    sample_monster_count, CastDecision, CombatSnapshot, SmartCombatDecider,
};

use serde_json::Value;

/// 从 JSON 负载构造战斗快照，缺失字段按默认值处理。
pub fn snapshot_from_json(value: &Value) -> CombatSnapshot {
    CombatSnapshot {
        monster_count: value["monsterCount"].as_u64().unwrap_or(0) as u32,
        foreground_process: value["foregroundProcess"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        pointer_distance_px: value["pointerDistancePx"].as_u64().unwrap_or(0) as u32,
    }
}
