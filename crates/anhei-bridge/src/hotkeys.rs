//! 全局热键：注册系统级热键并分发到本地动作（停止宏方案/工作流/连点器/全部）。
//!
//! 纯解析逻辑可在任意平台单测；真实注册用 `RegisterHotKey` + 隐藏窗口消息循环（仅 Windows）。
//! 热键只做「停止/急停」这类安全动作，不提供任意脚本执行。

use serde_json::{json, Value};

/// 解析出的热键：修饰键与虚拟键码。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedHotkey {
    pub modifiers: u32,
    pub vk: u32,
}

/// 允许的动作（全部为本地安全动作）。
pub const ACTIONS: [&str; 5] = ["macro-stop", "workflow-stop", "clicker-stop", "compass-toggle", "all-stop"];

/// 解析热键文本：`CTRL+F12`、`ALT+D`、`F8`、`SHIFT+CTRL+F1`。
///
/// 修饰键：CTRL/CONTROL、ALT、SHIFT、WIN；主键：A–Z、0–9、F1–F12 与常用键。
pub fn parse_hotkey(text: &str) -> Result<ParsedHotkey, String> {
    let normalized = text.trim();
    if normalized.is_empty() || normalized.len() > 64 {
        return Err("hotkey 必填且不超过 64 字符".to_owned());
    }
    let mut modifiers = 0u32;
    let mut key: Option<u32> = None;
    for part in normalized.split('+').map(str::trim) {
        if part.is_empty() {
            return Err("hotkey 含有空段".to_owned());
        }
        let upper = part.to_ascii_uppercase();
        let modifier = match upper.as_str() {
            "CTRL" | "CONTROL" => Some(1u32),
            "ALT" => Some(2),
            "SHIFT" => Some(4),
            "WIN" | "WINDOWS" | "META" => Some(8),
            _ => None,
        };
        if let Some(bit) = modifier {
            if modifiers & bit != 0 {
                return Err(format!("热键修饰键重复：{part}"));
            }
            modifiers |= bit;
            continue;
        }
        if key.is_some() {
            return Err("hotkey 只能有一个主键".to_owned());
        }
        key = Some(key_code(&upper)?);
    }
    let vk = key.ok_or_else(|| "hotkey 缺少主键".to_owned())?;
    Ok(ParsedHotkey { modifiers, vk })
}

fn key_code(name: &str) -> Result<u32, String> {
    if name.len() == 1 {
        let byte = name.as_bytes()[0];
        if byte.is_ascii_uppercase() || byte.is_ascii_digit() {
            return Ok(u32::from(byte));
        }
    }
    let code = match name {
        "SPACE" | "SPACEBAR" => 0x20,
        "TAB" => 0x09,
        "ENTER" | "RETURN" => 0x0D,
        "ESC" | "ESCAPE" => 0x1B,
        "BACKSPACE" => 0x08,
        "DELETE" | "DEL" => 0x2E,
        "HOME" => 0x24,
        "END" => 0x23,
        "PAGEUP" => 0x21,
        "PAGEDOWN" => 0x22,
        "UP" | "ARROWUP" => 0x26,
        "DOWN" | "ARROWDOWN" => 0x28,
        "LEFT" | "ARROWLEFT" => 0x25,
        "RIGHT" | "ARROWRIGHT" => 0x27,
        _ => {
            if let Some(rest) = name.strip_prefix('F') {
                if let Ok(number) = rest.parse::<u32>() {
                    if (1..=12).contains(&number) {
                        return Ok(0x70 + number - 1);
                    }
                }
            }
            return Err(format!("不支持的主键：{name}"));
        }
    };
    Ok(code)
}

/// 校验动作名。
pub fn validate_action(action: &str) -> Result<(), String> {
    let action = action.trim();
    if ACTIONS.contains(&action) {
        Ok(())
    } else {
        Err(format!(
            "action 只支持 {}，收到 {action}",
            ACTIONS.join("/")
        ))
    }
}

