//! 地图导航：人物定位（颜色标记）+ 到站停止 + 卡住重规划（演练优先）。
//!
//! 定位：在指定屏幕区域按颜色找玩家标记质心，再按地图校准换算世界坐标。
//! 重规划：位置连续无进展达到阈值时，用当前世界坐标重新 A* 规划；仍不动则失败。

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// 地图校准：`screen = offset + world * scale`。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapCalibration {
    #[serde(default)]
    pub offset_x: f32,
    #[serde(default)]
    pub offset_y: f32,
    #[serde(default = "default_scale")]
    pub scale: f32,
}

fn default_scale() -> f32 {
    1.0
}

impl Default for MapCalibration {
    fn default() -> Self {
        Self {
            offset_x: 0.0,
            offset_y: 0.0,
            scale: 1.0,
        }
    }
}

/// 识别到的玩家标记。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Marker {
    pub screen_x: f32,
    pub screen_y: f32,
    pub pixels: u32,
}

/// 在截图区域内按颜色找质心。
pub fn detect_marker(
    frame: &crate::bmp::DecodedBmp,
    region: (u32, u32, u32, u32),
    color: [u8; 3],
    tolerance: u8,
) -> Option<Marker> {
    let (rx, ry, rw, rh) = region;
    let x0 = rx.min(frame.width);
    let y0 = ry.min(frame.height);
    let x1 = (rx.saturating_add(rw)).min(frame.width);
    let y1 = (ry.saturating_add(rh)).min(frame.height);
    let mut count = 0u64;
    let mut sum_x = 0.0f64;
    let mut sum_y = 0.0f64;
    for y in y0..y1 {
        for x in x0..x1 {
            let index = ((y as usize) * (frame.width as usize) + (x as usize)) * 4;
            let Some(pixel) = frame.rgba.get(index..index + 3) else {
                continue;
            };
            let close = (pixel[0] as i16 - color[0] as i16).abs() <= tolerance as i16
                && (pixel[1] as i16 - color[1] as i16).abs() <= tolerance as i16
                && (pixel[2] as i16 - color[2] as i16).abs() <= tolerance as i16;
            if close {
                count += 1;
                sum_x += x as f64;
                sum_y += y as f64;
            }
        }
    }
    if count == 0 {
        return None;
    }
    Some(Marker {
        screen_x: (sum_x / count as f64) as f32,
        screen_y: (sum_y / count as f64) as f32,
        pixels: count.min(u32::MAX as u64) as u32,
    })
}

/// 屏幕坐标 → 世界坐标。
pub fn screen_to_world(marker: Marker, calibration: &MapCalibration) -> (f32, f32) {
    let scale = if calibration.scale.abs() < 0.01 {
        1.0
    } else {
        calibration.scale
    };
    (
        (marker.screen_x - calibration.offset_x) / scale,
        (marker.screen_y - calibration.offset_y) / scale,
    )
}

/// 世界坐标 → 屏幕坐标（单测用）。
#[cfg(test)]
pub fn world_to_screen(world: (f32, f32), calibration: &MapCalibration) -> (f32, f32) {
    (
        calibration.offset_x + world.0 * calibration.scale,
        calibration.offset_y + world.1 * calibration.scale,
    )
}

/// 导航配置。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavConfig {
    pub target: (f32, f32),
    pub arrival_radius: f32,
    pub stuck_ticks: u32,
    pub max_replans: u32,
}

/// 导航动作。
#[derive(Debug, Clone, PartialEq)]
pub enum NavAction {
    Advance,
    Arrived,
    Replan { from: (f32, f32) },
    Failed(String),
}

/// 两点距离。
pub fn distance_between(a: (f32, f32), b: (f32, f32)) -> f32 {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    (dx * dx + dy * dy).sqrt()
}

