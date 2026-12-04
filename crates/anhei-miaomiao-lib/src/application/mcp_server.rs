//! 本地 MCP 回环：只绑定 127.0.0.1，标准库 TCP，无 HTTP 框架依赖。
//!
//! 写操作必须经过二次确认回调，并写入审计日志、广播 `mcp-tool-audit` 事件。

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::interface::events::{Emitter, EVENT_MCP_TOOL_AUDIT};

/// 唯一允许的绑定地址。
pub const LOOPBACK_ADDR: &str = "127.0.0.1";

const TOOLS_JSON: &str = include_str!("../../../../data/offline/mcp-tools.json");

/// 工具声明。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpTool {
    pub name: String,
    pub description: String,
    pub write: bool,
    pub result: String,
}

#[derive(Debug, Deserialize)]
struct ToolsFile {
    tools: Vec<McpTool>,
}

/// 解析内置工具清单。
pub fn default_tools() -> Vec<McpTool> {
    serde_json::from_str::<ToolsFile>(TOOLS_JSON)
        .map(|file| file.tools)
        .unwrap_or_default()
}

/// 审计条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpAuditEntry {
    pub seq: u64,
    /// 毫秒时间戳，同一进程内单调不减。
    pub at_ms: u64,
    pub tool: String,
    pub args: Value,
    pub confirmed: bool,
    pub result: String,
    pub confirmer: String,
}

/// 本机单用户场景的确认人标识。
pub const LOCAL_CONFIRMER: &str = "local-user";

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// 工具调用结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolResult {
    pub tool: String,
    pub write: bool,
    pub result: String,
}

/// MCP 错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum McpError {
    InvalidBindAddress(String),
    Io(String),
    UnknownTool(String),
    ConfirmationRequired(String),
}

impl fmt::Display for McpError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidBindAddress(addr) => {
                write!(formatter, "MCP 只允许绑定 127.0.0.1，拒绝 {addr}")
            }
            Self::Io(reason) => write!(formatter, "MCP 监听失败：{reason}"),
            Self::UnknownTool(name) => write!(formatter, "未知工具：{name}"),
            Self::ConfirmationRequired(name) => {
                write!(formatter, "写操作需要二次确认：{name}")
            }
        }
    }
}

impl std::error::Error for McpError {}

/// 本地 MCP 服务器。
pub struct McpServer {
    listener: TcpListener,
    tools: Vec<McpTool>,
    audit: Mutex<Vec<McpAuditEntry>>,
    emitter: Option<Arc<dyn Emitter>>,
    sequence: AtomicU64,
    last_at_ms: AtomicU64,
    running: AtomicBool,
}

impl fmt::Debug for McpServer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("McpServer")
            .field("addr", &self.local_addr())
            .field("tools", &self.tools.len())
            .field("running", &self.is_running())
            .finish()
    }
}

impl McpServer {
    /// 绑定指定地址；只接受 127.0.0.1。
    pub fn bind(addr: &str, port: u16) -> Result<Self, McpError> {
        Self::bind_with(addr, port, None)
    }

    /// 绑定并注入事件发射器。
    pub fn bind_with(
        addr: &str,
        port: u16,
        emitter: Option<Arc<dyn Emitter>>,
    ) -> Result<Self, McpError> {
        let ip: IpAddr = addr
            .parse()
            .map_err(|_| McpError::InvalidBindAddress(addr.to_owned()))?;
        if ip != IpAddr::V4(Ipv4Addr::LOCALHOST) {
            return Err(McpError::InvalidBindAddress(addr.to_owned()));
        }
        let listener = TcpListener::bind(SocketAddr::new(ip, port))
            .map_err(|error| McpError::Io(error.to_string()))?;
        Ok(Self {
            listener,
            tools: default_tools(),
            audit: Mutex::new(Vec::new()),
            emitter,
            sequence: AtomicU64::new(0),
            last_at_ms: AtomicU64::new(0),
            running: AtomicBool::new(true),
        })
    }

    /// 在 127.0.0.1 的临时端口启动。
    pub fn start() -> Result<Self, McpError> {
        Self::bind(LOOPBACK_ADDR, 0)
    }

    /// 实际监听地址。
    pub fn local_addr(&self) -> SocketAddr {
        self.listener
            .local_addr()
            .unwrap_or_else(|_| SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
    }

    /// 是否仅绑定回环。
    pub fn is_loopback_only(&self) -> bool {
        self.local_addr().ip().is_loopback()
    }

    /// 是否运行中。
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// 停止服务。
    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
    }

    /// 工具清单。
    pub fn tools(&self) -> Vec<McpTool> {
        self.tools.clone()
    }

