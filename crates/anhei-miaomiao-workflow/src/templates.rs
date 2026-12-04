//! 本地工作流模板：纯文件读写，无加密、无云端、无权益字段。

use anhei_miaomiao_domain::workflow::WorkflowIR;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// 本地模板。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowTemplate {
    pub id: String,
    pub name: String,
    pub description: String,
    pub ir: WorkflowIR,
}

impl WorkflowTemplate {
    /// 用 IR 创建模板。
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        description: impl Into<String>,
        ir: WorkflowIR,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            description: description.into(),
            ir,
        }
    }
}

/// 模板存储：每个模板一个 JSON 文件。
#[derive(Debug, Clone)]
pub struct TemplateStore {
    dir: PathBuf,
}

impl TemplateStore {
    /// 指定目录。
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// 默认用户模板目录名。
    pub fn default_dir() -> PathBuf {
        PathBuf::from("templates")
    }

    /// 保存模板（原子重命名）。
    pub fn save(&self, template: &WorkflowTemplate) -> io::Result<PathBuf> {
        fs::create_dir_all(&self.dir)?;
        let path = self.dir.join(format!("{}.json", safe_name(&template.id)));
        let text = serde_json::to_string_pretty(template).map_err(io::Error::other)?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, format!("{text}\n"))?;
        fs::rename(&tmp, &path)?;
        Ok(path)
    }

    /// 按 ID 加载模板。
    pub fn load(&self, id: &str) -> io::Result<WorkflowTemplate> {
        let path = self.dir.join(format!("{}.json", safe_name(id)));
        let text = fs::read_to_string(path)?;
        serde_json::from_str(&text).map_err(io::Error::other)
    }

    /// 列出模板元数据（按文件名排序）。
    pub fn list(&self) -> io::Result<Vec<WorkflowTemplate>> {
        if !self.dir.is_dir() {
            return Ok(Vec::new());
        }
        let mut templates = Vec::new();
        let mut paths: Vec<PathBuf> = fs::read_dir(&self.dir)?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .collect();
        paths.sort();
        for path in paths {
            let text = fs::read_to_string(&path)?;
            if let Ok(template) = serde_json::from_str::<WorkflowTemplate>(&text) {
                templates.push(template);
            }
        }
        Ok(templates)
    }

    /// 删除模板。
    pub fn delete(&self, id: &str) -> io::Result<()> {
        let path = self.dir.join(format!("{}.json", safe_name(id)));
        if path.exists() {
            fs::remove_file(path)?;
        }
        Ok(())
    }

    /// 目录引用。
    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

fn safe_name(id: &str) -> String {
    id.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{TemplateStore, WorkflowTemplate};
    use anhei_miaomiao_domain::workflow::{NodeKind, WorkflowIR, WorkflowNode};
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "anhei-workflow-template-{tag}-{}-{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn template(name: &str) -> WorkflowTemplate {
        WorkflowTemplate::new(
            "tpl-1",
            name,
            "本地模板",
            WorkflowIR {
                id: "wf-1".to_owned(),
                name: "流程".to_owned(),
                nodes: vec![WorkflowNode {
                    id: "n1".to_owned(),
                    kind: NodeKind::Timer,
                    name: "定时".to_owned(),
                    config: serde_json::json!({"intervalMs": 1000}),
                    timeout_ms: 0,
                }],
                ..WorkflowIR::default()
            },
        )
    }

    #[test]
    fn w5_chinese_name_roundtrips_without_cloud_fields() {
        let dir = temp_dir("roundtrip");
        let store = TemplateStore::new(&dir);
        store.save(&template("每日巡检")).expect("save");
        let loaded = store.load("tpl-1").expect("load");
        assert_eq!(loaded.name, "每日巡检");
        assert_eq!(loaded.ir.nodes[0].kind, NodeKind::Timer);
        let raw = fs::read_to_string(dir.join("tpl-1.json")).expect("read");
        for forbidden in ["encrypt", "cloud", "entitlement", "membership"] {
            assert!(!raw.contains(forbidden));
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn list_and_delete_templates() {
        let dir = temp_dir("list");
        let store = TemplateStore::new(&dir);
        store.save(&template("A")).expect("save");
        assert_eq!(store.list().expect("list").len(), 1);
        store.delete("tpl-1").expect("delete");
        assert!(store.list().expect("list").is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn default_dir_is_relative_and_local() {
        assert_eq!(TemplateStore::default_dir(), PathBuf::from("templates"));
    }
}
