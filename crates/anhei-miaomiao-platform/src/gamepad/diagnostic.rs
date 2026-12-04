//! 手柄诊断：汇总拓扑、驱动、HidHide 与虚拟手柄状态，给出降级提示。

use serde::{Deserialize, Serialize};

use super::{hidhide, topology, virtual_pad};
use super::topology::GamepadTopology;
use super::virtual_pad::VirtualPadState;

/// 诊断报告。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticReport {
    pub pad_count: usize,
    pub driver_available: bool,
    pub hidhide_enabled: bool,
    pub virtual_pad: VirtualPadState,
    pub warnings: Vec<String>,
}

impl DiagnosticReport {
    /// 是否处于“仅诊断”降级模式。
    pub fn diagnosis_only(&self) -> bool {
        !self.driver_available
    }
}

/// 执行一次诊断。
pub fn run_diagnostics(topology: &GamepadTopology) -> DiagnosticReport {
    let mut warnings = Vec::new();
    if !topology.driver_available {
        warnings.push("驱动后端不可用：当前仅提供诊断，输入将使用前台 Standard 后端".to_owned());
    }
    if topology.connected_count() == 0 {
        warnings.push("未检测到已连接手柄".to_owned());
    }
    if !hidhide::is_enabled() {
        warnings.push("HidHide 未启用：实体手柄不会被对游戏隐藏".to_owned());
    }
    if !virtual_pad::state().installed {
        warnings.push("虚拟手柄未安装：无法向游戏暴露虚拟设备".to_owned());
    }
    DiagnosticReport {
        pad_count: topology.connected_count(),
        driver_available: topology.driver_available,
        hidhide_enabled: hidhide::is_enabled(),
        virtual_pad: virtual_pad::state(),
        warnings,
    }
}

/// 采集当前环境的诊断报告。
pub fn current_report() -> DiagnosticReport {
    run_diagnostics(&topology::enumerate())
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::topology::GamepadInfo;

    fn pad(id: &str) -> GamepadInfo {
        GamepadInfo {
            id: id.to_owned(),
            name: id.to_owned(),
            vendor_id: 1,
            product_id: 2,
            connected: true,
            xinput: true,
        }
    }

    #[test]
    fn no_driver_environment_is_diagnosis_only_and_does_not_panic() {
        let report = current_report();
        assert!(report.diagnosis_only());
        assert_eq!(report.pad_count, 0);
        assert!(!report.warnings.is_empty());
    }

    #[test]
    fn connected_pad_is_counted_and_warnings_shrink() {
        let topology = topology::topology_from(vec![pad("a")], false);
        let report = run_diagnostics(&topology);
        assert_eq!(report.pad_count, 1);
        assert!(!report
            .warnings
            .iter()
            .any(|warning| warning.contains("未检测到已连接手柄")));
        assert!(report.diagnosis_only());
    }
}
