//! 受管文件清单：目录遍历、glob 过滤与内容指纹。

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::config::AociConfig;
use crate::sha256;

/// 一个受管文件的指纹。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedFile {
    /// 相对仓库根，统一使用 `/`。
    pub path: String,
    pub size: u64,
    /// 原始字节摘要。
    pub sha256: String,
    /// CRLF 归一化后的摘要；仅行尾变化时保持相同。
    pub normalized_sha256: String,
}

impl ManagedFile {
    /// 目录部分（含尾斜杠）；根目录为空串。
    pub fn dir(&self) -> String {
        match self.path.rsplit_once('/') {
            Some((dir, _)) => format!("{dir}/"),
            None => String::new(),
        }
    }

    /// 文件名。
    pub fn file(&self) -> &str {
        match self.path.rsplit_once('/') {
            Some((_, name)) => name,
            None => &self.path,
        }
    }

    /// 规范对象身份。
    pub fn identity(&self) -> String {
        format!("code:{}", self.path)
    }
}

/// 清单错误。
#[derive(Debug)]
pub enum InventoryError {
    Io(io::Error),
}

impl fmt::Display for InventoryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "扫描受管文件失败: {error}"),
        }
    }
}

impl std::error::Error for InventoryError {}

impl From<io::Error> for InventoryError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// 按配置扫描仓库，返回按路径排序的受管文件。
///
/// 二进制文件（含 NUL 字节）与不可读文件被静默跳过：索引只描述可读的文本资产。
pub fn scan(root: &Path, config: &AociConfig) -> Result<Vec<ManagedFile>, InventoryError> {
    let mut files = Vec::new();
    let mut stack: Vec<(std::path::PathBuf, String)> = vec![(root.to_path_buf(), String::new())];
    while let Some((directory, prefix)) = stack.pop() {
        let mut children: Vec<_> = fs::read_dir(&directory)?.collect::<Result<_, _>>()?;
        children.sort_by_key(|entry| entry.file_name());
        for child in children {
            let name = child.file_name().to_string_lossy().replace('\\', "/");
            let relative = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            let path = child.path();
            let metadata = match child.metadata() {
                Ok(value) => value,
                Err(_) => continue,
            };
            if metadata.is_dir() {
                if !config.is_dir_excluded(&name, prefix.is_empty()) {
                    stack.push((path, relative));
                }
                continue;
            }
            if !metadata.is_file() || !config.is_file_managed(&relative, &name) {
                continue;
            }
            let bytes = match fs::read(&path) {
                Ok(value) => value,
                Err(_) => continue,
            };
            if bytes.contains(&0) {
                continue;
            }
            let normalized = normalize_line_endings(&bytes);
            files.push(ManagedFile {
                path: relative,
                size: metadata.len(),
                sha256: sha256::hash_hex(&bytes),
                normalized_sha256: sha256::hash_hex(&normalized),
            });
        }
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(files)
}

/// 把 CRLF 归一化为 LF，用于「仅行尾变化」容忍。
pub fn normalize_line_endings(bytes: &[u8]) -> Vec<u8> {
    let mut normalized = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\r' && bytes.get(index + 1) == Some(&b'\n') {
            normalized.push(b'\n');
            index += 2;
        } else {
            normalized.push(bytes[index]);
            index += 1;
        }
    }
    normalized
}

/// 简化 glob：`**` 跨目录，`*` 段内任意字符，`?` 单字符。
pub fn glob_match(pattern: &str, path: &str) -> bool {
    let pattern: Vec<&str> = pattern.split('/').filter(|item| !item.is_empty()).collect();
    let path: Vec<&str> = path.split('/').filter(|item| !item.is_empty()).collect();
    match_segments(&pattern, &path)
}

fn match_segments(pattern: &[&str], path: &[&str]) -> bool {
    let Some((segment, rest)) = pattern.split_first() else {
        return path.is_empty();
    };
    if *segment == "**" {
        return (0..=path.len()).any(|skip| match_segments(rest, &path[skip..]));
    }
    let Some((first, tail)) = path.split_first() else {
        return false;
    };
    match_segment(segment, first) && match_segments(rest, tail)
}

fn match_segment(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0, 0);
    let mut star: Option<usize> = None;
    let mut mark = 0;
    while ti < text.len() {
        if pi < pattern.len() && (pattern[pi] == '?' || pattern[pi] == text[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < pattern.len() && pattern[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(position) = star {
            pi = position + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < pattern.len() && pattern[pi] == '*' {
        pi += 1;
    }
    pi == pattern.len()
}

#[cfg(test)]
mod tests {
    use super::{glob_match, normalize_line_endings, scan};
    use crate::config::AociConfig;
    use std::fs;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("aoci-inventory-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create");
        dir
    }

    #[test]
    fn glob_supports_double_star() {
        assert!(glob_match("crates/**/*.rs", "crates/a/src/lib.rs"));
        assert!(glob_match("crates/**/*.rs", "crates/lib.rs"));
        assert!(!glob_match("crates/**/*.rs", "docs/lib.rs"));
        assert!(glob_match("*.md", "README.md"));
        assert!(!glob_match("*.md", "docs/README.md"));
        assert!(glob_match("src/?.rs", "src/a.rs"));
        assert!(!glob_match("src/?.rs", "src/ab.rs"));
    }

    #[test]
    fn normalizes_crlf_only() {
        assert_eq!(normalize_line_endings(b"a\r\nb"), b"a\nb".to_vec());
        assert_eq!(normalize_line_endings(b"a\nb"), b"a\nb".to_vec());
        assert_eq!(normalize_line_endings(b"a\rb"), b"a\rb".to_vec());
    }

    #[test]
    fn scan_respects_excludes_and_is_sorted() {
        let dir = temp_dir("scan");
        fs::create_dir_all(dir.join("crates/x/src")).expect("mkdir");
        fs::create_dir_all(dir.join("target")).expect("mkdir");
        fs::write(dir.join("crates/x/src/lib.rs"), "fn a() {}\n").expect("write");
        fs::write(dir.join("README.md"), "# 标题\n").expect("write");
        fs::write(dir.join("target/out.rs"), "fn b() {}\n").expect("write");
        fs::write(dir.join("screen.png"), [0u8, 1, 2]).expect("write");

        let config = AociConfig::default();
        let files = scan(&dir, &config).expect("scan");
        let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(paths, vec!["README.md", "crates/x/src/lib.rs"]);
        assert_eq!(files[1].dir(), "crates/x/src/");
        assert_eq!(files[1].file(), "lib.rs");
        assert_eq!(files[1].identity(), "code:crates/x/src/lib.rs");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn include_globs_restrict_scope() {
        let dir = temp_dir("globs");
        fs::create_dir_all(dir.join("crates/a/src")).expect("mkdir");
        fs::create_dir_all(dir.join("docs")).expect("mkdir");
        fs::write(dir.join("crates/a/src/lib.rs"), "pub const A: u8 = 1;\n").expect("write");
        fs::write(dir.join("docs/note.md"), "笔记\n").expect("write");
        let config = AociConfig {
            include_globs: vec!["crates/**/*.rs".to_owned()],
            ..AociConfig::default()
        };
        let files = scan(&dir, &config).expect("scan");
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, "crates/a/src/lib.rs");
        let _ = fs::remove_dir_all(&dir);
    }
}
