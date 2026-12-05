//! 输入后端选择与路由：SendInput（默认）/ Interception / kmhid。
//!
//! 规则：
//! - 默认 `standard`，行为与之前完全一致；
//! - 显式 `interception` 需要 interception.dll + 驱动，创建上下文失败就回退 standard 并给原因；
//! - `kmhid` 只做安装探测（其注入协议未公开），不可用时同样回退；
//! - `auto` 依次尝试 interception → kmhid → standard，并在状态里记录回退原因。

#![cfg(windows)]

use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};

use crate::interception::InterceptionApi;

/// 可用的输入后端。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Standard,
    Interception,
    Kmhid,
}

impl Backend {
    pub fn id(self) -> &'static str {
        match self {
            Backend::Standard => "standard",
            Backend::Interception => "interception",
            Backend::Kmhid => "kmhid",
        }
    }
}

struct State {
    requested: String,
    current: Backend,
    fallback: Option<String>,
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();

fn state() -> &'static Mutex<State> {
    STATE.get_or_init(|| {
        Mutex::new(State {
            requested: "standard".to_owned(),
            current: Backend::Standard,
            fallback: None,
        })
    })
}

/// Interception 是否可用：DLL 能加载且能创建上下文（驱动在）。
pub fn interception_available() -> Result<(), String> {
    let api = InterceptionApi::load()?;
    let context = api
        .create()
        .ok_or_else(|| "Interception 驱动未安装（interception_create_context 失败）".to_owned())?;
    drop(context);
    Ok(())
}

/// kmhid 是否安装（只看驱动文件，协议未公开，暂不支持注入）。
pub fn kmhid_installed() -> bool {
    crate::drivers::driver_installed("kmhid.sys")
}

/// 选择后端。返回设置后的状态（含回退原因）。
pub fn select(requested: &str) -> Value {
    let requested = requested.trim().to_ascii_lowercase();
    let requested = if requested.is_empty() { "standard".to_owned() } else { requested };
    let (backend, fallback) = match requested.as_str() {
        "standard" => (Backend::Standard, None),
        "interception" => match interception_available() {
            Ok(()) => (Backend::Interception, None),
            Err(error) => (Backend::Standard, Some(error)),
        },
        "kmhid" => {
            if kmhid_installed() {
                (
                    Backend::Kmhid,
                    Some("kmhid 注入协议未公开，调用时回退 SendInput".to_owned()),
                )
            } else {
                (Backend::Standard, Some("kmhid 驱动未安装，已回退 SendInput".to_owned()))
            }
        }
        "auto" => {
            if interception_available().is_ok() {
                (Backend::Interception, None)
            } else if kmhid_installed() {
                (
                    Backend::Kmhid,
                    Some("kmhid 协议未公开，调用时回退 SendInput".to_owned()),
                )
            } else {
                let reason = interception_available()
                    .err()
                    .unwrap_or_else(|| "未检测到可用驱动".to_owned());
                (Backend::Standard, Some(reason))
            }
        }
        other => {
            return json!({
                "ok": false,
                "error": format!("backend 只支持 standard/interception/kmhid/auto，收到 {other}"),
            })
        }
    };
    if let Ok(mut guard) = state().lock() {
        guard.requested = requested.clone();
        guard.current = backend;
        guard.fallback = fallback.clone();
    }
    status()
}

/// 当前状态。
pub fn status() -> Value {
    let (requested, current, fallback) = state()
        .lock()
        .map(|guard| (guard.requested.clone(), guard.current, guard.fallback.clone()))
        .unwrap_or_else(|_| ("standard".to_owned(), Backend::Standard, Some("输入后端状态锁不可用".to_owned())));
    let interception = interception_available();
    json!({
        "ok": true,
        "requested": requested,
        "current": current.id(),
        "fallback": fallback,
        "available": {
            "standard": true,
            "interception": interception.is_ok(),
            "kmhid": kmhid_installed(),
        },
        "detail": {
            "interception": interception.err(),
            "kmhid": if kmhid_installed() { Some("驱动已安装，但注入协议未公开") } else { Some("驱动未安装") },
        }
    })
}

fn current() -> Backend {
    state()
        .lock()
        .map(|guard| guard.current)
        .unwrap_or(Backend::Standard)
}

