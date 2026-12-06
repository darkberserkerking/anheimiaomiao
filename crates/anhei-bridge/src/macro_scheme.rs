//! 宏方案桥接口：本地存储 + 按方案运行（时间线调度器）。
//!
//! 运行复用 `anhei-miaomiao-macro` 的 `Scheduler`（时间线/定时动作/循环/急停），
//! 输入走 SendInput；只读写本地 `data/macro/*.json`，不联网。

use anhei_miaomiao_domain::scheme::Scheme;
use anhei_miaomiao_macro::{
    CombatSnapshot, ExecutionMode, MacroPhase, MacroStatus, Scheduler, StatusEmitter,
};
use anhei_miaomiao_input::InputBackend;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// 方案存储目录：`<repo>/data/macro`。
pub fn store_dir() -> PathBuf {
    crate::state::root_dir().join("data").join("macro")
}

/// 文件路径：`<dir>/<name>.json`。
pub fn scheme_path(dir: &Path, name: &str) -> Result<PathBuf, String> {
    Ok(dir.join(format!("{}.json", crate::workflow_api::validate_name(name)?)))
}

/// 解析宏方案（字段全部容忍缺失）。
pub fn parse_scheme(value: &Value) -> Result<Scheme, String> {
    serde_json::from_value(value.clone()).map_err(|error| format!("宏方案格式错误：{error}"))
}

/// 读取本地方案。
pub fn load(dir: &Path, name: &str) -> Result<Scheme, String> {
    let path = scheme_path(dir, name)?;
    let text = std::fs::read_to_string(&path).map_err(|error| format!("读取宏方案失败：{error}"))?;
    let value: Value = serde_json::from_str(&text).map_err(|error| format!("方案文件不是合法 JSON：{error}"))?;
    parse_scheme(&value)
}

/// 原子保存本地方案。
pub fn save(dir: &Path, name: &str, scheme: &Scheme) -> Result<PathBuf, String> {
    let path = scheme_path(dir, name)?;
    std::fs::create_dir_all(dir).map_err(|error| format!("创建方案目录失败：{error}"))?;
    let temp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(scheme).map_err(|error| format!("序列化方案失败：{error}"))?;
    std::fs::write(&temp, text).map_err(|error| format!("写方案失败：{error}"))?;
    std::fs::rename(&temp, &path).map_err(|error| {
        let _ = std::fs::remove_file(&temp);
        format!("替换方案失败：{error}")
    })?;
    Ok(path)
}

/// 删除本地方案。
pub fn delete(dir: &Path, name: &str) -> Result<bool, String> {
    let path = scheme_path(dir, name)?;
    match std::fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!("删除方案失败：{error}")),
    }
}

/// 列出本地方案。
pub fn list() -> Vec<Value> {
    let dir = store_dir();
    let mut items = Vec::new();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return items;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(file_name) = path.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        let Some(stem) = file_name.strip_suffix(".json") else {
            continue;
        };
        if crate::workflow_api::validate_name(stem).is_err() {
            continue;
        }
        let meta = entry.metadata().ok();
        let text = std::fs::read_to_string(&path).ok();
        let parsed = text
            .as_deref()
            .and_then(|text| serde_json::from_str::<Value>(text).ok())
            .and_then(|value| serde_json::from_value::<Scheme>(value).ok());
        let (scheme_name, enabled, rotation_steps, timed_actions) = parsed
            .map(|scheme| {
                (
                    scheme.name,
                    scheme.enabled,
                    scheme.rotation_steps.len(),
                    scheme.timed_actions.len(),
                )
            })
            .unwrap_or_default();
        items.push(json!({
            "name": stem,
            "schemeName": scheme_name,
            "enabled": enabled,
            "rotationSteps": rotation_steps,
            "timedActions": timed_actions,
            "path": path.to_string_lossy(),
            "bytes": meta.as_ref().map(|meta| meta.len()).unwrap_or(0),
            "modifiedMs": meta
                .and_then(|meta| meta.modified().ok())
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| duration.as_millis())
                .unwrap_or(0),
        }));
    }
    items.sort_by(|left, right| right["modifiedMs"].as_u64().cmp(&left["modifiedMs"].as_u64()));
    items
}

// ---------------------------------------------------------------------------
// 运行状态
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct SchemeProgress {
    running: bool,
    phase: String,
    ticks: u64,
    actions: u64,
    last_entry: Option<String>,
    error: Option<String>,
    mode: String,
    dry_run: bool,
}

fn progress_arc() -> &'static Arc<Mutex<SchemeProgress>> {
    static SLOT: OnceLock<Arc<Mutex<SchemeProgress>>> = OnceLock::new();
    SLOT.get_or_init(|| Arc::new(Mutex::new(SchemeProgress::default())))
}

static STOP: AtomicBool = AtomicBool::new(false);

/// 请求停止当前宏方案（供热键/急停使用）。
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

