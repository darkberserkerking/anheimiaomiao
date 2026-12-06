//! 本机回环桥：把界面操作接到真实能力（抓屏、鼠标、键盘、宏执行）。
//!
//! 安全边界：
//! - 只绑定 `127.0.0.1`，不监听外部地址；
//! - 只接受本机页面来源；写操作必须 `confirm: true`；
//! - 不发起任何外部网络请求。

mod beacon;
mod background_input;
mod capture_protection;
mod clicker;
mod damage_compare_api;
mod damage_hud;
mod anti_censor_api;
mod auto_compass;
mod compass_hud;
mod bmp;
mod json_path;
mod move_path;
mod recorder;
mod red_button;
mod slot_grid;
mod text_input;
mod tooltip_parse;
mod workflow_api;
mod wait_condition;
mod drivers;
#[cfg(windows)]
mod gpu_match;
mod healthbar;
mod helltide;
mod hud_follow;
mod hud_stack;
mod frame_dedupe;
mod hotfix;
mod hotkeys;
mod hud_status_card;
mod macro_scheme;
mod magic_box;
mod map_localize;
mod map_nav_api;
mod map_walk;
#[cfg(windows)]
mod input_driver;
#[cfg(windows)]
mod interception;
#[cfg(windows)]
mod wgc;
mod http;
mod macro_plan;
mod match_template;
mod ocr;
mod paragon_api;
mod paragon_hud;
mod paragon_vision;
#[cfg(windows)]
mod mnn;
#[cfg(windows)]
mod ocr_mnn;
#[cfg(windows)]
mod ocr_win;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod overlay_d3d;
mod pixel_ops;
mod state;
#[cfg(windows)]
mod win;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use anhei_miaomiao_vision::Region;
use http::{Request, Response};
use macro_plan::{Plan, Progress};

/// 默认端口。
pub const DEFAULT_PORT: u16 = 17_890;
/// 请求体上限。
const MAX_BODY: usize = 1 << 20;

/// 共享运行状态。
struct App {
    stop: Arc<AtomicBool>,
    progress: Arc<Mutex<Progress>>,
}

fn main() {
    #[cfg(windows)]
    unsafe {
        // 让坐标与截图都基于物理像素，避免 125%/150% 缩放下覆盖层与点击错位。
        let _ = windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    let port = std::env::var("ANHEI_BRIDGE_PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(DEFAULT_PORT);
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));

    let listener = match TcpListener::bind(addr) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("[bridge] cannot bind {addr}: {error}");
            eprintln!("[bridge] another instance may be running; close it first");
            std::process::exit(1);
        }
    };
    println!("[bridge] listening on http://127.0.0.1:{port}");
    println!("[bridge] root: {}", state::root_dir().display());

    let app = Arc::new(App {
        stop: Arc::new(AtomicBool::new(false)),
        progress: Arc::new(Mutex::new(Progress::default())),
    });

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let app = Arc::clone(&app);
                std::thread::spawn(move || {
                    if let Err(error) = handle(stream, &app) {
                        eprintln!("[bridge] connection failed: {error}");
                    }
                });
            }
            Err(error) => eprintln!("[bridge] accept failed: {error}"),
        }
    }
}

fn handle(mut stream: TcpStream, app: &App) -> std::io::Result<()> {
    let response = match read_request(&mut stream) {
        Ok(Some(request)) => route(&request, app),
        Ok(None) => return Ok(()),
        Err(error) => Response::json(400, &json!({ "ok": false, "error": error })),
    };
    write_response(&mut stream, &response)
}

fn read_request(stream: &mut TcpStream) -> Result<Option<Request>, String> {
    let mut reader = BufReader::new(stream.try_clone().map_err(|error| error.to_string())?);
    let mut request_line = String::new();
    if reader
        .read_line(&mut request_line)
        .map_err(|error| error.to_string())?
        == 0
    {
        return Ok(None);
    }

    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_owned();
    let target = parts.next().unwrap_or("/").to_owned();
    let (path, query) = http::split_target(&target);

    let mut content_length = 0usize;
    let mut origin = None;
    loop {
        let mut line = String::new();
        if reader
            .read_line(&mut line)
            .map_err(|error| error.to_string())?
            == 0
        {
            break;
        }
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            match name.trim().to_ascii_lowercase().as_str() {
                "content-length" => content_length = value.trim().parse().unwrap_or(0),
                "origin" => origin = Some(value.trim().to_owned()),
                _ => {}
            }
        }
    }

    if content_length > MAX_BODY {
        return Err("payload too large".to_owned());
    }

    let mut body = vec![0u8; content_length];
    if !body.is_empty() {
        reader
            .read_exact(&mut body)
            .map_err(|error| error.to_string())?;
    }

    Ok(Some(Request {
        method,
        path,
        query,
        origin,
        body,
    }))
}

fn route(request: &Request, app: &App) -> Response {
    if request.method == "OPTIONS" {
        return Response::empty(204);
    }
    if !http::origin_allowed(request.origin.as_deref()) {
        return Response::json(403, &json!({ "ok": false, "error": "origin not allowed" }));
    }

    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/api/health") => Response::json(200, &health()),
        ("GET", "/api/state") => Response::json(200, &state::snapshot()),
        ("POST", "/api/capture") => Response::json(200, &capture(request)),
        ("GET", "/api/window/capture") => Response::json(200, &window_capture(request)),
        ("GET", "/api/windows") => Response::json(200, &windows()),
        ("GET", "/api/window/rect") => Response::json(200, &window_rect(request)),
        ("POST", "/api/window/focus") => Response::json(200, &window_focus(request)),
        ("GET", "/api/window/foreground") => Response::json(200, &window_foreground()),
        ("POST", "/api/window/topmost") => Response::json(200, &window_topmost(request)),
        ("POST", "/api/window/activate") => Response::json(200, &window_activate(request)),
        ("GET", "/api/shots") => Response::json(200, &shots()),
        ("GET", "/api/shot") => shot(request),
        ("POST", "/api/vision/find") => Response::json(200, &vision_find(request)),
        ("POST", "/api/vision/color") => Response::json(200, &vision_color(request)),
        ("POST", "/api/vision/colors") => Response::json(200, &vision_colors(request)),
        ("POST", "/api/vision/red-buttons") => Response::json(200, &vision_red_buttons(request)),
        ("POST", "/api/vision/slots") => Response::json(200, &slot_grid::slots_handler(request)),
        ("POST", "/api/vision/centroid") => Response::json(200, &vision_centroid(request)),
        ("POST", "/api/vision/ocr") => Response::json(200, &vision_ocr(request)),
        ("POST", "/api/vision/ocr/warmup") => Response::json(200, &vision_ocr_warmup()),
        ("POST", "/api/vision/healthbar") => Response::json(200, &vision_healthbar(request)),
        ("POST", "/api/json/pick") => Response::json(200, &json_pick(request)),
        ("POST", "/api/vision/wait") => Response::json(200, &vision_wait(request)),
        ("GET", "/api/vision/ocr/status") => Response::json(200, &vision_ocr_status()),
        ("POST", "/api/overlay/show") => Response::json(200, &overlay_show(request)),
        ("POST", "/api/overlay/hide") => Response::json(200, &overlay_hide()),
        ("GET", "/api/overlay/status") => Response::json(200, &overlay_status()),
        ("POST", "/api/overlay/draw") => Response::json(200, &overlay_draw(request)),
        ("POST", "/api/overlay/hud") => Response::json(200, &overlay_hud(request)),
        ("POST", "/api/overlay/beacon") => Response::json(200, &overlay_beacon(request)),
        ("POST", "/api/overlay/beacon/hide") => Response::json(200, &overlay_beacon_hide()),
        ("POST", "/api/overlay/follow") => Response::json(200, &overlay_follow(request)),
        ("POST", "/api/overlay/follow/stop") => Response::json(200, &overlay_follow_stop()),
        ("GET", "/api/overlay/follow/status") => Response::json(200, &overlay_follow_status()),
        ("GET", "/api/overlay/beacon/status") => Response::json(200, &overlay_beacon_status()),
        ("POST", "/api/overlay/hud/hide") => Response::json(200, &overlay_hud_hide()),
        ("POST", "/api/overlay/hud/stack") => Response::json(200, &overlay_hud_stack(request)),
        ("POST", "/api/overlay/workflow-card") => Response::json(200, &overlay_workflow_card(request)),
        ("GET", "/api/overlay/workflow-card/status") => Response::json(200, &overlay_workflow_card_status()),
        ("POST", "/api/overlay/hud/yield") => Response::json(200, &overlay_hud_yield(request)),
        ("POST", "/api/hotfix/resolve") => Response::json(200, &hotfix_resolve(request)),
        ("GET", "/api/workflow/list") => Response::json(200, &workflow_api::list_handler(request)),
        ("GET", "/api/workflow/get") => Response::json(200, &workflow_api::get_handler(request)),
        ("POST", "/api/workflow/save") => Response::json(200, &workflow_api::save_handler(request)),
        ("POST", "/api/workflow/delete") => Response::json(200, &workflow_api::delete_handler(request)),
        ("POST", "/api/workflow/validate") => Response::json(200, &workflow_api::validate_handler(request)),
        ("POST", "/api/workflow/dry-run") => Response::json(200, &workflow_api::dry_run_handler(request)),
        ("POST", "/api/workflow/run") => Response::json(200, &workflow_api::run_handler(request)),
        ("POST", "/api/workflow/stop") => Response::json(200, &workflow_api::stop_handler(request)),
        ("GET", "/api/workflow/status") => Response::json(200, &workflow_api::status_handler(request)),
        ("POST", "/api/tool/clicker/start") => Response::json(200, &tool_clicker_start(request)),
        ("POST", "/api/tool/clicker/stop") => Response::json(200, &tool_clicker_stop()),
        ("GET", "/api/tool/clicker/status") => Response::json(200, &tool_clicker_status()),
        ("GET", "/api/hotfix/cache") => Response::json(200, &hotfix_cache(request)),
        ("POST", "/api/overlay/d3d/hide") => Response::json(200, &overlay_d3d_hide()),
        ("GET", "/api/overlay/d3d/status") => Response::json(200, &overlay_d3d_status()),
        ("GET", "/api/input/backends") => Response::json(200, &drivers::status()),
        ("GET", "/api/input/backend") => Response::json(200, &input_driver::status()),
        ("POST", "/api/input/backend") => Response::json(200, &input_backend(request)),
        ("POST", "/api/click") => Response::json(200, &click(request, app)),
        ("POST", "/api/move/path") => Response::json(200, &move_path_handler(request)),
        ("GET", "/api/cursor") => Response::json(200, &cursor_status()),
        ("POST", "/api/move") => Response::json(200, &move_mouse(request)),
        ("POST", "/api/key") => Response::json(200, &press_key(request)),
        ("POST", "/api/input/text") => Response::json(200, &input_text(request)),
        ("POST", "/api/input/background") => Response::json(200, &input_background(request)),
        ("POST", "/api/macro/run") => Response::json(200, &macro_run(request, app)),
        ("POST", "/api/macro/stop") => Response::json(200, &stop_all(app)),
        ("GET", "/api/macro/status") => Response::json(200, &macro_status(app)),
        ("GET", "/api/macro/scheme/list") => Response::json(200, &macro_scheme::list_handler(request)),
        ("GET", "/api/macro/scheme/get") => Response::json(200, &macro_scheme::get_handler(request)),
        ("POST", "/api/macro/scheme/save") => Response::json(200, &macro_scheme::save_handler(request)),
        ("POST", "/api/macro/scheme/delete") => Response::json(200, &macro_scheme::delete_handler(request)),
        ("POST", "/api/macro/scheme/run") => Response::json(200, &macro_scheme::run_handler(request)),
        ("POST", "/api/macro/scheme/stop") => Response::json(200, &macro_scheme::stop_handler(request)),
        ("GET", "/api/macro/scheme/status") => Response::json(200, &macro_scheme::status_handler(request)),
        ("POST", "/api/hotkey/register") => Response::json(200, &hotkeys::register_handler(request)),
        ("POST", "/api/hotkey/unregister") => Response::json(200, &hotkeys::unregister_handler(request)),
        ("GET", "/api/hotkey/list") => Response::json(200, &hotkeys::list_handler(request)),
        ("GET", "/api/anticensor/detect") => Response::json(200, &anti_censor_api::detect_handler(request)),
        ("POST", "/api/anticensor/plan") => Response::json(200, &anti_censor_api::plan_handler(request)),
        ("POST", "/api/anticensor/apply") => Response::json(200, &anti_censor_api::apply_handler(request)),
        ("POST", "/api/anticensor/rollback") => Response::json(200, &anti_censor_api::rollback_handler(request)),
        ("POST", "/api/paragon/auto-calibrate") => Response::json(200, &paragon_vision::auto_calibrate_handler(request)),
        ("GET", "/api/paragon/hud/status") => Response::json(200, &paragon_hud::status()),
        ("POST", "/api/paragon/hud/hide") => Response::json(200, &paragon_hud::hide_handler(request)),
        ("GET", "/api/paragon/calibration") => Response::json(200, &paragon_vision::calibration_get_handler(request)),
        ("POST", "/api/paragon/calibration") => Response::json(200, &paragon_vision::calibration_save_handler(request)),
        ("POST", "/api/paragon/detect") => Response::json(200, &paragon_vision::detect_handler(request)),
        ("POST", "/api/helltide/start") => Response::json(200, &helltide::start_handler(request)),
        ("POST", "/api/helltide/stop") => Response::json(200, &helltide::stop_handler(request)),
        ("GET", "/api/helltide/status") => Response::json(200, &helltide::status_handler(request)),
        ("GET", "/api/paragon/boards") => Response::json(200, &paragon_api::boards_handler(request)),
        ("POST", "/api/paragon/plan") => Response::json(200, &paragon_api::plan_handler(request)),
        ("POST", "/api/paragon/run") => Response::json(200, &paragon_api::run_handler(request)),
        ("POST", "/api/paragon/stop") => Response::json(200, &paragon_api::stop_handler(request)),
        ("GET", "/api/paragon/status") => Response::json(200, &paragon_api::status_handler(request)),
        ("GET", "/api/compass/hud/status") => Response::json(200, &compass_hud::status()),
        ("POST", "/api/compass/hud/hide") => Response::json(200, &compass_hud::hide_handler(request)),
        ("POST", "/api/compass/start") => Response::json(200, &auto_compass::start_handler(request)),
        ("POST", "/api/compass/stop") => Response::json(200, &auto_compass::stop_handler(request)),
        ("GET", "/api/compass/status") => Response::json(200, &auto_compass::status_handler(request)),
        ("POST", "/api/map/localize") => Response::json(200, &map_localize::localize_handler(request)),
        ("POST", "/api/map/nav-walk") => Response::json(200, &map_localize::nav_walk_handler(request)),
        ("POST", "/api/map/nav-walk/stop") => Response::json(200, &map_localize::nav_stop_handler(request)),
        ("GET", "/api/map/nav-walk/status") => Response::json(200, &map_localize::nav_status_handler(request)),
        ("POST", "/api/map/walk") => Response::json(200, &map_walk::walk_handler(request)),
        ("POST", "/api/map/walk/stop") => Response::json(200, &map_walk::stop_handler(request)),
        ("GET", "/api/map/walk/status") => Response::json(200, &map_walk::status_handler(request)),
        ("GET", "/api/map/data") => Response::json(200, &map_nav_api::data_handler(request)),
        ("GET", "/api/map/search") => Response::json(200, &map_nav_api::search_handler(request)),
        ("GET", "/api/map/route") => Response::json(200, &map_nav_api::route_handler(request)),
        ("POST", "/api/map/path") => Response::json(200, &map_nav_api::path_handler(request)),
        ("GET", "/api/magicbox/features") => Response::json(200, &magic_box::features_handler(request)),
        ("POST", "/api/magicbox/transmute/start") => Response::json(200, &magic_box::start_handler(request)),
        ("POST", "/api/magicbox/transmute/stop") => Response::json(200, &magic_box::stop_handler(request)),
        ("GET", "/api/magicbox/transmute/status") => Response::json(200, &magic_box::status_handler(request)),
        ("POST", "/api/damage/parse-tooltip") => Response::json(200, &tooltip_parse::parse_tooltip_handler(request)),
        ("POST", "/api/damage/hud/show") => Response::json(200, &damage_hud::show_handler(request)),
        ("POST", "/api/damage/hud/hide") => Response::json(200, &damage_hud::hide_handler(request)),
        ("GET", "/api/damage/hud/status") => Response::json(200, &damage_hud::status()),
        ("POST", "/api/damage/compare") => Response::json(200, &damage_compare_api::compare_handler(request)),
        ("GET", "/api/damage/catalog") => Response::json(200, &damage_compare_api::catalog_handler(request)),
        ("GET", "/api/damage/history") => Response::json(200, &damage_compare_api::history_handler(request)),
        ("POST", "/api/damage/clear") => Response::json(200, &damage_compare_api::clear_handler(request)),
        ("POST", "/api/record/start") => Response::json(200, &recorder::start_handler(request)),
        ("POST", "/api/record/stop") => Response::json(200, &recorder::stop_handler(request)),
        ("GET", "/api/record/status") => Response::json(200, &recorder::status_handler(request)),
        ("POST", "/api/record/export") => Response::json(200, &recorder::export_handler(request)),
        ("POST", "/api/record/save") => Response::json(200, &recorder::save_handler(request)),
        ("POST", "/api/record/clear") => Response::json(200, &recorder::clear_handler(request)),
        _ => Response::json(404, &json!({ "ok": false, "error": "not found" })),
    }
}

