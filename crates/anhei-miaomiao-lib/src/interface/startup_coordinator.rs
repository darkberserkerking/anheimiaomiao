//! 启动流程协调：本地初始化后直接进入主界面。

use std::fmt;

/// 启动阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupPhase {
    /// 初始化本地资源。
    Initialize,
    /// 读取本地离线数据。
    LoadLocalData,
    /// 主界面。
    MainView,
}

impl fmt::Display for StartupPhase {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::Initialize => "initialize",
            Self::LoadLocalData => "load-local-data",
            Self::MainView => "main-view",
        };
        formatter.write_str(label)
    }
}

/// 启动协调器。
#[derive(Debug, Clone, Copy, Default)]
pub struct StartupCoordinator;

impl StartupCoordinator {
    /// 返回固定启动顺序。
    pub fn plan() -> &'static [StartupPhase] {
        &[
            StartupPhase::Initialize,
            StartupPhase::LoadLocalData,
            StartupPhase::MainView,
        ]
    }

    /// 返回下一阶段；主界面为终点。
    pub fn next(phase: StartupPhase) -> Option<StartupPhase> {
        match phase {
            StartupPhase::Initialize => Some(StartupPhase::LoadLocalData),
            StartupPhase::LoadLocalData => Some(StartupPhase::MainView),
            StartupPhase::MainView => None,
        }
    }

    /// 执行一次完整的本地启动，返回最终阶段。
    pub fn start() -> StartupPhase {
        *Self::plan().last().expect("startup plan is not empty")
    }
}

#[cfg(test)]
mod tests {
    use super::{StartupCoordinator, StartupPhase};

    #[test]
    fn plan_has_only_local_phases() {
        let plan = StartupCoordinator::plan();
        assert_eq!(plan.len(), 3);
        assert_eq!(plan[0].to_string(), "initialize");
        assert_eq!(plan[1].to_string(), "load-local-data");
        assert_eq!(plan[2].to_string(), "main-view");
    }

    #[test]
    fn transitions_end_at_main_view() {
        assert_eq!(
            StartupCoordinator::next(StartupPhase::Initialize),
            Some(StartupPhase::LoadLocalData)
        );
        assert_eq!(
            StartupCoordinator::next(StartupPhase::LoadLocalData),
            Some(StartupPhase::MainView)
        );
        assert_eq!(StartupCoordinator::next(StartupPhase::MainView), None);
    }
}
