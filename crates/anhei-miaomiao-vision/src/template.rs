//! 模板匹配 trait 与 ZNCC 的 CPU 朴素实现。

use std::time::Duration;

use crate::backend_trait::{CapturedFrame, Found, Region};

/// 灰度模板。
#[derive(Debug, Clone, PartialEq)]
pub struct GrayTemplate {
    pub width: u32,
    pub height: u32,
    pub data: Vec<f32>,
}

impl GrayTemplate {
    /// 从 RGBA 像素构造灰度模板。
    pub fn from_rgba(rgba: &[u8], width: u32, height: u32) -> Self {
        let mut data = Vec::with_capacity((width as usize) * (height as usize));
        for index in 0..(width as usize) * (height as usize) {
            let offset = index * 4;
            if offset + 3 >= rgba.len() {
                data.push(0.0);
                continue;
            }
            let r = f32::from(rgba[offset]);
            let g = f32::from(rgba[offset + 1]);
            let b = f32::from(rgba[offset + 2]);
            data.push((0.299 * r + 0.587 * g + 0.114 * b) / 255.0);
        }
        Self {
            width,
            height,
            data,
        }
    }
}

/// 零均值归一化互相关。两组数据完全相同返回 1.0。
pub fn zncc(left: &[f32], right: &[f32]) -> f32 {
    if left.is_empty() || left.len() != right.len() {
        return 0.0;
    }
    let count = left.len() as f32;
    let mean_left = left.iter().sum::<f32>() / count;
    let mean_right = right.iter().sum::<f32>() / count;
    let mut numerator = 0.0;
    let mut sum_left = 0.0;
    let mut sum_right = 0.0;
    for index in 0..left.len() {
        let a = left[index] - mean_left;
        let b = right[index] - mean_right;
        numerator += a * b;
        sum_left += a * a;
        sum_right += b * b;
    }
    if sum_left <= 1e-8 || sum_right <= 1e-8 {
        return 0.0;
    }
    numerator / (sum_left.sqrt() * sum_right.sqrt())
}

/// 模板匹配 trait。真实 D3D11 ZNCC 实现在后续阶段以 feature 门控实现。
pub trait TemplateMatcher: Send + Sync {
    fn match_template(
        &self,
        frame: &CapturedFrame,
        template: &GrayTemplate,
        region: Region,
        timeout: Duration,
    ) -> Option<Found>;
}

/// CPU 朴素滑动窗口匹配器，用于夹具坐标校验。
#[derive(Debug, Clone, PartialEq)]
pub struct CpuNaiveMatcher {
    pub threshold: f32,
}

impl Default for CpuNaiveMatcher {
    fn default() -> Self {
        Self { threshold: 0.8 }
    }
}

impl CpuNaiveMatcher {
    /// 构造指定阈值的匹配器。
    pub fn new(threshold: f32) -> Self {
        Self { threshold }
    }

    fn window(&self, frame: &CapturedFrame, x: usize, y: usize, width: usize, height: usize) -> Vec<f32> {
        let mut values = Vec::with_capacity(width * height);
        for row in 0..height {
            for column in 0..width {
                let color = frame
                    .pixel((x + column) as u32, (y + row) as u32)
                    .unwrap_or_default();
                let r = f32::from(color.r);
                let g = f32::from(color.g);
                let b = f32::from(color.b);
                values.push((0.299 * r + 0.587 * g + 0.114 * b) / 255.0);
            }
        }
        values
    }
}

impl TemplateMatcher for CpuNaiveMatcher {
    fn match_template(
        &self,
        frame: &CapturedFrame,
        template: &GrayTemplate,
        region: Region,
        _timeout: Duration,
    ) -> Option<Found> {
        let width = template.width as usize;
        let height = template.height as usize;
        if width == 0 || height == 0 || template.data.len() < width * height {
            return None;
        }
        let template_data = &template.data[..width * height];
        let x0 = (region.x as usize).min(frame.width as usize);
        let y0 = (region.y as usize).min(frame.height as usize);
        let x1 = (x0 + region.width as usize).min(frame.width as usize);
        let y1 = (y0 + region.height as usize).min(frame.height as usize);
        if x1.saturating_sub(x0) < width || y1.saturating_sub(y0) < height {
            return None;
        }
        let mut best_score = f32::NEG_INFINITY;
        let mut best_x = x0;
        let mut best_y = y0;
        for y in y0..=(y1 - height) {
            for x in x0..=(x1 - width) {
                let candidate = self.window(frame, x, y, width, height);
                let score = zncc(template_data, &candidate);
                if score > best_score {
                    best_score = score;
                    best_x = x;
                    best_y = y;
                }
            }
        }
        if best_score < self.threshold {
            return None;
        }
        Some(Found {
            x: (best_x + width / 2) as f32,
            y: (best_y + height / 2) as f32,
            width: width as f32,
            height: height as f32,
            confidence: best_score,
            text: String::new(),
        })
    }
}
