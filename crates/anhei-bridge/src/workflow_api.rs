//! 工作流桥接口：本地存储、校验、试运行、运行/停止/状态（复刻原版「工作流」本地能力）。
//!
//! 运行器复用 `anhei-miaomiao-workflow`；感知用本机截图 + OCR/模板匹配，输入走 SendInput。
//! 只读写本地文件与 127.0.0.1，不联网；危险输入仍需 `confirm:true`。

use anhei_miaomiao_ai::RuleEngine;
use anhei_miaomiao_domain::workflow::WorkflowIR;
use anhei_miaomiao_input::{InputBackend, InputError};
use anhei_miaomiao_vision::{Found, PixelColor, Region, SlotGrid, VisionBackend};
use anhei_miaomiao_workflow::{
    validate, InterruptFlag, RecordingSink, RunMode, RunReport, Runner, RuntimeStateDelta,
    WorkflowSink,
};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// 工作流存储目录：`<repo>/data/workflows`。
pub fn store_dir() -> PathBuf {
    crate::state::root_dir().join("data").join("workflows")
}

/// 校验工作流名：只允许字母/数字/下划线/短横线，最长 64。
pub fn validate_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err("name 必填且不超过 64 字符".to_owned());
    }
    if !trimmed
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    {
        return Err("name 只允许字母、数字、下划线与短横线".to_owned());
    }
    Ok(trimmed.to_owned())
}

/// 文件路径：`<dir>/<name>.json`。
pub fn workflow_path(dir: &Path, name: &str) -> Result<PathBuf, String> {
    Ok(dir.join(format!("{}.json", validate_name(name)?)))
}

/// 解析并校验一份工作流 JSON。
pub fn parse_workflow(value: &Value) -> Result<WorkflowIR, String> {
    let workflow: WorkflowIR = serde_json::from_value(value.clone())
        .map_err(|error| format!("工作流格式错误：{error}"))?;
    validate(&workflow).map_err(|error| format!("工作流校验失败：{error}"))?;
    Ok(workflow)
}

/// 从请求中取工作流：优先内联 `workflow`，否则按 `name` 读本地文件。
fn workflow_from_request(value: &Value) -> Result<(WorkflowIR, Option<String>), String> {
    if let Some(workflow) = value.get("workflow") {
        let parsed = parse_workflow(workflow)?;
        let name = value
            .get("name")
            .and_then(|item| item.as_str())
            .map(validate_name)
            .transpose()?;
        return Ok((parsed, name));
    }
    let name = value
        .get("name")
        .and_then(|item| item.as_str())
        .map(validate_name)
        .transpose()?
        .ok_or_else(|| "需要 workflow 或 name".to_owned())?;
    let workflow = load(&store_dir(), &name)?;
    Ok((workflow, Some(name)))
}

/// 读取本地工作流。
pub fn load(dir: &Path, name: &str) -> Result<WorkflowIR, String> {
    let path = workflow_path(dir, name)?;
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("读取工作流失败：{error}"))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|error| format!("工作流文件不是合法 JSON：{error}"))?;
    parse_workflow(&value)
}

/// 原子保存本地工作流。
pub fn save(dir: &Path, name: &str, workflow: &WorkflowIR) -> Result<PathBuf, String> {
    validate(workflow).map_err(|error| format!("工作流校验失败：{error}"))?;
    let path = workflow_path(dir, name)?;
    std::fs::create_dir_all(dir).map_err(|error| format!("创建工作流目录失败：{error}"))?;
    let temp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(workflow)
        .map_err(|error| format!("序列化工作流失败：{error}"))?;
    std::fs::write(&temp, text).map_err(|error| format!("写工作流失败：{error}"))?;
    std::fs::rename(&temp, &path).map_err(|error| {
        let _ = std::fs::remove_file(&temp);
        format!("替换工作流失败：{error}")
    })?;
    Ok(path)
}

/// 删除本地工作流。
pub fn delete(dir: &Path, name: &str) -> Result<bool, String> {
    let path = workflow_path(dir, name)?;
    match std::fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!("删除工作流失败：{error}")),
    }
}

