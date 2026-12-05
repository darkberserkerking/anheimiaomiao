//! 工作流执行器：按 IR 边顺序执行节点，支持演练与中断。

use anhei_miaomiao_ai::{AiEngine, AiRequest};
use anhei_miaomiao_domain::workflow::{NodeKind, WorkflowIR, WorkflowNode};
use anhei_miaomiao_input::InputBackend;
use anhei_miaomiao_vision::{Region, VisionBackend};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::debug::DryRunReport;
use crate::ir::{self, validate};
use crate::text::{extract_first_number, render_template};
use crate::timing::random_delay_ms;

/// 运行模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RunMode {
    Normal,
    DryRun,
}

/// 运行结论。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RunStatus {
    Completed,
    Interrupted,
    Failed,
    /// 命中断点，受控暂停（复刻原版 1.6.3「断点调试」）。
    Paused,
}

/// 运行时状态增量，供 `runtime-state-delta` 事件使用。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStateDelta {
    pub node_id: String,
    pub kind: String,
    pub phase: String,
    pub detail: String,
}

/// 单个节点的产出。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeOutput {
    pub node_id: String,
    pub kind: String,
    pub value: Value,
}

/// 运行报告。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunReport {
    pub status: RunStatus,
    pub entered: Vec<String>,
    pub deltas: Vec<RuntimeStateDelta>,
    pub outputs: Vec<NodeOutput>,
    pub dry_run: Option<DryRunReport>,
    /// 因断点暂停时停在该节点。
    #[serde(default)]
    pub paused_at: Option<String>,
    pub errors: Vec<String>,
}

impl RunReport {
    fn failed(message: impl Into<String>) -> Self {
        Self {
            status: RunStatus::Failed,
            entered: Vec::new(),
            deltas: Vec::new(),
            outputs: Vec::new(),
            dry_run: None,
            paused_at: None,
            errors: vec![message.into()],
        }
    }
}

/// 工作流事件出口。
pub trait WorkflowSink: Send + Sync {
    fn emit_delta(&self, delta: &RuntimeStateDelta);
    fn emit_notification(&self, content: &str);
}

/// 记录型事件出口。
#[derive(Debug, Default)]
pub struct RecordingSink {
    deltas: Mutex<Vec<RuntimeStateDelta>>,
    notifications: Mutex<Vec<String>>,
}

impl RecordingSink {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn deltas(&self) -> Vec<RuntimeStateDelta> {
        self.deltas.lock().unwrap_or_else(|error| error.into_inner()).clone()
    }

    pub fn notifications(&self) -> Vec<String> {
        self.notifications
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }
}

impl WorkflowSink for RecordingSink {
    fn emit_delta(&self, delta: &RuntimeStateDelta) {
        self.deltas
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(delta.clone());
    }

    fn emit_notification(&self, content: &str) {
        self.notifications
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(content.to_owned());
    }
}

/// 中断标志。
pub trait InterruptFlag: Send + Sync {
    fn is_interrupted(&self) -> bool;
}

/// 工作流执行器。
pub struct Runner {
    vision: Arc<dyn VisionBackend>,
    ai: Arc<dyn AiEngine>,
    input: Arc<dyn InputBackend>,
    sink: Arc<dyn WorkflowSink>,
    debug: Option<Arc<crate::debug::DebugLog>>,
}

impl Runner {
    /// 创建执行器。
    pub fn new(
        vision: Arc<dyn VisionBackend>,
        ai: Arc<dyn AiEngine>,
        input: Arc<dyn InputBackend>,
        sink: Arc<dyn WorkflowSink>,
    ) -> Self {
        Self {
            vision,
            ai,
            input,
            sink,
            debug: None,
        }
    }

    /// 挂接调试日志（节点进入/退出/跳过/断点/错误都会记录相对时间线）。
    pub fn with_debug(mut self, log: Arc<crate::debug::DebugLog>) -> Self {
        self.debug = Some(log);
        self
    }

    fn debug_record(&self, node: &WorkflowNode, status: &str, detail: &str, at_ms: u64) {
        if let Some(log) = &self.debug {
            log.record_at(node.id.clone(), kind_name(node.kind), status, detail, at_ms);
        }
    }

    /// 无中断运行。
    pub fn run(&self, workflow: &WorkflowIR, mode: RunMode) -> RunReport {
        self.run_with_interrupt(workflow, mode, &NeverInterrupted)
    }

    /// 带中断运行。
    pub fn run_with_interrupt(
        &self,
        workflow: &WorkflowIR,
        mode: RunMode,
        interrupt: &dyn InterruptFlag,
    ) -> RunReport {
        self.run_impl(workflow, mode, interrupt, None)
    }

    /// 从指定节点开始运行（复刻原版 1.6.3「从选中节点运行」）。
    pub fn run_from(&self, workflow: &WorkflowIR, mode: RunMode, start_node: &str) -> RunReport {
        self.run_from_with_interrupt(workflow, mode, start_node, &NeverInterrupted)
    }

    /// 从指定节点开始并带中断运行。
    pub fn run_from_with_interrupt(
        &self,
        workflow: &WorkflowIR,
        mode: RunMode,
        start_node: &str,
        interrupt: &dyn InterruptFlag,
    ) -> RunReport {
        if !workflow.nodes.iter().any(|node| node.id == start_node) {
            return RunReport::failed(format!("起始节点不存在：{start_node}"));
        }
        self.run_impl(workflow, mode, interrupt, Some(start_node))
    }

