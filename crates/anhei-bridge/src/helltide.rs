//! 地狱狂潮一键托管（P3-5）：回中心 → 清魂塔 → 采集以太 → 选择供奉 的本地状态机（演练）。
//!
//! 真实托管需要活动/魂塔/采集物识别与宏方案绑定，当前只做**演练**：
//! 按配置生成步骤并按节拍推进，前端/HUD 可显示步骤与波次；真实执行待接入。

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// 托管配置。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelltideConfig {
    pub towers: u32,
    pub aether: u32,
    pub offerings: u32,
    pub dry_run: bool,
}

impl HelltideConfig {
    pub fn from_value(value: &Value) -> Self {
        Self {
            towers: value
                .get("towers")
                .and_then(|item| item.as_u64())
                .unwrap_or(3)
                .clamp(1, 8) as u32,
            aether: value
                .get("aether")
                .and_then(|item| item.as_u64())
                .unwrap_or(2)
                .clamp(0, 8) as u32,
            offerings: value
                .get("offerings")
                .and_then(|item| item.as_u64())
                .unwrap_or(1)
                .clamp(0, 4) as u32,
            dry_run: value
                .get("dryRun")
                .and_then(|item| item.as_bool())
                .unwrap_or(true),
        }
    }
}

/// 步骤。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum HelltideStep {
    ReturnCenter,
    ClearTower { index: u32 },
    CollectAether { index: u32 },
    ChooseOffering { index: u32 },
}

/// 动作（与步骤一一对应，外加 Done）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelltideAction {
    MoveToCenter,
    ClearTower { index: u32 },
    CollectAether { index: u32 },
    ChooseOffering { index: u32 },
    Done,
}

impl HelltideAction {
    pub fn label(self) -> String {
        match self {
            Self::MoveToCenter => "返回活动中心".to_owned(),
            Self::ClearTower { index } => format!("清理魂塔 {index}"),
            Self::CollectAether { index } => format!("采集以太 {index}"),
            Self::ChooseOffering { index } => format!("选择供奉 {index}"),
            Self::Done => "完成".to_owned(),
        }
    }
}

/// 生成步骤（不包含 Done）。
pub fn build_steps(config: &HelltideConfig) -> Vec<HelltideStep> {
    let mut steps = vec![HelltideStep::ReturnCenter];
    for index in 1..=config.towers {
        steps.push(HelltideStep::ClearTower { index });
    }
    for index in 1..=config.aether {
        steps.push(HelltideStep::CollectAether { index });
    }
    for index in 1..=config.offerings {
        steps.push(HelltideStep::ChooseOffering { index });
    }
    steps
}

fn step_action(step: HelltideStep) -> HelltideAction {
    match step {
        HelltideStep::ReturnCenter => HelltideAction::MoveToCenter,
        HelltideStep::ClearTower { index } => HelltideAction::ClearTower { index },
        HelltideStep::CollectAether { index } => HelltideAction::CollectAether { index },
        HelltideStep::ChooseOffering { index } => HelltideAction::ChooseOffering { index },
    }
}

/// 演练会话（按节拍推进）。
#[derive(Debug, Clone)]
pub struct HelltideSession {
    steps: Vec<HelltideStep>,
    cursor: usize,
}

impl HelltideSession {
    pub fn new(config: HelltideConfig) -> Self {
        Self {
            steps: build_steps(&config),
            cursor: 0,
        }
    }

    pub fn total(&self) -> u32 {
        self.steps.len() as u32
    }

    pub fn cursor(&self) -> u32 {
        self.cursor as u32
    }

    /// 当前波次：清塔阶段为塔序号，其余为 0。
    pub fn wave(&self) -> u32 {
        match self.steps.get(self.cursor) {
            Some(HelltideStep::ClearTower { index }) => *index,
            _ => 0,
        }
    }

    pub fn counters(&self) -> (u32, u32, u32) {
        let mut towers = 0;
        let mut aether = 0;
        let mut offerings = 0;
        for step in self.steps.iter().take(self.cursor) {
            match step {
                HelltideStep::ClearTower { .. } => towers += 1,
                HelltideStep::CollectAether { .. } => aether += 1,
                HelltideStep::ChooseOffering { .. } => offerings += 1,
                HelltideStep::ReturnCenter => {}
            }
        }
        (towers, aether, offerings)
    }

    /// 推进一拍；返回本拍动作（最后一次为 Done）。
    pub fn advance(&mut self) -> HelltideAction {
        if let Some(step) = self.steps.get(self.cursor).copied() {
            self.cursor += 1;
            return step_action(step);
        }
        HelltideAction::Done
    }

    pub fn finished(&self) -> bool {
        self.cursor >= self.steps.len()
    }
}

// ---------------------------------------------------------------------------
// 运行状态
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct HelltideProgress {
    running: bool,
    dry_run: bool,
    total: u32,
    cursor: u32,
    wave: u32,
    towers: u32,
    aether: u32,
    offerings: u32,
    last_action: String,
    done: bool,
    error: Option<String>,
}

fn progress_arc() -> &'static Arc<Mutex<HelltideProgress>> {
    static SLOT: OnceLock<Arc<Mutex<HelltideProgress>>> = OnceLock::new();
    SLOT.get_or_init(|| Arc::new(Mutex::new(HelltideProgress::default())))
}

static STOP: AtomicBool = AtomicBool::new(false);

