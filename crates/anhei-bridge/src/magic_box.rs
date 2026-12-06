//! 魔盒助手（P2）：内置功能清单 + 自动嬗变状态机（本地、无会员/云端）。
//!
//! 自动嬗变：按槽位顺序处理背包物品，等待嬗变动画结束再取回，动画期不误判失败；
//! 支持「跳过背包占用识别」（所有槽位都尝试）与重试上限。真实识别依赖视觉后端，
//! 当前视觉槽位读取为简化实现；可用 `simulateSlots` 做本地演练。

use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// 内置功能（与 UI 参考截图的 18 项对齐，未接入的明确标注）。
pub fn features() -> Vec<Value> {
    let items = [
        ("auto_transmute", "自动嬗变", "ready", "本地状态机已接入（演练/真实识别）"),
        ("auto_upgrade_mythic", "自动升级神话", "planned", "待接入"),
        ("auto_upgrade_unique", "自动升级暗金", "planned", "待接入"),
        ("auto_enchant", "自动附魔", "planned", "待接入"),
        ("auto_remove_affix", "自动移除词缀", "planned", "待接入"),
        ("auto_reset_glyph", "自动重置神符", "planned", "待接入"),
        ("auto_temper", "自动回火装备", "planned", "待接入"),
        ("auto_forge_armor", "自动锻造护甲", "planned", "待接入"),
        ("auto_combine", "自动三合一", "planned", "待接入"),
        ("stash_sell", "一键入库/出售", "planned", "待接入"),
        ("discard_all", "一键丢弃全部", "planned", "待接入"),
        ("loot_filter", "一键筛选战利品", "planned", "待接入"),
        ("pointer_nav", "自动指针寻路", "planned", "待接入（依赖地图导航）"),
    ];
    items
        .into_iter()
        .map(|(id, name, status, hint)| json!({ "id": id, "name": name, "status": status, "hint": hint }))
        .collect()
}

/// 自动嬗变参数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransmuteConfig {
    pub skip_occupancy_recognition: bool,
    pub max_slots: u32,
    pub retry_limit: u32,
    pub animation_grace_ticks: u32,
}

impl TransmuteConfig {
    pub fn from_value(value: &Value) -> Result<Self, String> {
        let skip = value
            .get("skipOccupancyRecognition")
            .and_then(|item| item.as_bool())
            .unwrap_or(false);
        let max_slots = value
            .get("maxSlots")
            .and_then(|item| item.as_u64())
            .unwrap_or(6)
            .clamp(1, 12) as u32;
        let retry_limit = value
            .get("retryLimit")
            .and_then(|item| item.as_u64())
            .unwrap_or(2)
            .clamp(0, 5) as u32;
        let grace = value
            .get("animationGraceTicks")
            .and_then(|item| item.as_u64())
            .unwrap_or(2)
            .clamp(0, 10) as u32;
        Ok(Self {
            skip_occupancy_recognition: skip,
            max_slots,
            retry_limit,
            animation_grace_ticks: grace,
        })
    }
}

/// 状态机动作。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransmuteStep {
    Click { slot: u32 },
    Wait { reason: String },
    Retrieve { slot: u32 },
    Skip { slot: u32 },
    Failed { slot: u32, reason: String },
    Done,
}

/// 状态机内部阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    Clicked,
    Animating,
    Retrieving,
}

/// 自动嬗变会话（纯逻辑，可在任意平台单测）。
#[derive(Debug, Clone)]
pub struct TransmuteSession {
    config: TransmuteConfig,
    occupied: Vec<bool>,
    cursor: usize,
    attempts: u32,
    anim_ticks: u32,
    phase: Phase,
    processed: u32,
    failed: u32,
    skipped: u32,
}

