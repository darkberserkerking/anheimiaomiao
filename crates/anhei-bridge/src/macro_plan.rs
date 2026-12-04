//! 宏计划：解析、校验与进度记录。
//!
//! 解析与校验完全纯函数，可在无输入设备的环境下测试；实际执行在 `main.rs` 调用 `win`。

use serde_json::Value;

/// 单步动作。
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Click {
        x: i32,
        y: i32,
        button: String,
        clicks: u32,
        interval_ms: u64,
    },
    Key {
        key: String,
        hold_ms: u64,
    },
    Wait {
        ms: u64,
    },
    Move {
        x: i32,
        y: i32,
    },
}

/// 宏计划。
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub steps: Vec<Step>,
    pub repeat: u32,
}

/// 计划动作总数（含重复）。
impl Plan {
    pub fn total_actions(&self) -> u32 {
        (self.steps.len() as u32).saturating_mul(self.repeat.max(1))
    }
}

/// 解析请求体。
pub fn parse(value: &Value) -> Result<Plan, String> {
    let steps_value = value
        .get("steps")
        .and_then(|item| item.as_array())
        .ok_or_else(|| "缺少 steps 数组".to_owned())?;
    if steps_value.is_empty() {
        return Err("steps 不能为空".to_owned());
    }
    if steps_value.len() > 200 {
        return Err("steps 最多 200 步".to_owned());
    }

    let repeat = value
        .get("repeat")
        .and_then(|item| item.as_u64())
        .unwrap_or(1);
    if !(1..=100).contains(&repeat) {
        return Err("repeat 必须在 1~100 之间".to_owned());
    }

    let mut steps = Vec::with_capacity(steps_value.len());
    for (index, item) in steps_value.iter().enumerate() {
        let kind = item
            .get("type")
            .and_then(|value| value.as_str())
            .ok_or_else(|| format!("第 {} 步缺少 type", index + 1))?;
        let step = match kind {
            "click" => Step::Click {
                x: coord(item, "x", index)?,
                y: coord(item, "y", index)?,
                button: button(item.get("button").and_then(|v| v.as_str()).unwrap_or("left"))?,
                clicks: ranged(item, "clicks", 1, 1, 200, index)? as u32,
                interval_ms: ranged(item, "intervalMs", 100, 10, 5000, index)?,
            },
            "key" => {
                let key = item
                    .get("key")
                    .and_then(|value| value.as_str())
                    .ok_or_else(|| format!("第 {} 步缺少 key", index + 1))?
                    .to_owned();
                Step::Key {
                    key,
                    hold_ms: ranged(item, "holdMs", 60, 0, 5000, index)?,
                }
            }
            "wait" => Step::Wait {
                ms: ranged(item, "ms", 500, 0, 60_000, index)?,
            },
            "move" => Step::Move {
                x: coord(item, "x", index)?,
                y: coord(item, "y", index)?,
            },
            other => return Err(format!("第 {} 步类型未知: {other}", index + 1)),
        };
        steps.push(step);
    }

    Ok(Plan {
        steps,
        repeat: repeat as u32,
    })
}

fn coord(item: &Value, name: &str, index: usize) -> Result<i32, String> {
    let value = item
        .get(name)
        .and_then(|value| value.as_i64())
        .ok_or_else(|| format!("第 {} 步缺少 {name}", index + 1))?;
    if !(0..=16_384).contains(&value) {
        return Err(format!("第 {} 步 {name} 超出范围", index + 1));
    }
    Ok(value as i32)
}

fn ranged(
    item: &Value,
    name: &str,
    default: u64,
    min: u64,
    max: u64,
    index: usize,
) -> Result<u64, String> {
    let value = item
        .get(name)
        .and_then(|value| value.as_u64())
        .unwrap_or(default);
    if value < min || value > max {
        return Err(format!("第 {} 步 {name} 必须在 {min}~{max} 之间", index + 1));
    }
    Ok(value)
}

fn button(name: &str) -> Result<String, String> {
    match name {
        "left" | "right" | "middle" => Ok(name.to_owned()),
        other => Err(format!("未知鼠标键: {other}")),
    }
}

/// 执行进度。
#[derive(Debug, Clone, Default)]
pub struct Progress {
    pub running: bool,
    pub finished: bool,
    pub step: usize,
    pub done: u32,
    pub total: u32,
    pub error: Option<String>,
}

impl Progress {
    /// 转为 JSON。
    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "running": self.running,
            "finished": self.finished,
            "step": self.step,
            "done": self.done,
            "total": self.total,
            "error": self.error,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_click_key_wait_move() {
        let plan = parse(&json!({
            "repeat": 2,
            "steps": [
                { "type": "click", "x": 10, "y": 20, "clicks": 2, "intervalMs": 50 },
                { "type": "key", "key": "Q", "holdMs": 80 },
                { "type": "wait", "ms": 200 },
                { "type": "move", "x": 1, "y": 2 }
            ]
        }))
        .expect("plan");
        assert_eq!(plan.steps.len(), 4);
        assert_eq!(plan.repeat, 2);
        assert_eq!(plan.total_actions(), 8);
    }

    #[test]
    fn empty_or_missing_steps_is_rejected() {
        assert!(parse(&json!({})).is_err());
        assert!(parse(&json!({ "steps": [] })).is_err());
    }

    #[test]
    fn unknown_type_is_rejected() {
        let error = parse(&json!({ "steps": [{ "type": "dance" }] })).expect_err("err");
        assert!(error.contains("dance"));
    }

    #[test]
    fn coordinate_bounds_are_enforced() {
        assert!(parse(&json!({ "steps": [{ "type": "click", "x": -5, "y": 0 }] })).is_err());
        assert!(parse(&json!({ "steps": [{ "type": "click", "x": 99999, "y": 0 }] })).is_err());
    }

    #[test]
    fn ranges_are_enforced() {
        assert!(parse(&json!({ "steps": [{ "type": "click", "x": 0, "y": 0, "clicks": 0 }] })).is_err());
        assert!(parse(&json!({ "steps": [{ "type": "click", "x": 0, "y": 0, "intervalMs": 1 }] })).is_err());
        assert!(parse(&json!({ "steps": [{ "type": "wait", "ms": 999999 }] })).is_err());
        assert!(parse(&json!({ "repeat": 0, "steps": [{ "type": "wait", "ms": 10 }] })).is_err());
    }

    #[test]
    fn unknown_button_is_rejected() {
        assert!(parse(&json!({ "steps": [{ "type": "click", "x": 0, "y": 0, "button": "side" }] })).is_err());
    }

    #[test]
    fn progress_serializes_fields() {
        let progress = Progress {
            running: true,
            total: 3,
            ..Progress::default()
        };
        let value = progress.to_json();
        assert_eq!(value["running"], true);
        assert_eq!(value["total"], 3);
    }
}
