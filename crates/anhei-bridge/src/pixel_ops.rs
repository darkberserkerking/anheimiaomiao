//! 像素级查询：取色与"区域内某颜色的质心"。
//!
//! 这两个操作是自动化里最常用的感知原语：颜色观察者判断血条/技能是否就绪，
//! 区域质心给出点击目标的位置。它们只读帧，不触发输入。

use anhei_miaomiao_vision::Region;

use crate::bmp::DecodedBmp;

/// 读取单个像素的 RGBA。越界返回 Err，便于调用方区分"黑"与"越界"。
pub fn color_at(frame: &DecodedBmp, x: u32, y: u32) -> Result<[u8; 4], String> {
    if x >= frame.width || y >= frame.height {
        return Err(format!(
            "坐标越界：({x}, {y}) 不在 {}×{} 画面内",
            frame.width, frame.height
        ));
    }
    let at = ((y as usize) * (frame.width as usize) + x as usize) * 4;
    if at + 4 > frame.rgba.len() {
        return Err("帧像素数据不完整".to_owned());
    }
    Ok([
        frame.rgba[at],
        frame.rgba[at + 1],
        frame.rgba[at + 2],
        frame.rgba[at + 3],
    ])
}

/// 区域内与目标颜色（按通道容差）相符的像素质心。返回 (x, y, 命中数)。
///
/// 命中数为 0 时返回 Ok(None)：这是正常结果，不是错误。
pub fn centroid(
    frame: &DecodedBmp,
    region: Region,
    target: [u8; 3],
    tolerance: u8,
) -> Result<Option<(f32, f32, u32)>, String> {
    if region.width == 0 || region.height == 0 {
        return Err("region 宽高必须大于 0".to_owned());
    }
    let x0 = region.x.min(frame.width);
    let y0 = region.y.min(frame.height);
    let x1 = (region.x.saturating_add(region.width)).min(frame.width);
    let y1 = (region.y.saturating_add(region.height)).min(frame.height);
    if x1 <= x0 || y1 <= y0 {
        return Ok(None);
    }
    let mut sum_x = 0f64;
    let mut sum_y = 0f64;
    let mut hits = 0u32;
    for y in y0..y1 {
        for x in x0..x1 {
            let at = ((y as usize) * (frame.width as usize) + x as usize) * 4;
            if at + 3 >= frame.rgba.len() {
                continue;
            }
            let matches = (0..3).all(|channel| {
                let value = frame.rgba[at + channel];
                let goal = target[channel];
                value.abs_diff(goal) <= tolerance
            });
            if matches {
                sum_x += f64::from(x);
                sum_y += f64::from(y);
                hits += 1;
            }
        }
    }
    if hits == 0 {
        return Ok(None);
    }
    Ok(Some((
        (sum_x / f64::from(hits)) as f32,
        (sum_y / f64::from(hits)) as f32,
        hits,
    )))
}

#[cfg(test)]
mod tests {
    use super::{centroid, color_at};
    use crate::bmp::DecodedBmp;
    use anhei_miaomiao_vision::Region;

    fn frame_with_red_square(width: u32, height: u32, square: (u32, u32, u32)) -> DecodedBmp {
        let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        let (sx, sy, size) = square;
        for y in sy..(sy + size).min(height) {
            for x in sx..(sx + size).min(width) {
                let at = ((y as usize) * (width as usize) + x as usize) * 4;
                rgba[at] = 255;
                rgba[at + 1] = 0;
                rgba[at + 2] = 0;
            }
        }
        DecodedBmp { width, height, rgba }
    }

    #[test]
    fn reads_pixel_and_rejects_out_of_bounds() {
        let frame = frame_with_red_square(8, 8, (2, 2, 2));
        assert_eq!(color_at(&frame, 2, 2).expect("hit"), [255, 0, 0, 255]);
        assert_eq!(color_at(&frame, 0, 0).expect("miss"), [0, 0, 0, 255]);
        assert!(color_at(&frame, 8, 0).is_err());
        assert!(color_at(&frame, 0, 8).is_err());
    }

    #[test]
    fn centroid_lands_on_painted_square() {
        let frame = frame_with_red_square(20, 20, (4, 6, 4));
        let (x, y, hits) = centroid(&frame, Region::full(20, 20), [255, 0, 0], 0)
            .expect("no error")
            .expect("hit");
        assert_eq!(hits, 16);
        assert!((x - 5.5).abs() < 1e-6);
        assert!((y - 7.5).abs() < 1e-6);
    }

    #[test]
    fn centroid_respects_region_and_tolerance() {
        let frame = frame_with_red_square(20, 20, (4, 6, 4));
        assert!(centroid(&frame, Region::new(0, 0, 4, 20), [255, 0, 0], 0)
            .expect("no error")
            .is_none());
        assert!(centroid(&frame, Region::full(20, 20), [0, 255, 0], 0)
            .expect("no error")
            .is_none());
        assert!(centroid(&frame, Region::full(20, 20), [255, 0, 0], 10)
            .expect("no error")
            .is_some());
        assert!(centroid(&frame, Region::new(0, 0, 0, 10), [255, 0, 0], 0).is_err());
    }
}
