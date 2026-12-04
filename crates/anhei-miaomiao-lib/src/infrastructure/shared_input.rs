//! 共享输入设备：以 trait 对象传递，默认指向 Standard 后端。

use anhei_miaomiao_input::{InputBackend, InputError, MockBackend, StandardBackend};
use std::fmt;
use std::sync::Arc;

/// 可克隆的共享输入句柄。
#[derive(Clone)]
pub struct SharedInput {
    inner: Arc<dyn InputBackend>,
}

impl fmt::Debug for SharedInput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SharedInput")
            .field("backend", &self.inner.name())
            .finish()
    }
}

impl SharedInput {
    /// 构造指向默认后端的共享句柄。
    pub fn standard() -> Self {
        Self {
            inner: Arc::new(StandardBackend::default()),
        }
    }

    /// 用内存后端构造共享句柄。
    pub fn mock(backend: MockBackend) -> Self {
        Self {
            inner: Arc::new(backend),
        }
    }

    /// 用任意后端构造共享句柄。
    pub fn from_backend(backend: Arc<dyn InputBackend>) -> Self {
        Self { inner: backend }
    }

    /// 后端名称。
    pub fn name(&self) -> &'static str {
        self.inner.name()
    }

    /// 单击按键。
    pub fn tap(&self, key_code: u16) -> Result<(), InputError> {
        self.inner.tap(key_code)
    }

    /// 按下按键。
    pub fn down(&self, key_code: u16) -> Result<(), InputError> {
        self.inner.down(key_code)
    }

    /// 释放按键。
    pub fn up(&self, key_code: u16) -> Result<(), InputError> {
        self.inner.up(key_code)
    }

    /// 鼠标点击。
    pub fn mouse_click(&self, button: u16, x: i32, y: i32) -> Result<(), InputError> {
        self.inner.mouse_click(button, x, y)
    }

    /// 鼠标移动。
    pub fn mouse_move(&self, x: i32, y: i32) -> Result<(), InputError> {
        self.inner.mouse_move(x, y)
    }

    /// 释放全部按键。
    pub fn release_all(&self) -> Result<(), InputError> {
        self.inner.release_all()
    }
}

#[cfg(test)]
mod tests {
    use super::SharedInput;
    use anhei_miaomiao_input::MockBackend;

    #[test]
    fn shared_input_defaults_to_standard() {
        let input = SharedInput::standard();
        assert_eq!(input.name(), "standard");
        assert!(input.tap(30).is_ok());
    }

    #[test]
    fn shared_input_delegates_to_mock() {
        let input = SharedInput::mock(MockBackend::default());
        assert_eq!(input.name(), "mock");
        input.down(16).expect("down");
        input.up(16).expect("up");
        input.mouse_click(1, 3, 4).expect("click");
        assert!(format!("{input:?}").contains("mock"));
    }
}
