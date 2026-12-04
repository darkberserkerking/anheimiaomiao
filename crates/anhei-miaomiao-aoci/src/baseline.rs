//! 治理基线：记录每个受管文件与条目的指纹，用于判定 stale / unbaselined。

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::entry::Entry;
use crate::fsutil;
use crate::inventory::ManagedFile;
use crate::sha256;
use crate::volume::CodeVolume;

/// 基线文件路径（相对仓库根）。
pub const BASELINE_PATH: &str = ".aoci/baseline.json";

/// 单个文件的基线记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRecord {
    pub role: String,
    pub sha256: String,
    pub normalized_sha256: String,
    pub size: u64,
}

/// 单个条目的基线记录：标签变化与 F 语义变化都可被检出。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryRecord {
    pub tag: String,
    pub f_sha256: String,
}

/// 基线。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Baseline {
    pub version: u32,
    pub created_at: String,
    pub updated_at: String,
    pub files: BTreeMap<String, FileRecord>,
    pub entries: BTreeMap<String, EntryRecord>,
}

impl Default for Baseline {
    fn default() -> Self {
        Self {
            version: 1,
            created_at: String::new(),
            updated_at: String::new(),
            files: BTreeMap::new(),
            entries: BTreeMap::new(),
        }
    }
}

impl Baseline {
    /// 读取基线；文件缺失返回 `None`。
    pub fn load(path: &Path) -> Result<Option<Self>, std::io::Error> {
        let Some(text) = fsutil::read_optional(path)? else {
            return Ok(None);
        };
        match serde_json::from_str::<Self>(&text) {
            Ok(baseline) => Ok(Some(baseline)),
            // 损坏的基线等同于缺失：下一次 scan 会重建，绝不猜测旧内容。
            Err(_) => Ok(None),
        }
    }

    /// 原子写入基线。
    pub fn save(&self, path: &Path) -> Result<(), std::io::Error> {
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let mut text = text;
        text.push('\n');
        fsutil::write_atomic(path, text.as_bytes())
    }

    /// 从当前清单与索引重建基线。
    pub fn capture(files: &[ManagedFile], volume: &CodeVolume, previous: Option<&Self>) -> Self {
        let now = fsutil::now_iso8601();
        let created_at = previous
            .map(|value| value.created_at.clone())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| now.clone());
        let mut baseline = Self {
            version: 1,
            created_at,
            updated_at: now,
            files: BTreeMap::new(),
            entries: BTreeMap::new(),
        };
        baseline.sync(files, volume);
        baseline
    }

    /// 用最新状态刷新文件与条目指纹，保留未知历史键的清理语义（全量重算）。
    pub fn sync(&mut self, files: &[ManagedFile], volume: &CodeVolume) {
        self.updated_at = fsutil::now_iso8601();
        self.files = files
            .iter()
            .map(|file| {
                (
                    file.path.clone(),
                    FileRecord {
                        role: "index".to_owned(),
                        sha256: file.sha256.clone(),
                        normalized_sha256: file.normalized_sha256.clone(),
                        size: file.size,
                    },
                )
            })
            .collect();
        self.entries = volume
            .entries
            .iter()
            .map(|entry| {
                (
                    entry.identity(),
                    EntryRecord {
                        tag: entry.tag.render(),
                        f_sha256: sha256::hash_hex(entry.f.as_bytes()),
                    },
                )
            })
            .collect();
    }

    /// 文件是否与基线一致。
    pub fn is_current(&self, file: &ManagedFile, tolerate_line_endings: bool) -> bool {
        self.files.get(&file.path).is_some_and(|record| {
            if tolerate_line_endings {
                record.normalized_sha256 == file.normalized_sha256
            } else {
                record.sha256 == file.sha256
            }
        })
    }

    /// 条目此前是否已登记。
    pub fn has_entry(&self, identity: &str) -> bool {
        self.entries.contains_key(identity)
    }

    /// 便于测试与展示：登记的条目数量。
    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }
}

impl Entry {
    /// 该条目在基线中的记录。
    pub fn baseline_record(&self) -> EntryRecord {
        EntryRecord {
            tag: self.tag.render(),
            f_sha256: sha256::hash_hex(self.f.as_bytes()),
        }
    }
}
