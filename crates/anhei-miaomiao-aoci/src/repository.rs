//! 仓库级编排：加载配置与卷、扫描清单、校验、建立基线与治理写入。

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::baseline::{Baseline, BASELINE_PATH};
use crate::config::{AociConfig, ConfigError, AOCI_DIR};
use crate::entry::{Entry, EntryError};
use crate::fsutil;
use crate::inventory::{self, InventoryError, ManagedFile};
use crate::sha256;
use crate::tag::Tag;
use crate::validate::{validate, Finding, Report, Status};
use crate::volume::{CodeVolume, MetaVolume, RootManifest, VolumeError};

/// 本地账本路径。
pub const LEDGER_PATH: &str = ".aoci/ledger.jsonl";

/// 仓库级错误。
#[derive(Debug)]
pub enum RepoError {
    Config(ConfigError),
    Io(io::Error),
    Volume(VolumeError),
    Inventory(InventoryError),
    Entry(EntryError),
    MissingRoot(PathBuf),
}

impl fmt::Display for RepoError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(error) => write!(formatter, "{error}"),
            Self::Io(error) => write!(formatter, "读写失败: {error}"),
            Self::Volume(error) => write!(formatter, "{error}"),
            Self::Inventory(error) => write!(formatter, "{error}"),
            Self::Entry(error) => write!(formatter, "{error}"),
            Self::MissingRoot(path) => write!(formatter, "仓库根不存在: {}", path.display()),
        }
    }
}

impl std::error::Error for RepoError {}

impl From<ConfigError> for RepoError {
    fn from(error: ConfigError) -> Self {
        Self::Config(error)
    }
}

impl From<io::Error> for RepoError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<VolumeError> for RepoError {
    fn from(error: VolumeError) -> Self {
        Self::Volume(error)
    }
}

impl From<InventoryError> for RepoError {
    fn from(error: InventoryError) -> Self {
        Self::Inventory(error)
    }
}

impl From<EntryError> for RepoError {
    fn from(error: EntryError) -> Self {
        Self::Entry(error)
    }
}

/// 待写入的条目（外部可编辑的草稿形态）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryDraft {
    #[serde(default)]
    pub dir: String,
    pub file: String,
    pub tag: String,
    pub f: String,
    #[serde(default)]
    pub r: Vec<String>,
    #[serde(default)]
    pub a: Vec<String>,
    #[serde(default)]
    pub s: String,
}

impl EntryDraft {
    /// 转为可校验的条目。
    pub fn into_entry(self) -> Result<Entry, EntryError> {
        Ok(Entry {
            dir: normalize_dir(&self.dir),
            file: self.file,
            tag: Tag::parse(&self.tag)?,
            f: self.f,
            r: self.r,
            a: self.a,
            s: self.s,
        })
    }
}

/// 一次治理写入请求。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ApplyRequest {
    pub entries: Vec<EntryDraft>,
    /// 需要移除的对象身份，可带或不带 `code:` 前缀。
    pub remove: Vec<String>,
    /// 期望的索引前置摘要；不匹配即 fail closed。
    pub expect_index_sha256: Option<String>,
}

/// 写入结论。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ApplyState {
    /// 已提交。
    Applied,
    /// 无需改动。
    NoChange,
    /// 拒绝写入，索引保持原字节。
    Stopped,
}

/// 写入结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyOutcome {
    pub state: ApplyState,
    pub reason: String,
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub index_sha256: String,
    pub ledger_appended: bool,
    pub findings: Vec<Finding>,
}

/// 一个受 AOCI 治理的检出。
#[derive(Debug, Clone)]
pub struct Repository {
    root: PathBuf,
    config: AociConfig,
}

impl Repository {
    /// 打开指定仓库根。
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, RepoError> {
        let root = root.into();
        if !root.is_dir() {
            return Err(RepoError::MissingRoot(root));
        }
        let config = AociConfig::load(&root)?;
        Ok(Self { root, config })
    }

