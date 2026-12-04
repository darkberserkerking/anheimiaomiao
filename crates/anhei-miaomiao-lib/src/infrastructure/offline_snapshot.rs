//! 离线快照的库内薄适配：解析数据目录、提供只读查询。
//!
//! 数据全部来自本地文件；不提供任何网络或 HTTP 服务入口。

use std::path::PathBuf;

use anhei_miaomiao_offline::{Countdown, EventEntry, MapName, OfflineSnapshot, Poi};

/// 环境变量：覆盖离线数据目录（便于测试与便携部署）。
pub const ENV_OFFLINE_DIR: &str = "ANHEI_OFFLINE_DIR";

/// 离线数据源句柄。
#[derive(Debug, Clone)]
pub struct OfflineStore {
    snapshot: OfflineSnapshot,
}

impl OfflineStore {
    /// 从显式目录加载。
    pub fn load_from(dir: impl AsRef<std::path::Path>) -> Self {
        Self {
            snapshot: OfflineSnapshot::load(dir),
        }
    }

    /// 按环境变量或默认目录加载。
    pub fn load_default() -> Self {
        let dir = std::env::var(ENV_OFFLINE_DIR)
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(OfflineSnapshot::DEFAULT_DIR));
        Self::load_from(dir)
    }

    /// 底层快照只读视图。
    pub fn snapshot(&self) -> &OfflineSnapshot {
        &self.snapshot
    }

    /// 地名条目数。
    pub fn name_count(&self) -> usize {
        self.snapshot.get_names().len()
    }

    /// 兴趣点条目数。
    pub fn poi_count(&self) -> usize {
        self.snapshot.get_pois().len()
    }

    /// 按关键字搜索地名（大小写不敏感）。
    pub fn search_names(&self, keyword: &str) -> Vec<&MapName> {
        let needle = keyword.to_lowercase();
        self.snapshot
            .get_names()
            .iter()
            .filter(|entry| needle.is_empty() || entry.name.to_lowercase().contains(&needle))
            .collect()
    }

    /// 按类型筛选兴趣点。
    pub fn pois_of_kind(&self, kind: &str) -> Vec<&Poi> {
        self.snapshot
            .get_pois()
            .iter()
            .filter(|poi| poi.kind == kind)
            .collect()
    }

    /// 事件列表。
    pub fn events(&self) -> &[EventEntry] {
        self.snapshot.get_events()
    }

    /// 指定事件在给定本地时间的倒计时。
    pub fn countdown_at(&self, event_id: &str, now_ms: u64) -> Option<Countdown> {
        self.snapshot.countdown_at(event_id, now_ms)
    }

    /// 兜底提示（数据损坏时非空）。
    pub fn warnings(&self) -> &[String] {
        &self.snapshot.warnings
    }

    /// 当前本地时间（毫秒），仅读系统时钟，不做网络对时。
    pub fn now_ms() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    }
}

impl Default for OfflineStore {
    fn default() -> Self {
        Self::load_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/offline")
    }

    #[test]
    fn loads_expected_counts_from_repo_data() {
        let store = OfflineStore::load_from(repo_dir());
        assert_eq!(store.name_count(), 1762);
        assert_eq!(store.poi_count(), 59);
        assert!(store.warnings().is_empty());
    }

    #[test]
    fn search_names_is_case_insensitive_and_supports_empty() {
        let store = OfflineStore::load_from(repo_dir());
        let hits = store.search_names("灰烬");
        assert!(!hits.is_empty());
        assert!(hits.iter().all(|entry| entry.name.contains("灰烬")));
        assert_eq!(store.search_names("").len(), 1762);
    }

    #[test]
    fn pois_of_kind_filters_by_kind() {
        let store = OfflineStore::load_from(repo_dir());
        let altars = store.pois_of_kind("altar");
        assert!(!altars.is_empty());
        assert!(altars.iter().all(|poi| poi.kind == "altar"));
    }

    #[test]
    fn countdown_uses_provided_local_time_only() {
        let store = OfflineStore::load_from(repo_dir());
        let event = store.events().first().expect("event").clone();
        let first = store.countdown_at(&event.id, 1_700_000_000_000).expect("countdown");
        let second = store.countdown_at(&event.id, 1_700_000_000_000).expect("countdown");
        assert_eq!(first, second);
    }

    #[test]
    fn now_ms_is_plausible_local_epoch() {
        // 只验证取到的是合理的纪元毫秒，不依赖网络。
        assert!(OfflineStore::now_ms() > 1_600_000_000_000);
    }
}