    fn run_impl(
        &self,
        workflow: &WorkflowIR,
        mode: RunMode,
        interrupt: &dyn InterruptFlag,
        start: Option<&str>,
    ) -> RunReport {
        if let Err(error) = validate(workflow) {
            return RunReport::failed(error.to_string());
        }
        let plan = plan_nodes(workflow);
        if mode == RunMode::DryRun {
            return RunReport {
                status: RunStatus::Completed,
                entered: Vec::new(),
                deltas: Vec::new(),
                outputs: Vec::new(),
                dry_run: Some(plan),
                paused_at: None,
                errors: Vec::new(),
            };
        }

        let by_id: HashMap<&str, &WorkflowNode> = workflow
            .nodes
            .iter()
            .map(|node| (node.id.as_str(), node))
            .collect();
        let outgoing = adjacency(workflow);
        let mut queue: VecDeque<String> = roots(workflow).into();
        if let Some(start) = start {
            queue.clear();
            queue.push_back(start.to_owned());
        } else if queue.is_empty() {
            if let Some(first) = workflow.nodes.first() {
                queue.push_back(first.id.clone());
            }
        }

        let mut entered = Vec::new();
        let mut deltas = Vec::new();
        let mut outputs = Vec::new();
        let mut loop_counts: HashMap<String, u64> = HashMap::new();
        let mut timers: HashMap<String, Instant> = HashMap::new();
        let mut steps = 0_usize;
        let mut last_output: Option<Value> = None;
        let mut edge_counts: HashMap<(String, String, String), u64> = HashMap::new();
        let run_started = Instant::now();

        while let Some(node_id) = queue.pop_front() {
            if interrupt.is_interrupted() {
                let _ = self.input.release_all();
                return RunReport {
                    status: RunStatus::Interrupted,
                    entered,
                    deltas,
                    outputs,
                    dry_run: None,
                    paused_at: None,
                    errors: vec!["工作流已中断".to_owned()],
                };
            }
            steps += 1;
            if steps > 10_000 {
                let _ = self.input.release_all();
                return RunReport {
                    status: RunStatus::Failed,
                    entered,
                    deltas,
                    outputs,
                    dry_run: None,
                    paused_at: None,
                    errors: vec!["工作流步数超过安全上限".to_owned()],
                };
            }
            let Some(node) = by_id.get(node_id.as_str()).copied() else {
                return RunReport::failed(format!("节点 {node_id} 不存在"));
            };
            let kind = kind_name(node.kind);
            let at_ms = run_started.elapsed().as_millis() as u64;
            if node.config.get("breakpoint").and_then(Value::as_bool) == Some(true) {
                let paused = RuntimeStateDelta {
                    node_id: node.id.clone(),
                    kind: kind.to_owned(),
                    phase: "paused".to_owned(),
                    detail: "已停在断点".to_owned(),
                };
                self.sink.emit_delta(&paused);
                deltas.push(paused);
                self.debug_record(node, "paused", "已停在断点", at_ms);
                return RunReport {
                    status: RunStatus::Paused,
                    entered,
                    deltas,
                    outputs,
                    dry_run: None,
                    paused_at: Some(node.id.clone()),
                    errors: Vec::new(),
                };
            }
            if node.config.get("disabled").and_then(Value::as_bool) == Some(true) {
                let skipped = RuntimeStateDelta {
                    node_id: node.id.clone(),
                    kind: kind.to_owned(),
                    phase: "skipped".to_owned(),
                    detail: "节点已禁用".to_owned(),
                };
                self.sink.emit_delta(&skipped);
                deltas.push(skipped);
                self.debug_record(node, "skipped", "节点已禁用", at_ms);
                // 条件分支禁用后不猜走向，直接结束该分支；其它节点按默认出边直通下游。
                if node.kind != NodeKind::Condition {
                    for edge in outgoing.get(node.id.as_str()).cloned().unwrap_or_default() {
                        queue.push_back(edge.to.clone());
                    }
                }
                continue;
            }
            entered.push(node.id.clone());
            let entered_delta = RuntimeStateDelta {
                node_id: node.id.clone(),
                kind: kind.to_owned(),
                phase: "entered".to_owned(),
                detail: node.name.clone(),
            };
            self.sink.emit_delta(&entered_delta);
            deltas.push(entered_delta.clone());
            self.debug_record(node, "entered", &node.name, at_ms);

            let input_value = last_output.clone();
            let output = match self.execute(node, input_value.as_ref(), &loop_counts, &mut timers) {
                Ok(output) => output,
                Err(message) => {
                    self.debug_record(node, "error", &message, run_started.elapsed().as_millis() as u64);
                    let _ = self.input.release_all();
                    return RunReport {
                        status: RunStatus::Failed,
                        entered,
                        deltas,
                        outputs,
                        dry_run: None,
                        paused_at: None,
                        errors: vec![format!("节点 {}: {message}", node.id)],
                    };
                }
            };
            let exited_delta = RuntimeStateDelta {
                node_id: node.id.clone(),
                kind: kind.to_owned(),
                phase: "exited".to_owned(),
                detail: summary(&output.value),
            };
            self.sink.emit_delta(&exited_delta);
            deltas.push(exited_delta);
            self.debug_record(node, "exited", &summary(&output.value), run_started.elapsed().as_millis() as u64);
            last_output = Some(output.value.clone());
            outputs.push(output);

            if node.kind == NodeKind::Stop {
                return RunReport {
                    status: RunStatus::Completed,
                    entered,
                    deltas,
                    outputs,
                    dry_run: None,
                    paused_at: None,
                    errors: Vec::new(),
                };
            }

            let next = select_next(node, &outgoing, input_value.as_ref(), &mut loop_counts);
            for target in next {
                let edge = outgoing
                    .get(node.id.as_str())
                    .and_then(|edges| edges.iter().find(|edge| edge.to == target))
                    .copied();
                if let Some(edge) = edge {
                    if edge.back_edge {
                        let key = (
                            edge.from.clone(),
                            edge.to.clone(),
                            edge.from_port.clone(),
                        );
                        let count = edge_counts.entry(key).or_insert(0);
                        *count += 1;
                        if edge.max_retries > 0 && *count > edge.max_retries {
                            let limited = RuntimeStateDelta {
                                node_id: node.id.clone(),
                                kind: kind.to_owned(),
                                phase: "retry-limited".to_owned(),
                                detail: format!(
                                    "回边 {}→{} 已达重试上限 {}",
                                    edge.from, edge.to, edge.max_retries
                                ),
                            };
                            self.sink.emit_delta(&limited);
                            deltas.push(limited);
                            self.debug_record(
                                node,
                                "retry-limited",
                                &format!("回边 {}→{} 达上限", edge.from, edge.to),
                                run_started.elapsed().as_millis() as u64,
                            );
                            continue;
                        }
                    }
                }
                queue.push_back(target);
            }
        }

        RunReport {
            status: RunStatus::Completed,
            entered,
            deltas,
            outputs,
            dry_run: None,
            paused_at: None,
            errors: Vec::new(),
        }
    }

