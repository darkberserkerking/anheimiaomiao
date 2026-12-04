//! 命令入口：所有命令共用 `{code, data, message}` 返回结构。

pub mod macro_cmd;
pub mod mcp_cmd;
pub mod system_cmd;
pub mod workflow_cmd;

use anhei_miaomiao_domain::scheme::Workbench;
use anhei_miaomiao_store::{JsonStore, Settings, SETTINGS_FILE, WORKBENCH_FILE};
use serde::Serialize;
use serde_json::{json, Value};

use crate::application::macro_engine::{
    start_macro as engine_start, stop_macro as engine_stop, MacroEngine, MacroStartReport,
    MacroStopReport,
};

/// 成功返回码。
pub const CODE_OK: i32 = 0;

/// 统一命令返回结构。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandResult<T> {
    pub code: i32,
    pub data: T,
    pub message: String,
}

impl<T> CommandResult<T> {
    /// 构造成功返回。
    pub fn ok(data: T) -> Self {
        Self {
            code: CODE_OK,
            data,
            message: "ok".to_owned(),
        }
    }

    /// 构造失败返回，仍保持统一结构。
    pub fn failure(code: i32, message: impl Into<String>, data: T) -> Self {
        Self {
            code,
            data,
            message: message.into(),
        }
    }
}

/// 返回应用元数据。
pub fn app_metadata() -> CommandResult<Value> {
    CommandResult::ok(json!({
        "name": crate::APP_NAME,
        "version": env!("CARGO_PKG_VERSION"),
        "mode": "local-offline"
    }))
}

/// 直接打开主界面，不经过任何前置环节。
pub fn open_main_view() -> CommandResult<Value> {
    CommandResult::ok(json!({"view": "main"}))
}

/// 读取本地设置，缺失或损坏时返回默认值。
pub fn load_settings(store: &JsonStore) -> CommandResult<Settings> {
    CommandResult::ok(store.load_with_defaults(SETTINGS_FILE))
}

/// 读取宏工作台，缺失或损坏时返回默认值。
pub fn load_workbench(store: &JsonStore) -> CommandResult<Workbench> {
    CommandResult::ok(store.load_with_defaults(WORKBENCH_FILE))
}

/// 启动本地宏方案；命令层只做转发，不加入任何额外分支。
pub fn start_macro(engine: &MacroEngine, workbench: &Workbench) -> CommandResult<MacroStartReport> {
    engine_start(engine, workbench)
}

/// 停止本地宏方案。
pub fn stop_macro(engine: &MacroEngine) -> CommandResult<MacroStopReport> {
    engine_stop(engine)
}

#[cfg(test)]
mod tests {
    use super::{app_metadata, load_settings, load_workbench, open_main_view, CODE_OK};
    use anhei_miaomiao_store::JsonStore;
    use serde_json::json;
    use std::fs;

    #[test]
    fn metadata_command_is_success() {
        let result = app_metadata();
        assert_eq!(result.code, CODE_OK);
        assert_eq!(result.data["name"], "暗黑喵喵");
        assert_eq!(result.data["mode"], "local-offline");
    }

    #[test]
    fn open_main_view_returns_main() {
        let result = open_main_view();
        assert_eq!(result.data["view"], "main");
        assert_eq!(result.message, "ok");
    }

    #[test]
    fn settings_command_defaults_when_store_is_empty() {
        let dir = std::env::temp_dir().join(format!(
            "anhei-miaomiao-cmd-{}-settings",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let store = JsonStore::new(&dir);
        let result = load_settings(&store);
        assert_eq!(result.code, CODE_OK);
        assert_eq!(result.data.general.language, "zh-CN");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn workbench_command_defaults_when_store_is_empty() {
        let dir = std::env::temp_dir().join(format!(
            "anhei-miaomiao-cmd-{}-workbench",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let store = JsonStore::new(&dir);
        let result = load_workbench(&store);
        assert_eq!(result.code, CODE_OK);
        assert!(result.data.schemes.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn command_result_serializes_fixed_keys() {
        let result = app_metadata();
        let value = serde_json::to_value(&result).expect("serialize");
        assert_eq!(value, json!({
            "code": 0,
            "data": value["data"],
            "message": "ok"
        }));
    }
}
