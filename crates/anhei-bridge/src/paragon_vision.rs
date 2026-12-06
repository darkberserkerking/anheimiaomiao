//! 自动巅峰盘：盘面校准位置持久化 + 节点点亮识别（亮度/饱和度阈值）。
//!
//! 校准把离线盘面的节点坐标映射到屏幕：`screen = anchor + node * scale`。
//! 识别在节点期望位置取窗口统计亮度/饱和度，判断是否已点亮；真实点盘使用保存的校准。

use crate::paragon_api::{load_boards, ParagonBoard, ParagonNode, ScreenAnchor};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// 校准条目。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalibrationEntry {
    pub board_id: String,
    pub screen: ScreenAnchor,
    pub at_ms: u64,
    #[serde(default)]
    pub note: String,
}

/// 校准文件：`<root>/data/paragon/calibration.json`。
pub fn calibration_path(root: &Path) -> PathBuf {
    root.join("data").join("paragon").join("calibration.json")
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_millis() as u64)
        .unwrap_or(0)
}

/// 读取全部校准。
pub fn load_calibrations(root: &Path) -> Vec<CalibrationEntry> {
    std::fs::read_to_string(calibration_path(root))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// 保存校准（按 boardId 覆盖，原子写）。
pub fn save_calibration(root: &Path, entry: CalibrationEntry) -> Result<PathBuf, String> {
    let path = calibration_path(root);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("创建校准目录失败：{error}"))?;
    }
    let mut items = load_calibrations(root);
    items.retain(|item| item.board_id != entry.board_id);
    items.push(entry);
    let text = serde_json::to_string_pretty(&items)
        .map_err(|error| format!("序列化校准失败：{error}"))?;
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, text).map_err(|error| format!("写校准失败：{error}"))?;
    std::fs::rename(&temp, &path).map_err(|error| {
        let _ = std::fs::remove_file(&temp);
        format!("替换校准失败：{error}")
    })?;
    Ok(path)
}

/// 读取单盘校准。
pub fn get_calibration(root: &Path, board_id: &str) -> Option<CalibrationEntry> {
    load_calibrations(root)
        .into_iter()
        .find(|item| item.board_id == board_id)
}

/// 识别参数。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetectConfig {
    /// 采样窗口半边长（像素）。
    pub half_window: u32,
    /// 点亮判定：平均亮度下限。
    pub brightness_threshold: f32,
    /// 点亮判定：平均饱和度下限（0–1）。
    pub min_saturation: f32,
}

impl Default for DetectConfig {
    fn default() -> Self {
        Self {
            half_window: 9,
            brightness_threshold: 130.0,
            min_saturation: 0.18,
        }
    }
}

