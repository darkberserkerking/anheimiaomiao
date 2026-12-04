//! 智能战斗决策：半径内目标数、前台进程与保持距离条件，纯逻辑可测。

use anhei_miaomiao_domain::scheme::SmartCombatConfig;
use anhei_miaomiao_vision::{Region, VisionBackend};
use std::time::Duration;

/// 一次视觉采样得到的战斗快照。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CombatSnapshot {
    /// 检测半径内的怪物数量。
    pub monster_count: u32,
    /// 当前前台进程名。
    pub foreground_process: String,
    /// 指针到目标的距离（像素）。
    pub pointer_distance_px: u32,
}

impl CombatSnapshot {
    /// 构造快照。
    pub fn new(monster_count: u32, foreground_process: impl Into<String>, distance: u32) -> Self {
        Self {
            monster_count,
            foreground_process: foreground_process.into(),
            pointer_distance_px: distance,
        }
    }
}

/// 从视觉后端采样检测半径内的怪物数量；只依赖 trait，不触碰 GPU/模型。
pub fn sample_monster_count<V: VisionBackend>(vision: &V, region: Region, slots: usize) -> u32 {
    let grid = vision.read_slot_grid(slots, region, Duration::from_millis(1));
    grid.cells.iter().filter(|cell| cell.is_some()).count() as u32
}

/// 决策结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastDecision {
    /// 正常出手。
    Cast,
    /// 目标不足，不出手。
    NoCast,
    /// 前台不满足要求，暂停。
    Pause,
    /// 距离越界，先调整位置。
    KeepDistance,
}

/// 智能战斗决策器。
#[derive(Debug, Clone)]
pub struct SmartCombatDecider {
    config: SmartCombatConfig,
    allowed_processes: Vec<String>,
}

impl SmartCombatDecider {
    /// 用方案配置创建决策器。
    pub fn new(config: SmartCombatConfig) -> Self {
        Self {
            config,
            allowed_processes: Vec::new(),
        }
    }

    /// 设置允许的前台进程名；为空表示不限制。
    pub fn with_allowed_processes(mut self, processes: Vec<String>) -> Self {
        self.allowed_processes = processes;
        self
    }

    /// 当前配置。
    pub fn config(&self) -> &SmartCombatConfig {
        &self.config
    }

    /// 前台进程是否满足要求。
    pub fn foreground_ok(&self, observed: &str) -> bool {
        if !self.config.require_game_foreground || self.allowed_processes.is_empty() {
            return true;
        }
        self.allowed_processes
            .iter()
            .any(|name| name.eq_ignore_ascii_case(observed))
    }

    /// 根据快照给出决策。
    pub fn decide(&self, snapshot: &CombatSnapshot) -> CastDecision {
        if !self.foreground_ok(&snapshot.foreground_process) {
            return CastDecision::Pause;
        }
        if !self.config.enabled {
            return CastDecision::Cast;
        }
        if snapshot.monster_count < self.config.min_monster_count {
            return CastDecision::NoCast;
        }

        let movement = &self.config.movement;
        if movement.desired_min_px > 0 || movement.desired_max_px > 0 {
            let distance = snapshot.pointer_distance_px;
            if distance < movement.desired_min_px
                || (movement.desired_max_px > 0 && distance > movement.desired_max_px)
            {
                return CastDecision::KeepDistance;
            }
        }
        CastDecision::Cast
    }
}

#[cfg(test)]
mod tests {
    use super::{sample_monster_count, CastDecision, CombatSnapshot, SmartCombatDecider};
    use anhei_miaomiao_domain::scheme::{MovementConfig, SmartCombatConfig};
    use anhei_miaomiao_vision::{Found, Region, StubResponses, StubVision};

    fn config() -> SmartCombatConfig {
        SmartCombatConfig {
            enabled: true,
            detect_radius: 420,
            min_monster_count: 2,
            require_game_foreground: false,
            movement: MovementConfig::default(),
            ..SmartCombatConfig::default()
        }
    }

    #[test]
    fn below_min_monster_count_never_casts() {
        let decider = SmartCombatDecider::new(config());
        assert_eq!(
            decider.decide(&CombatSnapshot::new(1, "game.exe", 100)),
            CastDecision::NoCast
        );
        assert_eq!(
            decider.decide(&CombatSnapshot::new(0, "game.exe", 100)),
            CastDecision::NoCast
        );
    }

    #[test]
    fn at_min_monster_count_casts() {
        let decider = SmartCombatDecider::new(config());
        assert_eq!(
            decider.decide(&CombatSnapshot::new(2, "game.exe", 100)),
            CastDecision::Cast
        );
        assert_eq!(decider.config().detect_radius, 420);
    }

    #[test]
    fn foreground_mismatch_pauses() {
        let config = SmartCombatConfig {
            require_game_foreground: true,
            ..config()
        };
        let decider = SmartCombatDecider::new(config)
            .with_allowed_processes(vec!["game.exe".to_owned()]);
        assert_eq!(
            decider.decide(&CombatSnapshot::new(3, "other.exe", 100)),
            CastDecision::Pause
        );
        assert_eq!(
            decider.decide(&CombatSnapshot::new(3, "GAME.EXE", 100)),
            CastDecision::Cast
        );
    }

    #[test]
    fn disabled_smart_combat_casts_regardless_of_count() {
        let config = SmartCombatConfig {
            enabled: false,
            ..config()
        };
        let decider = SmartCombatDecider::new(config);
        assert_eq!(
            decider.decide(&CombatSnapshot::new(0, "game.exe", 0)),
            CastDecision::Cast
        );
    }

    #[test]
    fn out_of_range_distance_requests_keep_distance() {
        let config = SmartCombatConfig {
            movement: MovementConfig {
                desired_min_px: 120,
                desired_max_px: 300,
                ..MovementConfig::default()
            },
            ..config()
        };
        let decider = SmartCombatDecider::new(config);
        assert_eq!(
            decider.decide(&CombatSnapshot::new(3, "game.exe", 50)),
            CastDecision::KeepDistance
        );
        assert_eq!(
            decider.decide(&CombatSnapshot::new(3, "game.exe", 500)),
            CastDecision::KeepDistance
        );
        assert_eq!(
            decider.decide(&CombatSnapshot::new(3, "game.exe", 200)),
            CastDecision::Cast
        );
    }

    #[test]
    fn monster_count_is_sampled_from_vision_trait() {
        let vision = StubVision::new(StubResponses {
            grid: vec![
                Some(Found::at(10.0, 10.0, 1.0)),
                None,
                Some(Found::at(20.0, 20.0, 1.0)),
            ],
            ..StubResponses::default()
        });
        assert_eq!(sample_monster_count(&vision, Region::full(100, 100), 3), 2);
    }

    #[test]
    fn empty_allowed_processes_does_not_pause() {
        let config = SmartCombatConfig {
            require_game_foreground: true,
            ..config()
        };
        let decider = SmartCombatDecider::new(config);
        assert!(decider.foreground_ok("anything"));
    }
}
