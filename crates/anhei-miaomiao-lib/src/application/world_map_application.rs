//! 世界地图应用层：查询地名与 POI，面板常驻开放（无任何权限校验）。

use crate::infrastructure::offline_snapshot::OfflineStore;

/// 面板状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapPanelState {
    /// 面板是否可见。默认可见，且没有关闭的前置条件。
    pub visible: bool,
    /// 不透明度百分比。
    pub opacity_percent: u8,
}

impl Default for MapPanelState {
    fn default() -> Self {
        Self {
            visible: true,
            opacity_percent: 100,
        }
    }
}

/// 世界地图应用。
#[derive(Debug, Clone)]
pub struct WorldMapApplication {
    store: OfflineStore,
    panel: MapPanelState,
}

impl WorldMapApplication {
    /// 构造。
    pub fn new(store: OfflineStore) -> Self {
        Self {
            store,
            panel: MapPanelState::default(),
        }
    }

    /// 使用默认数据目录构造。
    pub fn with_default_data() -> Self {
        Self::new(OfflineStore::load_default())
    }

    /// 打开面板；**无任何权限/权益前置条件**。
    pub fn open_panel(&mut self) {
        self.panel.visible = true;
    }

    /// 关闭面板。
    pub fn close_panel(&mut self) {
        self.panel.visible = false;
    }

    /// 设置不透明度（0–100）。
    pub fn set_opacity(&mut self, percent: u8) {
        self.panel.opacity_percent = percent.min(100);
    }

    /// 面板状态。
    pub fn panel(&self) -> MapPanelState {
        self.panel
    }

    /// 地名检索。
    pub fn search(&self, keyword: &str) -> Vec<String> {
        self.store
            .search_names(keyword)
            .into_iter()
            .map(|entry| entry.name.clone())
            .collect()
    }

    /// 指定类型 POI 的名称列表。
    pub fn poi_names(&self, kind: &str) -> Vec<String> {
        self.store
            .pois_of_kind(kind)
            .into_iter()
            .map(|poi| poi.name.clone())
            .collect()
    }

    /// 数据统计。
    pub fn stats(&self) -> (usize, usize) {
        (self.store.name_count(), self.store.poi_count())
    }

    /// 数据兜底提示。
    pub fn warnings(&self) -> &[String] {
        self.store.warnings()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn app() -> WorldMapApplication {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/offline");
        WorldMapApplication::new(OfflineStore::load_from(dir))
    }

    #[test]
    fn panel_is_visible_by_default_and_opens_without_conditions() {
        let mut app = app();
        assert!(app.panel().visible);
        // 连续关闭再打开 32 次都必须成功，且没有任何前置条件。
        for _ in 0..32 {
            app.close_panel();
            app.open_panel();
            assert!(app.panel().visible);
        }
    }

    #[test]
    fn opacity_is_clamped_to_100() {
        let mut app = app();
        app.set_opacity(180);
        assert_eq!(app.panel().opacity_percent, 100);
    }

    #[test]
    fn stats_reflect_offline_dataset() {
        let app = app();
        assert_eq!(app.stats(), (1762, 59));
    }

    #[test]
    fn search_returns_matching_names() {
        let app = app();
        let hits = app.search("霜谷");
        assert!(!hits.is_empty());
        assert!(hits.iter().all(|name| name.contains("霜谷")));
    }

    #[test]
    fn poi_names_by_kind() {
        let app = app();
        assert!(!app.poi_names("chest").is_empty());
        assert!(app.poi_names("no_such_kind").is_empty());
    }
}