/// `POST /api/helltide/start` `{towers?, aether?, offerings?, dryRun?, confirm?}`
pub fn start_handler(request: &crate::Request) -> Value {
    let value = crate::payload(request).unwrap_or(Value::Null);
    let config = HelltideConfig::from_value(&value);
    if !config.dry_run {
        return json!({
            "ok": false,
            "error": "真实地狱狂潮托管需要活动/魂塔识别与宏方案绑定，暂未接入；请先用演练模式"
        });
    }
    {
        let progress = match progress_arc().lock() {
            Ok(progress) => progress,
            Err(_) => return json!({ "ok": false, "error": "地狱狂潮状态锁不可用" }),
        };
        if progress.running {
            return json!({ "ok": false, "error": "地狱狂潮托管已在运行" });
        }
    }
    let session = HelltideSession::new(config);
    let total = session.total();
    STOP.store(false, Ordering::SeqCst);
    {
        let mut progress = match progress_arc().lock() {
            Ok(progress) => progress,
            Err(_) => return json!({ "ok": false, "error": "地狱狂潮状态锁不可用" }),
        };
        *progress = HelltideProgress {
            running: true,
            dry_run: config.dry_run,
            total,
            ..HelltideProgress::default()
        };
    }
    std::thread::spawn(move || {
        let mut session = session;
        loop {
            if STOP.load(Ordering::SeqCst) {
                break;
            }
            let action = session.advance();
            let (towers, aether, offerings) = session.counters();
            if let Ok(mut progress) = progress_arc().lock() {
                progress.cursor = session.cursor();
                progress.wave = session.wave();
                progress.towers = towers;
                progress.aether = aether;
                progress.offerings = offerings;
                progress.last_action = action.label();
                progress.done = action == HelltideAction::Done;
            }
            if action == HelltideAction::Done {
                break;
            }
            std::thread::sleep(Duration::from_millis(350));
        }
        let stopped = STOP.load(Ordering::SeqCst);
        if let Ok(mut progress) = progress_arc().lock() {
            progress.running = false;
            progress.done = !stopped && session.finished();
            if stopped {
                progress.last_action = "已停止".to_owned();
            }
        }
    });
    json!({
        "ok": true,
        "running": true,
        "dryRun": config.dry_run,
        "total": total,
        "towers": config.towers,
        "aether": config.aether,
        "offerings": config.offerings,
    })
}

/// `POST /api/helltide/stop`
pub fn stop_handler(_request: &crate::Request) -> Value {
    STOP.store(true, Ordering::SeqCst);
    json!({ "ok": true, "stopping": true })
}

/// `GET /api/helltide/status`
pub fn status_handler(_request: &crate::Request) -> Value {
    match progress_arc().lock() {
        Ok(progress) => json!({
            "ok": true,
            "running": progress.running,
            "dryRun": progress.dry_run,
            "total": progress.total,
            "cursor": progress.cursor,
            "wave": progress.wave,
            "towers": progress.towers,
            "aether": progress.aether,
            "offerings": progress.offerings,
            "lastAction": progress.last_action,
            "done": progress.done,
            "error": progress.error,
        }),
        Err(_) => json!({ "ok": false, "error": "地狱狂潮状态锁不可用" }),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        build_steps, HelltideAction, HelltideConfig, HelltideSession, HelltideStep,
    };

    fn config(towers: u32, aether: u32, offerings: u32) -> HelltideConfig {
        HelltideConfig {
            towers,
            aether,
            offerings,
            dry_run: true,
        }
    }

    #[test]
    fn steps_follow_expected_order() {
        let steps = build_steps(&config(2, 1, 1));
        assert_eq!(steps[0], HelltideStep::ReturnCenter);
        assert_eq!(steps[1], HelltideStep::ClearTower { index: 1 });
        assert_eq!(steps[2], HelltideStep::ClearTower { index: 2 });
        assert_eq!(steps[3], HelltideStep::CollectAether { index: 1 });
        assert_eq!(steps[4], HelltideStep::ChooseOffering { index: 1 });
        assert_eq!(steps.len(), 5);
    }

    #[test]
    fn session_advances_to_done_with_counters() {
        let mut session = HelltideSession::new(config(2, 2, 1));
        assert_eq!(session.total(), 6);
        let mut actions = Vec::new();
        loop {
            let action = session.advance();
            actions.push(action);
            if action == HelltideAction::Done {
                break;
            }
            assert!(actions.len() < 20, "状态机死循环");
        }
        assert_eq!(session.counters(), (2, 2, 1));
        assert!(session.finished());
        assert_eq!(actions.len(), 7); // 6 steps + Done
        assert_eq!(actions[0], HelltideAction::MoveToCenter);
    }

    #[test]
    fn wave_only_for_tower_steps() {
        let mut session = HelltideSession::new(config(2, 0, 0));
        let _ = session.advance(); // return center
        assert_eq!(session.wave(), 1);
        let _ = session.advance();
        assert_eq!(session.wave(), 2);
        let _ = session.advance();
        assert_eq!(session.wave(), 0);
    }

    #[test]
    fn config_is_clamped() {
        let value = serde_json::json!({
            "towers": 99,
            "aether": 99,
            "offerings": 99,
            "dryRun": false
        });
        let parsed = HelltideConfig::from_value(&value);
        assert_eq!(parsed.towers, 8);
        assert_eq!(parsed.aether, 8);
        assert_eq!(parsed.offerings, 4);
        assert!(!parsed.dry_run);
    }

    #[test]
    fn action_labels_are_readable() {
        assert_eq!(HelltideAction::MoveToCenter.label(), "返回活动中心");
        assert_eq!(HelltideAction::ClearTower { index: 2 }.label(), "清理魂塔 2");
        assert_eq!(HelltideAction::Done.label(), "完成");
    }
}
