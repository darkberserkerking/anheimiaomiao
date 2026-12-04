//! 工作流命令：运行、演练与本地模板。

use anhei_miaomiao_domain::workflow::WorkflowIR;
use anhei_miaomiao_workflow::templates::{TemplateStore, WorkflowTemplate};
use anhei_miaomiao_workflow::{RunMode, RunReport};

use super::CommandResult;
use crate::application::workflow_application::{self, WorkflowService};

/// 运行工作流。
pub fn run_workflow(
    service: &WorkflowService,
    workflow: &WorkflowIR,
    mode: RunMode,
) -> CommandResult<RunReport> {
    service.run(workflow, mode)
}

/// 演练工作流。
pub fn dry_run_workflow(service: &WorkflowService, workflow: &WorkflowIR) -> CommandResult<RunReport> {
    service.dry_run(workflow)
}

/// 保存本地模板。
pub fn save_workflow_template(
    store: &TemplateStore,
    template: &WorkflowTemplate,
) -> CommandResult<serde_json::Value> {
    workflow_application::templates::save_template(store, template)
}

/// 加载本地模板。
pub fn load_workflow_template(
    store: &TemplateStore,
    id: &str,
) -> CommandResult<WorkflowTemplate> {
    workflow_application::templates::load_template(store, id)
}

/// 列出本地模板。
pub fn list_workflow_templates(
    store: &TemplateStore,
) -> CommandResult<Vec<WorkflowTemplate>> {
    workflow_application::templates::list_templates(store)
}
