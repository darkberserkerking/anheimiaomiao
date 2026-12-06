//! 自动罗盘（P3）：罗盘箭头颜色识别 + 跟随状态机（本地、可演练）。
//!
//! 箭头指引：按配置颜色在截图里找指引箭头，按「转向/前进/到站/卡住反向脱困」输出动作。
//! 真实移动执行方式日志未写清（按键/点击/步长细节），因此**默认 dryRun 演练**；
//! 真实模式需 `confirm:true` 且仅执行最小动作（转向鼠标 + 前进键），行为待实机确认。

use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// 搜索区域。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionSpec {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// 罗盘配置。
#[derive(Debug, Clone, PartialEq)]
pub struct CompassConfig {
    pub color: [u8; 3],
    pub tolerance: u8,
    pub step_px: i32,
    pub arrival_radius: f32,
    pub angle_tolerance_deg: f32,
    pub stuck_frames: u32,
    pub region: Option<RegionSpec>,
    pub move_key: String,
    pub dry_run: bool,
    /// 前台窗口标题需包含的文本（空/None 表示不限制）；切出时暂停。
    pub focus_title: Option<String>,
    /// 是否显示游戏内 HUD 状态卡。
    pub hud: bool,
}

impl CompassConfig {
    pub fn from_value(value: &Value) -> Result<Self, String> {
        let color = parse_color(
            value
                .get("color")
                .and_then(|item| item.as_str())
                .unwrap_or("#FF3B30"),
        )?;
        let tolerance = value
            .get("tolerance")
            .and_then(|item| item.as_u64())
            .unwrap_or(40)
            .min(255) as u8;
        let step_px = value
            .get("stepPx")
            .and_then(|item| item.as_i64())
            .unwrap_or(80)
            .clamp(4, 800) as i32;
        let arrival_radius = value
            .get("arrivalRadius")
            .and_then(|item| item.as_f64())
            .unwrap_or(60.0)
            .clamp(4.0, 400.0) as f32;
        let angle_tolerance_deg = value
            .get("angleToleranceDeg")
            .and_then(|item| item.as_f64())
            .unwrap_or(15.0)
            .clamp(1.0, 90.0) as f32;
        let stuck_frames = value
            .get("stuckFrames")
            .and_then(|item| item.as_u64())
            .unwrap_or(8)
            .clamp(2, 60) as u32;
        let region = value.get("region").and_then(|item| {
            Some(RegionSpec {
                x: item.get("x")?.as_u64()? as u32,
                y: item.get("y")?.as_u64()? as u32,
                width: item.get("width")?.as_u64()? as u32,
                height: item.get("height")?.as_u64()? as u32,
            })
        });
        let move_key = value
            .get("moveKey")
            .and_then(|item| item.as_str())
            .unwrap_or("W")
            .trim()
            .to_ascii_uppercase();
        let dry_run = value
            .get("dryRun")
            .and_then(|item| item.as_bool())
            .unwrap_or(true);
        let focus_title = value
            .get("focusTitleContains")
            .and_then(|item| item.as_str())
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_owned);
        let hud = value
            .get("hud")
            .and_then(|item| item.as_bool())
            .unwrap_or(true);
        Ok(Self {
            color,
            tolerance,
            step_px,
            arrival_radius,
            angle_tolerance_deg,
            stuck_frames,
            region,
            move_key,
            dry_run,
            focus_title,
            hud,
        })
    }
}

/// 前台窗口标题是否匹配（空 needle 视为不限制，忽略大小写）。
pub fn focus_matches(title: &str, needle: &str) -> bool {
    let needle = needle.trim();
    needle.is_empty() || title.to_lowercase().contains(&needle.to_lowercase())
}

/// 解析 `#RRGGBB` 颜色。
pub fn parse_color(text: &str) -> Result<[u8; 3], String> {
    let trimmed = text.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if hex.len() != 6 || !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Err(format!("颜色必须是 #RRGGBB：{text}"));
    }
    let r = u8::from_str_radix(&hex[0..2], 16).map_err(|_| "颜色解析失败".to_owned())?;
    let g = u8::from_str_radix(&hex[2..4], 16).map_err(|_| "颜色解析失败".to_owned())?;
    let b = u8::from_str_radix(&hex[4..6], 16).map_err(|_| "颜色解析失败".to_owned())?;
    Ok([r, g, b])
}