/// 分发一个动作（供热键窗口过程与单测调用）。
pub fn dispatch_action(action: &str) -> Result<(), String> {
    validate_action(action)?;
    match action.trim() {
        "macro-stop" => crate::macro_scheme::request_stop(),
        "workflow-stop" => crate::workflow_api::request_stop(),
        "clicker-stop" => {
            crate::clicker_stop_inner();
        }
        "compass-toggle" => {
            let _ = crate::auto_compass::toggle_from_hotkey();
        }
        "all-stop" => {
            crate::macro_scheme::request_stop();
            crate::workflow_api::request_stop();
            crate::clicker_stop_inner();
            release_all_keys();
        }
        _ => {}
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Windows 实现
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod imp {
    use super::{dispatch_action, parse_hotkey, validate_action};
    use serde_json::{json, Value};
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW,
        TranslateMessage, MSG, WM_HOTKEY, WNDCLASSW, WS_POPUP,
    };

    const CLASS_NAME: &str = "anhei-hotkeys";

    #[derive(Debug, Clone)]
    struct Registered {
        hotkey: String,
        action: String,
    }

    static HWND_SLOT: OnceLock<isize> = OnceLock::new();
    static INIT_LOCK: Mutex<()> = Mutex::new(());
    static REGISTRY: OnceLock<Mutex<HashMap<u32, Registered>>> = OnceLock::new();
    static NEXT_ID: AtomicU32 = AtomicU32::new(1);

    fn registry() -> &'static Mutex<HashMap<u32, Registered>> {
        REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn modifier_bits(modifiers: u32) -> u32 {
        let mut bits = MOD_NOREPEAT;
        if modifiers & 1 != 0 {
            bits |= MOD_CONTROL;
        }
        if modifiers & 2 != 0 {
            bits |= MOD_ALT;
        }
        if modifiers & 4 != 0 {
            bits |= MOD_SHIFT;
        }
        if modifiers & 8 != 0 {
            bits |= MOD_WIN;
        }
        bits
    }

    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if message == WM_HOTKEY {
            let id = wparam as u32;
            let action = registry()
                .lock()
                .ok()
                .and_then(|registry| registry.get(&id).map(|entry| entry.action.clone()));
            if let Some(action) = action {
                let _ = dispatch_action(&action);
            }
            return 0;
        }
        DefWindowProcW(hwnd, message, wparam, lparam)
    }

    fn ensure_started() -> Result<isize, String> {
        if let Some(hwnd) = HWND_SLOT.get() {
            return Ok(*hwnd);
        }
        let _guard = INIT_LOCK.lock().map_err(|_| "热键初始化锁不可用".to_owned())?;
        if let Some(hwnd) = HWND_SLOT.get() {
            return Ok(*hwnd);
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let class_name = wide(CLASS_NAME);
            let mut class: WNDCLASSW = std::mem::zeroed();
            class.lpfnWndProc = Some(window_proc);
            class.hInstance = instance;
            class.lpszClassName = class_name.as_ptr();
            let registered = RegisterClassW(&class) != 0;
            if !registered {
                // 类已存在（重复初始化）时继续尝试创建窗口。
            }
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                class_name.as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                let _ = sender.send(Err("CreateWindowExW（热键窗口）失败".to_owned()));
                return;
            }
            let _ = sender.send(Ok(hwnd as isize));
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        });
        let hwnd = receiver
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "创建热键窗口超时".to_owned())??;
        let _ = HWND_SLOT.set(hwnd);
        Ok(hwnd)
    }

    pub fn register(hotkey: &str, action: &str) -> Result<u32, String> {
        let parsed = parse_hotkey(hotkey)?;
        validate_action(action)?;
        let hwnd = ensure_started()?;
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let ok = unsafe {
            RegisterHotKey(
                hwnd as HWND,
                id as i32,
                modifier_bits(parsed.modifiers),
                parsed.vk,
            )
        };
        if ok == 0 {
            let code = unsafe { GetLastError() };
            return Err(format!("热键注册失败（Win32 {code}，可能已被占用）：{hotkey}"));
        }
        if let Ok(mut registry) = registry().lock() {
            registry.insert(
                id,
                Registered {
                    hotkey: hotkey.trim().to_owned(),
                    action: action.trim().to_owned(),
                },
            );
        }
        Ok(id)
    }

    pub fn unregister(id: u32) -> Result<bool, String> {
        let hwnd = ensure_started()?;
        let removed = registry()
            .lock()
            .ok()
            .map(|mut registry| registry.remove(&id).is_some())
            .unwrap_or(false);
        unsafe {
            UnregisterHotKey(hwnd as HWND, id as i32);
        }
        Ok(removed)
    }

    pub fn list() -> Vec<Value> {
        registry()
            .lock()
            .map(|registry| {
                let mut items: Vec<Value> = registry
                    .iter()
                    .map(|(id, entry)| {
                        json!({ "id": id, "hotkey": entry.hotkey, "action": entry.action })
                    })
                    .collect();
                items.sort_by_key(|item| item["id"].as_u64().unwrap_or(0));
                items
            })
            .unwrap_or_default()
    }

    /// 释放所有可能按下的按键（急停用）。
    pub fn release_all_keys() {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
        };
        let keys: [u16; 24] = [
            0x08, 0x09, 0x0D, 0x10, 0x11, 0x12, 0x1B, 0x20, 0x25, 0x26, 0x27, 0x28, 0x41, 0x44,
            0x51, 0x53, 0x57, 0x45, 0x52, 0x31, 0x32, 0x33, 0x34, 0x46,
        ];
        for key in keys {
            unsafe {
                let mut input: INPUT = std::mem::zeroed();
                input.r#type = INPUT_KEYBOARD;
                input.Anonymous = std::mem::zeroed();
                input.Anonymous.ki = KEYBDINPUT {
                    wVk: key,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                };
                let _ = SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 对外接口（非 Windows 返回明确错误）
// ---------------------------------------------------------------------------

/// `POST /api/hotkey/register` `{hotkey, action}`
pub fn register_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let hotkey = value
        .get("hotkey")
        .and_then(|item| item.as_str())
        .unwrap_or("");
    let action = value
        .get("action")
        .and_then(|item| item.as_str())
        .unwrap_or("");
    if let Err(error) = validate_action(action) {
        return json!({ "ok": false, "error": error });
    }
    #[cfg(windows)]
    {
        match imp::register(hotkey, action) {
            Ok(id) => json!({ "ok": true, "id": id, "hotkey": hotkey, "action": action }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = hotkey;
        json!({ "ok": false, "error": "全局热键仅支持 Windows" })
    }
}

/// 释放可能按下的按键（急停兜底；非 Windows 为空操作）。
pub fn release_all_keys() {
    #[cfg(windows)]
    imp::release_all_keys();
}

/// `POST /api/hotkey/unregister` `{id}`
pub fn unregister_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let id = value
        .get("id")
        .and_then(|item| item.as_u64())
        .unwrap_or(0) as u32;
    if id == 0 {
        return json!({ "ok": false, "error": "id 必填且大于 0" });
    }
    #[cfg(windows)]
    {
        match imp::unregister(id) {
            Ok(removed) => json!({ "ok": true, "id": id, "removed": removed }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = id;
        json!({ "ok": false, "error": "全局热键仅支持 Windows" })
    }
}

/// `GET /api/hotkey/list`
pub fn list_handler(_request: &crate::Request) -> Value {
    #[cfg(windows)]
    {
        json!({ "ok": true, "hotkeys": imp::list() })
    }
    #[cfg(not(windows))]
    {
        json!({ "ok": true, "hotkeys": [] })
    }
}

#[cfg(test)]
mod tests {
    use super::{dispatch_action, parse_hotkey, validate_action, ParsedHotkey};

    #[test]
    fn parses_common_hotkeys() {
        assert_eq!(
            parse_hotkey("CTRL+F12").expect("ctrl+f12"),
            ParsedHotkey { modifiers: 1, vk: 0x7B }
        );
        assert_eq!(
            parse_hotkey("alt + d").expect("alt+d"),
            ParsedHotkey { modifiers: 2, vk: b'D' as u32 }
        );
        assert_eq!(parse_hotkey("F8").expect("f8"), ParsedHotkey { modifiers: 0, vk: 0x77 });
        assert_eq!(
            parse_hotkey("SHIFT+CTRL+F1").expect("shift+ctrl+f1"),
            ParsedHotkey { modifiers: 5, vk: 0x70 }
        );
    }

    #[test]
    fn rejects_invalid_hotkeys() {
        assert!(parse_hotkey("").is_err());
        assert!(parse_hotkey("CTRL+").is_err());
        assert!(parse_hotkey("+F8").is_err());
        assert!(parse_hotkey("CTRL+ALT").is_err());
        assert!(parse_hotkey("CTRL+CTRL+F8").is_err());
        assert!(parse_hotkey("CTRL+F99").is_err());
        assert!(parse_hotkey("CTRL+MOUSE1").is_err());
    }

    #[test]
    fn validates_actions() {
        assert!(validate_action("macro-stop").is_ok());
        assert!(validate_action("all-stop").is_ok());
        assert!(validate_action("compass-toggle").is_ok());
        assert!(validate_action("run-anything").is_err());
    }

    #[test]
    fn all_stop_sets_safety_flags() {
        crate::workflow_api::reset_stop();
        crate::macro_scheme::reset_stop();
        dispatch_action("all-stop").expect("dispatch");
        assert!(crate::workflow_api::stop_requested());
        assert!(crate::macro_scheme::stop_requested());
        crate::workflow_api::reset_stop();
        crate::macro_scheme::reset_stop();
    }
}
