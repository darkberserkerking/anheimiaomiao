//! 日志行格式化与轻量启动设置。

use std::fmt;

/// 日志级别。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

impl fmt::Display for LogLevel {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        };
        formatter.write_str(label)
    }
}

/// 按 `[日期][时间][级别][模块] 内容` 格式生成日志行。
pub fn format_log_line(
    level: LogLevel,
    module: &str,
    message: &str,
    timestamp: &str,
) -> String {
    let (date, time) = timestamp.split_once(' ').unwrap_or((timestamp, "--:--:--"));
    format!("[{date}][{time}][{level}][{module}] {message}")
}

#[cfg(test)]
mod tests {
    use super::{format_log_line, LogLevel};

    #[test]
    fn all_levels_render_uppercase() {
        assert_eq!(LogLevel::Debug.to_string(), "DEBUG");
        assert_eq!(LogLevel::Info.to_string(), "INFO");
        assert_eq!(LogLevel::Warn.to_string(), "WARN");
        assert_eq!(LogLevel::Error.to_string(), "ERROR");
    }

    #[test]
    fn format_keeps_module_and_message() {
        let line = format_log_line(LogLevel::Error, "store", "disk full", "2026-12-03 01:02:03");
        assert!(line.ends_with("[ERROR][store] disk full"));
        assert!(line.starts_with("[2026-12-03][01:02:03]"));
    }
}
