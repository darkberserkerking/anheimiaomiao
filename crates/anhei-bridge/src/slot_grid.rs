//! 槽位网格识别：把区域按行/列切分，用「主色占比」判断格子是否被物品占据。
//!
//! 空槽通常是均匀背景，物品图标会带来明显非主色像素；因此：
//! `非主色像素占比 >= occupied_ratio` → 视为有物品。纯函数便于单测。

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlotRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// 网格识别参数。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridConfig {
    pub rows: u32,
    pub cols: u32,
    /// 主色量化容差（按 16 级量化时的邻域，当前实现按 16 级分桶）。
    pub mode_tolerance: u8,
    /// 非主色像素占比达到多少视为有物品。
    pub occupied_ratio: f32,
    /// 单格最少像素数，低于则视为空。
    pub min_pixels: u32,
}

impl Default for GridConfig {
    fn default() -> Self {
        Self {
            rows: 4,
            cols: 6,
            mode_tolerance: 16,
            occupied_ratio: 0.18,
            min_pixels: 64,
        }
    }
}

/// 按区域与行列切分槽位；区域超出画面时裁剪。
pub fn divide_region(
    region: (u32, u32, u32, u32),
    rows: u32,
    cols: u32,
    frame_width: u32,
    frame_height: u32,
) -> Vec<SlotRect> {
    let rows = rows.max(1);
    let cols = cols.max(1);
    let x0 = region.0.min(frame_width);
    let y0 = region.1.min(frame_height);
    let width = region.2.min(frame_width.saturating_sub(x0));
    let height = region.3.min(frame_height.saturating_sub(y0));
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let mut slots = Vec::with_capacity((rows * cols) as usize);
    for row in 0..rows {
        for col in 0..cols {
            let cell_x = x0 + width * col / cols;
            let cell_y = y0 + height * row / rows;
            let cell_right = x0 + width * (col + 1) / cols;
            let cell_bottom = y0 + height * (row + 1) / rows;
            slots.push(SlotRect {
                x: cell_x,
                y: cell_y,
                width: cell_right.saturating_sub(cell_x),
                height: cell_bottom.saturating_sub(cell_y),
            });
        }
    }
    slots
}

/// 根据槽位数量与区域宽高比推断行列（尽量接近正方形格子）。
pub fn infer_layout(slots: usize, region: (u32, u32, u32, u32)) -> (u32, u32) {
    let slots = slots.max(1) as u32;
    let aspect = if region.3 == 0 {
        1.0
    } else {
        region.2 as f32 / region.3 as f32
    };
    let mut cols = ((slots as f32 * aspect).sqrt().round() as u32).clamp(1, slots);
    let mut rows = slots.div_ceil(cols);
    while rows * cols < slots {
        cols = (cols + 1).min(slots);
        rows = slots.div_ceil(cols);
    }
    (rows, cols)
}

fn quantize(pixel: &[u8]) -> u32 {
    let r = (pixel[0] >> 4) as u32;
    let g = (pixel[1] >> 4) as u32;
    let b = (pixel[2] >> 4) as u32;
    (r << 8) | (g << 4) | b
}

/// 判断单个格子是否被占据。
pub fn cell_occupied(
    frame: &crate::bmp::DecodedBmp,
    slot: SlotRect,
    config: &GridConfig,
) -> bool {
    let mut counts: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    let mut total = 0u32;
    for y in slot.y..slot.y.saturating_add(slot.height) {
        for x in slot.x..slot.x.saturating_add(slot.width) {
            if x >= frame.width || y >= frame.height {
                continue;
            }
            let index = ((y as usize) * (frame.width as usize) + (x as usize)) * 4;
            let Some(pixel) = frame.rgba.get(index..index + 4) else {
                continue;
            };
            *counts.entry(quantize(pixel)).or_insert(0) += 1;
            total += 1;
        }
    }
    if total < config.min_pixels {
        return false;
    }
    let mode_count = counts.values().copied().max().unwrap_or(0);
    let ratio = 1.0 - mode_count as f32 / total as f32;
    ratio >= config.occupied_ratio
}

/// 识别整个网格，返回每个槽位是否被占据（按行优先顺序）。
pub fn detect_grid(
    frame: &crate::bmp::DecodedBmp,
    region: (u32, u32, u32, u32),
    config: &GridConfig,
) -> Vec<(SlotRect, bool)> {
    divide_region(
        region,
        config.rows,
        config.cols,
        frame.width,
        frame.height,
    )
    .into_iter()
    .map(|slot| {
        let occupied = cell_occupied(frame, slot, config);
        (slot, occupied)
    })
    .collect()
}

