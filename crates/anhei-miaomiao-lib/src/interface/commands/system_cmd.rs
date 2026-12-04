//! 系统命令：原生通知、纯本地更新信息与首次启动合规声明。
//!
//! 不包含任何联网更新检查、对时或埋点上报。

use serde::{Deserialize, Serialize};

use crate::interface::commands::CommandResult;
use crate::interface::events::{Emitter, EVENT_NOTIFICATION};

/// 本地更新信息（纯展示，不联网）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    /// 是否自动联网检查更新；本项目恒为 false。
    pub auto_check: bool,
    /// 是否允许用户手动选择本地安装包。
    pub manual_install: bool,
    /// 版本号（编译期常量）。
    pub version: String,
    /// 安装包目录提示。
    pub note: String,
}

/// 本地更新信息。
pub fn update_info() -> UpdateInfo {
    UpdateInfo {
        auto_check: false,
        manual_install: true,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        note: "程序不联网检查更新；如需升级请手动选择本地安装包".to_owned(),
    }
}

/// 首次启动合规声明。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComplianceNotice {
    pub first_run: bool,
    pub title: String,
    pub body: String,
}

/// 合规声明文本（与 `docs/COMPLIANCE.md` 保持一致）。
pub const COMPLIANCE_BODY: &str = "本工具完全离线运行，不联网、不采集数据、不提供任何交易或社区功能。\
自动化操作可能违反游戏服务条款，使用风险由使用者自行承担。";

/// 取得合规声明。
pub fn compliance_notice() -> ComplianceNotice {
    ComplianceNotice {
        first_run: true,
        title: "使用前须知".to_owned(),
        body: COMPLIANCE_BODY.to_owned(),
    }
}

/// 发送系统通知：只走本地事件总线，`channel` 恒为 `system`。
pub fn send_system_notification(
    emitter: &dyn Emitter,
    title: &str,
    body: &str,
) -> CommandResult<NotificationPayload> {
    let payload = NotificationPayload {
        channel: "system".to_owned(),
        title: title.to_owned(),
        body: body.to_owned(),
    };
    emitter.emit(
        EVENT_NOTIFICATION,
        serde_json::json!({
            "channel": payload.channel,
            "title": payload.title,
            "content": payload.body,
        }),
    );
    CommandResult::ok(payload)
}

/// 通知负载。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationPayload {
    pub channel: String,
    pub title: String,
    pub body: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::events::RecordingEmitter;

    #[test]
    fn update_never_checks_network_automatically() {
        let info = update_info();
        assert!(!info.auto_check);
        assert!(info.manual_install);
        assert!(!info.note.is_empty());
    }

    #[test]
    fn notification_uses_system_channel_only() {
        let emitter = RecordingEmitter::default();
        let result = send_system_notification(&emitter, "标题", "正文");
        assert_eq!(result.code, crate::interface::commands::CODE_OK);
        assert_eq!(result.data.channel, "system");
        let events = emitter.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].name, EVENT_NOTIFICATION);
        assert_eq!(events[0].payload["channel"], "system");
        assert_eq!(events[0].payload["content"], "正文");
    }

    #[test]
    fn compliance_notice_mentions_offline_and_risk() {
        let notice = compliance_notice();
        assert!(notice.first_run);
        assert!(notice.body.contains("离线"));
        assert!(notice.body.contains("风险"));
        assert_eq!(notice.body, COMPLIANCE_BODY);
    }
}