/// 列出本地工作流（名称、节点数、大小、修改时间）。
pub fn list() -> Vec<Value> {
    let dir = store_dir();
    let mut items = Vec::new();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return items;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        let Some(stem) = name.strip_suffix(".json") else {
            continue;
        };
        if validate_name(stem).is_err() {
            continue;
        }
        let meta = entry.metadata().ok();
        let text = std::fs::read_to_string(&path).ok();
        let (node_count, edge_count, workflow_name) = text
            .as_deref()
            .and_then(|text| serde_json::from_str::<Value>(text).ok())
            .map(|value| {
                (
                    value
                        .get("nodes")
                        .and_then(|nodes| nodes.as_array())
                        .map(|nodes| nodes.len())
                        .unwrap_or(0),
                    value
                        .get("edges")
                        .and_then(|edges| edges.as_array())
                        .map(|edges| edges.len())
                        .unwrap_or(0),
                    value
                        .get("name")
                        .and_then(|name| name.as_str())
                        .unwrap_or("")
                        .to_owned(),
                )
            })
            .unwrap_or((0, 0, String::new()));
        items.push(json!({
            "name": stem,
            "workflowName": workflow_name,
            "path": path.to_string_lossy(),
            "bytes": meta.as_ref().map(|meta| meta.len()).unwrap_or(0),
            "modifiedMs": meta
                .and_then(|meta| meta.modified().ok())
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| duration.as_millis())
                .unwrap_or(0),
            "nodes": node_count,
            "edges": edge_count,
        }));
    }
    items.sort_by(|left, right| right["modifiedMs"].as_u64().cmp(&left["modifiedMs"].as_u64()));
    items
}

// ---------------------------------------------------------------------------
// 适配器：视觉 / 输入
// ---------------------------------------------------------------------------

/// 基于本机截图的视觉后端：模板匹配、OCR 找文字、取色。
pub struct BridgeVision {
    root: PathBuf,
    language: String,
    engine: String,
}

impl BridgeVision {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            language: "zh-cn".to_owned(),
            engine: "windows".to_owned(),
        }
    }

    fn capture(&self) -> Result<crate::bmp::DecodedBmp, String> {
        crate::capture_frame()
    }

}

fn found_from_line(line: &Value) -> Found {
    Found {
        x: line
            .get("centerX")
            .and_then(|value| value.as_f64())
            .unwrap_or(0.0) as f32,
        y: line
            .get("centerY")
            .and_then(|value| value.as_f64())
            .unwrap_or(0.0) as f32,
        width: line
            .get("width")
            .and_then(|value| value.as_f64())
            .unwrap_or(0.0) as f32,
        height: line
            .get("height")
            .and_then(|value| value.as_f64())
            .unwrap_or(0.0) as f32,
        confidence: 1.0,
        text: line
            .get("text")
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .to_owned(),
    }
}

