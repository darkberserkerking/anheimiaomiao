//! 连招时间线：由 Scheme 全字段生成带相对时刻的动作序列，并支持幂等推进。

use anhei_miaomiao_domain::scheme::Scheme;
use serde::{Deserialize, Serialize};

/// 时间线动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TimelineAction {
    /// 单击按键。
    KeyTap(u16),
    /// 按下按键。
    KeyDown(u16),
    /// 释放按键。
    KeyUp(u16),
    /// 鼠标点击。
    MouseClick(u16),
    /// 鼠标滚轮（正=上滚，负=下滚）。
    MouseWheel(i32),
    /// 空拍：只推进时间，不产生输入。
    Wait,
}

/// 一条带来源标识的时间线事件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineEntry {
    pub at_ms: u64,
    pub action: TimelineAction,
    /// `rotation:<id>` 或 `timed:<id>`，用于断言无重复/遗漏。
    pub source: String,
}

/// 把配置中的按键名转换为稳定的键码；未知名称返回 0。
pub fn key_code(label: &str) -> u16 {
    let label = label.trim();
    if label.is_empty() {
        return 0;
    }
    let upper = label.to_ascii_uppercase();
    if upper.len() == 1 {
        let byte = upper.as_bytes()[0];
        if byte.is_ascii_uppercase() || byte.is_ascii_digit() {
            return u16::from(byte);
        }
    }
    match upper.as_str() {
        "SPACE" | "SPACEBAR" => 32,
        "SHIFT" | "LEFTSHIFT" => 16,
        "CTRL" | "CONTROL" | "LEFTCTRL" => 17,
        "ALT" | "LEFTALT" => 18,
        "ESC" | "ESCAPE" => 27,
        "ENTER" => 13,
        "TAB" => 9,
        "F1" => 112,
        "F2" => 113,
        "F3" => 114,
        "F4" => 115,
        "F5" => 116,
        "F6" => 117,
        "F7" => 118,
        "F8" => 119,
        "F9" => 120,
        "F10" => 121,
        "F11" => 122,
        "F12" => 123,
        "LEFTMOUSE" | "MOUSELEFT" | "MB1" => 1,
        "RIGHTMOUSE" | "MOUSERIGHT" | "MB2" => 2,
        _ => 0,
    }
}

fn action_from(label: &str, key: &str) -> TimelineAction {
    let code = key_code(key);
    match label.trim().to_ascii_lowercase().as_str() {
        "down" => TimelineAction::KeyDown(code),
        "up" => TimelineAction::KeyUp(code),
        "mouseclick" | "mouse_click" | "click" => TimelineAction::MouseClick(code),
        "wait" | "delay" | "" => TimelineAction::Wait,
        "wheel" | "wheelup" | "wheel_up" => {
            let delta = if label.contains("down") { -120 } else { 120 };
            TimelineAction::MouseWheel(delta)
        }
        "wheeldown" | "wheel_down" => TimelineAction::MouseWheel(-120),
        _ => TimelineAction::KeyTap(code),
    }
}

/// 由 Scheme 生成的时间线，游标保证同一事件不会被推进两次。
#[derive(Debug, Clone, Default)]
pub struct Timeline {
    entries: Vec<TimelineEntry>,
    cursor: usize,
}

impl Timeline {
    /// 从方案生成时间线：连招步按 `delay_ms` 累加，定时动作按绝对 `at_ms` 挂载。
    pub fn from_scheme(scheme: &Scheme) -> Self {
        let mut entries = Vec::new();
        let mut cursor_ms = 0_u64;
        for step in scheme.rotation_steps.iter().filter(|step| step.enabled) {
            cursor_ms = cursor_ms.saturating_add(step.delay_ms);
            entries.push(TimelineEntry {
                at_ms: cursor_ms,
                action: action_from(&step.action, &step.key),
                source: format!("rotation:{}", step.id),
            });
        }
        for action in scheme.timed_actions.iter().filter(|action| action.enabled) {
            entries.push(TimelineEntry {
                at_ms: action.at_ms,
                action: action_from(&action.action, &action.key),
                source: format!("timed:{}", action.id),
            });
        }
        // 稳定排序：同一时刻按生成顺序保留，连招内部顺序不丢失。
        entries.sort_by_key(|entry| entry.at_ms);
        Self { entries, cursor: 0 }
    }

    /// 全部事件。
    pub fn entries(&self) -> &[TimelineEntry] {
        &self.entries
    }

    /// 事件数量。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 来源标识序列。
    pub fn sources(&self) -> Vec<String> {
        self.entries.iter().map(|entry| entry.source.clone()).collect()
    }

