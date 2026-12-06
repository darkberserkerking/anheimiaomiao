//! 键鼠录制：Windows 低级钩子采集真实键鼠事件，可导出为宏方案。
//!
//! 纯逻辑（事件序列→宏方案、左键过滤、存储）可单测；钩子安装仅 Windows。
//! 安全规则：默认不录制鼠标左键（与原版「快捷键录制禁止左键」一致），避免误触。

use anhei_miaomiao_domain::scheme::{RotationStep, Scheme};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// 录制事件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedEvent {
    /// key-down / key-up / mouse-down / mouse-up / mouse-wheel。
    pub kind: String,
    /// 键码（键盘事件）。
    #[serde(default)]
    pub vk: u16,
    /// 鼠标键（left/right/middle）。
    #[serde(default)]
    pub button: String,
    /// 滚轮/鼠标附加数据。
    #[serde(default)]
    pub data: i32,
    /// 相对开始录制的毫秒时间。
    #[serde(default)]
    pub at_ms: u64,
}

impl RecordedEvent {
    pub fn key(kind: &str, vk: u16, at_ms: u64) -> Self {
        Self {
            kind: kind.to_owned(),
            vk,
            button: String::new(),
            data: 0,
            at_ms,
        }
    }

    pub fn mouse(kind: &str, button: &str, data: i32, at_ms: u64) -> Self {
        Self {
            kind: kind.to_owned(),
            vk: 0,
            button: button.to_owned(),
            data,
            at_ms,
        }
    }
}

/// 是否记录该事件：默认过滤鼠标左键。
pub fn should_record(event: &RecordedEvent, allow_left_mouse: bool) -> bool {
    if allow_left_mouse {
        return true;
    }
    !(event.kind.starts_with("mouse") && event.button == "left")
}

/// 虚拟键码 → 宏方案按键名；不支持返回 None。
pub fn vk_label(vk: u16) -> Option<String> {
    let code = vk as u8;
    let label = match code {
        b'A'..=b'Z' | b'0'..=b'9' => return Some((code as char).to_string()),
        0x20 => "SPACE",
        0x09 => "TAB",
        0x0D => "ENTER",
        0x1B => "ESC",
        0x10 => "SHIFT",
        0x11 => "CTRL",
        0x12 => "ALT",
        0x70 => "F1",
        0x71 => "F2",
        0x72 => "F3",
        0x73 => "F4",
        0x74 => "F5",
        0x75 => "F6",
        0x76 => "F7",
        0x77 => "F8",
        0x78 => "F9",
        0x79 => "F10",
        0x7A => "F11",
        0x7B => "F12",
        _ => return None,
    };
    Some(label.to_owned())
}

/// 事件序列 → 宏方案（只转换键盘事件；鼠标事件计入 ignored_mouse）。
///
/// 延时按「相对上一条保留事件」计算，保持按住/抬起顺序。
pub fn events_to_scheme(name: &str, events: &[RecordedEvent]) -> (Scheme, usize, usize) {
    let mut steps = Vec::new();
    let mut ignored_mouse = 0usize;
    let mut ignored_keys = 0usize;
    let mut last_ms = 0u64;
    for event in events {
        if event.kind.starts_with("mouse") {
            ignored_mouse += 1;
            continue;
        }
        let (action, vk) = match event.kind.as_str() {
            "key-down" => ("down", event.vk),
            "key-up" => ("up", event.vk),
            _ => {
                ignored_keys += 1;
                continue;
            }
        };
        let Some(key) = vk_label(vk) else {
            ignored_keys += 1;
            continue;
        };
        let delay = event.at_ms.saturating_sub(last_ms);
        last_ms = event.at_ms;
        steps.push(RotationStep {
            id: format!("r{}", steps.len() + 1),
            action: action.to_owned(),
            key: key.to_owned(),
            delay_ms: delay,
            enabled: true,
        });
    }
    let scheme = Scheme {
        id: format!("record-{}", name),
        name: name.to_owned(),
        enabled: true,
        rotation_steps: steps,
        ..Scheme::default()
    };
    (scheme, ignored_mouse, ignored_keys)
}

/// 录制存储目录：`<repo>/data/recordings`。
pub fn store_dir() -> std::path::PathBuf {
    crate::state::root_dir().join("data").join("recordings")
}

