//! 驱动后端抽象与降级选择：未签名/权限不足时回落到 Standard。

use anhei_miaomiao_input::InputBackend;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// 驱动类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum DriverKind {
    /// 系统默认输入路径。
    #[default]
    Standard,
    Interception,
    #[serde(rename = "kmhid")]
    Kmhid,
    Ghub,
}

/// 降级原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FallbackReason {
    Unsigned,
    NotElevated,
    Unavailable,
}

/// 驱动选择结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriverSelection {
    pub kind: DriverKind,
    pub name: &'static str,
    pub fallback: bool,
    pub reason: Option<FallbackReason>,
}

/// 平台驱动后端 trait。
pub trait DriverBackend: Send + Sync {
    fn kind(&self) -> DriverKind;
    fn name(&self) -> &'static str;
    fn is_signed(&self) -> bool;
    fn is_available(&self) -> bool;
    fn input_backend(&self) -> Arc<dyn InputBackend>;
}

/// 是否存在可用的真实驱动实现。默认桩构建永远不可用。
pub fn driver_available(kind: DriverKind) -> bool {
    matches!(kind, DriverKind::Standard)
}

/// 根据签名与权限条件选择驱动。
pub fn select_driver(kind: DriverKind, signed: bool, elevated: bool) -> DriverSelection {
    if kind == DriverKind::Standard {
        return DriverSelection {
            kind,
            name: "standard",
            fallback: false,
            reason: None,
        };
    }
    let reason = if !signed {
        Some(FallbackReason::Unsigned)
    } else if !elevated {
        Some(FallbackReason::NotElevated)
    } else if !driver_available(kind) {
        Some(FallbackReason::Unavailable)
    } else {
        None
    };
    match reason {
        Some(reason) => DriverSelection {
            kind: DriverKind::Standard,
            name: "standard",
            fallback: true,
            reason: Some(reason),
        },
        None => DriverSelection {
            kind,
            name: match kind {
                DriverKind::Interception => "interception",
                DriverKind::Kmhid => "kmhid",
                DriverKind::Ghub => "ghub",
                DriverKind::Standard => "standard",
            },
            fallback: false,
            reason: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{select_driver, DriverKind, FallbackReason};

    #[test]
    fn standard_driver_is_selected_without_conditions() {
        let selection = select_driver(DriverKind::Standard, false, false);
        assert_eq!(selection.kind, DriverKind::Standard);
        assert!(!selection.fallback);
        assert_eq!(selection.reason, None);
    }

    #[test]
    fn unsigned_driver_falls_back_to_standard() {
        let selection = select_driver(DriverKind::Interception, false, true);
        assert_eq!(selection.kind, DriverKind::Standard);
        assert!(selection.fallback);
        assert_eq!(selection.reason, Some(FallbackReason::Unsigned));
    }

    #[test]
    fn non_elevated_driver_falls_back_to_standard() {
        let selection = select_driver(DriverKind::Ghub, true, false);
        assert!(selection.fallback);
        assert_eq!(selection.reason, Some(FallbackReason::NotElevated));
    }

    #[test]
    fn signed_driver_without_stub_implementation_falls_back() {
        let selection = select_driver(DriverKind::Kmhid, true, true);
        assert!(selection.fallback);
        assert_eq!(selection.reason, Some(FallbackReason::Unavailable));
    }
}
