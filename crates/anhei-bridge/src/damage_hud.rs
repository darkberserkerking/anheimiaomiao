//! 装备伤害对比 HUD 悬浮卡：对比完成后在游戏内显示「结论 / 变化 / 条件词条」。
//!
//! 渲染复用 D3D HUD（`overlay_d3d::draw_hud`）；覆盖层不可用时静默失败，不影响对比主流程。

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

/// 生成 HUD 卡文案（纯函数，便于单测）。
pub fn format_card(
    verdict: &str,
    before_score: f64,
    after_score: f64,
    delta_percent: f64,
    ignored: &[String],
) -> (String, String) {
    let text = format!("伤害对比 · {}", if verdict.is_empty() { "—" } else { verdict });
    let sign = if delta_percent > 0.0 { "+" } else { "" };
    let mut detail = format!(
        "{} → {}（{}{:.1}%）",
        trim_score(before_score),
        trim_score(after_score),
        sign,
        delta_percent
    );
    if !ignored.is_empty() {
        detail.push_str(&format!(" · 条件词条未计入：{}", ignored.join("、")));
    }
    (text, detail)
}

fn trim_score(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    if (rounded - rounded.round()).abs() < f64::EPSILON {
        format!("{}", rounded.round() as i64)
    } else {
        format!("{rounded}")
    }
}

/// 显示/更新对比卡。
pub fn show(
    verdict: &str,
    before_score: f64,
    after_score: f64,
    delta_percent: f64,
    ignored: &[String],
) -> Result<(), String> {
    let (text, detail) = format_card(verdict, before_score, after_score, delta_percent, ignored);
    if let Ok(mut state) = card_slot().lock() {
        state.text = text.clone();
        state.detail = detail.clone();
        state.error = None;
    }
    #[cfg(windows)]
    {
        let spec = crate::overlay_d3d::HudSpec {
            text,
            detail,
            progress: None,
            x: None,
            y: Some(20),
            width: 380,
            height: 84,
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
        let _ = (verdict, before_score, after_score, delta_percent, ignored);
        Ok(())
    }
}

/// 隐藏对比卡。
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

/// 状态。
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

fn ignored_names(value: &Value) -> Vec<String> {
    value
        .get("ignoredConditional")
        .and_then(|items| items.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("name").and_then(|name| name.as_str()))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// `POST /api/damage/hud/show`
/// `{verdict, beforeScore, afterScore, deltaPercent, ignoredConditional?:[{name}]}`
pub fn show_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let verdict = value
        .get("verdict")
        .and_then(|item| item.as_str())
        .unwrap_or("");
    let before = value
        .get("beforeScore")
        .and_then(|item| item.as_f64())
        .unwrap_or(0.0);
    let after = value
        .get("afterScore")
        .and_then(|item| item.as_f64())
        .unwrap_or(0.0);
    let delta = value
        .get("deltaPercent")
        .and_then(|item| item.as_f64())
        .unwrap_or(0.0);
    match show(verdict, before, after, delta, &ignored_names(&value)) {
        Ok(()) => status(),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

/// `POST /api/damage/hud/hide`
pub fn hide_handler(_request: &crate::Request) -> Value {
    match hide() {
        Ok(()) => json!({ "ok": true }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

#[cfg(test)]
mod tests {
    use super::format_card;

    #[test]
    fn formats_upgrade_card() {
        let (text, detail) = format_card("明显提升", 10.0, 12.0, 20.0, &[]);
        assert_eq!(text, "伤害对比 · 明显提升");
        assert_eq!(detail, "10 → 12（+20.0%）");
    }

    #[test]
    fn formats_conditional_note_and_negative_delta() {
        let (_, detail) = format_card(
            "小幅下降",
            20.0,
            18.0,
            -10.0,
            &["条件增伤".to_owned(), "触发暴击".to_owned()],
        );
        assert!(detail.contains("20 → 18（-10.0%）"));
        assert!(detail.contains("条件词条未计入：条件增伤、触发暴击"));
    }

    #[test]
    fn trims_fractional_scores() {
        let (_, detail) = format_card("持平", 12.5, 12.5, 0.0, &[]);
        assert_eq!(detail, "12.5 → 12.5（0.0%）");
    }
}
