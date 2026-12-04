//! 一键反和谐（本地资源替换）：只做**计划与校验**，默认不改写任何文件。
//!
//! 设计约束：本项目不内置任何第三方资源，也不猜测游戏安装路径。
//! 用户必须显式提供本地资源目录并确认；缺少条件时返回明确原因，绝不静默成功。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// 反和谐配置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AntiCensorConfig {
    /// 用户自备资源目录。
    pub resource_dir: Option<PathBuf>,
    /// 用户是否已确认风险。
    pub confirmed: bool,
}

/// 执行计划。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AntiCensorPlan {
    pub ready: bool,
    pub reason: String,
    /// 计划替换的文件名（相对资源目录）。
    pub files: Vec<String>,
}

/// 生成计划：只在目录存在、确认已勾选且能读到文件时才 ready。
pub fn plan(config: &AntiCensorConfig) -> AntiCensorPlan {
    if !config.confirmed {
        return AntiCensorPlan {
            ready: false,
            reason: "未确认风险：请先阅读提示并勾选确认".to_owned(),
            files: Vec::new(),
        };
    }
    let Some(dir) = &config.resource_dir else {
        return AntiCensorPlan {
            ready: false,
            reason: "未选择本地资源目录".to_owned(),
            files: Vec::new(),
        };
    };
    if !dir.is_dir() {
        return AntiCensorPlan {
            ready: false,
            reason: format!("资源目录不存在: {}", dir.display()),
            files: Vec::new(),
        };
    }
    let files = list_entries(dir);
    if files.is_empty() {
        return AntiCensorPlan {
            ready: false,
            reason: "资源目录为空".to_owned(),
            files,
        };
    }
    AntiCensorPlan {
        ready: true,
        reason: "已具备本地资源，可在确认后替换".to_owned(),
        files,
    }
}

fn list_entries(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| entry.file_name().to_str().map(|name| name.to_owned()))
        .collect();
    names.sort();
    names
}

/// 执行替换：当前实现**拒绝写入**，仅返回计划，避免在未验证环境改动游戏文件。
pub fn apply(config: &AntiCensorConfig) -> Result<AntiCensorPlan, String> {
    let plan = plan(config);
    if !plan.ready {
        return Err(plan.reason);
    }
    Err("当前版本只提供计划与校验，不自动改写游戏文件；请按计划手动替换".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("anticensor-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn unconfirmed_config_is_not_ready() {
        let plan = plan(&AntiCensorConfig::default());
        assert!(!plan.ready);
        assert!(plan.reason.contains("确认"));
    }

    #[test]
    fn missing_directory_is_reported() {
        let plan = plan(&AntiCensorConfig {
            resource_dir: Some(PathBuf::from("Z:/definitely/not/here")),
            confirmed: true,
        });
        assert!(!plan.ready);
        assert!(plan.reason.contains("不存在"));
    }

    #[test]
    fn empty_directory_is_reported() {
        let dir = temp_dir("empty");
        std::fs::create_dir_all(&dir).expect("mkdir");
        let plan = plan(&AntiCensorConfig {
            resource_dir: Some(dir.clone()),
            confirmed: true,
        });
        assert!(!plan.ready);
        assert!(plan.reason.contains("为空"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn populated_directory_lists_sorted_files() {
        let dir = temp_dir("full");
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join("b.dat"), b"x").expect("write");
        std::fs::write(dir.join("a.dat"), b"x").expect("write");
        let plan = plan(&AntiCensorConfig {
            resource_dir: Some(dir.clone()),
            confirmed: true,
        });
        assert!(plan.ready);
        assert_eq!(plan.files, vec!["a.dat".to_owned(), "b.dat".to_owned()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_refuses_to_write_even_when_ready() {
        let dir = temp_dir("apply");
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join("a.dat"), b"x").expect("write");
        let result = apply(&AntiCensorConfig {
            resource_dir: Some(dir.clone()),
            confirmed: true,
        });
        assert!(result.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
