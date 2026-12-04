//! 系统通知通道：只生成系统原生通知，不包含任何推送服务或网络通道。
//!
//! 历史实现对微信/APP 推送的依赖已移除；此处仅保留系统通知的格式化与通道标识。

/// 通知通道标识，恒为 `system`。
pub fn channel() -> &'static str {
    "system"
}

/// 一条系统通知。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemNotification {
    pub title: String,
    pub body: String,
}

impl SystemNotification {
    /// 构造。
    pub fn new(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
        }
    }

    /// 渲染成单行文本（供 CLI 输出与日志）。
    pub fn render(&self) -> String {
        format!("[{}] {}: {}", channel(), self.title, self.body)
    }
}

/// 工作流失败通知（本地保留）。
#[allow(dead_code)] // 运行器后续接入时使用；当前 bin 只演示就绪通知。
pub fn workflow_failure(workflow_id: &str, reason: &str) -> SystemNotification {
    SystemNotification::new(
        "工作流运行失败",
        format!("工作流 {workflow_id} 已停止：{reason}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_is_system_only() {
        assert_eq!(channel(), "system");
    }

    #[test]
    fn render_contains_channel_and_body() {
        let notification = SystemNotification::new("标题", "正文");
        let text = notification.render();
        assert!(text.starts_with("[system]"));
        assert!(text.contains("正文"));
    }

    #[test]
    fn workflow_failure_mentions_id_and_reason() {
        let notification = workflow_failure("wf-1", "视觉超时");
        assert!(notification.body.contains("wf-1"));
        assert!(notification.body.contains("视觉超时"));
    }
}
