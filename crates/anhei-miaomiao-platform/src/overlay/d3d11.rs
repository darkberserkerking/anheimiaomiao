//! D3D11 覆盖层：真实绘制仅在 Windows + `win-driver` 下接入；默认返回降级态。

use serde::{Deserialize, Serialize};

/// 覆盖层状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum OverlayState {
    /// 游戏未启动，覆盖层待机。
    #[default]
    Standby,
    /// 游戏运行且覆盖层可用。
    Active,
    /// 游戏运行但无绘制后端。
    Degraded,
}

/// 一帧覆盖层内容（只描述数据，不包含平台句柄）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OverlayFrame {
    pub title: String,
    pub lines: Vec<String>,
}

/// 覆盖层错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverlayError {
    /// 无 D3D11 后端。
    Unavailable(String),
    /// 帧内容非法。
    InvalidFrame(String),
}

impl std::fmt::Display for OverlayError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable(reason) => write!(formatter, "覆盖层不可用：{reason}"),
            Self::InvalidFrame(reason) => write!(formatter, "覆盖层帧非法：{reason}"),
        }
    }
}

impl std::error::Error for OverlayError {}

/// 默认桩原因。
pub const OVERLAY_STUB_REASON: &str = "d3d11-unavailable";

/// D3D11 渲染器句柄。
#[derive(Debug, Clone)]
pub struct OverlayRenderer {
    available: bool,
    reason: String,
}

impl Default for OverlayRenderer {
    fn default() -> Self {
        Self::probe()
    }
}

impl OverlayRenderer {
    /// 探测绘制能力；本环境无 D3D11，固定返回不可用桩。
    pub fn probe() -> Self {
        Self {
            available: false,
            reason: OVERLAY_STUB_REASON.to_owned(),
        }
    }

    /// 是否有可用绘制后端。
    pub fn is_available(&self) -> bool {
        self.available
    }

    /// 降级原因。
    pub fn reason(&self) -> &str {
        &self.reason
    }

    /// 根据游戏运行状态给出覆盖层状态。
    pub fn state_for(&self, game_running: bool) -> OverlayState {
        if !game_running {
            OverlayState::Standby
        } else if self.available {
            OverlayState::Active
        } else {
            OverlayState::Degraded
        }
    }

    /// 绘制一帧；无后端时返回错误而不是 panic。
    pub fn render(&self, frame: &OverlayFrame) -> Result<(), OverlayError> {
        if frame.lines.len() > 256 {
            return Err(OverlayError::InvalidFrame("行数超过 256".to_owned()));
        }
        if !self.available {
            return Err(OverlayError::Unavailable(self.reason.clone()));
        }
        Ok(())
    }
}

/// 真实 D3D11 入口：仅 Windows + win-driver 下编译，本仓库不提供实现。
#[cfg(all(windows, feature = "win-driver"))]
pub fn native_present(_frame: &OverlayFrame) -> Result<(), OverlayError> {
    Err(OverlayError::Unavailable(
        "native-overlay-not-built".to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::{OverlayError, OverlayFrame, OverlayRenderer, OverlayState};

    #[test]
    fn stub_is_unavailable_without_d3d11() {
        let renderer = OverlayRenderer::probe();
        assert!(!renderer.is_available());
        assert_eq!(renderer.reason(), super::OVERLAY_STUB_REASON);
    }

    #[test]
    fn stub_render_returns_degraded_without_panic() {
        let renderer = OverlayRenderer::probe();
        let frame = OverlayFrame {
            title: "暗黑喵喵".to_owned(),
            lines: vec!["line".to_owned()],
        };
        assert!(matches!(
            renderer.render(&frame),
            Err(OverlayError::Unavailable(_))
        ));
    }

    #[test]
    fn state_is_standby_when_game_not_running() {
        let renderer = OverlayRenderer::probe();
        assert_eq!(renderer.state_for(false), OverlayState::Standby);
        assert_eq!(renderer.state_for(true), OverlayState::Degraded);
    }

    #[test]
    fn oversized_frame_is_rejected() {
        let renderer = OverlayRenderer::probe();
        let frame = OverlayFrame {
            title: String::new(),
            lines: vec![String::new(); 257],
        };
        assert!(matches!(
            renderer.render(&frame),
            Err(OverlayError::InvalidFrame(_))
        ));
    }
}