struct ProgressEmitter {
    progress: Arc<Mutex<SchemeProgress>>,
}

impl StatusEmitter for ProgressEmitter {
    fn emit_status(&self, status: &MacroStatus) {
        if let Ok(mut progress) = self.progress.lock() {
            progress.phase = phase_label(status.phase);
        }
    }
}

fn phase_label(phase: MacroPhase) -> String {
    match phase {
        MacroPhase::Idle => "idle",
        MacroPhase::Running => "running",
        MacroPhase::Paused => "paused",
        MacroPhase::Stopped => "stopped",
    }
    .to_owned()
}

fn mode_label(mode: ExecutionMode) -> &'static str {
    match mode {
        ExecutionMode::Compat => "compat",
        ExecutionMode::Turbo => "turbo",
    }
}

fn progress_payload() -> Value {
    let progress = match progress_arc().lock() {
        Ok(progress) => progress.clone(),
        Err(_) => return json!({ "ok": false, "error": "宏方案状态锁不可用" }),
    };
    json!({
        "ok": true,
        "running": progress.running,
        "phase": progress.phase,
        "ticks": progress.ticks,
        "actions": progress.actions,
        "lastEntry": progress.last_entry,
        "error": progress.error,
        "mode": progress.mode,
        "dryRun": progress.dry_run,
    })
}

fn scheme_from_request(value: &Value) -> Result<(Scheme, Option<String>), String> {
    if let Some(scheme) = value.get("scheme") {
        let parsed = parse_scheme(scheme)?;
        let name = value
            .get("name")
            .and_then(|item| item.as_str())
            .map(crate::workflow_api::validate_name)
            .transpose()?;
        return Ok((parsed, name));
    }
    let name = value
        .get("name")
        .and_then(|item| item.as_str())
        .map(crate::workflow_api::validate_name)
        .transpose()?
        .ok_or_else(|| "需要 scheme 或 name".to_owned())?;
    let scheme = load(&store_dir(), &name)?;
    Ok((scheme, Some(name)))
}

// ---------------------------------------------------------------------------
// 接口
// ---------------------------------------------------------------------------

/// `GET /api/macro/scheme/list`
pub fn list_handler(_request: &crate::Request) -> Value {
    json!({ "ok": true, "dir": store_dir().to_string_lossy(), "schemes": list() })
}

