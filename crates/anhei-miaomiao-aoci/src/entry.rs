//! FRAS 条目：对象的职责（F）、强关系（R）、对外契约（A）、不可推断约束（S）。
//!
//! 行格式：`basename[TAG]: F:… | R:code:path,… | A:符号,… | S:…`
//! 空字段写 `-`；` | ` 为字段分隔符，不得出现在字段正文中。

use std::fmt;

use crate::tag::{Tag, TagError};

/// 关系字段的前缀：所有 R 关系必须指向同一认知集合内的对象。
pub const CODE_PREFIX: &str = "code:";

/// 条目错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryError {
    /// 缺少 `[tag]` 或 `:`。
    Shape(String),
    /// 标签非法。
    Tag(TagError),
    /// 缺少 F 字段或字段顺序错误。
    Field(String),
}

impl fmt::Display for EntryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shape(text) => write!(formatter, "条目结构非法: {text}"),
            Self::Tag(error) => write!(formatter, "条目标签非法: {error}"),
            Self::Field(text) => write!(formatter, "条目字段非法: {text}"),
        }
    }
}

impl std::error::Error for EntryError {}

impl From<TagError> for EntryError {
    fn from(error: TagError) -> Self {
        Self::Tag(error)
    }
}

/// 一个受管对象的认知条目。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// 相对仓库根的目录，根目录为空串。
    pub dir: String,
    /// 文件名（basename）。
    pub file: String,
    pub tag: Tag,
    /// 核心职责。
    pub f: String,
    /// 修改时必须一并查看的对象身份，形如 `code:path/to/file`。
    pub r: Vec<String>,
    /// 外部可依赖的接口、命令、格式或可观测契约。
    pub a: Vec<String>,
    /// 无法从结构推断且绝不能搞错的信息。
    pub s: String,
}

impl Entry {
    /// 规范对象身份，如 `code:crates/x/src/lib.rs`。
    pub fn identity(&self) -> String {
        format!("{CODE_PREFIX}{}{}", self.dir, self.file)
    }

    /// 渲染为索引行。
    pub fn render_line(&self) -> String {
        format!(
            "{}[{}]: F:{} | R:{} | A:{} | S:{}",
            self.file,
            self.tag.render(),
            or_dash(&self.f),
            list_or_dash(&self.r),
            list_or_dash(&self.a),
            or_dash(&self.s)
        )
    }

    /// 解析一行条目；`dir` 来自所在目录段。
    pub fn parse_line(dir: &str, line: &str) -> Result<Self, EntryError> {
        let open = line
            .find('[')
            .ok_or_else(|| EntryError::Shape(line.to_owned()))?;
        let close = line[open..]
            .find(']')
            .map(|offset| offset + open)
            .ok_or_else(|| EntryError::Shape(line.to_owned()))?;
        let file = line[..open].trim();
        if file.is_empty() {
            return Err(EntryError::Shape(line.to_owned()));
        }
        let tag = Tag::parse(line[open + 1..close].trim())?;

        let remainder = line[close + 1..].trim_start();
        let remainder = remainder
            .strip_prefix(':')
            .ok_or_else(|| EntryError::Shape(line.to_owned()))?
            .trim();

        let fields: Vec<&str> = remainder.split(" | ").collect();
        if fields.len() != 4 {
            return Err(EntryError::Field(format!(
                "期望 F/R/A/S 四个字段，实际 {} 个",
                fields.len()
            )));
        }
        let mut f = String::new();
        let mut r = Vec::new();
        let mut a = Vec::new();
        let mut s = String::new();
        for (segment, expected) in fields.iter().zip(["F", "R", "A", "S"]) {
            let (key, value) = segment
                .split_once(':')
                .ok_or_else(|| EntryError::Field((*segment).to_owned()))?;
            if key.trim() != expected {
                return Err(EntryError::Field(format!(
                    "字段顺序必须是 F/R/A/S，实际遇到 `{}`",
                    key.trim()
                )));
            }
            let value = value.trim();
            match expected {
                "F" => f = clean(value),
                "R" => r = split_list(value),
                "A" => a = split_list(value),
                _ => s = clean(value),
            }
        }

        Ok(Self {
            dir: dir.to_owned(),
            file: file.to_owned(),
            tag,
            f,
            r,
            a,
            s,
        })
    }

    /// S 字段字符数。
    pub fn s_len(&self) -> usize {
        self.s.chars().count()
    }
}

fn or_dash(value: &str) -> &str {
    if value.is_empty() {
        "-"
    } else {
        value
    }
}

fn list_or_dash(values: &[String]) -> String {
    if values.is_empty() {
        "-".to_owned()
    } else {
        values.join(",")
    }
}

fn clean(value: &str) -> String {
    if value == "-" {
        String::new()
    } else {
        value.to_owned()
    }
}

fn split_list(value: &str) -> Vec<String> {
    if value == "-" || value.is_empty() {
        return Vec::new();
    }
    value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Entry, EntryError};

    const LINE: &str = "atomic.go[CG9L]: F:提供持久化替换 CAS | R:code:internal/fs/lock.go,code:internal/fs/atomic_exchange_linux.go | A:AtomicWrite,AtomicMoveCAS | S:并发竞争时保留第三方状态，绝不覆盖外部修改";

    #[test]
    fn parses_full_entry() {
        let entry = Entry::parse_line("internal/fs/", LINE).expect("valid entry");
        assert_eq!(entry.file, "atomic.go");
        assert_eq!(entry.identity(), "code:internal/fs/atomic.go");
        assert_eq!(entry.tag.render(), "CG9L");
        assert_eq!(entry.r.len(), 2);
        assert_eq!(entry.a, vec!["AtomicWrite", "AtomicMoveCAS"]);
        assert!(entry.s.starts_with("并发竞争"));
    }

    #[test]
    fn roundtrips_without_loss() {
        let entry = Entry::parse_line("crates/x/", LINE).expect("valid");
        let encoded = entry.render_line();
        let decoded = Entry::parse_line("crates/x/", &encoded).expect("reparse");
        assert_eq!(entry, decoded);
    }

    #[test]
    fn accepts_dash_placeholders() {
        let entry = Entry::parse_line("", "empty.rs[ZT1T]: F:占位 | R:- | A:- | S:-")
            .expect("placeholders");
        assert!(entry.r.is_empty());
        assert!(entry.a.is_empty());
        assert!(entry.s.is_empty());
        assert_eq!(entry.render_line(), "empty.rs[ZT1T]: F:占位 | R:- | A:- | S:-");
    }

    #[test]
    fn rejects_missing_section_and_fields() {
        assert!(matches!(
            Entry::parse_line("", "no-tag-line"),
            Err(EntryError::Shape(_))
        ));
        assert!(matches!(
            Entry::parse_line("", "a.rs[CG9T]: F:职责 | R:- | A:-"),
            Err(EntryError::Field(_))
        ));
        assert!(matches!(
            Entry::parse_line("", "a.rs[CG9T]: R:- | F:职责 | A:- | S:-"),
            Err(EntryError::Field(_))
        ));
    }

    #[test]
    fn rejects_unknown_field_key() {
        assert!(matches!(
            Entry::parse_line("", "a.rs[CG9T]: F:职责 | R:- | A:- | S:- | X:多余"),
            Err(EntryError::Field(_))
        ));
    }

    #[test]
    fn counts_s_characters() {
        let entry = Entry::parse_line("", "a.rs[CG9T]: F:职责 | R:- | A:- | S:中文").expect("valid");
        assert_eq!(entry.s_len(), 2);
    }
}
