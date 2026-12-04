//! 箭头寻路：按罗盘指引箭头决定转向/前进，并做偏离重规划判定。

use anhei_miaomiao_vision::{Found, Region};

/// 寻路参数。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArrowNavConfig {
    /// 允许的角度容差（度）。箭头方向与目标方向夹角在此范围内即视为对准。
    pub tolerance_deg: f32,
    /// 单步按键时长（毫秒）。
    pub step_ms: u32,
    /// 到达半径（像素）。
    pub arrival_radius: f32,
}

impl Default for ArrowNavConfig {
    fn default() -> Self {
        Self {
            tolerance_deg: 12.0,
            step_ms: 120,
            arrival_radius: 24.0,
        }
    }
}

/// 下一步动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavStep {
    Advance,
    TurnLeft,
    TurnRight,
    Arrived,
}

/// 依据箭头角度与剩余距离决定下一步。
pub fn next_step(arrow_angle_deg: f32, distance: f32, config: ArrowNavConfig) -> NavStep {
    if distance <= config.arrival_radius {
        return NavStep::Arrived;
    }
    // 允许 ±180° 环绕比较。
    let diff = normalize_deg(arrow_angle_deg);
    if diff.abs() <= config.tolerance_deg {
        NavStep::Advance
    } else if diff > 0.0 {
        NavStep::TurnRight
    } else {
        NavStep::TurnLeft
    }
}

/// 归一化到 (-180, 180]。
pub fn normalize_deg(angle: f32) -> f32 {
    let mut value = angle % 360.0;
    if value > 180.0 {
        value -= 360.0;
    }
    if value <= -180.0 {
        value += 360.0;
    }
    value
}

/// 把箭头在区域内的局部坐标换算成全局坐标。
pub fn arrow_global(region: Region, local: Found) -> Found {
    anhei_miaomiao_vision::to_global(region, local)
}

/// 由屏幕中心指向箭头的方向角，作为转向依据。
pub fn arrow_heading(center: (f32, f32), arrow: Found) -> f32 {
    let dx = arrow.x - center.0;
    let dy = arrow.y - center.1;
    normalize_deg(dy.atan2(dx).to_degrees())
}

/// 点到折线的最近距离，用于偏离判定。
pub fn deviation_distance(point: (f32, f32), route: &[(f32, f32)]) -> f32 {
    if route.is_empty() {
        return 0.0;
    }
    if route.len() == 1 {
        return distance(point, route[0]);
    }
    let mut best = f32::MAX;
    for window in route.windows(2) {
        let candidate = distance_to_segment(point, window[0], window[1]);
        if candidate < best {
            best = candidate;
        }
    }
    best
}

/// 偏离超过阈值即需要重新规划。
pub fn needs_replan(point: (f32, f32), route: &[(f32, f32)], threshold: f32) -> bool {
    deviation_distance(point, route) > threshold
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    (dx * dx + dy * dy).sqrt()
}

fn distance_to_segment(point: (f32, f32), start: (f32, f32), end: (f32, f32)) -> f32 {
    let vx = end.0 - start.0;
    let vy = end.1 - start.1;
    let length_sq = vx * vx + vy * vy;
    if length_sq <= f32::EPSILON {
        return distance(point, start);
    }
    let t = (((point.0 - start.0) * vx + (point.1 - start.1) * vy) / length_sq).clamp(0.0, 1.0);
    distance(point, (start.0 + t * vx, start.1 + t * vy))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligned_arrow_advances() {
        let step = next_step(0.0, 500.0, ArrowNavConfig::default());
        assert_eq!(step, NavStep::Advance);
    }

    #[test]
    fn positive_angle_turns_right_and_negative_turns_left() {
        let config = ArrowNavConfig::default();
        assert_eq!(next_step(45.0, 500.0, config), NavStep::TurnRight);
        assert_eq!(next_step(-45.0, 500.0, config), NavStep::TurnLeft);
    }

    #[test]
    fn within_arrival_radius_is_arrived_even_if_misaligned() {
        let step = next_step(180.0, 10.0, ArrowNavConfig::default());
        assert_eq!(step, NavStep::Arrived);
    }

    #[test]
    fn normalize_wraps_angles_into_half_open_range() {
        assert!((normalize_deg(370.0) - 10.0).abs() < 0.001);
        assert!((normalize_deg(-190.0) - 170.0).abs() < 0.001);
    }

    #[test]
    fn arrow_global_applies_region_offset() {
        let global = arrow_global(Region::new(200, 100, 640, 480), Found::at(30.0, 40.0, 0.9));
        assert_eq!(global.x, 230.0);
        assert_eq!(global.y, 140.0);
    }

    #[test]
    fn deviation_detects_leaving_route() {
        let route = vec![(0.0, 0.0), (100.0, 0.0)];
        assert!((deviation_distance((50.0, 10.0), &route) - 10.0).abs() < 0.001);
        assert!(!needs_replan((50.0, 10.0), &route, 20.0));
        assert!(needs_replan((50.0, 30.0), &route, 20.0));
    }
}
