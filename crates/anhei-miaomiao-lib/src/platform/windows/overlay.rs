//! 覆盖层桥接：主集成层持有面板状态，平台层只提供渲染能力。

use anhei_miaomiao_platform::overlay::{
    MapOpenState, OverlayError, OverlayEvent, OverlayFrame, OverlayModel, OverlaySnapshot,
    OverlayState,
};

/// 覆盖层桥。
#[derive(Debug, Default)]
pub struct OverlayBridge {
    model: OverlayModel,
}

impl OverlayBridge {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn apply(&mut self, event: OverlayEvent) {
        self.model.apply(event);
    }

    pub fn snapshot(&self) -> OverlaySnapshot {
        self.model.snapshot()
    }

    pub fn state(&self) -> OverlayState {
        self.model.overlay_state()
    }

    pub fn render(&self, frame: &OverlayFrame) -> Result<(), OverlayError> {
        self.model.render(frame)
    }

    /// 打开地图面板；无任何前置条件。
    pub fn open_map(&mut self) -> MapOpenState {
        self.model.map.open()
    }

    /// 仅 UI 关闭地图，用于验证下次打开无门槛。
    pub fn close_map(&mut self) {
        self.model.map.close();
    }
}

#[cfg(test)]
mod tests {
    use super::OverlayBridge;
    use anhei_miaomiao_platform::overlay::{MapOpenState, OverlayEvent, OverlayState};

    #[test]
    fn bridge_keeps_map_always_open() {
        let mut bridge = OverlayBridge::new();
        bridge.close_map();
        assert!(matches!(
            bridge.open_map(),
            MapOpenState::Opened | MapOpenState::AlreadyOpen
        ));
        assert!(bridge.snapshot().map_visible);
    }

    #[test]
    fn bridge_updates_wheel_from_events() {
        let mut bridge = OverlayBridge::new();
        bridge.apply(OverlayEvent::WheelToggled);
        assert!(bridge.snapshot().wheel_visible);
        assert_eq!(bridge.state(), OverlayState::Standby);
    }
}
