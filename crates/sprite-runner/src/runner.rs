//! 运行器核心：解析运行参数并给出本地执行结果（不启动子进程、不联网）。

use serde::{Deserialize, Serialize};

/// 运行模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RunMode {
    /// 正常执行。
    Normal,
    /// 演练：只列出将要执行的步骤。
    DryRun,
}

/// 运行配置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunnerConfig {
    pub workflow_id: String,
    pub mode: RunMode,
}

impl RunnerConfig {
    /// 从命令行参数解析：`--workflow <id> [--dry-run]`。
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut workflow_id = None;
        let mut mode = RunMode::Normal;
        let mut iter = args.iter().skip(1);
        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--workflow" => {
                    workflow_id = Some(
                        iter.next()
                            .ok_or_else(|| "缺少 --workflow 的值".to_owned())?
                            .clone(),
                    );
                }
                "--dry-run" => mode = RunMode::DryRun,
                other => return Err(format!("未知参数: {other}")),
            }
        }
        let workflow_id = workflow_id.ok_or_else(|| "必须指定 --workflow".to_owned())?;
        if workflow_id.trim().is_empty() {
            return Err("工作流 id 不能为空".to_owned());
        }
        Ok(Self { workflow_id, mode })
    }
}

/// 运行结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOutcome {
    pub workflow_id: String,
    pub mode: RunMode,
    pub summary: String,
}

/// 本地运行（桩）：演练只返回计划，正常执行返回占位完成。
pub fn run(config: &RunnerConfig) -> RunOutcome {
    let summary = match config.mode {
        RunMode::DryRun => format!("演练：将执行工作流 {}", config.workflow_id),
        RunMode::Normal => format!("已执行工作流 {}", config.workflow_id),
    };
    RunOutcome {
        workflow_id: config.workflow_id.clone(),
        mode: config.mode,
        summary,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        std::iter::once("sprite-runner".to_owned())
            .chain(list.iter().map(|item| (*item).to_owned()))
            .collect()
    }

    #[test]
    fn parse_requires_workflow_id() {
        assert!(RunnerConfig::parse(&args(&[])).is_err());
        assert!(RunnerConfig::parse(&args(&["--workflow"])).is_err());
        assert!(RunnerConfig::parse(&args(&["--workflow", "  "])).is_err());
    }

    #[test]
    fn parse_dry_run_flag() {
        let config = RunnerConfig::parse(&args(&["--workflow", "wf-1", "--dry-run"])).expect("parse");
        assert_eq!(config.workflow_id, "wf-1");
        assert_eq!(config.mode, RunMode::DryRun);
    }

    #[test]
    fn run_dry_run_does_not_claim_execution() {
        let config = RunnerConfig {
            workflow_id: "wf-2".to_owned(),
            mode: RunMode::DryRun,
        };
        let outcome = run(&config);
        assert!(outcome.summary.starts_with("演练"));
    }

    #[test]
    fn run_normal_reports_execution() {
        let config = RunnerConfig {
            workflow_id: "wf-3".to_owned(),
            mode: RunMode::Normal,
        };
        assert!(run(&config).summary.contains("已执行"));
    }
}
