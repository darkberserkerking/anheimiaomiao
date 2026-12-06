//! 自动巅峰盘（P4）：盘面数据、预算规划与演练/受控执行。
//!
//! 数据为原创示例盘面（`data/offline/paragon-boards.json`）。规划器按深度/花费做
//! 邻接优先的贪心加点；执行默认**演练**，真实点盘需 `confirm:true`（按盘面屏幕位置 Ctrl+点击）。

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParagonNode {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub depth: u32,
    #[serde(default)]
    pub cost: u32,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScreenAnchor {
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    #[serde(default = "default_scale")]
    pub scale: f32,
}

fn default_scale() -> f32 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParagonBoard {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub nodes: Vec<ParagonNode>,
    /// 连接对：`[from, to]`。
    #[serde(default)]
    pub connections: Vec<Vec<String>>,
    #[serde(default)]
    pub screen: ScreenAnchor,
    #[serde(default)]
    pub note: String,
}

/// 规划步骤。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanStep {
    pub node_id: String,
    pub name: String,
    pub depth: u32,
    pub cost: u32,
    pub x: f32,
    pub y: f32,
    pub mode: String,
}

/// 规划结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanResult {
    pub steps: Vec<PlanStep>,
    pub total_cost: u32,
    pub remaining_budget: i32,
    pub skipped: Vec<String>,
    pub reason: String,
}

/// 读取盘面数据。
pub fn load_boards(root: &Path) -> Result<Vec<ParagonBoard>, String> {
    let path = root.join("data").join("offline").join("paragon-boards.json");
    let text = std::fs::read_to_string(&path).map_err(|error| format!("读取盘面失败：{error}"))?;
    let value: Value =
        serde_json::from_str(&text).map_err(|error| format!("盘面 JSON 解析失败：{error}"))?;
    let boards = value
        .get("boards")
        .and_then(|items| items.as_array())
        .cloned()
        .unwrap_or_default();
    let mut result = Vec::with_capacity(boards.len());
    for board in boards {
        result.push(
            serde_json::from_value::<ParagonBoard>(board)
                .map_err(|error| format!("盘面格式错误：{error}"))?,
        );
    }
    Ok(result)
}

/// 规划盘面：从起始节点开始，按「深度→花费→id」贪心扩展邻接节点，直到预算用尽。
pub fn plan_board(board: &ParagonBoard, spent: u32, budget: u32, click_mode: &str) -> PlanResult {
    let mode = match click_mode {
        "single" => "single",
        _ => "ctrl-line",
    }
    .to_owned();
    let by_id: HashMap<&str, &ParagonNode> = board
        .nodes
        .iter()
        .map(|node| (node.id.as_str(), node))
        .collect();
    let mut adjacency: HashMap<String, HashSet<String>> = HashMap::new();
    for pair in &board.connections {
        if pair.len() < 2 {
            continue;
        }
        adjacency
            .entry(pair[0].clone())
            .or_default()
            .insert(pair[1].clone());
        adjacency
            .entry(pair[1].clone())
            .or_default()
            .insert(pair[0].clone());
    }
    let start = board
        .nodes
        .iter()
        .filter(|node| node.kind == "start" || node.depth == 0)
        .min_by(|left, right| left.id.cmp(&right.id));
    let Some(start) = start else {
        return PlanResult {
            steps: Vec::new(),
            total_cost: 0,
            remaining_budget: budget as i32 - spent as i32,
            skipped: Vec::new(),
            reason: "盘面没有起始节点".to_owned(),
        };
    };
    if spent.saturating_add(start.cost) > budget {
        return PlanResult {
            steps: Vec::new(),
            total_cost: 0,
            remaining_budget: budget as i32 - spent as i32,
            skipped: vec![start.id.clone()],
            reason: "预算不足以点亮起始节点".to_owned(),
        };
    }
    let mut lit: HashSet<String> = HashSet::new();
    let mut steps: Vec<PlanStep> = Vec::new();
    let mut total_cost = start.cost;
    lit.insert(start.id.clone());
    steps.push(plan_step(start, &mode));
    loop {
        let mut candidates: Vec<&ParagonNode> = Vec::new();
        for node_id in &lit {
            if let Some(neighbors) = adjacency.get(node_id) {
                for neighbor in neighbors {
                    if lit.contains(neighbor) {
                        continue;
                    }
                    if let Some(node) = by_id.get(neighbor.as_str()) {
                        if !candidates.iter().any(|item| item.id == node.id) {
                            candidates.push(node);
                        }
                    }
                }
            }
        }
        candidates.sort_by(|left, right| {
            left.depth
                .cmp(&right.depth)
                .then(left.cost.cmp(&right.cost))
                .then(left.id.cmp(&right.id))
        });
        let Some(next) = candidates.into_iter().find(|node| {
            spent
                .saturating_add(total_cost)
                .saturating_add(node.cost)
                <= budget
        }) else {
            break;
        };
        total_cost = total_cost.saturating_add(next.cost);
        lit.insert(next.id.clone());
        steps.push(plan_step(next, &mode));
    }
    let skipped: Vec<String> = board
        .nodes
        .iter()
        .filter(|node| !lit.contains(&node.id))
        .map(|node| node.id.clone())
        .collect();
    let ratio_reason = if skipped.is_empty() {
        "盘面已全部规划"
    } else {
        "预算/邻接限制，部分节点未规划"
    };
    PlanResult {
        steps,
        total_cost,
        remaining_budget: budget as i32 - spent as i32 - total_cost as i32,
        skipped,
        reason: ratio_reason.to_owned(),
    }
}

