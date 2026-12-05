//! OCR 编排：裁剪区域 → 转 BGRA → 调用 Windows 原生 OCR → 返回 JSON。
//!
//! 不随仓库分发模型权重：识别能力来自系统 OCR 语言包（`zh-Hans-CN` / `en-GB` 等）。
//! 真正的识别在 `ocr_win.rs`；本文件只管几何与数据形状。

use anhei_miaomiao_vision::Region;
use serde_json::{json, Value};

use crate::bmp::DecodedBmp;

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
pub fn recognize(frame: &DecodedBmp, region: Option<Region>, language: &str) -> Result<Value, String> {
    let cropped = match region {
        Some(region) => crop(frame, region)?,
        None => frame.clone(),
    };
    let bgra = to_bgra(&cropped);

    #[cfg(windows)]
    {
        let started = std::time::Instant::now();
        let result = crate::ocr_win::recognize(&bgra, cropped.width, cropped.height, language)?;
        Ok(json!({
            "ok": true,
            "text": result.text,
            "language": result.language,
            "lines": result.lines.iter().map(|line| json!({
                "text": line.text,
                "x": line.x,
                "y": line.y,
                "width": line.width,
                "height": line.height,
                "words": line.words.iter().map(|word| json!({
                    "text": word.text,
                    "x": word.x,
                    "y": word.y,
                    "width": word.width,
                    "height": word.height,
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "elapsedMs": started.elapsed().as_millis(),
            "region": region.map(|region| json!({
                "x": region.x, "y": region.y, "width": region.width, "height": region.height
            })),
            "image": { "width": cropped.width, "height": cropped.height },
        }))
    }
    #[cfg(not(windows))]
    {
        let _ = (bgra, language, region);
        Err("OCR 仅支持 Windows".to_owned())
    }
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