impl VisionBackend for BridgeVision {
    fn find_text(&self, text: &str, region: Region, timeout: Duration) -> Option<Found> {
        let keyword = text.trim();
        if keyword.is_empty() {
            return None;
        }
        let deadline = Instant::now() + timeout;
        loop {
            if let Ok(frame) = self.capture() {
                let value = crate::ocr::recognize(
                    &self.root,
                    &frame,
                    Some(region),
                    &self.language,
                    &self.engine,
                )
                .ok();
                if let Some(lines) = value
                    .as_ref()
                    .and_then(|value| value.get("lines"))
                    .and_then(|lines| lines.as_array())
                {
                    if let Some(found) = lines
                        .iter()
                        .map(found_from_line)
                        .find(|found| found.text.contains(keyword))
                    {
                        return Some(found);
                    }
                }
            }
            if Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn find_image(&self, template: &str, region: Region, timeout: Duration) -> Option<Found> {
        let path = match crate::match_template::template_path(&self.root, template) {
            Ok(path) => path,
            Err(_) => return None,
        };
        let bytes = std::fs::read(path).ok()?;
        let template_frame = crate::bmp::decode(&bytes).ok()?;
        let deadline = Instant::now() + timeout;
        loop {
            if let Ok(frame) = self.capture() {
                if let Ok(outcome) = crate::match_template::find_ex(
                    &frame,
                    &template_frame,
                    Some(region),
                    0.8,
                    true,
                ) {
                    if let Some(hit) = outcome.found {
                        return Some(Found {
                            x: hit.x,
                            y: hit.y,
                            width: hit.width,
                            height: hit.height,
                            confidence: outcome.best_score,
                            text: template.to_owned(),
                        });
                    }
                }
            }
            if Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn wait_text_gone(&self, text: &str, region: Region, timeout: Duration) -> bool {
        let keyword = text.trim();
        if keyword.is_empty() {
            return true;
        }
        let deadline = Instant::now() + timeout;
        loop {
            let frame = match self.capture() {
                Ok(frame) => frame,
                Err(_) => return false,
            };
            let value = crate::ocr::recognize(
                &self.root,
                &frame,
                Some(region),
                &self.language,
                &self.engine,
            );
            let present = value
                .ok()
                .and_then(|value| value.get("lines").cloned())
                .and_then(|lines| {
                    lines
                        .as_array()
                        .map(|lines| lines.iter().map(found_from_line).any(|found| found.text.contains(keyword)))
                })
                .unwrap_or(false);
            if !present {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn read_slot_grid(&self, slots: usize, region: Region, _timeout: Duration) -> SlotGrid {
        let mut cells = vec![None; slots];
        let Ok(frame) = self.capture() else {
            return SlotGrid { cells };
        };
        let (rows, cols) = crate::slot_grid::infer_layout(
            slots,
            (region.x, region.y, region.width, region.height),
        );
        let config = crate::slot_grid::GridConfig {
            rows,
            cols,
            ..Default::default()
        };
        let detected =
            crate::slot_grid::detect_grid(&frame, (region.x, region.y, region.width, region.height), &config);
        for (index, (rect, occupied)) in detected.into_iter().take(slots).enumerate() {
            if occupied {
                cells[index] = Some(Found {
                    x: rect.x as f32 + rect.width as f32 / 2.0,
                    y: rect.y as f32 + rect.height as f32 / 2.0,
                    width: rect.width as f32,
                    height: rect.height as f32,
                    confidence: 1.0,
                    text: String::new(),
                });
            }
        }
        SlotGrid { cells }
    }

    fn region_centroid(&self, region: Region, _timeout: Duration) -> Option<Found> {
        // 需要目标颜色参数，当前契约不含颜色；由专用节点/接口处理。
        let frame = self.capture().ok()?;
        if region.width == 0 || region.height == 0 {
            return None;
        }
        let center = (
            region.x as f32 + region.width as f32 / 2.0,
            region.y as f32 + region.height as f32 / 2.0,
        );
        let _ = frame;
        Some(Found::at(center.0, center.1, 0.0))
    }

    fn color(&self, x: u32, y: u32, _timeout: Duration) -> Option<PixelColor> {
        let frame = self.capture().ok()?;
        let pixel = crate::pixel_ops::color_at(&frame, x, y).ok()?;
        Some(PixelColor {
            r: pixel[0],
            g: pixel[1],
            b: pixel[2],
        })
    }
}

/// 基于 SendInput 的输入后端，并跟踪按下状态以便 `release_all`。
#[derive(Debug, Default)]
pub struct WinInput {
    keys: Mutex<HashSet<u16>>,
}

impl WinInput {
    fn remember_down(&self, vk: u16) {
        if let Ok(mut keys) = self.keys.lock() {
            keys.insert(vk);
        }
    }

    fn remember_up(&self, vk: u16) {
        if let Ok(mut keys) = self.keys.lock() {
            keys.remove(&vk);
        }
    }
}

impl InputBackend for WinInput {
    fn name(&self) -> &'static str {
        "bridge-win"
    }

    fn tap(&self, key_code: u16) -> Result<(), InputError> {
        crate::win::key_event(key_code, true).map_err(InputError::Backend)?;
        crate::win::key_event(key_code, false).map_err(InputError::Backend)
    }

    fn down(&self, key_code: u16) -> Result<(), InputError> {
        crate::win::key_event(key_code, true).map_err(InputError::Backend)?;
        self.remember_down(key_code);
        Ok(())
    }

    fn up(&self, key_code: u16) -> Result<(), InputError> {
        crate::win::key_event(key_code, false).map_err(InputError::Backend)?;
        self.remember_up(key_code);
        Ok(())
    }

    fn mouse_click(&self, button: u16, x: i32, y: i32) -> Result<(), InputError> {
        let name = match button {
            1 => "left",
            2 => "right",
            3 => "middle",
            _ => "left",
        };
        crate::win::click_at(x, y, name, 1, 0, &|| false).map_err(InputError::Backend)?;
        Ok(())
    }

    fn mouse_move(&self, x: i32, y: i32) -> Result<(), InputError> {
        crate::win::move_to(x, y).map_err(InputError::Backend)
    }

    fn release_all(&self) -> Result<(), InputError> {
        let keys: Vec<u16> = self
            .keys
            .lock()
            .map(|keys| keys.iter().copied().collect())
            .unwrap_or_default();
        for key in keys {
            let _ = crate::win::key_event(key, false);
            self.remember_up(key);
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// 运行状态与接口
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct Progress {
    running: bool,
    mode: String,
    status: String,
    entered: Vec<String>,
    last_delta: Option<String>,
    notifications: Vec<String>,
    errors: Vec<String>,
    paused_at: Option<String>,
}

fn progress_arc() -> &'static Arc<Mutex<Progress>> {
    static SLOT: OnceLock<Arc<Mutex<Progress>>> = OnceLock::new();
    SLOT.get_or_init(|| Arc::new(Mutex::new(Progress::default())))
}

static STOP: AtomicBool = AtomicBool::new(false);

/// 请求停止当前工作流（供热键/急停使用）。
pub fn request_stop() {
    STOP.store(true, Ordering::SeqCst);
}

/// 是否已请求停止（仅测试使用）。
#[cfg(test)]
pub fn stop_requested() -> bool {
    STOP.load(Ordering::SeqCst)
}

#[cfg(test)]
pub fn reset_stop() {
    STOP.store(false, Ordering::SeqCst);
}

struct StopFlag;

impl InterruptFlag for StopFlag {
    fn is_interrupted(&self) -> bool {
        STOP.load(Ordering::SeqCst)
    }
}

struct ProgressSink {
    progress: Arc<Mutex<Progress>>,
}

impl WorkflowSink for ProgressSink {
    fn emit_delta(&self, delta: &RuntimeStateDelta) {
        if let Ok(mut progress) = self.progress.lock() {
            progress.last_delta = Some(format!(
                "{} {} {}",
                delta.node_id, delta.phase, delta.detail
            ));
            if delta.phase == "entered" && !progress.entered.contains(&delta.node_id) {
                progress.entered.push(delta.node_id.clone());
            }
        }
    }

    fn emit_notification(&self, content: &str) {
        if let Ok(mut progress) = self.progress.lock() {
            progress.notifications.push(content.to_owned());
            progress.notifications.truncate(32);
        }
    }
}

fn dry_run(workflow: &WorkflowIR) -> RunReport {
    let root = crate::state::root_dir();
    let vision: Arc<dyn VisionBackend> = Arc::new(anhei_miaomiao_vision::StubVision::default());
    let ai = Arc::new(RuleEngine::new());
    let input: Arc<dyn InputBackend> = Arc::new(WinInput::default());
    let sink: Arc<dyn WorkflowSink> = Arc::new(RecordingSink::default());
    let runner = Runner::new(vision, ai, input, sink);
    let _ = root;
    runner.run(workflow, RunMode::DryRun)
}

fn status_payload() -> Value {
    let progress = match progress_arc().lock() {
        Ok(progress) => progress.clone(),
        Err(_) => return json!({ "ok": false, "error": "工作流状态锁不可用" }),
    };
    json!({
        "ok": true,
        "running": progress.running,
        "mode": progress.mode,
        "status": progress.status,
        "entered": progress.entered,
        "lastDelta": progress.last_delta,
        "notifications": progress.notifications,
        "errors": progress.errors,
        "pausedAt": progress.paused_at,
    })
}

/// `GET /api/workflow/list`
pub fn list_handler(_request: &crate::Request) -> Value {
    json!({ "ok": true, "dir": store_dir().to_string_lossy(), "workflows": list() })
}

/// `GET /api/workflow/get?name=...`
pub fn get_handler(request: &crate::Request) -> Value {
    let name = match request.param("name").map(validate_name).transpose() {
        Ok(Some(name)) => name,
        Ok(None) => return json!({ "ok": false, "error": "name 必填" }),
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    match load(&store_dir(), &name) {
        Ok(workflow) => json!({ "ok": true, "name": name, "workflow": workflow }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

/// `POST /api/workflow/save` `{name, workflow}`
pub fn save_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let name = match value
        .get("name")
        .and_then(|item| item.as_str())
        .map(validate_name)
        .transpose()
    {
        Ok(Some(name)) => name,
        Ok(None) => return json!({ "ok": false, "error": "name 必填" }),
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let workflow = match value.get("workflow") {
        Some(workflow) => match parse_workflow(workflow) {
            Ok(workflow) => workflow,
            Err(error) => return json!({ "ok": false, "error": error }),
        },
        None => return json!({ "ok": false, "error": "workflow 必填" }),
    };
    match save(&store_dir(), &name, &workflow) {
        Ok(path) => json!({ "ok": true, "name": name, "path": path.to_string_lossy() }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

/// `POST /api/workflow/delete` `{name}`
pub fn delete_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let name = match value
        .get("name")
        .and_then(|item| item.as_str())
        .map(validate_name)
        .transpose()
    {
        Ok(Some(name)) => name,
        Ok(None) => return json!({ "ok": false, "error": "name 必填" }),
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    match delete(&store_dir(), &name) {
        Ok(deleted) => json!({ "ok": true, "deleted": deleted, "name": name }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

/// `POST /api/workflow/validate` `{workflow}` 或 `{name}`
pub fn validate_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    match workflow_from_request(&value) {
        Ok((workflow, name)) => json!({
            "ok": true,
            "valid": true,
            "name": name,
            "nodes": workflow.nodes.len(),
            "edges": workflow.edges.len(),
        }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

/// `POST /api/workflow/dry-run` `{workflow}` 或 `{name}`
pub fn dry_run_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let (workflow, name) = match workflow_from_request(&value) {
        Ok(parsed) => parsed,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let report = dry_run(&workflow);
    json!({ "ok": true, "name": name, "report": report })
}

/// `POST /api/workflow/run` `{workflow|name, mode?:"normal|dry", startNode?, confirm}`
pub fn run_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    if let Err(error) = crate::require_confirm(&value) {
        return json!({ "ok": false, "error": error });
    }
    let (workflow, name) = match workflow_from_request(&value) {
        Ok(parsed) => parsed,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let mode = match value
        .get("mode")
        .and_then(|item| item.as_str())
        .unwrap_or("normal")
        .to_ascii_lowercase()
        .as_str()
    {
        "dry" | "dryrun" | "dry-run" => RunMode::DryRun,
        "normal" | "run" => RunMode::Normal,
        other => return json!({ "ok": false, "error": format!("mode 不支持：{other}") }),
    };
    {
        let progress = match progress_arc().lock() {
            Ok(progress) => progress,
            Err(_) => return json!({ "ok": false, "error": "工作流状态锁不可用" }),
        };
        if progress.running {
            return json!({ "ok": false, "error": "已有工作流在运行，请先停止" });
        }
    }
    STOP.store(false, Ordering::SeqCst);
    {
        let mut progress = match progress_arc().lock() {
            Ok(progress) => progress,
            Err(_) => return json!({ "ok": false, "error": "工作流状态锁不可用" }),
        };
        *progress = Progress {
            running: true,
            mode: format!("{mode:?}"),
            status: "running".to_owned(),
            ..Progress::default()
        };
    }
    let start_node = value
        .get("startNode")
        .and_then(|item| item.as_str())
        .map(str::to_owned);
    let workflow_clone = workflow.clone();
    let running_name = name.clone();
    std::thread::spawn(move || {
        let root = crate::state::root_dir();
        let vision: Arc<dyn VisionBackend> = Arc::new(BridgeVision::new(root));
        let ai = Arc::new(RuleEngine::new());
        let input: Arc<dyn InputBackend> = Arc::new(WinInput::default());
        let sink: Arc<dyn WorkflowSink> = Arc::new(ProgressSink {
            progress: Arc::clone(progress_arc()),
        });
        let runner = Runner::new(vision, ai, input, sink);
        let report = match start_node.as_deref() {
            Some(start) => {
                runner.run_from_with_interrupt(&workflow_clone, mode, start, &StopFlag)
            }
            None => runner.run_with_interrupt(&workflow_clone, mode, &StopFlag),
        };
        let status = format!("{:?}", report.status);
        if let Ok(mut progress) = progress_arc().lock() {
            progress.running = false;
            progress.status = status;
            progress.entered = report.entered;
            progress.errors = report.errors;
            progress.paused_at = report.paused_at;
            progress.mode = format!("{mode:?}");
        }
        let _ = running_name;
    });
    json!({ "ok": true, "running": true, "name": name, "mode": format!("{mode:?}") })
}

/// `POST /api/workflow/stop`
pub fn stop_handler(_request: &crate::Request) -> Value {
    STOP.store(true, Ordering::SeqCst);
    json!({ "ok": true, "stopping": true })
}

/// `GET /api/workflow/status`
pub fn status_handler(_request: &crate::Request) -> Value {
    status_payload()
}

#[cfg(test)]
mod tests {
    use super::{delete, load, save, validate_name, workflow_path};
    use anhei_miaomiao_domain::workflow::WorkflowIR;
    use serde_json::json;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "anhei-workflow-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn sample() -> WorkflowIR {
        serde_json::from_value(json!({
            "schemaVersion": 1,
            "id": "wf-test",
            "name": "测试工作流",
            "nodes": [
                {"id": "t", "kind": "timer", "config": {"intervalMs": 1}},
                {"id": "stop", "kind": "stop", "config": {}}
            ],
            "edges": [{"from": "t", "to": "stop"}]
        }))
        .expect("workflow")
    }

    #[test]
    fn rejects_path_traversal_names() {
        assert!(validate_name("demo").is_ok());
        assert!(validate_name("../evil").is_err());
        assert!(validate_name("a/b").is_err());
        assert!(validate_name("").is_err());
        assert!(workflow_path(std::path::Path::new("x"), "../evil").is_err());
    }

    #[test]
    fn save_load_delete_roundtrip() {
        let dir = temp_dir("roundtrip");
        let path = save(&dir, "demo", &sample()).expect("save");
        assert!(path.ends_with("demo.json"));
        let loaded = load(&dir, "demo").expect("load");
        assert_eq!(loaded.nodes.len(), 2);
        assert!(delete(&dir, "demo").expect("delete"));
        assert!(load(&dir, "demo").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_workflow_is_rejected_on_save() {
        let dir = temp_dir("invalid");
        let mut workflow = sample();
        workflow.nodes.push(anhei_miaomiao_domain::workflow::WorkflowNode {
            id: "x".to_owned(),
            kind: anhei_miaomiao_domain::workflow::NodeKind::Unknown,
            name: String::new(),
            config: json!({}),
            timeout_ms: 0,
        });
        assert!(save(&dir, "bad", &workflow).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
