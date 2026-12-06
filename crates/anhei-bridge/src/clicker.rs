//! 鼠标连点器（复刻原版 1.7「工具箱鼠标连点器」）。
//!
//! 支持左右/中键、点击间隔、单击/按住两种模式、按住触发键、仅游戏前台运行。
//! 纯逻辑负责参数校验与「本轮是否该点」的判断；真实输入由 `win` 层执行。

use serde_json::Value;

/// 连点模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickMode {
    /// 每个间隔单击一次。
    Click,
    /// 按下保持，停止时释放。
    Hold,
}

impl ClickMode {
    pub fn id(self) -> &'static str {
        match self {
            Self::Click => "click",
            Self::Hold => "hold",
        }
    }
}

/// 连点器配置。
#[derive(Debug, Clone, PartialEq)]
pub struct ClickerConfig {
    pub button: String,
    pub interval_ms: u64,
    pub mode: ClickMode,
    pub foreground_only: bool,
    pub title: String,
    pub hold_trigger: bool,
    pub trigger_vk: Option<u16>,
    pub dry_run: bool,
}

impl ClickerConfig {
    /// 从 JSON 解析：`{button?, intervalMs?, mode?, foregroundOnly?, title?, holdTrigger?, triggerVk?, dryRun?}`。
    pub fn from_value(value: &Value) -> Result<Self, String> {
        let button = value
            .get("button")
            .and_then(|item| item.as_str())
            .unwrap_or("left")
            .trim()
            .to_ascii_lowercase();
        if !matches!(button.as_str(), "left" | "right" | "middle") {
            return Err("button 只支持 left/right/middle".to_owned());
        }
        let interval_ms = value
            .get("intervalMs")
            .and_then(|item| item.as_u64())
            .unwrap_or(100)
            .clamp(1, 60_000);
        let mode = match value
            .get("mode")
            .and_then(|item| item.as_str())
            .unwrap_or("click")
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "click" => ClickMode::Click,
            "hold" => ClickMode::Hold,
            other => return Err(format!("mode 只支持 click/hold，收到 {other}")),
        };
        let foreground_only = value
            .get("foregroundOnly")
            .and_then(|item| item.as_bool())
            .unwrap_or(true);
        let title: String = value
            .get("title")
            .and_then(|item| item.as_str())
            .unwrap_or("")
            .trim()
            .chars()
            .take(256)
            .collect();
        if foreground_only && title.is_empty() {
            return Err("foregroundOnly=true 时必须提供 title".to_owned());
        }
        let hold_trigger = value
            .get("holdTrigger")
            .and_then(|item| item.as_bool())
            .unwrap_or(false);
        let trigger_vk = value
            .get("triggerVk")
            .and_then(|item| item.as_u64())
            .map(|vk| vk.clamp(1, 254) as u16);
        if hold_trigger && trigger_vk.is_none() {
            return Err("holdTrigger=true 时必须提供 triggerVk".to_owned());
        }
        let dry_run = value
            .get("dryRun")
            .and_then(|item| item.as_bool())
            .unwrap_or(false);
        Ok(Self {
            button,
            interval_ms,
            mode,
            foreground_only,
            title,
            hold_trigger,
            trigger_vk,
            dry_run,
        })
    }

    /// 本轮是否该触发（前台门控 + 按住触发键）。
    pub fn should_fire(&self, foreground: Option<&str>, trigger_pressed: bool) -> bool {
        if self.hold_trigger && !trigger_pressed {
            return false;
        }
        if self.foreground_only {
            return foreground
                .map(|current| current.trim() == self.title.as_str())
                .unwrap_or(false);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{ClickMode, ClickerConfig};
    use serde_json::json;

    #[test]
    fn parses_defaults() {
        let config = ClickerConfig::from_value(&json!({ "title": "Game" })).expect("parse");
        assert_eq!(config.button, "left");
        assert_eq!(config.interval_ms, 100);
        assert_eq!(config.mode, ClickMode::Click);
        assert!(config.foreground_only);
        assert!(!config.hold_trigger);
        assert!(!config.dry_run);
    }

    #[test]
    fn clamps_interval_and_rejects_bad_fields() {
        let config = ClickerConfig::from_value(&json!({
            "title": "Game",
            "intervalMs": 0,
            "mode": "hold",
            "button": "Right"
        }))
        .expect("parse");
        assert_eq!(config.interval_ms, 1);
        assert_eq!(config.mode, ClickMode::Hold);
        assert_eq!(config.button, "right");
        assert!(ClickerConfig::from_value(&json!({"title": "G", "button": "side"})).is_err());
        assert!(ClickerConfig::from_value(&json!({"title": "G", "mode": "burst"})).is_err());
    }

    #[test]
    fn foreground_only_requires_title() {
        assert!(ClickerConfig::from_value(&json!({"foregroundOnly": true})).is_err());
        assert!(ClickerConfig::from_value(&json!({"foregroundOnly": false})).is_ok());
    }

    #[test]
    fn hold_trigger_requires_vk() {
        assert!(ClickerConfig::from_value(&json!({"title": "G", "holdTrigger": true})).is_err());
        let config =
            ClickerConfig::from_value(&json!({"title": "G", "holdTrigger": true, "triggerVk": 65}))
                .expect("parse");
        assert_eq!(config.trigger_vk, Some(65));
    }

    #[test]
    fn gates_on_foreground_and_trigger() {
        let config =
            ClickerConfig::from_value(&json!({"title": "Game", "triggerVk": 65, "holdTrigger": true}))
                .expect("parse");
        assert!(config.should_fire(Some("Game"), true));
        assert!(!config.should_fire(Some("Browser"), true));
        assert!(!config.should_fire(None, true));
        assert!(!config.should_fire(Some("Game"), false));
        let free = ClickerConfig::from_value(&json!({"foregroundOnly": false})).expect("parse");
        assert!(free.should_fire(None, false));
    }
}
