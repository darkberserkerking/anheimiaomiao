//! 虚拟手柄的桩实现：无签名驱动时只能降级为诊断，不冒充已安装。

use serde::{Deserialize, Serialize};

/// 虚拟手柄状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VirtualPadState {
    pub installed: bool,
    pub active: bool,
}

/// 当前状态；桩恒为未安装、未激活。
pub fn state() -> VirtualPadState {
    VirtualPadState::default()
}

/// 安装虚拟手柄驱动。
pub fn install() -> Result<(), String> {
    Err("虚拟手柄驱动不可用（需要签名驱动与管理员权限）".to_owned())
}

/// 激活虚拟手柄。
pub fn activate() -> Result<(), String> {
    Err("虚拟手柄驱动不可用（需要签名驱动与管理员权限）".to_owned())
}

/// 释放虚拟手柄；未激活时也应安全返回。
pub fn release() -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_is_not_installed() {
        let state = state();
        assert!(!state.installed);
        assert!(!state.active);
    }

    #[test]
    fn install_without_driver_fails_clearly() {
        assert!(install().is_err());
        assert!(activate().is_err());
    }

    #[test]
    fn release_is_safe_when_not_active() {
        assert!(release().is_ok());
    }
}
