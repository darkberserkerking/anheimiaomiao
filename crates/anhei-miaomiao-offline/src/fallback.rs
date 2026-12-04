//! 损坏/缺版本时的内置兜底副本。
//!
//! 兜底数据只保证“结构可用 + 界面不空白”，不追求完整度；
//! 触发兜底时必须产生一条可展示的提示，避免静默使用陈旧数据。

use crate::snapshot::{EventEntry, MapName, Poi, RegionEntry};

/// 兜底地名。
pub fn fallback_names() -> Vec<MapName> {
    vec![
        MapName {
            id: "name.fallback".to_owned(),
            region: "未知区域".to_owned(),
            name: "未知区域·兜底地名".to_owned(),
        },
        MapName {
            id: "name.fallback2".to_owned(),
            region: "未知区域".to_owned(),
            name: "未知区域·兜底地名二".to_owned(),
        },
    ]
}

/// 兜底兴趣点。
pub fn fallback_pois() -> Vec<Poi> {
    vec![Poi {
        id: "poi.fallback".to_owned(),
        name: "兜底点位".to_owned(),
        kind: "misc".to_owned(),
        x: 0.0,
        y: 0.0,
    }]
}

/// 兜底区域。
pub fn fallback_regions() -> Vec<RegionEntry> {
    vec![RegionEntry {
        id: "region.fallback".to_owned(),
        name: "未知区域".to_owned(),
        level_min: 1,
        level_max: 1,
    }]
}

/// 兜底事件表：1 小时周期、15 分钟时长。
pub fn fallback_events() -> (u64, Vec<EventEntry>) {
    (
        0,
        vec![EventEntry {
            id: "event.fallback".to_owned(),
            name: "兜底事件".to_owned(),
            period_ms: 3_600_000,
            offset_ms: 0,
            duration_ms: 900_000,
        }],
    )
}

/// 生成一条统一的兜底提示。
pub fn warning(file: &str, reason: &str) -> String {
    format!("离线数据 {file} 不可用（{reason}），已回退到内置兜底副本")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_sets_are_non_empty() {
        assert!(!fallback_names().is_empty());
        assert!(!fallback_pois().is_empty());
        assert!(!fallback_regions().is_empty());
        assert!(!fallback_events().1.is_empty());
    }

    #[test]
    fn warning_mentions_file_and_reason() {
        let text = warning("affixes.json", "schemaVersion 不匹配");
        assert!(text.contains("affixes.json"));
        assert!(text.contains("schemaVersion"));
        assert!(text.contains("兜底"));
    }
}
