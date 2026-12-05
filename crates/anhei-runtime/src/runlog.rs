//! 工作流运行日志：复刻原版 1.8.1「工作流调试日志落地本地 TXT，保留 50 份滚动」。
//!
//! 每次运行生成 `workflow-logs/run-<UTC 时间>-<pid>.txt`，记录配置、逐轮事件与结果；
//! 运行结束后做滚动清理，只保留最新 `KEEP` 份。

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// 滚动保留份数（原版 50 份）。
pub const KEEP: usize = 50;

/// 一次运行的日志文件。
pub struct RunLog {
    path: PathBuf,
    file: File,
    lines: usize,
}

impl RunLog {
    /// 在 `dir` 下新建本次运行的日志。目录不存在会自动创建。
    pub fn create(dir: &Path) -> Result<Self, String> {
        fs::create_dir_all(dir).map_err(|error| format!("创建日志目录失败：{error}"))?;
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_secs())
            .unwrap_or(0);
        let pid = std::process::id();
        let path = dir.join(format!("run-{}-{pid}.txt", format_timestamp(seconds)));
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|error| format!("创建日志文件失败：{error}"))?;
        let mut log = Self {
            path,
            file,
            lines: 0,
        };
        log.line("INFO", "run start");
        Ok(log)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn lines(&self) -> usize {
        self.lines
    }

    /// 写一行日志（自动补时间戳）。
    pub fn line(&mut self, level: &str, message: &str) {
        let elapsed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_secs())
            .unwrap_or(0);
        let _ = writeln!(self.file, "[{}] [{}] {}", elapsed, level, message);
        let _ = self.file.flush();
        self.lines += 1;
    }

    /// 记录运行结果并结束。
    pub fn finish(&mut self, summary: &str) {
        self.line("INFO", summary);
    }
}

/// 把秒级时间戳格式化成 `YYYYMMDD-HHMMSS`（UTC）。
pub fn format_timestamp(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let rem = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// 从 1970-01-01 起的天数转公历年月日（Howard Hinnant 算法）。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 只保留 `dir` 下最新的 `keep` 个 `run-*.txt`，返回删除数量。
pub fn prune(dir: &Path, keep: usize) -> Result<usize, String> {
    let mut entries: Vec<(SystemTime, PathBuf)> = Vec::new();
    let read = match fs::read_dir(dir) {
        Ok(read) => read,
        Err(_) => return Ok(0),
    };
    for entry in read.flatten() {
        let path = entry.path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        if !name.starts_with("run-") || !name.ends_with(".txt") {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .unwrap_or(UNIX_EPOCH);
        entries.push((modified, path));
    }
    entries.sort_by_key(|(modified, _)| *modified);
    let mut removed = 0;
    if entries.len() > keep {
        for (_, path) in entries.drain(..entries.len() - keep) {
            if fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::{format_timestamp, prune, RunLog, KEEP};
    use std::fs;
    use std::time::{Duration, SystemTime};

    #[test]
    fn timestamp_epoch_and_known_dates() {
        assert_eq!(format_timestamp(0), "19700101-000000");
        assert_eq!(format_timestamp(1_700_000_000), "20231114-221320");
    }

    #[test]
    fn log_writes_header_and_lines() {
        let dir = std::env::temp_dir().join(format!("anhei-runlog-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut log = RunLog::create(&dir).expect("create");
        log.line("HIT", "x=1 y=2");
        log.finish("summary actions=1");
        let path = log.path().to_path_buf();
        drop(log);
        let text = fs::read_to_string(&path).expect("read");
        assert!(text.contains("run start"));
        assert!(text.contains("[HIT] x=1 y=2"));
        assert!(text.contains("summary actions=1"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_keeps_newest_and_reports_removed() {
        let dir = std::env::temp_dir().join(format!("anhei-prune-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("dir");
        let base = SystemTime::now();
        for index in 0..(KEEP + 5) {
            let path = dir.join(format!("run-{index:03}.txt"));
            fs::write(&path, b"x").expect("write");
            let stamp = base - Duration::from_secs((KEEP + 5 - index) as u64);
            let file = fs::File::options().write(true).open(&path).expect("open");
            let _ = file.set_modified(stamp);
        }
        fs::write(dir.join("keep-me.txt"), b"x").expect("other file");
        let removed = prune(&dir, KEEP).expect("prune");
        assert_eq!(removed, 5);
        let remaining = fs::read_dir(&dir)
            .expect("read dir")
            .flatten()
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("run-")
            })
            .count();
        assert_eq!(remaining, KEEP);
        assert!(dir.join("keep-me.txt").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
