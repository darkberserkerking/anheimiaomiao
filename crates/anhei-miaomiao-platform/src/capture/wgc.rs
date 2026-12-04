//! WGC / D3D11 捕获分支：仅在 Windows 且启用 `win-driver` 时编译。
//!
//! 本分支不链接任何网络组件；纹理共享的原生句柄由后续阶段在此文件内补齐。

use anhei_miaomiao_vision::{CapturedFrame, Region};
use std::time::Duration;

use super::CaptureBackend;

/// Windows 图形捕获后端。
#[derive(Debug, Clone, Copy, Default)]
pub struct WgcCapture;

impl CaptureBackend for WgcCapture {
    fn capture(&self, _region: Region, _timeout: Duration) -> Option<CapturedFrame> {
        None
    }

    fn is_available(&self) -> bool {
        false
    }
}
