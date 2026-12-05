//! PP-OCRv6 + MNN 推理管线：检测（DBNet 风格概率图）→ 连通域取框 → 逐框识别（CTC）。
//!
//! 预处理与后处理都在 Rust 里完成，C++ shim 只负责"加载模型 + 跑一次前向"。
//! 模型与 MNN 运行时由用户自备，放在 `ANHEI_MNN_DIR`（默认 `<root>/runtime/mnn`）。

#![cfg(windows)]

use std::path::Path;
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};

use crate::bmp::DecodedBmp;
use crate::mnn::{self, MnnModel};

/// 检测输入最长边。
const DET_MAX_SIDE: u32 = 960;
/// 检测概率阈值。
const DET_THRESHOLD: f32 = 0.3;
/// 单次最多识别的文本框数。
const MAX_BOXES: usize = 64;
/// 识别输入高度。
const REC_HEIGHT: u32 = 48;
/// 识别输入最大宽度。
const REC_MAX_WIDTH: u32 = 320;

/// 一行识别结果（坐标相对传入画面）。
#[derive(Debug, Clone, PartialEq)]
pub struct MnnLine {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub confidence: f32,
}

/// 已加载的 OCR 引擎。
pub struct MnnOcr {
    det: MnnModel,
    rec: MnnModel,
    dict: Vec<String>,
}

enum EngineState {
    Ready(MnnOcr),
    Failed(String),
}

static ENGINE: OnceLock<Mutex<Option<EngineState>>> = OnceLock::new();

fn engine_slot() -> &'static Mutex<Option<EngineState>> {
    ENGINE.get_or_init(|| Mutex::new(None))
}

impl MnnOcr {
    /// 从目录加载检测/识别模型与字典。
    pub fn load(dir: &Path) -> Result<Self, String> {
        let missing = mnn::missing_files(dir);
        if !missing.is_empty() {
            return Err(format!(
                "MNN 目录缺少文件：{}（目录：{}）",
                missing.join("、"),
                dir.display()
            ));
        }
        let dict_text = std::fs::read_to_string(dir.join(mnn::DICT_FILE))
            .map_err(|error| format!("读取 OCR 字典失败：{error}"))?;
        let dict: Vec<String> = dict_text
            .lines()
            .map(|line| line.trim_end_matches('\r').to_owned())
            .collect();
        if dict.is_empty() {
            return Err("OCR 字典为空".to_owned());
        }
        let det = MnnModel::load(dir, mnn::DET_FILE)?;
        let rec = MnnModel::load(dir, mnn::REC_FILE)?;
        Ok(Self { det, rec, dict })
    }

    /// 识别整幅画面。
    pub fn recognize(&self, frame: &DecodedBmp) -> Result<Vec<MnnLine>, String> {
        if frame.width < 16 || frame.height < 16 {
            return Err("画面过小，无法 OCR".to_owned());
        }
        let (det_w, det_h) = det_input_size(frame.width, frame.height);
        let det_input = det_preprocess(frame, det_w, det_h);
        let (probs, shape) = self
            .det
            .run(&det_input, &[1, 3, det_h as i32, det_w as i32])?;
        if shape.len() != 4 || probs.len() != (det_w * det_h) as usize {
            return Err(format!("检测输出形状异常：{shape:?}"));
        }
        let boxes = boxes_from_mask(&probs, det_w as usize, det_h as usize, DET_THRESHOLD);
        let scale_x = frame.width as f32 / det_w as f32;
        let scale_y = frame.height as f32 / det_h as f32;

        let mut lines = Vec::new();
        for bbox in boxes.into_iter().take(MAX_BOXES) {
            let x0 = (bbox.x * scale_x).floor().max(0.0) as u32;
            let y0 = (bbox.y * scale_y).floor().max(0.0) as u32;
            let x1 = ((bbox.x + bbox.width) * scale_x).ceil().min(frame.width as f32) as u32;
            let y1 = ((bbox.y + bbox.height) * scale_y).ceil().min(frame.height as f32) as u32;
            if x1 <= x0 + 1 || y1 <= y0 + 1 {
                continue;
            }
            let crop_w = x1 - x0;
            let crop_h = y1 - y0;
            let rec_w = rec_input_width(crop_w, crop_h);
            let rec_input = rec_preprocess(frame, x0, y0, crop_w, crop_h, rec_w);
            let (output, shape) = self.rec.run(&rec_input, &[1, 3, REC_HEIGHT as i32, rec_w as i32])?;
            if shape.len() != 3 {
                continue;
            }
            let time_steps = shape[1].max(0) as usize;
            let classes = shape[2].max(0) as usize;
            if time_steps == 0 || classes == 0 {
                continue;
            }
            let (text, confidence) = ctc_decode(&output, time_steps, classes, &self.dict);
            let text = text.trim().to_owned();
            if text.is_empty() {
                continue;
            }
            lines.push(MnnLine {
                text,
                x: x0 as f32,
                y: y0 as f32,
                width: crop_w as f32,
                height: crop_h as f32,
                confidence,
            });
        }
        Ok(lines)
    }
}