/// `GET /api/macro/scheme/get?name=...`
pub fn get_handler(request: &crate::Request) -> Value {
    let name = match request
        .param("name")
        .map(crate::workflow_api::validate_name)
        .transpose()
    {
        Ok(Some(name)) => name,
        Ok(None) => return json!({ "ok": false, "error": "name 必填" }),
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    match load(&store_dir(), &name) {
        Ok(scheme) => json!({ "ok": true, "name": name, "scheme": scheme }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

/// `POST /api/macro/scheme/save` `{name, scheme}`
pub fn save_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let name = match value
        .get("name")
        .and_then(|item| item.as_str())
        .map(crate::workflow_api::validate_name)
        .transpose()
    {
        Ok(Some(name)) => name,
        Ok(None) => return json!({ "ok": false, "error": "name 必填" }),
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let scheme = match value.get("scheme") {
        Some(scheme) => match parse_scheme(scheme) {
            Ok(scheme) => scheme,
            Err(error) => return json!({ "ok": false, "error": error }),
        },
        None => return json!({ "ok": false, "error": "scheme 必填" }),
    };
    match save(&store_dir(), &name, &scheme) {
        Ok(path) => json!({ "ok": true, "name": name, "path": path.to_string_lossy() }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

/// `POST /api/macro/scheme/delete` `{name}`
pub fn delete_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let name = match value
        .get("name")
        .and_then(|item| item.as_str())
        .map(crate::workflow_api::validate_name)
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

/// `POST /api/macro/scheme/run` `{name|scheme, mode?:compat|turbo, confirm}`
pub fn run_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    if let Err(error) = crate::require_confirm(&value) {
        return json!({ "ok": false, "error": error });
    }
    let (scheme, name) = match scheme_from_request(&value) {
        Ok(parsed) => parsed,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    if !scheme.enabled {
        return json!({ "ok": false, "error": "方案未启用：请先在方案里开启" });
    }
    let dry_run = value.get("dryRun").and_then(|item| item.as_bool()).unwrap_or(false);
    let mode = match value
        .get("mode")
        .and_then(|item| item.as_str())
        .unwrap_or("compat")
        .to_ascii_lowercase()
        .as_str()
    {
        "compat" | "8ms" | "normal" => ExecutionMode::Compat,
        "turbo" | "1ms" | "fast" => ExecutionMode::Turbo,
        other => return json!({ "ok": false, "error": format!("mode 不支持：{other}") }),
    };
    {
        let progress = match progress_arc().lock() {
            Ok(progress) => progress,
            Err(_) => return json!({ "ok": false, "error": "宏方案状态锁不可用" }),
        };
        if progress.running {
            return json!({ "ok": false, "error": "已有宏方案在运行，请先停止" });
        }
    }
    STOP.store(false, Ordering::SeqCst);
    {
        let mut progress = match progress_arc().lock() {
            Ok(progress) => progress,
            Err(_) => return json!({ "ok": false, "error": "宏方案状态锁不可用" }),
        };
        *progress = SchemeProgress {
            running: true,
            phase: "starting".to_owned(),
            mode: mode_label(mode).to_owned(),
            dry_run,
            ..SchemeProgress::default()
        };
    }
    let running_name = name.clone();
    std::thread::spawn(move || {
        let input: Arc<dyn InputBackend> = if dry_run {
            Arc::new(anhei_miaomiao_input::MockBackend::default())
        } else {
            Arc::new(crate::workflow_api::WinInput::default())
        };
        let emitter: Arc<dyn StatusEmitter> = Arc::new(ProgressEmitter {
            progress: Arc::clone(progress_arc()),
        });
        let scheduler = Scheduler::new(input, emitter);
        scheduler.set_execution_mode(mode);
        scheduler.set_loop_enabled(true);
        if let Err(error) = scheduler.start(scheme) {
            if let Ok(mut progress) = progress_arc().lock() {
                progress.running = false;
                progress.phase = "error".to_owned();
                progress.error = Some(format!("启动失败：{error}"));
            }
            return;
        }
        let snapshot = CombatSnapshot::new(9, "game.exe", 100);
        let tick_ms = mode.tick_ms();
        loop {
            if STOP.load(Ordering::SeqCst) {
                break;
            }
            if let Ok(mut progress) = progress_arc().lock() {
                progress.phase = phase_label(scheduler.phase());
            }
            match scheduler.tick(&snapshot) {
                Ok(entries) => {
                    if let Ok(mut progress) = progress_arc().lock() {
                        progress.ticks += 1;
                        progress.actions += entries.len() as u64;
                        if let Some(entry) = entries.last() {
                            progress.last_entry = Some(format!("{} @{}ms", entry.source, entry.at_ms));
                        }
                    }
                }
                Err(error) => {
                    if let Ok(mut progress) = progress_arc().lock() {
                        progress.error = Some(format!("调度失败：{error}"));
                    }
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(tick_ms.max(1)));
        }
        let _ = scheduler.stop();
        if let Ok(mut progress) = progress_arc().lock() {
            progress.running = false;
            progress.phase = "stopped".to_owned();
        }
        let _ = running_name;
    });
    json!({ "ok": true, "running": true, "name": name, "mode": mode_label(mode), "dryRun": dry_run })
}

/// `POST /api/macro/scheme/stop`
pub fn stop_handler(_request: &crate::Request) -> Value {
    STOP.store(true, Ordering::SeqCst);
    json!({ "ok": true, "stopping": true })
}

/// `GET /api/macro/scheme/status`
pub fn status_handler(_request: &crate::Request) -> Value {
    progress_payload()
}

#[cfg(test)]
mod tests {
    use super::{delete, load, parse_scheme, save, scheme_path, store_dir};
    use anhei_miaomiao_domain::scheme::Scheme;
    use serde_json::json;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("anhei-macro-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn sample() -> Scheme {
        Scheme {
            id: "scheme-test".to_owned(),
            name: "测试方案".to_owned(),
            enabled: true,
            ..Scheme::default()
        }
    }

    #[test]
    fn rejects_bad_names_and_paths() {
        assert!(scheme_path(std::path::Path::new("x"), "../evil").is_err());
        assert!(scheme_path(std::path::Path::new("x"), "a/b").is_err());
        assert!(scheme_path(std::path::Path::new("x"), "").is_err());
    }

    #[test]
    fn save_load_delete_roundtrip() {
        let dir = temp_dir("roundtrip");
        let path = save(&dir, "demo", &sample()).expect("save");
        assert!(path.ends_with("demo.json"));
        let loaded = load(&dir, "demo").expect("load");
        assert_eq!(loaded.name, "测试方案");
        assert!(delete(&dir, "demo").expect("delete"));
        assert!(load(&dir, "demo").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tolerant_parse_accepts_partial_scheme() {
        let parsed = parse_scheme(&json!({"name": "x"})).expect("parse");
        assert_eq!(parsed.name, "x");
        assert!(!parsed.enabled);
        // 领域层是容错反序列化：非对象输入会退化为默认方案，不 panic。
        let fallback = parse_scheme(&json!(["not-an-object"])).expect("tolerant parse");
        assert!(!fallback.enabled);
    }

    #[test]
    fn store_dir_is_local_and_under_data() {
        let dir = store_dir();
        assert!(dir.ends_with("data\\macro") || dir.ends_with("data/macro"));
    }
}
