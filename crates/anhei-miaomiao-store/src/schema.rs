//! 本地配置 schema。字段与文档中的配置结构对齐，不包含已删除的字段。

use serde::{Deserialize, Serialize};
use std::fmt;

/// 当前支持的 schema 版本。
pub const SCHEMA_VERSION: u32 = 1;

/// 设置文件名。
pub const SETTINGS_FILE: &str = "settings.json";

/// 宏工作台文件名。
pub const WORKBENCH_FILE: &str = "macro-workbench.store.json";

/// schema 版本错误。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchemaError {
    pub found: u32,
    pub expected: u32,
}

impl fmt::Display for SchemaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "unsupported schema version {}, expected {}",
            self.found, self.expected
        )
    }
}

impl std::error::Error for SchemaError {}

/// 校验 schema 版本是否受支持。
pub fn validate_schema_version(version: u32) -> Result<(), SchemaError> {
    if version == SCHEMA_VERSION {
        Ok(())
    } else {
        Err(SchemaError {
            found: version,
            expected: SCHEMA_VERSION,
        })
    }
}

/// 通用设置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct GeneralSettings {
    pub language: String,
    pub start_minimized: bool,
}

/// 外观设置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct AppearanceSettings {
    pub theme: String,
}

/// 离线数据设置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OfflineDataSettings {
    pub data_dir: String,
    pub snapshot_version: u32,
    pub show_stale_hint: bool,
}

impl Default for OfflineDataSettings {
    fn default() -> Self {
        Self {
            data_dir: "data/offline".to_owned(),
            snapshot_version: SCHEMA_VERSION,
            show_stale_hint: true,
        }
    }
}

/// 本地回环服务设置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct McpSettings {
    pub enabled: bool,
    pub bind_address: String,
}

impl Default for McpSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            bind_address: "127.0.0.1".to_owned(),
        }
    }
}

/// 应用设置根对象。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub schema_version: u32,
    pub general: GeneralSettings,
    pub appearance: AppearanceSettings,
    pub offline_data: OfflineDataSettings,
    pub mcp: McpSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            general: GeneralSettings {
                language: "zh-CN".to_owned(),
                start_minimized: false,
            },
            appearance: AppearanceSettings {
                theme: "dark".to_owned(),
            },
            offline_data: OfflineDataSettings::default(),
            mcp: McpSettings::default(),
        }
    }
}

impl Settings {
    /// 校验当前设置的 schema 版本。
    pub fn validate(&self) -> Result<(), SchemaError> {
        validate_schema_version(self.schema_version)
    }
}
