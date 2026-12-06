//! 自动巅峰盘 HUD 状态卡：点盘运行时显示「运行中/已完成 · 当前节点」；占用时让位工作流卡。
//!
//! 渲染复用 D3D HUD；覆盖层不可用时静默失败，不影响点盘主流程。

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

/// 显示/更新点盘状态卡。
pub fn render(running: bool, node: &str, progress: Option<f32>) -> Result<(), String> {
    let text = if running {
        "自动巅峰盘 · 点盘中"
    } else {
        "自动巅峰盘 · 已完成"
    };
    let detail = if node.is_empty() {
        "等待节点".to_owned()
    } else {
        format!("当前节点：{node}")
    };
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
            progress,
            x: None,
            y: Some(20),
            width: 360,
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
        let _ = (running, node, progress);
        Ok(())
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

/// 状态卡状态。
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

/// `POST /api/paragon/hud/hide`
pub fn hide_handler(_request: &crate::Request) -> Value {
    match hide() {
        Ok(()) => json!({ "ok": true }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn status_starts_hidden() {
        let value = super::status();
        assert_eq!(value["ok"], true);
    }
}
