//! OCR 编排：裁剪区域 → 选择引擎（Windows 系统 OCR / PP-OCRv6+MNN）→ 统一 JSON。
//!
//! 默认仍是 Windows 系统 OCR，行为与之前完全一致；`ocrEngine: "mnn"` 显式走 MNN，
//! `"auto"` 先试 MNN、失败自动回退 Windows 并在响应里带 `fallback` 原因。

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use anhei_miaomiao_vision::Region;
use serde_json::{json, Value};

use crate::bmp::DecodedBmp;

static WARMED: AtomicBool = AtomicBool::new(false);

/// OCR 是否已预热过（Windows 引擎初始化成功）。
pub fn is_warmed() -> bool {
    WARMED.load(Ordering::Relaxed)
}

/// 文本行中心点（复刻原版 1.7.0「OCR 输出文字位置」）。
pub fn line_center(x: f32, y: f32, width: f32, height: f32) -> (f32, f32) {
    (x + width / 2.0, y + height / 2.0)
}

/// 预热 OCR 引擎：Windows 引擎跑一次极小识别，MNN（若模型齐全）跑一次完整管线。
pub fn warmup(root: &Path) -> Value {
    let started = Instant::now();
    let mut windows_ok = cfg!(not(windows));
    let mut windows_error = None;
    #[cfg(windows)]
    {
        match crate::ocr_win::warmup("zh-Hans-CN") {
            Ok(()) => {
                windows_ok = true;
                WARMED.store(true, Ordering::Relaxed);
            }
            Err(error) => windows_error = Some(error),
        }
    }
    let mut mnn_ok = false;
    let mut mnn_error;
    #[cfg(windows)]
    {
        mnn_error = None;
        match crate::ocr_mnn::warmup(root) {
            Ok(()) => mnn_ok = true,
            Err(error) => mnn_error = Some(error),
        }
    }
    #[cfg(not(windows))]
    {
        mnn_error = Some("OCR 仅支持 Windows".to_owned());
    }
    json!({
        "ok": windows_ok || mnn_ok,
        "warmed": windows_ok,
        "windows": { "ok": windows_ok, "error": windows_error },
        "mnn": { "ok": mnn_ok, "error": mnn_error },
        "elapsedMs": started.elapsed().as_millis(),
    })
}

/// 在画面内裁剪区域；区域必须与画面有交集，否则报错。
pub fn crop(frame: &DecodedBmp, region: Region) -> Result<DecodedBmp, String> {
    let x0 = region.x.min(frame.width);
    let y0 = region.y.min(frame.height);
    let x1 = (region.x.saturating_add(region.width)).min(frame.width);
    let y1 = (region.y.saturating_add(region.height)).min(frame.height);
    if x1 <= x0 || y1 <= y0 {
        return Err("region 不在画面内".to_owned());
    }
    let width = x1 - x0;
    let height = y1 - y0;
    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    for row in 0..height as usize {
        let source = ((row + y0 as usize) * frame.width as usize + x0 as usize) * 4;
        let target = row * width as usize * 4;
        rgba[target..target + width as usize * 4]
            .copy_from_slice(&frame.rgba[source..source + width as usize * 4]);
    }
    Ok(DecodedBmp { width, height, rgba })
}

/// RGBA → BGRA（Windows 位图格式），alpha 统一置 255。
pub fn to_bgra(frame: &DecodedBmp) -> Vec<u8> {
    let mut bgra = vec![0u8; frame.rgba.len()];
    for index in 0..(frame.rgba.len() / 4) {
        let at = index * 4;
        bgra[at] = frame.rgba[at + 2];
        bgra[at + 1] = frame.rgba[at + 1];
        bgra[at + 2] = frame.rgba[at];
        bgra[at + 3] = 255;
    }
    bgra
}

/// 识别画面（或其中一块区域）里的文字。
///
/// `engine`：`windows`（默认）/ `mnn` / `auto`。
pub fn recognize(
    root: &Path,
    frame: &DecodedBmp,
    region: Option<Region>,
    language: &str,
    engine: &str,
) -> Result<Value, String> {
    let engine = engine.trim().to_ascii_lowercase();
    let engine = if engine.is_empty() { "windows".to_owned() } else { engine };
    if engine != "windows" && engine != "mnn" && engine != "auto" {
        return Err(format!("ocrEngine 只支持 windows/mnn/auto，收到 {engine}"));
    }
    let cropped = match region {
        Some(region) => crop(frame, region)?,
        None => frame.clone(),
    };
    let started = Instant::now();

    #[cfg(windows)]
    if engine == "mnn" || engine == "auto" {
        match crate::ocr_mnn::recognize_cached(root, &cropped) {
            Ok(lines) => {
                let mut value =
                    crate::ocr_mnn::to_json(&lines, started.elapsed().as_millis(), language);
                attach_geometry(&mut value, region, &cropped);
                return Ok(value);
            }
            Err(error) => {
                if engine == "mnn" {
                    return Err(format!("MNN OCR 失败：{error}"));
                }
                return windows_ocr(&cropped, language, started, Some(error));
            }
        }
    }

    windows_ocr(&cropped, language, started, None)
}