/// 尝试用 Interception 按一次键；返回 None 表示不可用（未尝试）。
fn try_interception_key(vk: u16, hold_ms: u64) -> Option<Result<(), String>> {
    let api = InterceptionApi::load().ok()?;
    let context = api.create()?;
    let result = (|| {
        context.key(vk, true)?;
        std::thread::sleep(Duration::from_millis(hold_ms.clamp(1, 5_000)));
        context.key(vk, false)
    })();
    Some(result)
}

/// 按键。返回（实际使用的后端, 回退原因）。
pub fn press_key(vk: u16, hold_ms: u64) -> Result<(&'static str, Option<String>), String> {
    if current() == Backend::Kmhid {
        let reason = "kmhid 注入协议未公开，已回退 SendInput".to_owned();
        return crate::win::press_key(vk, hold_ms)
            .map(|()| ("standard", Some(reason)));
    }
    if current() == Backend::Interception {
        match try_interception_key(vk, hold_ms) {
            Some(Ok(())) => return Ok(("interception", None)),
            Some(Err(reason)) => {
                return crate::win::press_key(vk, hold_ms).map(|()| {
                    ("standard", Some(format!("Interception 注入失败，已回退：{reason}")))
                })
            }
            None => {}
        }
    }
    crate::win::press_key(vk, hold_ms).map(|()| ("standard", None))
}

fn try_interception_click(
    x: i32,
    y: i32,
    button: &str,
    clicks: u32,
    interval_ms: u64,
    should_stop: &dyn Fn() -> bool,
) -> Option<Result<u32, String>> {
    let api = InterceptionApi::load().ok()?;
    let context = api.create()?;
    let (width, height) = crate::win::screen_size();
    let (nx, ny) = crate::interception::normalize(x, y, width, height);
    let outcome = (|| -> Result<u32, String> {
        let mut sent = 0u32;
        for index in 0..clicks {
            if should_stop() {
                break;
            }
            context.mouse_move_absolute(nx, ny)?;
            context.mouse_button(button, true)?;
            std::thread::sleep(Duration::from_millis(30));
            context.mouse_button(button, false)?;
            sent += 1;
            if index + 1 < clicks && interval_ms > 0 {
                std::thread::sleep(Duration::from_millis(interval_ms.min(5_000)));
            }
        }
        Ok(sent)
    })();
    Some(outcome)
}

/// 点击。返回（实际点击次数, 实际后端, 回退原因）。
pub fn click(
    x: i32,
    y: i32,
    button: &str,
    clicks: u32,
    interval_ms: u64,
    should_stop: &dyn Fn() -> bool,
) -> Result<(u32, &'static str, Option<String>), String> {
    if current() == Backend::Kmhid {
        let reason = "kmhid 注入协议未公开，已回退 SendInput".to_owned();
        return crate::win::click_at(x, y, button, clicks, interval_ms, should_stop)
            .map(|sent| (sent, "standard", Some(reason)));
    }
    if current() == Backend::Interception {
        match try_interception_click(x, y, button, clicks, interval_ms, should_stop) {
            Some(Ok(sent)) => return Ok((sent, "interception", None)),
            Some(Err(reason)) => {
                return crate::win::click_at(x, y, button, clicks, interval_ms, should_stop).map(
                    |sent| {
                        (
                            sent,
                            "standard",
                            Some(format!("Interception 注入失败，已回退：{reason}")),
                        )
                    },
                )
            }
            None => {}
        }
    }
    crate::win::click_at(x, y, button, clicks, interval_ms, should_stop)
        .map(|sent| (sent, "standard", None))
}

#[cfg(test)]
mod tests {
    use super::Backend;

    #[test]
    fn backend_ids_are_stable() {
        assert_eq!(Backend::Standard.id(), "standard");
        assert_eq!(Backend::Interception.id(), "interception");
        assert_eq!(Backend::Kmhid.id(), "kmhid");
    }

    #[test]
    fn unknown_backend_is_rejected() {
        let value = super::select("telepathy");
        assert_eq!(value["ok"], false);
    }

    #[test]
    fn standard_selection_has_no_fallback() {
        let value = super::select("standard");
        assert_eq!(value["current"], "standard");
        assert_eq!(value["fallback"], serde_json::Value::Null);
    }
}
