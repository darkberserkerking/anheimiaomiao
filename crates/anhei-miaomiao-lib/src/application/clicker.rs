//! 鼠标连点器：纯本地节拍计算，实际点击交给注入的输入后端。
//!
//! 不直接调用系统 API；上层用 `InputBackend` 执行，测试用 `MockBackend` 断言。

use serde::{Deserialize, Serialize};

/// 连点配置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClickerConfig {
    /// 每次点击的间隔（毫秒），最小 10ms，避免把系统打满。
    pub interval_ms: u64,
    /// 计划点击次数；0 表示“直到手动停止”。
    pub clicks: u32,
    /// 鼠标键：left / right / middle。
    pub button: String,
}

impl Default for ClickerConfig {
    fn default() -> Self {
        Self {
            interval_ms: 100,
            clicks: 10,
            button: "left".to_owned(),
        }
    }
}

/// 配置错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClickerError {
    IntervalTooSmall(u64),
    UnknownButton(String),
    TooManyClicks(u32),
}

impl std::fmt::Display for ClickerError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClickerError::IntervalTooSmall(value) => {
                write!(formatter, "间隔不得小于 10ms，当前 {value}ms")
            }
            ClickerError::UnknownButton(name) => write!(formatter, "未知鼠标键: {name}"),
            ClickerError::TooManyClicks(value) => {
                write!(formatter, "单击次数上限为 100000，当前 {value}")
            }
        }
    }
}

impl std::error::Error for ClickerError {}

impl ClickerConfig {
    /// 校验配置。
    pub fn validate(&self) -> Result<(), ClickerError> {
        if self.interval_ms < 10 {
            return Err(ClickerError::IntervalTooSmall(self.interval_ms));
        }
        if !matches!(self.button.as_str(), "left" | "right" | "middle") {
            return Err(ClickerError::UnknownButton(self.button.clone()));
        }
        if self.clicks > 100_000 {
            return Err(ClickerError::TooManyClicks(self.clicks));
        }
        Ok(())
    }

    /// 计划点击时刻（相对起点毫秒）。
    pub fn schedule(&self) -> Result<Vec<u64>, ClickerError> {
        self.validate()?;
        if self.clicks == 0 {
            return Ok(Vec::new());
        }
        Ok((0..self.clicks)
            .map(|index| u64::from(index) * self.interval_ms)
            .collect())
    }

    /// 单次运行的总时长。
    pub fn total_ms(&self) -> Result<u64, ClickerError> {
        self.validate()?;
        if self.clicks == 0 {
            return Ok(0);
        }
        Ok(u64::from(self.clicks - 1) * self.interval_ms)
    }
}

/// 连点器运行状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClickerState {
    pub running: bool,
    pub done: u32,
}

impl ClickerState {
    /// 开始。
    pub fn start(&mut self) {
        self.running = true;
        self.done = 0;
    }

    /// 记录一次点击；达到计划数自动停止。
    pub fn tick(&mut self, config: &ClickerConfig) {
        if !self.running {
            return;
        }
        self.done += 1;
        if config.clicks > 0 && self.done >= config.clicks {
            self.running = false;
        }
    }

    /// 停止。
    pub fn stop(&mut self) {
        self.running = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_valid() {
        assert!(ClickerConfig::default().validate().is_ok());
    }

    #[test]
    fn interval_below_ten_ms_is_rejected() {
        let config = ClickerConfig {
            interval_ms: 5,
            ..ClickerConfig::default()
        };
        assert_eq!(config.validate(), Err(ClickerError::IntervalTooSmall(5)));
    }

    #[test]
    fn unknown_button_is_rejected() {
        let config = ClickerConfig {
            button: "side".to_owned(),
            ..ClickerConfig::default()
        };
        assert_eq!(config.validate(), Err(ClickerError::UnknownButton("side".to_owned())));
    }

    #[test]
    fn schedule_has_expected_offsets() {
        let config = ClickerConfig {
            interval_ms: 50,
            clicks: 4,
            button: "left".to_owned(),
        };
        assert_eq!(config.schedule().expect("schedule"), vec![0, 50, 100, 150]);
        assert_eq!(config.total_ms().expect("total"), 150);
    }

    #[test]
    fn zero_clicks_means_manual_stop() {
        let config = ClickerConfig {
            clicks: 0,
            ..ClickerConfig::default()
        };
        assert!(config.schedule().expect("schedule").is_empty());
        assert_eq!(config.total_ms().expect("total"), 0);
    }

    #[test]
    fn state_auto_stops_at_planned_clicks() {
        let config = ClickerConfig {
            clicks: 2,
            ..ClickerConfig::default()
        };
        let mut state = ClickerState::default();
        state.start();
        state.tick(&config);
        assert!(state.running);
        state.tick(&config);
        assert!(!state.running);
        assert_eq!(state.done, 2);
    }

    #[test]
    fn tick_without_start_does_nothing() {
        let config = ClickerConfig::default();
        let mut state = ClickerState::default();
        state.tick(&config);
        assert_eq!(state.done, 0);
        assert!(!state.running);
    }
}
