//! F9 技能基准校准状态机：默认/属性面板/手动/手动+属性面板四种模式。

use serde::{Deserialize, Serialize};

/// 校准快捷键。
pub const SKILL_CALIBRATION_BINDING: &str = "F9";

/// 校准模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CalibrationMode {
    /// 使用方案默认值，无需采样。
    #[default]
    Default,
    /// 读取属性面板时间。
    AttributePanel,
    /// 手动录入采样。
    Manual,
    /// 手动录入并参考属性面板。
    ManualAttributePanel,
}

/// 校准状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalibrationState {
    /// 尚未开始。
    Idle,
    /// 采样中。
    Sampling,
    /// 校准完成并得到基准毫秒数。
    Ready { baseline_ms: u64 },
    /// 采样不足，校准失败。
    Failed(String),
}

/// 校准状态机。
#[derive(Debug, Clone)]
pub struct Calibration {
    mode: CalibrationMode,
    default_baseline_ms: u64,
    min_samples: usize,
    samples: Vec<u64>,
    state: CalibrationState,
}

impl Default for Calibration {
    fn default() -> Self {
        Self::new(CalibrationMode::Default, 800)
    }
}

impl Calibration {
    /// 创建校准状态机；`default_baseline_ms` 取自方案的 `readyBaseline`。
    pub fn new(mode: CalibrationMode, default_baseline_ms: u64) -> Self {
        Self {
            mode,
            default_baseline_ms,
            min_samples: 2,
            samples: Vec::new(),
            state: CalibrationState::Idle,
        }
    }

    /// 当前模式。
    pub fn mode(&self) -> CalibrationMode {
        self.mode
    }

    /// 当前状态。
    pub fn state(&self) -> &CalibrationState {
        &self.state
    }

    /// 已采集样本。
    pub fn samples(&self) -> &[u64] {
        &self.samples
    }

    /// 开始一次校准。
    pub fn begin(&mut self, mode: CalibrationMode) {
        self.mode = mode;
        self.samples.clear();
        self.state = if mode == CalibrationMode::Default {
            CalibrationState::Ready {
                baseline_ms: self.default_baseline_ms,
            }
        } else {
            CalibrationState::Sampling
        };
    }

    /// 录入一次采样；默认模式不记录。
    pub fn sample(&mut self, duration_ms: u64) {
        if self.state != CalibrationState::Sampling {
            return;
        }
        self.samples.push(duration_ms);
    }

    /// 结束校准并结算基准值。
    pub fn finish(&mut self) -> CalibrationState {
        if matches!(self.state, CalibrationState::Ready { .. }) {
            return self.state.clone();
        }
        if self.samples.len() < self.min_samples {
            self.state = CalibrationState::Failed("画面采样不足".to_owned());
        } else {
            let mut sorted = self.samples.clone();
            sorted.sort_unstable();
            let baseline_ms = sorted[sorted.len() / 2];
            self.state = CalibrationState::Ready { baseline_ms };
        }
        self.state.clone()
    }

    /// 复位到空闲状态。
    pub fn reset(&mut self) {
        self.samples.clear();
        self.state = CalibrationState::Idle;
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Calibration, CalibrationMode, CalibrationState, SKILL_CALIBRATION_BINDING,
    };

    #[test]
    fn f9_binding_is_stable() {
        assert_eq!(SKILL_CALIBRATION_BINDING, "F9");
        assert_eq!(CalibrationMode::default(), CalibrationMode::Default);
    }

    #[test]
    fn default_mode_uses_scheme_ready_baseline_without_samples() {
        let mut calibration = Calibration::new(CalibrationMode::Default, 640);
        calibration.begin(CalibrationMode::Default);
        calibration.sample(999);
        assert_eq!(
            calibration.finish(),
            CalibrationState::Ready { baseline_ms: 640 }
        );
        assert!(calibration.samples().is_empty());
    }

    #[test]
    fn manual_mode_uses_median_sample() {
        let mut calibration = Calibration::new(CalibrationMode::Default, 640);
        calibration.begin(CalibrationMode::Manual);
        assert_eq!(calibration.state(), &CalibrationState::Sampling);
        calibration.sample(700);
        calibration.sample(900);
        calibration.sample(800);
        assert_eq!(
            calibration.finish(),
            CalibrationState::Ready { baseline_ms: 800 }
        );
    }

    #[test]
    fn insufficient_samples_report_failure() {
        let mut calibration = Calibration::new(CalibrationMode::Default, 640);
        calibration.begin(CalibrationMode::AttributePanel);
        calibration.sample(700);
        assert_eq!(
            calibration.finish(),
            CalibrationState::Failed("画面采样不足".to_owned())
        );
        calibration.reset();
        assert_eq!(calibration.state(), &CalibrationState::Idle);
    }

    #[test]
    fn manual_attribute_panel_mode_accepts_samples() {
        let mut calibration = Calibration::new(CalibrationMode::Default, 640);
        calibration.begin(CalibrationMode::ManualAttributePanel);
        calibration.sample(500);
        calibration.sample(600);
        assert_eq!(
            calibration.finish(),
            CalibrationState::Ready { baseline_ms: 600 }
        );
    }
}