/// 保存录制到本地：`<dir>/<name>.json`（原子写）。
pub fn save_recording(
    dir: &std::path::Path,
    name: &str,
    events: &[RecordedEvent],
    allow_left_mouse: bool,
) -> Result<std::path::PathBuf, String> {
    crate::workflow_api::validate_name(name)?;
    std::fs::create_dir_all(dir).map_err(|error| format!("创建录制目录失败：{error}"))?;
    let path = dir.join(format!("{name}.json"));
    let temp = path.with_extension("json.tmp");
    let document = json!({
        "name": name,
        "createdAtMs": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_millis())
            .unwrap_or(0),
        "allowLeftMouse": allow_left_mouse,
        "events": events,
    });
    let text = serde_json::to_string_pretty(&document)
        .map_err(|error| format!("序列化录制失败：{error}"))?;
    std::fs::write(&temp, text).map_err(|error| format!("写录制失败：{error}"))?;
    std::fs::rename(&temp, &path).map_err(|error| {
        let _ = std::fs::remove_file(&temp);
        format!("替换录制失败：{error}")
    })?;
    Ok(path)
}

/// Windows 低级钩子标记：注入事件（避免录制程序自身注入的输入）。
pub const LLKHF_INJECTED_FLAG: u32 = 0x10;
pub const LLMHF_INJECTED_FLAG: u32 = 0x01;

/// 是否为注入事件：键盘看 0x10，鼠标看 0x01。
pub fn is_injected(flags: u32, mouse: bool) -> bool {
    if mouse {
        flags & LLMHF_INJECTED_FLAG != 0
    } else {
        flags & LLKHF_INJECTED_FLAG != 0
    }
}

// ---------------------------------------------------------------------------
// 录制状态（跨平台）
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Clone)]
struct RecorderState {
    recording: bool,
    allow_left_mouse: bool,
    events: Vec<RecordedEvent>,
}

fn state() -> &'static std::sync::Mutex<RecorderState> {
    static SLOT: std::sync::OnceLock<std::sync::Mutex<RecorderState>> = std::sync::OnceLock::new();
    SLOT.get_or_init(|| std::sync::Mutex::new(RecorderState::default()))
}

#[cfg(windows)]
static STARTED_AT: std::sync::OnceLock<std::sync::Mutex<Option<std::time::Instant>>> =
    std::sync::OnceLock::new();

#[cfg(windows)]
fn started_at() -> &'static std::sync::Mutex<Option<std::time::Instant>> {
    STARTED_AT.get_or_init(|| std::sync::Mutex::new(None))
}

#[cfg(windows)]
fn push_event(event: RecordedEvent) {
    if let Ok(mut state) = state().lock() {
        if !state.recording {
            return;
        }
        if !should_record(&event, state.allow_left_mouse) {
            return;
        }
        state.events.push(event);
        if state.events.len() > 20_000 {
            state.events.remove(0);
        }
    }
}

#[cfg(windows)]
fn elapsed_ms() -> u64 {
    started_at()
        .lock()
        .ok()
        .and_then(|start| start.map(|start| start.elapsed().as_millis() as u64))
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Windows 钩子实现
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod imp {
    use super::{elapsed_ms, push_event, started_at, state, RecordedEvent};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, PostThreadMessageW, SetWindowsHookExW,
        TranslateMessage, UnhookWindowsHookEx, KBDLLHOOKSTRUCT, MSLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL,
        WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN,
        WM_MBUTTONUP, WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN,
        WM_SYSKEYUP,
    };
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};

    static RECORDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static THREAD_ID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    fn button_name(code: u32) -> &'static str {
        match code {
            WM_LBUTTONDOWN | WM_LBUTTONUP => "left",
            WM_RBUTTONDOWN | WM_RBUTTONUP => "right",
            _ => "middle",
        }
    }

    unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && RECORDING.load(std::sync::atomic::Ordering::SeqCst) {
            let info = unsafe { *(lparam as *const KBDLLHOOKSTRUCT) };
            if super::is_injected(info.flags, false) {
                return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) };
            }
            let kind = match wparam as u32 {
                WM_KEYDOWN | WM_SYSKEYDOWN => Some("key-down"),
                WM_KEYUP | WM_SYSKEYUP => Some("key-up"),
                _ => None,
            };
            if let Some(kind) = kind {
                push_event(RecordedEvent::key(kind, info.vkCode as u16, elapsed_ms()));
            }
        }
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
    }

    unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && RECORDING.load(std::sync::atomic::Ordering::SeqCst) {
            let info = unsafe { *(lparam as *const MSLLHOOKSTRUCT) };
            if super::is_injected(info.flags, true) {
                return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) };
            }
            let message = wparam as u32;
            let event = match message {
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                    Some(RecordedEvent::mouse("mouse-down", button_name(message), 0, elapsed_ms()))
                }
                WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
                    Some(RecordedEvent::mouse("mouse-up", button_name(message), 0, elapsed_ms()))
                }
                WM_MOUSEWHEEL => {
                    let delta = ((info.mouseData >> 16) & 0xFFFF) as i16 as i32;
                    Some(RecordedEvent::mouse("mouse-wheel", "", delta, elapsed_ms()))
                }
                _ => None,
            };
            if let Some(event) = event {
                push_event(event);
            }
        }
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
    }

    pub fn start(allow_left_mouse: bool) -> Result<(), String> {
        {
            let mut state = state().lock().map_err(|_| "录制状态锁不可用".to_owned())?;
            if state.recording {
                return Err("已在录制中".to_owned());
            }
            state.recording = true;
            state.allow_left_mouse = allow_left_mouse;
            state.events.clear();
        }
        *started_at().lock().map_err(|_| "录制时钟锁不可用".to_owned())? = Some(Instant::now());
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0);
            let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0);
            if keyboard.is_null() || mouse.is_null() {
                if !keyboard.is_null() {
                    UnhookWindowsHookEx(keyboard);
                }
                if !mouse.is_null() {
                    UnhookWindowsHookEx(mouse);
                }
                RECORDING.store(false, std::sync::atomic::Ordering::SeqCst);
                if let Ok(mut state) = state().lock() {
                    state.recording = false;
                }
                let _ = sender.send(Err("SetWindowsHookExW 失败（可能被安全策略/沙箱阻止）".to_owned()));
                return;
            }
            THREAD_ID.store(GetCurrentThreadId(), std::sync::atomic::Ordering::SeqCst);
            RECORDING.store(true, std::sync::atomic::Ordering::SeqCst);
            let _ = sender.send(Ok(()));
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            RECORDING.store(false, std::sync::atomic::Ordering::SeqCst);
            UnhookWindowsHookEx(keyboard);
            UnhookWindowsHookEx(mouse);
        });
        match receiver.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => Err(error),
            Err(_) => {
                if let Ok(mut state) = state().lock() {
                    state.recording = false;
                }
                Err("安装键鼠钩子超时".to_owned())
            }
        }
    }

    pub fn stop() -> bool {
        let was_recording = {
            let mut state = match state().lock() {
                Ok(state) => state,
                Err(_) => return false,
            };
            let was = state.recording;
            state.recording = false;
            was
        };
        if was_recording {
            let thread_id = THREAD_ID.load(std::sync::atomic::Ordering::SeqCst);
            if thread_id != 0 {
                unsafe {
                    PostThreadMessageW(thread_id, WM_QUIT, 0, 0);
                }
            }
        }
        was_recording
    }
}

