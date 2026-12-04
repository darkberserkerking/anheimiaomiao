//! 认知卷读写：Root 清单、Meta 字典与 Code 条目卷。
//!
//! Volumes v1 布局：`aoci.txt`（Root）+ `aoci.meta.txt`（Meta）+ `aoci.code.txt`（Code）。
//! `/<repository>` 是占位符，代表持有索引的检出根，绝非真实路径。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::entry::{Entry, EntryError};
use crate::tag::{Tag, TagDictionary, TagError};

/// Code 卷首行。
pub const CODE_HEADER: &str = "#AOCI-CODE-VOLUME: 1";
/// Meta 卷首行。
pub const META_HEADER: &str = "#AOCI-META-VOLUME: 1";
/// Root 清单首行。
pub const ROOT_HEADER: &str = "#AOCI-ROOT-MANIFEST: 1";
/// 段根占位符。
pub const REPOSITORY_PLACEHOLDER: &str = "<repository>";

/// 卷解析错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VolumeError {
    /// 首行不是预期版本头。
    Header { expected: String, found: String },
    /// 条目出现在任何目录段之前。
    EntryBeforeSection(String),
    /// 目录段格式非法。
    Section(String),
    /// 条目解析失败。
    Entry(EntryError),
    /// Root 清单缺少必要的卷声明。
    MissingVolume(String),
}

impl fmt::Display for VolumeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Header { expected, found } => {
                write!(formatter, "卷头不匹配：期望 `{expected}`，实际 `{found}`")
            }
            Self::EntryBeforeSection(line) => write!(formatter, "条目出现在目录段之前: {line}"),
            Self::Section(line) => write!(formatter, "目录段格式非法: {line}"),
            Self::Entry(error) => write!(formatter, "{error}"),
            Self::MissingVolume(id) => write!(formatter, "Root 清单缺少卷声明: {id}"),
        }
    }
}

impl std::error::Error for VolumeError {}

impl From<EntryError> for VolumeError {
    fn from(error: EntryError) -> Self {
        Self::Entry(error)
    }
}

/// Code 卷：按目录段组织的条目集合。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CodeVolume {
    pub entries: Vec<Entry>,
}

impl CodeVolume {
    /// 解析 Code 卷正文。空文本视为空卷（索引尚未建立）。
    pub fn parse(text: &str) -> Result<Self, VolumeError> {
        if text.trim().is_empty() {
            return Ok(Self::default());
        }
        let mut entries = Vec::new();
        let mut dir: Option<String> = None;
        let mut header_seen = false;
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            if !header_seen {
                if line != CODE_HEADER {
                    return Err(VolumeError::Header {
                        expected: CODE_HEADER.to_owned(),
                        found: line.to_owned(),
                    });
                }
                header_seen = true;
                continue;
            }
            if line.starts_with("===/") {
                dir = Some(parse_section(line)?);
                continue;
            }
            if line.starts_with('#') {
                continue;
            }
            let current = dir
                .as_ref()
                .ok_or_else(|| VolumeError::EntryBeforeSection(line.to_owned()))?;
            entries.push(Entry::parse_line(current, line)?);
        }
        if !header_seen {
            return Err(VolumeError::Header {
                expected: CODE_HEADER.to_owned(),
                found: String::new(),
            });
        }
        Ok(Self { entries })
    }

    /// 按对象身份查找条目。
    pub fn get(&self, identity: &str) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|entry| entry.identity() == identity)
    }

    /// 确定性渲染：根段在前，其余目录段字典序；段内按文件名排序。
    pub fn render(&self) -> String {
        let mut sections: BTreeMap<&str, Vec<&Entry>> = BTreeMap::new();
        for entry in &self.entries {
            sections.entry(entry.dir.as_str()).or_default().push(entry);
        }

        let mut text = String::from(CODE_HEADER);
        text.push('\n');
        let mut dirs: Vec<&&str> = sections.keys().collect();
        dirs.sort_by_key(|dir| (!dir.is_empty(), **dir));
        for dir in dirs {
            let mut items = sections.get(*dir).expect("section exists").to_vec();
            items.sort_by(|left, right| left.file.cmp(&right.file));
            text.push('\n');
            text.push_str("===/");
            text.push_str(REPOSITORY_PLACEHOLDER);
            let trimmed = dir.trim_end_matches('/');
            if !trimmed.is_empty() {
                text.push('/');
                text.push_str(trimmed);
            }
            text.push_str("/===\n");
            for entry in items {
                text.push_str(&entry.render_line());
                text.push('\n');
            }
        }

        if self.entries.is_empty() {
            text.push('\n');
            text.push_str("===/");
            text.push_str(REPOSITORY_PLACEHOLDER);
            text.push_str("/===\n");
        }
        text
    }
}