    fn execute(
        &self,
        node: &WorkflowNode,
        last_output: Option<&Value>,
        loop_counts: &HashMap<String, u64>,
        timers: &mut HashMap<String, Instant>,
    ) -> Result<NodeOutput, String> {
        let value = match node.kind {
            NodeKind::Timer => json!({
                "fired": true,
                "intervalMs": ir::config_u64(node, "intervalMs").unwrap_or(0),
            }),
            NodeKind::VisionFindText => {
                let text = ir::config_string(node, "text").unwrap_or_default();
                let found = self.vision.find_text(
                    &text,
                    ir::config_region(node),
                    Duration::from_millis(node.timeout_ms.max(1)),
                );
                match found {
                    Some(found) => json!({
                        "found": true,
                        "x": found.x,
                        "y": found.y,
                        "text": found.text,
                        "confidence": found.confidence,
                    }),
                    None => json!({"found": false, "text": text}),
                }
            }
            NodeKind::VisionFindImage => {
                let template = ir::config_string(node, "template").unwrap_or_default();
                let found = self.vision.find_image(
                    &template,
                    ir::config_region(node),
                    Duration::from_millis(node.timeout_ms.max(1)),
                );
                match found {
                    Some(found) => json!({"found": true, "x": found.x, "y": found.y}),
                    None => json!({"found": false}),
                }
            }
            NodeKind::VisionReadSlotGrid => {
                let slots = ir::config_u64(node, "slots").unwrap_or(6) as usize;
                let grid = self.vision.read_slot_grid(
                    slots,
                    ir::config_region(node),
                    Duration::from_millis(node.timeout_ms.max(1)),
                );
                let occupied = grid.cells.iter().filter(|cell| cell.is_some()).count();
                json!({"occupied": occupied, "slots": grid.cells.len()})
            }
            NodeKind::AiJudge => {
                let choices = ir::config_strings(node, "choices");
                let request = AiRequest::new(
                    last_output.cloned().unwrap_or(Value::Null),
                    choices,
                    ir::config_string(node, "instructions").unwrap_or_default(),
                )
                .map_err(|error| error.to_string())?;
                let decision = self.ai.judge(&request).map_err(|error| error.to_string())?;
                json!({
                    "choice": decision.choice,
                    "confidence": decision.confidence,
                    "probabilities": decision.probabilities,
                })
            }
            NodeKind::Notify => {
                let content = ir::config_string(node, "content").unwrap_or_default();
                self.sink.emit_notification(&content);
                json!({"notified": true, "content": content})
            }
            NodeKind::Condition => {
                json!({"result": evaluate_condition(node, last_output)})
            }
            NodeKind::Loop => {
                let iteration = loop_counts.get(&node.id).copied().unwrap_or(0);
                json!({"iteration": iteration})
            }
            NodeKind::Stop => json!({"stopped": true}),
            NodeKind::Delay => {
                let min_ms = ir::config_u64(node, "minMs")
                    .or_else(|| ir::config_u64(node, "delayMs"))
                    .unwrap_or(0);
                let max_ms = ir::config_u64(node, "maxMs").unwrap_or(min_ms);
                let seed = node.id.bytes().fold(0x9E37_79B9_7F4A_7C15u64, |acc, byte| {
                    acc.wrapping_mul(1099511628211).wrapping_add(u64::from(byte))
                }) ^ std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|value| value.as_nanos() as u64)
                    .unwrap_or(0);
                let delayed_ms = random_delay_ms(min_ms, max_ms, seed);
                std::thread::sleep(Duration::from_millis(delayed_ms));
                json!({ "delayedMs": delayed_ms, "minMs": min_ms.min(max_ms), "maxMs": min_ms.max(max_ms) })
            }
            NodeKind::TimerStart => {
                let name = ir::config_string(node, "name").unwrap_or_else(|| "default".to_owned());
                timers.insert(name.clone(), Instant::now());
                json!({ "timer": name, "started": true })
            }
            NodeKind::TimerStop => {
                let name = ir::config_string(node, "name").unwrap_or_else(|| "default".to_owned());
                let elapsed_ms = timers.get(&name).map(|started| started.elapsed().as_millis() as u64);
                json!({ "timer": name, "elapsedMs": elapsed_ms, "running": elapsed_ms.is_some() })
            }
            NodeKind::TextTemplate => {
                let template = ir::config_string(node, "template").unwrap_or_default();
                let mut variables = node
                    .config
                    .get("vars")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                if !variables.contains_key("t") {
                    if let Some(text) = text_of(last_output) {
                        variables.insert("t".to_owned(), Value::String(text));
                    }
                }
                json!({ "text": render_template(&template, &variables) })
            }
            NodeKind::TextInput => {
                let text = ir::config_string(node, "text")
                    .or_else(|| text_of(last_output))
                    .unwrap_or_default();
                if text.is_empty() {
                    return Err("文本输入节点缺少文本".to_owned());
                }
                let interval_ms = ir::config_u64(node, "intervalMs").unwrap_or(0).min(500);
                self.input
                    .type_text(&text, interval_ms)
                    .map_err(|error| format!("文本输入失败：{error}"))?;
                json!({
                    "typed": true,
                    "length": text.chars().count(),
                    "intervalMs": interval_ms,
                })
            }
            NodeKind::TextToNumber => {
                let text = ir::config_string(node, "text")
                    .or_else(|| text_of(last_output))
                    .unwrap_or_default();
                match extract_first_number(&text) {
                    Some(value) => json!({ "value": value, "found": true, "text": text }),
                    None => json!({ "value": Value::Null, "found": false, "text": text }),
                }
            }
            NodeKind::Unknown => return Err("未知节点类型".to_owned()),
        };
        Ok(NodeOutput {
            node_id: node.id.clone(),
            kind: kind_name(node.kind).to_owned(),
            value,
        })
    }
}

