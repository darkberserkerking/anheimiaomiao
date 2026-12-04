//! 暗黑喵喵主集成层（P0：纯逻辑外壳，无外部网络依赖）。
//!
//! 命令、事件、启动流程与日志格式在此集中定义；后续阶段以 feature 方式接入窗口外壳。

pub mod application;
pub mod infrastructure;
pub mod interface;
pub mod platform;

pub use application::macro_engine::{MacroEngine, MacroStartReport, MacroStopReport};
pub use interface::app_setup::{format_log_line, LogLevel};
pub use interface::commands::{app_metadata, load_settings, load_workbench, open_main_view, CommandResult};
pub use interface::events::{is_known_event, ALL_EVENTS};
pub use interface::startup_coordinator::{StartupCoordinator, StartupPhase};

/// 应用显示名称。
pub const APP_NAME: &str = "暗黑喵喵";

#[cfg(test)]
mod tests {
    use super::interface::app_setup::{format_log_line, LogLevel};
    use super::interface::commands::{app_metadata, open_main_view, CommandResult};
    use super::interface::events::{is_known_event, ALL_EVENTS};
    use super::interface::startup_coordinator::{StartupCoordinator, StartupPhase};
    use super::APP_NAME;

    #[test]
    fn app_name_is_unified() {
        assert_eq!(APP_NAME, "暗黑喵喵");
    }

    #[test]
    fn command_result_ok_shape_is_unified() {
        let result = CommandResult::ok(42);
        let json = serde_json::to_value(&result).expect("serialize");
        assert_eq!(json["code"], 0);
        assert_eq!(json["data"], 42);
        assert_eq!(json["message"], "ok");
    }

    #[test]
    fn every_command_uses_same_envelope() {
        let metadata = app_metadata();
        let view = open_main_view();
        assert_eq!(metadata.code, 0);
        assert_eq!(metadata.message, "ok");
        assert_eq!(view.code, 0);
        assert_eq!(view.message, "ok");
    }

    #[test]
    fn command_result_failure_keeps_envelope() {
        let result: CommandResult<()> = CommandResult::failure(7, "invalid argument", ());
        let json = serde_json::to_value(&result).expect("serialize");
        assert_eq!(json["code"], 7);
        assert_eq!(json["message"], "invalid argument");
    }

    #[test]
    fn event_constants_are_allow_listed() {
        for event in ALL_EVENTS {
            assert!(is_known_event(event));
        }
        assert_eq!(ALL_EVENTS.len(), 10);
        assert!(!is_known_event("unknown-event"));
    }

    #[test]
    fn startup_goes_directly_to_main_view() {
        assert_eq!(StartupCoordinator::start(), StartupPhase::MainView);
        let plan = StartupCoordinator::plan();
        assert_eq!(plan.len(), 3);
        assert_eq!(plan[2], StartupPhase::MainView);
    }

    #[test]
    fn log_line_format_matches_contract() {
        let line = format_log_line(
            LogLevel::Info,
            "interface",
            "ready",
            "2026-12-03 16:43:32",
        );
        assert_eq!(line, "[2026-12-03][16:43:32][INFO][interface] ready");
    }

    #[test]
    fn log_line_handles_missing_time() {
        let line = format_log_line(LogLevel::Warn, "store", "retry", "2026-12-03");
        assert_eq!(line, "[2026-12-03][--:--:--][WARN][store] retry");
    }
}