/// 导航会话（纯逻辑）。
#[derive(Debug, Clone)]
pub struct NavSession {
    config: NavConfig,
    path: Vec<(f32, f32)>,
    cursor: usize,
    best_distance: f32,
    stuck: u32,
    replans: u32,
}

impl NavSession {
    pub fn new(config: NavConfig, path: Vec<(f32, f32)>) -> Self {
        Self {
            config,
            path,
            cursor: 0,
            best_distance: f32::MAX,
            stuck: 0,
            replans: 0,
        }
    }

    pub fn cursor(&self) -> u32 {
        self.cursor as u32
    }

    pub fn next_point(&mut self) -> (f32, f32) {
        if self.cursor < self.path.len() {
            let point = self.path[self.cursor];
            self.cursor += 1;
            point
        } else {
            self.config.target
        }
    }

    pub fn replans(&self) -> u32 {
        self.replans
    }

    /// 观察当前位置：到站/前进/重规划/失败。
    pub fn observe(&mut self, position: (f32, f32)) -> NavAction {
        let dx = position.0 - self.config.target.0;
        let dy = position.1 - self.config.target.1;
        let distance = (dx * dx + dy * dy).sqrt();
        if distance <= self.config.arrival_radius {
            return NavAction::Arrived;
        }
        if distance < self.best_distance - 1.0 {
            self.best_distance = distance;
            self.stuck = 0;
            return NavAction::Advance;
        }
        self.stuck += 1;
        if self.stuck >= self.config.stuck_ticks {
            self.stuck = 0;
            if self.replans >= self.config.max_replans {
                return NavAction::Failed("卡住且重规划次数用尽".to_owned());
            }
            self.replans += 1;
            self.best_distance = f32::MAX;
            return NavAction::Replan { from: position };
        }
        NavAction::Advance
    }

    /// 应用重规划路径。
    pub fn apply_replan(&mut self, path: Vec<(f32, f32)>) {
        if !path.is_empty() {
            self.path = path;
            self.cursor = 0;
        }
    }
}

// ---------------------------------------------------------------------------
// 运行状态
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct NavProgress {
    running: bool,
    dry_run: bool,
    use_vision: bool,
    total: u32,
    cursor: u32,
    replans: u32,
    distance: f32,
    marker_found: bool,
    arrived: bool,
    done: bool,
    last_action: String,
    error: Option<String>,
}

fn progress_arc() -> &'static Arc<Mutex<NavProgress>> {
    static SLOT: OnceLock<Arc<Mutex<NavProgress>>> = OnceLock::new();
    SLOT.get_or_init(|| Arc::new(Mutex::new(NavProgress::default())))
}

static STOP: AtomicBool = AtomicBool::new(false);

fn parse_region(value: &Value) -> Option<(u32, u32, u32, u32)> {
    let region = value.get("region")?;
    Some((
        region.get("x")?.as_u64()? as u32,
        region.get("y")?.as_u64()? as u32,
        region.get("width")?.as_u64()? as u32,
        region.get("height")?.as_u64()? as u32,
    ))
}

fn parse_calibration(value: &Value) -> MapCalibration {
    let screen = value.get("screen");
    match screen {
        Some(screen) => MapCalibration {
            offset_x: screen.get("x").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
            offset_y: screen.get("y").and_then(|y| y.as_f64()).unwrap_or(0.0) as f32,
            scale: screen
                .get("scale")
                .and_then(|item| item.as_f64())
                .unwrap_or(1.0) as f32,
        },
        None => MapCalibration::default(),
    }
}

fn parse_color(value: &Value) -> [u8; 3] {
    let text = value
        .get("markerColor")
        .and_then(|item| item.as_str())
        .unwrap_or("#FFD700");
    crate::auto_compass::parse_color(text).unwrap_or([255, 215, 0])
}