/// 预热：用一张小图跑完整管线（加载 det/rec 模型并做一次推理）。
pub fn warmup(root: &Path) -> Result<(), String> {
    let frame = DecodedBmp {
        width: 64,
        height: 64,
        rgba: vec![0u8; 64 * 64 * 4],
    };
    recognize_cached(root, &frame).map(|_| ())
}

/// 全局单例：首次调用加载，失败结果缓存，避免反复重试拖慢接口。
pub fn recognize_cached(root: &Path, frame: &DecodedBmp) -> Result<Vec<MnnLine>, String> {
    let mut slot = engine_slot().lock().map_err(|_| "OCR 引擎锁不可用".to_owned())?;
    if slot.is_none() {
        let loaded = MnnOcr::load(&mnn::model_dir(root)).map(|engine| (engine, ()));
        *slot = Some(match loaded {
            Ok((engine, _dir)) => EngineState::Ready(engine),
            Err(error) => EngineState::Failed(error),
        });
    }
    match slot.as_ref() {
        Some(EngineState::Ready(engine)) => engine.recognize(frame),
        Some(EngineState::Failed(error)) => Err(error.clone()),
        None => Err("OCR 引擎未初始化".to_owned()),
    }
}

/// 把识别结果转成与 Windows OCR 兼容的 JSON（lines/words 形状一致）。
pub fn to_json(lines: &[MnnLine], elapsed_ms: u128, language: &str) -> Value {
    let text = lines
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    json!({
        "ok": true,
        "ocrEngine": "mnn",
        "text": text,
        "language": language,
        "found": !lines.is_empty(),
        "lineCount": lines.len(),
        "lines": lines.iter().map(|line| json!({
            "text": line.text,
            "x": line.x,
            "y": line.y,
            "width": line.width,
            "height": line.height,
            "centerX": line.x + line.width / 2.0,
            "centerY": line.y + line.height / 2.0,
            "confidence": line.confidence,
            "words": [{
                "text": line.text,
                "x": line.x,
                "y": line.y,
                "width": line.width,
                "height": line.height,
            }],
        })).collect::<Vec<_>>(),
        "elapsedMs": elapsed_ms,
    })
}

/// 检测输入尺寸：最长边 ≤ 960，且为 32 的倍数。
pub fn det_input_size(width: u32, height: u32) -> (u32, u32) {
    let max_side = width.max(height) as f32;
    let scale = (DET_MAX_SIDE as f32 / max_side).min(1.0);
    let mut w = ((width as f32 * scale) / 32.0).round().max(1.0) as u32 * 32;
    let mut h = ((height as f32 * scale) / 32.0).round().max(1.0) as u32 * 32;
    w = w.clamp(32, DET_MAX_SIDE);
    h = h.clamp(32, DET_MAX_SIDE);
    (w, h)
}

/// 识别输入宽度：保持比例，16..320，且为 8 的倍数。
pub fn rec_input_width(width: u32, height: u32) -> u32 {
    let raw = (width as f32 * REC_HEIGHT as f32 / height.max(1) as f32).round() as u32;
    let clamped = raw.clamp(16, REC_MAX_WIDTH);
    clamped.div_ceil(8) * 8
}