/// 在区域内检测亮内容的外接矩形（用于盘框自动定位）。
pub fn detect_content_bbox(
    frame: &crate::bmp::DecodedBmp,
    region: (u32, u32, u32, u32),
    brightness_threshold: u8,
) -> Option<(u32, u32, u32, u32)> {
    let (rx, ry, rw, rh) = region;
    let x0 = rx.min(frame.width);
    let y0 = ry.min(frame.height);
    let x1 = (rx.saturating_add(rw)).min(frame.width);
    let y1 = (ry.saturating_add(rh)).min(frame.height);
    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;
    for y in y0..y1 {
        for x in x0..x1 {
            let index = ((y as usize) * (frame.width as usize) + (x as usize)) * 4;
            let Some(pixel) = frame.rgba.get(index..index + 3) else {
                continue;
            };
            let brightness = (0.2126 * pixel[0] as f32 + 0.7152 * pixel[1] as f32 + 0.0722 * pixel[2] as f32) as u8;
            if brightness >= brightness_threshold {
                found = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if !found || max_x <= min_x || max_y <= min_y {
        return None;
    }
    let width = max_x - min_x + 1;
    let height = max_y - min_y + 1;
    if width < 20 || height < 20 {
        return None;
    }
    Some((min_x, min_y, width, height))
}

/// 根据亮内容外接矩形与盘面节点范围推算校准（盘面节点等比例映射到屏幕框）。
pub fn calibrate_from_frame(
    board: &ParagonBoard,
    frame: &crate::bmp::DecodedBmp,
    region: (u32, u32, u32, u32),
    brightness_threshold: u8,
) -> Option<ScreenAnchor> {
    let bbox = detect_content_bbox(frame, region, brightness_threshold)?;
    let min_x = board.nodes.iter().map(|node| node.x).fold(f32::MAX, f32::min);
    let max_x = board.nodes.iter().map(|node| node.x).fold(f32::MIN, f32::max);
    let min_y = board.nodes.iter().map(|node| node.y).fold(f32::MAX, f32::min);
    let max_y = board.nodes.iter().map(|node| node.y).fold(f32::MIN, f32::max);
    if !min_x.is_finite() || !min_y.is_finite() {
        return None;
    }
    let board_width = (max_x - min_x).max(1.0);
    let board_height = (max_y - min_y).max(1.0);
    let scale_x = bbox.2 as f32 / board_width;
    let scale_y = bbox.3 as f32 / board_height;
    let scale = (scale_x + scale_y) / 2.0;
    if !scale.is_finite() || scale <= 0.01 {
        return None;
    }
    Some(ScreenAnchor {
        x: bbox.0 as f32 - min_x * scale,
        y: bbox.1 as f32 - min_y * scale,
        scale,
    })
}

/// `POST /api/paragon/auto-calibrate` `{boardId, region?, brightnessThreshold?}`
pub fn auto_calibrate_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let root = crate::state::root_dir();
    let board_id = value
        .get("boardId")
        .and_then(|item| item.as_str())
        .unwrap_or("");
    let board = match load_board_by_id(&root, board_id) {
        Ok(board) => board,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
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
                item.get("width")
                    .and_then(|w| w.as_u64())
                    .unwrap_or(frame.width as u64) as u32,
                item.get("height")
                    .and_then(|h| h.as_u64())
                    .unwrap_or(frame.height as u64) as u32,
            )
        })
        .unwrap_or((0, 0, frame.width, frame.height));
    let threshold = value
        .get("brightnessThreshold")
        .and_then(|item| item.as_u64())
        .unwrap_or(100)
        .min(255) as u8;
    let Some(screen) = calibrate_from_frame(&board, &frame, region, threshold) else {
        return json!({ "ok": false, "error": "未检测到盘面内容（可调整区域/亮度阈值）" });
    };
    let entry = CalibrationEntry {
        board_id: board.id.clone(),
        screen: screen.clone(),
        at_ms: now_ms(),
        note: "自动校准".to_owned(),
    };
    match save_calibration(&root, entry.clone()) {
        Ok(_) => json!({ "ok": true, "calibration": entry, "screen": screen }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

/// 盘面节点 → 屏幕坐标。
pub fn node_screen_pos(node: &ParagonNode, screen: &ScreenAnchor) -> (i32, i32) {
    (
        (screen.x + node.x * screen.scale).round() as i32,
        (screen.y + node.y * screen.scale).round() as i32,
    )
}

fn window_stats(frame: &crate::bmp::DecodedBmp, cx: i32, cy: i32, half: u32) -> (f32, f32) {
    let mut sum_brightness = 0.0f64;
    let mut sum_saturation = 0.0f64;
    let mut count = 0u64;
    let half = half as i32;
    for y in (cy - half).max(0)..=(cy + half) {
        for x in (cx - half).max(0)..=(cx + half) {
            if x < 0 || y < 0 || x >= frame.width as i32 || y >= frame.height as i32 {
                continue;
            }
            let index = ((y as usize) * (frame.width as usize) + (x as usize)) * 4;
            let Some(pixel) = frame.rgba.get(index..index + 3) else {
                continue;
            };
            let r = pixel[0] as f32 / 255.0;
            let g = pixel[1] as f32 / 255.0;
            let b = pixel[2] as f32 / 255.0;
            let max = r.max(g).max(b);
            let min = r.min(g).min(b);
            sum_brightness += (0.2126 * r + 0.7152 * g + 0.0722 * b) as f64 * 255.0;
            sum_saturation += if max <= f32::EPSILON {
                0.0
            } else {
                ((max - min) / max) as f64
            };
            count += 1;
        }
    }
    if count == 0 {
        return (0.0, 0.0);
    }
    (
        (sum_brightness / count as f64) as f32,
        (sum_saturation / count as f64) as f32,
    )
}

/// 识别盘面上已点亮的节点：返回每个节点的 (id, 是否点亮, 亮度)。
pub fn detect_lit(
    frame: &crate::bmp::DecodedBmp,
    board: &ParagonBoard,
    screen: &ScreenAnchor,
    config: &DetectConfig,
) -> Vec<(String, bool, f32)> {
    board
        .nodes
        .iter()
        .map(|node| {
            let (cx, cy) = node_screen_pos(node, screen);
            let (brightness, saturation) =
                window_stats(frame, cx, cy, config.half_window.max(1));
            let lit = brightness >= config.brightness_threshold
                && saturation >= config.min_saturation;
            (node.id.clone(), lit, (brightness * 10.0).round() / 10.0)
        })
        .collect()
}

fn parse_screen(value: &Value) -> Option<ScreenAnchor> {
    let screen = value.get("screen")?;
    Some(ScreenAnchor {
        x: screen.get("x").and_then(|item| item.as_f64())? as f32,
        y: screen.get("y").and_then(|item| item.as_f64())? as f32,
        scale: screen
            .get("scale")
            .and_then(|item| item.as_f64())
            .unwrap_or(1.0) as f32,
    })
}

fn load_board_by_id(root: &Path, board_id: &str) -> Result<ParagonBoard, String> {
    let boards = load_boards(root)?;
    boards
        .into_iter()
        .find(|board| board.id == board_id)
        .ok_or_else(|| format!("未找到盘面：{board_id}"))
}

/// `GET /api/paragon/calibration`
pub fn calibration_get_handler(_request: &crate::Request) -> Value {
    json!({ "ok": true, "calibrations": load_calibrations(&crate::state::root_dir()) })
}

/// `POST /api/paragon/calibration` `{boardId, screen:{x,y,scale}, note?}`
pub fn calibration_save_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let board_id = value
        .get("boardId")
        .and_then(|item| item.as_str())
        .unwrap_or("");
    if board_id.is_empty() {
        return json!({ "ok": false, "error": "缺少 boardId" });
    }
    let Some(screen) = parse_screen(&value) else {
        return json!({ "ok": false, "error": "缺少 screen{x,y,scale}" });
    };
    let entry = CalibrationEntry {
        board_id: board_id.to_owned(),
        screen,
        at_ms: now_ms(),
        note: value
            .get("note")
            .and_then(|item| item.as_str())
            .unwrap_or("")
            .chars()
            .take(80)
            .collect(),
    };
    match save_calibration(&crate::state::root_dir(), entry.clone()) {
        Ok(_) => json!({ "ok": true, "calibration": entry }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

/// `POST /api/paragon/detect` `{boardId, brightnessThreshold?, minSaturation?, halfWindow?}`
pub fn detect_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let root = crate::state::root_dir();
    let board_id = value
        .get("boardId")
        .and_then(|item| item.as_str())
        .unwrap_or("");
    let board = match load_board_by_id(&root, board_id) {
        Ok(board) => board,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let Some(calibration) = get_calibration(&root, board_id) else {
        return json!({ "ok": false, "error": "该盘面尚未校准：请先保存屏幕锚点" });
    };
    let mut config = DetectConfig::default();
    if let Some(brightness) = value.get("brightnessThreshold").and_then(|item| item.as_f64()) {
        config.brightness_threshold = (brightness as f32).clamp(0.0, 255.0);
    }
    if let Some(saturation) = value.get("minSaturation").and_then(|item| item.as_f64()) {
        config.min_saturation = (saturation as f32).clamp(0.0, 1.0);
    }
    if let Some(half) = value.get("halfWindow").and_then(|item| item.as_u64()) {
        config.half_window = (half as u32).clamp(1, 40);
    }
    let frame = match crate::capture_frame() {
        Ok(frame) => frame,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let nodes = detect_lit(&frame, &board, &calibration.screen, &config);
    let lit: Vec<Value> = nodes
        .iter()
        .filter(|(_, lit, _)| *lit)
        .map(|(node_id, _, brightness)| json!({ "nodeId": node_id, "brightness": brightness }))
        .collect();
    json!({
        "ok": true,
        "boardId": board_id,
        "screen": calibration.screen,
        "nodes": nodes.iter().map(|(node_id, lit, brightness)| {
            json!({ "nodeId": node_id, "lit": lit, "brightness": brightness })
        }).collect::<Vec<_>>(),
        "litCount": lit.len(),
        "lit": lit,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        detect_lit, get_calibration, load_calibrations, node_screen_pos, save_calibration,
        CalibrationEntry, DetectConfig,
    };
    use crate::bmp::DecodedBmp;
    use crate::paragon_api::ScreenAnchor;
    use crate::paragon_api::{ParagonBoard, ParagonNode};

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("anhei-paragon-vis-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    fn board() -> ParagonBoard {
        ParagonBoard {
            id: "board.test".to_owned(),
            name: "测试盘".to_owned(),
            nodes: vec![
                ParagonNode {
                    id: "n0".to_owned(),
                    name: "起点".to_owned(),
                    depth: 0,
                    cost: 1,
                    kind: "start".to_owned(),
                    x: 0.0,
                    y: 0.0,
                },
                ParagonNode {
                    id: "n1".to_owned(),
                    name: "节点1".to_owned(),
                    depth: 1,
                    cost: 1,
                    kind: "normal".to_owned(),
                    x: 60.0,
                    y: 0.0,
                },
                ParagonNode {
                    id: "n2".to_owned(),
                    name: "节点2".to_owned(),
                    depth: 1,
                    cost: 1,
                    kind: "normal".to_owned(),
                    x: 0.0,
                    y: 60.0,
                },
            ],
            connections: vec![
                vec!["n0".to_owned(), "n1".to_owned()],
                vec!["n0".to_owned(), "n2".to_owned()],
            ],
            screen: ScreenAnchor::default(),
            note: String::new(),
        }
    }

    fn frame() -> DecodedBmp {
        DecodedBmp {
            width: 400,
            height: 300,
            rgba: vec![0u8; (400 * 300 * 4) as usize],
        }
    }

    fn fill_square(frame: &mut DecodedBmp, cx: i32, cy: i32, half: i32, color: [u8; 4]) {
        for y in (cy - half).max(0)..=(cy + half) {
            for x in (cx - half).max(0)..=(cx + half) {
                if x < 0 || y < 0 || x >= frame.width as i32 || y >= frame.height as i32 {
                    continue;
                }
                let index = ((y as usize) * (frame.width as usize) + (x as usize)) * 4;
                frame.rgba[index..index + 4].copy_from_slice(&color);
            }
        }
    }

    fn background(frame: &mut DecodedBmp) {
        for pixel in frame.rgba.chunks_mut(4) {
            pixel.copy_from_slice(&[12, 14, 18, 255]);
        }
    }

    #[test]
    fn calibration_roundtrip_overwrites_same_board() {
        let dir = temp_dir("calibration");
        let root = dir.join("root");
        let entry = CalibrationEntry {
            board_id: "board.test".to_owned(),
            screen: ScreenAnchor {
                x: 100.0,
                y: 50.0,
                scale: 2.0,
            },
            at_ms: 1,
            note: "首次".to_owned(),
        };
        save_calibration(&root, entry.clone()).expect("save");
        assert_eq!(get_calibration(&root, "board.test"), Some(entry.clone()));
        let updated = CalibrationEntry {
            at_ms: 2,
            note: "更新".to_owned(),
            ..entry
        };
        save_calibration(&root, updated.clone()).expect("save2");
        let items = load_calibrations(&root);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0], updated);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn maps_node_to_screen_with_anchor_and_scale() {
        let screen = ScreenAnchor {
            x: 100.0,
            y: 50.0,
            scale: 2.0,
        };
        assert_eq!(node_screen_pos(&board().nodes[1], &screen), (220, 50));
    }

    #[test]
    fn detects_lit_nodes_by_brightness() {
        let mut frame = frame();
        background(&mut frame);
        // 起点与节点1 点亮（金色），节点2 保持暗。
        fill_square(&mut frame, 100, 100, 9, [220, 190, 70, 255]);
        fill_square(&mut frame, 220, 100, 9, [220, 190, 70, 255]);
        let screen = ScreenAnchor {
            x: 100.0,
            y: 100.0,
            scale: 2.0,
        };
        let result = detect_lit(&frame, &board(), &screen, &DetectConfig::default());
        assert_eq!(result.len(), 3);
        assert!(result[0].1);
        assert!(result[1].1);
        assert!(!result[2].1);
    }

    #[test]
    fn high_threshold_marks_everything_unlit() {
        let mut frame = frame();
        background(&mut frame);
        fill_square(&mut frame, 100, 100, 9, [200, 200, 200, 255]);
        let config = DetectConfig {
            brightness_threshold: 250.0,
            ..DetectConfig::default()
        };
        let screen = ScreenAnchor {
            x: 100.0,
            y: 100.0,
            scale: 2.0,
        };
        let result = detect_lit(&frame, &board(), &screen, &config);
        assert!(result.iter().all(|(_, lit, _)| !lit));
    }

    #[test]
    fn gray_background_is_not_mistaken_for_lit() {
        let mut frame = frame();
        background(&mut frame);
        let screen = ScreenAnchor {
            x: 100.0,
            y: 100.0,
            scale: 2.0,
        };
        let result = detect_lit(&frame, &board(), &screen, &DetectConfig::default());
        assert!(result.iter().all(|(_, lit, _)| !lit));
    }
    #[test]
    fn detects_content_bbox_from_bright_rect() {
        let mut frame = frame();
        background(&mut frame);
        fill_square(&mut frame, 200, 150, 40, [220, 220, 220, 255]);
        let bbox = super::detect_content_bbox(&frame, (0, 0, 400, 300), 100).expect("bbox");
        assert!(bbox.0 <= 160 && bbox.1 <= 110);
        assert!(bbox.2 >= 80 && bbox.3 >= 80);
    }

    #[test]
    fn dark_frame_has_no_bbox() {
        let mut frame = frame();
        background(&mut frame);
        assert!(super::detect_content_bbox(&frame, (0, 0, 400, 300), 100).is_none());
    }

    #[test]
    fn auto_calibration_maps_node_range_into_bbox() {
        let mut frame = frame();
        background(&mut frame);
        // 用多个亮点撑出内容框。
        fill_square(&mut frame, 100, 80, 4, [255, 255, 255, 255]);
        fill_square(&mut frame, 340, 240, 4, [255, 255, 255, 255]);
        let screen = super::calibrate_from_frame(&board(), &frame, (0, 0, 400, 300), 100)
            .expect("calibration");
        assert!(screen.scale > 0.0);
        let (px, py) = super::node_screen_pos(&board().nodes[0], &screen);
        assert!((90..=110).contains(&px) && (70..=90).contains(&py));
    }

}
