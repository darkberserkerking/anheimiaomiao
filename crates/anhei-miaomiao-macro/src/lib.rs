//! 宏调度层：把已冻结的输入/视觉 trait 组装为可测的战斗自动化逻辑。
//!
//! 只依赖 `InputBackend` 与 `VisionBackend` 抽象；默认桩构建不触碰驱动、GPU 或模型，
//! 也不访问任何外部服务。启动路径只包含本地状态迁移。

pub mod calibration;
pub mod scheduler;
pub mod replay;
pub mod smart_combat;
pub mod timeline;

pub use calibration::{
    Calibration, CalibrationMode, CalibrationState, SKILL_CALIBRATION_BINDING,
};
pub use scheduler::{
    EmergencyStopBinding, ExecutionMode, MacroError, MacroPhase, MacroStatus, Scheduler,
    StatusEmitter,
};
pub use smart_combat::{
    sample_monster_count, CastDecision, CombatSnapshot, SmartCombatDecider,
};
pub use timeline::{key_code, Timeline, TimelineAction, TimelineEntry};

/// crate 标识。
pub const CRATE_ID: &str = "anhei-miaomiao-macro";
pub use replay::{apply_event, ReplayPlan};
