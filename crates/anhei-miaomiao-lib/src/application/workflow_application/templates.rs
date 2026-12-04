//! 本地模板编排：保存/加载/列出，纯本地文件。

pub use anhei_miaomiao_workflow::templates::{TemplateStore, WorkflowTemplate};

use serde_json::Value;

use crate::interface::commands::CommandResult;

/// 保存模板。
pub fn save_template(store: &TemplateStore, template: &WorkflowTemplate) -> CommandResult<Value> {
    match store.save(template) {
        Ok(path) => CommandResult::ok(serde_json::json!({
            "id": template.id,
            "path": path.display().to_string(),
        })),
        Err(error) => CommandResult::failure(8, error.to_string(), Value::Null),
    }
}

/// 加载模板。
pub fn load_template(store: &TemplateStore, id: &str) -> CommandResult<WorkflowTemplate> {
    match store.load(id) {
        Ok(template) => CommandResult::ok(template),
        Err(error) => CommandResult::failure(
            8,
            error.to_string(),
            WorkflowTemplate::new(id, "", "", Default::default()),
        ),
    }
}

/// 列出模板。
pub fn list_templates(store: &TemplateStore) -> CommandResult<Vec<WorkflowTemplate>> {
    match store.list() {
        Ok(templates) => CommandResult::ok(templates),
        Err(error) => CommandResult::failure(8, error.to_string(), Vec::new()),
    }
}
