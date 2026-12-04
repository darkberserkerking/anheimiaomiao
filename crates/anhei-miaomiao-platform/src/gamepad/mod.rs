//! 手柄与驱动适配层：全部为桩实现，真实硬件分支按 feature 门控。

pub mod diagnostic;
pub mod hidhide;
pub mod topology;
pub mod virtual_pad;

pub use diagnostic::{current_report, run_diagnostics, DiagnosticReport};
pub use topology::{enumerate, GamepadInfo, GamepadTopology};
pub use virtual_pad::VirtualPadState;

/// 是否具备真实硬件能力；默认构建恒为 false。
pub fn hardware_available() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_is_never_claimed_in_default_build() {
        assert!(!hardware_available());
        assert!(current_report().diagnosis_only());
    }
}
