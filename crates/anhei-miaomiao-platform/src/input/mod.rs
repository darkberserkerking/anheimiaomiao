//! 平台输入层：降级桩始终编译并参与测试；真实硬件分支按 §3.7 仅在有签名/管理员环境下接入。
//!
//! 本仓库不编译真实驱动实现，`driver_available()` 对驱动类型恒为 `false`，
//! 所有切换请求都会按条件降级到 Standard。

pub mod backend_trait;
pub mod ghub;
pub mod interception;
pub mod kmhid;
pub mod standard;

/// 真实驱动分支入口：仅在 Windows + `win-driver` feature 下可见。
///
/// 当前分支仍指向降级桩；有签名/管理员的构建环境可在此替换为原生驱动实现。
#[cfg(all(windows, feature = "win-driver"))]
pub mod native {
    pub use super::ghub::GhubDriver;
    pub use super::interception::InterceptionDriver;
    pub use super::kmhid::KmhidDriver;
}

pub use backend_trait::{
    driver_available, select_driver, DriverBackend, DriverKind, DriverSelection, FallbackReason,
};
pub use ghub::GhubDriver;
pub use interception::InterceptionDriver;
pub use kmhid::KmhidDriver;
pub use standard::StandardDriver;

#[cfg(test)]
mod tests {
    use super::{
        driver_available, DriverBackend, DriverKind, GhubDriver, InterceptionDriver, KmhidDriver,
    };

    #[test]
    fn driver_stubs_are_always_unavailable_and_unsigned() {
        let stubs: Vec<(&str, Box<dyn DriverBackend>)> = vec![
            ("interception", Box::new(InterceptionDriver::new())),
            ("kmhid", Box::new(KmhidDriver::new())),
            ("ghub", Box::new(GhubDriver::new())),
        ];
        for (name, driver) in stubs {
            assert_eq!(driver.name(), name);
            assert!(!driver.is_signed(), "{name} stub must not claim a signature");
            assert!(!driver.is_available(), "{name} stub must be unavailable");
            assert_eq!(driver.input_backend().name(), "mock");
        }
    }

    #[test]
    fn driver_availability_never_enables_hardware_backends() {
        assert!(driver_available(DriverKind::Standard));
        assert!(!driver_available(DriverKind::Interception));
        assert!(!driver_available(DriverKind::Kmhid));
        assert!(!driver_available(DriverKind::Ghub));
    }
}
