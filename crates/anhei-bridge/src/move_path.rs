//! 鼠标移动路径：复刻原版 1.8.4「鼠标移动节点四种方式」——
//! 瞬间直达（instant）、轨迹滑行（slide）、螺旋扩散（spiral）、圆形环绕（orbit）。
//!
//! 纯几何生成，单元测试覆盖起终点与轨迹形状；HTTP 层只负责按 `intervalMs` 逐点落光标。

/// 移动方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// 瞬间直达：一步到目标点。
    Instant,
    /// 轨迹滑行：按缓动曲线插值。
    Slide,
    /// 螺旋扩散：绕目标点由外向内旋转，最后落到目标点。
    Spiral,
    /// 圆形环绕：绕目标点转 `turns` 圈，再落到目标点。
    Orbit,
}

impl Mode {
    pub fn id(self) -> &'static str {
        match self {
            Mode::Instant => "instant",
            Mode::Slide => "slide",
            Mode::Spiral => "spiral",
            Mode::Orbit => "orbit",
        }
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "instant" | "direct" | "warp" => Ok(Mode::Instant),
            "" | "slide" | "glide" | "track" => Ok(Mode::Slide),
            "spiral" => Ok(Mode::Spiral),
            "orbit" | "circle" | "round" => Ok(Mode::Orbit),
            other => Err(format!(
                "mode 只支持 instant/slide/spiral/orbit，收到 {other}"
            )),
        }
    }
}

/// 路径参数。
#[derive(Debug, Clone, Copy)]
pub struct PathOptions {
    pub duration_ms: u64,
    pub interval_ms: u64,
    pub turns: f32,
    /// 步数上限，防止 duration/interval 配错时生成过大的点集。
    pub max_points: usize,
}

impl Default for PathOptions {
    fn default() -> Self {
        Self {
            duration_ms: 400,
            interval_ms: 16,
            turns: 2.0,
            max_points: 2000,
        }
    }
}

/// 生成从 `from` 到 `to` 的路径点（含起点与终点）。
pub fn generate(
    from: (i32, i32),
    to: (i32, i32),
    mode: Mode,
    options: &PathOptions,
) -> Vec<(i32, i32)> {
    let (fx, fy) = (from.0 as f32, from.1 as f32);
    let (tx, ty) = (to.0 as f32, to.1 as f32);
    let mut points: Vec<(i32, i32)> = Vec::new();
    let push = |x: f32, y: f32, points: &mut Vec<(i32, i32)>| {
        let point = (x.round() as i32, y.round() as i32);
        if points.last() != Some(&point) {
            points.push(point);
        }
    };
    push(fx, fy, &mut points);
    match mode {
        Mode::Instant => {}
        Mode::Slide => {
            let steps = (options.duration_ms / options.interval_ms.max(1))
                .clamp(2, options.max_points as u64) as usize;
            for index in 1..=steps {
                let t = index as f32 / steps as f32;
                let eased = ease_in_out_cubic(t);
                push(fx + (tx - fx) * eased, fy + (ty - fy) * eased, &mut points);
            }
        }
        Mode::Spiral => {
            let dx = fx - tx;
            let dy = fy - ty;
            let radius = (dx * dx + dy * dy).sqrt();
            if radius < 1.0 {
                push(tx, ty, &mut points);
                return points;
            }
            let start_angle = dy.atan2(dx);
            let turns = options.turns.clamp(0.25, 20.0);
            let steps = ((turns * 64.0) as usize).clamp(24, options.max_points);
            for index in 1..=steps {
                let t = index as f32 / steps as f32;
                let angle = start_angle + t * turns * std::f32::consts::TAU;
                let r = radius * (1.0 - t);
                push(tx + r * angle.cos(), ty + r * angle.sin(), &mut points);
            }
        }
        Mode::Orbit => {
            let dx = fx - tx;
            let dy = fy - ty;
            let radius = (dx * dx + dy * dy).sqrt();
            let turns = options.turns.clamp(0.25, 20.0);
            if radius < 1.0 {
                push(tx, ty, &mut points);
                return points;
            }
            let start_angle = dy.atan2(dx);
            let steps = ((turns * 64.0) as usize).clamp(24, options.max_points);
            for index in 1..=steps {
                let t = index as f32 / steps as f32;
                let angle = start_angle + t * turns * std::f32::consts::TAU;
                push(tx + radius * angle.cos(), ty + radius * angle.sin(), &mut points);
            }
            // 环绕结束后直线落到目标点（3 步缓动）。
            let (lx, ly) = *points.last().unwrap_or(&(from.0, from.1));
            for index in 1..=3 {
                let t = index as f32 / 3.0;
                push(
                    lx as f32 + (tx - lx as f32) * t,
                    ly as f32 + (ty - ly as f32) * t,
                    &mut points,
                );
            }
        }
    }
    if points.len() > options.max_points {
        points.truncate(options.max_points);
        points.push(to);
    }
    // 保证最后一个点是精确目标点。
    if points.last() != Some(&to) {
        points.push(to);
    }
    points
}

fn ease_in_out_cubic(t: f32) -> f32 {
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        let f = -2.0 * t + 2.0;
        1.0 - f * f * f / 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::{generate, Mode, PathOptions};

    fn opts() -> PathOptions {
        PathOptions {
            duration_ms: 320,
            interval_ms: 16,
            turns: 1.0,
            max_points: 500,
        }
    }

    #[test]
    fn instant_is_single_target() {
        let path = generate((0, 0), (100, 50), Mode::Instant, &opts());
        assert_eq!(path.last(), Some(&(100, 50)));
        assert!(path.len() <= 2);
    }

    #[test]
    fn slide_ends_at_target_and_is_monotonic() {
        let path = generate((0, 0), (200, 100), Mode::Slide, &opts());
        assert_eq!(path.last(), Some(&(200, 100)));
        assert!(path.len() > 5);
        // x 单调不减（缓动不会回退）。
        assert!(path.windows(2).all(|pair| pair[1].0 >= pair[0].0));
    }

    #[test]
    fn spiral_starts_near_from_and_ends_at_target() {
        let path = generate((100, 0), (0, 0), Mode::Spiral, &opts());
        assert_eq!(path.first(), Some(&(100, 0)));
        assert_eq!(path.last(), Some(&(0, 0)));
        // 轨迹应绕目标点旋转：存在 y 为负或正跨过原方向 90° 的点。
        assert!(path.iter().any(|point| point.1.abs() > 20));
    }

    #[test]
    fn orbit_keeps_radius_then_lands() {
        let path = generate((100, 0), (0, 0), Mode::Orbit, &opts());
        assert_eq!(path.last(), Some(&(0, 0)));
        // 环绕阶段点应大致落在半径 100 的圆上。
        let ring: Vec<_> = path.iter().filter(|point| {
            let distance = ((point.0 as f32).powi(2) + (point.1 as f32).powi(2)).sqrt();
            (distance - 100.0).abs() < 6.0
        }).collect();
        assert!(ring.len() > 20, "ring={}", ring.len());
    }

    #[test]
    fn consecutive_duplicates_are_removed() {
        let path = generate((50, 50), (50, 50), Mode::Spiral, &opts());
        assert_eq!(path.last(), Some(&(50, 50)));
        assert!(path.windows(2).all(|pair| pair[0] != pair[1]));
    }

    #[test]
    fn invalid_mode_is_rejected() {
        assert!(Mode::parse("teleport").is_err());
        assert_eq!(Mode::parse("").expect("default").id(), "slide");
    }
}
