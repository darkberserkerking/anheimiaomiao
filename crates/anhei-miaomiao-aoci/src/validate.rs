//! 索引校验：结构、字典、配额、所有权、关系与基线漂移。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::Serialize;

use crate::baseline::Baseline;
use crate::config::AociConfig;
use crate::inventory::ManagedFile;
use crate::tag::TagError;
use crate::volume::{CodeVolume, MetaVolume};

/// 结论级别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// 结构或治理契约不成立，索引不可用。
    Error,
    /// 索引可用但需要按变更刷新。
    Warning,
}

impl fmt::Display for Severity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::Error => "error",
            Self::Warning => "warning",
        };
        formatter.write_str(label)
    }
}

/// 单条校验结论。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub code: &'static str,
    pub severity: Severity,
    pub path: String,
    pub message: String,
}

impl Finding {
    fn error(code: &'static str, path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Error,
            path: path.into(),
            message: message.into(),
        }
    }

    fn warning(code: &'static str, path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Warning,
            path: path.into(),
            message: message.into(),
        }
    }
}

/// 校验报告。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub findings: Vec<Finding>,
    pub entry_count: usize,
    pub file_count: usize,
}

impl Report {
    /// 错误数量。
    pub fn errors(&self) -> usize {
        self.count(Severity::Error)
    }

    /// 警告数量。
    pub fn warnings(&self) -> usize {
        self.count(Severity::Warning)
    }

    fn count(&self, severity: Severity) -> usize {
        self.findings
            .iter()
            .filter(|finding| finding.severity == severity)
            .count()
    }

    /// 指定结论码的数量。
    pub fn count_code(&self, code: &str) -> usize {
        self.findings
            .iter()
            .filter(|finding| finding.code == code)
            .count()
    }

    /// 结构与基线全部对齐。
    pub fn is_aligned(&self) -> bool {
        self.findings.is_empty()
    }

    /// 只有结构性错误才会阻止索引被使用。
    pub fn is_usable(&self) -> bool {
        self.errors() == 0
    }
}