    /// 从当前目录向上寻找第一个带 `aoci.txt` 或 `.aoci/` 的目录。
    pub fn locate(start: impl Into<PathBuf>) -> Result<Self, RepoError> {
        let start = start.into();
        let absolute = if start.is_absolute() {
            start
        } else {
            std::env::current_dir()?.join(start)
        };
        let mut current = Some(absolute.as_path());
        while let Some(candidate) = current {
            if candidate.join(".aoci").is_dir() || candidate.join("aoci.txt").is_file() {
                return Self::open(candidate);
            }
            current = candidate.parent();
        }
        Self::open(absolute)
    }

    /// 仓库根。
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 生效配置。
    pub fn config(&self) -> &AociConfig {
        &self.config
    }

    /// 扫描受管文件。
    pub fn inventory(&self) -> Result<Vec<ManagedFile>, RepoError> {
        Ok(inventory::scan(&self.root, &self.config)?)
    }

    /// 读取 Root 清单。
    pub fn root_manifest(&self) -> Result<RootManifest, RepoError> {
        let text = fsutil::read_optional(&self.root.join(&self.config.index_path))?
            .unwrap_or_default();
        Ok(RootManifest::parse(&text)?)
    }

    /// 读取 Meta 卷。
    pub fn meta(&self) -> Result<MetaVolume, RepoError> {
        let text = fsutil::read_optional(&self.root.join(&self.config.meta_path))?
            .unwrap_or_default();
        Ok(MetaVolume::parse(&text)?)
    }

    /// 读取 Code 卷。
    pub fn code(&self) -> Result<CodeVolume, RepoError> {
        let text = self.code_text()?;
        Ok(CodeVolume::parse(&text)?)
    }

    fn code_text(&self) -> Result<String, RepoError> {
        let text = fsutil::read_optional(&self.root.join(&self.config.code_path))?
            .unwrap_or_else(|| CodeVolume::default().render());
        Ok(text)
    }

    /// 读取基线。
    pub fn baseline(&self) -> Result<Option<Baseline>, RepoError> {
        Ok(Baseline::load(&self.root.join(BASELINE_PATH))?)
    }

    /// 全量校验。
    pub fn report(&self) -> Result<Report, RepoError> {
        let files = self.inventory()?;
        let volume = self.code()?;
        let meta = self.meta()?;
        let baseline = self.baseline()?;
        Ok(validate(
            &volume,
            &meta,
            &files,
            baseline.as_ref(),
            &self.config,
        ))
    }

    /// 状态摘要。
    pub fn status(&self) -> Result<Status, RepoError> {
        Ok(Status::from_report(&self.report()?))
    }

    /// 当前索引字节摘要。
    pub fn index_sha256(&self) -> Result<String, RepoError> {
        Ok(sha256::hash_hex(self.code_text()?.as_bytes()))
    }

    /// 建立/刷新基线：只根据当前索引与文件清单记录事实。
    pub fn scan(&self) -> Result<Baseline, RepoError> {
        let files = self.inventory()?;
        let volume = self.code()?;
        let previous = self.baseline()?;
        let baseline = Baseline::capture(&files, &volume, previous.as_ref());
        baseline.save(&self.root.join(BASELINE_PATH))?;
        Ok(baseline)
    }

    /// 确定性重排索引；返回是否发生改动。
    pub fn format(&self) -> Result<bool, RepoError> {
        let path = self.root.join(&self.config.code_path);
        let original = fsutil::read_optional(&path)?;
        let volume = match &original {
            Some(text) => CodeVolume::parse(text)?,
            None => CodeVolume::default(),
        };
        let rendered = volume.render();
        if original.as_deref() == Some(rendered.as_str()) {
            return Ok(false);
        }
        fsutil::write_atomic(&path, rendered.as_bytes())?;
        Ok(true)
    }

