//! 自动攻击：依据血条可见性与目标数量决定是否开战。

use anhei_miaomiao_vision::Found;

/// 开战判据。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AttackConfig {
    /// 是否要求先看到怪物血条。
    pub require_health_bar: bool,
    /// 触发开战的最少目标数。
    pub min_targets: usize,
}

impl Default for AttackConfig {
    fn default() -> Self {
        Self {
            require_health_bar: true,
            min_targets: 1,
        }
    }
}

/// 是否需要开战。
pub fn should_engage(health_bar: Option<Found>, targets: usize, config: AttackConfig) -> bool {
    if targets < config.min_targets {
        return false;
    }
    if config.require_health_bar && health_bar.is_none() {
        return false;
    }
    match health_bar {
        // 血条存在但置信度过低时视为不可靠，不贸然开战。
        Some(found) if found.confidence < 0.3 => false,
        _ => true,
    }
}

/// 从一帧视觉命中中提取有效目标数量（置信度不低于阈值）。
pub fn count_targets(candidates: &[Found], min_confidence: f32) -> usize {
    candidates
        .iter()
        .filter(|candidate| candidate.confidence >= min_confidence)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engages_when_health_bar_visible_and_targets_enough() {
        let config = AttackConfig::default();
        assert!(should_engage(Some(Found::at(0.0, 0.0, 0.9)), 2, config));
    }

    #[test]
    fn does_not_engage_without_health_bar() {
        let config = AttackConfig::default();
        assert!(!should_engage(None, 5, config));
    }

    #[test]
    fn low_confidence_health_bar_blocks_attack() {
        let config = AttackConfig::default();
        assert!(!should_engage(Some(Found::at(0.0, 0.0, 0.1)), 3, config));
    }

    #[test]
    fn min_targets_is_enforced() {
        let config = AttackConfig {
            require_health_bar: false,
            min_targets: 3,
        };
        assert!(!should_engage(None, 2, config));
        assert!(should_engage(None, 3, config));
    }

    #[test]
    fn count_targets_filters_by_confidence() {
        let candidates = vec![
            Found::at(1.0, 1.0, 0.9),
            Found::at(2.0, 2.0, 0.2),
            Found::at(3.0, 3.0, 0.5),
        ];
        assert_eq!(count_targets(&candidates, 0.4), 2);
    }
}
