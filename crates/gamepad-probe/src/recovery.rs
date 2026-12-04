//! 恢复报告：把探测结果写成本地 JSON，异常后可据此复原诊断上下文。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// 恢复记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryRecord {
    pub version: u32,
    pub created_ms: u64,
    pub pad_ids: Vec<String>,
    pub driver_available: bool,
    pub note: String,
}

impl RecoveryRecord {
    /// 由探测结果构造。
    pub fn from_probe(pad_ids: Vec<String>, driver_available: bool) -> Self {
        Self {
            version: 1,
            created_ms: now_ms(),
            pad_ids,
            driver_available,
            note: "驱动缺失时仅记录诊断信息，不影响核心功能".to_owned(),
        }
    }
}

/// 默认恢复文件路径（临时目录，避免写入用户目录）。
pub fn default_path() -> PathBuf {
    std::env::temp_dir().join("anhei-miaomiao-gamepad-probe-recovery.json")
}

/// 写入恢复文件：先写临时文件再重命名，避免半个文件。
pub fn write_recovery(path: &Path, record: &RecoveryRecord) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(record)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, text)?;
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    std::fs::rename(&temp, path)?;
    Ok(())
}

/// 读取恢复文件。
pub fn read_recovery(path: &Path) -> std::io::Result<RecoveryRecord> {
    let text = std::fs::read_to_string(path)?;
    serde_json::from_str(&text)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("probe-{tag}-{}.json", std::process::id()))
    }

    #[test]
    fn roundtrip_preserves_record() {
        let path = temp_path("roundtrip");
        let record = RecoveryRecord::from_probe(vec!["pad-1".to_owned()], false);
        write_recovery(&path, &record).expect("write");
        let loaded = read_recovery(&path).expect("read");
        assert_eq!(loaded, record);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn overwrite_leaves_no_temp_file() {
        let path = temp_path("overwrite");
        let first = RecoveryRecord::from_probe(vec!["a".to_owned()], false);
        let second = RecoveryRecord::from_probe(vec!["a".to_owned(), "b".to_owned()], true);
        write_recovery(&path, &first).expect("write1");
        write_recovery(&path, &second).expect("write2");
        let loaded = read_recovery(&path).expect("read");
        assert_eq!(loaded.pad_ids.len(), 2);
        assert!(!path.with_extension("json.tmp").exists());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn read_missing_file_returns_error_not_panic() {
        let path = temp_path("missing");
        let _ = std::fs::remove_file(&path);
        assert!(read_recovery(&path).is_err());
    }

    #[test]
    fn corrupt_file_returns_error() {
        let path = temp_path("corrupt");
        std::fs::write(&path, "{ not json").expect("write");
        assert!(read_recovery(&path).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn default_path_is_under_temp_dir() {
        let path = default_path();
        assert!(path.starts_with(std::env::temp_dir()));
    }
}
