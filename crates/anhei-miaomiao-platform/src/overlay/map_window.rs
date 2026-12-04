//! 地图面板状态：常驻开放，不包含任何权限判断分支。

use serde::{Deserialize, Serialize};

/// 地图标记。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapRegion {
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
}

/// 地图面板打开结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MapOpenState {
    Opened,
    AlreadyOpen,
}

/// 地图面板。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapPanel {
    pub visible: bool,
    pub regions: Vec<MapRegion>,
}

impl Default for MapPanel {
    fn default() -> Self {
        Self {
            visible: true,
            regions: Vec::new(),
        }
    }
}

impl MapPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// 添加地图标记。
    pub fn add_region(&mut self, region: MapRegion) {
        self.regions.push(region);
    }

    /// 打开地图；无任何前置条件，始终成功。
    pub fn open(&mut self) -> MapOpenState {
        if self.visible {
            MapOpenState::AlreadyOpen
        } else {
            self.visible = true;
            MapOpenState::Opened
        }
    }

    /// 关闭地图（仅 UI 显隐，不影响下次打开）。
    pub fn close(&mut self) {
        self.visible = false;
    }

    /// 切换显隐。
    pub fn toggle(&mut self) -> MapOpenState {
        if self.visible {
            self.visible = false;
            MapOpenState::Opened
        } else {
            self.open()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{MapOpenState, MapPanel, MapRegion};

    #[test]
    fn map_panel_opens_without_any_condition() {
        let mut panel = MapPanel::new();
        panel.close();
        for _ in 0..32 {
            let state = panel.open();
            assert!(matches!(state, MapOpenState::Opened | MapOpenState::AlreadyOpen));
            assert!(panel.visible);
            panel.close();
        }
    }

    #[test]
    fn map_panel_source_has_no_condition_branch() {
        let source = include_str!("map_window.rs");
        for token in [concat!("ga", "te"), concat!("entitle", "ment"), concat!("per", "mission")] {
            assert!(!source.contains(token), "地图面板不得包含条件分支: {token}");
        }
    }

    #[test]
    fn regions_are_local_and_preserved() {
        let mut panel = MapPanel::new();
        panel.add_region(MapRegion {
            id: "r1".to_owned(),
            name: "原创区域".to_owned(),
            x: 10,
            y: 20,
        });
        assert_eq!(panel.regions.len(), 1);
        assert_eq!(panel.regions[0].name, "原创区域");
    }
}
