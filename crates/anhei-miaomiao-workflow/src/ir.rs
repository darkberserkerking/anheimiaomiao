//! 工作流 IR 校验与配置读取辅助。

use anhei_miaomiao_domain::workflow::{NodeKind, WorkflowIR, WorkflowNode};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fmt;

pub use anhei_miaomiao_domain::workflow::{
    NodeKind as WorkflowNodeKind, WorkflowEdge, WorkflowNode as IrNode,
};

/// IR 校验错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrError {
    pub node_id: String,
    pub message: String,
}

impl IrError {
    fn new(node_id: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            node_id: node_id.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for IrError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "节点 {}: {}", self.node_id, self.message)
    }
}

impl std::error::Error for IrError {}

/// 校验 IR：ID 唯一、边端点存在、AI 选项 2~8、未知节点拒绝。
pub fn validate(ir: &WorkflowIR) -> Result<(), IrError> {
    let mut ids = BTreeSet::new();
    for node in &ir.nodes {
        if node.id.trim().is_empty() {
            return Err(IrError::new("", "节点 ID 不得为空"));
        }
        if !ids.insert(node.id.as_str()) {
            return Err(IrError::new(&node.id, "节点 ID 重复"));
        }
        match node.kind {
            NodeKind::Unknown => {
                return Err(IrError::new(&node.id, "未知节点类型，拒绝执行"));
            }
            NodeKind::AiJudge => {
                let choices = config_strings(node, "choices");
                if choices.len() < 2 || choices.len() > 8 {
                    return Err(IrError::new(
                        &node.id,
                        format!("选项须 2~8 个，实际 {} 个", choices.len()),
                    ));
                }
            }
            NodeKind::Loop if config_u64(node, "iterations").unwrap_or(1) == 0 => {
                return Err(IrError::new(&node.id, "循环次数必须大于 0"));
            }
            _ => {}
        }
    }
    for edge in &ir.edges {
        if !ids.contains(edge.from.as_str()) {
            return Err(IrError::new(&edge.from, "边的起点不存在"));
        }
        if !ids.contains(edge.to.as_str()) {
            return Err(IrError::new(&edge.to, "边的终点不存在"));
        }
    }
    Ok(())
}

/// 读取字符串配置。
pub fn config_string(node: &WorkflowNode, key: &str) -> Option<String> {
    node.config.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// 读取整数配置。
pub fn config_u64(node: &WorkflowNode, key: &str) -> Option<u64> {
    node.config.get(key).and_then(Value::as_u64)
}

/// 读取字符串数组配置。
pub fn config_strings(node: &WorkflowNode, key: &str) -> Vec<String> {
    node.config
        .get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// 读取区域配置 `{x,y,width,height}`。
pub fn config_region(node: &WorkflowNode) -> anhei_miaomiao_vision::Region {
    let region = node.config.get("region").unwrap_or(&Value::Null);
    anhei_miaomiao_vision::Region {
        x: region.get("x").and_then(Value::as_u64).unwrap_or(0) as u32,
        y: region.get("y").and_then(Value::as_u64).unwrap_or(0) as u32,
        width: region.get("width").and_then(Value::as_u64).unwrap_or(1280) as u32,
        height: region.get("height").and_then(Value::as_u64).unwrap_or(800) as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::{validate, WorkflowEdge, WorkflowIR, WorkflowNode, WorkflowNodeKind};
    use serde_json::json;

    fn node(id: &str, kind: WorkflowNodeKind, config: serde_json::Value) -> WorkflowNode {
        WorkflowNode {
            id: id.to_owned(),
            kind,
            name: id.to_owned(),
            config,
            timeout_ms: 100,
        }
    }

    #[test]
    fn valid_chain_passes() {
        let ir = WorkflowIR {
            nodes: vec![
                node("n1", WorkflowNodeKind::Timer, json!({"intervalMs": 1})),
                node("n2", WorkflowNodeKind::Stop, json!({})),
            ],
            edges: vec![WorkflowEdge {
                from: "n1".to_owned(),
                to: "n2".to_owned(),
                from_port: String::new(),
                to_port: String::new(),
                            back_edge: false,
                max_retries: 0,
            }],
            ..WorkflowIR::default()
        };
        assert!(validate(&ir).is_ok());
    }

    #[test]
    fn ai_choice_count_must_be_two_to_eight() {
        let ir = WorkflowIR {
            nodes: vec![node(
                "ai",
                WorkflowNodeKind::AiJudge,
                json!({"choices": ["a","b","c","d","e","f","g","h","i"]}),
            )],
            ..WorkflowIR::default()
        };
        let error = validate(&ir).expect_err("invalid");
        assert_eq!(error.node_id, "ai");
        assert!(error.message.contains("选项须 2~8"));
    }

    #[test]
    fn dangling_edge_is_rejected() {
        let ir = WorkflowIR {
            nodes: vec![node("n1", WorkflowNodeKind::Stop, json!({}))],
            edges: vec![WorkflowEdge {
                from: "n1".to_owned(),
                to: "missing".to_owned(),
                from_port: String::new(),
                to_port: String::new(),
                            back_edge: false,
                max_retries: 0,
            }],
            ..WorkflowIR::default()
        };
        assert!(validate(&ir).is_err());
    }
}