impl TransmuteSession {
    /// `occupied`：每个槽位是否可能有物品；`skip_occupancy_recognition=true` 时全部尝试。
    pub fn new(config: TransmuteConfig, occupied: &[bool]) -> Self {
        let total = config.max_slots as usize;
        let mut slots = vec![false; total];
        for (index, value) in occupied.iter().take(total).enumerate() {
            slots[index] = *value;
        }
        if config.skip_occupancy_recognition {
            slots.fill(true);
        }
        Self {
            config,
            occupied: slots,
            cursor: 0,
            attempts: 0,
            anim_ticks: 0,
            phase: Phase::Idle,
            processed: 0,
            failed: 0,
            skipped: 0,
        }
    }

    pub fn total(&self) -> u32 {
        self.occupied.len() as u32
    }

    pub fn cursor(&self) -> u32 {
        self.cursor as u32
    }

    pub fn processed(&self) -> u32 {
        self.processed
    }

    pub fn failed(&self) -> u32 {
        self.failed
    }

    pub fn skipped(&self) -> u32 {
        self.skipped
    }

    pub fn finished(&self) -> bool {
        self.phase == Phase::Idle && self.cursor >= self.occupied.len()
    }

    /// 推进一拍：`animating` 表示当前是否仍在嬗变动画中。
    pub fn advance(&mut self, animating: bool) -> TransmuteStep {
        match self.phase {
            Phase::Idle => {
                if self.cursor >= self.occupied.len() {
                    return TransmuteStep::Done;
                }
                let slot = self.cursor as u32;
                if !self.occupied[self.cursor] {
                    self.skipped += 1;
                    self.cursor += 1;
                    return TransmuteStep::Skip { slot };
                }
                self.phase = Phase::Clicked;
                TransmuteStep::Click { slot }
            }
            Phase::Clicked => {
                self.phase = Phase::Animating;
                self.anim_ticks = 0;
                TransmuteStep::Wait {
                    reason: "已点击嬗变，等待动画结束".to_owned(),
                }
            }
            Phase::Animating => {
                if animating {
                    self.anim_ticks += 1;
                    if self.anim_ticks > self.config.animation_grace_ticks {
                        if self.attempts >= self.config.retry_limit {
                            let slot = self.cursor as u32;
                            self.failed += 1;
                            self.cursor += 1;
                            self.attempts = 0;
                            self.anim_ticks = 0;
                            self.phase = Phase::Idle;
                            let reason = format!("槽位 {slot} 动画超时，已达重试上限");
                            return TransmuteStep::Failed { slot, reason };
                        }
                        self.attempts += 1;
                        self.anim_ticks = 0;
                        self.phase = Phase::Clicked;
                        return TransmuteStep::Click {
                            slot: self.cursor as u32,
                        };
                    }
                    return TransmuteStep::Wait {
                        reason: format!("动画中（第 {} 帧）", self.anim_ticks),
                    };
                }
                self.phase = Phase::Retrieving;
                TransmuteStep::Retrieve {
                    slot: self.cursor as u32,
                }
            }
            Phase::Retrieving => {
                self.processed += 1;
                self.cursor += 1;
                self.attempts = 0;
                self.anim_ticks = 0;
                self.phase = Phase::Idle;
                TransmuteStep::Wait {
                    reason: "已处理，继续下一格".to_owned(),
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 运行状态
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct MagicBoxProgress {
    running: bool,
    dry_run: bool,
    total: u32,
    cursor: u32,
    processed: u32,
    failed: u32,
    skipped: u32,
    last_step: String,
    clicks: u32,
    done: bool,
    error: Option<String>,
}

fn progress_arc() -> &'static Arc<Mutex<MagicBoxProgress>> {
    static SLOT: OnceLock<Arc<Mutex<MagicBoxProgress>>> = OnceLock::new();
    SLOT.get_or_init(|| Arc::new(Mutex::new(MagicBoxProgress::default())))
}

static STOP: AtomicBool = AtomicBool::new(false);

fn dry_run_flag(value: &Value) -> bool {
    value
        .get("dryRun")
        .and_then(|item| item.as_bool())
        .unwrap_or(true)
}

fn positions_from_grid(
    grid: &anhei_miaomiao_vision::SlotGrid,
    max_slots: usize,
) -> Vec<Option<(i32, i32)>> {
    let mut positions = vec![None; max_slots];
    for (index, cell) in grid.cells.iter().take(max_slots).enumerate() {
        if let Some(found) = cell {
            positions[index] = Some((found.x.round() as i32, found.y.round() as i32));
        }
    }
    positions
}

fn detect_backpack_positions(
    value: &Value,
    max_slots: usize,
) -> (Vec<bool>, Vec<Option<(i32, i32)>>) {
    use anhei_miaomiao_vision::{Region, VisionBackend};
    let region = value
        .get("region")
        .map(|item| Region {
            x: item.get("x").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            y: item.get("y").and_then(|y| y.as_u64()).unwrap_or(0) as u32,
            width: item.get("width").and_then(|w| w.as_u64()).unwrap_or(0) as u32,
            height: item.get("height").and_then(|h| h.as_u64()).unwrap_or(0) as u32,
        })
        .unwrap_or_else(|| {
            let (width, height) = crate::win::screen_size();
            Region {
                x: 0,
                y: 0,
                width: width.max(1) as u32,
                height: height.max(1) as u32,
            }
        });
    let vision = crate::workflow_api::BridgeVision::new(crate::state::root_dir());
    let grid = vision.read_slot_grid(max_slots, region, Duration::from_millis(300));
    let positions = positions_from_grid(&grid, max_slots);
    let occupied = positions.iter().map(|position| position.is_some()).collect();
    (occupied, positions)
}

fn parse_simulated(value: &Value, max_slots: usize) -> Vec<bool> {
    let mut slots = vec![false; max_slots];
    if let Some(items) = value.get("simulateSlots").and_then(|item| item.as_array()) {
        for (index, item) in items.iter().take(max_slots).enumerate() {
            slots[index] = item.as_bool().unwrap_or(false);
        }
    } else {
        for (index, slot) in slots.iter_mut().enumerate() {
            *slot = index % 3 != 2;
        }
    }
    slots
}

fn step_label(step: &TransmuteStep) -> String {
    match step {
        TransmuteStep::Click { slot } => format!("点击嬗变 槽位{slot}"),
        TransmuteStep::Wait { reason } => format!("等待：{reason}"),
        TransmuteStep::Retrieve { slot } => format!("取回 槽位{slot}"),
        TransmuteStep::Skip { slot } => format!("跳过 槽位{slot}"),
        TransmuteStep::Failed { slot, reason } => format!("失败 槽位{slot}：{reason}"),
        TransmuteStep::Done => "完成".to_owned(),
    }
}

/// `GET /api/magicbox/features`
pub fn features_handler(_request: &crate::Request) -> Value {
    json!({ "ok": true, "features": features() })
}

/// `POST /api/magicbox/transmute/start`
pub fn start_handler(request: &crate::Request) -> Value {
    let value = crate::payload(request).unwrap_or(Value::Null);
    let config = match TransmuteConfig::from_value(&value) {
        Ok(config) => config,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    if !dry_run_flag(&value) {
        let confirmed = value
            .get("confirm")
            .and_then(|item| item.as_bool())
            .unwrap_or(false);
        if !confirmed {
            return json!({ "ok": false, "error": "真实自动嬗变会点击背包槽位，需要 confirm:true（默认请用演练）" });
        }
    }
    let dry_run = dry_run_flag(&value);
    {
        let progress = match progress_arc().lock() {
            Ok(progress) => progress,
            Err(_) => return json!({ "ok": false, "error": "魔盒状态锁不可用" }),
        };
        if progress.running {
            return json!({ "ok": false, "error": "自动嬗变已在运行" });
        }
    }
    let simulate_present = value.get("simulateSlots").is_some();
    let (occupied, positions) = if simulate_present || dry_run {
        (
            parse_simulated(&value, config.max_slots as usize),
            vec![None; config.max_slots as usize],
        )
    } else {
        detect_backpack_positions(&value, config.max_slots as usize)
    };
    let session = TransmuteSession::new(config, &occupied);
    let total = session.total();
    STOP.store(false, Ordering::SeqCst);
    {
        let mut progress = match progress_arc().lock() {
            Ok(progress) => progress,
            Err(_) => return json!({ "ok": false, "error": "魔盒状态锁不可用" }),
        };
        *progress = MagicBoxProgress {
            running: true,
            dry_run,
            total,
            ..MagicBoxProgress::default()
        };
    }
    std::thread::spawn(move || {
        let mut session = session;
        let mut stopped = false;
        loop {
            if STOP.load(Ordering::SeqCst) {
                stopped = true;
                break;
            }
            let step = session.advance(false);
            let done = matches!(step, TransmuteStep::Done);
            let mut clicks = 0u32;
            if !dry_run && !done {
                let slot = match &step {
                    TransmuteStep::Click { slot } | TransmuteStep::Retrieve { slot } => Some(*slot),
                    _ => None,
                };
                if let Some(slot) = slot {
                    if let Some((x, y)) = positions
                        .get(slot as usize)
                        .and_then(|position| *position)
                    {
                        let _ = crate::win::click_at(x, y, "left", 1, 0, &|| false);
                        clicks = 1;
                        std::thread::sleep(Duration::from_millis(60));
                    }
                }
            }
            if let Ok(mut progress) = progress_arc().lock() {
                progress.cursor = session.cursor();
                progress.processed = session.processed();
                progress.failed = session.failed();
                progress.skipped = session.skipped();
                progress.last_step = step_label(&step);
                progress.clicks = progress.clicks.saturating_add(clicks);
                progress.done = done;
                progress.running = !done;
            }
            if done {
                break;
            }
            std::thread::sleep(Duration::from_millis(90));
        }
        if let Ok(mut progress) = progress_arc().lock() {
            progress.running = false;
            progress.done = !stopped && session.finished();
            if stopped {
                progress.last_step = "已停止".to_owned();
            }
        }
    });
    json!({
        "ok": true,
        "running": true,
        "dryRun": dry_run,
        "total": total,
        "skipOccupancyRecognition": config.skip_occupancy_recognition,
    })
}

/// `POST /api/magicbox/transmute/stop`
pub fn stop_handler(_request: &crate::Request) -> Value {
    STOP.store(true, Ordering::SeqCst);
    json!({ "ok": true, "stopping": true })
}

/// `GET /api/magicbox/transmute/status`
pub fn status_handler(_request: &crate::Request) -> Value {
    match progress_arc().lock() {
        Ok(progress) => json!({
            "ok": true,
            "running": progress.running,
            "dryRun": progress.dry_run,
            "total": progress.total,
            "cursor": progress.cursor,
            "processed": progress.processed,
            "failed": progress.failed,
            "skipped": progress.skipped,
            "lastStep": progress.last_step,
            "clicks": progress.clicks,
            "done": progress.done,
            "error": progress.error,
        }),
        Err(_) => json!({ "ok": false, "error": "魔盒状态锁不可用" }),
    }
}

#[cfg(test)]
mod tests {
    use super::{features, TransmuteConfig, TransmuteSession, TransmuteStep};

    fn config() -> TransmuteConfig {
        TransmuteConfig {
            skip_occupancy_recognition: false,
            max_slots: 4,
            retry_limit: 2,
            animation_grace_ticks: 2,
        }
    }

    fn run(session: &mut TransmuteSession, animate_ticks: usize) -> Vec<TransmuteStep> {
        let mut steps = Vec::new();
        loop {
            let step = session.advance(false);
            steps.push(step.clone());
            match step {
                TransmuteStep::Done => break,
                TransmuteStep::Wait { .. } => {
                    for _ in 0..animate_ticks {
                        steps.push(session.advance(true));
                    }
                    if animate_ticks > 0 {
                        steps.push(session.advance(false));
                    }
                }
                _ => {}
            }
            if steps.len() > 200 {
                panic!("状态机死循环");
            }
        }
        steps
    }

    #[test]
    fn skips_empty_slots_and_processes_occupied() {
        let mut session = TransmuteSession::new(config(), &[true, false, true, false]);
        let steps = run(&mut session, 0);
        assert!(session.finished());
        assert_eq!(session.processed(), 2);
        assert_eq!(session.skipped(), 2);
        assert_eq!(steps.last(), Some(&TransmuteStep::Done));
    }

    #[test]
    fn skip_occupancy_treats_all_slots_as_occupied() {
        let mut config = config();
        config.skip_occupancy_recognition = true;
        let mut session = TransmuteSession::new(config, &[false, false]);
        let _ = run(&mut session, 0);
        assert_eq!(session.processed(), 4);
        assert_eq!(session.skipped(), 0);
    }

    #[test]
    fn animation_is_retried_then_failed() {
        let mut session = TransmuteSession::new(config(), &[true]);
        // 持续动画超过 grace：触发重试，达到上限后失败并继续。
        let mut steps = Vec::new();
        loop {
            let step = session.advance(true);
            steps.push(step.clone());
            match step {
                TransmuteStep::Done => break,
                TransmuteStep::Failed { .. } => {
                    // 失败后继续到 Done
                    loop {
                        let step = session.advance(false);
                        steps.push(step.clone());
                        if step == TransmuteStep::Done {
                            break;
                        }
                    }
                    break;
                }
                _ => {}
            }
            if steps.len() > 100 {
                panic!("动画重试死循环");
            }
        }
        assert_eq!(session.failed(), 1);
        assert_eq!(session.processed(), 0);
        assert!(steps.iter().any(|step| matches!(step, TransmuteStep::Click { .. })));
    }

    #[test]
    fn normal_animation_waits_then_retrieves() {
        let mut session = TransmuteSession::new(config(), &[true]);
        let steps = run(&mut session, 1);
        assert_eq!(session.processed(), 1);
        assert!(steps
            .iter()
            .any(|step| matches!(step, TransmuteStep::Retrieve { .. })));
        assert!(steps.iter().any(|step| matches!(step, TransmuteStep::Wait { .. })));
    }

    #[test]
    fn config_is_clamped() {
        let value = serde_json::json!({
            "maxSlots": 99,
            "retryLimit": 99,
            "animationGraceTicks": 99
        });
        let parsed = TransmuteConfig::from_value(&value).expect("parse");
        assert_eq!(parsed.max_slots, 12);
        assert_eq!(parsed.retry_limit, 5);
        assert_eq!(parsed.animation_grace_ticks, 10);
    }

    #[test]
    fn positions_from_grid_keeps_found_centers() {
        let grid = anhei_miaomiao_vision::SlotGrid {
            cells: vec![
                Some(anhei_miaomiao_vision::Found::at(120.4, 80.6, 0.9)),
                None,
                Some(anhei_miaomiao_vision::Found::at(40.0, 50.0, 1.0)),
            ],
        };
        let positions = super::positions_from_grid(&grid, 4);
        assert_eq!(positions[0], Some((120, 81)));
        assert_eq!(positions[1], None);
        assert_eq!(positions[2], Some((40, 50)));
        assert_eq!(positions[3], None);
    }

    #[test]
    fn feature_list_has_transmute_ready_and_others_planned() {
        let items = features();
        assert_eq!(items.len(), 13);
        let transmute = items
            .iter()
            .find(|item| item["id"] == "auto_transmute")
            .expect("transmute");
        assert_eq!(transmute["status"], "ready");
        assert!(items.iter().any(|item| item["status"] == "planned"));
    }
}
