//! 后台输入的参数解析与窗口状态校验（复刻原版 1.3.3「后台输入」）。
//!
//! 后台输入 = 目标窗口未最小化且不在前台时，仍把键鼠消息投递到窗口。
//! 条件不满足必须**明确拒绝**，不允许静默回退到前台输入。

use serde_json::Value;

/// 后台输入动作。
#[derive(Debug, Clone, PartialEq)]
pub enum BackgroundAction {
    /// 键盘：虚拟键码 + 按下/抬起。
    Key { vk: u16, down: bool },
    /// 鼠标点击：客户区坐标 + 按键。
    Click { x: i32, y: i32, button: String },
    /// 鼠标移动：客户区坐标。
    Move { x: i32, y: i32 },
}

impl BackgroundAction {
    pub fn id(&self) -> &'static str {
        match self {
            BackgroundAction::Key { .. } => "key",
            BackgroundAction::Click { .. } => "click",
            BackgroundAction::Move { .. } => "move",
        }
    }
}

/// 窗口状态校验：无效 / 最小化都拒绝，隐藏窗口也拒绝（不可见窗口投递没有意义）。
pub fn validate_window_state(valid: bool, visible: bool, iconic: bool) -> Result<(), String> {
    if !valid {
        return Err("后台输入目标窗口不存在或已销毁".to_owned());
    }
    if iconic {
        return Err("目标窗口已最小化，后台输入不可用（请先还原窗口）".to_owned());
    }
    if !visible {
        return Err("目标窗口不可见，后台输入不可用".to_owned());
    }
    Ok(())
}

/// 解析后台输入请求。
pub fn parse_action(value: &Value) -> Result<BackgroundAction, String> {
    let kind = value
        .get("kind")
        .and_then(|item| item.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match kind.as_str() {
        "key" => {
            let vk = value
                .get("vk")
                .and_then(|item| item.as_u64())
                .ok_or_else(|| "key 需要 vk".to_owned())?;
            if vk == 0 || vk > 254 {
                return Err("vk 必须在 1..254".to_owned());
            }
            let down = value.get("down").and_then(|item| item.as_bool()).unwrap_or(true);
            Ok(BackgroundAction::Key {
                vk: vk as u16,
                down,
            })
        }
        "click" => {
            let x = coordinate(value, "x")?;
            let y = coordinate(value, "y")?;
            let button = value
                .get("button")
                .and_then(|item| item.as_str())
                .unwrap_or("left")
                .to_ascii_lowercase();
            if !matches!(button.as_str(), "left" | "right" | "middle") {
                return Err("button 只支持 left/right/middle".to_owned());
            }
            Ok(BackgroundAction::Click { x, y, button })
        }
        "move" => Ok(BackgroundAction::Move {
            x: coordinate(value, "x")?,
            y: coordinate(value, "y")?,
        }),
        other => Err(format!("kind 只支持 key/click/move，收到 {other}")),
    }
}

fn coordinate(value: &Value, key: &str) -> Result<i32, String> {
    let number = value
        .get(key)
        .and_then(|item| item.as_i64())
        .ok_or_else(|| format!("缺少整数 {key}"))?;
    if !(-32_768..=32_768).contains(&number) {
        return Err(format!("{key} 超出允许范围"));
    }
    Ok(number as i32)
}

#[cfg(test)]
mod tests {
    use super::{parse_action, validate_window_state, BackgroundAction};
    use serde_json::json;

    #[test]
    fn window_state_rejections_are_explicit() {
        assert!(validate_window_state(true, true, false).is_ok());
        assert!(validate_window_state(false, true, false)
            .expect_err("missing")
            .contains("不存在"));
        assert!(validate_window_state(true, false, false)
            .expect_err("hidden")
            .contains("不可见"));
        assert!(validate_window_state(true, true, true)
            .expect_err("iconic")
            .contains("最小化"));
    }

    #[test]
    fn parses_key_click_move() {
        assert_eq!(
            parse_action(&json!({"kind": "key", "vk": 65, "down": false})).expect("key"),
            BackgroundAction::Key { vk: 65, down: false }
        );
        assert_eq!(
            parse_action(&json!({"kind": "click", "x": 10, "y": -5, "button": "right"}))
                .expect("click"),
            BackgroundAction::Click {
                x: 10,
                y: -5,
                button: "right".to_owned()
            }
        );
        assert_eq!(
            parse_action(&json!({"kind": "move", "x": 1, "y": 2})).expect("move"),
            BackgroundAction::Move { x: 1, y: 2 }
        );
    }

    #[test]
    fn rejects_invalid_actions() {
        assert!(parse_action(&json!({"kind": "teleport"})).is_err());
        assert!(parse_action(&json!({"kind": "key", "vk": 0})).is_err());
        assert!(parse_action(&json!({"kind": "key", "vk": 300})).is_err());
        assert!(parse_action(&json!({"kind": "click", "x": 1})).is_err());
        assert!(parse_action(&json!({"kind": "click", "x": 1, "y": 2, "button": "side"})).is_err());
    }
}
