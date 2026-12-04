//! 捕获 trait 与默认桩实现。真实 WGC/D3D11 分支由 `win-driver` feature 门控。

pub mod gdi_fallback;
#[cfg(all(windows, feature = "win-driver"))]
pub mod wgc;

use anhei_miaomiao_vision::{CapturedFrame, PixelColor, Region};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

/// 捕获配置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct CaptureConfig {
    pub fixture_path: PathBuf,
    pub width: u32,
    pub height: u32,
}

/// 截图后端。所有实现都不访问外部网络。
pub trait CaptureBackend: Send + Sync {
    /// 捕获指定区域；失败返回 `None`。
    fn capture(&self, region: Region, timeout: Duration) -> Option<CapturedFrame>;

    /// 当前后端是否可用。
    fn is_available(&self) -> bool;
}

/// 从原创 fixture 合成截图的默认捕获后端。
#[derive(Debug)]
pub struct StubCapture {
    config: CaptureConfig,
    available: bool,
    captures: Mutex<usize>,
}

impl StubCapture {
    /// 从 PNG fixture 创建桩捕获；读取 IHDR 得到尺寸，像素由本地算法合成。
    pub fn from_fixture(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let available = match fs::read(&path) {
            Ok(bytes) => png_dimensions(&bytes).is_some(),
            Err(_) => false,
        };
        let (width, height) = fs::read(&path)
            .ok()
            .and_then(|bytes| png_dimensions(&bytes))
            .unwrap_or((0, 0));
        Self {
            config: CaptureConfig {
                fixture_path: path,
                width,
                height,
            },
            available,
            captures: Mutex::new(0),
        }
    }

    /// 直接按尺寸创建不依赖文件的桩捕获。
    pub fn synthetic(width: u32, height: u32) -> Self {
        Self {
            config: CaptureConfig {
                fixture_path: PathBuf::new(),
                width,
                height,
            },
            available: width > 0 && height > 0,
            captures: Mutex::new(0),
        }
    }

    /// 返回配置。
    pub fn config(&self) -> &CaptureConfig {
        &self.config
    }

    /// 捕获次数。
    pub fn capture_count(&self) -> usize {
        *self.captures.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn synthesize(&self) -> CapturedFrame {
        let width = self.config.width;
        let height = self.config.height;
        let mut frame = CapturedFrame::solid(
            width,
            height,
            PixelColor {
                r: 26,
                g: 30,
                b: 38,
            },
        );
        let upper = height.min(400);
        let row_upper = [72u8, 82, 104, 255];
        let row_lower = [26u8, 30, 38, 255];
        for y in 0..upper as usize {
            let color = if y < 400 { row_upper } else { row_lower };
            for x in 0..width as usize {
                let offset = (y * width as usize + x) * 4;
                if let Some(slot) = frame.rgba.get_mut(offset..offset + 4) {
                    slot.copy_from_slice(&color);
                }
            }
        }
        let accent = [255u8, 179, 71, 255];
        for y in 500..620usize.min(height as usize) {
            for x in 100..300usize.min(width as usize) {
                let offset = (y * width as usize + x) * 4;
                if let Some(slot) = frame.rgba.get_mut(offset..offset + 4) {
                    slot.copy_from_slice(&accent);
                }
            }
        }
        frame
    }
}

impl CaptureBackend for StubCapture {
    fn capture(&self, region: Region, _timeout: Duration) -> Option<CapturedFrame> {
        if !self.available {
            return None;
        }
        *self.captures.lock().unwrap_or_else(|error| error.into_inner()) += 1;
        let frame = self.synthesize();
        let full = Region::full(frame.width, frame.height);
        if region == full {
            Some(frame)
        } else {
            Some(frame.crop(region))
        }
    }

    fn is_available(&self) -> bool {
        self.available
    }
}

/// 读取 PNG 的 IHDR 宽高；不解析像素数据，像素由桩本地合成。
pub fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let signature = [0x89u8, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    if bytes.len() < 24 || bytes[..8] != signature {
        return None;
    }
    if &bytes[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    if width == 0 || height == 0 {
        return None;
    }
    Some((width, height))
}

#[cfg(all(windows, feature = "win-driver"))]
pub use wgc::WgcCapture;

/// 未启用真实驱动分支时的降级类型。
#[cfg(not(all(windows, feature = "win-driver")))]
#[derive(Debug, Clone, Copy, Default)]
pub struct WgcCapture;

#[cfg(not(all(windows, feature = "win-driver")))]
impl WgcCapture {
    /// 降级态永远不可用。
    pub fn is_available() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::gdi_fallback::GdiFallbackCapture;
    use super::{png_dimensions, CaptureBackend, StubCapture, WgcCapture};
    use anhei_miaomiao_vision::Region;
    use std::time::Duration;

    fn fixture() -> String {
        format!(
            "{}/../../tests/fixtures/screen_1080p.png",
            env!("CARGO_MANIFEST_DIR")
        )
    }

    #[test]
    fn stub_capture_loads_fixture_dimensions() {
        let capture = StubCapture::from_fixture(fixture());
        assert!(capture.is_available());
        assert_eq!(capture.config().width, 1920);
        assert_eq!(capture.config().height, 1080);
    }

    #[test]
    fn stub_capture_returns_synthesized_frame() {
        let capture = StubCapture::from_fixture(fixture());
        let frame = capture
            .capture(Region::full(1920, 1080), Duration::from_millis(10))
            .expect("full frame");
        assert_eq!((frame.width, frame.height), (1920, 1080));
        assert_eq!(frame.pixel(10, 10).expect("pixel").r, 72);
        assert_eq!(capture.capture_count(), 1);
    }

    #[test]
    fn stub_capture_crops_requested_region() {
        let capture = StubCapture::synthetic(64, 64);
        let frame = capture
            .capture(Region::new(8, 8, 4, 4), Duration::from_millis(10))
            .expect("cropped frame");
        assert_eq!((frame.width, frame.height), (4, 4));
        assert_eq!(capture.capture_count(), 1);
    }

    #[test]
    fn missing_fixture_degrades_without_panic() {
        let capture = StubCapture::from_fixture("tests/fixtures/not-present.png");
        assert!(!capture.is_available());
        assert_eq!(capture.capture(Region::full(10, 10), Duration::ZERO), None);
    }

    #[test]
    fn invalid_png_header_is_rejected() {
        assert_eq!(png_dimensions(b"not a png"), None);
    }

    #[test]
    fn fallback_backends_are_unavailable_without_driver() {
        let gdi = GdiFallbackCapture;
        assert!(!gdi.is_available());
        assert_eq!(gdi.capture(Region::full(1, 1), Duration::ZERO), None);
        assert!(!WgcCapture::is_available());
    }

    #[test]
    fn default_features_are_stub_only() {
        const { assert!(cfg!(feature = "stub")) };
        const { assert!(!cfg!(feature = "win-driver")) };
    }
}