/// 识别到的箭头。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArrowAim {
    pub dx: f32,
    pub dy: f32,
    pub angle_deg: f32,
    pub distance: f32,
    pub pixels: u32,
}

/// 在截图中按颜色找箭头质心，并以画面中心为原点计算朝向。
pub fn detect_arrow(
    frame: &crate::bmp::DecodedBmp,
    config: &CompassConfig,
) -> Option<ArrowAim> {
    let width = frame.width as i32;
    let height = frame.height as i32;
    if width <= 0 || height <= 0 {
        return None;
    }
    let region = config.region.unwrap_or(RegionSpec {
        x: 0,
        y: 0,
        width: frame.width,
        height: frame.height,
    });
    let x0 = region.x.min(frame.width);
    let y0 = region.y.min(frame.height);
    let x1 = (region.x.saturating_add(region.width)).min(frame.width);
    let y1 = (region.y.saturating_add(region.height)).min(frame.height);
    let mut count = 0u64;
    let mut sum_x = 0.0f64;
    let mut sum_y = 0.0f64;
    for y in y0..y1 {
        for x in x0..x1 {
            let index = ((y as usize) * (frame.width as usize) + (x as usize)) * 4;
            let Some(pixel) = frame.rgba.get(index..index + 3) else {
                continue;
            };
            let close = (pixel[0] as i16 - config.color[0] as i16).abs() <= config.tolerance as i16
                && (pixel[1] as i16 - config.color[1] as i16).abs() <= config.tolerance as i16
                && (pixel[2] as i16 - config.color[2] as i16).abs() <= config.tolerance as i16;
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
    let cx = (sum_x / count as f64) as f32;
    let cy = (sum_y / count as f64) as f32;
    let origin = match config.region {
        Some(region) => (
            region.x as f32 + region.width as f32 / 2.0,
            region.y as f32 + region.height as f32 / 2.0,
        ),
        None => (width as f32 / 2.0, height as f32 / 2.0),
    };
    let dx = cx - origin.0;
    let dy = cy - origin.1;
    let distance = (dx * dx + dy * dy).sqrt();
    let angle_deg = dy.atan2(dx).to_degrees();
    Some(ArrowAim {
        dx,
        dy,
        angle_deg,
        distance,
        pixels: count.min(u32::MAX as u64) as u32,
    })
}

/// 跟随状态机的动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompassAction {
    Search,
    Advance,
    TurnLeft,
    TurnRight,
    Escape,
    Arrived,
    Wait,
}

impl CompassAction {
    pub fn id(self) -> &'static str {
        match self {
            Self::Search => "search",
            Self::Advance => "advance",
            Self::TurnLeft => "turn-left",
            Self::TurnRight => "turn-right",
            Self::Escape => "escape",
            Self::Arrived => "arrived",
            Self::Wait => "wait",
        }
    }
}

/// 跟随控制器（按帧确定性推进，便于单测）。
#[derive(Debug, Clone)]
pub struct CompassController {
    config: CompassConfig,
    best_distance: f32,
    advances_without_progress: u32,
    missing_frames: u32,
    escapes_left: u32,
}

impl CompassController {
    pub fn new(config: CompassConfig) -> Self {
        Self {
            best_distance: f32::MAX,
            advances_without_progress: 0,
            missing_frames: 0,
            escapes_left: 2,
            config,
        }
    }

    /// 推进一步。`aim=None` 表示当前画面没有识别到箭头。
    pub fn step(&mut self, aim: Option<ArrowAim>) -> CompassAction {
        let Some(aim) = aim else {
            self.missing_frames += 1;
            return if self.missing_frames >= 3 {
                CompassAction::Search
            } else {
                CompassAction::Wait
            };
        };
        self.missing_frames = 0;
        if aim.distance <= self.config.arrival_radius {
            return CompassAction::Arrived;
        }
        if aim.distance < self.best_distance - 1.0 {
            self.best_distance = aim.distance;
            self.advances_without_progress = 0;
        } else {
            self.advances_without_progress += 1;
        }
        if self.advances_without_progress >= self.config.stuck_frames && self.escapes_left > 0 {
            self.escapes_left -= 1;
            self.advances_without_progress = 0;
            self.best_distance = f32::MAX;
            return CompassAction::Escape;
        }
        if aim.angle_deg.abs() <= self.config.angle_tolerance_deg {
            CompassAction::Advance
        } else if aim.angle_deg > 0.0 {
            CompassAction::TurnRight
        } else {
            CompassAction::TurnLeft
        }
    }
}

