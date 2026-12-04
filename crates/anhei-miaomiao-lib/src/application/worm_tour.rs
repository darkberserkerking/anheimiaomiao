//! 蠕虫巡游：沿离线路线行走，偏离超阈值即重新接回。

use serde::{Deserialize, Serialize};

/// 路线点。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutePoint {
    pub x: f32,
    pub y: f32,
}

/// 巡游路线。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WormRoute {
    pub id: String,
    pub name: String,
    pub points: Vec<RoutePoint>,
}

/// 巡游配置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WormTour {
    pub id: String,
    pub route_id: String,
    pub name: String,
    pub stop_at_events: bool,
    pub max_loops: u32,
}

/// 内嵌路线集合。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct RouteBundle {
    pub schema_version: u32,
    pub routes: Vec<WormRoute>,
    pub disclaimer: String,
}

impl RouteBundle {
    pub const EMBEDDED_JSON: &'static str = include_str!("../../../../assets/world-atlas/worm-routes.json");

    pub fn embedded() -> Self {
        serde_json::from_str(Self::EMBEDDED_JSON).unwrap_or_default()
    }

    pub fn get(&self, id: &str) -> Option<&WormRoute> {
        self.routes.iter().find(|route| route.id == id)
    }
}

/// 巡游进度。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TourProgress {
    Advancing { index: usize },
    Replan,
    Finished,
}

/// 决定下一步：到达当前点就前进，偏离则重规划，走完即结束。
pub fn progress(
    position: RoutePoint,
    route: &WormRoute,
    cursor: usize,
    deviation_threshold: f32,
    arrival_radius: f32,
) -> TourProgress {
    if route.points.is_empty() {
        return TourProgress::Finished;
    }
    if cursor >= route.points.len() {
        return TourProgress::Finished;
    }
    let target = route.points[cursor];
    let distance = distance(position, target);
    if distance > deviation_threshold {
        return TourProgress::Replan;
    }
    if distance <= arrival_radius {
        let next = cursor + 1;
        if next >= route.points.len() {
            TourProgress::Finished
        } else {
            TourProgress::Advancing { index: next }
        }
    } else {
        TourProgress::Advancing { index: cursor }
    }
}

/// 重新接回时选择最近的路线点作为新游标。
pub fn nearest_point_index(position: RoutePoint, route: &WormRoute) -> Option<usize> {
    route
        .points
        .iter()
        .enumerate()
        .min_by(|(_, left), (_, right)| {
            distance(position, **left)
                .partial_cmp(&distance(position, **right))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(index, _)| index)
}

fn distance(a: RoutePoint, b: RoutePoint) -> f32 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    (dx * dx + dy * dy).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route() -> WormRoute {
        WormRoute {
            id: "route.test".to_owned(),
            name: "测试路线".to_owned(),
            points: vec![
                RoutePoint { x: 0.0, y: 0.0 },
                RoutePoint { x: 100.0, y: 0.0 },
            ],
        }
    }

    #[test]
    fn embedded_bundle_has_two_routes() {
        let bundle = RouteBundle::embedded();
        assert_eq!(bundle.routes.len(), 2);
        assert!(bundle.get("route.ash_wastes").is_some());
    }

    #[test]
    fn arrives_and_advances_cursor() {
        let progress = progress(
            RoutePoint { x: 2.0, y: 0.0 },
            &route(),
            0,
            50.0,
            10.0,
        );
        assert_eq!(progress, TourProgress::Advancing { index: 1 });
    }

    #[test]
    fn deviation_triggers_replan() {
        let progress = progress(
            RoutePoint { x: 0.0, y: 400.0 },
            &route(),
            0,
            50.0,
            10.0,
        );
        assert_eq!(progress, TourProgress::Replan);
    }

    #[test]
    fn finishing_last_point_ends_tour() {
        let progress = progress(
            RoutePoint { x: 100.0, y: 0.0 },
            &route(),
            1,
            50.0,
            10.0,
        );
        assert_eq!(progress, TourProgress::Finished);
    }

    #[test]
    fn nearest_index_for_replan() {
        let index = nearest_point_index(RoutePoint { x: 90.0, y: 5.0 }, &route()).expect("index");
        assert_eq!(index, 1);
    }
}
