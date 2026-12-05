//! 截屏模板匹配：把 `data/templates/*.bmp` 与当前屏幕做 ZNCC 匹配。
//!
//! 这是"视觉识别"域在真实桌面上的最小闭环：抓屏（win.rs）→ 解码（bmp.rs）→
//! 匹配（anhei-miaomiao-vision 的 CpuNaiveMatcher）。只读、无副作用。

use std::path::{Path, PathBuf};
use std::time::Duration;

use anhei_miaomiao_vision::{
    CapturedFrame, CpuNaiveMatcher, Found, GrayTemplate, Region, TemplateMatcher,
};

use crate::bmp::DecodedBmp;

/// 模板目录，相对仓库根。
pub const TEMPLATE_DIR: &str = "data/templates";
/// 模板名长度上限，挡住异常输入。
const MAX_NAME_LEN: usize = 64;
/// 匹配计算量上限（候选窗口数 × 模板像素），防止误传全屏 + 大模板把进程卡死。
const MAX_WORK: u64 = 200_000_000;

/// 校验模板名并返回实际路径。只允许 `data/templates/<name>.bmp`，拒绝任何路径成分。
pub fn template_path(root: &Path, name: &str) -> Result<PathBuf, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("缺少 template 名称".to_owned());
    }
    if name.len() > MAX_NAME_LEN {
        return Err(format!("模板名过长（上限 {MAX_NAME_LEN} 字节）"));
    }
    if !name.to_ascii_lowercase().ends_with(".bmp") {
        return Err("模板必须是 .bmp 文件".to_owned());
    }
    if name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err("模板名不能包含路径成分".to_owned());
    }
    if !name
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
    {
        return Err("模板名只允许字母、数字、点、下划线与连字符".to_owned());
    }
    let path = root.join(TEMPLATE_DIR).join(name);
    if !path.is_file() {
        return Err(format!("模板不存在：{}", path.display()));
    }
    Ok(path)
}

/// 在帧内匹配模板。尺寸不合法或计算量超限时返回 Err，而不是静默返回 None。
pub fn find(
    frame: &DecodedBmp,
    template: &DecodedBmp,
    region: Option<Region>,
    threshold: f32,
) -> Result<Option<Found>, String> {
    if template.width == 0 || template.height == 0 {
        return Err("模板尺寸无效".to_owned());
    }
    if template.width > frame.width || template.height > frame.height {
        return Err("模板比画面还大".to_owned());
    }
    if template.rgba.len() != (template.width as usize) * (template.height as usize) * 4 {
        return Err("模板像素数据长度与尺寸不符".to_owned());
    }
    let region = region.unwrap_or_else(|| Region::full(frame.width, frame.height));
    let candidates = (region.width as u64) * (region.height as u64);
    let pixels = (template.width as u64) * (template.height as u64);
    if candidates.saturating_mul(pixels) > MAX_WORK {
        return Err("搜索区域与模板组合过大，请缩小 region 或换更小的模板".to_owned());
    }
    let frame = CapturedFrame::new(frame.width, frame.height, frame.rgba.clone());
    let template = GrayTemplate::from_rgba(&template.rgba, template.width, template.height);
    let matcher = CpuNaiveMatcher::new(threshold.clamp(0.0, 1.0));
    Ok(matcher.match_template(&frame, &template, region, Duration::ZERO))
}

#[cfg(test)]
mod tests {
    use super::{find, template_path, MAX_NAME_LEN};
    use crate::bmp::DecodedBmp;
    use anhei_miaomiao_vision::Region;
    use std::fs;
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("anhei-tpl-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("data/templates")).expect("mkdir");
        dir
    }

    #[test]
    fn accepts_only_plain_bmp_names_inside_template_dir() {
        let root = temp_root("names");
        fs::write(root.join("data/templates/logo.bmp"), b"BM").expect("write");
        assert!(template_path(&root, "logo.bmp").is_ok());
        assert!(template_path(&root, "  logo.bmp  ").is_ok());
        assert!(template_path(&root, "../logo.bmp").is_err());
        assert!(template_path(&root, "sub/logo.bmp").is_err());
        assert!(template_path(&root, "logo.png").is_err());
        assert!(template_path(&root, "").is_err());
        assert!(template_path(&root, &format!("{}.bmp", "a".repeat(MAX_NAME_LEN))).is_err());
        assert!(template_path(&root, "missing.bmp").is_err());
        let _ = fs::remove_dir_all(&root);
    }

    /// 构造一张唯一纹理的帧（LCG 伪随机，避免周期性重复导致多解）。
    fn noise_frame(width: u32, height: u32) -> DecodedBmp {
        let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
        let mut state: u32 = 0x1234_5678;
        for index in 0..(width as usize) * (height as usize) {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let value = (state >> 16) as u8;
            let at = index * 4;
            rgba[at] = value;
            rgba[at + 1] = value.wrapping_add(37);
            rgba[at + 2] = value.wrapping_mul(3);
            rgba[at + 3] = 255;
        }
        DecodedBmp { width, height, rgba }
    }

    /// 从帧的 (x, y) 处裁出 size×size 的模板。
    fn crop_template(frame: &DecodedBmp, x: u32, y: u32, size: u32) -> DecodedBmp {
        let mut rgba = Vec::with_capacity((size as usize) * (size as usize) * 4);
        for row in 0..size {
            for column in 0..size {
                let at = (((row + y) as usize) * frame.width as usize + (column + x) as usize) * 4;
                rgba.extend_from_slice(&frame.rgba[at..at + 4]);
            }
        }
        DecodedBmp { width: size, height: size, rgba }
    }

    #[test]
    fn locates_offset_template_and_reports_center() {
        let frame = noise_frame(48, 48);
        let template = crop_template(&frame, 9, 12, 6);
        let found = find(&frame, &template, None, 0.9).expect("no error").expect("hit");
        assert_eq!((found.x as i32, found.y as i32), (12, 15));
        assert!(found.confidence > 0.99);
    }

    #[test]
    fn respects_region_and_misses_cleanly() {
        let frame = noise_frame(48, 48);
        let template = crop_template(&frame, 9, 12, 6);
        assert!(find(&frame, &template, Some(Region::new(0, 0, 8, 8)), 0.9)
            .expect("no error")
            .is_none());
        let flat = DecodedBmp {
            width: 6,
            height: 6,
            rgba: vec![128; 6 * 6 * 4],
        };
        assert!(find(&frame, &flat, None, 0.95).expect("no error").is_none());
    }

    #[test]
    fn rejects_invalid_geometry() {
        let frame = noise_frame(16, 16);
        let oversized = DecodedBmp {
            width: 32,
            height: 32,
            rgba: vec![0; 32 * 32 * 4],
        };
        assert!(find(&frame, &oversized, None, 0.8).is_err());
        let broken = DecodedBmp {
            width: 4,
            height: 4,
            rgba: vec![0; 10],
        };
        assert!(find(&frame, &broken, None, 0.8).is_err());
    }
}