// ---------------------------------------------------------------------------
// 运行状态
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct CompassProgress {
    running: bool,
    dry_run: bool,
    frames: u64,
    found: bool,
    action: String,
    angle: f32,
    distance: f32,
    actions: u64,
    arrived: bool,
    paused: bool,
    error: Option<String>,
}

fn progress_arc() -> &'static Arc<Mutex<CompassProgress>> {
    static SLOT: OnceLock<Arc<Mutex<CompassProgress>>> = OnceLock::new();
    SLOT.get_or_init(|| Arc::new(Mutex::new(CompassProgress::default())))
}

static STOP: AtomicBool = AtomicBool::new(false);

/// `POST /api/compass/start`
pub fn start_handler(request: &crate::Request) -> Value {
    let value = crate::payload(request).unwrap_or(Value::Null);
    let config = match CompassConfig::from_value(&value) {
        Ok(config) => config,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    if !config.dry_run {
        let confirmed = value
            .get("confirm")
            .and_then(|item| item.as_bool())
            .unwrap_or(false);
        if !confirmed {
            return json!({ "ok": false, "error": "真实罗盘移动需要 confirm:true（默认请用演练模式）" });
        }
    }
    {
        let progress = match progress_arc().lock() {
            Ok(progress) => progress,
            Err(_) => return json!({ "ok": false, "error": "罗盘状态锁不可用" }),
        };
        if progress.running {
            return json!({ "ok": false, "error": "自动罗盘已在运行" });
        }
    }
    if let Err(error) = spawn_loop(config.clone()) {
        return json!({ "ok": false, "error": error });
    }
    json!({
        "ok": true,
        "running": true,
        "dryRun": config.dry_run,
        "color": format!("#{:02X}{:02X}{:02X}", config.color[0], config.color[1], config.color[2]),
        "stepPx": config.step_px,
        "arrivalRadius": config.arrival_radius,
    })
}

fn last_config() -> &'static Mutex<Option<CompassConfig>> {
    static SLOT: OnceLock<Mutex<Option<CompassConfig>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

/// 启动罗盘后台循环（start_handler 与热键共用）。
fn spawn_loop(config: CompassConfig) -> Result<(), String> {
    {
        let mut progress = progress_arc().lock().map_err(|_| "罗盘状态锁不可用".to_owned())?;
        if progress.running {
            return Err("自动罗盘已在运行".to_owned());
        }
        *progress = CompassProgress {
            running: true,
            dry_run: config.dry_run,
            ..CompassProgress::default()
        };
    }
    if let Ok(mut last) = last_config().lock() {
        *last = Some(config.clone());
    }
    STOP.store(false, Ordering::SeqCst);
    std::thread::spawn(move || {
        let config = config;
        let mut controller = CompassController::new(config.clone());
        loop {
            if STOP.load(Ordering::SeqCst) {
                break;
            }
            if let Some(needle) = &config.focus_title {
                let focused = match crate::win::foreground_window() {
                    Some(window) => focus_matches(&window.title, needle),
                    None => true,
                };
                if !focused {
                    if let Ok(mut progress) = progress_arc().lock() {
                        progress.paused = true;
                        progress.found = false;
                        progress.action = "paused-focus".to_owned();
                    }
                    if config.hud {
                        let _ = crate::compass_hud::render(true, "paused-focus", 0.0, 0.0);
                    }
                    std::thread::sleep(Duration::from_millis(400));
                    continue;
                }
                if let Ok(mut progress) = progress_arc().lock() {
                    progress.paused = false;
                }
            }
            let action = match crate::capture_frame() {
                Ok(frame) => {
                    let aim = detect_arrow(&frame, &config);
                    let action = controller.step(aim);
                    if let Ok(mut progress) = progress_arc().lock() {
                        progress.frames += 1;
                        progress.found = aim.is_some();
                        progress.angle = aim.map(|item| item.angle_deg).unwrap_or(0.0);
                        progress.distance = aim.map(|item| item.distance).unwrap_or(0.0);
                        progress.action = action.id().to_owned();
                        progress.actions += 1;
                        progress.arrived = action == CompassAction::Arrived;
                        progress.running = action != CompassAction::Arrived;
                    }
                    if config.hud {
                        let _ = crate::compass_hud::render(
                            false,
                            action.id(),
                            aim.map(|item| item.angle_deg).unwrap_or(0.0),
                            aim.map(|item| item.distance).unwrap_or(0.0),
                        );
                    }
                    action
                }
                Err(error) => {
                    if let Ok(mut progress) = progress_arc().lock() {
                        progress.error = Some(error);
                        progress.running = false;
                    }
                    break;
                }
            };
            if action == CompassAction::Arrived {
                break;
            }
            if !config.dry_run {
                let _ = execute_action(&config, action);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        if let Ok(mut progress) = progress_arc().lock() {
            progress.running = false;
        }
        if config.hud {
            let _ = crate::compass_hud::hide();
        }
    });
    Ok(())
}

/// 热键启停：运行中 → 停止；未运行 → 用上次配置启动。
pub fn toggle_from_hotkey() -> Result<bool, String> {
    let running = progress_arc()
        .lock()
        .map(|progress| progress.running)
        .unwrap_or(false);
    if running {
        STOP.store(true, Ordering::SeqCst);
        return Ok(false);
    }
    let config = last_config()
        .lock()
        .ok()
        .and_then(|config| config.clone())
        .ok_or_else(|| "自动罗盘尚未配置：请先在导航页启动一次（颜色/容差会保存）".to_owned())?;
    spawn_loop(config)?;
    Ok(true)
}

fn execute_action(config: &CompassConfig, action: CompassAction) -> Result<(), String> {
    #[cfg(windows)]
    {
        match action {
            CompassAction::Advance => {
                let vk = crate::win::parse_key(&config.move_key)?;
                crate::win::press_key(vk, 60)?;
            }
            CompassAction::TurnLeft | CompassAction::TurnRight => {
                let (x, y) = crate::win::cursor_pos()?;
                let delta = if action == CompassAction::TurnLeft {
                    -config.step_px
                } else {
                    config.step_px
                };
                crate::win::move_to(x + delta, y)?;
            }
            CompassAction::Escape => {
                let vk = crate::win::parse_key(&config.move_key)?;
                crate::win::press_key(vk, 240)?;
            }
            _ => {}
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (config, action);
        Ok(())
    }
}

/// `POST /api/compass/stop`
pub fn stop_handler(_request: &crate::Request) -> Value {
    STOP.store(true, Ordering::SeqCst);
    json!({ "ok": true, "stopping": true })
}

/// `GET /api/compass/status`
pub fn status_handler(_request: &crate::Request) -> Value {
    match progress_arc().lock() {
        Ok(progress) => json!({
            "ok": true,
            "running": progress.running,
            "dryRun": progress.dry_run,
            "frames": progress.frames,
            "found": progress.found,
            "action": progress.action,
            "angle": progress.angle,
            "distance": progress.distance,
            "actions": progress.actions,
            "arrived": progress.arrived,
            "paused": progress.paused,
            "error": progress.error,
        }),
        Err(_) => json!({ "ok": false, "error": "罗盘状态锁不可用" }),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        detect_arrow, parse_color, CompassAction, CompassConfig, CompassController, RegionSpec,
    };
    use crate::bmp::DecodedBmp;

    fn config() -> CompassConfig {
        CompassConfig {
            color: [255, 0, 0],
            tolerance: 10,
            step_px: 80,
            arrival_radius: 40.0,
            angle_tolerance_deg: 15.0,
            stuck_frames: 3,
            region: None,
            move_key: "W".to_owned(),
            dry_run: true,
            focus_title: None,
            hud: false,
        }
    }

    /// 构造纯色帧并在指定矩形区域画红块。
    fn frame_with_blob(
        width: u32,
        height: u32,
        blob: (u32, u32, u32, u32),
    ) -> DecodedBmp {
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        for y in blob.1..blob.1 + blob.3 {
            for x in blob.0..blob.0 + blob.2 {
                let index = ((y * width + x) * 4) as usize;
                rgba[index] = 255;
                rgba[index + 1] = 0;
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

    #[test]
    fn parses_colors() {
        assert_eq!(parse_color("#FF3B30").expect("color"), [255, 59, 48]);
        assert_eq!(parse_color("ff0000").expect("color"), [255, 0, 0]);
        assert!(parse_color("#GG0000").is_err());
        assert!(parse_color("#FFF").is_err());
    }

    #[test]
    fn detects_arrow_direction() {
        let aim = detect_arrow(&frame_with_blob(400, 300, (300, 140, 20, 20)), &config())
            .expect("arrow");
        assert!(aim.dx > 0.0);
        assert!(aim.angle_deg.abs() < 10.0);
        assert!(aim.pixels >= 400);

        let up = detect_arrow(&frame_with_blob(400, 300, (190, 20, 20, 20)), &config())
            .expect("arrow");
        assert!(up.dy < 0.0);
        assert!(up.angle_deg < 0.0);
    }

    #[test]
    fn returns_none_without_matching_color() {
        let frame = frame_with_blob(400, 300, (300, 140, 20, 20));
        let mut other = config();
        other.color = [0, 255, 0];
        assert!(detect_arrow(&frame, &other).is_none());
    }

    #[test]
    fn controller_advances_turns_and_arrives() {
        let mut controller = CompassController::new(config());
        let aligned = super::ArrowAim {
            dx: 0.0,
            dy: -200.0,
            angle_deg: -90.0,
            distance: 200.0,
            pixels: 400,
        };
        // 角度 -90 超出容差 → TurnLeft
        assert_eq!(controller.step(Some(aligned)), CompassAction::TurnLeft);
        let forward = super::ArrowAim {
            dx: 0.0,
            dy: -200.0,
            angle_deg: 0.0,
            distance: 200.0,
            pixels: 400,
        };
        assert_eq!(controller.step(Some(forward)), CompassAction::Advance);
        let close = super::ArrowAim {
            dx: 0.0,
            dy: -20.0,
            angle_deg: 0.0,
            distance: 20.0,
            pixels: 400,
        };
        assert_eq!(controller.step(Some(close)), CompassAction::Arrived);
    }

    #[test]
    fn controller_searches_when_arrow_missing() {
        let mut controller = CompassController::new(config());
        assert_eq!(controller.step(None), CompassAction::Wait);
        assert_eq!(controller.step(None), CompassAction::Wait);
        assert_eq!(controller.step(None), CompassAction::Search);
    }

    #[test]
    fn controller_escapes_after_stuck_frames() {
        let mut controller = CompassController::new(config());
        let aim = super::ArrowAim {
            dx: 0.0,
            dy: -200.0,
            angle_deg: 0.0,
            distance: 200.0,
            pixels: 400,
        };
        assert_eq!(controller.step(Some(aim)), CompassAction::Advance);
        assert_eq!(controller.step(Some(aim)), CompassAction::Advance);
        assert_eq!(controller.step(Some(aim)), CompassAction::Advance);
        assert_eq!(controller.step(Some(aim)), CompassAction::Escape);
    }

    #[test]
    fn focus_title_matching() {
        assert!(super::focus_matches("Diablo IV", "diablo"));
        assert!(!super::focus_matches("浏览器", "Diablo"));
        assert!(super::focus_matches("任意窗口", ""));
    }

    #[test]
    fn config_clamps_and_parses_region() {
        let value = serde_json::json!({
            "color": "#00FF00",
            "tolerance": 999,
            "stepPx": 9999,
            "arrivalRadius": 1,
            "stuckFrames": 1,
            "region": { "x": 10, "y": 20, "width": 300, "height": 200 },
            "dryRun": false
        });
        let parsed = CompassConfig::from_value(&value).expect("parse");
        assert_eq!(parsed.tolerance, 255);
        assert_eq!(parsed.step_px, 800);
        assert_eq!(parsed.arrival_radius, 4.0);
        assert_eq!(parsed.stuck_frames, 2);
        assert_eq!(
            parsed.region,
            Some(RegionSpec {
                x: 10,
                y: 20,
                width: 300,
                height: 200
            })
        );
        assert!(!parsed.dry_run);
    }
}
