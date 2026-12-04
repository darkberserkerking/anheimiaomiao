//! 调试日志与演练报告：只记录本地事实，不写外部服务。

use serde::{Deserialize, Serialize};
use std::sync::Mutex;

/// 演练报告。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DryRunReport {
    /// 按拓扑顺序列出的将执行节点。
    pub planned: Vec<String>,
    /// 无边可达的节点。
    pub unreachable: Vec<String>,
}

/// 单条调试记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugEntry {
    pub seq: usize,
    pub node_id: String,
    pub kind: String,
    pub status: String,
    pub detail: String,
}

impl DebugEntry {
    /// 格式化为单行日志。
    pub fn to_line(&self) -> String {
        format!(
            "#{:03} [{}] {} {} · {}",
            self.seq, self.kind, self.node_id, self.status, self.detail
        )
    }
}

/// 线程安全的调试日志。
#[derive(Debug, Default)]
pub struct DebugLog {
    entries: Mutex<Vec<DebugEntry>>,
}

impl DebugLog {
    /// 创建空日志。
    pub fn new() -> Self {
        Self::default()
    }

    /// 追加一条记录。
    pub fn record(
        &self,
        node_id: impl Into<String>,
        kind: impl Into<String>,
        status: impl Into<String>,
        detail: impl Into<String>,
    ) {
        let mut entries = self.entries.lock().unwrap_or_else(|error| error.into_inner());
        let seq = entries.len() + 1;
        entries.push(DebugEntry {
            seq,
            node_id: node_id.into(),
            kind: kind.into(),
            status: status.into(),
            detail: detail.into(),
        });
    }

    /// 记录快照。
    pub fn entries(&self) -> Vec<DebugEntry> {
        self.entries
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    /// 全部记录拼接为文本。
    pub fn to_text(&self) -> String {
        self.entries()
            .iter()
            .map(DebugEntry::to_line)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::DebugLog;

    #[test]
    fn debug_log_assigns_sequence_and_formats() {
        let log = DebugLog::new();
        log.record("n1", "timer", "entered", "intervalMs=1");
        log.record("n2", "stop", "exited", "done");
        let entries = log.entries();
        assert_eq!(entries[0].seq, 1);
        assert_eq!(entries[1].seq, 2);
        assert!(log.to_text().contains("#001 [timer] n1 entered"));
    }

    #[test]
    fn debug_log_is_thread_safe() {
        let log = std::sync::Arc::new(DebugLog::new());
        let mut handles = Vec::new();
        for index in 0..4 {
            let log = std::sync::Arc::clone(&log);
            handles.push(std::thread::spawn(move || {
                log.record(format!("n{index}"), "timer", "entered", "");
            }));
        }
        for handle in handles {
            handle.join().expect("join");
        }
        assert_eq!(log.entries().len(), 4);
    }
}
