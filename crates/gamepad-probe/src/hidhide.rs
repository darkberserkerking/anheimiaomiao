//! HidHide 状态查询桩：仅报告可用性，不尝试安装或修改系统配置。

/// HidHide 状态描述。
#[allow(dead_code)] // Disabled/Enabled 供真实驱动接入后使用
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HidHideStatus {
    /// 驱动未安装或无权限。
    Unavailable,
    /// 已安装但未启用隐藏。
    Disabled,
    /// 已启用。
    Enabled,
}

impl HidHideStatus {
    /// 状态标签。
    pub fn label(self) -> &'static str {
        match self {
            HidHideStatus::Unavailable => "unavailable",
            HidHideStatus::Disabled => "disabled",
            HidHideStatus::Enabled => "enabled",
        }
    }
}

/// 查询状态；桩恒为不可用。
pub fn status() -> HidHideStatus {
    HidHideStatus::Unavailable
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_status_is_unavailable() {
        assert_eq!(status(), HidHideStatus::Unavailable);
        assert_eq!(status().label(), "unavailable");
    }
}
