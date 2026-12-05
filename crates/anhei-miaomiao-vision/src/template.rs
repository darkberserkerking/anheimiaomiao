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

/// 找图/等图默认的稠密尺度阶梯：主尺度上下 ±18% 共五档（原版 1.7.0）。
pub const DENSE_SCALES: [f32; 5] = [0.82, 0.91, 1.0, 1.09, 1.18];

/// 双线性缩放灰度模板（尺度阶梯用）。
pub fn resize_gray(template: &GrayTemplate, scale: f32) -> Option<GrayTemplate> {
    if !scale.is_finite() || scale <= 0.05 || scale > 4.0 {
        return None;
    }
    let width = ((template.width as f32) * scale).round().max(3.0) as u32;
    let height = ((template.height as f32) * scale).round().max(3.0) as u32;
    if width == template.width && height == template.height {
        return Some(template.clone());
    }
    let mut data = Vec::with_capacity((width as usize) * (height as usize));
    for y in 0..height {
        let sy = ((y as f32 + 0.5) * template.height as f32 / height as f32 - 0.5)
            .clamp(0.0, template.height.saturating_sub(1) as f32);
        for x in 0..width {
            let sx = ((x as f32 + 0.5) * template.width as f32 / width as f32 - 0.5)
                .clamp(0.0, template.width.saturating_sub(1) as f32);
            let x0 = sx.floor() as u32;
            let y0 = sy.floor() as u32;
            let x1 = (x0 + 1).min(template.width.saturating_sub(1));
            let y1 = (y0 + 1).min(template.height.saturating_sub(1));
            let fx = sx - x0 as f32;
            let fy = sy - y0 as f32;
            let at = |px: u32, py: u32| {
                template.data
                    .get((py as usize) * template.width as usize + px as usize)
                    .copied()
                    .unwrap_or(0.0)
            };
            let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
            let bottom = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
            data.push(top * (1.0 - fy) + bottom * fy);
        }
    }
    Some(GrayTemplate {
        width,
        height,
        data,
    })
}

/// 多尺度命中：`found` 的宽高是缩放后的实际匹配尺寸。
#[derive(Debug, Clone, PartialEq)]
pub struct ScaleHit {
    pub found: Found,
    pub scale: f32,
}

