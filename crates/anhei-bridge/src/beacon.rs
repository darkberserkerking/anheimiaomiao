//! 信标：复刻原版 1.9.0「信标」——用箭头指出最近的蠕虫/宝箱方向，箭头后面跟距离（码），
//! 距离 ≤ `hideWithin`（默认 5 码）自动收起；多种信标各自开关、颜色可自定义。
//!
//! 本仓库没有游戏世界坐标，所以把「方向 + 距离」做成通用输入：
//! 调用方传 `angleDeg`（相对屏幕正右方）与 `distance`，这里负责画箭头与文字。

#![cfg(windows)]

use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};

use crate::overlay_d3d::Shape;

/// 一条信标的状态。
#[derive(Debug, Clone, PartialEq)]
pub struct Beacon {
    pub slot: String,
    pub angle_deg: f32,
    pub distance: Option<f32>,
    pub unit: String,
    pub color: [f32; 4],
    pub hide_within: f32,
    pub enabled: bool,
}

impl Beacon {
    /// 距离进入收起阈值时不画（原版：到 5 码内才收起）。
    pub fn visible(&self) -> bool {
        if !self.enabled {
            return false;
        }
        match self.distance {
            Some(distance) => distance > self.hide_within,
            None => true,
        }
    }

    pub fn label(&self) -> String {
        match self.distance {
            Some(distance) if distance.fract().abs() < 0.05 => {
                format!("{} {}", distance.round() as i64, self.unit)
            }
            Some(distance) => format!("{distance:.1} {}", self.unit),
            None => String::new(),
        }
    }
}

static BEACONS: OnceLock<Mutex<Vec<Beacon>>> = OnceLock::new();

fn store() -> &'static Mutex<Vec<Beacon>> {
    BEACONS.get_or_init(|| Mutex::new(Vec::new()))
}

/// 窗口尺寸：每个信标一行（箭头 + 距离）。
pub const WINDOW_WIDTH: u32 = 260;

pub fn window_height(rows: usize) -> u32 {
    (rows.max(1) as u32) * 52 + 24
}

/// 从 JSON 解析信标；`slot` 必填，角度归一化到 0..360。
pub fn parse(value: &Value) -> Result<Beacon, String> {
    let slot = value
        .get("slot")
        .and_then(|item| item.as_str())
        .map(str::trim)
        .unwrap_or("");
    if slot.is_empty() || slot.len() > 32 {
        return Err("slot 必填且不超过 32 字符".to_owned());
    }
    let angle = value
        .get("angleDeg")
        .and_then(|item| item.as_f64())
        .or_else(|| {
            // 也允许直接给方向向量（x/y），由调用方把游戏坐标差值传进来。
            let target = value.get("target")?;
            let player = value.get("player")?;
            let dx = target.get("x")?.as_f64()? - player.get("x")?.as_f64()?;
            let dy = target.get("y")?.as_f64()? - player.get("y")?.as_f64()?;
            Some(dx.atan2(dy).to_degrees())
        })
        .ok_or_else(|| "必须提供 angleDeg，或 player/target 坐标".to_owned())?;
    let distance = value.get("distance").and_then(|item| item.as_f64()).map(|d| d.max(0.0) as f32);
    let unit = value
        .get("unit")
        .and_then(|item| item.as_str())
        .unwrap_or("码")
        .chars()
        .take(8)
        .collect::<String>();
    let color = value
        .get("color")
        .and_then(|item| item.as_array())
        .and_then(|items| {
            if items.len() != 4 {
                return None;
            }
            let mut out = [0.0f32; 4];
            for (index, entry) in items.iter().enumerate() {
                out[index] = entry.as_f64()? as f32;
            }
            Some(out)
        })
        .unwrap_or([0.35, 1.0, 0.45, 1.0]);
    let hide_within = value
        .get("hideWithin")
        .and_then(|item| item.as_f64())
        .map(|value| (value as f32).clamp(0.0, 500.0))
        .unwrap_or(5.0);
    let enabled = value
        .get("enabled")
        .and_then(|item| item.as_bool())
        .unwrap_or(true);
    let angle = ((angle as f32) % 360.0 + 360.0) % 360.0;
    Ok(Beacon {
        slot: slot.chars().take(32).collect(),
        angle_deg: angle,
        distance,
        unit,
        color,
        hide_within,
        enabled,
    })
}

/// 设置或更新一条信标，返回当前全部信标。
pub fn upsert(beacon: Beacon) -> Vec<Beacon> {
    let mut guard = store().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    match guard.iter_mut().find(|item| item.slot == beacon.slot) {
        Some(existing) => *existing = beacon,
        None => guard.push(beacon),
    }
    guard.sort_by(|left, right| left.slot.cmp(&right.slot));
    guard.clone()
}

/// 移除一条信标（`slot` 为空则清空）。
pub fn remove(slot: &str) -> Vec<Beacon> {
    let mut guard = store().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if slot.trim().is_empty() {
        guard.clear();
    } else {
        guard.retain(|item| item.slot != slot);
    }
    guard.clone()
}

/// 当前信标（给 status 用）。
pub fn snapshot() -> Vec<Beacon> {
    store()
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default()
}

