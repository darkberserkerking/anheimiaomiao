//! sprite-shell 覆盖层状态：复用平台覆盖层模型，保持独立进程外壳。

use anhei_miaomiao_platform::overlay::{
    OverlayEvent, OverlayFrame, OverlayModel, OverlaySnapshot, OverlayState,
};

/// shell 覆盖层。
#[derive(Debug)]
pub struct ShellOverlay {
    model: OverlayModel,
}

impl Default for ShellOverlay {
    fn default() -> Self {
        Self::new()
    }
}

impl ShellOverlay {
    pub fn new() -> Self {
        Self {
            model: OverlayModel::new(),
        }
    }

    /// 应用事件。
    pub fn apply(&mut self, event: OverlayEvent) {
        self.model.apply(event);
    }

    /// 当前状态。
    pub fn state(&self) -> OverlayState {
        self.model.overlay_state()
    }

    /// 快照。
    pub fn snapshot(&self) -> OverlaySnapshot {
        self.model.snapshot()
    }

    /// 尝试绘制；默认桩返回降级错误但不崩溃。
    pub fn render(&self, frame: &OverlayFrame) -> bool {
        self.model.render(frame).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::ShellOverlay;
    use anhei_miaomiao_platform::overlay::{OverlayEvent, OverlayFrame, OverlayState};

    #[test]
    fn shell_starts_standby_and_degrades_after_game_start() {
        let mut overlay = ShellOverlay::new();
        assert_eq!(overlay.state(), OverlayState::Standby);
        overlay.apply(OverlayEvent::GameStarted);
        assert_eq!(overlay.state(), OverlayState::Degraded);
        overlay.apply(OverlayEvent::GameStopped);
        assert_eq!(overlay.state(), OverlayState::Standby);
    }

    #[test]
    fn shell_render_is_safe_without_d3d11() {
        let overlay = ShellOverlay::new();
        let frame = OverlayFrame {
            title: "暗黑喵喵".to_owned(),
            lines: vec!["等待游戏".to_owned()],
        };
        assert!(!overlay.render(&frame));
    }
}