fn health() -> Value {
    #[cfg(windows)]
    let screen = {
        let (width, height) = win::screen_size();
        json!({ "width": width, "height": height })
    };
    #[cfg(not(windows))]
    let screen = json!({ "width": 0, "height": 0 });

    json!({
        "ok": true,
        "platform": std::env::consts::OS,
        "capture": cfg!(windows),
        "input": cfg!(windows),
        "screen": screen,
        "root": state::root_dir().display().to_string(),
        "version": env!("CARGO_PKG_VERSION"),
    })
}

/// 解析可选的搜索区域：缺省表示整帧。
fn vision_region(value: &Value) -> Result<Option<Region>, String> {
    let Some(region) = value.get("region") else {
        return Ok(None);
    };
    if region.is_null() {
        return Ok(None);
    }
    let number = |key: &str| -> Result<u64, String> {
        region
            .get(key)
            .and_then(|item| item.as_u64())
            .ok_or_else(|| format!("region.{key} 缺失或不是非负整数"))
    };
    let x = number("x")?;
    let y = number("y")?;
    let width = number("width")?;
    let height = number("height")?;
    if width == 0 || height == 0 {
        return Err("region 宽高必须大于 0".to_owned());
    }
    if x > 16_384 || y > 16_384 || width > 16_384 || height > 16_384 {
        return Err("region 超出允许范围（≤16384）".to_owned());
    }
    Ok(Some(Region::new(x as u32, y as u32, width as u32, height as u32)))
}

/// 抓取整屏并解码为内存帧；失败信息可直接回给界面。
/// 按请求里的 `engine` 选择抓屏方式：默认 GDI 全屏，`wgc` 按 `title` 抓窗口。
#[cfg(windows)]
fn capture_frame_for(value: &serde_json::Value) -> Result<bmp::DecodedBmp, String> {
    let engine = value
        .get("engine")
        .and_then(|item| item.as_str())
        .unwrap_or("gdi")
        .to_ascii_lowercase();
    if engine == "wgc" {
        let title = value
            .get("title")
            .and_then(|item| item.as_str())
            .unwrap_or("")
            .trim();
        if title.is_empty() {
            return Err("engine=wgc 时必须提供 title".to_owned());
        }
        let frame = wgc::capture_window(title)?;
        return Ok(bmp::DecodedBmp {
            width: frame.width,
            height: frame.height,
            rgba: frame.rgba,
        });
    }
    if engine != "gdi" {
        return Err(format!("未知 engine：{engine}（只支持 gdi/wgc）"));
    }
    capture_frame()
}
#[cfg(windows)]
fn capture_frame() -> Result<bmp::DecodedBmp, String> {
    let shot = win::capture_screen()?;
    let bytes = std::fs::read(&shot.path).map_err(|error| format!("读取截图失败：{error}"))?;
    bmp::decode(&bytes)
}

