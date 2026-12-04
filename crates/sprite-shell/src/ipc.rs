//! sprite-shell 与主程序之间的版本化 IPC 客户端。
//!
//! 本仓库用内存传输模拟本地管道；真实命名管道在平台层接入。

use anhei_miaomiao_platform::overlay::{
    hello, IpcCodec, IpcError, IpcKind, IpcMessage, IpcTransport, MemoryTransport,
};
use serde_json::{json, Value};

/// shell 侧 IPC 端点。
pub struct ShellIpc {
    transport: MemoryTransport,
    role: String,
}

impl ShellIpc {
    /// 创建端点。
    pub fn new(role: impl Into<String>) -> Self {
        Self {
            transport: MemoryTransport::new(),
            role: role.into(),
        }
    }

    /// 发送 hello 并返回发送的帧内容。
    pub fn connect(&self) -> Result<String, IpcError> {
        let message = hello(&self.role);
        let frame = IpcCodec::encode(&message)?;
        self.transport.send(&message)?;
        Ok(frame)
    }

    /// 发送按键事件。
    pub fn send_key(&self, key: &str) -> Result<(), IpcError> {
        self.transport
            .send(&IpcMessage::new(IpcKind::KeyDispatch, json!({"key": key})))
    }

    /// 接收下一条当前版本消息；旧版本返回 `Ok(None)`。
    pub fn recv(&self) -> Result<Option<IpcMessage>, IpcError> {
        self.transport.recv()
    }

    /// 注入原始帧（测试旧版本兼容）。
    pub fn inject(&self, frame: &str) {
        self.transport.push_raw(frame);
    }

    /// 角色。
    pub fn role(&self) -> &str {
        &self.role
    }
}

/// 构造脚本宿主消息。
pub fn script_host_message(script: &str) -> IpcMessage {
    IpcMessage::new(IpcKind::ScriptHost, json!({"script": script}))
}

/// 解析消息负载中的字符串字段。
pub fn payload_str(message: &IpcMessage, key: &str) -> Option<String> {
    message.payload.get(key).and_then(Value::as_str).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::{payload_str, script_host_message, ShellIpc};
    use anhei_miaomiao_platform::overlay::{IpcKind, IPC_PROTOCOL_VERSION};

    #[test]
    fn connect_emits_versioned_hello() {
        let ipc = ShellIpc::new("sprite-shell");
        let frame = ipc.connect().expect("connect");
        assert!(frame.contains(&format!("\"version\":{IPC_PROTOCOL_VERSION}")));
        let message = ipc.recv().expect("recv").expect("hello");
        assert_eq!(message.kind, IpcKind::Hello);
        assert_eq!(payload_str(&message, "role").as_deref(), Some("sprite-shell"));
    }

    #[test]
    fn old_frame_is_ignored_then_current_key_is_delivered() {
        let ipc = ShellIpc::new("sprite-shell");
        ipc.inject("{\"version\":0,\"kind\":\"keyDispatch\",\"payload\":{\"key\":\"F1\"}}");
        ipc.send_key("F9").expect("send");
        assert_eq!(ipc.recv().expect("old"), None);
        let message = ipc.recv().expect("current").expect("key");
        assert_eq!(message.kind, IpcKind::KeyDispatch);
        assert_eq!(payload_str(&message, "key").as_deref(), Some("F9"));
    }

    #[test]
    fn script_host_message_keeps_script_name() {
        let message = script_host_message("daily.lua");
        assert_eq!(message.kind, IpcKind::ScriptHost);
        assert_eq!(payload_str(&message, "script").as_deref(), Some("daily.lua"));
    }
}