// ---------------------------------------------------------------------------
// 接口
// ---------------------------------------------------------------------------

/// `POST /api/record/start` `{allowLeftMouse?}`
pub fn start_handler(request: &crate::Request) -> Value {
    let value = crate::payload(request).unwrap_or(Value::Null);
    let allow_left_mouse = value
        .get("allowLeftMouse")
        .and_then(|item| item.as_bool())
        .unwrap_or(false);
    #[cfg(windows)]
    {
        match imp::start(allow_left_mouse) {
            Ok(()) => json!({ "ok": true, "recording": true, "allowLeftMouse": allow_left_mouse }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = allow_left_mouse;
        json!({ "ok": false, "error": "键鼠录制仅支持 Windows" })
    }
}

/// `POST /api/record/stop`
pub fn stop_handler(_request: &crate::Request) -> Value {
    #[cfg(windows)]
    {
        let was_recording = imp::stop();
        json!({ "ok": true, "recording": false, "wasRecording": was_recording })
    }
    #[cfg(not(windows))]
    {
        json!({ "ok": false, "error": "键鼠录制仅支持 Windows" })
    }
}

/// `GET /api/record/status`
pub fn status_handler(_request: &crate::Request) -> Value {
    let state = match state().lock() {
        Ok(state) => state,
        Err(_) => return json!({ "ok": false, "error": "录制状态锁不可用" }),
    };
    let duration_ms = state
        .events
        .last()
        .map(|event| event.at_ms)
        .unwrap_or(0);
    json!({
        "ok": true,
        "recording": state.recording,
        "allowLeftMouse": state.allow_left_mouse,
        "events": state.events.len(),
        "durationMs": duration_ms,
    })
}

/// `POST /api/record/export` `{name?, withScheme?}`
pub fn export_handler(request: &crate::Request) -> Value {
    let value = crate::payload(request).unwrap_or(Value::Null);
    let state = match state().lock() {
        Ok(state) => state.clone(),
        Err(_) => return json!({ "ok": false, "error": "录制状态锁不可用" }),
    };
    let name = value
        .get("name")
        .and_then(|item| item.as_str())
        .unwrap_or("recording");
    if let Err(error) = crate::workflow_api::validate_name(name) {
        return json!({ "ok": false, "error": error });
    }
    let (scheme, ignored_mouse, ignored_keys) = events_to_scheme(name, &state.events);
    json!({
        "ok": true,
        "name": name,
        "events": state.events,
        "allowLeftMouse": state.allow_left_mouse,
        "scheme": scheme,
        "ignoredMouse": ignored_mouse,
        "ignoredKeys": ignored_keys,
    })
}

/// `POST /api/record/save` `{name}`
pub fn save_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let name = value
        .get("name")
        .and_then(|item| item.as_str())
        .unwrap_or("");
    let state = match state().lock() {
        Ok(state) => state.clone(),
        Err(_) => return json!({ "ok": false, "error": "录制状态锁不可用" }),
    };
    match save_recording(&store_dir(), name, &state.events, state.allow_left_mouse) {
        Ok(path) => json!({ "ok": true, "path": path.to_string_lossy(), "events": state.events.len() }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

/// `POST /api/record/clear`
pub fn clear_handler(_request: &crate::Request) -> Value {
    match state().lock() {
        Ok(mut state) => {
            state.events.clear();
            json!({ "ok": true, "cleared": true })
        }
        Err(_) => json!({ "ok": false, "error": "录制状态锁不可用" }),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        events_to_scheme, save_recording, should_record, vk_label, RecordedEvent,
    };
    fn key(kind: &str, vk: u16, at_ms: u64) -> RecordedEvent {
        RecordedEvent::key(kind, vk, at_ms)
    }

    #[test]
    fn filters_left_mouse_by_default() {
        let left = RecordedEvent::mouse("mouse-down", "left", 0, 10);
        assert!(!should_record(&left, false));
        assert!(should_record(&left, true));
        let right = RecordedEvent::mouse("mouse-down", "right", 0, 10);
        assert!(should_record(&right, false));
        let wheel = RecordedEvent::mouse("mouse-wheel", "", 120, 10);
        assert!(should_record(&wheel, false));
    }

    #[test]
    fn converts_keys_to_scheme_with_delays() {
        let events = vec![
            key("key-down", b'A' as u16, 0),
            key("key-up", b'A' as u16, 100),
            key("key-down", 0x70, 150),
            key("key-up", 0x70, 200),
        ];
        let (scheme, ignored_mouse, ignored_keys) = events_to_scheme("demo", &events);
        assert_eq!(ignored_mouse, 0);
        assert_eq!(ignored_keys, 0);
        let steps = &scheme.rotation_steps;
        assert_eq!(steps.len(), 4);
        assert_eq!((steps[0].action.as_str(), steps[0].key.as_str(), steps[0].delay_ms), ("down", "A", 0));
        assert_eq!((steps[1].action.as_str(), steps[1].delay_ms), ("up", 100));
        assert_eq!((steps[2].key.as_str(), steps[2].delay_ms), ("F1", 50));
        assert!(scheme.enabled);
    }

    #[test]
    fn skips_mouse_and_unknown_keys() {
        let events = vec![
            RecordedEvent::mouse("mouse-down", "left", 0, 0),
            RecordedEvent::mouse("mouse-up", "left", 0, 10),
            key("key-down", 0xE8, 20),
            key("key-down", b'B' as u16, 30),
        ];
        let (scheme, ignored_mouse, ignored_keys) = events_to_scheme("demo", &events);
        assert_eq!(ignored_mouse, 2);
        assert_eq!(ignored_keys, 1);
        assert_eq!(scheme.rotation_steps.len(), 1);
        assert_eq!(scheme.rotation_steps[0].key, "B");
    }

    #[test]
    fn filters_injected_events() {
        assert!(!super::is_injected(0, false));
        assert!(super::is_injected(super::LLKHF_INJECTED_FLAG, false));
        assert!(!super::is_injected(super::LLKHF_INJECTED_FLAG, true));
        assert!(super::is_injected(super::LLMHF_INJECTED_FLAG, true));
        assert!(!super::is_injected(0, true));
    }

    #[test]
    fn key_labels_are_stable() {
        assert_eq!(vk_label(b'A' as u16).as_deref(), Some("A"));
        assert_eq!(vk_label(b'7' as u16).as_deref(), Some("7"));
        assert_eq!(vk_label(0x7B).as_deref(), Some("F12"));
        assert_eq!(vk_label(0x20).as_deref(), Some("SPACE"));
        assert_eq!(vk_label(0xE8), None);
    }

    #[test]
    fn saves_recording_atomically() {
        let dir = std::env::temp_dir().join(format!("anhei-rec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let events = vec![key("key-down", b'A' as u16, 0)];
        let path = save_recording(&dir, "demo", &events, false).expect("save");
        assert!(path.ends_with("demo.json"));
        let text = std::fs::read_to_string(&path).expect("read");
        let value: serde_json::Value = serde_json::from_str(&text).expect("json");
        assert_eq!(value["events"].as_array().map(|items| items.len()), Some(1));
        assert!(save_recording(&dir, "../evil", &events, false).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