    /// 治理写入：CAS 校验 → 结构校验 → 原子提交 → 基线推进 → 账本。
    pub fn apply(&self, request: &ApplyRequest) -> Result<ApplyOutcome, RepoError> {
        let code_path = self.root.join(&self.config.code_path);
        let original = fsutil::read_optional(&code_path)?
            .unwrap_or_else(|| CodeVolume::default().render());
        let preimage = sha256::hash_hex(original.as_bytes());

        if let Some(expected) = &request.expect_index_sha256 {
            if expected != &preimage {
                return self.stop("index-preimage-mismatch", preimage);
            }
        }

        let mut volume = CodeVolume::parse(&original)?;
        let meta = self.meta()?;
        let files = self.inventory()?;
        let file_paths: BTreeMap<&str, &ManagedFile> =
            files.iter().map(|file| (file.path.as_str(), file)).collect();

        let mut findings = Vec::new();
        let mut upserts = Vec::new();
        for draft in &request.entries {
            let entry = draft.clone().into_entry()?;
            if let Err(error) = meta.check_tag(&entry.tag) {
                findings.push(Finding {
                    code: "unknown-tag",
                    severity: crate::validate::Severity::Error,
                    path: entry.identity(),
                    message: error.to_string(),
                });
                continue;
            }
            if entry.s_len() > entry.tag.s_quota() {
                findings.push(Finding {
                    code: "s-quota-exceeded",
                    severity: crate::validate::Severity::Error,
                    path: entry.identity(),
                    message: format!(
                        "S 字段 {} 字符，超过配额 {}",
                        entry.s_len(),
                        entry.tag.s_quota()
                    ),
                });
                continue;
            }
            let path = format!("{}{}", entry.dir, entry.file);
            if !file_paths.contains_key(path.as_str()) {
                findings.push(Finding {
                    code: "entry-file-missing",
                    severity: crate::validate::Severity::Error,
                    path: entry.identity(),
                    message: "条目指向的文件不在托管范围内，先确认路径或先让文件入库".to_owned(),
                });
                continue;
            }
            upserts.push(entry);
        }

        let mut removals = Vec::new();
        for identity in &request.remove {
            let normalized = normalize_identity(identity);
            let path = normalized.trim_start_matches(crate::entry::CODE_PREFIX);
            let is_index_asset = path == self.config.index_path
                || path == self.config.meta_path
                || path == self.config.code_path;
            if file_paths.contains_key(path) && !is_index_asset {
                findings.push(Finding {
                    code: "remove-live-object",
                    severity: crate::validate::Severity::Error,
                    path: normalized.clone(),
                    message: "对象仍在托管范围内，禁止删除其条目；先移除或改名源文件".to_owned(),
                });
                continue;
            }
            removals.push(normalized);
        }

        if findings.iter().any(|finding| {
            finding.severity == crate::validate::Severity::Error
        }) {
            let outcome = ApplyOutcome {
                state: ApplyState::Stopped,
                reason: "invalid-request".to_owned(),
                added: 0,
                updated: 0,
                removed: 0,
                index_sha256: preimage,
                ledger_appended: self.append_ledger("stopped", "invalid-request", 0, 0, 0)?,
                findings,
            };
            return Ok(outcome);
        }

        let mut index: BTreeMap<String, Entry> = volume
            .entries
            .drain(..)
            .map(|entry| (entry.identity(), entry))
            .collect();
        let mut added = 0;
        let mut updated = 0;
        for entry in upserts {
            match index.insert(entry.identity(), entry) {
                Some(_) => updated += 1,
                None => added += 1,
            }
        }
        let mut removed = 0;
        for identity in removals {
            if index.remove(&identity).is_some() {
                removed += 1;
            }
        }

        if added == 0 && updated == 0 && removed == 0 {
            let report = self.report()?;
            return Ok(ApplyOutcome {
                state: ApplyState::NoChange,
                reason: "no-op".to_owned(),
                added,
                updated,
                removed,
                index_sha256: preimage,
                ledger_appended: false,
                findings: report.findings,
            });
        }

        let updated_volume = CodeVolume {
            entries: index.into_values().collect(),
        };
        let rendered = updated_volume.render();
        fsutil::write_atomic(&code_path, rendered.as_bytes())?;

        let previous = self.baseline()?;
        let baseline = Baseline::capture(&files, &updated_volume, previous.as_ref());
        let baseline_ok = baseline.save(&self.root.join(BASELINE_PATH)).is_ok();

        let index_sha256 = sha256::hash_hex(rendered.as_bytes());
        let ledger_appended =
            self.append_ledger("applied", "ok", added, updated, removed)?;
        let report = self.report()?;
        let mut reason = "ok".to_owned();
        if !baseline_ok {
            reason = "baseline-write-failed".to_owned();
        }

        Ok(ApplyOutcome {
            state: ApplyState::Applied,
            reason,
            added,
            updated,
            removed,
            index_sha256,
            ledger_appended,
            findings: report.findings,
        })
    }

