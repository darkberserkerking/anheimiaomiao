//! 地图导航点击行走（P3）：把 A* 世界路径映射到屏幕坐标并逐步点击/演练。
//!
//! 说明：人物实时定位与可走网格尚未接入 → 路径按离线地图坐标规划、障碍需调用方给出；
//! 真实点击需要 `confirm:true`（默认演练）。到站/卡住重规划依赖定位，待后续接入。

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// 行走配置。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WalkConfig {
    /// 屏幕映射：`screen = offset + world * scale`。
    pub screen_x: f32,
    pub screen_y: f32,
    pub scale: f32,
    pub dry_run: bool,
    pub interval_ms: u64,
}

impl Default for WalkConfig {
    fn default() -> Self {
        Self {
            screen_x: 0.0,
            screen_y: 0.0,
            scale: 1.0,
            dry_run: true,
            interval_ms: 120,
        }
    }
}

impl WalkConfig {
    pub fn from_value(value: &Value) -> Self {
        let screen = value.get("screen");
        let mut config = Self::default();
        if let Some(screen) = screen {
            config.screen_x = screen
                .get("x")
                .and_then(|item| item.as_f64())
                .unwrap_or(0.0) as f32;
            config.screen_y = screen
                .get("y")
                .and_then(|item| item.as_f64())
                .unwrap_or(0.0) as f32;
            config.scale = screen
                .get("scale")
                .and_then(|item| item.as_f64())
                .unwrap_or(1.0) as f32;
        }
        config.scale = config.scale.clamp(0.05, 8.0);
        config.dry_run = value
            .get("dryRun")
            .and_then(|item| item.as_bool())
            .unwrap_or(true);
        config.interval_ms = value
            .get("intervalMs")
            .and_then(|item| item.as_u64())
            .unwrap_or(120)
            .clamp(20, 5000);
        config
    }
}

/// 世界坐标 → 屏幕坐标。
pub fn world_to_screen(point: (f32, f32), config: &WalkConfig) -> (i32, i32) {
    (
        (config.screen_x + point.0 * config.scale).round() as i32,
        (config.screen_y + point.1 * config.scale).round() as i32,
    )
}

/// 行走步骤。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WalkStep {
    pub index: u32,
    pub world_x: f32,
    pub world_y: f32,
    pub screen_x: i32,
    pub screen_y: i32,
}

/// 由世界路径生成行走步骤。
pub fn build_steps(path: &[(f32, f32)], config: &WalkConfig) -> Vec<WalkStep> {
    path.iter()
        .enumerate()
        .map(|(index, point)| {
            let (screen_x, screen_y) = world_to_screen(*point, config);
            WalkStep {
                index: index as u32,
                world_x: point.0,
                world_y: point.1,
                screen_x,
                screen_y,
            }
        })
        .collect()
}

/// 步进控制器（纯逻辑，便于单测）。
#[derive(Debug, Clone)]
pub struct WalkSession {
    steps: Vec<WalkStep>,
    cursor: usize,
}

impl WalkSession {
    pub fn new(steps: Vec<WalkStep>) -> Self {
        Self { steps, cursor: 0 }
    }

    #[cfg(test)]
    pub fn total(&self) -> u32 {
        self.steps.len() as u32
    }

    pub fn cursor(&self) -> u32 {
        self.cursor as u32
    }

    #[cfg(test)]
    pub fn finished(&self) -> bool {
        self.cursor >= self.steps.len()
    }

    /// 前进一格；已完成返回 None。
    pub fn advance(&mut self) -> Option<WalkStep> {
        let step = self.steps.get(self.cursor).cloned();
        if step.is_some() {
            self.cursor += 1;
        }
        step
    }
}

// ---------------------------------------------------------------------------
// 运行状态
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct WalkProgress {
    running: bool,
    dry_run: bool,
    total: u32,
    cursor: u32,
    last_action: String,
    done: bool,
    error: Option<String>,
}

