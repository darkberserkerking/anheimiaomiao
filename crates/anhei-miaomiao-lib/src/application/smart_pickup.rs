//! 智能拾取：在给定半径内挑选最近的可见物品。

use anhei_miaomiao_vision::Found;

/// 拾取配置。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PickupConfig {
    pub radius: f32,
    pub min_confidence: f32,
}

impl Default for PickupConfig {
    fn default() -> Self {
        Self {
            radius: 260.0,
            min_confidence: 0.5,
        }
    }
}

/// 从候选物品中选出最近的、在半径内且置信度达标的一个。
pub fn nearest_in_radius(center: (f32, f32), items: &[Found], config: PickupConfig) -> Option<Found> {
    items
        .iter()
        .filter(|item| item.confidence >= config.min_confidence)
        .filter(|item| distance(center, item) <= config.radius)
        .min_by(|left, right| {
            distance(center, left)
                .partial_cmp(&distance(center, right))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .cloned()
}

/// 计算可拾取数量。
pub fn count_pickable(center: (f32, f32), items: &[Found], config: PickupConfig) -> usize {
    items
        .iter()
        .filter(|item| item.confidence >= config.min_confidence)
        .filter(|item| distance(center, item) <= config.radius)
        .count()
}

fn distance(center: (f32, f32), point: &Found) -> f32 {
    let dx = point.x - center.0;
    let dy = point.y - center.1;
    (dx * dx + dy * dy).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_nearest_within_radius() {
        let items = vec![Found::at(300.0, 0.0, 0.9), Found::at(50.0, 0.0, 0.9)];
        let picked = nearest_in_radius((0.0, 0.0), &items, PickupConfig::default()).expect("pick");
        assert_eq!(picked.x, 50.0);
    }

    #[test]
    fn ignores_items_outside_radius() {
        let items = vec![Found::at(900.0, 0.0, 0.9)];
        assert!(nearest_in_radius((0.0, 0.0), &items, PickupConfig::default()).is_none());
    }

    #[test]
    fn ignores_low_confidence_items() {
        let items = vec![Found::at(10.0, 0.0, 0.1)];
        assert!(nearest_in_radius((0.0, 0.0), &items, PickupConfig::default()).is_none());
    }

    #[test]
    fn counts_pickable_items() {
        let items = vec![
            Found::at(10.0, 0.0, 0.9),
            Found::at(20.0, 0.0, 0.9),
            Found::at(900.0, 0.0, 0.9),
        ];
        assert_eq!(count_pickable((0.0, 0.0), &items, PickupConfig::default()), 2);
    }
}
