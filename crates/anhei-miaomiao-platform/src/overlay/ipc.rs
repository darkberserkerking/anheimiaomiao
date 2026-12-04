//! 覆盖层 IPC：版本化消息编解码与内存传输。
//!
//! 真实管道/本地 socket 由平台外壳接入；本模块只定义可测协议，不访问网络。

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::fmt;
use std::sync::Mutex;

/// 当前协议版本。
pub const IPC_PROTOCOL_VERSION: u32 = 1;

/// 单帧最大字节数。
pub const IPC_MAX_FRAME_BYTES: usize = 64 * 1024;

/// 消息类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IpcKind {
    Hello,
    KeyDispatch,
    ScriptHost,
    OverlayState,
    Ping,
    Shutdown,
}

/// 版本化 IPC 消息。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpcMessage {
    pub version: u32,
    pub kind: IpcKind,
    pub payload: Value,
}

impl IpcMessage {
    /// 以当前版本构造消息。
    pub fn new(kind: IpcKind, payload: Value) -> Self {
        Self {
            version: IPC_PROTOCOL_VERSION,
            kind,
            payload,
        }
    }

    /// 构造指定版本，供兼容性测试使用。
    pub fn with_version(version: u32, kind: IpcKind, payload: Value) -> Self {
        Self {
            version,
            kind,
            payload,
        }
    }

    /// 是否为当前版本。
    pub fn is_current(&self) -> bool {
        self.version == IPC_PROTOCOL_VERSION
    }
}

/// IPC 错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpcError {
    EmptyFrame,
    FrameTooLarge { bytes: usize },
    Malformed(String),
    UnsupportedVersion(u32),
    MissingVersion,
}

impl fmt::Display for IpcError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyFrame => formatter.write_str("空 IPC 帧"),
            Self::FrameTooLarge { bytes } => {
                write!(formatter, "IPC 帧 {bytes} 字节超过上限 {IPC_MAX_FRAME_BYTES}")
            }
            Self::Malformed(reason) => write!(formatter, "IPC 帧格式错误：{reason}"),
            Self::UnsupportedVersion(version) => {
                write!(formatter, "不支持的 IPC 版本：{version}")
            }
            Self::MissingVersion => formatter.write_str("IPC 消息缺少版本号"),
        }
    }
}

impl std::error::Error for IpcError {}

/// 编解码器。
#[derive(Debug, Clone, Copy, Default)]
pub struct IpcCodec;

impl IpcCodec {
    /// 编码为单行 JSON。
    pub fn encode(message: &IpcMessage) -> Result<String, IpcError> {
        let text = serde_json::to_string(message)
            .map_err(|error| IpcError::Malformed(error.to_string()))?;
        if text.len() > IPC_MAX_FRAME_BYTES {
            return Err(IpcError::FrameTooLarge { bytes: text.len() });
        }
        Ok(text)
    }

    /// 解码单行 JSON；旧版本返回 `Ok(None)` 表示忽略。
    pub fn decode(line: &str) -> Result<Option<IpcMessage>, IpcError> {
        let line = line.trim();
        if line.is_empty() {
            return Err(IpcError::EmptyFrame);
        }
        if line.len() > IPC_MAX_FRAME_BYTES {
            return Err(IpcError::FrameTooLarge { bytes: line.len() });
        }
        let value: Value =
            serde_json::from_str(line).map_err(|error| IpcError::Malformed(error.to_string()))?;
        let version = value
            .get("version")
            .and_then(Value::as_u64)
            .ok_or(IpcError::MissingVersion)? as u32;
        if version < IPC_PROTOCOL_VERSION {
            return Ok(None);
        }
        if version > IPC_PROTOCOL_VERSION {
            return Err(IpcError::UnsupportedVersion(version));
        }
        serde_json::from_value(value)
            .map(Some)
            .map_err(|error| IpcError::Malformed(error.to_string()))
    }
}

/// 传输抽象：真实环境为命名管道/本地 socket，测试用内存队列。
pub trait IpcTransport: Send + Sync {
    fn send(&self, message: &IpcMessage) -> Result<(), IpcError>;
    fn recv(&self) -> Result<Option<IpcMessage>, IpcError>;
}