fn progress_arc() -> &'static Arc<Mutex<WalkProgress>> {
    static SLOT: OnceLock<Arc<Mutex<WalkProgress>>> = OnceLock::new();
    SLOT.get_or_init(|| Arc::new(Mutex::new(WalkProgress::default())))
}

static STOP: AtomicBool = AtomicBool::new(false);

/// `POST /api/map/walk`
/// `{from,to,cell?,clearance?,screen?,dryRun?,intervalMs?,confirm?}`
pub fn walk_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let config = WalkConfig::from_value(&value);
    if !config.dry_run {
        let confirmed = value
            .get("confirm")
            .and_then(|item| item.as_bool())
            .unwrap_or(false);
        if !confirmed {
            return json!({ "ok": false, "error": "真实点击行走需要 confirm:true（默认请用演练）" });
        }
    }
    let point = |key: &str| -> Result<(f32, f32), String> {
        let item = value.get(key).ok_or_else(|| format!("缺少 {key}"))?;
        let x = item
            .get("x")
            .and_then(|x| x.as_f64())
            .ok_or_else(|| format!("{key}.x 必须是数字"))? as f32;
        let y = item
            .get("y")
            .and_then(|y| y.as_f64())
            .ok_or_else(|| format!("{key}.y 必须是数字"))? as f32;
        Ok((x, y))
    };
    let from = match point("from") {
        Ok(point) => point,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let to = match point("to") {
        Ok(point) => point,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let map = match crate::map_nav_api::load_map(&crate::state::root_dir()) {
        Ok(map) => map,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let (width, height) = crate::map_nav_api::map_bounds(&map);
    let obstacles: Vec<(f32, f32, f32, f32)> = value
        .get("obstacles")
        .and_then(|items| items.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    Some((
                        item.get("x")?.as_f64()? as f32,
                        item.get("y")?.as_f64()? as f32,
                        item.get("width")?.as_f64()? as f32,
                        item.get("height")?.as_f64()? as f32,
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let cell = value
        .get("cell")
        .and_then(|item| item.as_f64())
        .unwrap_or(40.0) as f32;
    let clearance = value
        .get("clearance")
        .and_then(|item| item.as_f64())
        .unwrap_or(12.0) as f32;
    let Some(path) = crate::map_nav_api::find_path(
        from,
        to,
        (width, height),
        cell,
        &obstacles,
        clearance,
    ) else {
        return json!({ "ok": false, "error": "无可行路径（起点/终点被阻挡或不通）" });
    };
    let steps = build_steps(&path, &config);
    {
        let progress = match progress_arc().lock() {
            Ok(progress) => progress,
            Err(_) => return json!({ "ok": false, "error": "行走状态锁不可用" }),
        };
        if progress.running {
            return json!({ "ok": false, "error": "点击行走已在运行" });
        }
    }
    let total = steps.len() as u32;
    let dry_run = config.dry_run;
    STOP.store(false, Ordering::SeqCst);
    {
        let mut progress = match progress_arc().lock() {
            Ok(progress) => progress,
            Err(_) => return json!({ "ok": false, "error": "行走状态锁不可用" }),
        };
        *progress = WalkProgress {
            running: true,
            dry_run,
            total,
            ..WalkProgress::default()
        };
    }
    std::thread::spawn(move || {
        let mut session = WalkSession::new(steps);
        loop {
            if STOP.load(Ordering::SeqCst) {
                break;
            }
            let Some(step) = session.advance() else {
                break;
            };
            if !dry_run {
                if let Err(error) = click_step(&step) {
                    if let Ok(mut progress) = progress_arc().lock() {
                        progress.error = Some(error);
                        progress.running = false;
                    }
                    return;
                }
            }
            if let Ok(mut progress) = progress_arc().lock() {
                progress.cursor = session.cursor();
                progress.last_action = format!(
                    "点击 ({}, {}) 世界({:.0}, {:.0})",
                    step.screen_x, step.screen_y, step.world_x, step.world_y
                );
            }
            std::thread::sleep(Duration::from_millis(config.interval_ms));
        }
        let stopped = STOP.load(Ordering::SeqCst);
        if let Ok(mut progress) = progress_arc().lock() {
            progress.running = false;
            progress.done = !stopped;
            if stopped {
                progress.last_action = "已停止".to_owned();
            }
        }
    });
    json!({
        "ok": true,
        "running": true,
        "dryRun": dry_run,
        "total": total,
        "screen": { "x": config.screen_x, "y": config.screen_y, "scale": config.scale },
    })
}

fn click_step(step: &WalkStep) -> Result<(), String> {
    #[cfg(windows)]
    {
        crate::win::click_at(step.screen_x, step.screen_y, "left", 1, 0, &|| false).map(|_| ())
    }
    #[cfg(not(windows))]
    {
        let _ = step;
        Err("真实点击行走仅支持 Windows".to_owned())
    }
}

/// `POST /api/map/walk/stop`
pub fn stop_handler(_request: &crate::Request) -> Value {
    STOP.store(true, Ordering::SeqCst);
    json!({ "ok": true, "stopping": true })
}

/// `GET /api/map/walk/status`
pub fn status_handler(_request: &crate::Request) -> Value {
    match progress_arc().lock() {
        Ok(progress) => json!({
            "ok": true,
            "running": progress.running,
            "dryRun": progress.dry_run,
            "total": progress.total,
            "cursor": progress.cursor,
            "lastAction": progress.last_action,
            "done": progress.done,
            "error": progress.error,
        }),
        Err(_) => json!({ "ok": false, "error": "行走状态锁不可用" }),
    }
}

#[cfg(test)]
mod tests {
    use super::{build_steps, world_to_screen, WalkConfig, WalkSession};

    fn config() -> WalkConfig {
        WalkConfig {
            screen_x: 100.0,
            screen_y: 50.0,
            scale: 2.0,
            dry_run: true,
            interval_ms: 0,
        }
    }

    #[test]
    fn maps_world_to_screen() {
        assert_eq!(world_to_screen((10.0, 20.0), &config()), (120, 90));
        assert_eq!(
            world_to_screen((0.0, 0.0), &WalkConfig::default()),
            (0, 0)
        );
    }

    #[test]
    fn build_steps_keeps_order_and_mapping() {
        let steps = build_steps(&[(0.0, 0.0), (10.0, 10.0), (20.0, 5.0)], &config());
        assert_eq!(steps.len(), 3);
        assert_eq!((steps[1].screen_x, steps[1].screen_y), (120, 70));
        assert_eq!(steps[2].world_x, 20.0);
    }

    #[test]
    fn session_advances_to_done() {
        let steps = build_steps(&[(0.0, 0.0), (10.0, 0.0)], &config());
        let mut session = WalkSession::new(steps);
        assert_eq!(session.total(), 2);
        assert!(session.advance().is_some());
        assert_eq!(session.cursor(), 1);
        assert!(session.advance().is_some());
        assert!(session.finished());
        assert!(session.advance().is_none());
    }

    #[test]
    fn config_clamps_scale_and_interval() {
        let value = serde_json::json!({
            "screen": { "x": 5, "y": 6, "scale": 99 },
            "intervalMs": 1,
            "dryRun": false
        });
        let parsed = WalkConfig::from_value(&value);
        assert_eq!(parsed.screen_x, 5.0);
        assert_eq!(parsed.scale, 8.0);
        assert_eq!(parsed.interval_ms, 20);
        assert!(!parsed.dry_run);
    }

    #[test]
    fn empty_path_has_no_steps() {
        let steps = build_steps(&[], &config());
        assert!(steps.is_empty());
        let mut session = WalkSession::new(steps);
        assert!(session.finished());
        assert!(session.advance().is_none());
    }
}
