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
    /// 距本次运行开始的毫秒数（复刻原版 1.6.3「每次执行的完整时间线」）。
    #[serde(default)]
    pub at_ms: u64,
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
        self.record_at(node_id, kind, status, detail, 0);
    }

    /// 追加一条带相对时间戳的记录。
    pub fn record_at(
        &self,
        node_id: impl Into<String>,
        kind: impl Into<String>,
        status: impl Into<String>,
        detail: impl Into<String>,
        at_ms: u64,
    ) {
        let mut entries = self.entries.lock().unwrap_or_else(|error| error.into_inner());
        let seq = entries.len() + 1;
        entries.push(DebugEntry {
            seq,
            node_id: node_id.into(),
            kind: kind.into(),
            status: status.into(),
            detail: detail.into(),
            at_ms,
        });
    }

    /// 按节点名/状态/详情关键字过滤（对应原版「按节点名 / 状态过滤」）。
    pub fn filter(&self, keyword: &str) -> Vec<DebugEntry> {
        let keyword = keyword.trim().to_lowercase();
        if keyword.is_empty() {
            return self.entries();
        }
        self.entries()
            .into_iter()
            .filter(|entry| {
                entry.node_id.to_lowercase().contains(&keyword)
                    || entry.status.to_lowercase().contains(&keyword)
                    || entry.kind.to_lowercase().contains(&keyword)
                    || entry.detail.to_lowercase().contains(&keyword)
            })
            .collect()
    }

    /// 按序号定位节点（对应原版「点击日志行在画布中定位节点」）。
    pub fn node_at(&self, seq: usize) -> Option<String> {
        self.entries()
            .into_iter()
            .find(|entry| entry.seq == seq)
            .map(|entry| entry.node_id)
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
    fn debug_log_records_timeline_and_filters() {
        let log = DebugLog::new();
        log.record_at("grid", "visionFindText", "entered", "", 5);
        log.record_at("grid", "visionFindText", "exited", "found", 12);
        log.record_at("stop", "stop", "entered", "", 13);
        let filtered = log.filter("grid");
        assert_eq!(filtered.len(), 2);
        assert_eq!(filtered[1].at_ms, 12);
        assert_eq!(log.filter("stop").len(), 1);
        assert_eq!(log.filter("").len(), 3);
        assert_eq!(log.node_at(3).as_deref(), Some("stop"));
        assert!(log.node_at(99).is_none());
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
