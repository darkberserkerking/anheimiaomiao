//! 视觉配置领域定义。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// 本地视觉识别配置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct VisionConfig {
    pub enabled: bool,
    pub find_text_timeout_ms: u64,
    pub match_threshold: f32,
    pub template_dir: PathBuf,
    pub read_slot_grid_interval_ms: u64,
}

/// 一次文字查找的目标描述。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct VisionTarget {
    pub text: String,
    pub confidence_min: f32,
}