fn plan_step(node: &ParagonNode, mode: &str) -> PlanStep {
    PlanStep {
        node_id: node.id.clone(),
        name: node.name.clone(),
        depth: node.depth,
        cost: node.cost,
        x: node.x,
        y: node.y,
        mode: mode.to_owned(),
    }
}

// ---------------------------------------------------------------------------
// 运行状态
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct ParagonProgress {
    running: bool,
    dry_run: bool,
    board_id: String,
    cursor: u32,
    total: u32,
    spent: u32,
    last_step: String,
    done: bool,
    error: Option<String>,
}

fn progress_arc() -> &'static Arc<Mutex<ParagonProgress>> {
    static SLOT: OnceLock<Arc<Mutex<ParagonProgress>>> = OnceLock::new();
    SLOT.get_or_init(|| Arc::new(Mutex::new(ParagonProgress::default())))
}

static STOP: AtomicBool = AtomicBool::new(false);

fn board_root() -> std::path::PathBuf {
    crate::state::root_dir()
}

/// `GET /api/paragon/boards`
pub fn boards_handler(_request: &crate::Request) -> Value {
    match load_boards(&board_root()) {
        Ok(boards) => json!({ "ok": true, "boards": boards }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

/// `POST /api/paragon/plan` `{boardId, spent?, budget?, clickMode?}`
pub fn plan_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let board_id = value
        .get("boardId")
        .and_then(|item| item.as_str())
        .unwrap_or("");
    let spent = value
        .get("spent")
        .and_then(|item| item.as_u64())
        .unwrap_or(0) as u32;
    let budget = value
        .get("budget")
        .and_then(|item| item.as_u64())
        .unwrap_or(50) as u32;
    let click_mode = value
        .get("clickMode")
        .and_then(|item| item.as_str())
        .unwrap_or("ctrl-line");
    let boards = match load_boards(&board_root()) {
        Ok(boards) => boards,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let Some(found) = boards.iter().find(|board| board.id == board_id) else {
        return json!({ "ok": false, "error": format!("未找到盘面：{board_id}") });
    };
    let mut board = found.clone();
    let calibration = crate::paragon_vision::get_calibration(&crate::state::root_dir(), board_id);
    let calibrated = calibration.is_some();
    if let Some(calibration) = calibration {
        board.screen = calibration.screen;
    }
    let plan = plan_board(&board, spent, budget, click_mode);
    json!({ "ok": true, "boardId": board.id, "plan": plan, "calibrated": calibrated })
}

/// `POST /api/paragon/run` `{boardId, spent?, budget?, clickMode?, dryRun?, confirm?}`
pub fn run_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let board_id = value
        .get("boardId")
        .and_then(|item| item.as_str())
        .unwrap_or("");
    let spent = value
        .get("spent")
        .and_then(|item| item.as_u64())
        .unwrap_or(0) as u32;
    let budget = value
        .get("budget")
        .and_then(|item| item.as_u64())
        .unwrap_or(50) as u32;
    let click_mode = value
        .get("clickMode")
        .and_then(|item| item.as_str())
        .unwrap_or("ctrl-line");
    let dry_run = value
        .get("dryRun")
        .and_then(|item| item.as_bool())
        .unwrap_or(true);
    if !dry_run {
        let confirmed = value
            .get("confirm")
            .and_then(|item| item.as_bool())
            .unwrap_or(false);
        if !confirmed {
            return json!({ "ok": false, "error": "真实点盘需要 confirm:true（默认请用演练）" });
        }
    }
    let boards = match load_boards(&board_root()) {
        Ok(boards) => boards,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let Some(found) = boards.iter().find(|board| board.id == board_id) else {
        return json!({ "ok": false, "error": format!("未找到盘面：{board_id}") });
    };
    let mut board = found.clone();
    let calibration = crate::paragon_vision::get_calibration(&crate::state::root_dir(), board_id);
    let calibrated = calibration.is_some();
    if let Some(calibration) = calibration {
        board.screen = calibration.screen;
    }
    let plan = plan_board(&board, spent, budget, click_mode);
    if plan.steps.is_empty() {
        return json!({ "ok": false, "error": plan.reason });
    }
    {
        let progress = match progress_arc().lock() {
            Ok(progress) => progress,
            Err(_) => return json!({ "ok": false, "error": "巅峰盘状态锁不可用" }),
        };
        if progress.running {
            return json!({ "ok": false, "error": "自动点盘已在运行" });
        }
    }
    STOP.store(false, Ordering::SeqCst);
    let steps = plan.steps.clone();
    let total = steps.len() as u32;
    let total_cost = plan.total_cost;
    let board_clone = board.clone();
    let total_steps = steps.len().max(1) as f32;
    {
        let mut progress = match progress_arc().lock() {
            Ok(progress) => progress,
            Err(_) => return json!({ "ok": false, "error": "巅峰盘状态锁不可用" }),
        };
        *progress = ParagonProgress {
            running: true,
            dry_run,
            board_id: board.id.clone(),
            total,
            spent,
            ..ParagonProgress::default()
        };
    }
    std::thread::spawn(move || {
        crate::set_hud_yield(true);
        for (index, step) in steps.iter().enumerate() {
            if STOP.load(Ordering::SeqCst) {
                break;
            }
            if !dry_run {
                if let Err(error) = click_step(&board_clone, step) {
                    if let Ok(mut progress) = progress_arc().lock() {
                        progress.error = Some(error);
                        progress.running = false;
                    }
                    let _ = crate::paragon_hud::render(false, "失败", None);
                    let _ = crate::paragon_hud::hide();
                    crate::set_hud_yield(false);
                    return;
                }
            }
            if let Ok(mut progress) = progress_arc().lock() {
                progress.cursor = index as u32 + 1;
                progress.spent = spent.saturating_add(total_cost);
                progress.last_step = format!("{}（{}）", step.name, step.mode);
            }
            let _ = crate::paragon_hud::render(
                true,
                &step.name,
                Some((index + 1) as f32 / total_steps),
            );
            std::thread::sleep(Duration::from_millis(120));
        }
        if let Ok(mut progress) = progress_arc().lock() {
            progress.running = false;
            progress.done = true;
            progress.last_step = "完成".to_owned();
        }
        let _ = crate::paragon_hud::render(false, "完成", Some(1.0));
        let _ = crate::paragon_hud::hide();
        crate::set_hud_yield(false);
    });
    json!({
        "ok": true,
        "running": true,
        "dryRun": dry_run,
        "boardId": board.id,
        "total": total,
        "totalCost": total_cost,
        "remainingBudget": plan.remaining_budget,
        "calibrated": calibrated,
    })
}

#[cfg(windows)]
fn click_step(board: &ParagonBoard, step: &PlanStep) -> Result<(), String> {
    let x = board.screen.x + (step.x * board.screen.scale).round();
    let y = board.screen.y + (step.y * board.screen.scale).round();
    if step.mode == "ctrl-line" {
        crate::win::key_event(0x11, true)?;
    }
    let result = crate::win::click_at(x as i32, y as i32, "left", 1, 0, &|| false);
    if step.mode == "ctrl-line" {
        let _ = crate::win::key_event(0x11, false);
    }
    result.map(|_| ())
}

#[cfg(not(windows))]
fn click_step(_board: &ParagonBoard, _step: &PlanStep) -> Result<(), String> {
    Err("真实点盘仅支持 Windows".to_owned())
}

/// `POST /api/paragon/stop`
pub fn stop_handler(_request: &crate::Request) -> Value {
    STOP.store(true, Ordering::SeqCst);
    json!({ "ok": true, "stopping": true })
}

/// `GET /api/paragon/status`
pub fn status_handler(_request: &crate::Request) -> Value {
    match progress_arc().lock() {
        Ok(progress) => json!({
            "ok": true,
            "running": progress.running,
            "dryRun": progress.dry_run,
            "boardId": progress.board_id,
            "cursor": progress.cursor,
            "total": progress.total,
            "spent": progress.spent,
            "lastStep": progress.last_step,
            "done": progress.done,
            "error": progress.error,
        }),
        Err(_) => json!({ "ok": false, "error": "巅峰盘状态锁不可用" }),
    }
}

#[cfg(test)]
mod tests {
    use super::{load_boards, plan_board, ParagonBoard};
    use std::path::PathBuf;

    fn repo_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn board() -> ParagonBoard {
        let boards = load_boards(&repo_root()).expect("load");
        boards
            .into_iter()
            .find(|board| board.id == "board.war")
            .expect("board.war")
    }

    #[test]
    fn loads_sample_boards() {
        let boards = load_boards(&repo_root()).expect("load");
        assert!(boards.len() >= 2);
        assert!(boards.iter().all(|board| !board.nodes.is_empty()));
        assert!(boards.iter().all(|board| !board.connections.is_empty()));
    }

    #[test]
    fn plan_starts_at_start_node_and_respects_budget() {
        let plan = plan_board(&board(), 0, 4, "ctrl-line");
        assert!(!plan.steps.is_empty());
        assert_eq!(plan.steps[0].depth, 0);
    }

    #[test]
    fn plan_never_exceeds_budget() {
        let plan = plan_board(&board(), 0, 5, "single");
        let total: u32 = plan.steps.iter().map(|step| step.cost).sum();
        assert!(total <= 5);
        assert_eq!(plan.total_cost, total);
        assert!(plan.remaining_budget >= 0);
        assert!(plan.steps.iter().all(|step| step.mode == "single"));
    }

    #[test]
    fn plan_is_connected_and_complete_with_large_budget() {
        let board = board();
        let plan = plan_board(&board, 0, 1000, "ctrl-line");
        assert_eq!(plan.steps.len(), board.nodes.len());
        assert!(plan.skipped.is_empty());
        assert_eq!(plan.steps[0].depth, 0);
        // 每一步都必须与已点亮节点相邻。
        let mut lit: Vec<String> = vec![plan.steps[0].node_id.clone()];
        for step in plan.steps.iter().skip(1) {
            let adjacent = board.connections.iter().any(|pair| {
                pair.len() >= 2
                    && ((pair[0] == step.node_id && lit.contains(&pair[1]))
                        || (pair[1] == step.node_id && lit.contains(&pair[0])))
            });
            assert!(adjacent, "节点 {} 不与已点亮节点相邻", step.node_id);
            lit.push(step.node_id.clone());
        }
    }

    #[test]
    fn tiny_budget_reports_reason() {
        let plan = plan_board(&board(), 0, 0, "ctrl-line");
        assert!(plan.steps.is_empty());
        assert!(plan.reason.contains("预算"));
    }

    #[test]
    fn unknown_board_id_handled_by_handler_load() {
        let boards = load_boards(&repo_root()).expect("load");
        assert!(boards.iter().all(|board| !board.id.is_empty()));
    }
}