/// 执行全量校验。只读：不修改索引、基线与账本。
pub fn validate(
    volume: &CodeVolume,
    meta: &MetaVolume,
    files: &[ManagedFile],
    baseline: Option<&Baseline>,
    config: &AociConfig,
) -> Report {
    let mut findings = Vec::new();
    let file_paths: BTreeSet<&str> = files.iter().map(|file| file.path.as_str()).collect();

    if !meta.dictionary.is_usable() {
        findings.push(Finding::error(
            "meta-dictionary-empty",
            config.meta_path.clone(),
            "Meta 卷未提供可用的 code 标签字典",
        ));
    }

    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut entry_paths: BTreeSet<String> = BTreeSet::new();
    for entry in &volume.entries {
        let identity = entry.identity();
        *seen.entry(identity.clone()).or_insert(0) += 1;
        entry_paths.insert(format!("{}{}", entry.dir, entry.file));

        if entry.file.contains('\\') || entry.dir.contains('\\') || entry.file.is_empty() {
            findings.push(Finding::error(
                "bad-identity",
                identity.clone(),
                "对象身份必须使用 `/` 分隔且文件名非空",
            ));
        }
        if let Err(error) = meta.check_tag(&entry.tag) {
            findings.push(Finding::error(
                "unknown-tag",
                identity.clone(),
                describe_tag_error(&error),
            ));
        }
        let quota = entry.tag.s_quota();
        if entry.s_len() > quota {
            findings.push(Finding::error(
                "s-quota-exceeded",
                identity.clone(),
                format!("S 字段 {} 字符，超过 {} 档配额 {}", entry.s_len(), entry.tag.importance, quota),
            ));
        }
        if entry.s.is_empty() && entry.tag.importance >= 7 {
            findings.push(Finding::warning(
                "empty-s",
                identity.clone(),
                "高重要性对象缺少 S 约束；若确实无不可推断约束，请写明理由而非留空",
            ));
        }
        for relation in &entry.r {
            if !relation.starts_with(crate::entry::CODE_PREFIX) {
                findings.push(Finding::error(
                    "bad-relation",
                    identity.clone(),
                    format!("关系 `{relation}` 缺少 `code:` 前缀"),
                ));
                continue;
            }
            let target = relation.trim_start_matches(crate::entry::CODE_PREFIX);
            if target == entry.identity().trim_start_matches(crate::entry::CODE_PREFIX) {
                findings.push(Finding::warning(
                    "self-relation",
                    identity.clone(),
                    "R 指向自身，不提供额外信息",
                ));
                continue;
            }
            if !file_paths.contains(target) {
                findings.push(Finding::error(
                    "relation-unresolved",
                    identity.clone(),
                    format!("关系目标 `{relation}` 不在当前托管范围内"),
                ));
            }
        }
    }

    for (identity, count) in &seen {
        if *count > 1 {
            findings.push(Finding::error(
                "duplicate-object",
                identity.clone(),
                format!("同一对象出现 {count} 次；每个对象只能有一个 owner 条目"),
            ));
        }
    }

    // 索引三卷自身是治理资产，不是业务对象：不要求条目，也不把残留条目判为 orphan。
    let index_assets: BTreeSet<&str> = [
        config.index_path.as_str(),
        config.meta_path.as_str(),
        config.code_path.as_str(),
    ]
    .into_iter()
    .collect();

    for path in &entry_paths {
        if index_assets.contains(path.as_str()) {
            continue;
        }
        if !file_paths.contains(path.as_str()) {
            findings.push(Finding::error(
                "orphan",
                format!("code:{path}"),
                "索引条目对应的文件不存在（对象已被删除或改名）",
            ));
        }
    }

    for path in &file_paths {
        if index_assets.contains(*path) {
            continue;
        }
        if !entry_paths.contains(*path) {
            findings.push(Finding::error("missing", *path, "受管文件尚未进入索引"));
        }
    }

    if let Some(baseline) = baseline {
        for file in files {
            if !baseline.files.contains_key(&file.path) {
                findings.push(Finding::warning(
                    "unbaselined",
                    file.path.clone(),
                    "文件不在基线中；执行 scan 建立基线",
                ));
            } else if !baseline.is_current(file, config.line_ending_tolerance) {
                findings.push(Finding::warning(
                    "stale",
                    file.path.clone(),
                    "文件内容相对基线已变化，需要更新对应条目",
                ));
            }
        }
        for path in baseline.files.keys() {
            if !files.iter().any(|file| &file.path == path) {
                findings.push(Finding::warning(
                    "baseline-removed",
                    path.clone(),
                    "基线中的文件已不在托管范围；确认条目与基线需要清理",
                ));
            }
        }
        for identity in baseline.entries.keys() {
            if !volume.entries.iter().any(|entry| &entry.identity() == identity) {
                findings.push(Finding::warning(
                    "entry-removed",
                    identity.clone(),
                    "基线记录过该条目但索引中已不存在",
                ));
            }
        }
    } else {
        findings.push(Finding::warning(
            "no-baseline",
            crate::baseline::BASELINE_PATH,
            "尚未建立基线；此时无法判定 stale",
        ));
    }

    findings.sort_by(|left, right| {
        (left.severity, left.code, &left.path)
            .cmp(&(right.severity, right.code, &right.path))
    });

    Report {
        findings,
        entry_count: volume.entries.len(),
        file_count: files.len(),
    }
}

fn describe_tag_error(error: &TagError) -> String {
    error.to_string()
}

/// 索引条目与文件清单的对齐摘要。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub entry_count: usize,
    pub file_count: usize,
    pub errors: usize,
    pub warnings: usize,
    pub stale: usize,
    pub missing: usize,
    pub orphan: usize,
    pub aligned: bool,
}

