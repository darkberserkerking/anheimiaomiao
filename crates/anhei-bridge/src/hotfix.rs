//! 热更数据与本地缓存回退（复刻原版 1.7/1.9「服务端热更 + 离线回退缓存与内置默认」）。
//!
//! 来源优先级：服务端（调用方取得并传入）> 上次缓存 > 内置默认；
//! 缓存采用「临时文件 + 原子替换」，损坏缓存视为不存在。

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/// 一份热更数据。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotfixDoc {
    #[serde(default)]
    pub version: u64,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub data: Value,
}

/// 数据来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotfixSource {
    Server,
    Cache,
    Builtin,
}

impl HotfixSource {
    pub fn id(self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::Cache => "cache",
            Self::Builtin => "builtin",
        }
    }
}

/// 解析来源：服务端可用就用服务端，否则缓存，否则内置。
pub fn pick(
    remote: Option<&HotfixDoc>,
    cache: Option<&HotfixDoc>,
    builtin: Option<&HotfixDoc>,
) -> Option<(HotfixDoc, HotfixSource)> {
    if let Some(doc) = remote {
        return Some((doc.clone(), HotfixSource::Server));
    }
    if let Some(doc) = cache {
        return Some((doc.clone(), HotfixSource::Cache));
    }
    builtin.map(|doc| (doc.clone(), HotfixSource::Builtin))
}

/// 校验热更名（只允许字母/数字/下划线/短横线，最长 64，避免路径穿越）。
pub fn validate_name(name: &str) -> Result<&str, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err("name 必填且不超过 64 字符".to_owned());
    }
    if !trimmed
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    {
        return Err("name 只允许字母、数字、下划线与短横线".to_owned());
    }
    Ok(trimmed)
}

/// 缓存文件路径：`<dir>/<name>.json`。
pub fn cache_path(dir: &Path, name: &str) -> Result<PathBuf, String> {
    Ok(dir.join(format!("{}.json", validate_name(name)?)))
}

/// 读取缓存；文件不存在或解析失败都按「无缓存」处理。
pub fn load_cache(dir: &Path, name: &str) -> Option<HotfixDoc> {
    let path = cache_path(dir, name).ok()?;
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// 原子写入缓存：先写 `.tmp` 再 rename，避免半截文件。
pub fn save_cache(dir: &Path, name: &str, doc: &HotfixDoc) -> Result<PathBuf, String> {
    let path = cache_path(dir, name)?;
    fs::create_dir_all(dir).map_err(|error| format!("创建缓存目录失败：{error}"))?;
    let temp = path.with_extension("json.tmp");
    let text = serde_json::to_string(doc).map_err(|error| format!("序列化缓存失败：{error}"))?;
    fs::write(&temp, text).map_err(|error| format!("写缓存临时文件失败：{error}"))?;
    fs::rename(&temp, &path).map_err(|error| {
        let _ = fs::remove_file(&temp);
        format!("替换缓存文件失败：{error}")
    })?;
    Ok(path)
}

/// 解析全部来源并（可选）把服务端结果写回缓存。
pub fn resolve(
    dir: &Path,
    name: &str,
    remote: Option<HotfixDoc>,
    builtin: Option<HotfixDoc>,
    persist: bool,
) -> Option<(HotfixDoc, HotfixSource, Option<PathBuf>)> {
    let cache = load_cache(dir, name);
    let (doc, source) = pick(remote.as_ref(), cache.as_ref(), builtin.as_ref())?;
    let mut written = None;
    if persist && source == HotfixSource::Server {
        written = save_cache(dir, name, &doc).ok();
    }
    Some((doc, source, written))
}

#[cfg(test)]
mod tests {
    use super::{load_cache, pick, resolve, save_cache, validate_name, HotfixDoc, HotfixSource};
    use serde_json::json;
    use std::path::PathBuf;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "anhei-hotfix-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn doc(version: u64, data: serde_json::Value) -> HotfixDoc {
        HotfixDoc {
            version,
            updated_at: format!("v{version}"),
            data,
        }
    }

    #[test]
    fn source_prefers_server_then_cache_then_builtin() {
        let server = doc(2, json!({"a": 1}));
        let cache = doc(1, json!({"a": 0}));
        let builtin = doc(0, json!({}));
        let (picked, source) = pick(Some(&server), Some(&cache), Some(&builtin)).expect("pick");
        assert_eq!(source, HotfixSource::Server);
        assert_eq!(picked.version, 2);
        let (_, source) = pick(None, Some(&cache), Some(&builtin)).expect("pick");
        assert_eq!(source, HotfixSource::Cache);
        let (_, source) = pick(None, None, Some(&builtin)).expect("pick");
        assert_eq!(source, HotfixSource::Builtin);
        assert!(pick(None, None, None).is_none());
    }

    #[test]
    fn rejects_path_traversal_names() {
        assert!(validate_name("schedule").is_ok());
        assert!(validate_name("season-boss_1").is_ok());
        assert!(validate_name("../evil").is_err());
        assert!(validate_name("a/b").is_err());
        assert!(validate_name("").is_err());
        assert!(validate_name(&"a".repeat(65)).is_err());
    }

    #[test]
    fn cache_roundtrip_and_corrupt_is_ignored() {
        let dir = temp_dir("roundtrip");
        let original = doc(7, json!({"worldBoss": "甲"}));
        let path = save_cache(&dir, "schedule", &original).expect("save");
        assert!(path.ends_with("schedule.json"));
        let loaded = load_cache(&dir, "schedule").expect("load");
        assert_eq!(loaded, original);
        std::fs::write(dir.join("broken.json"), "{not json").expect("write broken");
        assert!(load_cache(&dir, "broken").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_writes_server_result_and_falls_back_offline() {
        let dir = temp_dir("resolve");
        let remote = doc(3, json!({"phase": 2}));
        let (picked, source, written) =
            resolve(&dir, "schedule", Some(remote), None, true).expect("resolve");
        assert_eq!(source, HotfixSource::Server);
        assert_eq!(picked.version, 3);
        assert!(written.is_some());
        // 断网：远端为 None，应回退到刚才写入的缓存。
        let (picked, source, written) = resolve(&dir, "schedule", None, None, true).expect("resolve");
        assert_eq!(source, HotfixSource::Cache);
        assert_eq!(picked.version, 3);
        assert!(written.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_prefers_builtin_when_nothing_else() {
        let dir = temp_dir("builtin");
        let (picked, source, _) = resolve(
            &dir,
            "empty",
            None,
            Some(doc(0, json!({"fallback": true}))),
            true,
        )
        .expect("resolve");
        assert_eq!(source, HotfixSource::Builtin);
        assert_eq!(picked.data["fallback"], json!(true));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