    fn stop(&self, reason: &str, preimage: String) -> Result<ApplyOutcome, RepoError> {
        Ok(ApplyOutcome {
            state: ApplyState::Stopped,
            reason: reason.to_owned(),
            added: 0,
            updated: 0,
            removed: 0,
            index_sha256: preimage,
            ledger_appended: self.append_ledger("stopped", reason, 0, 0, 0)?,
            findings: Vec::new(),
        })
    }

    fn append_ledger(
        &self,
        state: &str,
        reason: &str,
        added: usize,
        updated: usize,
        removed: usize,
    ) -> Result<bool, RepoError> {
        if !self.config.ledger_enabled {
            return Ok(false);
        }
        let path = self.root.join(LEDGER_PATH);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let line = serde_json::json!({
            "at": fsutil::now_iso8601(),
            "state": state,
            "reason": reason,
            "added": added,
            "updated": updated,
            "removed": removed,
        });
        let mut text = serde_json::to_string(&line).map_err(io::Error::other)?;
        text.push('\n');
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        Ok(true)
    }

    /// 为尚未入库的受管文件生成占位条目，供模型填写 FRAS。
    pub fn scaffold(&self) -> Result<Vec<EntryDraft>, RepoError> {
        let files = self.inventory()?;
        let volume = self.code()?;
        let known: BTreeMap<String, ()> = volume
            .entries
            .iter()
            .map(|entry| (format!("{}{}", entry.dir, entry.file), ()))
            .collect();
        Ok(files
            .iter()
            .filter(|file| !known.contains_key(&file.path))
            .map(|file| EntryDraft {
                dir: file.dir(),
                file: file.file().to_owned(),
                tag: "ZZ1T".to_owned(),
                f: String::new(),
                r: Vec::new(),
                a: Vec::new(),
                s: String::new(),
            })
            .collect())
    }

    /// `.aoci` 目录路径。
    pub fn state_dir(&self) -> PathBuf {
        self.root.join(AOCI_DIR)
    }
}

fn normalize_dir(dir: &str) -> String {
    let trimmed = dir.trim().trim_matches('/').replace('\\', "/");
    if trimmed.is_empty() {
        String::new()
    } else {
        format!("{trimmed}/")
    }
}

fn normalize_identity(identity: &str) -> String {
    let trimmed = identity.trim().replace('\\', "/");
    if trimmed.starts_with(crate::entry::CODE_PREFIX) {
        trimmed
    } else {
        format!("{}{}", crate::entry::CODE_PREFIX, trimmed.trim_start_matches('/'))
    }
}

#[cfg(test)]
mod tests {
    use super::{ApplyRequest, ApplyState, EntryDraft, Repository};
    use crate::baseline::BASELINE_PATH;
    use crate::config::CONFIG_PATH;
    use std::fs;

    fn workspace(tag: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "aoci-repo-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("crates/demo/src")).expect("mkdir");
        fs::create_dir_all(root.join(".aoci")).expect("mkdir");
        fs::write(root.join("crates/demo/src/lib.rs"), "pub fn a() {}\n").expect("write");
        fs::write(
            root.join(CONFIG_PATH),
            r#"{"includeGlobs":["crates/**/*.rs"],"excludeExts":[]}"#,
        )
        .expect("config");
        fs::write(
            root.join("aoci.meta.txt"),
            "#AOCI-META-VOLUME: 1
#[Tag dictionary: code]
#A Layer: C-共享基础 D-领域逻辑 Z-其他
#B Module: G-跨域通用 B-核心业务
#E Scale: L-大>400 M-中200-400 S-小100-200 T-微<100
",
        )
        .expect("meta");
        fs::write(
            root.join("aoci.txt"),
            "#AOCI-ROOT-MANIFEST: 1
#Format-Version: cognition-volumes/v1
#Locale: zh-CN
#Project: demo
#Volume: id=meta kind=meta path=aoci.meta.txt format=meta-v1 depends=- state=enabled
#Volume: id=code kind=code path=aoci.code.txt format=object-fras-v2 depends=meta state=enabled
",
        )
        .expect("root");
        fs::write(root.join("aoci.code.txt"), "#AOCI-CODE-VOLUME: 1\n").expect("code");
        root
    }