/// 双线性缩放后的 RGB 采样（f32，0..1）。
fn sample_rgb(frame: &DecodedBmp, x: f32, y: f32) -> [f32; 3] {
    let x0 = x.floor().max(0.0) as u32;
    let y0 = y.floor().max(0.0) as u32;
    let x1 = (x0 + 1).min(frame.width.saturating_sub(1));
    let y1 = (y0 + 1).min(frame.height.saturating_sub(1));
    let fx = (x - x0 as f32).clamp(0.0, 1.0);
    let fy = (y - y0 as f32).clamp(0.0, 1.0);
    let pixel = |px: u32, py: u32| {
        let at = ((py as usize) * (frame.width as usize) + px as usize) * 4;
        [
            frame.rgba[at] as f32 / 255.0,
            frame.rgba[at + 1] as f32 / 255.0,
            frame.rgba[at + 2] as f32 / 255.0,
        ]
    };
    let p00 = pixel(x0.min(frame.width - 1), y0.min(frame.height - 1));
    let p10 = pixel(x1, y0.min(frame.height - 1));
    let p01 = pixel(x0.min(frame.width - 1), y1);
    let p11 = pixel(x1, y1);
    let mut out = [0.0f32; 3];
    for channel in 0..3 {
        let top = p00[channel] * (1.0 - fx) + p10[channel] * fx;
        let bottom = p01[channel] * (1.0 - fx) + p11[channel] * fx;
        out[channel] = top * (1.0 - fy) + bottom * fy;
    }
    out
}

/// 检测预处理：整幅缩放到 det_w×det_h，ImageNet 归一化，CHW。
pub fn det_preprocess(frame: &DecodedBmp, det_w: u32, det_h: u32) -> Vec<f32> {
    let mean = [0.485f32, 0.456, 0.406];
    let std = [0.229f32, 0.224, 0.225];
    let mut out = vec![0.0f32; (3 * det_w * det_h) as usize];
    for ty in 0..det_h {
        let sy = (ty as f32 + 0.5) * frame.height as f32 / det_h as f32 - 0.5;
        for tx in 0..det_w {
            let sx = (tx as f32 + 0.5) * frame.width as f32 / det_w as f32 - 0.5;
            let rgb = sample_rgb(frame, sx.max(0.0), sy.max(0.0));
            for channel in 0..3 {
                let value = (rgb[channel] - mean[channel]) / std[channel];
                out[channel * (det_w * det_h) as usize + (ty * det_w + tx) as usize] = value;
            }
        }
    }
    out
}

/// 识别预处理：裁剪框缩放到 48×rec_w，(x/255-0.5)/0.5，CHW。
pub fn rec_preprocess(
    frame: &DecodedBmp,
    x0: u32,
    y0: u32,
    width: u32,
    height: u32,
    rec_w: u32,
) -> Vec<f32> {
    let mut out = vec![0.0f32; (3 * REC_HEIGHT * rec_w) as usize];
    for ty in 0..REC_HEIGHT {
        let sy = y0 as f32 + (ty as f32 + 0.5) * height as f32 / REC_HEIGHT as f32 - 0.5;
        for tx in 0..rec_w {
            let sx = x0 as f32 + (tx as f32 + 0.5) * width as f32 / rec_w as f32 - 0.5;
            let rgb = sample_rgb(frame, sx.max(0.0), sy.max(0.0));
            for channel in 0..3 {
                let value = (rgb[channel] - 0.5) / 0.5;
                out[channel * (REC_HEIGHT * rec_w) as usize + (ty * rec_w + tx) as usize] = value;
            }
        }
    }
    out
}

/// 一个文本框。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetBox {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub score: f32,
}

