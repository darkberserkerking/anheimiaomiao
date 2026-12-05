//! 默认输入后端与进程绑定校验。本环境不调用任何真实输入 API。

use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

use crate::backend_trait::{
    shared_clock, Clock, InputBackend, InputError, InputEvent, InputEventKind, SystemClock,
};

/// 默认后端名称。
pub const STANDARD_BACKEND_NAME: &str = "standard";

/// 目标进程绑定条件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ProcessTarget {
    /// 期望进程名。
    pub expected: String,
    /// 当前观测到的进程名。
    pub observed: String,
}

impl ProcessTarget {
    /// 构造绑定条件。
    pub fn new(expected: impl Into<String>, observed: impl Into<String>) -> Self {
        Self {
            expected: expected.into(),
            observed: observed.into(),
        }
    }

    /// 校验进程名；期望值为空表示不限制。
    pub fn validate(&self) -> Result<(), InputError> {
        if self.expected.trim().is_empty() {
            return Ok(());
        }
        if self.expected.eq_ignore_ascii_case(&self.observed) {
            return Ok(());
        }
        Err(InputError::Blocked(format!(
            "process mismatch: expected '{}', observed '{}'",
            self.expected, self.observed
        )))
    }
}

/// 系统默认输入后端。真实 SendInput 在后续阶段以 cfg(windows) 分支接入。
#[derive(Debug)]
pub struct StandardBackend {
    target: Mutex<ProcessTarget>,
    events: Mutex<Vec<InputEvent>>,
    texts: Mutex<Vec<String>>,
    clock: Arc<dyn Clock>,
}

impl Default for StandardBackend {
    fn default() -> Self {
        Self::with_clock(shared_clock(SystemClock))
    }
}

impl StandardBackend {
    /// 使用指定时钟创建后端。
    pub fn with_clock(clock: Arc<dyn Clock>) -> Self {
        Self {
            target: Mutex::new(ProcessTarget::default()),
            events: Mutex::new(Vec::new()),
            texts: Mutex::new(Vec::new()),
            clock,
        }
    }

    /// 绑定目标进程；不匹配时拒绝启动。
    pub fn bind(&self, target: ProcessTarget) -> Result<(), InputError> {
        target.validate()?;
        *self.target.lock().unwrap_or_else(|error| error.into_inner()) = target;
        Ok(())
    }

    /// 当前绑定条件。
    pub fn target(&self) -> ProcessTarget {
        self.target.lock().unwrap_or_else(|error| error.into_inner()).clone()
    }

    /// 已派发的事件（用于审计，不触发真实输入）。
    pub fn events(&self) -> Vec<InputEvent> {
        self.events.lock().unwrap_or_else(|error| error.into_inner()).clone()
    }

    /// 已记录的文本输入（审计用）。
    pub fn typed_texts(&self) -> Vec<String> {
        self.texts.lock().unwrap_or_else(|error| error.into_inner()).clone()
    }

    fn dispatch(&self, event: InputEvent) -> Result<(), InputError> {
        self.target.lock().unwrap_or_else(|error| error.into_inner()).validate()?;
        self.events.lock().unwrap_or_else(|error| error.into_inner()).push(event);
        Ok(())
    }

    fn stamp(&self, kind: InputEventKind, key_code: u16, x: i32, y: i32) -> InputEvent {
        InputEvent {
            kind,
            key_code,
            x,
            y,
            at_ms: self.clock.now_ms(),
        }
    }
}

impl InputBackend for StandardBackend {
    fn name(&self) -> &'static str {
        STANDARD_BACKEND_NAME
    }

    fn tap(&self, key_code: u16) -> Result<(), InputError> {
        if key_code == 0 {
            return Err(InputError::InvalidKey(key_code));
        }
        self.dispatch(self.stamp(InputEventKind::Tap, key_code, 0, 0))
    }

    fn down(&self, key_code: u16) -> Result<(), InputError> {
        if key_code == 0 {
            return Err(InputError::InvalidKey(key_code));
        }
        self.dispatch(self.stamp(InputEventKind::Down, key_code, 0, 0))
    }

    fn up(&self, key_code: u16) -> Result<(), InputError> {
        if key_code == 0 {
            return Err(InputError::InvalidKey(key_code));
        }
        self.dispatch(self.stamp(InputEventKind::Up, key_code, 0, 0))
    }

    fn mouse_click(&self, button: u16, x: i32, y: i32) -> Result<(), InputError> {
        self.dispatch(self.stamp(InputEventKind::MouseClick, button, x, y))
    }

    fn mouse_move(&self, x: i32, y: i32) -> Result<(), InputError> {
        self.dispatch(self.stamp(InputEventKind::MouseMove, 0, x, y))
    }

    fn mouse_wheel(&self, delta: i32) -> Result<(), InputError> {
        self.target
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .validate()?;
        self.events
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(InputEvent::mouse(
                InputEventKind::Wheel,
                0,
                delta,
                0,
                self.clock.now_ms(),
            ));
        Ok(())
    }

    fn type_text(&self, text: &str, interval_ms: u64) -> Result<(), InputError> {
        self.target
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .validate()?;
        if text.is_empty() {
            return Err(InputError::Blocked("文本不能为空".to_owned()));
        }
        let _ = interval_ms;
        self.texts
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(text.to_owned());
        Ok(())
    }

    fn release_all(&self) -> Result<(), InputError> {
        self.dispatch(self.stamp(InputEventKind::ReleaseAll, 0, 0, 0))
    }
}

#[cfg(test)]
mod tests {
    use super::{ProcessTarget, StandardBackend, STANDARD_BACKEND_NAME};
    use crate::backend_trait::{InputBackend, InputError, InputEventKind};

    #[test]
    fn process_target_accepts_case_insensitive_match() {
        let target = ProcessTarget::new("GAME.EXE", "game.exe");
        assert_eq!(target.validate(), Ok(()));
        assert_eq!(ProcessTarget::new("", "anything").validate(), Ok(()));
    }

    #[test]
    fn process_target_rejects_mismatch() {
        let target = ProcessTarget::new("game.exe", "other.exe");
        assert!(matches!(target.validate(), Err(InputError::Blocked(_))));
    }

    #[test]
    fn standard_backend_binds_only_matching_process() {
        let backend = StandardBackend::default();
        assert!(backend.bind(ProcessTarget::new("game.exe", "other.exe")).is_err());
        assert_eq!(backend.target(), ProcessTarget::default());
        backend
            .bind(ProcessTarget::new("game.exe", "GAME.EXE"))
            .expect("bind");
        assert_eq!(backend.target().expected, "game.exe");
    }

    #[test]
    fn standard_backend_dispatches_without_hardware() {
        let backend = StandardBackend::default();
        assert_eq!(backend.name(), STANDARD_BACKEND_NAME);
        backend.tap(30).expect("tap");
        backend.mouse_click(1, 5, 6).expect("click");
        assert_eq!(backend.events().len(), 2);
        assert_eq!(backend.events()[0].kind, InputEventKind::Tap);
    }
}