fn attach_geometry(value: &mut Value, region: Option<Region>, frame: &DecodedBmp) {
    value["region"] = region
        .map(|region| {
            json!({
                "x": region.x, "y": region.y, "width": region.width, "height": region.height
            })
        })
        .unwrap_or(Value::Null);
    value["image"] = json!({ "width": frame.width, "height": frame.height });
}

#[cfg(windows)]
fn windows_ocr(
    frame: &DecodedBmp,
    language: &str,
    started: Instant,
    fallback: Option<String>,
) -> Result<Value, String> {
    let bgra = to_bgra(frame);
    let result = crate::ocr_win::recognize(&bgra, frame.width, frame.height, language)?;
    let mut value = json!({
        "ok": true,
        "ocrEngine": "windows",
        "text": result.text,
        "language": result.language,
        "found": !result.lines.is_empty(),
        "lineCount": result.lines.len(),
        "lines": result.lines.iter().map(|line| json!({
            "text": line.text,
            "x": line.x,
            "y": line.y,
            "width": line.width,
            "height": line.height,
            "centerX": line_center(line.x, line.y, line.width, line.height).0,
            "centerY": line_center(line.x, line.y, line.width, line.height).1,
            "words": line.words.iter().map(|word| json!({
                "text": word.text,
                "x": word.x,
                "y": word.y,
                "width": word.width,
                "height": word.height,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "elapsedMs": started.elapsed().as_millis(),
        "image": { "width": frame.width, "height": frame.height },
    });
    if let Some(reason) = fallback {
        value["fallback"] = json!(reason);
    }
    Ok(value)
}

#[cfg(not(windows))]
fn windows_ocr(
    frame: &DecodedBmp,
    _language: &str,
    _started: Instant,
    _fallback: Option<String>,
) -> Result<Value, String> {
    let _ = frame;
    Err("OCR 仅支持 Windows".to_owned())
}

#[cfg(test)]
mod tests {
    use super::{crop, to_bgra};
    use crate::bmp::DecodedBmp;
    use anhei_miaomiao_vision::Region;

    fn frame() -> DecodedBmp {
        let mut rgba = vec![0u8; 8 * 8 * 4];
        for index in 0..8 * 8 {
            let at = index * 4;
            rgba[at] = (index % 256) as u8;
            rgba[at + 1] = 7;
            rgba[at + 2] = 9;
            rgba[at + 3] = 128;
        }
        DecodedBmp {
            width: 8,
            height: 8,
            rgba,
        }
    }

    #[test]
    fn crop_clips_and_rejects_outside_region() {
        let frame = frame();
        let cropped = crop(&frame, Region::new(2, 3, 4, 3)).expect("crop");
        assert_eq!(cropped.width, 4);
        assert_eq!(cropped.height, 3);
        assert_eq!(
            &cropped.rgba[0..4],
            &frame.rgba[(3 * 8 + 2) * 4..(3 * 8 + 2) * 4 + 4]
        );
        assert!(crop(&frame, Region::new(8, 8, 4, 4)).is_err());
        assert!(crop(&frame, Region::new(0, 0, 0, 4)).is_err());
    }

    #[test]
    fn line_center_is_box_middle() {
        assert_eq!(super::line_center(10.0, 20.0, 30.0, 10.0), (25.0, 25.0));
        assert_eq!(super::line_center(0.0, 0.0, 0.0, 0.0), (0.0, 0.0));
    }

    #[test]
    fn bgra_conversion_swaps_red_and_blue_and_forces_opaque() {
        let frame = frame();
        let bgra = to_bgra(&frame);
        assert_eq!(bgra.len(), frame.rgba.len());
        assert_eq!(bgra[0], frame.rgba[2]);
        assert_eq!(bgra[1], frame.rgba[1]);
        assert_eq!(bgra[2], frame.rgba[0]);
        assert_eq!(bgra[3], 255);
    }
}