/// 永不中断。
#[derive(Debug, Clone, Copy, Default)]
pub struct NeverInterrupted;

impl InterruptFlag for NeverInterrupted {
    fn is_interrupted(&self) -> bool {
        false
    }
}

/// 节点类型名。
pub fn kind_name(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Timer => "timer",
        NodeKind::VisionFindText => "visionFindText",
        NodeKind::VisionFindImage => "visionFindImage",
        NodeKind::VisionReadSlotGrid => "visionReadSlotGrid",
        NodeKind::AiJudge => "aiJudge",
        NodeKind::Notify => "notify",
        NodeKind::Condition => "condition",
        NodeKind::Loop => "loop",
        NodeKind::Stop => "stop",
        NodeKind::Delay => "delay",
        NodeKind::TimerStart => "timerStart",
        NodeKind::TimerStop => "timerStop",
        NodeKind::TextTemplate => "textTemplate",
        NodeKind::TextToNumber => "textToNumber",
        NodeKind::TextInput => "textInput",
        NodeKind::Unknown => "unknown",
    }
}

fn adjacency(workflow: &WorkflowIR) -> HashMap<&str, Vec<&anhei_miaomiao_domain::workflow::WorkflowEdge>> {
    let mut map: HashMap<&str, Vec<_>> = HashMap::new();
    for edge in &workflow.edges {
        map.entry(edge.from.as_str()).or_default().push(edge);
    }
    map
}

fn roots(workflow: &WorkflowIR) -> Vec<String> {
    let targets: HashSet<&str> = workflow.edges.iter().map(|edge| edge.to.as_str()).collect();
    let sources: HashSet<&str> = workflow.edges.iter().map(|edge| edge.from.as_str()).collect();
    let connected: Vec<String> = workflow
        .nodes
        .iter()
        .filter(|node| {
            !targets.contains(node.id.as_str()) && sources.contains(node.id.as_str())
        })
        .map(|node| node.id.clone())
        .collect();
    if !connected.is_empty() {
        return connected;
    }
    workflow
        .nodes
        .iter()
        .filter(|node| !targets.contains(node.id.as_str()))
        .map(|node| node.id.clone())
        .collect()
}

fn plan_nodes(workflow: &WorkflowIR) -> DryRunReport {
    let by_id: HashMap<&str, &WorkflowNode> = workflow
        .nodes
        .iter()
        .map(|node| (node.id.as_str(), node))
        .collect();
    let outgoing = adjacency(workflow);
    let mut planned = Vec::new();
    let mut seen = BTreeSet::new();
    let mut queue: VecDeque<String> = roots(workflow).into();
    if queue.is_empty() {
        if let Some(first) = workflow.nodes.first() {
            queue.push_back(first.id.clone());
        }
    }
    while let Some(id) = queue.pop_front() {
        if !seen.insert(id.clone()) {
            continue;
        }
        if by_id.contains_key(id.as_str()) {
            planned.push(id.clone());
        }
        if let Some(edges) = outgoing.get(id.as_str()) {
            for edge in edges {
                queue.push_back(edge.to.clone());
            }
        }
    }
    let unreachable = workflow
        .nodes
        .iter()
        .filter(|node| !seen.contains(&node.id))
        .map(|node| node.id.clone())
        .collect();
    DryRunReport { planned, unreachable }
}

fn text_of(output: Option<&Value>) -> Option<String> {
    match output? {
        Value::String(text) => Some(text.clone()),
        Value::Object(map) => map
            .get("text")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| map.get("value").map(|value| value.to_string())),
        other => Some(other.to_string()),
    }
}

