//! 工作流状态卡（复刻原版 1.4.0「工作流状态卡」）。
//!
//! 工作流运行时在游戏内 HUD 显示：工作流名称、当前执行节点、运行状态；
//! 被更高优先级 HUD（原版为巅峰盘）占用时让位，结束后恢复。
//! 纯逻辑负责解析与「显示/隐藏/让位」决策，渲染交给 `overlay_d3d::draw_hud`。

use serde_json::Value;

/// 工作流运行状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkflowRunState {
    Running,
    Paused,
    Completed,
    Failed,
    Stopped,
}

impl WorkflowRunState {
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "running" | "run" => Some(Self::Running),
            "paused" | "pause" => Some(Self::Paused),
            "completed" | "done" | "finished" => Some(Self::Completed),
            "failed" | "error" => Some(Self::Failed),
            "stopped" | "stop" | "idle" => Some(Self::Stopped),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Running => "运行中",
            Self::Paused => "已暂停",
            Self::Completed => "已完成",
            Self::Failed => "已失败",
            Self::Stopped => "已停止",
        }
    }

    /// 运行中/暂停需要继续显示状态卡；终态隐藏。
    pub fn shows_card(self) -> bool {
        matches!(self, Self::Running | Self::Paused)
    }
}

/// 状态卡内容。
#[derive(Debug, Clone, PartialEq)]
pub struct WorkflowCard {
    pub workflow: String,
    pub node: String,
    pub state: WorkflowRunState,
    pub progress: Option<f32>,
}

impl WorkflowCard {
    /// 从 JSON 解析：`{workflow, node?, status, progress?}`。
    pub fn from_value(value: &Value) -> Result<Self, String> {
        let workflow: String = value
            .get("workflow")
            .and_then(|item| item.as_str())
            .map(str::trim)
            .unwrap_or("")
            .chars()
            .take(80)
            .collect();
        if workflow.is_empty() {
            return Err("workflow 不能为空".to_owned());
        }
        let node: String = value
            .get("node")
            .and_then(|item| item.as_str())
            .unwrap_or("")
            .chars()
            .take(80)
            .collect();
        let status = value
            .get("status")
            .and_then(|item| item.as_str())
            .unwrap_or("running");
        let state = WorkflowRunState::parse(status)
            .ok_or_else(|| format!("status 不支持：{status}"))?;
        let progress = value
            .get("progress")
            .and_then(|item| item.as_f64())
            .map(|value| (value as f32).clamp(0.0, 1.0));
        Ok(Self {
            workflow,
            node,
            state,
            progress,
        })
    }

    /// HUD 主标题。
    pub fn title(&self) -> String {
        format!("工作流 · {}", self.workflow)
    }

    /// HUD 副标题。
    pub fn detail(&self) -> String {
        if self.node.is_empty() {
            self.state.label().to_owned()
        } else {
            format!("节点：{} · {}", self.node, self.state.label())
        }
    }
}

/// 状态卡是否应显示：终态隐藏；被高优先级 HUD 占用时让位。
pub fn should_show(card: &WorkflowCard, yielded: bool) -> bool {
    card.state.shows_card() && !yielded
}

#[cfg(test)]
mod tests {
    use super::{should_show, WorkflowCard, WorkflowRunState};
    use serde_json::json;

    #[test]
    fn parses_card_and_state_aliases() {
        let card = WorkflowCard::from_value(&json!({
            "workflow": "刷图流",
            "node": "grid",
            "status": "Running",
            "progress": 1.4
        }))
        .expect("parse");
        assert_eq!(card.workflow, "刷图流");
        assert_eq!(card.state, WorkflowRunState::Running);
        assert_eq!(card.progress, Some(1.0));
        assert_eq!(WorkflowRunState::parse("done"), Some(WorkflowRunState::Completed));
        assert_eq!(WorkflowRunState::parse("unknown"), None);
    }

    #[test]
    fn rejects_empty_workflow_and_bad_status() {
        assert!(WorkflowCard::from_value(&json!({"workflow": " ", "status": "running"})).is_err());
        assert!(WorkflowCard::from_value(&json!({"workflow": "x", "status": "??"})).is_err());
    }

    #[test]
    fn terminal_states_hide_card() {
        let mut card = WorkflowCard::from_value(&json!({"workflow": "a", "status": "running"}))
            .expect("parse");
        assert!(should_show(&card, false));
        card.state = WorkflowRunState::Paused;
        assert!(should_show(&card, false));
        card.state = WorkflowRunState::Completed;
        assert!(!should_show(&card, false));
        card.state = WorkflowRunState::Failed;
        assert!(!should_show(&card, false));
    }

    #[test]
    fn yielded_card_never_shows_and_recovers() {
        let card = WorkflowCard::from_value(&json!({"workflow": "a", "node": "n1", "status": "running"}))
            .expect("parse");
        assert!(!should_show(&card, true));
        assert!(should_show(&card, false));
    }

    #[test]
    fn title_and_detail_include_node_and_state() {
        let card = WorkflowCard::from_value(&json!({
            "workflow": "刷图流",
            "node": "visionFindText",
            "status": "paused"
        }))
        .expect("parse");
        assert_eq!(card.title(), "工作流 · 刷图流");
        assert!(card.detail().contains("visionFindText"));
        assert!(card.detail().contains("已暂停"));
        let bare = WorkflowCard::from_value(&json!({"workflow": "x", "status": "running"}))
            .expect("parse");
        assert_eq!(bare.detail(), "运行中");
    }
}
