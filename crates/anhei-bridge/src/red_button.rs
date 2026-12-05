//! 检测红色按钮（复刻原版 1.5.0「检测红色按钮」/1.6.3 测试线框）：在区域里找红色连通块，
//! 返回每颗按钮的包围盒与中心点，供工作流点击或测试标注。
//!
//! 纯函数（输入 RGBA 缓冲），便于单测；HTTP 层只负责抓屏/裁剪。

/// 一颗红色按钮。
#[derive(Debug, Clone, PartialEq)]
pub struct RedButton {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub center_x: f32,
    pub center_y: f32,
    pub pixels: u32,
    pub fill_ratio: f32,
}

/// 检测参数。
#[derive(Debug, Clone, Copy)]
pub struct RedButtonOptions {
    /// 连通块最小像素数（过滤抗锯齿噪点）。
    pub min_area: u32,
    /// 单个按钮最大宽/高（过滤大片红色背景）。
    pub max_size: u32,
    /// 最多返回几颗（按像素数降序）。
    pub max_count: usize,
    /// 红色判定：R 至少多少。
    pub min_red: u8,
    /// 红色判定：R 比 G/B 至少高多少。
    pub red_dominance: i32,
}

impl Default for RedButtonOptions {
    fn default() -> Self {
        Self {
            min_area: 60,
            max_size: 600,
            max_count: 16,
            min_red: 120,
            red_dominance: 50,
        }
    }
}

#[inline]
fn is_red(r: u8, g: u8, b: u8, options: &RedButtonOptions) -> bool {
    i32::from(r) >= i32::from(options.min_red)
        && i32::from(r) - i32::from(g) >= options.red_dominance
        && i32::from(r) - i32::from(b) >= options.red_dominance
}

/// 在 RGBA 缓冲里检测红色按钮。
pub fn detect(
    rgba: &[u8],
    width: u32,
    height: u32,
    options: &RedButtonOptions,
) -> Vec<RedButton> {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return Vec::new();
    }
    let mut visited = vec![false; w * h];
    let mut buttons: Vec<RedButton> = Vec::new();
    for start in 0..w * h {
        if visited[start] {
            continue;
        }
        let at = start * 4;
        if !is_red(rgba[at], rgba[at + 1], rgba[at + 2], options) {
            continue;
        }
        visited[start] = true;
        let mut stack = vec![start];
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (usize::MAX, usize::MAX, 0usize, 0usize);
        let mut pixels = 0u32;
        while let Some(index) = stack.pop() {
            let x = index % w;
            let y = index / w;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
            pixels += 1;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    let next = ny as usize * w + nx as usize;
                    if visited[next] {
                        continue;
                    }
                    let offset = next * 4;
                    if is_red(rgba[offset], rgba[offset + 1], rgba[offset + 2], options) {
                        visited[next] = true;
                        stack.push(next);
                    }
                }
            }
        }
        if pixels < options.min_area {
            continue;
        }
        let box_w = (max_x - min_x + 1) as f32;
        let box_h = (max_y - min_y + 1) as f32;
        if box_w > options.max_size as f32 || box_h > options.max_size as f32 {
            continue;
        }
        let fill_ratio = pixels as f32 / (box_w * box_h).max(1.0);
        buttons.push(RedButton {
            x: min_x as f32,
            y: min_y as f32,
            width: box_w,
            height: box_h,
            center_x: min_x as f32 + box_w / 2.0,
            center_y: min_y as f32 + box_h / 2.0,
            pixels,
            fill_ratio,
        });
    }
    buttons.sort_by_key(|button| std::cmp::Reverse(button.pixels));
    buttons.truncate(options.max_count);
    buttons
}

#[cfg(test)]
mod tests {
    use super::{detect, RedButtonOptions};

    const W: u32 = 320;
    const H: u32 = 120;

    fn canvas() -> Vec<u8> {
        vec![30u8; (W * H * 4) as usize]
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
    fn finds_two_buttons_and_centers() {
        let mut rgba = canvas();
        fill_rect(&mut rgba, 40, 30, 60, 20, [220, 40, 40]);
        fill_rect(&mut rgba, 200, 60, 40, 16, [200, 30, 30]);
        let buttons = detect(&rgba, W, H, &RedButtonOptions::default());
        assert_eq!(buttons.len(), 2);
        // 按像素数降序：60×20 在前。
        assert_eq!((buttons[0].center_x, buttons[0].center_y), (70.0, 40.0));
        assert_eq!((buttons[1].center_x, buttons[1].center_y), (220.0, 68.0));
        assert!(buttons[0].fill_ratio > 0.95);
    }

    #[test]
    fn ignores_small_noise_and_oversized_red() {
        let mut rgba = canvas();
        fill_rect(&mut rgba, 10, 10, 3, 3, [250, 0, 0]); // 噪点
        fill_rect(&mut rgba, 120, 10, 100, 100, [230, 20, 20]); // 超大片
        let options = RedButtonOptions {
            max_size: 50,
            ..RedButtonOptions::default()
        };
        let buttons = detect(&rgba, W, H, &options);
        assert!(buttons.is_empty(), "buttons={buttons:?}");
    }

    #[test]
    fn no_red_returns_empty() {
        let rgba = canvas();
        assert!(detect(&rgba, W, H, &RedButtonOptions::default()).is_empty());
    }

    #[test]
    fn respects_max_count() {
        let mut rgba = canvas();
        for index in 0..5u32 {
            fill_rect(&mut rgba, 10 + index * 50, 20, 30, 20, [230, 10, 10]);
        }
        let options = RedButtonOptions {
            max_count: 2,
            ..RedButtonOptions::default()
        };
        assert_eq!(detect(&rgba, W, H, &options).len(), 2);
    }

    #[test]
    fn invalid_buffer_returns_empty() {
        assert!(detect(&[], W, H, &RedButtonOptions::default()).is_empty());
    }
}
