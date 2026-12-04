//! OCR trait 与返回夹具坐标的桩实现。

use std::time::Duration;

use crate::backend_trait::{poll_budgeted, CapturedFrame, Found, Region, VisionBackend, to_global};

/// StubOcr 单次识别的最大轮询预算，避免传入超大 timeout 拖慢测试。
pub const STUB_OCR_MAX_TIMEOUT: Duration = Duration::from_secs(5);

/// 把识别超时钳制到桩实现预算内。
pub fn clamp_ocr_timeout(timeout: Duration) -> Duration {
    timeout.min(STUB_OCR_MAX_TIMEOUT)
}

/// 文字识别 trait。真实 PP-OCRv6 Tiny 在后续阶段以 feature 门控实现。
pub trait OcrEngine: Send + Sync {
    /// 在指定区域内识别文字，返回区域局部坐标的命中。
    fn recognize(
        &self,
        frame: &CapturedFrame,
        text: &str,
        region: Region,
        timeout: Duration,
    ) -> Option<Found>;
}

/// 按注入结果应答的 OCR 桩。
#[derive(Debug, Clone, Default)]
pub struct StubOcr {
    /// 期望识别的文字；为空表示接受任意文字。
    pub text: String,
    /// 注入的命中（局部坐标）。
    pub found: Option<Found>,
    /// 前 N 次探测返回未命中，用于测试超时路径。
    pub pending_polls: u32,
}

impl OcrEngine for StubOcr {
    fn recognize(
        &self,
        _frame: &CapturedFrame,
        text: &str,
        region: Region,
        timeout: Duration,
    ) -> Option<Found> {
        if !self.text.is_empty() && self.text != text {
            return None;
        }
        let mut pending = self.pending_polls;
        let effective_timeout = clamp_ocr_timeout(timeout);
        let found = poll_budgeted(effective_timeout, || {
            if pending > 0 {
                pending -= 1;
                None
            } else {
                self.found.clone()
            }
        })?;
        Some(to_global(region, found))
    }
}

/// 将 OCR 结果适配为通用视觉后端。
#[derive(Debug, Clone)]
pub struct OcrVisionAdapter<O: OcrEngine> {
    engine: O,
}

impl<O: OcrEngine> OcrVisionAdapter<O> {
    /// 包装一个 OCR 引擎。
    pub fn new(engine: O) -> Self {
        Self { engine }
    }
}

impl<O: OcrEngine> VisionBackend for OcrVisionAdapter<O> {
    fn find_text(&self, text: &str, region: Region, timeout: Duration) -> Option<Found> {
        let frame = CapturedFrame::solid(region.width.max(1), region.height.max(1), Default::default());
        self.engine.recognize(&frame, text, region, timeout)
    }

    fn find_image(&self, _template: &str, _region: Region, _timeout: Duration) -> Option<Found> {
        None
    }

    fn wait_text_gone(&self, text: &str, region: Region, timeout: Duration) -> bool {
        crate::backend_trait::poll_budgeted(timeout, || {
            Some(self.find_text(text, region, Duration::from_millis(1)).is_none())
        })
        .is_some()
    }

    fn read_slot_grid(&self, _slots: usize, _region: Region, _timeout: Duration) -> crate::backend_trait::SlotGrid {
        Default::default()
    }

    fn region_centroid(&self, _region: Region, _timeout: Duration) -> Option<Found> {
        None
    }

    fn color(&self, _x: u32, _y: u32, _timeout: Duration) -> Option<crate::backend_trait::PixelColor> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{clamp_ocr_timeout, OcrEngine, StubOcr, STUB_OCR_MAX_TIMEOUT};
    use crate::backend_trait::{CapturedFrame, Found, Region};
    use std::time::{Duration, Instant};

    #[test]
    fn stub_ocr_clamps_excessive_timeout_and_stays_bounded() {
        assert_eq!(
            clamp_ocr_timeout(Duration::from_secs(3600)),
            STUB_OCR_MAX_TIMEOUT
        );
        assert_eq!(
            clamp_ocr_timeout(Duration::from_millis(20)),
            Duration::from_millis(20)
        );

        let engine = StubOcr {
            pending_polls: u32::MAX,
            found: Some(Found::at(2.0, 3.0, 1.0)),
            ..StubOcr::default()
        };
        let frame = CapturedFrame::solid(8, 8, Default::default());
        let start = Instant::now();
        let found = engine.recognize(&frame, "任意", Region::full(8, 8), Duration::from_secs(3600));
        assert!(found.is_none());
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "钳制后应在数秒内结束，实际 {:?}",
            start.elapsed()
        );
    }
}