fn parse_section(line: &str) -> Result<String, VolumeError> {
    let inner = line
        .strip_prefix("===/")
        .and_then(|value| value.strip_suffix("/==="))
        .ok_or_else(|| VolumeError::Section(line.to_owned()))?;
    let rest = inner
        .strip_prefix(REPOSITORY_PLACEHOLDER)
        .ok_or_else(|| VolumeError::Section(line.to_owned()))?;
    let rest = rest.trim_matches('/');
    if rest.is_empty() {
        return Ok(String::new());
    }
    Ok(format!("{rest}/"))
}

/// Meta 卷：标签字典与撰写契约。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MetaVolume {
    pub dictionary: TagDictionary,
    /// 原始 S 配额声明，供展示。
    pub s_quota_line: String,
    /// FRAS 字段数量（当前仅支持 2）。
    pub fras_discipline: u32,
}

impl MetaVolume {
    /// 解析 Meta 卷正文，只取 `code` 字典。
    pub fn parse(text: &str) -> Result<Self, VolumeError> {
        let mut first = true;
        let mut volume = Self {
            fras_discipline: 2,
            ..Self::default()
        };
        let mut in_code_dictionary = false;
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            if first {
                if line != META_HEADER {
                    return Err(VolumeError::Header {
                        expected: META_HEADER.to_owned(),
                        found: line.to_owned(),
                    });
                }
                first = false;
                continue;
            }
            if line.starts_with("#[Tag dictionary:") {
                in_code_dictionary = line.contains("code");
                continue;
            }
            if let Some(value) = line.strip_prefix("#FRAS-Discipline:") {
                volume.fras_discipline = value.trim().parse().unwrap_or(2);
                continue;
            }
            if line.starts_with("#S配额") || line.starts_with("#S quota") {
                volume.s_quota_line = line.to_owned();
                continue;
            }
            if !in_code_dictionary {
                continue;
            }
            let (target, value) = match line.split_once(':') {
                Some((key, value)) => (key.trim(), value.trim()),
                None => continue,
            };
            let letters = parse_letter_dictionary(value);
            match target {
                "#A Layer" => volume.dictionary.layers = letters,
                "#B Module" => volume.dictionary.modules = letters,
                "#E Scale" => volume.dictionary.scales = letters,
                "#D Axis" => {
                    volume.dictionary.axis_declared = !letters.is_empty();
                }
                _ => {}
            }
        }
        if volume.s_quota_line.is_empty() {
            volume.s_quota_line = "#S quota: C9-8≤600 C7-4≤200 C3-1≤50".to_owned();
        }
        Ok(volume)
    }

    /// 解析并校验条目标签。
    pub fn check_tag(&self, tag: &Tag) -> Result<(), TagError> {
        tag.validate(&self.dictionary)
    }
}

fn parse_letter_dictionary(value: &str) -> BTreeSet<char> {
    value
        .split_whitespace()
        .filter_map(|token| token.split_once('-').map(|(letter, _)| letter))
        .filter_map(|letter| letter.chars().next())
        .filter(|letter| letter.is_ascii_uppercase())
        .collect()
}

/// Root 清单中的一条卷声明。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeDecl {
    pub id: String,
    pub kind: String,
    pub path: String,
    pub state: String,
}

/// Root 清单。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RootManifest {
    pub format_version: String,
    pub locale: String,
    pub project: String,
    pub volumes: Vec<VolumeDecl>,
}

