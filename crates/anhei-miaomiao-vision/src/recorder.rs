//! 视觉调用录制与回放：逐帧保存调用与结果，供上层做确定性回归。

use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::backend_trait::{
    CapturedFrame, Found, PixelColor, Region, SlotGrid, VisionBackend,
};

/// 一次视觉调用。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum VisionCall {
    FindText {
        text: String,
        region: Region,
        timeout_ms: u64,
    },
    FindImage {
        template: String,
        region: Region,
        timeout_ms: u64,
    },
    WaitTextGone {
        text: String,
        region: Region,
        timeout_ms: u64,
    },
    ReadSlotGrid {
        slots: usize,
        region: Region,
        timeout_ms: u64,
    },
    RegionCentroid {
        region: Region,
        timeout_ms: u64,
    },
    Color {
        x: u32,
        y: u32,
        timeout_ms: u64,
    },
}

impl VisionCall {
    /// 构造文字查找调用。
    pub fn find_text(text: impl Into<String>, region: Region, timeout: Duration) -> Self {
        Self::FindText {
            text: text.into(),
            region,
            timeout_ms: timeout.as_millis() as u64,
        }
    }

    /// 构造模板查找调用。
    pub fn find_image(template: impl Into<String>, region: Region, timeout: Duration) -> Self {
        Self::FindImage {
            template: template.into(),
            region,
            timeout_ms: timeout.as_millis() as u64,
        }
    }

    /// 构造文字消失等待调用。
    pub fn wait_text_gone(text: impl Into<String>, region: Region, timeout: Duration) -> Self {
        Self::WaitTextGone {
            text: text.into(),
            region,
            timeout_ms: timeout.as_millis() as u64,
        }
    }

    /// 构造槽位网格读取调用。
    pub fn read_slot_grid(slots: usize, region: Region, timeout: Duration) -> Self {
        Self::ReadSlotGrid {
            slots,
            region,
            timeout_ms: timeout.as_millis() as u64,
        }
    }

    /// 构造区域质心调用。
    pub fn region_centroid(region: Region, timeout: Duration) -> Self {
        Self::RegionCentroid {
            region,
            timeout_ms: timeout.as_millis() as u64,
        }
    }

    /// 构造取色调用。
    pub fn color(x: u32, y: u32, timeout: Duration) -> Self {
        Self::Color {
            x,
            y,
            timeout_ms: timeout.as_millis() as u64,
        }
    }
}

/// 一次视觉调用的结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum VisionResult {
    Found(Found),
    Missing,
    Gone,
    Grid(SlotGrid),
    Pixel(PixelColor),
}

impl VisionResult {
    /// 取命中结果。
    pub fn as_found(&self) -> Option<Found> {
        match self {
            Self::Found(found) => Some(found.clone()),
            _ => None,
        }
    }

    /// 取像素结果。
    pub fn as_pixel(&self) -> Option<PixelColor> {
        match self {
            Self::Pixel(color) => Some(*color),
            _ => None,
        }
    }

    /// 取槽位网格结果。
    pub fn as_grid(&self) -> Option<SlotGrid> {
        match self {
            Self::Grid(grid) => Some(grid.clone()),
            _ => None,
        }
    }

    /// 是否为「文字已消失」。
    pub fn is_gone(&self) -> bool {
        matches!(self, Self::Gone)
    }
}

/// 一帧录制数据：调用 + 结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct VisionFrame {
    pub call: Option<VisionCall>,
    pub result: Option<VisionResult>,
}

impl VisionFrame {
    /// 构造一帧。
    pub fn new(call: VisionCall, result: VisionResult) -> Self {
        Self {
            call: Some(call),
            result: Some(result),
        }
    }
}

/// 包装任意后端，把每次调用及结果记录下来。
#[derive(Debug)]
pub struct VisionRecorder<B: VisionBackend> {
    backend: B,
    frames: Mutex<Vec<VisionFrame>>,
}

impl<B: VisionBackend> VisionRecorder<B> {
    /// 创建录制器。
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            frames: Mutex::new(Vec::new()),
        }
    }

    /// 返回已录制帧的快照。
    pub fn frames(&self) -> Vec<VisionFrame> {
        self.frames.lock().unwrap_or_else(|error| error.into_inner()).clone()
    }

    /// 消耗录制器，取出全部帧。
    pub fn into_frames(self) -> Vec<VisionFrame> {
        self.frames.into_inner().unwrap_or_else(|error| error.into_inner())
    }

    fn push(&self, call: VisionCall, result: VisionResult) {
        self.frames
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(VisionFrame::new(call, result));
    }
}

impl<B: VisionBackend> VisionBackend for VisionRecorder<B> {
    fn find_text(&self, text: &str, region: Region, timeout: Duration) -> Option<Found> {
        let call = VisionCall::find_text(text, region, timeout);
        let found = self.backend.find_text(text, region, timeout);
        let result = match &found {
            Some(value) => VisionResult::Found(value.clone()),
            None => VisionResult::Missing,
        };
        self.push(call, result);
        found
    }

    fn find_image(&self, template: &str, region: Region, timeout: Duration) -> Option<Found> {
        let call = VisionCall::find_image(template, region, timeout);
        let found = self.backend.find_image(template, region, timeout);
        let result = match &found {
            Some(value) => VisionResult::Found(value.clone()),
            None => VisionResult::Missing,
        };
        self.push(call, result);
        found
    }