/// 内存传输，模拟本地管道。
#[derive(Debug, Default)]
pub struct MemoryTransport {
    queue: Mutex<VecDeque<String>>,
}

impl MemoryTransport {
    pub fn new() -> Self {
        Self::default()
    }

    /// 直接注入原始帧，便于测试旧版本。
    pub fn push_raw(&self, frame: &str) {
        self.queue
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push_back(frame.to_owned());
    }

    /// 待处理帧数。
    pub fn pending(&self) -> usize {
        self.queue.lock().unwrap_or_else(|error| error.into_inner()).len()
    }
}

impl IpcTransport for MemoryTransport {
    fn send(&self, message: &IpcMessage) -> Result<(), IpcError> {
        self.push_raw(&IpcCodec::encode(message)?);
        Ok(())
    }

    fn recv(&self) -> Result<Option<IpcMessage>, IpcError> {
        let frame = self
            .queue
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .pop_front();
        match frame {
            Some(frame) => IpcCodec::decode(&frame),
            None => Ok(None),
        }
    }
}

/// 构造 hello 消息。
pub fn hello(role: &str) -> IpcMessage {
    IpcMessage::new(IpcKind::Hello, json!({"role": role}))
}

#[cfg(test)]
mod tests {
    use super::{
        hello, IpcCodec, IpcError, IpcKind, IpcMessage, IpcTransport, MemoryTransport,
        IPC_PROTOCOL_VERSION,
    };
    use serde_json::json;

    #[test]
    fn ipc_roundtrip_keeps_version_and_payload() {
        let message = IpcMessage::new(IpcKind::KeyDispatch, json!({"key": "F9"}));
        let frame = IpcCodec::encode(&message).expect("encode");
        let decoded = IpcCodec::decode(&frame).expect("decode").expect("current");
        assert_eq!(decoded, message);
        assert_eq!(decoded.version, IPC_PROTOCOL_VERSION);
    }

    #[test]
    fn ipc_old_version_is_ignored() {
        let old = IpcMessage::with_version(0, IpcKind::Ping, json!({}));
        let frame = serde_json::to_string(&old).expect("json");
        assert_eq!(IpcCodec::decode(&frame), Ok(None));
    }

    #[test]
    fn ipc_future_version_is_rejected() {
        let future = IpcMessage::with_version(IPC_PROTOCOL_VERSION + 1, IpcKind::Ping, json!({}));
        let frame = serde_json::to_string(&future).expect("json");
        assert_eq!(
            IpcCodec::decode(&frame),
            Err(IpcError::UnsupportedVersion(IPC_PROTOCOL_VERSION + 1))
        );
    }

    #[test]
    fn ipc_missing_version_and_malformed_are_rejected() {
        assert_eq!(
            IpcCodec::decode("{\"kind\":\"ping\"}"),
            Err(IpcError::MissingVersion)
        );
        assert!(matches!(
            IpcCodec::decode("not-json"),
            Err(IpcError::Malformed(_))
        ));
        assert_eq!(IpcCodec::decode("  "), Err(IpcError::EmptyFrame));
    }

    #[test]
    fn ipc_oversized_frame_is_rejected() {
        let big = "x".repeat(super::IPC_MAX_FRAME_BYTES + 1);
        assert!(matches!(
            IpcCodec::decode(&big),
            Err(IpcError::FrameTooLarge { .. })
        ));
    }

    #[test]
    fn memory_transport_ignores_old_and_delivers_current() {
        let transport = MemoryTransport::new();
        transport.push_raw("{\"version\":0,\"kind\":\"ping\",\"payload\":{}}");
        transport.send(&hello("sprite-shell")).expect("send");
        assert_eq!(transport.pending(), 2);
        assert_eq!(transport.recv().expect("old"), None);
        let message = transport.recv().expect("current").expect("some");
        assert_eq!(message.kind, IpcKind::Hello);
        assert_eq!(message.payload["role"], "sprite-shell");
        assert_eq!(transport.recv().expect("empty"), None);
    }

    #[test]
    fn hello_uses_current_version() {
        assert_eq!(hello("main").version, IPC_PROTOCOL_VERSION);
    }
}