/// `POST /api/vision/slots`
/// `{region?:{x,y,width,height}, slots?, rows?, cols?, modeTolerance?, occupiedRatio?}`
pub fn slots_handler(request: &crate::Request) -> serde_json::Value {
    use serde_json::json;
    let value = crate::payload(request).unwrap_or(serde_json::Value::Null);
    let frame = match crate::capture_frame() {
        Ok(frame) => frame,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let region = value
        .get("region")
        .map(|item| {
            (
                item.get("x").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
                item.get("y").and_then(|y| y.as_u64()).unwrap_or(0) as u32,
                item.get("width").and_then(|w| w.as_u64()).unwrap_or(frame.width as u64) as u32,
                item.get("height").and_then(|h| h.as_u64()).unwrap_or(frame.height as u64) as u32,
            )
        })
        .unwrap_or((0, 0, frame.width, frame.height));
    let slots = value
        .get("slots")
        .and_then(|item| item.as_u64())
        .unwrap_or(24)
        .clamp(1, 64) as usize;
    let (default_rows, default_cols) = infer_layout(slots, region);
    let rows = value
        .get("rows")
        .and_then(|item| item.as_u64())
        .map(|rows| rows.clamp(1, 16) as u32)
        .unwrap_or(default_rows);
    let cols = value
        .get("cols")
        .and_then(|item| item.as_u64())
        .map(|cols| cols.clamp(1, 16) as u32)
        .unwrap_or(default_cols);
    let config = GridConfig {
        rows,
        cols,
        mode_tolerance: 16,
        occupied_ratio: value
            .get("occupiedRatio")
            .and_then(|item| item.as_f64())
            .unwrap_or(0.18) as f32,
        ..GridConfig::default()
    };
    let detected = detect_grid(&frame, region, &config);
    let occupied: Vec<serde_json::Value> = detected
        .iter()
        .enumerate()
        .filter(|(_, (_, occupied))| *occupied)
        .map(|(index, (rect, _))| {
            json!({
                "index": index,
                "x": rect.x, "y": rect.y,
                "width": rect.width, "height": rect.height,
            })
        })
        .collect();
    json!({
        "ok": true,
        "rows": rows,
        "cols": cols,
        "slots": detected.len(),
        "occupiedCount": occupied.len(),
        "occupied": occupied,
        "image": { "width": frame.width, "height": frame.height },
    })
}

#[cfg(test)]
mod tests {
    use super::{cell_occupied, detect_grid, divide_region, infer_layout, GridConfig, SlotRect};
    use crate::bmp::DecodedBmp;

    fn frame(width: u32, height: u32) -> DecodedBmp {
        DecodedBmp {
            width,
            height,
            rgba: vec![0u8; (width * height * 4) as usize],
        }
    }

    fn fill(frame: &mut DecodedBmp, slot: SlotRect, color: [u8; 4]) {
        for y in slot.y..slot.y + slot.height {
            for x in slot.x..slot.x + slot.width {
                let index = ((y as usize) * (frame.width as usize) + (x as usize)) * 4;
                frame.rgba[index..index + 4].copy_from_slice(&color);
            }
        }
    }

    fn config(rows: u32, cols: u32) -> GridConfig {
        GridConfig {
            rows,
            cols,
            ..GridConfig::default()
        }
    }

    #[test]
    fn divides_region_into_cells() {
        let slots = divide_region((0, 0, 400, 200), 2, 4, 400, 200);
        assert_eq!(slots.len(), 8);
        assert_eq!(slots[0], SlotRect { x: 0, y: 0, width: 100, height: 100 });
        assert_eq!(slots[7], SlotRect { x: 300, y: 100, width: 100, height: 100 });
    }

    #[test]
    fn clamps_region_to_frame() {
        let slots = divide_region((380, 180, 100, 100), 1, 1, 400, 200);
        assert_eq!(slots.len(), 1);
        assert_eq!(slots[0].width, 20);
        assert_eq!(slots[0].height, 20);
        assert!(divide_region((500, 500, 100, 100), 1, 1, 400, 200).is_empty());
    }

    #[test]
    fn infers_near_square_layout() {
        assert_eq!(infer_layout(24, (0, 0, 600, 400)), (4, 6));
        assert_eq!(infer_layout(1, (0, 0, 100, 100)), (1, 1));
        let (rows, cols) = infer_layout(7, (0, 0, 400, 400));
        assert!(rows * cols >= 7);
    }

    #[test]
    fn uniform_cells_are_empty_and_icons_occupied() {
        let mut frame = frame(200, 100);
        let slots = divide_region((0, 0, 200, 100), 1, 2, 200, 100);
        fill(&mut frame, slots[0], [10, 10, 10, 255]);
        fill(&mut frame, slots[1], [10, 10, 10, 255]);
        // 第一格画一个 60% 面积的红块（图标）。
        fill(
            &mut frame,
            SlotRect {
                x: 20,
                y: 20,
                width: 60,
                height: 60,
            },
            [255, 0, 0, 255],
        );
        let grid = config(1, 2);
        assert!(cell_occupied(&frame, slots[0], &grid));
        assert!(!cell_occupied(&frame, slots[1], &grid));
    }

    #[test]
    fn detect_grid_reports_occupancy_in_order() {
        let mut frame = frame(200, 100);
        let slots = divide_region((0, 0, 200, 100), 1, 2, 200, 100);
        fill(&mut frame, slots[0], [30, 30, 30, 255]);
        fill(&mut frame, slots[1], [30, 30, 30, 255]);
        fill(
            &mut frame,
            SlotRect {
                x: 120,
                y: 20,
                width: 60,
                height: 60,
            },
            [0, 200, 0, 255],
        );
        let result = detect_grid(&frame, (0, 0, 200, 100), &config(1, 2));
        assert_eq!(result.len(), 2);
        assert!(!result[0].1);
        assert!(result[1].1);
    }

    #[test]
    fn tiny_cells_are_treated_as_empty() {
        let mut frame = frame(5, 5);
        fill(&mut frame, SlotRect { x: 0, y: 0, width: 1, height: 1 }, [255, 255, 255, 255]);
        let slot = SlotRect { x: 0, y: 0, width: 2, height: 2 };
        assert!(!cell_occupied(&frame, slot, &config(1, 1)));
    }
}