impl CpuNaiveMatcher {
    /// 单尺度匹配，同时返回最高分（即便低于阈值），用于"超时把实测最高分写入结果"。
    pub fn match_template_scored(
        &self,
        frame: &CapturedFrame,
        template: &GrayTemplate,
        region: Region,
    ) -> (Option<Found>, f32) {
        let width = template.width as usize;
        let height = template.height as usize;
        if width == 0 || height == 0 || template.data.len() < width * height {
            return (None, 0.0);
        }
        let template_data = &template.data[..width * height];
        let x0 = (region.x as usize).min(frame.width as usize);
        let y0 = (region.y as usize).min(frame.height as usize);
        let x1 = (x0 + region.width as usize).min(frame.width as usize);
        let y1 = (y0 + region.height as usize).min(frame.height as usize);
        if x1.saturating_sub(x0) < width || y1.saturating_sub(y0) < height {
            return (None, 0.0);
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
        if !best_score.is_finite() {
            return (None, 0.0);
        }
        let found = if best_score >= self.threshold {
            Some(Found {
                x: (best_x + width / 2) as f32,
                y: (best_y + height / 2) as f32,
                width: width as f32,
                height: height as f32,
                confidence: best_score,
                text: String::new(),
            })
        } else {
            None
        };
        (found, best_score)
    }

    /// 稠密尺度阶梯匹配：逐尺度跑 ZNCC，跨尺度按中心距离去重，返回分数最高的命中与实际尺度。
    pub fn match_multiscale(
        &self,
        frame: &CapturedFrame,
        template: &GrayTemplate,
        region: Region,
        scales: &[f32],
    ) -> (Option<ScaleHit>, f32) {
        let mut hits: Vec<ScaleHit> = Vec::new();
        let mut best_score_all = 0.0f32;
        for &scale in scales {
            let Some(scaled) = resize_gray(template, scale) else {
                continue;
            };
            let (found, score) = self.match_template_scored(frame, &scaled, region);
            if score > best_score_all {
                best_score_all = score;
            }
            let Some(found) = found else { continue };
            let dedupe_radius = ((scaled.width.min(scaled.height) as f32) * 0.25).max(6.0);
            let duplicate = hits.iter_mut().find(|hit| {
                let dx = hit.found.x - found.x;
                let dy = hit.found.y - found.y;
                (dx * dx + dy * dy).sqrt() < dedupe_radius
            });
            match duplicate {
                Some(existing) => {
                    if found.confidence > existing.found.confidence {
                        *existing = ScaleHit { found, scale };
                    }
                }
                None => hits.push(ScaleHit { found, scale }),
            }
        }
        hits.sort_by(|left, right| {
            right
                .found
                .confidence
                .partial_cmp(&left.found.confidence)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        (hits.into_iter().next(), best_score_all)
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

#[cfg(test)]
mod tests {
    use super::{resize_gray, CpuNaiveMatcher, GrayTemplate, DENSE_SCALES};
    use crate::backend_trait::{CapturedFrame, Region};

    fn noise_template(width: u32, height: u32, seed: u32) -> GrayTemplate {
        let mut data = Vec::with_capacity((width * height) as usize);
        let mut state = seed;
        for _ in 0..width * height {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            data.push(((state >> 16) & 0xFF) as f32 / 255.0);
        }
        GrayTemplate {
            width,
            height,
            data,
        }
    }

    fn noise_frame(width: u32, height: u32, seed: u32) -> CapturedFrame {
        let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
        let mut state = seed;
        for index in 0..(width as usize) * (height as usize) {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let value = ((state >> 16) & 0xFF) as u8;
            let at = index * 4;
            rgba[at] = value;
            rgba[at + 1] = value;
            rgba[at + 2] = value;
            rgba[at + 3] = 255;
        }
        CapturedFrame::new(width, height, rgba)
    }

    fn paste_gray(frame: &mut CapturedFrame, template: &GrayTemplate, x: u32, y: u32) {
        for row in 0..template.height {
            for column in 0..template.width {
                let value = (template.data[(row as usize) * template.width as usize + column as usize]
                    * 255.0)
                    .clamp(0.0, 255.0) as u8;
                let at = (((row + y) as usize) * frame.width as usize + (column + x) as usize) * 4;
                frame.rgba[at] = value;
                frame.rgba[at + 1] = value;
                frame.rgba[at + 2] = value;
                frame.rgba[at + 3] = 255;
            }
        }
    }

    #[test]
    fn resize_identity_and_scaled_sizes() {
        let template = noise_template(20, 10, 7);
        let same = resize_gray(&template, 1.0).expect("identity");
        assert_eq!(same.width, 20);
        assert_eq!(same.height, 10);
        let scaled = resize_gray(&template, 1.1).expect("scaled");
        assert_eq!(scaled.width, 22);
        assert_eq!(scaled.height, 11);
        assert!(resize_gray(&template, 0.0).is_none());
        assert!(resize_gray(&template, -1.0).is_none());
    }

    #[test]
    fn multiscale_finds_scaled_embedding() {
        let base = noise_template(24, 24, 9);
        let scaled = resize_gray(&base, 1.09).expect("scaled");
        let mut frame = noise_frame(100, 100, 3);
        let (x, y) = (40u32, 30u32);
        paste_gray(&mut frame, &scaled, x, y);
        let (hit, best_score) = CpuNaiveMatcher::new(0.9).match_multiscale(
            &frame,
            &base,
            Region::full(100, 100),
            &DENSE_SCALES,
        );
        let hit = hit.expect("hit");
        assert!((hit.scale - 1.09).abs() < 0.02, "scale={}", hit.scale);
        let expected_x = x as f32 + scaled.width as f32 / 2.0;
        let expected_y = y as f32 + scaled.height as f32 / 2.0;
        assert!((hit.found.x - expected_x).abs() <= 3.0, "x={}", hit.found.x);
        assert!((hit.found.y - expected_y).abs() <= 3.0, "y={}", hit.found.y);
        assert!(hit.found.confidence > 0.9);
        assert!(best_score > 0.9);
    }

    #[test]
    fn multi_scale_reports_best_score_even_when_missing() {
        let template = noise_template(16, 16, 11);
        let frame = noise_frame(80, 80, 5);
        let (hit, best_score) = CpuNaiveMatcher::new(0.99).match_multiscale(
            &frame,
            &template,
            Region::full(80, 80),
            &DENSE_SCALES,
        );
        // 随机纹理的 ZNCC 不会恰好 0.99，未命中时仍应给出实测最高分。
        assert!(hit.is_none());
        assert!(best_score > 0.0 && best_score < 0.99, "score={best_score}");
    }

    #[test]
    fn identical_template_hits_at_scale_one() {
        let base = noise_template(20, 20, 13);
        let mut frame = noise_frame(90, 90, 17);
        paste_gray(&mut frame, &base, 31, 22);
        let (hit, _) = CpuNaiveMatcher::new(0.95).match_multiscale(
            &frame,
            &base,
            Region::full(90, 90),
            &DENSE_SCALES,
        );
        let hit = hit.expect("hit");
        assert!((hit.scale - 1.0).abs() < 0.01, "scale={}", hit.scale);
        assert!((hit.found.x - 41.0).abs() <= 2.0, "x={}", hit.found.x);
        assert!((hit.found.y - 32.0).abs() <= 2.0, "y={}", hit.found.y);
    }
}