    fn wait_text_gone(&self, text: &str, region: Region, timeout: Duration) -> bool {
        let call = VisionCall::wait_text_gone(text, region, timeout);
        let gone = self.backend.wait_text_gone(text, region, timeout);
        let result = if gone {
            VisionResult::Gone
        } else {
            VisionResult::Missing
        };
        self.push(call, result);
        gone
    }

    fn read_slot_grid(&self, slots: usize, region: Region, timeout: Duration) -> SlotGrid {
        let call = VisionCall::read_slot_grid(slots, region, timeout);
        let grid = self.backend.read_slot_grid(slots, region, timeout);
        self.push(call, VisionResult::Grid(grid.clone()));
        grid
    }

    fn region_centroid(&self, region: Region, timeout: Duration) -> Option<Found> {
        let call = VisionCall::region_centroid(region, timeout);
        let found = self.backend.region_centroid(region, timeout);
        let result = match &found {
            Some(value) => VisionResult::Found(value.clone()),
            None => VisionResult::Missing,
        };
        self.push(call, result);
        found
    }

    fn color(&self, x: u32, y: u32, timeout: Duration) -> Option<PixelColor> {
        let call = VisionCall::color(x, y, timeout);
        let color = self.backend.color(x, y, timeout);
        let result = match color {
            Some(value) => VisionResult::Pixel(value),
            None => VisionResult::Missing,
        };
        self.push(call, result);
        color
    }
}

/// 按录制帧逐条回放的后端。调用不匹配时返回降级值并计数，不 panic。
#[derive(Debug, Default)]
pub struct VisionReplayer {
    frames: Vec<VisionFrame>,
    cursor: Mutex<usize>,
    mismatches: Mutex<usize>,
}

impl VisionReplayer {
    /// 用录制帧创建回放器。
    pub fn new(frames: Vec<VisionFrame>) -> Self {
        Self {
            frames,
            cursor: Mutex::new(0),
            mismatches: Mutex::new(0),
        }
    }

    /// 从录制器直接创建回放器。
    pub fn from_recorder<B: VisionBackend>(recorder: &VisionRecorder<B>) -> Self {
        Self::new(recorder.frames())
    }

    /// 剩余帧数。
    pub fn remaining(&self) -> usize {
        self.frames.len().saturating_sub(*self.cursor.lock().unwrap_or_else(|error| error.into_inner()))
    }

    /// 调用序列不匹配的次数。
    pub fn mismatches(&self) -> usize {
        *self.mismatches.lock().unwrap_or_else(|error| error.into_inner())
    }

    /// 已回放的调用序列。
    pub fn replayed_calls(&self) -> Vec<Option<VisionCall>> {
        let cursor = *self.cursor.lock().unwrap_or_else(|error| error.into_inner());
        self.frames[..cursor]
            .iter()
            .map(|frame| frame.call.clone())
            .collect()
    }

    fn advance(&self, call: VisionCall) -> Option<VisionResult> {
        let mut cursor = self.cursor.lock().unwrap_or_else(|error| error.into_inner());
        let frame = self.frames.get(*cursor)?;
        if frame.call.as_ref() != Some(&call) {
            *self.mismatches.lock().unwrap_or_else(|error| error.into_inner()) += 1;
            return None;
        }
        *cursor += 1;
        frame.result.clone()
    }
}

impl VisionBackend for VisionReplayer {
    fn find_text(&self, text: &str, region: Region, timeout: Duration) -> Option<Found> {
        self.advance(VisionCall::find_text(text, region, timeout))?
            .as_found()
    }

    fn find_image(&self, template: &str, region: Region, timeout: Duration) -> Option<Found> {
        self.advance(VisionCall::find_image(template, region, timeout))?
            .as_found()
    }

    fn wait_text_gone(&self, text: &str, region: Region, timeout: Duration) -> bool {
        self.advance(VisionCall::wait_text_gone(text, region, timeout))
            .is_some_and(|result| result.is_gone())
    }

    fn read_slot_grid(&self, slots: usize, region: Region, timeout: Duration) -> SlotGrid {
        self.advance(VisionCall::read_slot_grid(slots, region, timeout))
            .and_then(|result| result.as_grid())
            .unwrap_or_default()
    }

    fn region_centroid(&self, region: Region, timeout: Duration) -> Option<Found> {
        self.advance(VisionCall::region_centroid(region, timeout))?
            .as_found()
    }

    fn color(&self, x: u32, y: u32, timeout: Duration) -> Option<PixelColor> {
        self.advance(VisionCall::color(x, y, timeout))?
            .as_pixel()
    }
}

/// 序列化的录制数据可从 JSON 恢复，供跨进程回归使用。
pub fn decode_frames(json: &str) -> Result<Vec<VisionFrame>, serde_json::Error> {
    serde_json::from_str(json)
}

/// 把录制数据序列化为 JSON。
pub fn encode_frames(frames: &[VisionFrame]) -> Result<String, serde_json::Error> {
    serde_json::to_string(frames)
}

/// 仅用于让 `CapturedFrame` 与录制模块的类型在同一门面下可见。
pub type RecordedFrameSource = CapturedFrame;