impl RootManifest {
    /// 解析 Root 清单。
    pub fn parse(text: &str) -> Result<Self, VolumeError> {
        let mut manifest = Self::default();
        let mut first = true;
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            if first {
                if line != ROOT_HEADER {
                    return Err(VolumeError::Header {
                        expected: ROOT_HEADER.to_owned(),
                        found: line.to_owned(),
                    });
                }
                first = false;
                continue;
            }
            if let Some(value) = line.strip_prefix("#Format-Version:") {
                manifest.format_version = value.trim().to_owned();
            } else if let Some(value) = line.strip_prefix("#Locale:") {
                manifest.locale = value.trim().to_owned();
            } else if let Some(value) = line.strip_prefix("#Project:") {
                manifest.project = value.trim().to_owned();
            } else if let Some(value) = line.strip_prefix("#Volume:") {
                let mut decl = VolumeDecl {
                    id: String::new(),
                    kind: String::new(),
                    path: String::new(),
                    state: String::new(),
                };
                for token in value.split_whitespace() {
                    if let Some((key, item)) = token.split_once('=') {
                        match key {
                            "id" => decl.id = item.to_owned(),
                            "kind" => decl.kind = item.to_owned(),
                            "path" => decl.path = item.to_owned(),
                            "state" => decl.state = item.to_owned(),
                            _ => {}
                        }
                    }
                }
                if !decl.id.is_empty() {
                    manifest.volumes.push(decl);
                }
            }
        }
        Ok(manifest)
    }

    /// 取指定卷声明。
    pub fn volume(&self, id: &str) -> Option<&VolumeDecl> {
        self.volumes.iter().find(|decl| decl.id == id)
    }

    /// 校验必需的卷声明是否齐全。
    pub fn require(&self, ids: &[&str]) -> Result<(), VolumeError> {
        for id in ids {
            if self.volume(id).is_none() {
                return Err(VolumeError::MissingVolume((*id).to_owned()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{CodeVolume, MetaVolume, RootManifest, VolumeError, CODE_HEADER};
    use crate::entry::Entry;

    const META: &str = "#AOCI-META-VOLUME: 1
#Object-Protocol: repository-cognition-object/v2
#FRAS-Discipline: 2
#S配额: C9-8≤600 C7-4≤200 C3-1≤50
#[Tag dictionary: code]
#A Layer: C-共享基础 D-领域逻辑 Z-其他
#B Module: G-跨域通用 B-核心业务 P-持久化
#E Scale: L-大>400 M-中200-400 S-小100-200 T-微<100
#[Tag dictionary: database]
#A Layer: E-实体主表
#B Module: G-跨域通用
#E Scale: L-大>400
";

    const ROOT: &str = "#AOCI-ROOT-MANIFEST: 1
#Format-Version: cognition-volumes/v1
#Locale: zh-CN
#Project: demo
#Global-Invariants: -
#Volume: id=meta kind=meta path=aoci.meta.txt format=meta-v1 depends=- state=enabled
#Volume: id=code kind=code path=aoci.code.txt format=object-fras-v2 depends=meta state=enabled
";

    fn entry(dir: &str, file: &str) -> Entry {
        Entry {
            dir: dir.to_owned(),
            file: file.to_owned(),
            tag: crate::tag::Tag::parse("CG7S").expect("tag"),
            f: "职责".to_owned(),
            r: vec!["code:a.rs".to_owned()],
            a: Vec::new(),
            s: "约束".to_owned(),
        }
    }

    #[test]
    fn parses_meta_dictionary_for_code_only() {
        let meta = MetaVolume::parse(META).expect("meta");
        assert!(meta.dictionary.layers.contains(&'C'));
        assert!(meta.dictionary.layers.contains(&'D'));
        assert!(!meta.dictionary.layers.contains(&'E'));
        assert!(meta.dictionary.modules.contains(&'G'));
        assert!(meta.dictionary.scales.contains(&'T'));
        assert!(!meta.dictionary.axis_declared);
        assert_eq!(meta.fras_discipline, 2);
        assert!(meta.dictionary.is_usable());
    }

    #[test]
    fn parses_root_manifest_volumes() {
        let root = RootManifest::parse(ROOT).expect("root");
        assert_eq!(root.project, "demo");
        assert_eq!(root.locale, "zh-CN");
        assert_eq!(root.volumes.len(), 2);
        assert_eq!(root.volume("code").expect("code").path, "aoci.code.txt");
        assert!(root.require(&["meta", "code"]).is_ok());
        assert!(matches!(
            root.require(&["database"]),
            Err(VolumeError::MissingVolume(_))
        ));
    }

    #[test]
    fn renders_and_reparses_deterministically() {
        let volume = CodeVolume {
            entries: vec![entry("crates/b/", "z.rs"), entry("", "a.rs"), entry("crates/b/", "a.rs")],
        };
        let text = volume.render();
        assert!(text.starts_with(CODE_HEADER));
        let root_index = text.find("===/<repository>/===").expect("root section");
        let dir_index = text.find("===/<repository>/crates/b/===").expect("dir section");
        assert!(root_index < dir_index);
        let reparsed = CodeVolume::parse(&text).expect("reparse");
        assert_eq!(reparsed.entries.len(), volume.entries.len());
        // 渲染是规范序：再渲染一次必须逐字节相同（幂等）。
        assert_eq!(reparsed.render(), text);
    }

    #[test]
    fn rejects_entries_before_section() {
        let text = format!("{CODE_HEADER}\na.rs[CG7S]: F:x | R:- | A:- | S:-\n");
        assert!(matches!(
            CodeVolume::parse(&text),
            Err(VolumeError::EntryBeforeSection(_))
        ));
    }

    #[test]
    fn rejects_wrong_header() {
        assert!(matches!(
            CodeVolume::parse("a.rs[CG7S]: F:x | R:- | A:- | S:-"),
            Err(VolumeError::Header { .. })
        ));
    }

    #[test]
    fn empty_volume_renders_root_section_only() {
        let text = CodeVolume::default().render();
        assert!(text.contains("===/<repository>/==="));
        assert!(CodeVolume::parse(&text).expect("parse").entries.is_empty());
    }
}
