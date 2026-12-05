//! 血条识别：复刻原版 1.9.1「半血怪物也能识别攻击」——按**整条血条**（含空槽）识别，
//! 而不是只找红色填充；残血时填充变短也能给出真实比例。
//!
//! 纯函数实现（输入 RGBA 缓冲），便于单元测试；HTTP 层只负责抓屏/裁剪。

/// 识别到的一条血条（坐标相对传入画面）。
#[derive(Debug, Clone, PartialEq)]
pub struct HealthBar {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// 填充比例 = 红色像素 / 整条血条面积（含空槽）。
    pub fill_ratio: f32,
    /// 是否低于 `low_ratio`（默认 0.5，即残血/半血）。
    pub low: bool,
    pub red_pixels: u32,
    pub track_pixels: u32,
}

/// 识别参数。
#[derive(Debug, Clone, Copy)]
pub struct HealthBarOptions {
    /// 血条整条最小宽度（像素）。
    pub min_width: u32,
    /// 血条最小高度（行数）。
    pub min_height: u32,
    /// 填充比例低于该值视为残血。
    pub low_ratio: f32,
    /// 单条血条最大高度，防止把大片红色背景当成血条。
    pub max_height: u32,
}

impl Default for HealthBarOptions {
    fn default() -> Self {
        Self {
            min_width: 24,
            min_height: 3,
            low_ratio: 0.5,
            max_height: 80,
        }
    }
}

#[inline]
fn is_red(r: u8, g: u8, b: u8) -> bool {
    let r = i32::from(r);
    let g = i32::from(g);
    let b = i32::from(b);
    r >= 110 && r >= g + 40 && r >= b + 40
}

/// 空槽/血条底：暗红或暗灰红（不能把纯黑背景当成空槽，否则会一路扩到画面边缘）。
#[inline]
fn is_track(r: u8, g: u8, b: u8) -> bool {
    if is_red(r, g, b) {
        return false;
    }
    let (r, g, b) = (i32::from(r), i32::from(g), i32::from(b));
    let sum = r + g + b;
    sum < 480 && r >= 20 && r > g && r > b
}

/// 在 RGBA 缓冲里识别血条。`rgba` 长度需为 width*height*4。
pub fn detect(rgba: &[u8], width: u32, height: u32, options: &HealthBarOptions) -> Vec<HealthBar> {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return Vec::new();
    }
    // 每行先找红色连续段，再向左右扩到整条血条（红色或暗色空槽）。
    // 段结构：(x0, x1, y, red_count, track_count)
    let mut runs: Vec<(usize, usize, usize, u32, u32)> = Vec::new();
    for y in 0..h {
        let mut x = 0usize;
        while x < w {
            let at = (y * w + x) * 4;
            let (r, g, b) = (rgba[at], rgba[at + 1], rgba[at + 2]);
            if !is_red(r, g, b) {
                x += 1;
                continue;
            }
            let start = x;
            let mut end = x;
            let mut last_red = x;
            while end + 1 < w {
                let next = (y * w + end + 1) * 4;
                let (nr, ng, nb) = (rgba[next], rgba[next + 1], rgba[next + 2]);
                if is_red(nr, ng, nb) {
                    end += 1;
                    last_red = end;
                } else if end < last_red + 2 {
                    // 允许 2px 以内的小间隙（描边/抗锯齿）
                    end += 1;
                } else {
                    break;
                }
            }
            if last_red - start + 1 < 6 {
                x = end + 1;
                continue;
            }
            // 向左/右扩到空槽边界。
            let mut left = start;
            while left > 0 {
                let at = (y * w + left - 1) * 4;
                if is_track(rgba[at], rgba[at + 1], rgba[at + 2]) {
                    left -= 1;
                } else {
                    break;
                }
            }
            let mut right = last_red;
            while right + 1 < w {
                let at = (y * w + right + 1) * 4;
                if is_track(rgba[at], rgba[at + 1], rgba[at + 2]) {
                    right += 1;
                } else {
                    break;
                }
            }
            if right - left + 1 >= options.min_width as usize {
                let mut red = 0u32;
                let mut track = 0u32;
                for px in left..=right {
                    let at = (y * w + px) * 4;
                    if is_red(rgba[at], rgba[at + 1], rgba[at + 2]) {
                        red += 1;
                    } else {
                        track += 1;
                    }
                }
                runs.push((left, right, y, red, track));
            }
            x = end + 1;
        }
    }
    // 按行合并：x 区间有重叠且 y 相邻的段归为同一条血条。
    runs.sort_by_key(|run| (run.2, run.0));
    let mut bars: Vec<HealthBar> = Vec::new();
    let mut active: Vec<(usize, HealthBar, u32)> = Vec::new();
    for (left, right, y, red, track) in runs {
        let mut matched = None;
        for (index, (last_y, bar, _)) in active.iter().enumerate() {
            if *last_y >= y.saturating_sub(1)
                && (left as f32) < bar.x + bar.width
                && (right as f32) > bar.x
            {
                matched = Some(index);
                break;
            }
        }
        match matched {
            Some(index) => {
                let (last_y, bar, rows) = &mut active[index];
                let new_left = bar.x.min(left as f32);
                let new_right = (bar.x + bar.width).max((right + 1) as f32);
                let red_sum = bar.red_pixels + red;
                let track_sum = bar.track_pixels + track;
                *bar = HealthBar {
                    x: new_left,
                    y: bar.y,
                    width: new_right - new_left,
                    height: (y - bar.y as usize + 1) as f32,
                    fill_ratio: 0.0,
                    low: false,
                    red_pixels: red_sum,
                    track_pixels: track_sum,
                };
                *last_y = y;
                *rows += 1;
            }
            None => {
                active.push((
                    y,
                    HealthBar {
                        x: left as f32,
                        y: y as f32,
                        width: (right - left + 1) as f32,
                        height: 1.0,
                        fill_ratio: 0.0,
                        low: false,
                        red_pixels: red,
                        track_pixels: track,
                    },
                    1,
                ));
            }
        }
        // 回收已结束的血条（y 断开超过 2 行）。
        let mut index = 0;
        while index < active.len() {
            if active[index].0 + 2 < y {
                let (_, mut bar, rows) = active.remove(index);
                if rows >= options.min_height && bar.height <= options.max_height as f32 {
                    let total = bar.red_pixels + bar.track_pixels;
                    bar.fill_ratio = if total == 0 {
                        0.0
                    } else {
                        bar.red_pixels as f32 / total as f32
                    };
                    bar.low = bar.fill_ratio <= options.low_ratio;
                    bars.push(bar);
                }
            } else {
                index += 1;
            }
        }
    }
    for (_, mut bar, rows) in active {
        if rows >= options.min_height && bar.height <= options.max_height as f32 {
            let total = bar.red_pixels + bar.track_pixels;
            bar.fill_ratio = if total == 0 {
                0.0
            } else {
                bar.red_pixels as f32 / total as f32
            };
            bar.low = bar.fill_ratio <= options.low_ratio;
            bars.push(bar);
        }
    }
    bars.sort_by(|a, b| {
        (a.y as i32)
            .cmp(&(b.y as i32))
            .then((a.x as i32).cmp(&(b.x as i32)))
    });
    bars
}

