//! `.aoci/config.json`：托管范围、布局路径与治理开关。

use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// 配置目录名。
pub const AOCI_DIR: &str = ".aoci";
/// 配置文件路径（相对仓库根）。
pub const CONFIG_PATH: &str = ".aoci/config.json";
/// 默认 Root 清单路径。
pub const DEFAULT_INDEX_PATH: &str = "aoci.txt";
/// 默认 Meta 卷路径。
pub const DEFAULT_META_PATH: &str = "aoci.meta.txt";
/// 默认 Code 卷路径。
pub const DEFAULT_CODE_PATH: &str = "aoci.code.txt";

/// 配置读取错误。
#[derive(Debug)]
pub enum ConfigError {
    Io(std::io::Error),
    Json(serde_json::Error),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "读取配置失败: {error}"),
            Self::Json(error) => write!(formatter, "解析配置失败: {error}"),
        }
    }
}

impl std::error::Error for ConfigError {}

impl From<std::io::Error> for ConfigError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for ConfigError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

/// 认知集合的本地策略。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AociConfig {
    pub version: u32,
    pub locale: String,
    pub index_path: String,
    pub meta_path: String,
    pub code_path: String,
    /// 非空时只有命中任一 glob 的文件进入托管范围。
    pub include_globs: Vec<String>,
    /// 任意层级都要跳过的目录名。
    pub exclude_dirs: Vec<String>,
    /// 只在仓库根跳过的目录名。
    pub exclude_root_dirs: Vec<String>,
    /// 按文件名跳过的 glob。
    pub exclude_files: Vec<String>,
    /// 按扩展名跳过（不含点）。
    pub exclude_exts: Vec<String>,
    /// 是否容忍仅行尾差异（CRLF ↔ LF）不算 stale。
    pub line_ending_tolerance: bool,
    /// 是否追加本地账本。
    pub ledger_enabled: bool,
}

impl Default for AociConfig {
    fn default() -> Self {
        Self {
            version: 2,
            locale: "zh-CN".to_owned(),
            index_path: DEFAULT_INDEX_PATH.to_owned(),
            meta_path: DEFAULT_META_PATH.to_owned(),
            code_path: DEFAULT_CODE_PATH.to_owned(),
            include_globs: Vec::new(),
            exclude_dirs: vec![
                "target".to_owned(),
                "node_modules".to_owned(),
                "__pycache__".to_owned(),
                ".git".to_owned(),
            ],
            exclude_root_dirs: vec!["dist".to_owned(), "build".to_owned(), "tmp".to_owned()],
            exclude_files: vec!["*.log".to_owned(), "*.tmp".to_owned(), "*.bak".to_owned()],
            exclude_exts: vec!["png".to_owned(), "jpg".to_owned(), "lock".to_owned()],
            line_ending_tolerance: true,
            ledger_enabled: true,
        }
    }
}

impl AociConfig {
    /// 从仓库根读取配置；缺失时返回默认值。
    pub fn load(root: &Path) -> Result<Self, ConfigError> {
        let path = root.join(CONFIG_PATH);
        if !path.is_file() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(&path)?;
        Ok(serde_json::from_str(&text)?)
    }

    /// 判断目录是否被排除；点目录（含 `.aoci` 自身状态）一律不进入索引，
    /// 仅 `.cargo` 例外：其中的构建配置属于仓库契约，需要被认知索引覆盖。
    pub fn is_dir_excluded(&self, name: &str, at_root: bool) -> bool {
        if name.starts_with('.') && name != ".cargo" {
            return true;
        }
        if self.exclude_dirs.iter().any(|item| item == name) {
            return true;
        }
        at_root && self.exclude_root_dirs.iter().any(|item| item == name)
    }

    /// 判断文件是否在托管范围内。
    pub fn is_file_managed(&self, relative: &str, name: &str) -> bool {
        if let Some((_, ext)) = name.rsplit_once('.') {
            if !ext.is_empty() && self.exclude_exts.iter().any(|item| item == ext) {
                return false;
            }
        }
        if self
            .exclude_files
            .iter()
            .any(|pattern| crate::inventory::glob_match(pattern, name))
        {
            return false;
        }
        if self.include_globs.is_empty() {
            return true;
        }
        self.include_globs
            .iter()
            .any(|pattern| crate::inventory::glob_match(pattern, relative))
    }
}

#[cfg(test)]
mod tests {
    use super::AociConfig;

    #[test]
    fn defaults_cover_build_outputs() {
        let config = AociConfig::default();
        assert!(config.is_dir_excluded("target", false));
        assert!(config.is_dir_excluded("node_modules", false));
        assert!(config.is_dir_excluded(".git", true));
        assert!(!config.is_dir_excluded(".cargo", true));
        assert!(!config.is_dir_excluded("crates", true));
        assert!(!config.exclude_exts.contains(&"rs".to_owned()));
    }

    #[test]
    fn include_globs_limit_scope() {
        let config = AociConfig {
            include_globs: vec!["crates/**/*.rs".to_owned()],
            ..AociConfig::default()
        };
        assert!(config.is_file_managed("crates/a/src/lib.rs", "lib.rs"));
        assert!(config.is_file_managed("crates/lib.rs", "lib.rs"));
        assert!(!config.is_file_managed("docs/a.md", "a.md"));
    }

    #[test]
    fn excludes_by_extension_and_name() {
        let config = AociConfig::default();
        assert!(!config.is_file_managed("tests/fixtures/screen.png", "screen.png"));
        assert!(!config.is_file_managed("run.log", "run.log"));
        assert!(config.is_file_managed("Cargo.toml", "Cargo.toml"));
        assert!(config.is_file_managed(".gitignore", ".gitignore"));
        assert!(config.is_file_managed("LICENSE", "LICENSE"));
    }
}
