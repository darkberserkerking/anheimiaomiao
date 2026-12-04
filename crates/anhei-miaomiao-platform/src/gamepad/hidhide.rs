//! HidHide 设备隐藏的桩实现：真实驱动不可用时返回明确错误而非静默成功。

/// 白名单条目。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhitelistEntry {
    pub executable: String,
}

/// 是否已启用隐藏；桩恒为 false。
pub fn is_enabled() -> bool {
    false
}

/// 当前白名单；桩恒为空。
pub fn whitelist() -> Vec<WhitelistEntry> {
    Vec::new()
}

/// 启用隐藏：真实驱动缺失时返回错误。
pub fn enable(_entries: &[WhitelistEntry]) -> Result<(), String> {
    Err("HidHide 驱动不可用（未安装或无管理员权限）".to_owned())
}

/// 禁用隐藏。
pub fn disable() -> Result<(), String> {
    Err("HidHide 驱动不可用（未安装或无管理员权限）".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_reports_disabled_and_empty_whitelist() {
        assert!(!is_enabled());
        assert!(whitelist().is_empty());
    }

    #[test]
    fn enable_without_driver_fails_instead_of_pretending_success() {
        let error = enable(&[]).expect_err("must fail");
        assert!(error.contains("HidHide"));
    }

    #[test]
    fn disable_without_driver_fails() {
        assert!(disable().is_err());
    }
}