/// 把可见信标转成覆盖层图元与窗口尺寸。
pub fn build_shapes(beacons: &[Beacon]) -> (u32, u32, Vec<Shape>) {
    let visible: Vec<&Beacon> = beacons.iter().filter(|beacon| beacon.visible()).collect();
    let height = window_height(visible.len());
    let mut shapes = Vec::new();
    for (index, beacon) in visible.iter().enumerate() {
        let center_y = 30.0 + index as f32 * 52.0;
        let rad = f64::from(beacon.angle_deg).to_radians() as f32;
        let (sin, cos) = (rad.sin(), rad.cos());
        let tip = (60.0 + 34.0 * cos, center_y + 34.0 * sin);
        let tail = (60.0 - 18.0 * cos, center_y - 18.0 * sin);
        let base = (tip.0 - 16.0 * cos, tip.1 - 16.0 * sin);
        let left = (base.0 + 11.0 * sin, base.1 - 11.0 * cos);
        let right = (base.0 - 11.0 * sin, base.1 + 11.0 * cos);
        shapes.push(Shape::Line {
            x1: tail.0,
            y1: tail.1,
            x2: tip.0,
            y2: tip.1,
            color: beacon.color,
            stroke: 4.0,
        });
        shapes.push(Shape::Line {
            x1: left.0,
            y1: left.1,
            x2: tip.0,
            y2: tip.1,
            color: beacon.color,
            stroke: 4.0,
        });
        shapes.push(Shape::Line {
            x1: right.0,
            y1: right.1,
            x2: tip.0,
            y2: tip.1,
            color: beacon.color,
            stroke: 4.0,
        });
        let label = beacon.label();
        if !label.is_empty() {
            shapes.push(Shape::Text {
                x: 118.0,
                y: center_y - 10.0,
                text: label,
                size: 18.0,
                color: beacon.color,
            });
        }
    }
    (WINDOW_WIDTH, height, shapes)
}

/// 渲染全部可见信标。全部收起时隐藏覆盖层。
pub fn render() -> Result<Value, String> {
    let beacons = snapshot();
    let (width, height, shapes) = build_shapes(&beacons);
    if shapes.is_empty() {
        crate::overlay::hide()?;
        return Ok(json!({ "ok": true, "visible": 0, "beacons": beacons.len() }));
    }
    let (screen_width, _) = crate::win::screen_size();
    let x = ((screen_width - width as i32) / 2).max(0);
    let y = 40;
    crate::overlay_d3d::draw(x, y, width, height, &shapes)?;
    Ok(json!({
        "ok": true,
        "backend": "d3d",
        "visible": beacons.iter().filter(|beacon| beacon.visible()).count(),
        "beacons": beacons.len(),
        "x": x,
        "y": y,
        "width": width,
        "height": height,
    }))
}

#[cfg(test)]
mod tests {
    use super::{build_shapes, parse, upsert, remove, Beacon};
    use serde_json::json;

    fn sample(slot: &str, angle: f64, distance: f64) -> Beacon {
        parse(&json!({
            "slot": slot,
            "angleDeg": angle,
            "distance": distance,
            "color": [1.0, 0.0, 0.0, 1.0]
        }))
        .expect("parse")
    }

    #[test]
    fn angle_is_normalized() {
        assert!((sample("a", -90.0, 10.0).angle_deg - 270.0).abs() < 0.01);
        assert!((sample("a", 450.0, 10.0).angle_deg - 90.0).abs() < 0.01);
    }

    #[test]
    fn direction_vector_is_accepted() {
        let beacon = parse(&json!({
            "slot": "worm",
            "player": {"x": 0, "y": 0},
            "target": {"x": 10, "y": 10},
            "distance": 14.1
        }))
        .expect("parse");
        assert!((beacon.angle_deg - 45.0).abs() < 0.01);
    }

    #[test]
    fn hides_inside_threshold() {
        assert!(!sample("a", 0.0, 5.0).visible());
        assert!(!sample("a", 0.0, 4.9).visible());
        assert!(sample("a", 0.0, 15.0).visible());
        let hidden = Beacon {
            enabled: false,
            ..sample("a", 0.0, 99.0)
        };
        assert!(!hidden.visible());
    }

    #[test]
    fn label_formats_integer_and_fraction() {
        assert_eq!(sample("a", 0.0, 12.0).label(), "12 码");
        assert_eq!(sample("a", 0.0, 12.36).label(), "12.4 码");
    }

    #[test]
    fn build_shapes_adds_arrow_and_label_per_row() {
        let beacons = vec![sample("a", 0.0, 20.0), sample("b", 90.0, 30.0)];
        let (width, height, shapes) = build_shapes(&beacons);
        assert_eq!(width, 260);
        assert_eq!(height, 128);
        // 每条 3 条线 + 1 个文字，共 8 个图元。
        assert_eq!(shapes.len(), 8);
    }

    #[test]
    fn upsert_and_remove_keep_slots_sorted() {
        let _ = upsert(sample("z", 0.0, 10.0));
        let _ = upsert(sample("a", 0.0, 10.0));
        let slots: Vec<String> = super::snapshot().into_iter().map(|b| b.slot).collect();
        assert!(slots.windows(2).all(|pair| pair[0] <= pair[1]));
        let _ = remove("z");
        assert!(super::snapshot().iter().all(|b| b.slot != "z"));
        let _ = remove("");
        assert!(super::snapshot().is_empty());
    }
}