/// 截屏模板匹配：`{template, threshold?, region?}` → 命中坐标与置信度。
fn vision_find(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let name = value
        .get("template")
        .and_then(|item| item.as_str())
        .unwrap_or("")
        .to_owned();
    let threshold = value
        .get("threshold")
        .and_then(|item| item.as_f64())
        .unwrap_or(0.8) as f32;
    let region = match vision_region(&value) {
        Ok(region) => region,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let root = state::root_dir();
    let template_file = match match_template::template_path(&root, &name) {
        Ok(path) => path,
        Err(error) => return json!({ "ok": false, "error": error }),
    };

    #[cfg(windows)]
    {
        let backend = value
            .get("backend")
            .and_then(|item| item.as_str())
            .unwrap_or("auto")
            .to_ascii_lowercase();
        if backend != "cpu" && backend != "gpu" && backend != "auto" {
            return json!({ "ok": false, "error": "backend 只支持 auto/cpu/gpu" });
        }
        let frame = match capture_frame_for(&value) {
            Ok(frame) => frame,
            Err(error) => return json!({ "ok": false, "error": error }),
        };
        let template_bytes = match std::fs::read(&template_file) {
            Ok(bytes) => bytes,
            Err(error) => return json!({ "ok": false, "error": format!("读取模板失败：{error}") }),
        };
        if template_bytes.len() > 8 * 1024 * 1024 {
            return json!({ "ok": false, "error": "模板文件超过 8MiB" });
        }
        let template = match bmp::decode(&template_bytes) {
            Ok(template) => template,
            Err(error) => return json!({ "ok": false, "error": format!("模板解码失败：{error}") }),
        };
        let frame_size = json!({ "width": frame.width, "height": frame.height });
        let rect = region.unwrap_or_else(|| Region::full(frame.width, frame.height));

        // 优先 GPU（复刻原版 template_gpu）；auto 时按计算量选择，失败回退 CPU。
        let want_gpu = backend == "gpu"
            || (backend == "auto"
                && gpu_match::should_use_gpu(
                    &frame,
                    &template,
                    (rect.x, rect.y, rect.width, rect.height),
                ));
        let mut gpu_error: Option<String> = None;
        if want_gpu {
            match gpu_match::find(
                &frame,
                &template,
                (rect.x, rect.y, rect.width, rect.height),
                threshold,
            ) {
                Ok(Some(hit)) => {
                    return json!({
                        "ok": true,
                        "found": true,
                        "x": hit.x,
                        "y": hit.y,
                        "width": template.width as f32,
                        "height": template.height as f32,
                        "confidence": hit.score,
                        "template": name,
                        "frame": frame_size,
                        "backend": "gpu",
                    })
                }
                Ok(None) => {
                    return json!({
                        "ok": true,
                        "found": false,
                        "x": 0,
                        "y": 0,
                        "confidence": 0.0,
                        "template": name,
                        "frame": frame_size,
                        "backend": "gpu",
                    })
                }
                Err(error) => {
                    if backend == "gpu" {
                        return json!({ "ok": false, "error": error });
                    }
                    gpu_error = Some(error);
                }
            }
        }

        let multi_scale = value
            .get("multiScale")
            .and_then(|item| item.as_bool())
            .unwrap_or(true);
        match match_template::find_ex(&frame, &template, region, threshold, multi_scale) {
            Ok(outcome) => {
                let hit = outcome.found.as_ref();
                json!({
                    "ok": true,
                    "found": hit.is_some(),
                    "x": hit.map(|found| found.x).unwrap_or(0.0),
                    "y": hit.map(|found| found.y).unwrap_or(0.0),
                    "centerX": hit.map(|found| found.x).unwrap_or(0.0),
                    "centerY": hit.map(|found| found.y).unwrap_or(0.0),
                    "width": hit.map(|found| found.width).unwrap_or(0.0),
                    "height": hit.map(|found| found.height).unwrap_or(0.0),
                    "matchWidth": hit.map(|found| found.width).unwrap_or(0.0),
                    "matchHeight": hit.map(|found| found.height).unwrap_or(0.0),
                    "confidence": hit.map(|found| found.confidence).unwrap_or(0.0),
                    "maxScore": outcome.best_score,
                    "scale": outcome.scale,
                    "algorithm": outcome.algorithm,
                    "multiScale": multi_scale,
                    "template": name,
                    "frame": frame_size,
                    "backend": "cpu",
                    "fallback": gpu_error,
                })
            }
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (template_file, region, threshold);
        json!({ "ok": false, "error": "vision only supports Windows" })
    }
}
/// 取色：`{x, y}` → 该像素 RGBA。
/// 多点取色：`{points: [[x,y], ...] 或 [{x,y}, ...]}`，最多 64 点。
fn vision_colors(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let points = match value.get("points").and_then(|item| item.as_array()) {
        Some(points) => points,
        None => return json!({ "ok": false, "error": "缺少 points 数组" }),
    };
    if points.is_empty() || points.len() > 64 {
        return json!({ "ok": false, "error": "points 数量必须在 1..64" });
    }
    let mut parsed: Vec<(u32, u32)> = Vec::with_capacity(points.len());
    for point in points {
        let (x, y) = match point {
            serde_json::Value::Array(items) if items.len() >= 2 => (
                items[0].as_u64(),
                items[1].as_u64(),
            ),
            serde_json::Value::Object(_) => (
                point.get("x").and_then(|item| item.as_u64()),
                point.get("y").and_then(|item| item.as_u64()),
            ),
            _ => (None, None),
        };
        match (x, y) {
            (Some(x), Some(y)) if x <= 16_384 && y <= 16_384 => parsed.push((x as u32, y as u32)),
            _ => return json!({ "ok": false, "error": "每个点需要非负整数 x/y（≤16384）" }),
        }
    }

    #[cfg(windows)]
    {
        let frame = match capture_frame_for(&value) {
            Ok(frame) => frame,
            Err(error) => return json!({ "ok": false, "error": error }),
        };
        let mut colors = Vec::with_capacity(parsed.len());
        for (x, y) in &parsed {
            match pixel_ops::color_at(&frame, *x, *y) {
                Ok(rgba) => colors.push(json!({
                    "x": x, "y": y, "r": rgba[0], "g": rgba[1], "b": rgba[2], "a": rgba[3]
                })),
                Err(error) => return json!({ "ok": false, "error": error }),
            }
        }
        json!({
            "ok": true,
            "count": colors.len(),
            "colors": colors,
            "frame": { "width": frame.width, "height": frame.height },
        })
    }
    #[cfg(not(windows))]
    {
        let _ = parsed;
        json!({ "ok": false, "error": "vision only supports Windows" })
    }
}

/// 检测红色按钮：`{region?, minArea?, maxSize?, maxCount?, minRed?, redDominance?}`。
fn vision_red_buttons(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let region = match vision_region(&value) {
        Ok(region) => region,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let options = red_button::RedButtonOptions {
        min_area: value
            .get("minArea")
            .and_then(|item| item.as_u64())
            .unwrap_or(60)
            .clamp(4, 100_000) as u32,
        max_size: value
            .get("maxSize")
            .and_then(|item| item.as_u64())
            .unwrap_or(600)
            .clamp(8, 4096) as u32,
        max_count: value
            .get("maxCount")
            .and_then(|item| item.as_u64())
            .unwrap_or(16)
            .clamp(1, 64) as usize,
        min_red: value
            .get("minRed")
            .and_then(|item| item.as_u64())
            .unwrap_or(120)
            .clamp(0, 255) as u8,
        red_dominance: value
            .get("redDominance")
            .and_then(|item| item.as_u64())
            .unwrap_or(50)
            .clamp(0, 255) as i32,
    };

    #[cfg(windows)]
    {
        let frame = match capture_frame_for(&value) {
            Ok(frame) => frame,
            Err(error) => return json!({ "ok": false, "error": error }),
        };
        let cropped = match region {
            Some(region) => match ocr::crop(&frame, region) {
                Ok(cropped) => cropped,
                Err(error) => return json!({ "ok": false, "error": error }),
            },
            None => frame.clone(),
        };
        let buttons = red_button::detect(&cropped.rgba, cropped.width, cropped.height, &options);
        json!({
            "ok": true,
            "count": buttons.len(),
            "buttons": buttons.iter().map(|button| json!({
                "x": button.x,
                "y": button.y,
                "width": button.width,
                "height": button.height,
                "centerX": button.center_x,
                "centerY": button.center_y,
                "pixels": button.pixels,
                "fillRatio": button.fill_ratio,
            })).collect::<Vec<_>>(),
            "region": region.map(|region| json!({
                "x": region.x, "y": region.y, "width": region.width, "height": region.height
            })).unwrap_or(Value::Null),
            "image": { "width": cropped.width, "height": cropped.height },
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (region, options);
        json!({ "ok": false, "error": "vision only supports Windows" })
    }
}

fn vision_color(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let number = |key: &str| -> Result<u32, String> {
        value
            .get(key)
            .and_then(|item| item.as_u64())
            .map(|item| item as u32)
            .ok_or_else(|| format!("{key} 缺失或不是非负整数"))
    };
    let (x, y) = match (number("x"), number("y")) {
        (Ok(x), Ok(y)) => (x, y),
        (Err(error), _) | (_, Err(error)) => return json!({ "ok": false, "error": error }),
    };
    if x > 16_384 || y > 16_384 {
        return json!({ "ok": false, "error": "坐标超出允许范围（≤16384）" });
    }

    #[cfg(windows)]
    {
        let frame = match capture_frame_for(&value) {
            Ok(frame) => frame,
            Err(error) => return json!({ "ok": false, "error": error }),
        };
        let frame_size = json!({ "width": frame.width, "height": frame.height });
        match pixel_ops::color_at(&frame, x, y) {
            Ok(rgba) => json!({
                "ok": true,
                "x": x,
                "y": y,
                "r": rgba[0],
                "g": rgba[1],
                "b": rgba[2],
                "a": rgba[3],
                "frame": frame_size,
            }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y);
        json!({ "ok": false, "error": "vision only supports Windows" })
    }
}

/// 区域质心：`{region, color:[r,g,b], tolerance?}` → 命中像素质心与数量。
fn vision_centroid(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let region = match vision_region(&value) {
        Ok(Some(region)) => region,
        Ok(None) => return json!({ "ok": false, "error": "缺少 region" }),
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let color = match value.get("color").and_then(|item| item.as_array()) {
        Some(items) if items.len() == 3 => {
            let mut channels = [0u8; 3];
            for (index, item) in items.iter().enumerate() {
                match item.as_u64() {
                    Some(channel) if channel <= 255 => channels[index] = channel as u8,
                    _ => return json!({ "ok": false, "error": "color 必须是 0~255 的三个整数" }),
                }
            }
            channels
        }
        _ => return json!({ "ok": false, "error": "color 必须是 0~255 的三个整数" }),
    };
    let tolerance = value
        .get("tolerance")
        .and_then(|item| item.as_u64())
        .unwrap_or(0)
        .min(255) as u8;

    #[cfg(windows)]
    {
        let frame = match capture_frame_for(&value) {
            Ok(frame) => frame,
            Err(error) => return json!({ "ok": false, "error": error }),
        };
        let frame_size = json!({ "width": frame.width, "height": frame.height });
        match pixel_ops::centroid(&frame, region, color, tolerance) {
            Ok(Some((x, y, hits))) => json!({
                "ok": true,
                "found": true,
                "x": x,
                "y": y,
                "hits": hits,
                "color": color,
                "tolerance": tolerance,
                "frame": frame_size,
            }),
            Ok(None) => json!({
                "ok": true,
                "found": false,
                "hits": 0,
                "color": color,
                "tolerance": tolerance,
                "frame": frame_size,
            }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (region, color, tolerance);
        json!({ "ok": false, "error": "vision only supports Windows" })
    }
}

/// OCR：`{region?, language?, timeoutMs?}` → 文字与行/词坐标。
fn vision_ocr(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let region = match vision_region(&value) {
        Ok(region) => region,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let language = value
        .get("language")
        .and_then(|item| item.as_str())
        .unwrap_or("zh-Hans-CN")
        .to_owned();
    if language.len() > 32 {
        return json!({ "ok": false, "error": "language 过长" });
    }
    let timeout_ms = value
        .get("timeoutMs")
        .and_then(|item| item.as_u64())
        .unwrap_or(15_000)
        .clamp(1_000, 60_000);
    let _ = timeout_ms;

    #[cfg(windows)]
    {
        let frame = match capture_frame_for(&value) {
            Ok(frame) => frame,
            Err(error) => return json!({ "ok": false, "error": error }),
        };
        let root = state::root_dir();
        let ocr_engine = value
            .get("ocrEngine")
            .and_then(|item| item.as_str())
            .unwrap_or("windows")
            .to_owned();
        match ocr::recognize(&root, &frame, region, &language, &ocr_engine) {
            Ok(result) => result,
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (region, language);
        json!({ "ok": false, "error": "ocr only supports Windows" })
    }
}

fn overlay_show(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let text = value
        .get("text")
        .and_then(|item| item.as_str())
        .unwrap_or("暗黑喵喵")
        .to_owned();
    let number = |key: &str, fallback: i64| value.get(key).and_then(|item| item.as_i64()).unwrap_or(fallback);
    let x = number("x", 100).clamp(-8192, 16384) as i32;
    let y = number("y", 100).clamp(-8192, 16384) as i32;
    let width = number("width", 420).clamp(80, 4096) as i32;
    let height = number("height", 36).clamp(24, 2160) as i32;
    let alpha = value
        .get("alpha")
        .and_then(|item| item.as_u64())
        .unwrap_or(220)
        .min(255) as u8;

    #[cfg(windows)]
    {
        match overlay::show(&text, x, y, width, height, alpha) {
            Ok(()) => overlay::status(),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (text, x, y, width, height, alpha);
        json!({ "ok": false, "error": "overlay only supports Windows" })
    }
}

fn overlay_hide() -> Value {
    #[cfg(windows)]
    {
        match overlay::hide() {
            Ok(()) => overlay::status(),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        json!({ "ok": false, "error": "overlay only supports Windows" })
    }
}

fn overlay_status() -> Value {
    #[cfg(windows)]
    {
        overlay::status()
    }
    #[cfg(not(windows))]
    {
        json!({ "ok": false, "error": "overlay only supports Windows" })
    }
}

/// OCR 预热：Windows 引擎 + MNN（模型齐全时）各跑一次。
fn vision_ocr_warmup() -> Value {
    let root = state::root_dir();
    ocr::warmup(&root)
}

/// OCR 后端状态：MNN 目录是否齐全、Windows OCR 是否可用。
fn vision_ocr_status() -> Value {
    let root = state::root_dir();
    let configured = mnn::model_dir(&root);
    let missing = mnn::missing_files(&configured);

    json!({
        "ok": true,
        "mnn": {
            "dir": configured.display().to_string(),
            "available": missing.is_empty(),
            "missing": missing,
        },
        "warmed": ocr::is_warmed(),
        "windows": { "available": cfg!(windows) },
        "default": "windows",
        "engines": ["windows", "mnn", "auto"],
    })
}

/// D3D 绘制：`{x,y,width,height,shapes:[...],fallbackToGdi?}`。
fn overlay_draw(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let shapes = match overlay_d3d::parse_shapes(value.get("shapes").unwrap_or(&Value::Null)) {
        Ok(shapes) => shapes,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let number = |key: &str, fallback: i64| {
        value
            .get(key)
            .and_then(|item| item.as_i64())
            .unwrap_or(fallback)
    };
    let x = number("x", 0).clamp(-8192, 16384) as i32;
    let y = number("y", 0).clamp(-8192, 16384) as i32;
    let width = number("width", 800).clamp(16, 4096) as u32;
    let height = number("height", 600).clamp(16, 2160) as u32;
    let fallback_to_gdi = value
        .get("fallbackToGdi")
        .and_then(|item| item.as_bool())
        .unwrap_or(true);
    let hide_from_capture = value
        .get("hideFromCapture")
        .and_then(|item| item.as_bool())
        .unwrap_or(false);

    #[cfg(windows)]
    {
        match overlay_d3d::draw(x, y, width, height, &shapes) {
            Ok(()) => {
                let mut response = json!({
                    "ok": true,
                    "backend": "d3d",
                    "width": width,
                    "height": height,
                    "shapes": shapes.len(),
                    "presented": !overlay_d3d::last_frame_skipped(),
                });
                match overlay_d3d::apply_capture_policy(hide_from_capture) {
                    Ok(()) => response["captureProtected"] = json!(hide_from_capture),
                    Err(error) => response["captureError"] = json!(error),
                }
                response
            }
            Err(error) => {
                if !fallback_to_gdi {
                    return json!({ "ok": false, "error": error });
                }
                let summary = format!("D3D 绘制不可用：{error}");
                match overlay::show(&summary, x, y, width as i32, height.min(48) as i32, 220) {
                    Ok(()) => {
                        let capture = overlay::set_capture_excluded(hide_from_capture);
                        json!({
                            "ok": true,
                            "backend": "gdi",
                            "fallback": error,
                            "width": width,
                            "height": height,
                            "shapes": shapes.len(),
                            "captureProtected": capture.is_ok() && hide_from_capture,
                            "captureError": capture.err(),
                        })
                    }
                    Err(gdi_error) => json!({ "ok": false, "error": format!("{error}；GDI 回退也失败：{gdi_error}") }),
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y, width, height, fallback_to_gdi);
        json!({ "ok": false, "error": "overlay draw only supports Windows" })
    }
}

#[cfg(windows)]
struct FollowRuntime {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    last_action: std::sync::Arc<std::sync::Mutex<String>>,
    title: String,
}

#[cfg(windows)]
fn follow_slot() -> &'static std::sync::Mutex<Option<FollowRuntime>> {
    static SLOT: std::sync::OnceLock<std::sync::Mutex<Option<FollowRuntime>>> =
        std::sync::OnceLock::new();
    SLOT.get_or_init(|| std::sync::Mutex::new(None))
}

/// 开始 HUD 跟随窗口：`{title, dx?, dy?, hideWhenUnfocused?}`。
fn overlay_follow(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let title = value
        .get("title")
        .and_then(|item| item.as_str())
        .unwrap_or("")
        .trim()
        .to_owned();
    if title.is_empty() || title.len() > 256 {
        return json!({ "ok": false, "error": "title 必填且不超过 256 字符" });
    }
    let number = |key: &str| {
        value
            .get(key)
            .and_then(|item| item.as_i64())
            .unwrap_or(0)
            .clamp(-8192, 8192) as i32
    };
    let dx = number("dx");
    let dy = number("dy");
    let hide_when_unfocused = value
        .get("hideWhenUnfocused")
        .and_then(|item| item.as_bool())
        .unwrap_or(true);

    #[cfg(windows)]
    {
        if let Ok(mut guard) = follow_slot().lock() {
            if let Some(previous) = guard.take() {
                previous.stop.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let last_action = std::sync::Arc::new(std::sync::Mutex::new("starting".to_owned()));
        let mut tracker = hud_follow::FollowTracker::new(hud_follow::FollowTarget {
            title: title.clone(),
            dx,
            dy,
            hide_when_unfocused,
        });
        // 覆盖层已有绘制内容时，跟随首拍不应再走一次 Show。
        if let Some(position) = overlay_d3d::frame_position() {
            tracker.mark_visible(Some(position));
        }
        let stop_thread = std::sync::Arc::clone(&stop);
        let last_thread = std::sync::Arc::clone(&last_action);
        let target_title = title.clone();
        std::thread::spawn(move || {
            let mut tracker = tracker;
            loop {
                if stop_thread.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }
                let rect = win::window_rect(&target_title).ok();
                let foreground = win::foreground_window().map(|window| window.title);
                let action = tracker.update(rect, foreground.as_deref());
                let label = match action {
                    hud_follow::FollowAction::None => None,
                    hud_follow::FollowAction::Hide => {
                        let _ = overlay::hide();
                        Some("hide".to_owned())
                    }
                    hud_follow::FollowAction::Move(x, y) | hud_follow::FollowAction::Show(x, y) => {
                        let _ = overlay_d3d::reposition(x, y);
                        Some(format!("move:{x},{y}"))
                    }
                };
                if let Some(label) = label {
                    if let Ok(mut current) = last_thread.lock() {
                        *current = label;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        });
        if let Ok(mut guard) = follow_slot().lock() {
            *guard = Some(FollowRuntime {
                stop,
                last_action,
                title: title.clone(),
            });
        }
        json!({
            "ok": true,
            "active": true,
            "title": title,
            "dx": dx,
            "dy": dy,
            "hideWhenUnfocused": hide_when_unfocused,
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (title, dx, dy, hide_when_unfocused);
        json!({ "ok": false, "error": "overlay follow only supports Windows" })
    }
}

fn overlay_follow_stop() -> Value {
    #[cfg(windows)]
    {
        if let Ok(mut guard) = follow_slot().lock() {
            if let Some(previous) = guard.take() {
                previous.stop.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }
        json!({ "ok": true, "active": false })
    }
    #[cfg(not(windows))]
    {
        json!({ "ok": false, "error": "overlay follow only supports Windows" })
    }
}

fn overlay_follow_status() -> Value {
    #[cfg(windows)]
    {
        let (active, title, last_action) = match follow_slot().lock() {
            Ok(guard) => match guard.as_ref() {
                Some(runtime) => (
                    true,
                    json!(runtime.title),
                    json!(runtime
                        .last_action
                        .lock()
                        .map(|value| value.clone())
                        .unwrap_or_default()),
                ),
                None => (false, Value::Null, Value::Null),
            },
            Err(_) => (false, Value::Null, Value::Null),
        };
        let frame = match overlay_d3d::frame_position() {
            Some((x, y)) => json!({ "x": x, "y": y }),
            None => Value::Null,
        };
        json!({
            "ok": true,
            "active": active,
            "title": title,
            "lastAction": last_action,
            "framePosition": frame,
        })
    }
    #[cfg(not(windows))]
    {
        json!({ "ok": false, "error": "overlay follow only supports Windows" })
    }
}

#[cfg(windows)]
struct StackRuntime {
    animator: hud_stack::StackAnimator,
    x: i32,
    y: i32,
    hide_from_capture: bool,
}

#[cfg(windows)]
fn stack_slot() -> &'static std::sync::Mutex<Option<StackRuntime>> {
    static SLOT: std::sync::OnceLock<std::sync::Mutex<Option<StackRuntime>>> =
        std::sync::OnceLock::new();
    SLOT.get_or_init(|| std::sync::Mutex::new(None))
}

/// HUD 胶囊堆叠：`{items:[{id?,text,detail?,progress?}], x?, y?, width?, height?, spacing?,
/// enterMs?, exitMs?, hideFromCapture?}`；同步播放入场/退场动画后停在最终帧。
fn overlay_hud_stack(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let items = value
        .get("items")
        .and_then(|item| item.as_array())
        .cloned()
        .unwrap_or_default();
    if items.is_empty() {
        return json!({ "ok": false, "error": "items 不能为空" });
    }
    if items.len() > 8 {
        return json!({ "ok": false, "error": "items 最多 8 条" });
    }
    let mut inputs = Vec::with_capacity(items.len());
    for item in &items {
        let text: String = item
            .get("text")
            .and_then(|entry| entry.as_str())
            .map(str::trim)
            .unwrap_or("")
            .chars()
            .take(120)
            .collect();
        if text.is_empty() {
            return json!({ "ok": false, "error": "每条胶囊都需要 text" });
        }
        let id = item
            .get("id")
            .and_then(|entry| entry.as_str())
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .unwrap_or(&text)
            .to_owned();
        let detail: String = item
            .get("detail")
            .and_then(|entry| entry.as_str())
            .unwrap_or("")
            .chars()
            .take(160)
            .collect();
        let progress = item
            .get("progress")
            .and_then(|entry| entry.as_f64())
            .map(|entry| (entry as f32).clamp(0.0, 1.0));
        let mut capsule = hud_stack::CapsuleInput::new(id, text);
        capsule.detail = detail;
        capsule.progress = progress;
        inputs.push(capsule);
    }
    let number = |key: &str, fallback: i64| {
        value
            .get(key)
            .and_then(|item| item.as_i64())
            .unwrap_or(fallback)
    };
    let x = number("x", 24).clamp(-8192, 16384) as i32;
    let y = number("y", 24).clamp(-8192, 16384) as i32;
    let width = number("width", 360).clamp(240, 1000) as u32;
    let height = number("height", 72).clamp(56, 200) as u32;
    let spacing = number("spacing", 8).clamp(0, 64) as i32;
    let enter_ms = number("enterMs", 120).clamp(0, 1000) as u64;
    let exit_ms = number("exitMs", 100).clamp(0, 1000) as u64;
    let hide_from_capture = value
        .get("hideFromCapture")
        .and_then(|item| item.as_bool())
        .unwrap_or(false);
    let geometry = hud_stack::StackGeometry {
        capsule_width: width,
        capsule_height: height,
        spacing,
        slide_px: 12,
    };

    #[cfg(windows)]
    {
        let animator = hud_stack::StackAnimator::new(geometry, enter_ms.max(1), exit_ms.max(1));
        {
            let mut guard = match stack_slot().lock() {
                Ok(guard) => guard,
                Err(_) => return json!({ "ok": false, "error": "HUD 堆叠锁不可用" }),
            };
            match guard.as_mut() {
                Some(runtime) => {
                    runtime.x = x;
                    runtime.y = y;
                    runtime.hide_from_capture = hide_from_capture;
                    runtime.animator.set_items(inputs);
                }
                None => {
                    let mut animator = animator;
                    animator.set_items(inputs);
                    *guard = Some(StackRuntime {
                        animator,
                        x,
                        y,
                        hide_from_capture,
                    });
                }
            }
        }
        let mut rendered = 0usize;
        let mut last_size = (width, 0u32);
        let mut draw_error = None;
        let mut last_animating = false;
        for _ in 0..60 {
            let (frames, geometry, x, y, hide) = {
                let guard = match stack_slot().lock() {
                    Ok(guard) => guard,
                    Err(_) => return json!({ "ok": false, "error": "HUD 堆叠锁不可用" }),
                };
                let Some(runtime) = guard.as_ref() else {
                    return json!({ "ok": false, "error": "HUD 堆叠未初始化" });
                };
                (
                    runtime.animator.frames(),
                    runtime.animator.geometry(),
                    runtime.x,
                    runtime.y,
                    runtime.hide_from_capture,
                )
            };
            if frames.is_empty() {
                break;
            }
            let capsules: Vec<overlay_d3d::StackCapsule> = frames
                .iter()
                .map(|frame| overlay_d3d::StackCapsule {
                    text: frame.text.clone(),
                    detail: frame.detail.clone(),
                    progress: frame.progress,
                    top: hud_stack::stack_offset(frame.index, &geometry) + frame.offset_y,
                    alpha: frame.alpha,
                })
                .collect();
            match overlay_d3d::draw_hud_stack(
                &capsules,
                x,
                y,
                geometry.capsule_width,
                geometry.capsule_height,
                geometry.spacing,
            ) {
                Ok(size) => {
                    last_size = size;
                    rendered = frames.len();
                    let _ = overlay_d3d::apply_capture_policy(hide);
                }
                Err(error) => {
                    draw_error = Some(error);
                    break;
                }
            }
            let animating = match stack_slot().lock() {
                Ok(mut guard) => match guard.as_mut() {
                    Some(runtime) => {
                        runtime.animator.tick(16);
                        runtime.animator.animating()
                    }
                    None => false,
                },
                Err(_) => false,
            };
            last_animating = animating;
            if !animating {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
        if let Some(error) = draw_error {
            return json!({ "ok": false, "error": error });
        }
        // 动画结束后按最终状态再呈现一次，避免退场中的胶囊残留在屏幕上。
        {
            let snapshot = match stack_slot().lock() {
                Ok(guard) => guard.as_ref().map(|runtime| {
                    (
                        runtime.animator.frames(),
                        runtime.animator.geometry(),
                        runtime.x,
                        runtime.y,
                        runtime.hide_from_capture,
                    )
                }),
                Err(_) => None,
            };
            if let Some((frames, geometry, x, y, hide)) = snapshot {
                if frames.is_empty() {
                    let _ = overlay::hide();
                    rendered = 0;
                    last_size = (last_size.0, 0);
                } else {
                    let capsules: Vec<overlay_d3d::StackCapsule> = frames
                        .iter()
                        .map(|frame| overlay_d3d::StackCapsule {
                            text: frame.text.clone(),
                            detail: frame.detail.clone(),
                            progress: frame.progress,
                            top: hud_stack::stack_offset(frame.index, &geometry) + frame.offset_y,
                            alpha: frame.alpha,
                        })
                        .collect();
                    if let Ok(size) = overlay_d3d::draw_hud_stack(
                        &capsules,
                        x,
                        y,
                        geometry.capsule_width,
                        geometry.capsule_height,
                        geometry.spacing,
                    ) {
                        last_size = size;
                        rendered = frames.len();
                        let _ = overlay_d3d::apply_capture_policy(hide);
                    }
                }
            }
        }
        json!({
            "ok": true,
            "backend": "d3d",
            "hud": true,
            "stack": true,
            "capsules": rendered,
            "width": last_size.0,
            "height": last_size.1,
            "animating": last_animating,
            "presented": !overlay_d3d::last_frame_skipped(),
            "hideFromCapture": hide_from_capture,
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (inputs, x, y, width, height, spacing, enter_ms, exit_ms, hide_from_capture);
        json!({ "ok": false, "error": "overlay hud stack only supports Windows" })
    }
}

static WORKFLOW_CARD: std::sync::OnceLock<std::sync::Mutex<Option<hud_status_card::WorkflowCard>>> =
    std::sync::OnceLock::new();
static CARD_YIELDED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static CARD_SHOWING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 设置 HUD 让位（巅峰盘点盘运行时让出工作流状态卡）。
pub(crate) fn set_hud_yield(active: bool) {
    CARD_YIELDED.store(active, std::sync::atomic::Ordering::SeqCst);
    if active {
        CARD_SHOWING.store(false, std::sync::atomic::Ordering::SeqCst);
        #[cfg(windows)]
        {
            let _ = overlay_d3d::hide();
        }
    }
}

fn workflow_card_slot(
) -> &'static std::sync::Mutex<Option<hud_status_card::WorkflowCard>> {
    WORKFLOW_CARD.get_or_init(|| std::sync::Mutex::new(None))
}

/// 绘制工作流状态卡；返回是否真的显示。
fn draw_workflow_card(card: &hud_status_card::WorkflowCard) -> Result<(), String> {
    let spec = overlay_d3d::HudSpec {
        text: card.title(),
        detail: card.detail(),
        progress: card.progress,
        x: None,
        y: Some(20),
        width: 360,
        height: 72,
    };
    overlay_d3d::draw_hud(&spec).map(|_| ())
}

/// 工作流状态卡：`{workflow, node?, status, progress?}`。
fn overlay_workflow_card(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let card = match hud_status_card::WorkflowCard::from_value(&value) {
        Ok(card) => card,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let yielded = CARD_YIELDED.load(std::sync::atomic::Ordering::SeqCst);
    if let Ok(mut guard) = workflow_card_slot().lock() {
        *guard = Some(card.clone());
    }
    if !hud_status_card::should_show(&card, yielded) {
        if let Err(error) = overlay_d3d::hide() {
            return json!({ "ok": false, "error": error });
        }
        CARD_SHOWING.store(false, std::sync::atomic::Ordering::SeqCst);
        let reason = if yielded { "yielded" } else { "terminal" };
        return json!({
            "ok": true,
            "shown": false,
            "reason": reason,
            "workflow": card.workflow,
            "node": card.node,
            "status": card.state.label(),
        });
    }
    #[cfg(windows)]
    {
        if let Err(error) = draw_workflow_card(&card) {
            return json!({ "ok": false, "error": error });
        }
        CARD_SHOWING.store(true, std::sync::atomic::Ordering::SeqCst);
        json!({
            "ok": true,
            "shown": true,
            "workflow": card.workflow,
            "node": card.node,
            "status": card.state.label(),
            "progress": card.progress,
        })
    }
    #[cfg(not(windows))]
    {
        let _ = card;
        json!({ "ok": false, "error": "workflow card only supports Windows" })
    }
}

fn overlay_workflow_card_status() -> Value {
    let card = workflow_card_slot()
        .lock()
        .ok()
        .and_then(|guard| guard.clone());
    let card_value = match card {
        Some(card) => json!({
            "workflow": card.workflow,
            "node": card.node,
            "status": card.state.label(),
            "progress": card.progress,
        }),
        None => Value::Null,
    };
    json!({
        "ok": true,
        "showing": CARD_SHOWING.load(std::sync::atomic::Ordering::SeqCst),
        "yielded": CARD_YIELDED.load(std::sync::atomic::Ordering::SeqCst),
        "card": card_value,
    })
}

/// HUD 让位：更高优先级 HUD（原版为巅峰盘）占用/释放 HUD。
/// `{active: true|false, owner?: "paragon"}`
fn overlay_hud_yield(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let active = value
        .get("active")
        .and_then(|item| item.as_bool())
        .unwrap_or(true);
    let owner = value
        .get("owner")
        .and_then(|item| item.as_str())
        .unwrap_or("")
        .to_owned();
    if active {
        CARD_YIELDED.store(true, std::sync::atomic::Ordering::SeqCst);
        let was_showing = CARD_SHOWING.swap(false, std::sync::atomic::Ordering::SeqCst);
        if was_showing {
            let _ = overlay_d3d::hide();
        }
        json!({ "ok": true, "yielded": true, "owner": owner, "cardHidden": was_showing })
    } else {
        CARD_YIELDED.store(false, std::sync::atomic::Ordering::SeqCst);
        let card = workflow_card_slot()
            .lock()
            .ok()
            .and_then(|guard| guard.clone());
        let mut restored = false;
        if let Some(card) = card {
            if hud_status_card::should_show(&card, false) {
                #[cfg(windows)]
                {
                    if draw_workflow_card(&card).is_ok() {
                        CARD_SHOWING.store(true, std::sync::atomic::Ordering::SeqCst);
                        restored = true;
                    }
                }
            }
        }
        json!({ "ok": true, "yielded": false, "owner": owner, "restored": restored })
    }
}

fn hotfix_dir(value: &Value) -> std::path::PathBuf {
    match value.get("cacheDir").and_then(|item| item.as_str()) {
        Some(dir) if !dir.trim().is_empty() && dir.len() <= 256 => std::path::PathBuf::from(dir),
        _ => std::path::PathBuf::from("data").join("hotfix"),
    }
}

fn hotfix_doc(value: Option<&Value>) -> Result<Option<hotfix::HotfixDoc>, String> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(raw) => serde_json::from_value(raw.clone())
            .map(Some)
            .map_err(|error| format!("热更文档格式错误：{error}")),
    }
}

/// 热更数据解析：`{name, remote?, builtin?, persist?, cacheDir?}`。
/// 来源优先级：服务端 > 上次缓存 > 内置默认。
fn hotfix_resolve(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let name = match value.get("name").and_then(|item| item.as_str()) {
        Some(name) => match hotfix::validate_name(name) {
            Ok(name) => name.to_owned(),
            Err(error) => return json!({ "ok": false, "error": error }),
        },
        None => return json!({ "ok": false, "error": "name 必填" }),
    };
    let remote = match hotfix_doc(value.get("remote")) {
        Ok(doc) => doc,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let builtin = match hotfix_doc(value.get("builtin")) {
        Ok(doc) => doc,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let persist = value
        .get("persist")
        .and_then(|item| item.as_bool())
        .unwrap_or(true);
    let dir = hotfix_dir(&value);
    match hotfix::resolve(&dir, &name, remote, builtin, false) {
        Some((doc, source, _)) => {
            let mut written = None;
            let mut cache_error = None;
            if persist && source == hotfix::HotfixSource::Server {
                match hotfix::save_cache(&dir, &name, &doc) {
                    Ok(path) => written = Some(path),
                    Err(error) => cache_error = Some(error),
                }
            }
            let cache_path = written
                .or_else(|| hotfix::cache_path(&dir, &name).ok())
                .map(|path| path.to_string_lossy().to_string());
            json!({
                "ok": true,
                "name": name,
                "source": source.id(),
                "version": doc.version,
                "updatedAt": doc.updated_at,
                "data": doc.data,
                "cachePath": cache_path,
                "cacheError": cache_error,
            })
        }
        None => json!({ "ok": false, "error": "没有服务端/缓存/内置数据可用" }),
    }
}

/// 查询本地缓存：`GET /api/hotfix/cache?name=...`（也接受 POST JSON）。
fn hotfix_cache(request: &Request) -> Value {
    let value = payload(request).unwrap_or(Value::Null);
    let query_name = request
        .query
        .iter()
        .find(|(key, _)| key == "name")
        .map(|(_, value)| value.as_str());
    let name = query_name
        .or_else(|| value.get("name").and_then(|item| item.as_str()))
        .unwrap_or("");
    let name = match hotfix::validate_name(name) {
        Ok(name) => name.to_owned(),
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let dir = match request
        .query
        .iter()
        .find(|(key, _)| key == "cacheDir")
        .map(|(_, value)| value.clone())
    {
        Some(dir) if !dir.trim().is_empty() && dir.len() <= 256 => std::path::PathBuf::from(dir),
        _ => hotfix_dir(&value),
    };
    let cached = hotfix::load_cache(&dir, &name);
    let cache_path = hotfix::cache_path(&dir, &name)
        .map(|path| path.to_string_lossy().to_string())
        .unwrap_or_default();
    match cached {
        Some(doc) => json!({
            "ok": true,
            "cached": true,
            "name": name,
            "version": doc.version,
            "updatedAt": doc.updated_at,
            "cachePath": cache_path,
        }),
        None => json!({ "ok": true, "cached": false, "name": name, "cachePath": cache_path }),
    }
}

struct ClickerRuntime {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    clicks: std::sync::Arc<std::sync::atomic::AtomicU64>,
    last_error: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    mode: clicker::ClickMode,
    button: String,
    dry_run: bool,
    interval_ms: u64,
    foreground_only: bool,
    title: String,
}

fn clicker_slot() -> &'static std::sync::Mutex<Option<ClickerRuntime>> {
    static SLOT: std::sync::OnceLock<std::sync::Mutex<Option<ClickerRuntime>>> =
        std::sync::OnceLock::new();
    SLOT.get_or_init(|| std::sync::Mutex::new(None))
}

/// 停止当前连点器（含按住模式的鼠标释放）。
pub(crate) fn clicker_stop_inner() -> bool {
    let previous = clicker_slot()
        .lock()
        .ok()
        .and_then(|mut guard| guard.take());
    match previous {
        Some(runtime) => {
            runtime.stop.store(true, std::sync::atomic::Ordering::SeqCst);
            if runtime.mode == clicker::ClickMode::Hold && !runtime.dry_run {
                let _ = win::mouse_up(&runtime.button);
            }
            true
        }
        None => false,
    }
}

/// 启动鼠标连点器：`{button?, intervalMs?, mode?, foregroundOnly?, title?, holdTrigger?, triggerVk?, dryRun?, confirm}`。
fn tool_clicker_start(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    if let Err(error) = require_confirm(&value) {
        return json!({ "ok": false, "error": error });
    }
    let config = match clicker::ClickerConfig::from_value(&value) {
        Ok(config) => config,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    clicker_stop_inner();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let clicks = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let last_error = std::sync::Arc::new(std::sync::Mutex::new(None::<String>));
    let runtime = ClickerRuntime {
        stop: std::sync::Arc::clone(&stop),
        clicks: std::sync::Arc::clone(&clicks),
        last_error: std::sync::Arc::clone(&last_error),
        mode: config.mode,
        button: config.button.clone(),
        dry_run: config.dry_run,
        interval_ms: config.interval_ms,
        foreground_only: config.foreground_only,
        title: config.title.clone(),
    };
    if let Ok(mut guard) = clicker_slot().lock() {
        *guard = Some(runtime);
    }
    let thread_config = config.clone();
    std::thread::spawn(move || {
        let mut holding = false;
        loop {
            if stop.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            let foreground = win::foreground_window().map(|window| window.title);
            let trigger_pressed = thread_config
                .trigger_vk
                .map(win::is_key_down)
                .unwrap_or(true);
            let fire = thread_config.should_fire(foreground.as_deref(), trigger_pressed);
            if fire {
                match thread_config.mode {
                    clicker::ClickMode::Click => {
                        if !holding {
                            if !thread_config.dry_run {
                                let result = win::cursor_pos().and_then(|(x, y)| {
                                    win::click_at(
                                        x,
                                        y,
                                        &thread_config.button,
                                        1,
                                        0,
                                        &|| stop.load(std::sync::atomic::Ordering::SeqCst),
                                    )
                                });
                                if let Err(error) = result {
                                    if let Ok(mut slot) = last_error.lock() {
                                        *slot = Some(error);
                                    }
                                }
                            }
                            clicks.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        }
                    }
                    clicker::ClickMode::Hold => {
                        if !holding {
                            if !thread_config.dry_run {
                                if let Err(error) = win::mouse_down(&thread_config.button) {
                                    if let Ok(mut slot) = last_error.lock() {
                                        *slot = Some(error);
                                    }
                                }
                            }
                            holding = true;
                            clicks.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        }
                    }
                }
            } else if holding {
                if !thread_config.dry_run {
                    let _ = win::mouse_up(&thread_config.button);
                }
                holding = false;
            }
            std::thread::sleep(std::time::Duration::from_millis(thread_config.interval_ms));
        }
        if holding && !thread_config.dry_run {
            let _ = win::mouse_up(&thread_config.button);
        }
    });
    json!({
        "ok": true,
        "running": true,
        "mode": config.mode.id(),
        "button": config.button,
        "intervalMs": config.interval_ms,
        "foregroundOnly": config.foreground_only,
        "title": config.title,
        "holdTrigger": config.hold_trigger,
        "dryRun": config.dry_run,
    })
}

fn tool_clicker_stop() -> Value {
    let was_running = clicker_stop_inner();
    json!({ "ok": true, "running": false, "wasRunning": was_running })
}

fn tool_clicker_status() -> Value {
    match clicker_slot().lock() {
        Ok(guard) => match guard.as_ref() {
            Some(runtime) => {
                let running = !runtime.stop.load(std::sync::atomic::Ordering::SeqCst);
                let clicks = runtime.clicks.load(std::sync::atomic::Ordering::SeqCst);
                let last_error = runtime
                    .last_error
                    .lock()
                    .ok()
                    .and_then(|error| error.clone());
                json!({
                    "ok": true,
                    "running": running,
                    "mode": runtime.mode.id(),
                    "button": runtime.button,
                    "intervalMs": runtime.interval_ms,
                    "foregroundOnly": runtime.foreground_only,
                    "title": runtime.title,
                    "dryRun": runtime.dry_run,
                    "clicks": clicks,
                    "lastError": last_error,
                })
            }
            None => json!({ "ok": true, "running": false, "clicks": 0 }),
        },
        Err(_) => json!({ "ok": false, "error": "连点器状态锁不可用" }),
    }
}

fn overlay_d3d_hide() -> Value {
    #[cfg(windows)]
    {
        match overlay_d3d::hide() {
            Ok(()) => overlay_d3d::status(),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        json!({ "ok": false, "error": "overlay draw only supports Windows" })
    }
}

fn overlay_d3d_status() -> Value {
    #[cfg(windows)]
    {
        overlay_d3d::status()
    }
    #[cfg(not(windows))]
    {
        json!({ "ok": false, "error": "overlay draw only supports Windows" })
    }
}

/// 选择输入后端：`{backend:"standard|interception|kmhid|auto"}`。
fn input_backend(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let backend = value
        .get("backend")
        .and_then(|item| item.as_str())
        .unwrap_or("standard");
    #[cfg(windows)]
    {
        input_driver::select(backend)
    }
    #[cfg(not(windows))]
    {
        let _ = backend;
        json!({ "ok": false, "error": "input backend only supports Windows" })
    }
}

/// HUD 胶囊：`{text, detail?, progress?, x?, y?, width?, height?, fallbackToGdi?}`。
fn overlay_hud(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let fallback_to_gdi = value
        .get("fallbackToGdi")
        .and_then(|item| item.as_bool())
        .unwrap_or(true);
    let hide_from_capture = value
        .get("hideFromCapture")
        .and_then(|item| item.as_bool())
        .unwrap_or(false);

    #[cfg(windows)]
    {
        let spec = match overlay_d3d::HudSpec::from_value(&value) {
            Ok(spec) => spec,
            Err(error) => return json!({ "ok": false, "error": error }),
        };
        match overlay_d3d::draw_hud(&spec) {
            Ok((x, y)) => {
                let mut response = json!({
                    "ok": true,
                    "backend": "d3d",
                    "hud": true,
                    "x": x,
                    "y": y,
                    "width": spec.width,
                    "height": spec.height,
                    "progress": spec.progress,
                    "presented": !overlay_d3d::last_frame_skipped(),
                });
                match overlay_d3d::apply_capture_policy(hide_from_capture) {
                    Ok(()) => response["captureProtected"] = json!(hide_from_capture),
                    Err(error) => response["captureError"] = json!(error),
                }
                response
            }
            Err(error) => {
                if !fallback_to_gdi {
                    return json!({ "ok": false, "error": error });
                }
                let summary = format!("{}｜{}", spec.text, spec.detail);
                match overlay::show(&summary, 24, 24, 520, 48, 220) {
                    Ok(()) => {
                        let capture = overlay::set_capture_excluded(hide_from_capture);
                        json!({
                            "ok": true,
                            "backend": "gdi",
                            "fallback": error,
                            "captureProtected": capture.is_ok() && hide_from_capture,
                            "captureError": capture.err(),
                        })
                    }
                    Err(gdi_error) => json!({ "ok": false, "error": format!("{error}；GDI 回退也失败：{gdi_error}") }),
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = fallback_to_gdi;
        json!({ "ok": false, "error": "overlay hud only supports Windows" })
    }
}

fn overlay_hud_hide() -> Value {
    #[cfg(windows)]
    {
        match overlay_d3d::hide() {
            Ok(()) => json!({ "ok": true, "hidden": true }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        json!({ "ok": false, "error": "overlay hud only supports Windows" })
    }
}

/// 血条识别：`{region?, engine?, minWidth?, lowRatio?, maxHeight?}`。
/// 按整条血条（含空槽）计算填充比例，低于 `lowRatio`（默认 0.5）标记残血。
fn vision_healthbar(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let region = match vision_region(&value) {
        Ok(region) => region,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let options = healthbar::HealthBarOptions {
        min_width: value
            .get("minWidth")
            .and_then(|item| item.as_u64())
            .unwrap_or(24)
            .clamp(8, 400) as u32,
        min_height: 3,
        low_ratio: value
            .get("lowRatio")
            .and_then(|item| item.as_f64())
            .unwrap_or(0.5)
            .clamp(0.05, 0.95) as f32,
        max_height: value
            .get("maxHeight")
            .and_then(|item| item.as_u64())
            .unwrap_or(80)
            .clamp(8, 400) as u32,
    };

    #[cfg(windows)]
    {
        let frame = match capture_frame_for(&value) {
            Ok(frame) => frame,
            Err(error) => return json!({ "ok": false, "error": error }),
        };
        let cropped = match region {
            Some(region) => match ocr::crop(&frame, region) {
                Ok(cropped) => cropped,
                Err(error) => return json!({ "ok": false, "error": error }),
            },
            None => frame.clone(),
        };
        let bars = healthbar::detect(&cropped.rgba, cropped.width, cropped.height, &options);
        let low_count = bars.iter().filter(|bar| bar.low).count();
        json!({
            "ok": true,
            "image": { "width": cropped.width, "height": cropped.height },
            "region": region.map(|region| json!({
                "x": region.x, "y": region.y, "width": region.width, "height": region.height
            })).unwrap_or(Value::Null),
            "lowRatio": options.low_ratio,
            "count": bars.len(),
            "lowCount": low_count,
            "bars": bars.iter().map(|bar| json!({
                "x": bar.x,
                "y": bar.y,
                "width": bar.width,
                "height": bar.height,
                "fillRatio": bar.fill_ratio,
                "low": bar.low,
                "redPixels": bar.red_pixels,
                "trackPixels": bar.track_pixels,
            })).collect::<Vec<_>>(),
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (region, options);
        json!({ "ok": false, "error": "healthbar only supports Windows" })
    }
}

fn beacons_json(beacons: &[beacon::Beacon]) -> Vec<Value> {
    beacons
        .iter()
        .map(|item| {
            json!({
                "slot": item.slot,
                "angleDeg": item.angle_deg,
                "distance": item.distance,
                "unit": item.unit,
                "color": [item.color[0], item.color[1], item.color[2], item.color[3]],
                "hideWithin": item.hide_within,
                "enabled": item.enabled,
                "visible": item.visible(),
            })
        })
        .collect()
}

/// 信标：`{slot, angleDeg|player+target, distance?, unit?, color?, hideWithin?, enabled?}`。
fn overlay_beacon(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    #[cfg(windows)]
    {
        let beacon = match beacon::parse(&value) {
            Ok(beacon) => beacon,
            Err(error) => return json!({ "ok": false, "error": error }),
        };
        let all = beacon::upsert(beacon);
        match beacon::render() {
            Ok(info) => {
                let mut response = info;
                response["beacons"] = json!(beacons_json(&all));
                response
            }
            Err(error) => json!({ "ok": false, "error": error, "beacons": beacons_json(&all) }),
        }
    }
    #[cfg(not(windows))]
    {
        json!({ "ok": false, "error": "overlay beacon only supports Windows" })
    }
}

fn overlay_beacon_hide() -> Value {
    #[cfg(windows)]
    {
        let remaining = beacon::remove("");
        let _ = beacon::render();
        json!({ "ok": true, "hidden": true, "beacons": beacons_json(&remaining) })
    }
    #[cfg(not(windows))]
    {
        json!({ "ok": false, "error": "overlay beacon only supports Windows" })
    }
}

fn overlay_beacon_status() -> Value {
    #[cfg(windows)]
    {
        json!({ "ok": true, "beacons": beacons_json(&beacon::snapshot()) })
    }
    #[cfg(not(windows))]
    {
        json!({ "ok": false, "error": "overlay beacon only supports Windows" })
    }
}

/// 鼠标移动路径：`{x,y,mode?,durationMs?,intervalMs?,turns?,from?}`。
fn move_path_handler(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let x = value.get("x").and_then(|item| item.as_i64()).unwrap_or(i64::MIN);
    let y = value.get("y").and_then(|item| item.as_i64()).unwrap_or(i64::MIN);
    if x == i64::MIN || y == i64::MIN {
        return json!({ "ok": false, "error": "move/path 需要 x 与 y" });
    }
    let x = x.clamp(-65_536, 65_536) as i32;
    let y = y.clamp(-65_536, 65_536) as i32;
    let mode = match move_path::Mode::parse(
        value.get("mode").and_then(|item| item.as_str()).unwrap_or("slide"),
    ) {
        Ok(mode) => mode,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let duration_ms = value
        .get("durationMs")
        .and_then(|item| item.as_u64())
        .unwrap_or(400)
        .clamp(0, 10_000);
    let interval_ms = value
        .get("intervalMs")
        .and_then(|item| item.as_u64())
        .unwrap_or(16)
        .clamp(2, 200);
    let turns = value
        .get("turns")
        .and_then(|item| item.as_f64())
        .unwrap_or(2.0)
        .clamp(0.25, 20.0) as f32;
    let options = move_path::PathOptions {
        duration_ms,
        interval_ms,
        turns,
        max_points: 2000,
    };

    #[cfg(windows)]
    {
        let from = match value.get("from") {
            Some(from) => {
                let fx = from.get("x").and_then(|item| item.as_i64()).unwrap_or(i64::MIN);
                let fy = from.get("y").and_then(|item| item.as_i64()).unwrap_or(i64::MIN);
                if fx == i64::MIN || fy == i64::MIN {
                    return json!({ "ok": false, "error": "from 需要 x 与 y" });
                }
                (fx.clamp(-65_536, 65_536) as i32, fy.clamp(-65_536, 65_536) as i32)
            }
            None => match win::cursor_pos() {
                Ok(position) => position,
                Err(error) => return json!({ "ok": false, "error": error }),
            },
        };
        let points = move_path::generate(from, (x, y), mode, &options);
        let dry_run = value
            .get("dryRun")
            .and_then(|item| item.as_bool())
            .unwrap_or(false);
        if dry_run {
            return json!({
                "ok": true,
                "mode": mode.id(),
                "dryRun": true,
                "from": { "x": from.0, "y": from.1 },
                "requested": { "x": x, "y": y },
                "points": points.len(),
                "first": { "x": points.first().map(|p| p.0).unwrap_or(from.0), "y": points.first().map(|p| p.1).unwrap_or(from.1) },
                "last": { "x": points.last().map(|p| p.0).unwrap_or(x), "y": points.last().map(|p| p.1).unwrap_or(y) },
                "sample": points.iter().take(3).map(|p| json!({"x": p.0, "y": p.1})).collect::<Vec<_>>(),
            });
        }
        let started = std::time::Instant::now();
        for (index, (px, py)) in points.iter().enumerate() {
            if let Err(error) = win::move_to(*px, *py) {
                return json!({ "ok": false, "error": error, "moved": index });
            }
            if index + 1 < points.len() && interval_ms > 0 {
                std::thread::sleep(std::time::Duration::from_millis(interval_ms));
            }
            if started.elapsed().as_millis() > u128::from(duration_ms) + 5_000 + interval_ms as u128 * points.len() as u128 {
                break;
            }
        }
        let final_position = win::cursor_pos().unwrap_or((x, y));
        json!({
            "ok": true,
            "mode": mode.id(),
            "from": { "x": from.0, "y": from.1 },
            "requested": { "x": x, "y": y },
            "final": { "x": final_position.0, "y": final_position.1 },
            "points": points.len(),
            "elapsedMs": started.elapsed().as_millis(),
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y, mode, options);
        json!({ "ok": false, "error": "move/path only supports Windows" })
    }
}

fn cursor_status() -> Value {
    #[cfg(windows)]
    {
        match win::cursor_pos() {
            Ok((x, y)) => json!({ "ok": true, "x": x, "y": y }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        json!({ "ok": false, "error": "cursor only supports Windows" })
    }
}

/// 等待文字/图片/颜色出现或消失（复刻原版 0.9.3 等待节点、1.7.0 出现/消失双语义）。
/// 返回 `hit`（等待是否达成）与本次检测的 `found`（找到/未找到两条信号出口）。
fn vision_wait(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let kind = value
        .get("kind")
        .and_then(|item| item.as_str())
        .unwrap_or("ocr")
        .trim()
        .to_ascii_lowercase();
    if !matches!(kind.as_str(), "ocr" | "image" | "color") {
        return json!({ "ok": false, "error": "kind 只支持 ocr/image/color" });
    }
    let mode = match wait_condition::WaitMode::parse(
        value.get("mode").and_then(|item| item.as_str()).unwrap_or("appear"),
    ) {
        Ok(mode) => mode,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let timeout_ms = value
        .get("timeoutMs")
        .and_then(|item| item.as_u64())
        .unwrap_or(10_000)
        .clamp(200, 60_000);
    let interval_ms = value
        .get("intervalMs")
        .and_then(|item| item.as_u64())
        .unwrap_or(200)
        .clamp(30, 2_000);
    let region = match vision_region(&value) {
        Ok(region) => region,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let multi_scale = value
        .get("multiScale")
        .and_then(|item| item.as_bool())
        .unwrap_or(true);

    // 关键词：数组或字符串（逗号/换行分隔），支持 `=前缀` 全等。
    let keywords: Vec<String> = match value.get("keywords") {
        Some(serde_json::Value::Array(items)) => items
            .iter()
            .filter_map(|item| item.as_str())
            .map(|item| item.trim().to_owned())
            .filter(|item| !item.is_empty())
            .collect(),
        Some(serde_json::Value::String(text)) => text
            .split([',', '\n'])
            .map(|item| item.trim().to_owned())
            .filter(|item| !item.is_empty())
            .collect(),
        _ => Vec::new(),
    };

    // 预先解析各 kind 的参数，配置错误立即返回，不空转到超时。
    let root = state::root_dir();
    let mut template: Option<bmp::DecodedBmp> = None;
    let mut threshold = 0.8f32;
    if kind == "image" {
        let name = value
            .get("template")
            .and_then(|item| item.as_str())
            .unwrap_or("");
        let template_file = match match_template::template_path(&root, name) {
            Ok(path) => path,
            Err(error) => return json!({ "ok": false, "error": error }),
        };
        threshold = value
            .get("threshold")
            .and_then(|item| item.as_f64())
            .unwrap_or(0.8) as f32;
        let bytes = match std::fs::read(&template_file) {
            Ok(bytes) => bytes,
            Err(error) => return json!({ "ok": false, "error": format!("读取模板失败：{error}") }),
        };
        template = match bmp::decode(&bytes) {
            Ok(template) => Some(template),
            Err(error) => return json!({ "ok": false, "error": format!("模板解码失败：{error}") }),
        };
    }
    let mut color = [0u8; 3];
    let mut tolerance = 30u32;
    let mut color_point = (0u32, 0u32);
    if kind == "color" {
        let array = match value.get("color").and_then(|item| item.as_array()) {
            Some(array) if array.len() >= 3 => array,
            _ => return json!({ "ok": false, "error": "color 需要 [r,g,b]" }),
        };
        for (index, entry) in array.iter().take(3).enumerate() {
            match entry.as_u64() {
                Some(component) => color[index] = component.min(255) as u8,
                None => return json!({ "ok": false, "error": "color 分量必须是 0..255 整数" }),
            }
        }
        tolerance = value
            .get("tolerance")
            .and_then(|item| item.as_u64())
            .unwrap_or(30)
            .clamp(0, 255) as u32;
        color_point = (
            value.get("x").and_then(|item| item.as_u64()).unwrap_or(u64::MAX).min(u32::MAX as u64) as u32,
            value.get("y").and_then(|item| item.as_u64()).unwrap_or(u64::MAX).min(u32::MAX as u64) as u32,
        );
        if color_point == (u32::MAX, u32::MAX) {
            return json!({ "ok": false, "error": "color 需要 x 与 y" });
        }
    }

    #[cfg(windows)]
    {
        let language = value
            .get("language")
            .and_then(|item| item.as_str())
            .unwrap_or("zh-Hans-CN")
            .to_owned();
        let ocr_engine = value
            .get("ocrEngine")
            .and_then(|item| item.as_str())
            .unwrap_or("windows")
            .to_owned();
        let started = std::time::Instant::now();
        let mut attempts = 0u32;
        loop {
            attempts += 1;
            let frame = match capture_frame_for(&value) {
                Ok(frame) => frame,
                Err(error) => return json!({ "ok": false, "error": error }),
            };
            let found;
            let detail;
            match kind.as_str() {
                "image" => {
                    let cropped = match region {
                        Some(region) => match ocr::crop(&frame, region) {
                            Ok(cropped) => cropped,
                            Err(error) => return json!({ "ok": false, "error": error }),
                        },
                        None => frame.clone(),
                    };
                    let template = template.as_ref().expect("image kind 已解码模板");
                    let outcome = match match_template::find_ex(&cropped, template, None, threshold, multi_scale) {
                        Ok(outcome) => outcome,
                        Err(error) => return json!({ "ok": false, "error": error }),
                    };
                    found = outcome.found.is_some();
                    let hit = outcome.found.as_ref();
                    detail = json!({
                        "x": hit.map(|item| item.x).unwrap_or(0.0),
                        "y": hit.map(|item| item.y).unwrap_or(0.0),
                        "confidence": hit.map(|item| item.confidence).unwrap_or(0.0),
                        "maxScore": outcome.best_score,
                        "scale": outcome.scale,
                    });
                }
                "color" => {
                    let pixel = match pixel_ops::color_at(&frame, color_point.0, color_point.1) {
                        Ok(pixel) => pixel,
                        Err(error) => return json!({ "ok": false, "error": error }),
                    };
                    let diff = (i32::from(pixel[0]) - i32::from(color[0])).abs()
                        + (i32::from(pixel[1]) - i32::from(color[1])).abs()
                        + (i32::from(pixel[2]) - i32::from(color[2])).abs();
                    found = diff <= tolerance as i32 * 3;
                    detail = json!({ "r": pixel[0], "g": pixel[1], "b": pixel[2], "diff": diff });
                }
                _ => {
                    let cropped = match region {
                        Some(region) => match ocr::crop(&frame, region) {
                            Ok(cropped) => cropped,
                            Err(error) => return json!({ "ok": false, "error": error }),
                        },
                        None => frame.clone(),
                    };
                    let result = match ocr::recognize(&root, &cropped, None, &language, &ocr_engine) {
                        Ok(result) => result,
                        Err(error) => return json!({ "ok": false, "error": error }),
                    };
                    let lines = result["lines"].as_array().cloned().unwrap_or_default();
                    let text: String = lines
                        .iter()
                        .filter_map(|line| line.get("text").and_then(|item| item.as_str()))
                        .collect::<Vec<_>>()
                        .join("\n");
                    if keywords.is_empty() {
                        found = !lines.is_empty();
                    } else {
                        let mut inputs: Vec<&str> = lines
                            .iter()
                            .filter_map(|line| line.get("text").and_then(|item| item.as_str()))
                            .collect();
                        inputs.push(text.as_str());
                        found = wait_condition::first_keyword_hit(inputs, &keywords).is_some();
                    }
                    detail = json!({
                        "text": text,
                        "lineCount": lines.len(),
                        "lines": lines,
                        "engine": result.get("ocrEngine").cloned().unwrap_or(Value::Null),
                    });
                }
            }
            if wait_condition::condition_met(mode, found) {
                return json!({
                    "ok": true,
                    "hit": true,
                    "found": found,
                    "kind": kind,
                    "mode": mode.id(),
                    "attempts": attempts,
                    "elapsedMs": started.elapsed().as_millis(),
                    "detail": detail,
                });
            }
            if started.elapsed().as_millis() >= u128::from(timeout_ms) {
                return json!({
                    "ok": true,
                    "hit": false,
                    "found": found,
                    "kind": kind,
                    "mode": mode.id(),
                    "reason": "timeout",
                    "attempts": attempts,
                    "elapsedMs": started.elapsed().as_millis(),
                    "detail": detail,
                });
            }
            std::thread::sleep(std::time::Duration::from_millis(interval_ms));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (kind, mode, timeout_ms, interval_ms, region, multi_scale, keywords, template, threshold, color, tolerance, color_point);
        json!({ "ok": false, "error": "vision wait only supports Windows" })
    }
}

/// JSON 按路径取值（复刻原版 1.7.0「JSON 解析」节点）：取不到走"未解析"出口。
fn json_pick(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let path = value
        .get("path")
        .and_then(|item| item.as_str())
        .unwrap_or("")
        .to_owned();
    if path.chars().count() > 256 {
        return json!({ "ok": false, "error": "path 过长（≤256 字符）" });
    }
    let root = value.get("json").cloned().unwrap_or(Value::Null);
    match json_path::pick(&root, &path) {
        Ok(Some(found)) => json!({
            "ok": true,
            "found": true,
            "path": path,
            "type": json_path::value_type(found).id(),
            "value": found,
        }),
        Ok(None) => json!({
            "ok": true,
            "found": false,
            "path": path,
            "reason": "unparsed",
        }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

/// 文本输入：`{text, intervalMs?, dryRun?}`；dryRun 只换算码元不发送。
fn input_text(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let text = value
        .get("text")
        .and_then(|item| item.as_str())
        .unwrap_or("")
        .to_owned();
    let interval_ms = value
        .get("intervalMs")
        .and_then(|item| item.as_u64())
        .unwrap_or(0)
        .min(text_input::MAX_INTERVAL_MS);
    if let Err(error) = text_input::validate(&text, interval_ms) {
        return json!({ "ok": false, "error": error });
    }
    let dry_run = value
        .get("dryRun")
        .and_then(|item| item.as_bool())
        .unwrap_or(false);
    let units = text_input::utf16_units(&text).len();

    #[cfg(windows)]
    {
        if dry_run {
            return json!({
                "ok": true,
                "dryRun": true,
                "typed": false,
                "units": units,
                "length": text.chars().count(),
                "intervalMs": interval_ms,
            });
        }
        match win::type_text(&text, interval_ms) {
            Ok(()) => json!({
                "ok": true,
                "typed": true,
                "units": units,
                "length": text.chars().count(),
                "intervalMs": interval_ms,
            }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (interval_ms, dry_run, units);
        json!({ "ok": false, "error": "input only supports Windows" })
    }
}

/// 后台输入：`{title, kind:"key|click|move", ...}`；窗口无效/最小化/不可见时明确拒绝。
fn input_background(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    if let Err(error) = require_confirm(&value) {
        return json!({ "ok": false, "error": error });
    }
    let title = value
        .get("title")
        .and_then(|item| item.as_str())
        .unwrap_or("")
        .trim()
        .to_owned();
    if title.is_empty() || title.len() > 256 {
        return json!({ "ok": false, "error": "title 必填且不超过 256 字符" });
    }
    let action = match background_input::parse_action(&value) {
        Ok(action) => action,
        Err(error) => return json!({ "ok": false, "error": error }),
    };

    #[cfg(windows)]
    {
        let result = match &action {
            background_input::BackgroundAction::Key { vk, down } => {
                win::background_post_key(&title, *vk, *down)
            }
            background_input::BackgroundAction::Click { x, y, button } => {
                win::background_post_mouse(&title, *x, *y, button)
            }
            background_input::BackgroundAction::Move { x, y } => {
                win::background_post_move(&title, *x, *y)
            }
        };
        match result {
            Ok(()) => json!({
                "ok": true,
                "backend": "background",
                "title": title,
                "action": action.id(),
            }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = action;
        json!({ "ok": false, "error": "background input only supports Windows" })
    }
}

fn capture(request: &Request) -> Value {
    #[cfg(windows)]
    {
        let engine = request
            .param("engine")
            .unwrap_or("gdi")
            .to_ascii_lowercase();
        if engine == "wgc" {
            let title = request.param("title").unwrap_or("").trim().to_owned();
            let value = json!({ "engine": "wgc", "title": title });
            let frame = match capture_frame_for(&value) {
                Ok(frame) => frame,
                Err(error) => return json!({ "ok": false, "error": error }),
            };
            let bytes = match bmp::encode_rgba32(frame.width, frame.height, &frame.rgba) {
                Ok(bytes) => bytes,
                Err(error) => return json!({ "ok": false, "error": error }),
            };
            let dir = state::shots_dir();
            if let Err(error) = std::fs::create_dir_all(&dir) {
                return json!({ "ok": false, "error": format!("创建截图目录失败：{error}") });
            }
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_millis())
                .unwrap_or(0);
            let name = format!("window-{stamp}.bmp");
            let path = dir.join(&name);
            if let Err(error) = std::fs::write(&path, &bytes) {
                return json!({ "ok": false, "error": format!("写入截图失败：{error}") });
            }
            return json!({
                "ok": true,
                "engine": "wgc",
                "title": title,
                "name": name,
                "path": path.to_string_lossy(),
                "width": frame.width,
                "height": frame.height,
                "bytes": bytes.len(),
            });
        }
        if engine != "gdi" {
            return json!({ "ok": false, "error": format!("未知 engine：{engine}（只支持 gdi/wgc）") });
        }
        match win::capture_screen() {
            Ok(shot) => json!({
                "ok": true,
                "engine": "gdi",
                "name": shot.name,
                "path": shot.path,
                "width": shot.width,
                "height": shot.height,
                "bytes": shot.bytes,
            }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = request;
        json!({ "ok": false, "error": "capture only supports Windows" })
    }
}
fn windows() -> Value {
    #[cfg(windows)]
    {
        let items: Vec<Value> = win::list_windows()
            .into_iter()
            .map(|info| json!({ "title": info.title, "width": info.width, "height": info.height }))
            .collect();
        json!({ "ok": true, "count": items.len(), "windows": items })
    }
    #[cfg(not(windows))]
    {
        json!({ "ok": false, "error": "only supports Windows" })
    }
}

fn window_foreground() -> Value {
    #[cfg(windows)]
    {
        match win::foreground_window() {
            Some(window) => json!({ "ok": true, "title": window.title, "pid": window.pid }),
            None => json!({ "ok": true, "title": Value::Null, "pid": Value::Null }),
        }
    }
    #[cfg(not(windows))]
    {
        json!({ "ok": false, "error": "only supports Windows" })
    }
}

/// 窗口置顶 / 取消置顶：`{title, topmost?}`。
fn window_topmost(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let title = value.get("title").and_then(|item| item.as_str()).unwrap_or("").trim().to_owned();
    if title.is_empty() || title.len() > 256 {
        return json!({ "ok": false, "error": "title 必填且不超过 256 字符" });
    }
    let topmost = value.get("topmost").and_then(|item| item.as_bool()).unwrap_or(true);
    #[cfg(windows)]
    {
        match win::set_topmost(&title, topmost) {
            Ok(()) => json!({ "ok": true, "title": title, "topmost": topmost }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = topmost;
        json!({ "ok": false, "error": "only supports Windows" })
    }
}

/// 把窗口拉到前台：`{title}`（运行中失焦自动拉回复用）。
fn window_activate(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let title = value.get("title").and_then(|item| item.as_str()).unwrap_or("").trim().to_owned();
    if title.is_empty() || title.len() > 256 {
        return json!({ "ok": false, "error": "title 必填且不超过 256 字符" });
    }
    #[cfg(windows)]
    {
        match win::activate_window(&title) {
            Ok(()) => json!({ "ok": true, "title": title }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        json!({ "ok": false, "error": "only supports Windows" })
    }
}

fn window_focus(request: &Request) -> Value {
    let title = request.param("title").unwrap_or("").trim();
    if title.is_empty() {
        return json!({ "ok": false, "error": "缺少 title 参数" });
    }
    #[cfg(windows)]
    {
        match win::focus_window(title) {
            Ok((left, top, width, height)) => json!({
                "ok": true, "left": left, "top": top, "width": width, "height": height
            }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = title;
        json!({ "ok": false, "error": "only supports Windows" })
    }
}

fn window_rect(request: &Request) -> Value {
    let title = request.param("title").unwrap_or("").trim();
    if title.is_empty() {
        return json!({ "ok": false, "error": "缺少 title 参数" });
    }
    #[cfg(windows)]
    {
        match win::window_rect(title) {
            Ok((left, top, width, height)) => json!({
                "ok": true, "left": left, "top": top, "width": width, "height": height
            }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = title;
        json!({ "ok": false, "error": "only supports Windows" })
    }
}

fn window_capture(request: &Request) -> Value {
    let title = request.param("title").unwrap_or("").trim();
    if title.is_empty() {
        return json!({ "ok": false, "error": "缺少 title 参数" });
    }
    #[cfg(windows)]
    {
        match win::capture_window(title) {
            Ok(shot) => json!({
                "ok": true,
                "name": shot.name,
                "path": shot.path,
                "width": shot.width,
                "height": shot.height,
                "bytes": shot.bytes,
            }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = title;
        json!({ "ok": false, "error": "capture only supports Windows" })
    }
}

fn shots() -> Value {
    let dir = state::shots_dir();
    let mut items = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
                continue;
            };
            if !valid_shot_name(name) {
                continue;
            }
            let meta = entry.metadata().ok();
            items.push(json!({
                "name": name,
                "bytes": meta.as_ref().map(|m| m.len()).unwrap_or(0),
                "modifiedMs": meta
                    .and_then(|m| m.modified().ok())
                    .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|duration| duration.as_millis())
                    .unwrap_or(0),
            }));
        }
    }
    items.sort_by(|left, right| right["modifiedMs"].as_u64().cmp(&left["modifiedMs"].as_u64()));
    items.truncate(24);
    json!({ "ok": true, "dir": dir.display().to_string(), "shots": items })
}

fn shot(request: &Request) -> Response {
    let Some(name) = request.param("name") else {
        return Response::json(400, &json!({ "ok": false, "error": "缺少 name" }));
    };
    if !valid_shot_name(name) {
        return Response::json(400, &json!({ "ok": false, "error": "非法的截图名" }));
    }
    let path = state::shots_dir().join(name);
    match std::fs::read(&path) {
        Ok(bytes) => Response::bytes(200, "image/bmp", bytes),
        Err(_) => Response::json(404, &json!({ "ok": false, "error": "截图不存在" })),
    }
}

fn valid_shot_name(name: &str) -> bool {
    let Some(rest) = name.strip_suffix(".bmp") else {
        return false;
    };
    let Some(stem) = rest
        .strip_prefix("shot-")
        .or_else(|| rest.strip_prefix("window-"))
        .or_else(|| rest.strip_prefix("screen-"))
    else {
        return false;
    };
    !stem.is_empty() && stem.len() <= 20 && stem.chars().all(|ch| ch.is_ascii_digit())
}

fn payload(request: &Request) -> Result<Value, String> {
    serde_json::from_slice(&request.body).map_err(|error| format!("请求体不是 JSON: {error}"))
}

fn require_confirm(value: &Value) -> Result<(), String> {
    if value.get("confirm").and_then(|item| item.as_bool()) == Some(true) {
        Ok(())
    } else {
        Err("缺少 confirm:true，拒绝执行真实输入".to_owned())
    }
}

fn click(request: &Request, app: &App) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    if let Err(error) = require_confirm(&value) {
        return json!({ "ok": false, "error": error });
    }
    let x = value.get("x").and_then(|item| item.as_i64()).unwrap_or(-1) as i32;
    let y = value.get("y").and_then(|item| item.as_i64()).unwrap_or(-1) as i32;
    let clicks = value.get("clicks").and_then(|item| item.as_u64()).unwrap_or(1);
    let interval = value
        .get("intervalMs")
        .and_then(|item| item.as_u64())
        .unwrap_or(100);
    let button = value
        .get("button")
        .and_then(|item| item.as_str())
        .unwrap_or("left")
        .to_owned();

    if clicks == 0 || clicks > 200 {
        return json!({ "ok": false, "error": "clicks 必须在 1~200 之间" });
    }
    if !(10..=5000).contains(&interval) {
        return json!({ "ok": false, "error": "intervalMs 必须在 10~5000 之间" });
    }
    if clicks.saturating_sub(1).saturating_mul(interval) > 60_000 {
        return json!({ "ok": false, "error": "单次点击总时长不得超过 60 秒" });
    }
    if !matches!(button.as_str(), "left" | "right" | "middle") {
        return json!({ "ok": false, "error": "未知鼠标键" });
    }

    #[cfg(windows)]
    {
        app.stop.store(false, Ordering::SeqCst);
        let stop = Arc::clone(&app.stop);
        let probe = move || stop.load(Ordering::SeqCst);
        match input_driver::click(x, y, &button, clicks as u32, interval, &probe) {
            Ok((sent, backend, fallback)) => json!({
                "ok": true,
                "sent": sent,
                "x": x,
                "y": y,
                "backend": backend,
                "fallback": fallback,
            }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (app, x, y, clicks, interval);
        json!({ "ok": false, "error": "input only supports Windows" })
    }
}

fn move_mouse(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let x = value.get("x").and_then(|item| item.as_i64()).unwrap_or(-1) as i32;
    let y = value.get("y").and_then(|item| item.as_i64()).unwrap_or(-1) as i32;
    if x < 0 || y < 0 {
        return json!({ "ok": false, "error": "坐标必须为非负整数" });
    }
    #[cfg(windows)]
    {
        match win::move_to(x, y) {
            Ok(()) => json!({ "ok": true, "x": x, "y": y }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        json!({ "ok": false, "error": "input only supports Windows" })
    }
}

fn press_key(request: &Request) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let key = value.get("key").and_then(|item| item.as_str()).unwrap_or("");
    let hold = value.get("holdMs").and_then(|item| item.as_u64()).unwrap_or(60);
    if hold > 5000 {
        return json!({ "ok": false, "error": "holdMs 不得超过 5000" });
    }
    #[cfg(windows)]
    {
        let vk = match win::parse_key(key) {
            Ok(vk) => vk,
            Err(error) => return json!({ "ok": false, "error": error }),
        };
        match input_driver::press_key(vk, hold) {
            Ok((backend, fallback)) => json!({
                "ok": true,
                "key": key,
                "vk": vk,
                "backend": backend,
                "fallback": fallback,
            }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (key, hold);
        json!({ "ok": false, "error": "input only supports Windows" })
    }
}

fn macro_run(request: &Request, app: &App) -> Value {
    let value = match payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    if let Err(error) = require_confirm(&value) {
        return json!({ "ok": false, "error": error });
    }
    let plan = match macro_plan::parse(&value) {
        Ok(plan) => plan,
        Err(error) => return json!({ "ok": false, "error": error }),
    };

    {
        let current = app.progress.lock().unwrap_or_else(|error| error.into_inner());
        if current.running {
            return json!({ "ok": false, "error": "已有宏在运行，请先停止" });
        }
    }

    #[cfg(not(windows))]
    {
        let _ = plan;
        return json!({ "ok": false, "error": "input only supports Windows" });
    }

    #[cfg(windows)]
    {
        for step in &plan.steps {
            if let macro_plan::Step::Key { key, .. } = step {
                if let Err(error) = win::parse_key(key) {
                    return json!({ "ok": false, "error": error });
                }
            }
        }

        app.stop.store(false, Ordering::SeqCst);
        let total = plan.total_actions();
        {
            let mut progress = app.progress.lock().unwrap_or_else(|error| error.into_inner());
            *progress = Progress {
                running: true,
                finished: false,
                step: 0,
                done: 0,
                total,
                error: None,
            };
        }

        let stop = Arc::clone(&app.stop);
        let progress = Arc::clone(&app.progress);
        std::thread::spawn(move || {
            let result = execute(&plan, &stop, &progress);
            let mut current = progress.lock().unwrap_or_else(|error| error.into_inner());
            current.running = false;
            current.finished = true;
            if let Err(error) = result {
                current.error = Some(error);
            }
        });

        json!({ "ok": true, "total": total })
    }
}

#[cfg(windows)]
fn execute(
    plan: &Plan,
    stop: &Arc<AtomicBool>,
    progress: &Arc<Mutex<Progress>>,
) -> Result<(), String> {
    let mut done = 0u32;
    for _round in 0..plan.repeat {
        for (index, step) in plan.steps.iter().enumerate() {
            if stop.load(Ordering::SeqCst) {
                return Ok(());
            }
            {
                let mut current = progress.lock().unwrap_or_else(|error| error.into_inner());
                current.step = index + 1;
                current.done = done;
            }
            match step {
                macro_plan::Step::Click {
                    x,
                    y,
                    button,
                    clicks,
                    interval_ms,
                } => {
                    let probe = || stop.load(Ordering::SeqCst);
                    win::click_at(*x, *y, button, *clicks, *interval_ms, &probe)?;
                }
                macro_plan::Step::Key { key, hold_ms } => {
                    let vk = win::parse_key(key)?;
                    win::press_key(vk, *hold_ms)?;
                }
                macro_plan::Step::Wait { ms } => sleep_interruptible(*ms, stop),
                macro_plan::Step::Move { x, y } => win::move_to(*x, *y)?,
            }
            done += 1;
            {
                let mut current = progress.lock().unwrap_or_else(|error| error.into_inner());
                current.done = done;
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
fn sleep_interruptible(ms: u64, stop: &Arc<AtomicBool>) {
    let mut left = ms;
    while left > 0 {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let slice = left.min(50);
        std::thread::sleep(std::time::Duration::from_millis(slice));
        left -= slice;
    }
}

fn stop_all(app: &App) -> Value {
    app.stop.store(true, Ordering::SeqCst);
    let mut progress = app.progress.lock().unwrap_or_else(|error| error.into_inner());
    progress.running = false;
    json!({ "ok": true, "stopped": true })
}

fn macro_status(app: &App) -> Value {
    let progress = app.progress.lock().unwrap_or_else(|error| error.into_inner());
    progress.to_json()
}

fn write_response(stream: &mut TcpStream, response: &Response) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: content-type\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        response.status,
        response.reason(),
        response.content_type,
        response.body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(&response.body)?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        App {
            stop: Arc::new(AtomicBool::new(false)),
            progress: Arc::new(Mutex::new(Progress::default())),
        }
    }

    fn request(method: &str, path: &str, body: &str) -> Request {
        Request {
            method: method.to_owned(),
            path: path.to_owned(),
            query: Vec::new(),
            origin: Some("http://localhost:5173".to_owned()),
            body: body.as_bytes().to_vec(),
        }
    }

    #[test]
    fn health_reports_screen_and_root() {
        let value = health();
        assert_eq!(value["ok"], true);
        assert!(value["screen"]["width"].is_number());
        assert!(value["root"].is_string());
    }

    #[test]
    fn click_requires_confirm() {
        let response = route(&request("POST", "/api/click", r#"{"x":1,"y":2}"#), &app());
        let body = String::from_utf8_lossy(&response.body);
        assert!(body.contains("confirm"));
    }

    #[test]
    fn click_validates_ranges() {
        let body = json!({ "confirm": true, "x": 1, "y": 2, "clicks": 0 }).to_string();
        let response = route(&request("POST", "/api/click", &body), &app());
        assert!(String::from_utf8_lossy(&response.body).contains("1~200"));
    }

    #[test]
    fn macro_rejects_unknown_step_type() {
        let body = json!({ "confirm": true, "steps": [{ "type": "dance" }] }).to_string();
        let response = route(&request("POST", "/api/macro/run", &body), &app());
        assert!(String::from_utf8_lossy(&response.body).contains("dance"));
    }

    #[test]
    fn shot_name_validation_blocks_traversal() {
        assert!(valid_shot_name("shot-123.bmp"));
        assert!(valid_shot_name("window-123.bmp"));
        assert!(!valid_shot_name("../secret.bmp"));
        assert!(!valid_shot_name("shot-.bmp"));
        assert!(!valid_shot_name("shot-123.png"));
    }

    #[test]
    fn stop_sets_flag() {
        let state = app();
        let value = stop_all(&state);
        assert_eq!(value["stopped"], true);
        assert!(state.stop.load(Ordering::SeqCst));
    }

    #[test]
    fn foreign_origin_is_forbidden() {
        let state = app();
        let response = route(
            &Request {
                method: "GET".to_owned(),
                path: "/api/health".to_owned(),
                query: Vec::new(),
                origin: Some("https://example.com".to_owned()),
                body: Vec::new(),
            },
            &state,
        );
        assert_eq!(response.status, 403);
    }

    #[test]
    fn unknown_route_is_404() {
        let response = route(&request("GET", "/nope", ""), &state_app());
        assert_eq!(response.status, 404);
    }

    fn state_app() -> App {
        app()
    }
}