    /// 当前游标。
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// 推进到 `elapsed_ms`，返回本轮新到期的事件；重复调用不会重复返回。
    pub fn advance(&mut self, elapsed_ms: u64) -> Vec<TimelineEntry> {
        let mut due = Vec::new();
        while self.cursor < self.entries.len() && self.entries[self.cursor].at_ms <= elapsed_ms {
            due.push(self.entries[self.cursor].clone());
            self.cursor += 1;
        }
        due
    }

    /// 复位游标到时间线起点。
    pub fn reset_cursor(&mut self) {
        self.cursor = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::{action_from, key_code, Timeline, TimelineAction};
    use anhei_miaomiao_domain::scheme::{RotationStep, Scheme, TimedAction};

    fn scheme_with_steps() -> Scheme {
        Scheme {
            rotation_steps: vec![
                RotationStep {
                    id: "r1".to_owned(),
                    action: "down".to_owned(),
                    key: "Shift".to_owned(),
                    delay_ms: 1,
                    enabled: true,
                },
                RotationStep {
                    id: "r2".to_owned(),
                    action: "tap".to_owned(),
                    key: "Q".to_owned(),
                    delay_ms: 3,
                    enabled: true,
                },
                RotationStep {
                    id: "skipped".to_owned(),
                    action: "tap".to_owned(),
                    key: "E".to_owned(),
                    delay_ms: 1,
                    enabled: false,
                },
                RotationStep {
                    id: "r3".to_owned(),
                    action: "up".to_owned(),
                    key: "Shift".to_owned(),
                    delay_ms: 1,
                    enabled: true,
                },
            ],
            timed_actions: vec![TimedAction {
                id: "t1".to_owned(),
                at_ms: 2,
                action: "mouseClick".to_owned(),
                key: "LeftMouse".to_owned(),
                enabled: true,
            }],
            ..Scheme::default()
        }
    }

    #[test]
    fn key_code_mapping_is_stable() {
        assert_eq!(key_code("Q"), 81);
        assert_eq!(key_code(" 1 "), 49);
        assert_eq!(key_code("Space"), 32);
        assert_eq!(key_code("F12"), 123);
        assert_eq!(key_code("未知"), 0);
        assert_eq!(action_from("tap", "Q"), TimelineAction::KeyTap(81));
        assert_eq!(action_from("wheelUp", ""), TimelineAction::MouseWheel(120));
        assert_eq!(action_from("wheelDown", ""), TimelineAction::MouseWheel(-120));
        assert_eq!(action_from("wait", ""), TimelineAction::Wait);
    }

    #[test]
    fn timeline_generates_sorted_entries_without_omission() {
        let timeline = Timeline::from_scheme(&scheme_with_steps());
        assert_eq!(timeline.len(), 4);
        assert_eq!(
            timeline.entries().iter().map(|entry| entry.at_ms).collect::<Vec<_>>(),
            vec![1, 2, 4, 5]
        );
        assert_eq!(
            timeline.sources(),
            vec!["rotation:r1", "timed:t1", "rotation:r2", "rotation:r3"]
        );
        assert!(!timeline.sources().contains(&"rotation:skipped".to_owned()));
    }

    #[test]
    fn timeline_actions_keep_step_semantics() {
        let timeline = Timeline::from_scheme(&scheme_with_steps());
        assert_eq!(timeline.entries()[0].action, TimelineAction::KeyDown(16));
        assert_eq!(timeline.entries()[1].action, TimelineAction::MouseClick(1));
        assert_eq!(timeline.entries()[2].action, TimelineAction::KeyTap(81));
        assert_eq!(timeline.entries()[3].action, TimelineAction::KeyUp(16));
    }

    #[test]
    fn advance_is_idempotent_and_resettable() {
        let mut timeline = Timeline::from_scheme(&scheme_with_steps());
        assert!(timeline.advance(0).is_empty());
        let first = timeline.advance(2);
        assert_eq!(first.len(), 2);
        assert!(timeline.advance(2).is_empty());
        let rest = timeline.advance(100);
        assert_eq!(rest.len(), 2);
        assert!(timeline.advance(100).is_empty());
        assert_eq!(timeline.cursor(), 4);
        timeline.reset_cursor();
        assert_eq!(timeline.advance(100).len(), 4);
    }

    #[test]
    fn empty_scheme_produces_empty_timeline() {
        let mut timeline = Timeline::from_scheme(&Scheme::default());
        assert!(timeline.is_empty());
        assert!(timeline.advance(1000).is_empty());
    }
}
