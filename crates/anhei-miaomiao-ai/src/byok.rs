//! BYOK（自带密钥）配置：默认关闭，且本模块不发起任何网络请求。
//!
//! 设计约束：默认模式下 AI 只有本地规则引擎；BYOK 仅是“用户显式开启”的
//! 配置占位，真正的远端调用不属于本项目默认能力，本 crate 也不引入网络依赖。

use serde::{Deserialize, Serialize};
use std::fmt;

/// BYOK 配置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ByokConfig {
    /// 是否启用；默认 false。
    pub enabled: bool,
    /// 供应商标识（用户自填，仅本地记录）。
    pub provider: String,
    /// 模型标识（用户自填，仅本地记录）。
    pub model: String,
}

impl ByokConfig {
    /// 默认配置：关闭且未配置。
    pub fn off() -> Self {
        Self::default()
    }

    /// 是否处于离线（默认规则引擎）模式。
    pub fn is_offline(&self) -> bool {
        !self.enabled
    }

    /// 允许判定前必须先校验：未启用或未配置则拒绝。
    pub fn ensure_usable(&self) -> Result<(), ByokError> {
        if !self.enabled {
            return Err(ByokError::Disabled);
        }
        if self.provider.trim().is_empty() || self.model.trim().is_empty() {
            return Err(ByokError::NotConfigured);
        }
        Ok(())
    }

    /// 是否包含密钥形态的字段（用于提示用户不要把密钥写入配置）。
    pub fn has_inline_secret(&self) -> bool {
        let lower = format!("{} {}", self.provider, self.model).to_lowercase();
        lower.contains("sk-") || lower.contains("api_key") || lower.contains("apikey")
    }
}

/// BYOK 错误。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByokError {
    /// 未启用。
    Disabled,
    /// 已启用但供应商/模型为空。
    NotConfigured,
}

impl fmt::Display for ByokError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ByokError::Disabled => formatter.write_str("BYOK 默认关闭，当前使用本地规则引擎"),
            ByokError::NotConfigured => formatter.write_str("BYOK 已启用但缺少供应商或模型"),
        }
    }
}

impl std::error::Error for ByokError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_disabled() {
        let config = ByokConfig::default();
        assert!(!config.enabled);
        assert!(config.is_offline());
        assert_eq!(config.ensure_usable(), Err(ByokError::Disabled));
    }

    #[test]
    fn enabled_without_provider_is_rejected() {
        let config = ByokConfig {
            enabled: true,
            provider: String::new(),
            model: "m".to_owned(),
        };
        assert_eq!(config.ensure_usable(), Err(ByokError::NotConfigured));
    }

    #[test]
    fn enabled_and_configured_is_usable() {
        let config = ByokConfig {
            enabled: true,
            provider: "self-hosted".to_owned(),
            model: "local-model".to_owned(),
        };
        assert!(config.ensure_usable().is_ok());
        assert!(!config.is_offline());
    }

    #[test]
    fn inline_secret_is_flagged() {
        let config = ByokConfig {
            enabled: true,
            provider: "sk-abc".to_owned(),
            model: "m".to_owned(),
        };
        assert!(config.has_inline_secret());
    }
}
