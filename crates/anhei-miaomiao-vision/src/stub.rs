//! 按注入结果应答的视觉后端桩，逻辑层完全可测且无需 GPU。

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::backend_trait::{
    poll_budgeted, to_global, Found, PixelColor, Region, SlotGrid, VisionBackend,
};
use crate::recorder::VisionCall;

/// 桩后端的注入结果。坐标均为搜索区域内的局部坐标。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct StubResponses {
    pub text: Option<Found>,
    pub image: Option<Found>,
    pub grid: Vec<Option<Found>>,
    pub centroid: Option<Found>,
    pub color: Option<PixelColor>,
    pub text_gone: bool,
    /// 前 N 次探测返回未命中，用于覆盖超时路径。
    pub pending_polls: u32,
}

/// 可配置超时与注入结果的视觉后端桩。
#[derive(Debug, Clone)]
pub struct StubVision {
    responses: Arc<Mutex<StubResponses>>,
    max_timeout: Duration,
    calls: Arc<Mutex<Vec<VisionCall>>>,
}

impl Default for StubVision {
    fn default() -> Self {
        Self {
            responses: Arc::new(Mutex::new(StubResponses::default())),
            max_timeout: Duration::from_secs(5),
            calls: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl StubVision {
    /// 创建带注入结果的桩。
    pub fn new(responses: StubResponses) -> Self {
        let backend = Self::default();
        backend.set_responses(responses);
        backend
    }

    /// 配置超时上限；上层传入的超时会被截断到此值。
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.max_timeout = timeout;
        self
    }

    /// 计算实际生效的超时。
    pub fn clamped_timeout(&self, requested: Duration) -> Duration {
        requested.min(self.max_timeout)
    }

    /// 替换注入结果。
    pub fn set_responses(&self, responses: StubResponses) {
        *self.lock_responses() = responses;
    }

    /// 设置后续多少次探测保持未命中。
    pub fn set_pending_polls(&self, count: u32) {
        self.lock_responses().pending_polls = count;
    }

    /// 返回已记录的调用序列。
    pub fn calls(&self) -> Vec<VisionCall> {
        self.calls.lock().unwrap_or_else(|error| error.into_inner()).clone()
    }

    fn lock_responses(&self) -> MutexGuard<'_, StubResponses> {
        self.responses.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn ready(&self) -> bool {
        let mut responses = self.lock_responses();
        if responses.pending_polls > 0 {
            responses.pending_polls -= 1;
            false
        } else {
            true
        }
    }

    fn record(&self, call: VisionCall) {
        self.calls
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(call);
    }
}

impl VisionBackend for StubVision {
    fn find_text(&self, text: &str, region: Region, timeout: Duration) -> Option<Found> {
        let effective = self.clamped_timeout(timeout);
        self.record(VisionCall::find_text(text, region, effective));
        let local = poll_budgeted(effective, || {
            if self.ready() {
                self.lock_responses().text.clone()
            } else {
                None
            }
        })?;
        Some(to_global(region, local))
    }

    fn find_image(&self, template: &str, region: Region, timeout: Duration) -> Option<Found> {
        let effective = self.clamped_timeout(timeout);
        self.record(VisionCall::find_image(template, region, effective));
        let local = poll_budgeted(effective, || {
            if self.ready() {
                self.lock_responses().image.clone()
            } else {
                None
            }
        })?;
        Some(to_global(region, local))
    }

    fn wait_text_gone(&self, text: &str, region: Region, timeout: Duration) -> bool {
        let effective = self.clamped_timeout(timeout);
        self.record(VisionCall::wait_text_gone(text, region, effective));
        poll_budgeted(effective, || {
            Some(self.ready() && self.lock_responses().text_gone)
        })
        .unwrap_or(false)
    }

    fn read_slot_grid(&self, slots: usize, region: Region, timeout: Duration) -> SlotGrid {
        let effective = self.clamped_timeout(timeout);
        self.record(VisionCall::read_slot_grid(slots, region, effective));
        if poll_budgeted(effective, || Some(self.ready())).is_none() {
            return SlotGrid::default();
        }
        let responses = self.lock_responses();
        let cells = (0..slots)
            .map(|index| {
                responses
                    .grid
                    .get(index)
                    .cloned()
                    .flatten()
                    .map(|local| to_global(region, local))
            })
            .collect();
        SlotGrid { cells }
    }

    fn region_centroid(&self, region: Region, timeout: Duration) -> Option<Found> {
        let effective = self.clamped_timeout(timeout);
        self.record(VisionCall::region_centroid(region, effective));
        let local = poll_budgeted(effective, || {
            if self.ready() {
                self.lock_responses().centroid.clone()
            } else {
                None
            }
        })?;
        Some(to_global(region, local))
    }

    fn color(&self, x: u32, y: u32, timeout: Duration) -> Option<PixelColor> {
        let effective = self.clamped_timeout(timeout);
        self.record(VisionCall::color(x, y, effective));
        poll_budgeted(effective, || {
            if self.ready() {
                self.lock_responses().color
            } else {
                None
            }
        })
    }
}