#[cfg(test)]
mod tests {
    use super::{detect, HealthBarOptions};

    const W: u32 = 320;
    const H: u32 = 60;

    fn canvas() -> Vec<u8> {
        vec![0u8; (W * H * 4) as usize]
    }

    fn fill_rect(rgba: &mut [u8], x: u32, y: u32, w: u32, h: u32, color: [u8; 3]) {
        for py in y..y + h {
            for px in x..x + w {
                let at = ((py * W + px) * 4) as usize;
                rgba[at] = color[0];
                rgba[at + 1] = color[1];
                rgba[at + 2] = color[2];
                rgba[at + 3] = 255;
            }
        }
    }

    #[test]
    fn full_bar_has_ratio_one() {
        let mut rgba = canvas();
        // 暗色空槽铺满整条，红色填满。
        fill_rect(&mut rgba, 20, 10, 200, 8, [40, 10, 10]);
        fill_rect(&mut rgba, 20, 10, 200, 8, [220, 40, 40]);
        let bars = detect(&rgba, W, H, &HealthBarOptions::default());
        assert_eq!(bars.len(), 1);
        assert!((bars[0].fill_ratio - 1.0).abs() < 0.05, "ratio={}", bars[0].fill_ratio);
        assert!(!bars[0].low);
    }

    #[test]
    fn half_bar_is_low_health() {
        let mut rgba = canvas();
        fill_rect(&mut rgba, 20, 10, 200, 8, [40, 10, 10]); // 空槽
        fill_rect(&mut rgba, 20, 10, 100, 8, [220, 40, 40]); // 只填左半
        let bars = detect(&rgba, W, H, &HealthBarOptions::default());
        assert_eq!(bars.len(), 1);
        assert!((bars[0].fill_ratio - 0.5).abs() < 0.08, "ratio={} bars={:?}", bars[0].fill_ratio, bars);
        assert!(bars[0].low, "bars={:?}", bars);
        assert!((bars[0].width - 200.0).abs() < 2.0, "width={}", bars[0].width);
    }

    #[test]
    fn two_bars_are_split() {
        let mut rgba = canvas();
        fill_rect(&mut rgba, 10, 8, 120, 6, [40, 10, 10]);
        fill_rect(&mut rgba, 10, 8, 90, 6, [220, 40, 40]);
        fill_rect(&mut rgba, 10, 30, 120, 6, [40, 10, 10]);
        fill_rect(&mut rgba, 10, 30, 30, 6, [220, 40, 40]);
        let bars = detect(&rgba, W, H, &HealthBarOptions::default());
        assert_eq!(bars.len(), 2);
        assert!((bars[0].fill_ratio - 0.75).abs() < 0.08);
        assert!(bars[1].low);
    }

    #[test]
    fn no_red_no_bars() {
        let mut rgba = canvas();
        fill_rect(&mut rgba, 20, 10, 200, 8, [40, 10, 10]);
        assert!(detect(&rgba, W, H, &HealthBarOptions::default()).is_empty());
    }

    #[test]
    fn tiny_red_dot_is_ignored() {
        let mut rgba = canvas();
        fill_rect(&mut rgba, 300, 50, 4, 2, [220, 40, 40]);
        assert!(detect(&rgba, W, H, &HealthBarOptions::default()).is_empty());
    }
}