fn evaluate_condition(node: &WorkflowNode, last_output: Option<&Value>) -> bool {
    let path = ir::config_string(node, "path").unwrap_or_else(|| "found".to_owned());
    let expected = node.config.get("equals").cloned();
    let actual = last_output.and_then(|value| value.pointer(&format!("/{path}")));
    match (actual, expected) {
        (Some(actual), Some(expected)) => *actual == expected,
        (Some(actual), None) => actual.as_bool().or_else(|| actual.as_u64().map(|n| n > 0)).unwrap_or(false),
        _ => false,
    }
}

fn select_next(
    node: &WorkflowNode,
    outgoing: &HashMap<&str, Vec<&anhei_miaomiao_domain::workflow::WorkflowEdge>>,
    last_output: Option<&Value>,
    loop_counts: &mut HashMap<String, u64>,
) -> Vec<String> {
    let edges = outgoing.get(node.id.as_str()).cloned().unwrap_or_default();
    if edges.is_empty() {
        return Vec::new();
    }
    match node.kind {
        NodeKind::Condition => {
            let result = evaluate_condition(node, last_output);
            let port = if result { "true" } else { "false" };
            let selected: Vec<String> = edges
                .iter()
                .filter(|edge| edge.from_port == port)
                .map(|edge| edge.to.clone())
                .collect();
            if selected.is_empty() {
                edges.iter().map(|edge| edge.to.clone()).collect()
            } else {
                selected
            }
        }
        NodeKind::Loop => {
            let limit = ir::config_u64(node, "iterations").unwrap_or(1);
            let count = loop_counts.entry(node.id.clone()).or_insert(0);
            let port = if *count < limit {
                *count += 1;
                "body"
            } else {
                "exit"
            };
            let selected: Vec<String> = edges
                .iter()
                .filter(|edge| edge.from_port == port)
                .map(|edge| edge.to.clone())
                .collect();
            if selected.is_empty() {
                edges.iter().map(|edge| edge.to.clone()).collect()
            } else {
                selected
            }
        }
        _ => edges.iter().map(|edge| edge.to.clone()).collect(),
    }
}

fn summary(value: &Value) -> String {
    let text = value.to_string();
    if text.len() > 120 {
        format!("{}…", &text[..120])
    } else {
        text
    }
}

/// 视觉区域辅助：默认全屏。
pub fn default_region() -> Region {
    Region::full(1280, 800)
}

#[cfg(test)]
mod tests {
    use super::{
        kind_name, InterruptFlag, NeverInterrupted, RecordingSink, RunMode, RunReport, RunStatus,
        Runner,
    };
    use anhei_miaomiao_ai::{AiDecision, MockAi};
    use anhei_miaomiao_domain::workflow::{NodeKind, WorkflowEdge, WorkflowIR, WorkflowNode};
    use anhei_miaomiao_input::{InputBackend, MockBackend};
    use anhei_miaomiao_vision::{Found, Region, SlotGrid, StubResponses, StubVision};
    use serde_json::json;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    fn node(id: &str, kind: NodeKind, config: serde_json::Value) -> WorkflowNode {
        WorkflowNode {
            id: id.to_owned(),
            kind,
            name: id.to_owned(),
            config,
            timeout_ms: 100,
        }
    }

    fn edge(from: &str, to: &str) -> WorkflowEdge {
        WorkflowEdge {
            from: from.to_owned(),
            to: to.to_owned(),
            from_port: String::new(),
            to_port: String::new(),
                    back_edge: false,
            max_retries: 0,
        }
    }

    fn chain() -> WorkflowIR {
        WorkflowIR {
            id: "wf".to_owned(),
            name: "链路".to_owned(),
            nodes: vec![
                node("timer", NodeKind::Timer, json!({"intervalMs": 1})),
                node("grid", NodeKind::VisionReadSlotGrid, json!({"slots": 3})),
                node(
                    "ai",
                    NodeKind::AiJudge,
                    json!({"choices": ["keep", "salvage"], "instructions": "按价值"}),
                ),
                node("notify", NodeKind::Notify, json!({"content": "完成"})),
                node("stop", NodeKind::Stop, json!({})),
            ],
            edges: vec![
                edge("timer", "grid"),
                edge("grid", "ai"),
                edge("ai", "notify"),
                edge("notify", "stop"),
            ],
            ..WorkflowIR::default()
        }
    }

    fn runner() -> (Runner, Arc<RecordingSink>, Arc<MockAi>, Arc<MockBackend>) {
        let vision = Arc::new(StubVision::new(StubResponses {
            grid: vec![Some(Found::at(1.0, 1.0, 1.0)), None, Some(Found::at(2.0, 2.0, 1.0))],
            ..StubResponses::default()
        }));
        let ai = Arc::new(MockAi::with_decision(AiDecision {
            choice: "keep".to_owned(),
            confidence: 1.0,
            probabilities: vec![1.0, 0.0],
        }));
        let input = Arc::new(MockBackend::default());
        let sink = Arc::new(RecordingSink::new());
        (
            Runner::new(vision, ai.clone(), input.clone(), sink.clone()),
            sink,
            ai,
            input,
        )
    }

    #[test]
    fn w1_chain_runs_in_order_and_emits_deltas() {
        let (runner, sink, ai, _input) = runner();
        let report = runner.run(&chain(), RunMode::Normal);
        assert_eq!(report.status, RunStatus::Completed, "{:?}", report.errors);
        assert_eq!(report.entered, vec!["timer", "grid", "ai", "notify", "stop"]);
        assert_eq!(report.outputs.len(), 5);
        assert_eq!(sink.deltas().iter().filter(|delta| delta.phase == "entered").count(), 5);
        assert_eq!(sink.notifications(), vec!["完成"]);
        assert_eq!(ai.calls(), 1);
    }

