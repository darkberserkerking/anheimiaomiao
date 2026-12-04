//! 轮盘数据与状态：纯本地 UI 状态，常驻开放，无权限判断。

use serde::{Deserialize, Serialize};

/// 轮盘扇区。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WheelSector {
    pub id: String,
    pub label: String,
}

impl WheelSector {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }
}

/// 默认轮盘扇区。
pub fn default_sectors() -> Vec<WheelSector> {
    vec![
        WheelSector::new("macro", "宏"),
        WheelSector::new("compass", "罗盘"),
        WheelSector::new("map", "地图"),
        WheelSector::new("workflow", "工作流"),
        WheelSector::new("settings", "设置"),
    ]
}

/// 轮盘状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RadialWheel {
    pub visible: bool,
    pub selected: usize,
    pub sectors: Vec<WheelSector>,
}

impl Default for RadialWheel {
    fn default() -> Self {
        Self {
            visible: false,
            selected: 0,
            sectors: default_sectors(),
        }
    }
}

impl RadialWheel {
    pub fn new() -> Self {
        Self::default()
    }

    /// 打开轮盘。
    pub fn open(&mut self) {
        self.visible = true;
    }

    /// 关闭轮盘。
    pub fn close(&mut self) {
        self.visible = false;
    }

    /// 切换显隐。
    pub fn toggle(&mut self) {
        self.visible = !self.visible;
    }

    /// 选中下一个扇区（循环）。
    pub fn next(&mut self) {
        if self.sectors.is_empty() {
            self.selected = 0;
            return;
        }
        self.selected = (self.selected + 1) % self.sectors.len();
    }

    /// 当前扇区。
    pub fn current(&self) -> Option<&WheelSector> {
        self.sectors.get(self.selected)
    }

    /// 按 ID 选中扇区。
    pub fn select(&mut self, id: &str) -> bool {
        if let Some(index) = self.sectors.iter().position(|sector| sector.id == id) {
            self.selected = index;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RadialWheel;

    #[test]
    fn wheel_toggles_and_keeps_selection() {
        let mut wheel = RadialWheel::new();
        assert!(!wheel.visible);
        wheel.open();
        assert!(wheel.visible);
        wheel.close();
        assert!(!wheel.visible);
        wheel.toggle();
        assert!(wheel.visible);
        assert_eq!(wheel.current().expect("sector").id, "macro");
    }

    #[test]
    fn wheel_next_wraps_around() {
        let mut wheel = RadialWheel::new();
        for _ in 0..wheel.sectors.len() {
            wheel.next();
        }
        assert_eq!(wheel.selected, 0);
        assert!(wheel.select("map"));
        assert_eq!(wheel.current().expect("sector").label, "地图");
    }

    #[test]
    fn unknown_sector_is_not_selected() {
        let mut wheel = RadialWheel::new();
        assert!(!wheel.select("missing"));
        assert_eq!(wheel.selected, 0);
    }
}