    /// 审计日志。
    pub fn audit_log(&self) -> Vec<McpAuditEntry> {
        self.audit
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    fn next_at_ms(&self) -> u64 {
        let now = now_ms();
        let mut current = self.last_at_ms.load(Ordering::SeqCst);
        loop {
            let next = now.max(current);
            match self
                .last_at_ms
                .compare_exchange(current, next, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => return next,
                Err(actual) => current = actual,
            }
        }
    }

    /// 调用工具；写工具必须由 `confirm` 返回 true。
    pub fn call_tool(
        &self,
        name: &str,
        args: Value,
        confirm: &dyn Fn(&str) -> bool,
    ) -> Result<McpToolResult, McpError> {
        if !self.is_running() {
            return Err(McpError::Io("服务已停止".to_owned()));
        }
        let tool = self
            .tools
            .iter()
            .find(|tool| tool.name == name)
            .cloned()
            .ok_or_else(|| McpError::UnknownTool(name.to_owned()))?;
        if tool.write && !confirm(name) {
            return Err(McpError::ConfirmationRequired(name.to_owned()));
        }
        let seq = self.sequence.fetch_add(1, Ordering::SeqCst) + 1;
        let at_ms = self.next_at_ms();
        let entry = McpAuditEntry {
            seq,
            at_ms,
            tool: tool.name.clone(),
            args: args.clone(),
            confirmed: tool.write,
            result: "ok".to_owned(),
            confirmer: LOCAL_CONFIRMER.to_owned(),
        };
        let result = entry.result.clone();
        let confirmer = entry.confirmer.clone();
        self.audit
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(entry);
        if let Some(emitter) = &self.emitter {
            emitter.emit(
                EVENT_MCP_TOOL_AUDIT,
                json!({
                    "seq": seq,
                    "atMs": at_ms,
                    "tool": tool.name,
                    "write": tool.write,
                    "confirmed": tool.write,
                    "result": result,
                    "confirmer": confirmer,
                    "args": args,
                }),
            );
        }
        Ok(McpToolResult {
            tool: tool.name,
            write: tool.write,
            result: tool.result,
        })
    }
}

impl Drop for McpServer {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::{default_tools, McpError, McpServer, LOOPBACK_ADDR};
    use crate::interface::events::{RecordingEmitter, EVENT_MCP_TOOL_AUDIT};
    use serde_json::json;
    use std::sync::Arc;

    #[test]
    fn mcp_binds_loopback_only_and_rejects_wildcard() {
        assert_eq!(LOOPBACK_ADDR, "127.0.0.1");
        assert!(matches!(
            McpServer::bind("0.0.0.0", 0),
            Err(McpError::InvalidBindAddress(_))
        ));
        let server = McpServer::bind(LOOPBACK_ADDR, 0).expect("bind");
        let addr = server.local_addr();
        println!("mcp_bound_addr={addr}");
        assert!(addr.ip().is_loopback());
        assert!(!addr.ip().is_unspecified());
        assert!(server.is_loopback_only());
    }

    #[test]
    fn mcp_tools_have_no_store_or_trade_write_tools() {
        let tools = default_tools();
        assert!(!tools.is_empty());
        for tool in &tools {
            let name = tool.name.to_ascii_lowercase();
            for forbidden in ["store", "shop", "trade", "order", "publish"] {
                assert!(
                    !name.contains(forbidden),
                    "工具 {} 不得包含店铺/交易类写能力",
                    tool.name
                );
            }
        }
        assert_eq!(tools.iter().filter(|tool| tool.write).count(), 2);
    }

    #[test]
    fn mcp_write_requires_confirmation_and_writes_audit() {
        let emitter = Arc::new(RecordingEmitter::new());
        let server = McpServer::bind_with(LOOPBACK_ADDR, 0, Some(emitter.clone())).expect("bind");
        let write_tool = server
            .tools()
            .into_iter()
            .find(|tool| tool.write)
            .expect("write tool");
        let denied = server.call_tool(&write_tool.name, json!({"id": 1}), &|_| false);
        assert_eq!(
            denied,
            Err(McpError::ConfirmationRequired(write_tool.name.clone()))
        );
        assert!(server.audit_log().is_empty());

        let result = server
            .call_tool(&write_tool.name, json!({"id": 1}), &|_| true)
            .expect("confirmed");
        assert!(result.write);
        assert_eq!(server.audit_log().len(), 1);
        let entry = &server.audit_log()[0];
        assert_eq!(entry.seq, 1);
        assert!(entry.at_ms > 0);
        assert_eq!(entry.result, "ok");
        assert_eq!(entry.confirmer, super::LOCAL_CONFIRMER);
        assert_eq!(emitter.count(EVENT_MCP_TOOL_AUDIT), 1);
        let payload = &emitter.events()[0].payload;
        assert_eq!(payload["confirmed"], true);
        assert_eq!(payload["result"], "ok");
        assert_eq!(payload["confirmer"], super::LOCAL_CONFIRMER);
        assert!(payload["atMs"].as_u64().unwrap_or(0) > 0);
    }

    #[test]
    fn mcp_audit_timestamps_are_non_decreasing() {
        let server = McpServer::start().expect("start");
        let read_tool = server
            .tools()
            .into_iter()
            .find(|tool| !tool.write)
            .expect("read tool");
        server
            .call_tool(&read_tool.name, json!({}), &|_| true)
            .expect("first");
        server
            .call_tool(&read_tool.name, json!({}), &|_| true)
            .expect("second");
        let audit = server.audit_log();
        assert_eq!(audit.len(), 2);
        assert!(audit[1].at_ms >= audit[0].at_ms);
        assert!(audit.iter().all(|entry| !entry.result.is_empty()));
        assert!(audit
            .iter()
            .all(|entry| entry.confirmer == super::LOCAL_CONFIRMER));
    }

    #[test]
    fn mcp_read_tool_does_not_require_confirmation() {
        let server = McpServer::start().expect("start");
        let read_tool = server
            .tools()
            .into_iter()
            .find(|tool| !tool.write)
            .expect("read tool");
        let result = server
            .call_tool(&read_tool.name, json!({}), &|_| false)
            .expect("read");
        assert!(!result.write);
        assert_eq!(server.audit_log().len(), 1);
    }

    #[test]
    fn mcp_stop_blocks_further_calls() {
        let server = McpServer::start().expect("start");
        server.stop();
        assert!(!server.is_running());
        assert!(server.call_tool("workflow.list", json!({}), &|_| true).is_err());
    }
}