    #[test]
    fn w2_dry_run_has_no_side_effects() {
        let (runner, sink, ai, input) = runner();
        let report = runner.run(&chain(), RunMode::DryRun);
        let dry = report.dry_run.expect("dry run report");
        assert_eq!(dry.planned, vec!["timer", "grid", "ai", "notify", "stop"]);
        assert_eq!(report.status, RunStatus::Completed);
        assert_eq!(ai.calls(), 0);
        assert!(input.events().is_empty());
        assert!(sink.deltas().is_empty());
        assert!(sink.notifications().is_empty());
    }

    #[test]
    fn w2_unreachable_nodes_are_reported() {
        let mut workflow = chain();
        workflow.nodes.push(node("orphan", NodeKind::Stop, json!({})));
        let (runner, _, _, _) = runner();
        let report = runner.run(&workflow, RunMode::DryRun);
        assert_eq!(report.dry_run.expect("dry").unreachable, vec!["orphan"]);
    }

    #[test]
    fn w3_invalid_ai_choice_count_fails_before_execution() {
        let mut workflow = chain();
        workflow.nodes[2].config = json!({"choices": ["a","b","c","d","e","f","g","h","i"]});
        let (runner, sink, ai, _) = runner();
        let report = runner.run(&workflow, RunMode::Normal);
        assert_eq!(report.status, RunStatus::Failed);
        assert!(report.errors[0].contains("选项须 2~8"));
        assert_eq!(ai.calls(), 0);
        assert!(sink.deltas().is_empty());
    }

    #[test]
    fn w6_interrupt_releases_backends_without_hanging() {
        let (runner, _sink, _ai, input) = runner();
        input.down(16).expect("down");
        let interrupted = Arc::new(AtomicBool::new(true));
        struct Flag(Arc<AtomicBool>);
        impl InterruptFlag for Flag {
            fn is_interrupted(&self) -> bool {
                self.0.load(Ordering::SeqCst)
            }
        }
        let report = runner.run_with_interrupt(&chain(), RunMode::Normal, &Flag(interrupted));
        assert_eq!(report.status, RunStatus::Interrupted);
        assert!(report.entered.is_empty());
        assert!(input.pressed_keys().is_empty());
    }

    #[test]
    fn stop_node_ends_execution() {
        let (runner, _, _, _) = runner();
        let report = runner.run(&chain(), RunMode::Normal);
        assert_eq!(report.entered.last().map(String::as_str), Some("stop"));
    }

    #[test]
    fn unknown_node_is_rejected() {
        let workflow = WorkflowIR {
            nodes: vec![node("x", NodeKind::Unknown, json!({}))],
            ..WorkflowIR::default()
        };
        let (runner, _, _, _) = runner();
        let report = runner.run(&workflow, RunMode::Normal);
        assert_eq!(report.status, RunStatus::Failed);
    }

    #[test]
    fn condition_selects_true_branch() {
        let workflow = WorkflowIR {
            nodes: vec![
                node("timer", NodeKind::Timer, json!({})),
                node("condition", NodeKind::Condition, json!({"path": "fired", "equals": true})),
                node("yes", NodeKind::Stop, json!({})),
                node("no", NodeKind::Notify, json!({"content": "no"})),
            ],
            edges: vec![
                edge("timer", "condition"),
                WorkflowEdge {
                    from: "condition".to_owned(),
                    to: "yes".to_owned(),
                    from_port: "true".to_owned(),
                    to_port: String::new(),
                                    back_edge: false,
                    max_retries: 0,
                },
                WorkflowEdge {
                    from: "condition".to_owned(),
                    to: "no".to_owned(),
                    from_port: "false".to_owned(),
                    to_port: String::new(),
                                    back_edge: false,
                    max_retries: 0,
                },
            ],
            ..WorkflowIR::default()
        };
        let (runner, sink, _, _) = runner();
        let report = runner.run(&workflow, RunMode::Normal);
        assert_eq!(report.status, RunStatus::Completed);
        assert!(report.entered.contains(&"yes".to_owned()));
        assert!(!report.entered.contains(&"no".to_owned()));
        assert!(sink.notifications().is_empty());
    }

    #[test]
    fn loop_iterates_configured_times() {
        let workflow = WorkflowIR {
            nodes: vec![
                node("loop", NodeKind::Loop, json!({"iterations": 2})),
                node("body", NodeKind::Timer, json!({})),
                node("stop", NodeKind::Stop, json!({})),
            ],
            edges: vec![
                WorkflowEdge {
                    from: "loop".to_owned(),
                    to: "body".to_owned(),
                    from_port: "body".to_owned(),
                    to_port: String::new(),
                                    back_edge: false,
                    max_retries: 0,
                },
                WorkflowEdge {
                    from: "loop".to_owned(),
                    to: "stop".to_owned(),
                    from_port: "exit".to_owned(),
                    to_port: String::new(),
                                    back_edge: false,
                    max_retries: 0,
                },
                edge("body", "loop"),
            ],
            ..WorkflowIR::default()
        };
        let (runner, _, _, _) = runner();
        let report = runner.run(&workflow, RunMode::Normal);
        assert_eq!(report.status, RunStatus::Completed);
        assert_eq!(report.entered.iter().filter(|id| *id == "body").count(), 2);
    }

