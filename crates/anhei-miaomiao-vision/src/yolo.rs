//! 目标检测 trait 与桩。MNN 运行时仅保留 feature 位。

use std::time::Duration;

use crate::backend_trait::{CapturedFrame, Found, Region};

/// 目标检测 trait。
pub trait DetectionEngine: Send + Sync {
    fn detect(&self, frame: &CapturedFrame, region: Region, timeout: Duration) -> Vec<Found>;
}

/// 本地检测配置。模型文件随发行包分发，不进入单测。
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct YoloConfig {
    pub model_name: String,
    pub confidence_threshold: f32,
    pub input_size: u32,
}

/// 返回注入检测框的桩实现。
#[derive(Debug, Clone, Default)]
pub struct StubDetection {
    pub detections: Vec<Found>,
}

impl DetectionEngine for StubDetection {
    fn detect(&self, _frame: &CapturedFrame, _region: Region, _timeout: Duration) -> Vec<Found> {
        self.detections.clone()
    }
}

/// 是否编译了 MNN feature 位；真实链接在后续阶段实现。
pub fn mnn_feature_enabled() -> bool {
    cfg!(feature = "mnn")
}