    fn draft(file: &str) -> EntryDraft {
        EntryDraft {
            dir: "crates/demo/src/".to_owned(),
            file: file.to_owned(),
            tag: "DG7T".to_owned(),
            f: "演示职责".to_owned(),
            r: Vec::new(),
            a: vec!["a".to_owned()],
            s: "约束".to_owned(),
        }
    }

    #[test]
    fn apply_then_validate_is_aligned() {
        let root = workspace("apply");
        let repository = Repository::open(&root).expect("open");
        assert_eq!(repository.scaffold().expect("scaffold").len(), 1);
        repository.scan().expect("scan");

        let outcome = repository
            .apply(&ApplyRequest {
                entries: vec![draft("lib.rs")],
                ..ApplyRequest::default()
            })
            .expect("apply");
        assert_eq!(outcome.state, ApplyState::Applied);
        assert_eq!(outcome.added, 1);
        assert!(outcome.findings.is_empty(), "{:?}", outcome.findings);
        assert!(root.join(BASELINE_PATH).is_file());
        assert!(root.join(".aoci/ledger.jsonl").is_file());

        let status = repository.status().expect("status");
        assert_eq!(status.entry_count, 1);
        assert!(status.aligned, "{status:?}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn apply_stops_on_preimage_mismatch_without_touching_index() {
        let root = workspace("cas");
        let repository = Repository::open(&root).expect("open");
        let before = fs::read_to_string(root.join("aoci.code.txt")).expect("read");
        let outcome = repository
            .apply(&ApplyRequest {
                entries: vec![draft("lib.rs")],
                expect_index_sha256: Some("0".repeat(64)),
                ..ApplyRequest::default()
            })
            .expect("apply");
        assert_eq!(outcome.state, ApplyState::Stopped);
        assert_eq!(outcome.reason, "index-preimage-mismatch");
        assert_eq!(
            fs::read_to_string(root.join("aoci.code.txt")).expect("read"),
            before
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn apply_refuses_removing_live_object() {
        let root = workspace("remove");
        let repository = Repository::open(&root).expect("open");
        repository
            .apply(&ApplyRequest {
                entries: vec![draft("lib.rs")],
                ..ApplyRequest::default()
            })
            .expect("seed apply");
        let outcome = repository
            .apply(&ApplyRequest {
                remove: vec!["code:crates/demo/src/lib.rs".to_owned()],
                ..ApplyRequest::default()
            })
            .expect("apply");
        assert_eq!(outcome.state, ApplyState::Stopped);
        assert!(outcome
            .findings
            .iter()
            .any(|finding| finding.code == "remove-live-object"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn apply_rejects_entries_outside_scope() {
        let root = workspace("scope");
        let repository = Repository::open(&root).expect("open");
        let outcome = repository
            .apply(&ApplyRequest {
                entries: vec![EntryDraft {
                    dir: "docs/".to_owned(),
                    file: "note.md".to_owned(),
                    ..draft("note.md")
                }],
                ..ApplyRequest::default()
            })
            .expect("apply");
        assert_eq!(outcome.state, ApplyState::Stopped);
        assert!(outcome
            .findings
            .iter()
            .any(|finding| finding.code == "entry-file-missing"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn format_normalizes_hand_written_volume() {
        let root = workspace("format");
        fs::write(
            root.join("aoci.code.txt"),
            "#AOCI-CODE-VOLUME: 1\n\n===/<repository>/===\nz.rs[ZG1T]: F:z | R:- | A:- | S:-\na.rs[ZG1T]: F:a | R:- | A:- | S:-\n",
        )
        .expect("write");
        fs::create_dir_all(root.join("crates/demo/src")).expect("mkdir");
        fs::write(root.join("z.rs"), "fn z() {}\n").expect("write");
        fs::write(root.join("a.rs"), "fn a() {}\n").expect("write");
        let repository = Repository::open(&root).expect("open");
        assert!(repository.format().expect("format"));
        let text = fs::read_to_string(root.join("aoci.code.txt")).expect("read");
        let a = text.find("a.rs[ZG1T]").expect("a");
        let z = text.find("z.rs[ZG1T]").expect("z");
        assert!(a < z);
        assert!(!repository.format().expect("second format"));
        let _ = fs::remove_dir_all(&root);
    }
}