    #[test]
    fn kind_names_are_stable() {
        assert_eq!(kind_name(NodeKind::Timer), "timer");
        assert_eq!(kind_name(NodeKind::Stop), "stop");
        assert_eq!(kind_name(NodeKind::Condition), "condition");
        assert_eq!(kind_name(NodeKind::Delay), "delay");
        assert_eq!(kind_name(NodeKind::TimerStart), "timerStart");
        assert_eq!(kind_name(NodeKind::TimerStop), "timerStop");
        assert_eq!(kind_name(NodeKind::TextTemplate), "textTemplate");
        assert_eq!(kind_name(NodeKind::TextToNumber), "textToNumber");
        assert_eq!(kind_name(NodeKind::TextInput), "textInput");
    }

    #[test]
    fn timer_and_delay_nodes_report_timings() {
        let workflow = WorkflowIR {
            nodes: vec![
                node("start", NodeKind::TimerStart, json!({"name": "run"})),
                node("wait", NodeKind::Delay, json!({"minMs": 2, "maxMs": 2})),
                node("elapsed", NodeKind::TimerStop, json!({"name": "run"})),
                node("stop", NodeKind::Stop, json!({})),
            ],
            edges: vec![
                edge("start", "wait"),
                edge("wait", "elapsed"),
                edge("elapsed", "stop"),
            ],
            ..WorkflowIR::default()
        };
        let (runner, _, _, _) = runner();
        let report = runner.run(&workflow, RunMode::Normal);
        assert_eq!(report.status, RunStatus::Completed);
        let delay = report
            .outputs
            .iter()
            .find(|output| output.node_id == "wait")
            .expect("delay output");
        assert_eq!(delay.value["delayedMs"], json!(2));
        let elapsed = report
            .outputs
            .iter()
            .find(|output| output.node_id == "elapsed")
            .expect("timer stop output");
        assert_eq!(elapsed.value["running"], json!(true));
        let elapsed_ms = elapsed.value["elapsedMs"].as_u64().expect("elapsedMs");
        assert!(elapsed_ms >= 2, "elapsedMs={elapsed_ms}");
    }

    #[test]
    fn text_template_and_text_to_number_nodes() {
        let workflow = WorkflowIR {
            nodes: vec![
                node(
                    "template",
                    NodeKind::TextTemplate,
                    json!({"template": "{a} {b} {t}", "vars": {"a": "冰霜", "b": 2}}),
                ),
                node("number", NodeKind::TextToNumber, json!({"text": "一共 1,234 件"})),
                node("from_input", NodeKind::TextToNumber, json!({})),
                node("stop", NodeKind::Stop, json!({})),
            ],
            edges: vec![
                edge("template", "number"),
                edge("number", "from_input"),
                edge("from_input", "stop"),
            ],
            ..WorkflowIR::default()
        };
        let (runner, _, _, _) = runner();
        let report = runner.run(&workflow, RunMode::Normal);
        assert_eq!(report.status, RunStatus::Completed);
        let template = report
            .outputs
            .iter()
            .find(|output| output.node_id == "template")
            .expect("template output");
        // 首节点没有上游输出，{t} 保留占位符（宁可露出也不静默吞掉）。
        assert_eq!(template.value["text"], json!("冰霜 2 {t}"));
        let number = report
            .outputs
            .iter()
            .find(|output| output.node_id == "number")
            .expect("number output");
        assert_eq!(number.value["value"], json!(1234.0));
        assert_eq!(number.value["found"], json!(true));
        let from_input = report
            .outputs
            .iter()
            .find(|output| output.node_id == "from_input")
            .expect("from_input output");
        // 上游 number 节点输出对象里含 "text": "一共 1,234 件"。
        assert_eq!(from_input.value["value"], json!(1234.0));
    }

    #[test]
    fn text_input_node_types_into_backend() {
        let workflow = WorkflowIR {
            nodes: vec![
                node("type", NodeKind::TextInput, json!({"text": "冰霜抗性 123", "intervalMs": 1})),
                node("stop", NodeKind::Stop, json!({})),
            ],
            edges: vec![edge("type", "stop")],
            ..WorkflowIR::default()
        };
        let (runner, _, _, input) = runner();
        let report = runner.run(&workflow, RunMode::Normal);
        assert_eq!(report.status, RunStatus::Completed);
        assert_eq!(input.typed_texts(), vec!["冰霜抗性 123".to_owned()]);
        let typed = report
            .outputs
            .iter()
            .find(|output| output.node_id == "type")
            .expect("typed output");
        assert_eq!(typed.value["typed"], json!(true));
    }

    #[test]
    fn disabled_node_is_skipped_and_passes_through() {
        let mut disabled = node("grid", NodeKind::VisionReadSlotGrid, json!({"slots": 3}));
        disabled.config["disabled"] = json!(true);
        let workflow = WorkflowIR {
            nodes: vec![
                node("timer", NodeKind::Timer, json!({"intervalMs": 1})),
                disabled,
                node("notify", NodeKind::Notify, json!({"content": "完成"})),
                node("stop", NodeKind::Stop, json!({})),
            ],
            edges: vec![
                edge("timer", "grid"),
                edge("grid", "notify"),
                edge("notify", "stop"),
            ],
            ..WorkflowIR::default()
        };
        let (runner, _, _, _) = runner();
        let report = runner.run(&workflow, RunMode::Normal);
        assert_eq!(report.status, RunStatus::Completed);
        assert!(!report.entered.contains(&"grid".to_owned()));
        assert!(report.entered.contains(&"notify".to_owned()));
        assert!(report
            .deltas
            .iter()
            .any(|delta| delta.node_id == "grid" && delta.phase == "skipped"));
    }

