//! 输入时间线 trait、事件类型与可注入时钟。

use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// 输入事件类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum InputEventKind {
    /// 单击一次。
    #[default]
    Tap,
    /// 按下并保持。
    Down,
    /// 释放按键。
    Up,
    /// 鼠标点击。
    MouseClick,
    /// 鼠标移动。
    MouseMove,
    /// 鼠标滚轮（`x` 字段存滚动量）。
    Wheel,
    /// 释放全部按键。
    ReleaseAll,
}

/// 带时间戳的输入事件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct InputEvent {
    pub kind: InputEventKind,
    pub key_code: u16,
    pub x: i32,
    pub y: i32,
    pub at_ms: u64,
}

impl InputEvent {
    /// 构造按键事件。
    pub fn key(kind: InputEventKind, key_code: u16, at_ms: u64) -> Self {
        Self {
            kind,
            key_code,
            x: 0,
            y: 0,
            at_ms,
        }
    }

    /// 构造鼠标事件。
    pub fn mouse(kind: InputEventKind, key_code: u16, x: i32, y: i32, at_ms: u64) -> Self {
        Self {
            kind,
            key_code,
            x,
            y,
            at_ms,
        }
    }
}

/// 输入层错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputError {
    /// 目标不匹配或条件不足，操作被拒绝。
    Blocked(String),
    /// 非法键码。
    InvalidKey(u16),
    /// 后端执行失败。
    Backend(String),
}

impl fmt::Display for InputError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Blocked(reason) => write!(formatter, "input blocked: {reason}"),
            Self::InvalidKey(code) => write!(formatter, "invalid key code: {code}"),
            Self::Backend(reason) => write!(formatter, "input backend error: {reason}"),
        }
    }
}

impl std::error::Error for InputError {}

/// 可注入时钟，让时间线测试不依赖真实等待。
pub trait Clock: Send + Sync + fmt::Debug {
    /// 当前毫秒时间戳。
    fn now_ms(&self) -> u64;
}

/// 系统时钟。
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    }
}

/// 测试用可控时钟。
#[derive(Debug, Default)]
pub struct FakeClock {
    now: AtomicU64,
}

impl FakeClock {
    /// 以给定初始时间创建时钟。
    pub fn new(initial_ms: u64) -> Self {
        Self {
            now: AtomicU64::new(initial_ms),
        }
    }

    /// 直接设置时间。
    pub fn set_ms(&self, value: u64) {
        self.now.store(value, Ordering::SeqCst);
    }

    /// 推进时间并返回新时间。
    pub fn advance_ms(&self, delta: u64) -> u64 {
        self.now.fetch_add(delta, Ordering::SeqCst) + delta
    }
}

impl Clock for FakeClock {
    fn now_ms(&self) -> u64 {
        self.now.load(Ordering::SeqCst)
    }
}

/// 输入后端统一时间线接口。所有实现必须可跨线程共享。
pub trait InputBackend: Send + Sync {
    /// 后端名称。
    fn name(&self) -> &'static str;

    /// 单击按键。
    fn tap(&self, key_code: u16) -> Result<(), InputError>;

    /// 按下按键。
    fn down(&self, key_code: u16) -> Result<(), InputError>;

    /// 释放按键。
    fn up(&self, key_code: u16) -> Result<(), InputError>;

    /// 鼠标点击。
    fn mouse_click(&self, button: u16, x: i32, y: i32) -> Result<(), InputError>;

    /// 鼠标移动。
    fn mouse_move(&self, x: i32, y: i32) -> Result<(), InputError>;

    /// 释放所有当前按下的键。
    fn release_all(&self) -> Result<(), InputError>;

    /// 鼠标滚轮（复刻原版 1.2.2「鼠标滚轮动作」）；默认后端不支持。
    fn mouse_wheel(&self, _delta: i32) -> Result<(), InputError> {
        Err(InputError::Blocked("当前输入后端不支持滚轮".to_owned()))
    }

    /// 输入一段文本（复刻原版 1.6.1「文本输入」）；默认后端不支持。
    ///
    /// `interval_ms` 是字符间隔，0 表示不等待。平台后端可用 Unicode 事件实现，
    /// 纯记录型后端只需记录文本，便于工作流断言。
    fn type_text(&self, _text: &str, _interval_ms: u64) -> Result<(), InputError> {
        Err(InputError::Blocked("当前输入后端不支持文本输入".to_owned()))
    }
}

/// 文本转 UTF-16 码元（Windows Unicode 输入用，代理对自然拆成两个码元）。
pub fn utf16_units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// 可被急停中止的录制会话。
///
/// 实现者必须在停止时补发一条「全部按键释放」事件，避免回放残留按下状态。
pub trait RecordingSession: Send + Sync {
    /// 停止录制并补发释放事件。
    fn stop_recording(&self) -> Result<(), InputError>;
}

/// 把时钟包装成可共享引用。
pub fn shared_clock(clock: impl Clock + 'static) -> Arc<dyn Clock> {
    Arc::new(clock)
}

#[cfg(test)]
mod tests {
    use super::{shared_clock, Clock, FakeClock, InputEvent, InputEventKind, SystemClock};

    #[test]
    fn input_event_has_stable_defaults() {
        let event = InputEvent::default();
        assert_eq!(event.kind, InputEventKind::Tap);
        assert_eq!(event.key_code, 0);
        assert_eq!(event.at_ms, 0);
    }

    #[test]
    fn fake_clock_is_deterministic() {
        let clock = FakeClock::new(100);
        assert_eq!(clock.now_ms(), 100);
        assert_eq!(clock.advance_ms(5), 105);
        clock.set_ms(200);
        assert_eq!(clock.now_ms(), 200);
    }

    #[test]
    fn system_clock_and_shared_clock_are_usable() {
        let clock = shared_clock(SystemClock);
        assert!(clock.now_ms() > 0);
    }
}
