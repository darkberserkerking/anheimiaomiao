//! 共享捕获句柄：以 trait 对象传递，避免上层抓取平台实现细节。

use anhei_miaomiao_platform::capture::{CaptureBackend, StubCapture};
use anhei_miaomiao_vision::{CapturedFrame, Region};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

/// 可克隆的共享截图后端。
#[derive(Clone)]
pub struct SharedCapture {
    inner: Arc<dyn CaptureBackend>,
}

impl fmt::Debug for SharedCapture {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SharedCapture")
            .field("available", &self.inner.is_available())
            .finish()
    }
}

impl SharedCapture {
    /// 用默认桩捕获构造共享句柄。
    pub fn from_stub(capture: StubCapture) -> Self {
        Self {
            inner: Arc::new(capture),
        }
    }

    /// 捕获指定区域。
    pub fn capture(&self, region: Region, timeout: Duration) -> Option<CapturedFrame> {
        self.inner.capture(region, timeout)
    }

    /// 后端是否可用。
    pub fn is_available(&self) -> bool {
        self.inner.is_available()
    }
}

#[cfg(test)]
mod tests {
    use super::SharedCapture;
    use anhei_miaomiao_platform::capture::StubCapture;
    use anhei_miaomiao_vision::Region;
    use std::time::Duration;

    fn fixture() -> String {
        format!(
            "{}/../../tests/fixtures/screen_1080p.png",
            env!("CARGO_MANIFEST_DIR")
        )
    }

    #[test]
    fn vision_shared_capture_reads_original_fixture() {
        let capture = SharedCapture::from_stub(StubCapture::from_fixture(fixture()));
        assert!(capture.is_available());
        let frame = capture
            .capture(Region::new(4, 4, 8, 8), Duration::from_millis(10))
            .expect("fixture frame");
        assert_eq!((frame.width, frame.height), (8, 8));
    }

    #[test]
    fn vision_shared_capture_missing_fixture_degrades() {
        let capture = SharedCapture::from_stub(StubCapture::from_fixture("missing.png"));
        assert!(!capture.is_available());
        assert_eq!(
            capture.capture(Region::full(1, 1), Duration::ZERO),
            None
        );
    }
}