/// `POST /api/map/localize` `{region?, markerColor?, tolerance?, screen?}`
pub fn localize_handler(request: &crate::Request) -> Value {
    let value = crate::payload(request).unwrap_or(Value::Null);
    let frame = match crate::capture_frame() {
        Ok(frame) => frame,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let region = parse_region(&value).unwrap_or((0, 0, frame.width, frame.height));
    let color = parse_color(&value);
    let tolerance = value
        .get("tolerance")
        .and_then(|item| item.as_u64())
        .unwrap_or(36)
        .min(255) as u8;
    let calibration = parse_calibration(&value);
    match detect_marker(&frame, region, color, tolerance) {
        Some(marker) => {
            let world = screen_to_world(marker, &calibration);
            json!({
                "ok": true,
                "found": true,
                "screen": { "x": marker.screen_x, "y": marker.screen_y },
                "world": { "x": world.0, "y": world.1 },
                "pixels": marker.pixels,
            })
        }
        None => json!({ "ok": true, "found": false, "reason": "指定区域未找到匹配颜色标记" }),
    }
}

/// `POST /api/map/nav-walk`
/// `{from,to,screen?,arrivalRadius?,stuckTicks?,maxReplans?,useVision?,markerColor?,tolerance?,region?,dryRun?,intervalMs?,confirm?}`
pub fn nav_walk_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let config = crate::map_walk::WalkConfig::from_value(&value);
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
        Ok((
            item.get("x")
                .and_then(|x| x.as_f64())
                .ok_or_else(|| format!("{key}.x 必须是数字"))? as f32,
            item.get("y")
                .and_then(|y| y.as_f64())
                .ok_or_else(|| format!("{key}.y 必须是数字"))? as f32,
        ))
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
    let Some(path) = crate::map_nav_api::find_path(from, to, (width, height), 40.0, &[], 12.0)
    else {
        return json!({ "ok": false, "error": "无可行路径（起点/终点被阻挡或不通）" });
    };
    let arrival_radius = value
        .get("arrivalRadius")
        .and_then(|item| item.as_f64())
        .unwrap_or(40.0) as f32;
    let nav_config = NavConfig {
        target: to,
        arrival_radius: arrival_radius.clamp(4.0, 300.0),
        stuck_ticks: value
            .get("stuckTicks")
            .and_then(|item| item.as_u64())
            .unwrap_or(6)
            .clamp(2, 60) as u32,
        max_replans: value
            .get("maxReplans")
            .and_then(|item| item.as_u64())
            .unwrap_or(2)
            .clamp(0, 6) as u32,
    };
    let use_vision = value
        .get("useVision")
        .and_then(|item| item.as_bool())
        .unwrap_or(false);
    let marker_color = parse_color(&value);
    let tolerance = value
        .get("tolerance")
        .and_then(|item| item.as_u64())
        .unwrap_or(36)
        .min(255) as u8;
    let region = parse_region(&value);
    let calibration = parse_calibration(&value);
    {
        let progress = match progress_arc().lock() {
            Ok(progress) => progress,
            Err(_) => return json!({ "ok": false, "error": "导航状态锁不可用" }),
        };
        if progress.running {
            return json!({ "ok": false, "error": "导航已在运行" });
        }
    }
    let total = path.len() as u32;
    STOP.store(false, Ordering::SeqCst);
    {
        let mut progress = match progress_arc().lock() {
            Ok(progress) => progress,
            Err(_) => return json!({ "ok": false, "error": "导航状态锁不可用" }),
        };
        *progress = NavProgress {
            running: true,
            dry_run: config.dry_run,
            use_vision,
            total,
            distance: distance_between(from, to),
            marker_found: false,
            ..NavProgress::default()
        };
    }
    let bounds = (width, height);
    std::thread::spawn(move || {
        let mut session = NavSession::new(nav_config, path.clone());
        loop {
            if STOP.load(Ordering::SeqCst) {
                break;
            }
            let position: Option<(f32, f32)> = if use_vision {
                match crate::capture_frame() {
                    Ok(frame) => {
                        let region = region.unwrap_or((0, 0, frame.width, frame.height));
                        detect_marker(&frame, region, marker_color, tolerance)
                            .map(|marker| screen_to_world(marker, &calibration))
                    }
                    Err(_) => None,
                }
            } else {
                Some(session.next_point())
            };
            let Some(position) = position else {
                if let Ok(mut progress) = progress_arc().lock() {
                    progress.marker_found = false;
                    progress.last_action = "等待玩家标记".to_owned();
                }
                std::thread::sleep(Duration::from_millis(config.interval_ms));
                continue;
            };
            let action = session.observe(position);
            let done = matches!(action, NavAction::Arrived | NavAction::Failed(_));
            if let Ok(mut progress) = progress_arc().lock() {
                progress.marker_found = use_vision;
                progress.cursor = session.cursor();
                progress.replans = session.replans();
                progress.distance = ((position.0 - nav_config.target.0).powi(2)
                    + (position.1 - nav_config.target.1).powi(2))
                    .sqrt();
                progress.arrived = action == NavAction::Arrived;
                progress.done = done;
                progress.running = !done;
                progress.last_action = match &action {
                    NavAction::Advance => "前进".to_owned(),
                    NavAction::Arrived => "已到达".to_owned(),
                    NavAction::Replan { .. } => "卡住重规划".to_owned(),
                    NavAction::Failed(error) => error.clone(),
                };
            }
            match action {
                NavAction::Arrived => break,
                NavAction::Failed(error) => {
                    if let Ok(mut progress) = progress_arc().lock() {
                        progress.error = Some(error);
                    }
                    break;
                }
                NavAction::Replan { from } => {
                    if let Some(next) =
                        crate::map_nav_api::find_path(from, to, bounds, 40.0, &[], 12.0)
                    {
                        session.apply_replan(next);
                    } else if let Ok(mut progress) = progress_arc().lock() {
                        progress.error = Some("重规划失败：无可行路径".to_owned());
                        progress.running = false;
                        progress.done = true;
                    }
                }
                NavAction::Advance => {
                    if !config.dry_run {
                        let (screen_x, screen_y) = crate::map_walk::world_to_screen(position, &config);
                        let _ = crate::win::click_at(screen_x, screen_y, "left", 1, 0, &|| false);
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(config.interval_ms));
        }
        if let Ok(mut progress) = progress_arc().lock() {
            progress.running = false;
        }
    });
    json!({
        "ok": true,
        "running": true,
        "dryRun": config.dry_run,
        "useVision": use_vision,
        "total": total,
        "arrivalRadius": nav_config.arrival_radius,
    })
}

/// `POST /api/map/nav-walk/stop`
pub fn nav_stop_handler(_request: &crate::Request) -> Value {
    STOP.store(true, Ordering::SeqCst);
    json!({ "ok": true, "stopping": true })
}

/// `GET /api/map/nav-walk/status`
pub fn nav_status_handler(_request: &crate::Request) -> Value {
    match progress_arc().lock() {
        Ok(progress) => json!({
            "ok": true,
            "running": progress.running,
            "dryRun": progress.dry_run,
            "useVision": progress.use_vision,
            "total": progress.total,
            "cursor": progress.cursor,
            "replans": progress.replans,
            "distance": progress.distance,
            "markerFound": progress.marker_found,
            "arrived": progress.arrived,
            "done": progress.done,
            "lastAction": progress.last_action,
            "error": progress.error,
        }),
        Err(_) => json!({ "ok": false, "error": "导航状态锁不可用" }),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        detect_marker, screen_to_world, world_to_screen, MapCalibration, NavAction, NavConfig,
        NavSession,
    };
    use crate::bmp::DecodedBmp;

    fn frame_with_blob(width: u32, height: u32, blob: (u32, u32, u32, u32)) -> DecodedBmp {
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        for y in blob.1..blob.1 + blob.3 {
            for x in blob.0..blob.0 + blob.2 {
                let index = ((y * width + x) * 4) as usize;
                rgba[index] = 255;
                rgba[index + 1] = 215;
                rgba[index + 2] = 0;
                rgba[index + 3] = 255;
            }
        }
        DecodedBmp {
            width,
            height,
            rgba,
        }
    }

    fn nav(path: Vec<(f32, f32)>) -> NavSession {
        NavSession::new(
            NavConfig {
                target: (100.0, 100.0),
                arrival_radius: 20.0,
                stuck_ticks: 2,
                max_replans: 2,
            },
            path,
        )
    }

    #[test]
    fn detects_marker_centroid() {
        let marker = detect_marker(
            &frame_with_blob(400, 300, (300, 140, 20, 20)),
            (0, 0, 400, 300),
            [255, 215, 0],
            20,
        )
        .expect("marker");
        assert!((marker.screen_x - 310.0).abs() < 1.0);
        assert!((marker.screen_y - 150.0).abs() < 1.0);
        assert_eq!(marker.pixels, 400);
    }

    #[test]
    fn missing_color_returns_none() {
        let frame = frame_with_blob(400, 300, (300, 140, 20, 20));
        assert!(detect_marker(&frame, (0, 0, 400, 300), [0, 255, 0], 10).is_none());
        assert!(detect_marker(&frame, (0, 0, 100, 100), [255, 215, 0], 10).is_none());
    }

    #[test]
    fn screen_world_roundtrip() {
        let calibration = MapCalibration {
            offset_x: 100.0,
            offset_y: 50.0,
            scale: 2.0,
        };
        let world = screen_to_world(
            super::Marker {
                screen_x: 300.0,
                screen_y: 250.0,
                pixels: 10,
            },
            &calibration,
        );
        assert_eq!(world, (100.0, 100.0));
        assert_eq!(world_to_screen(world, &calibration), (300.0, 250.0));
    }

    #[test]
    fn arrives_within_radius() {
        let mut session = nav(vec![]);
        assert_eq!(session.observe((105.0, 100.0)), NavAction::Arrived);
    }

    #[test]
    fn stuck_triggers_replan_then_fails() {
        let mut session = nav(vec![]);
        // 同一位置观察不会产生进展：stuck_ticks=2 后触发重规划。
        assert_eq!(session.observe((0.0, 0.0)), NavAction::Advance);
        assert_eq!(session.observe((0.0, 0.0)), NavAction::Advance);
        assert!(matches!(
            session.observe((0.0, 0.0)),
            NavAction::Replan { .. }
        ));
        assert_eq!(session.replans(), 1);
        // 应用新路径后仍卡住：再次重规划，达到上限后失败。
        session.apply_replan(vec![(10.0, 10.0)]);
        assert_eq!(session.observe((0.0, 0.0)), NavAction::Advance);
        assert_eq!(session.observe((0.0, 0.0)), NavAction::Advance);
        let action = session.observe((0.0, 0.0));
        assert!(matches!(action, NavAction::Replan { .. }));
        session.apply_replan(vec![(20.0, 20.0)]);
        assert_eq!(session.observe((0.0, 0.0)), NavAction::Advance);
        assert_eq!(session.observe((0.0, 0.0)), NavAction::Advance);
        let action = session.observe((0.0, 0.0));
        assert!(matches!(action, NavAction::Failed(_)));
    }

    #[test]
    fn progress_resets_stuck_counter() {
        let mut session = nav(vec![]);
        assert_eq!(session.observe((0.0, 0.0)), NavAction::Advance);
        assert_eq!(session.observe((30.0, 30.0)), NavAction::Advance);
        assert_eq!(session.observe((30.0, 30.0)), NavAction::Advance);
        assert!(matches!(
            session.observe((30.0, 30.0)),
            NavAction::Replan { .. }
        ));
    }
}