/// 概率图 → 连通域文本框（8 邻域），按从上到下、从左到右排序。
pub fn boxes_from_mask(probs: &[f32], width: usize, height: usize, threshold: f32) -> Vec<DetBox> {
    let mut visited = vec![false; width * height];
    let mut boxes = Vec::new();
    for start in 0..width * height {
        if visited[start] || probs[start] < threshold {
            continue;
        }
        let mut stack = vec![start];
        visited[start] = true;
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (usize::MAX, usize::MAX, 0usize, 0usize);
        let mut score_sum = 0.0f32;
        let mut count = 0usize;
        while let Some(index) = stack.pop() {
            let x = index % width;
            let y = index / width;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
            score_sum += probs[index];
            count += 1;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 {
                        continue;
                    }
                    let next = ny as usize * width + nx as usize;
                    if !visited[next] && probs[next] >= threshold {
                        visited[next] = true;
                        stack.push(next);
                    }
                }
            }
        }
        let box_w = (max_x - min_x + 1) as f32;
        let box_h = (max_y - min_y + 1) as f32;
        if box_w < 3.0 || box_h < 3.0 || count < 8 {
            continue;
        }
        let expand = 0.35 * box_w.min(box_h);
        boxes.push(DetBox {
            x: (min_x as f32 - expand).max(0.0),
            y: (min_y as f32 - expand).max(0.0),
            width: box_w + expand * 2.0,
            height: box_h + expand * 2.0,
            score: score_sum / count as f32,
        });
    }
    boxes.sort_by(|a, b| {
        (a.y as i32)
            .cmp(&(b.y as i32))
            .then((a.x as i32).cmp(&(b.x as i32)))
    });
    boxes
}

/// CTC 贪心解码：blank=0，1..=dict.len() 对应字典，最后一类为空格。
pub fn ctc_decode(output: &[f32], time_steps: usize, classes: usize, dict: &[String]) -> (String, f32) {
    let mut text = String::new();
    let mut previous = usize::MAX;
    let mut confidence_sum = 0.0f32;
    let mut confidence_count = 0usize;
    for step in 0..time_steps {
        let base = step * classes;
        if base + classes > output.len() {
            break;
        }
        let mut best_index = 0usize;
        let mut best_value = f32::MIN;
        for class in 0..classes {
            let value = output[base + class];
            if value > best_value {
                best_value = value;
                best_index = class;
            }
        }
        if best_index != previous && best_index != 0 {
            if best_index <= dict.len() {
                text.push_str(&dict[best_index - 1]);
            } else {
                text.push(' ');
            }
            confidence_sum += best_value;
            confidence_count += 1;
        }
        previous = best_index;
    }
    let confidence = if confidence_count == 0 {
        0.0
    } else {
        confidence_sum / confidence_count as f32
    };
    (text, confidence)
}

#[cfg(test)]
mod tests {
    use super::{boxes_from_mask, ctc_decode, det_input_size, rec_input_width};
    use std::collections::HashMap;

    #[test]
    fn det_size_is_multiple_of_32_and_capped() {
        assert_eq!(det_input_size(640, 480), (640, 480));
        assert_eq!(det_input_size(2560, 1600), (960, 608));
        assert_eq!(det_input_size(10, 10), (32, 32));
    }

    #[test]
    fn rec_width_keeps_ratio_and_alignment() {
        assert_eq!(rec_input_width(320, 48), 320);
        assert_eq!(rec_input_width(4, 48), 16);
        assert_eq!(rec_input_width(4000, 48), 320);
        assert_eq!(rec_input_width(100, 50), 96);
    }

    #[test]
    fn mask_boxes_are_detected_and_sorted() {
        let width = 40usize;
        let height = 20usize;
        let mut probs = vec![0.0f32; width * height];
        for y in 2..8 {
            for x in 4..14 {
                probs[y * width + x] = 0.9;
            }
        }
        for y in 12..17 {
            for x in 20..30 {
                probs[y * width + x] = 0.8;
            }
        }
        let boxes = boxes_from_mask(&probs, width, height, 0.3);
        assert_eq!(boxes.len(), 2);
        assert!(boxes[0].y < boxes[1].y);
        assert!(boxes[0].score > 0.8);
    }

    #[test]
    fn ctc_decodes_repeats_blank_and_space() {
        let dict: Vec<String> = ["a", "b"].iter().map(|value| (*value).to_owned()).collect();
        let classes = dict.len() + 2;
        let time_steps = 8;
        let mut output = vec![0.0f32; time_steps * classes];
        let sequence = [1usize, 1, 0, 2, 3, 3, 2, 0];
        for (step, index) in sequence.iter().enumerate() {
            output[step * classes + index] = 1.0;
        }
        let (text, confidence) = ctc_decode(&output, time_steps, classes, &dict);
        assert_eq!(text, "ab b");
        assert!((confidence - 1.0).abs() < 1e-6);
        let _ = HashMap::<u8, u8>::new();
    }
}
