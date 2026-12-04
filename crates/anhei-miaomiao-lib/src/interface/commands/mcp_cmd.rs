//! MCP 命令：本地回环启动/停止与工具清单查询。

use serde::Serialize;
use std::sync::{Arc, Mutex, OnceLock};

use super::CommandResult;
use crate::application::mcp_server::{McpServer, McpTool};
use crate::interface::events::Emitter;

fn active_server() -> &'static Mutex<Option<McpServer>> {
    static ACTIVE: OnceLock<Mutex<Option<McpServer>>> = OnceLock::new();
    ACTIVE.get_or_init(|| Mutex::new(None))
}

/// 启动结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStartReport {
    pub addr: String,
    pub port: u16,
    pub loopback_only: bool,
    pub tools: usize,
}

/// 停止结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStopReport {
    pub stopped: bool,
}

/// 在 127.0.0.1 启动 MCP。
pub fn start_mcp(port: u16) -> CommandResult<McpStartReport> {
    start_mcp_with(port, None)
}

/// 启动并注入事件发射器。
pub fn start_mcp_with(
    port: u16,
    emitter: Option<Arc<dyn Emitter>>,
) -> CommandResult<McpStartReport> {
    match McpServer::bind_with("127.0.0.1", port, emitter) {
        Ok(server) => {
            let addr = server.local_addr();
            let report = McpStartReport {
                addr: addr.ip().to_string(),
                port: addr.port(),
                loopback_only: server.is_loopback_only(),
                tools: server.tools().len(),
            };
            *active_server().lock().unwrap_or_else(|error| error.into_inner()) = Some(server);
            CommandResult::ok(report)
        }
        Err(error) => CommandResult::failure(
            9,
            error.to_string(),
            McpStartReport {
                addr: "127.0.0.1".to_owned(),
                port,
                loopback_only: true,
                tools: 0,
            },
        ),
    }
}

/// 停止 MCP。
pub fn stop_mcp(server: &McpServer) -> CommandResult<McpStopReport> {
    server.stop();
    CommandResult::ok(McpStopReport { stopped: true })
}

/// 停止由 `start_mcp` 持有的活动服务。
pub fn stop_active_mcp() -> CommandResult<McpStopReport> {
    if let Some(server) = active_server()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .take()
    {
        server.stop();
    }
    CommandResult::ok(McpStopReport { stopped: true })
}

/// 查询工具清单。
pub fn list_mcp_tools(server: &McpServer) -> CommandResult<Vec<McpTool>> {
    CommandResult::ok(server.tools())
}

#[cfg(test)]
mod tests {
    use super::{list_mcp_tools, start_mcp, stop_active_mcp, stop_mcp};
    use crate::application::mcp_server::McpServer;

    #[test]
    fn mcp_start_command_binds_loopback() {
        let result = start_mcp(0);
        assert_eq!(result.code, 0);
        assert_eq!(result.data.addr, "127.0.0.1");
        assert!(result.data.loopback_only);
        assert!(result.data.port > 0);
        assert!(result.data.tools >= 4);
        assert!(stop_active_mcp().data.stopped);
    }

    #[test]
    fn mcp_tool_list_and_stop_commands() {
        let server = McpServer::start().expect("start");
        let tools = list_mcp_tools(&server);
        assert_eq!(tools.code, 0);
        assert!(!tools.data.is_empty());
        assert!(stop_mcp(&server).data.stopped);
    }
}
