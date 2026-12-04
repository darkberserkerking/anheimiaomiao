//! 覆盖层与多窗口：IPC、D3D11 桩、轮盘、地图面板与统一状态模型。

pub mod d3d11;
pub mod ipc;
pub mod map_window;
pub mod wheel_art;

pub use d3d11::{OverlayError, OverlayFrame, OverlayRenderer, OverlayState, OVERLAY_STUB_REASON};
pub use ipc::{
    hello, IpcCodec, IpcError, IpcKind, IpcMessage, IpcTransport, MemoryTransport,
    IPC_MAX_FRAME_BYTES, IPC_PROTOCOL_VERSION,
};
pub use map_window::{MapOpenState, MapPanel, MapRegion};
pub use wheel_art::{default_sectors, RadialWheel, WheelSector};

use serde::{Deserialize, Serialize};

/// 功能条状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureBar {
    pub visible: bool,
    pub items: Vec<String>,
    pub active: Option<String>,
}

impl Default for FeatureBar {
    fn default() -> Self {
        Self {
            visible: true,
            items: vec!["宏".to_owned(), "地图".to_owned(), "工作流".to_owned()],
            active: None,
        }
    }
}

/// 覆盖层事件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OverlayEvent {
    GameStarted,
    GameStopped,
    WheelToggled,
    WheelNext,
    MapToggled,
    FeatureBarToggled,
    FeatureSelected(String),
    KeyDispatched(String),
}

/// 统一状态快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlaySnapshot {
    pub game_running: bool,
    pub overlay: OverlayState,
    pub wheel_visible: bool,
    pub wheel_selected: Option<String>,
    pub map_visible: bool,
    pub feature_bar_visible: bool,
    pub feature_active: Option<String>,
}

/// 覆盖层状态机。
#[derive(Debug, Clone)]
pub struct OverlayModel {
    game_running: bool,
    renderer: OverlayRenderer,
    pub wheel: RadialWheel,
    pub map: MapPanel,
    pub feature_bar: FeatureBar,
}

impl Default for OverlayModel {
    fn default() -> Self {
        Self {
            game_running: false,
            renderer: OverlayRenderer::probe(),
            wheel: RadialWheel::new(),
            map: MapPanel::new(),
            feature_bar: FeatureBar::default(),
        }
    }
}

impl OverlayModel {
    pub fn new() -> Self {
        Self::default()
    }

    /// 当前覆盖层状态。
    pub fn overlay_state(&self) -> OverlayState {
        self.renderer.state_for(self.game_running)
    }

    /// 绘制一帧（stub 环境返回降级错误）。
    pub fn render(&self, frame: &OverlayFrame) -> Result<(), OverlayError> {
        self.renderer.render(frame)
    }

    /// 应用事件并更新面板状态。
    pub fn apply(&mut self, event: OverlayEvent) {
        match event {
            OverlayEvent::GameStarted => self.game_running = true,
            OverlayEvent::GameStopped => {
                self.game_running = false;
                self.wheel.close();
            }
            OverlayEvent::WheelToggled => self.wheel.toggle(),
            OverlayEvent::WheelNext => self.wheel.next(),
            OverlayEvent::MapToggled => {
                self.map.toggle();
            }
            OverlayEvent::FeatureBarToggled => {
                self.feature_bar.visible = !self.feature_bar.visible;
            }
            OverlayEvent::FeatureSelected(id) => {
                self.feature_bar.active = Some(id);
            }
            OverlayEvent::KeyDispatched(_) => {}
        }
    }

    /// 状态快照。
    pub fn snapshot(&self) -> OverlaySnapshot {
        OverlaySnapshot {
            game_running: self.game_running,
            overlay: self.overlay_state(),
            wheel_visible: self.wheel.visible,
            wheel_selected: self.wheel.current().map(|sector| sector.id.clone()),
            map_visible: self.map.visible,
            feature_bar_visible: self.feature_bar.visible,
            feature_active: self.feature_bar.active.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{OverlayEvent, OverlayModel, OverlayState};

    #[test]
    fn wheel_and_feature_bar_update_from_events() {
        let mut model = OverlayModel::new();
        model.apply(OverlayEvent::WheelToggled);
        assert!(model.snapshot().wheel_visible);
        model.apply(OverlayEvent::WheelNext);
        assert_eq!(model.snapshot().wheel_selected.as_deref(), Some("compass"));
        model.apply(OverlayEvent::FeatureSelected("map".to_owned()));
        assert_eq!(model.snapshot().feature_active.as_deref(), Some("map"));
        model.apply(OverlayEvent::FeatureBarToggled);
        assert!(!model.snapshot().feature_bar_visible);
    }

    #[test]
    fn map_toggle_always_works_and_is_independent_of_game_state() {
        let mut model = OverlayModel::new();
        assert!(model.snapshot().map_visible);
        model.apply(OverlayEvent::MapToggled);
        assert!(!model.snapshot().map_visible);
        model.apply(OverlayEvent::MapToggled);
        assert!(model.snapshot().map_visible);
        assert!(!model.snapshot().game_running);
    }

    #[test]
    fn overlay_is_standby_before_game_and_degraded_after_start() {
        let mut model = OverlayModel::new();
        assert_eq!(model.overlay_state(), OverlayState::Standby);
        model.apply(OverlayEvent::GameStarted);
        assert_eq!(model.overlay_state(), OverlayState::Degraded);
        model.apply(OverlayEvent::GameStopped);
        assert_eq!(model.overlay_state(), OverlayState::Standby);
        assert!(!model.snapshot().wheel_visible);
    }
}
