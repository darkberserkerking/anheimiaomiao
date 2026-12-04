//! 无驱动环境下的 GDI 降级捕获：返回不可用态，不触碰系统图形接口。

use anhei_miaomiao_vision::{CapturedFrame, Region};
use std::time::Duration;

use super::CaptureBackend;

/// GDI 降级后端。
#[derive(Debug, Clone, Copy, Default)]
pub struct GdiFallbackCapture;

impl CaptureBackend for GdiFallbackCapture {
    fn capture(&self, _region: Region, _timeout: Duration) -> Option<CapturedFrame> {
        None
    }

    fn is_available(&self) -> bool {
        false
    }
}
