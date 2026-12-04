//! 自动罗盘：在视觉命中结果中挑选目标并换算成瞄准向量。

use anhei_miaomiao_vision::{Found, Region};

/// 瞄准向量。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aim {
    pub dx: f32,
    pub dy: f32,
    pub distance: f32,
    pub angle_deg: f32,
}

/// 以屏幕中心为原点、目标为终点计算瞄准向量。
///
/// `angle_deg` 采用屏幕坐标系：0° 指向右侧，顺时针为正。
pub fn aim_at(center: (f32, f32), target: Found) -> Aim {
    let dx = target.x - center.0;
    let dy = target.y - center.1;
    let distance = (dx * dx + dy * dy).sqrt();
    let angle_deg = dy.atan2(dx).to_degrees();
    Aim {
        dx,
        dy,
        distance,
        angle_deg,
    }
}

/// 在候选中挑选距离中心最近、且置信度不低于阈值的目标。
pub fn pick_target(center: (f32, f32), candidates: &[Found], min_confidence: f32) -> Option<Found> {
    candidates
        .iter()
        .filter(|candidate| candidate.confidence >= min_confidence)
        .min_by(|left, right| {
            let dl = squared_distance(center, left);
            let dr = squared_distance(center, right);
            dl.partial_cmp(&dr).unwrap_or(std::cmp::Ordering::Equal)
        })
        .cloned()
}

fn squared_distance(center: (f32, f32), point: &Found) -> f32 {
    let dx = point.x - center.0;
    let dy = point.y - center.1;
    dx * dx + dy * dy
}

/// 把区域局部命中换算为全局坐标后再瞄准。
pub fn aim_from_region(center: (f32, f32), region: Region, local: Found) -> Aim {
    aim_at(center, anhei_miaomiao_vision::to_global(region, local))
}

/// 目标是否已进入可施法半径。
pub fn in_range(aim: &Aim, radius: f32) -> bool {
    aim.distance <= radius
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aim_vector_points_to_target_on_the_right() {
        let aim = aim_at((100.0, 100.0), Found::at(160.0, 100.0, 0.9));
        assert_eq!(aim.dx, 60.0);
        assert_eq!(aim.dy, 0.0);
        assert!((aim.angle_deg - 0.0).abs() < 0.001);
        assert!((aim.distance - 60.0).abs() < 0.001);
    }

    #[test]
    fn aim_angle_is_clockwise_in_screen_space() {
        let aim = aim_at((100.0, 100.0), Found::at(100.0, 160.0, 0.9));
        assert!((aim.angle_deg - 90.0).abs() < 0.001);
    }

    #[test]
    fn pick_target_prefers_nearest_above_threshold() {
        let candidates = vec![
            Found::at(300.0, 300.0, 0.9),
            Found::at(120.0, 110.0, 0.8),
            Found::at(105.0, 105.0, 0.1),
        ];
        let picked = pick_target((100.0, 100.0), &candidates, 0.5).expect("target");
        assert_eq!(picked.x, 120.0);
    }

    #[test]
    fn aim_from_region_adds_region_offset() {
        let region = Region::new(100, 50, 400, 300);
        let aim = aim_from_region((0.0, 0.0), region, Found::at(25.0, 35.0, 0.9));
        assert_eq!(aim.dx, 125.0);
        assert_eq!(aim.dy, 85.0);
    }

    #[test]
    fn range_check_uses_configured_radius() {
        let aim = aim_at((0.0, 0.0), Found::at(30.0, 40.0, 1.0));
        assert!(in_range(&aim, 50.0));
        assert!(!in_range(&aim, 49.0));
    }
}
