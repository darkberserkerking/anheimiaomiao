//! 视觉后端 trait 与完全可测的逻辑层（坐标换算、超时轮询、去抖）。
//!
//! 真实的 MNN 推理与 D3D11 模板匹配不在此模块实现；所有上层只依赖此 trait。

use serde::{Deserialize, Serialize};
use std::thread;
use std::time::{Duration, Instant};

/// 一次视觉命中的描述。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Found {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub confidence: f32,
    pub text: String,
}

impl Found {
    /// 构造一个只有中心坐标与置信度的命中。
    pub fn at(x: f32, y: f32, confidence: f32) -> Self {
        Self {
            x,
            y,
            width: 0.0,
            height: 0.0,
            confidence,
            text: String::new(),
        }
    }

    /// 返回命中中心点。
    pub fn center(&self) -> (f32, f32) {
        (self.x, self.y)
    }
}

/// 搜索区域，坐标以帧左上角为原点。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Region {
    /// 构造区域。
    pub fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// 全屏区域。
    pub fn full(width: u32, height: u32) -> Self {
        Self::new(0, 0, width, height)
    }
}

/// 像素颜色。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct PixelColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl PixelColor {
    /// 转为 RGBA 字节。
    pub fn to_rgba(self) -> [u8; 4] {
        [self.r, self.g, self.b, 255]
    }
}

/// 槽位网格读取结果。`None` 表示该槽位为空。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct SlotGrid {
    pub cells: Vec<Option<Found>>,
}

impl SlotGrid {
    /// 槽位数量。
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    /// 是否没有任何槽位。
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }
}

/// 捕获帧：RGBA8888 像素缓冲。
#[derive(Debug, Clone, PartialEq)]
pub struct CapturedFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl CapturedFrame {
    /// 由像素缓冲构造帧。
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        Self {
            width,
            height,
            rgba,
        }
    }

    /// 构造纯色帧。
    pub fn solid(width: u32, height: u32, color: PixelColor) -> Self {
        let rgba = color.to_rgba().repeat((width as usize) * (height as usize));
        Self::new(width, height, rgba)
    }

    /// 读取帧内某点颜色，越界返回 `None`。
    pub fn pixel(&self, x: u32, y: u32) -> Option<PixelColor> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        let bytes = self.rgba.get(index..index + 4)?;
        Some(PixelColor {
            r: bytes[0],
            g: bytes[1],
            b: bytes[2],
        })
    }

    /// 按区域裁剪出一帧，超出部分用透明黑补齐。
    pub fn crop(&self, region: Region) -> Self {
        let mut rgba = Vec::with_capacity((region.width as usize) * (region.height as usize) * 4);
        for y in 0..region.height {
            for x in 0..region.width {
                let color = self
                    .pixel(region.x + x, region.y + y)
                    .unwrap_or_default();
                rgba.extend_from_slice(&color.to_rgba());
            }
        }
        Self::new(region.width, region.height, rgba)
    }
}

/// 视觉后端：所有方法都带超时参数，命中失败统一返回 `None`。
pub trait VisionBackend {
    fn find_text(&self, text: &str, region: Region, timeout: Duration) -> Option<Found>;
    fn find_image(&self, template: &str, region: Region, timeout: Duration) -> Option<Found>;
    fn wait_text_gone(&self, text: &str, region: Region, timeout: Duration) -> bool;
    fn read_slot_grid(&self, slots: usize, region: Region, timeout: Duration) -> SlotGrid;
    fn region_centroid(&self, region: Region, timeout: Duration) -> Option<Found>;
    fn color(&self, x: u32, y: u32, timeout: Duration) -> Option<PixelColor>;
}

/// 把区域内局部坐标换算为帧全局坐标。
pub fn to_global(region: Region, local: Found) -> Found {
    Found {
        x: local.x + region.x as f32,
        y: local.y + region.y as f32,
        ..local
    }
}

/// 使用注入时钟的纯逻辑轮询，便于确定性单测。
pub fn poll_with_clock<T, P, C>(timeout: Duration, mut probe: P, mut clock: C) -> Option<T>
where
    P: FnMut() -> Option<T>,
    C: FnMut() -> Duration,
{
    loop {
        if let Some(value) = probe() {
            return Some(value);
        }
        if clock() >= timeout {
            return None;
        }
    }
}

/// 使用虚拟 1ms 步进的轮询，桩实现专用，避免测试真实等待。
pub fn poll_budgeted<T, P>(timeout: Duration, probe: P) -> Option<T>
where
    P: FnMut() -> Option<T>,
{
    let mut elapsed = Duration::ZERO;
    poll_with_clock(timeout, probe, || {
        elapsed += Duration::from_millis(1);
        elapsed
    })
}

/// 真实时间轮询：每轮失败后按 `interval` 休眠，超时返回 `None`。
pub fn poll_until<T, P>(timeout: Duration, interval: Duration, probe: P) -> Option<T>
where
    P: FnMut() -> Option<T>,
{
    let start = Instant::now();
    poll_with_clock(timeout, probe, || {
        let elapsed = start.elapsed();
        if elapsed < timeout {
            thread::sleep(interval.min(timeout - elapsed));
        }
        elapsed
    })
}

/// 去抖：连续 `required` 次相同结果才被采纳。
pub fn debounce<T: Clone + PartialEq>(samples: &[T], required: usize) -> Option<T> {
    if required == 0 || samples.len() < required {
        return None;
    }
    let mut streak = 1usize;
    for index in 1..samples.len() {
        if samples[index] == samples[index - 1] {
            streak += 1;
        } else {
            streak = 1;
        }
        if streak >= required {
            return Some(samples[index].clone());
        }
    }
    None
}
