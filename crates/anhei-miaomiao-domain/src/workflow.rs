//! 工作流中间表示（IR）。

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::SCHEMA_VERSION;

/// 节点类型。未知类型容错为 `Unknown`，便于加载未来版本的数据。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NodeKind {
    Timer,
    VisionFindText,
    VisionFindImage,
    VisionReadSlotGrid,
    AiJudge,
    Notify,
    Condition,
    Loop,
    Stop,
    Delay,
    TimerStart,
    TimerStop,
    TextTemplate,
    TextToNumber,
    TextInput,
    #[default]
    Unknown,
}

impl<'de> Deserialize<'de> for NodeKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        Ok(match name.as_str() {
            "timer" => Self::Timer,
            "visionFindText" => Self::VisionFindText,
            "visionFindImage" => Self::VisionFindImage,
            "visionReadSlotGrid" => Self::VisionReadSlotGrid,
            "aiJudge" => Self::AiJudge,
            "notify" => Self::Notify,
            "condition" => Self::Condition,
            "loop" => Self::Loop,
            "stop" => Self::Stop,
            "delay" => Self::Delay,
            "timerStart" => Self::TimerStart,
            "timerStop" => Self::TimerStop,
            "textTemplate" => Self::TextTemplate,
            "textToNumber" => Self::TextToNumber,
            "textInput" => Self::TextInput,
            _ => Self::Unknown,
        })
    }
}

/// 工作流节点。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkflowNode {
    pub id: String,
    pub kind: NodeKind,
    pub name: String,
    pub config: Value,
    pub timeout_ms: u64,
}

/// 节点之间的有向边。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkflowEdge {
    pub from: String,
    pub to: String,
    /// 条件/循环节点的输出端口：`true` / `false` / `body` / `exit`。
    pub from_port: String,
    /// 目标节点输入端口，默认 `in`。
    pub to_port: String,
    /// 是否为回边（自由回边终态，复刻原版 1.7.0）。
    #[serde(default)]
    pub back_edge: bool,
    /// 回边最多经过次数；0 表示不限（需要配合运行步数上限兜底）。
    #[serde(default)]
    pub max_retries: u64,
}

/// 工作流 IR 根对象。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkflowIR {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub nodes: Vec<WorkflowNode>,
    pub edges: Vec<WorkflowEdge>,
    pub dry_run_default: bool,
}

impl Default for WorkflowIR {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            id: String::new(),
            name: String::new(),
            nodes: Vec::new(),
            edges: Vec::new(),
            dry_run_default: false,
        }
    }
}
