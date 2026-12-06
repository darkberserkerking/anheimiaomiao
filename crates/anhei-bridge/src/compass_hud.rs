//! 自动罗盘 HUD 状态卡：游戏内显示「运行中/已暂停 · 动作 · 角度 · 距离」。
//!
//! 渲染复用 D3D HUD（`overlay_d3d::draw_hud`）；覆盖层不可用时静默失败，不影响罗盘主流程。

use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Default)]
struct CardState {
    text: String,
    detail: String,
    error: Option<String>,
}

fn card_slot() -> &'static Mutex<CardState> {
    static SLOT: OnceLock<Mutex<CardState>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(CardState::default()))
}

static SHOWING: AtomicBool = AtomicBool::new(false);

/// 显示/更新罗盘状态卡。
pub fn render(paused: bool, action: &str, angle: f32, distance: f32) -> Result<(), String> {
    let text = if paused {
        "自动罗盘 · 已暂停（切出）"
    } else {
        "自动罗盘 · 运行中"
    };
    let detail = format!(
        "{} · 角度 {:.0}° · 距离 {:.0}px",
        action_label(action),
        angle,
        distance
    );
    if let Ok(mut state) = card_slot().lock() {
        state.text = text.to_owned();
        state.detail = detail.clone();
        state.error = None;
    }
    #[cfg(windows)]
    {
        let spec = crate::overlay_d3d::HudSpec {
            text: text.to_owned(),
            detail,
            progress: None,
            x: None,
            y: Some(20),
            width: 340,
            height: 72,
        };
        match crate::overlay_d3d::draw_hud(&spec) {
            Ok(_) => {
                SHOWING.store(true, Ordering::SeqCst);
                Ok(())
            }
            Err(error) => {
                if let Ok(mut state) = card_slot().lock() {
                    state.error = Some(error.clone());
                }
                Err(error)
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (paused, action, angle, distance);
        Ok(())
    }
}

fn action_label(action: &str) -> &'static str {
    match action {
        "advance" => "前进",
        "turn-left" => "左转",
        "turn-right" => "右转",
        "search" => "搜索箭头",
        "escape" => "卡住脱困",
        "arrived" => "已到达",
        "paused-focus" => "等待回到游戏",
        _ => "等待",
    }
}

/// 隐藏状态卡。
pub fn hide() -> Result<(), String> {
    SHOWING.store(false, Ordering::SeqCst);
    #[cfg(windows)]
    {
        crate::overlay_d3d::hide()
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

/// `POST /api/compass/hud/hide`
pub fn hide_handler(_request: &crate::Request) -> Value {
    match hide() {
        Ok(()) => json!({ "ok": true }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

/// 状态卡状态（调试/前端轮询）。
pub fn status() -> Value {
    let state = card_slot()
        .lock()
        .map(|state| state.clone())
        .unwrap_or_default();
    json!({
        "ok": true,
        "showing": SHOWING.load(Ordering::SeqCst),
        "text": state.text,
        "detail": state.detail,
        "error": state.error,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn action_labels_are_readable() {
        assert_eq!(super::action_label("advance"), "前进");
        assert_eq!(super::action_label("turn-left"), "左转");
        assert_eq!(super::action_label("unknown"), "等待");
    }
}
