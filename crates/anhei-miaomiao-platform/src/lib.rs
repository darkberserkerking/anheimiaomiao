//! 平台层：驱动/GPU 相关实现全部 trait 化并由 feature 门控，默认只编译桩。

pub mod capture;
pub mod gamepad;
pub mod input;
pub mod overlay;

/// crate 标识。
pub const CRATE_ID: &str = "anhei-miaomiao-platform";

pub use capture::{CaptureBackend, CaptureConfig, StubCapture, WgcCapture};