impl Status {
    /// 从校验报告派生状态。
    pub fn from_report(report: &Report) -> Self {
        Self {
            entry_count: report.entry_count,
            file_count: report.file_count,
            errors: report.errors(),
            warnings: report.warnings(),
            stale: report.count_code("stale"),
            missing: report.count_code("missing"),
            orphan: report.count_code("orphan"),
            aligned: report.is_aligned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{validate, Severity};
    use crate::baseline::Baseline;
    use crate::config::AociConfig;
    use crate::entry::Entry;
    use crate::inventory::ManagedFile;
    use crate::tag::Tag;
    use crate::volume::{CodeVolume, MetaVolume};

    const META: &str = "#AOCI-META-VOLUME: 1
#[Tag dictionary: code]
#A Layer: C-共享基础 D-领域逻辑 Z-其他
#B Module: G-跨域通用 B-核心业务
#E Scale: L-大>400 M-中200-400 S-小100-200 T-微<100
";

    fn meta() -> MetaVolume {
        MetaVolume::parse(META).expect("meta")
    }

    fn file(path: &str) -> ManagedFile {
        ManagedFile {
            path: path.to_owned(),
            size: 10,
            sha256: "a".repeat(64),
            normalized_sha256: "a".repeat(64),
        }
    }

    fn entry(dir: &str, name: &str, tag: &str) -> Entry {
        Entry {
            dir: dir.to_owned(),
            file: name.to_owned(),
            tag: Tag::parse(tag).expect("tag"),
            f: "职责".to_owned(),
            r: Vec::new(),
            a: Vec::new(),
            s: "约束".to_owned(),
        }
    }

    #[test]
    fn aligned_index_has_no_findings() {
        let files = vec![file("crates/a/src/lib.rs")];
        let volume = CodeVolume {
            entries: vec![entry("crates/a/src/", "lib.rs", "DG7T")],
        };
        let baseline = Baseline::capture(&files, &volume, None);
        let report = validate(&volume, &meta(), &files, Some(&baseline), &AociConfig::default());
        assert!(report.is_aligned(), "{:?}", report.findings);
        assert_eq!(report.entry_count, 1);
        assert_eq!(report.file_count, 1);
    }

    #[test]
    fn index_assets_do_not_require_entries() {
        let files = vec![
            file("aoci.txt"),
            file("aoci.meta.txt"),
            file("aoci.code.txt"),
            file("a.rs"),
        ];
        let volume = CodeVolume {
            entries: vec![entry("", "a.rs", "DG7T")],
        };
        let baseline = Baseline::capture(&files, &volume, None);
        let report = validate(&volume, &meta(), &files, Some(&baseline), &AociConfig::default());
        assert!(report.is_aligned(), "{:?}", report.findings);
        assert_eq!(report.entry_count, 1);
        assert_eq!(report.file_count, 4);
    }

    #[test]
    fn detects_missing_and_orphan() {
        let files = vec![file("a.rs"), file("b.rs")];
        let volume = CodeVolume {
            entries: vec![entry("", "a.rs", "DG7T"), entry("", "gone.rs", "DG7T")],
        };
        let baseline = Baseline::capture(&files, &volume, None);
        let report = validate(&volume, &meta(), &files, Some(&baseline), &AociConfig::default());
        assert_eq!(report.count_code("missing"), 1);
        assert_eq!(report.count_code("orphan"), 1);
        assert!(!report.is_usable());
        assert!(report
            .findings
            .iter()
            .any(|finding| finding.severity == Severity::Error && finding.path == "b.rs"));
    }

    #[test]
    fn rejects_unknown_tag_and_quota_overflow() {
        let files = vec![file("a.rs"), file("b.rs")];
        let mut oversized = entry("", "b.rs", "DG3T");
        oversized.s = "长".repeat(51);
        let volume = CodeVolume {
            entries: vec![entry("", "a.rs", "QY9L"), oversized],
        };
        let report = validate(&volume, &meta(), &files, None, &AociConfig::default());
        assert_eq!(report.count_code("unknown-tag"), 1);
        assert_eq!(report.count_code("s-quota-exceeded"), 1);
    }

    #[test]
    fn detects_unresolved_relation_and_duplicate() {
        let files = vec![file("a.rs")];
        let mut first = entry("", "a.rs", "DG7T");
        first.r = vec!["code:missing.rs".to_owned()];
        let volume = CodeVolume {
            entries: vec![first, entry("", "a.rs", "DG7T")],
        };
        let report = validate(&volume, &meta(), &files, None, &AociConfig::default());
        assert_eq!(report.count_code("relation-unresolved"), 1);
        assert_eq!(report.count_code("duplicate-object"), 1);
    }

    #[test]
    fn detects_stale_after_content_change() {
        let files = vec![file("a.rs")];
        let volume = CodeVolume {
            entries: vec![entry("", "a.rs", "DG7T")],
        };
        let baseline = Baseline::capture(&files, &volume, None);
        let mut changed = files.clone();
        changed[0].normalized_sha256 = "b".repeat(64);
        changed[0].sha256 = "b".repeat(64);
        let report = validate(&volume, &meta(), &changed, Some(&baseline), &AociConfig::default());
        assert_eq!(report.count_code("stale"), 1);
        assert!(!report.is_aligned());
        assert!(report.is_usable());
    }

    #[test]
    fn line_ending_only_change_is_tolerated() {
        let files = vec![file("a.rs")];
        let volume = CodeVolume {
            entries: vec![entry("", "a.rs", "DG7T")],
        };
        let baseline = Baseline::capture(&files, &volume, None);
        let mut crlf = files.clone();
        crlf[0].sha256 = "c".repeat(64);
        let report = validate(&volume, &meta(), &crlf, Some(&baseline), &AociConfig::default());
        assert_eq!(report.count_code("stale"), 0);

        let strict = AociConfig {
            line_ending_tolerance: false,
            ..AociConfig::default()
        };
        let report = validate(&volume, &meta(), &crlf, Some(&baseline), &strict);
        assert_eq!(report.count_code("stale"), 1);
    }
}