    #[test]
    fn disabled_condition_stops_branch() {
        let mut condition = node("cond", NodeKind::Condition, json!({"path": "found"}));
        condition.config["disabled"] = json!(true);
        let workflow = WorkflowIR {
            nodes: vec![
                node("timer", NodeKind::Timer, json!({})),
                condition,
                node("yes", NodeKind::Stop, json!({})),
                node("no", NodeKind::Notify, json!({"content": "no"})),
            ],
            edges: vec![
                edge("timer", "cond"),
                WorkflowEdge {
                    from: "cond".to_owned(),
                    to: "yes".to_owned(),
                    from_port: "true".to_owned(),
                    to_port: String::new(),
                                    back_edge: false,
                    max_retries: 0,
                },
                WorkflowEdge {
                    from: "cond".to_owned(),
                    to: "no".to_owned(),
                    from_port: "false".to_owned(),
                    to_port: String::new(),
                                    back_edge: false,
                    max_retries: 0,
                },
            ],
            ..WorkflowIR::default()
        };
        let (runner, _, _, _) = runner();
        let report = runner.run(&workflow, RunMode::Normal);
        assert_eq!(report.status, RunStatus::Completed);
        assert!(!report.entered.contains(&"yes".to_owned()));
        assert!(!report.entered.contains(&"no".to_owned()));
    }

    #[test]
    fn breakpoint_pauses_before_node() {
        let mut breakpoint = node("notify", NodeKind::Notify, json!({"content": "x"}));
        breakpoint.config["breakpoint"] = json!(true);
        let workflow = WorkflowIR {
            nodes: vec![
                node("timer", NodeKind::Timer, json!({})),
                breakpoint,
                node("stop", NodeKind::Stop, json!({})),
            ],
            edges: vec![edge("timer", "notify"), edge("notify", "stop")],
            ..WorkflowIR::default()
        };
        let (runner, _, _, _) = runner();
        let report = runner.run(&workflow, RunMode::Normal);
        assert_eq!(report.status, RunStatus::Paused);
        assert_eq!(report.paused_at.as_deref(), Some("notify"));
        assert_eq!(report.entered, vec!["timer".to_owned()]);
        assert!(report
            .deltas
            .iter()
            .any(|delta| delta.phase == "paused" && delta.node_id == "notify"));
    }

    #[test]
    fn run_from_starts_at_selected_node() {
        let (runner, _, _, _) = runner();
        let report = runner.run_from(&chain(), RunMode::Normal, "grid");
        assert_eq!(report.status, RunStatus::Completed);
        assert_eq!(
            report.entered,
            vec!["grid".to_owned(), "ai".to_owned(), "notify".to_owned(), "stop".to_owned()]
        );
        let missing = runner.run_from(&chain(), RunMode::Normal, "missing");
        assert_eq!(missing.status, RunStatus::Failed);
    }

    #[test]
    fn with_debug_records_entries_and_filters() {
        let (runner, _, _, _) = runner();
        let log = std::sync::Arc::new(crate::debug::DebugLog::new());
        let runner = runner.with_debug(log.clone());
        let report = runner.run(&chain(), RunMode::Normal);
        assert_eq!(report.status, RunStatus::Completed);
        let entries = log.entries();
        assert!(!entries.is_empty());
        assert_eq!(entries[0].status, "entered");
        assert!(entries.windows(2).all(|pair| pair[1].at_ms >= pair[0].at_ms));
        assert!(log.filter("grid").len() >= 2);
    }

    #[test]
    fn back_edge_retry_limit_stops_loop() {
        let workflow = WorkflowIR {
            nodes: vec![
                node("timer", NodeKind::Timer, json!({"intervalMs": 1})),
                node("notify", NodeKind::Notify, json!({"content": "x"})),
            ],
            edges: vec![
                edge("timer", "notify"),
                WorkflowEdge {
                    from: "notify".to_owned(),
                    to: "timer".to_owned(),
                    from_port: String::new(),
                    to_port: String::new(),
                    back_edge: true,
                    max_retries: 2,
                },
            ],
            ..WorkflowIR::default()
        };
        let (runner, _, _, _) = runner();
        let report = runner.run(&workflow, RunMode::Normal);
        assert_eq!(report.status, RunStatus::Completed);
        // 初始 1 次 + 回边 2 次 = 3 次经过 timer。
        assert_eq!(report.entered.iter().filter(|id| *id == "timer").count(), 3);
        assert_eq!(report.entered.iter().filter(|id| *id == "notify").count(), 3);
        assert!(report
            .deltas
            .iter()
            .any(|delta| delta.phase == "retry-limited" && delta.node_id == "notify"));
    }

    #[test]
    fn failed_report_keeps_envelope_fields() {
        let report: RunReport = RunReport::failed("x");
        assert_eq!(report.status, RunStatus::Failed);
        assert_eq!(report.errors, vec!["x"]);
    }

    #[test]
    fn never_interrupted_is_false() {
        assert!(!NeverInterrupted.is_interrupted());
    }

    #[test]
    fn default_region_is_full_screen() {
        assert_eq!(super::default_region(), Region::full(1280, 800));
    }

    #[test]
    fn slot_grid_type_is_used() {
        let grid: SlotGrid = SlotGrid::default();
        assert!(grid.is_empty());
    }
}
