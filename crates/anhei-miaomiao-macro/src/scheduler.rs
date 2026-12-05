//! 宏调度器：纯本地状态机，启动只做状态迁移，不读取任何外部资格数据。
//!
//! 调度器仅依赖 `InputBackend` 与可注入的战斗快照；所有输出都可通过 MockBackend 断言。

use anhei_miaomiao_domain::scheme::{InputBackendKind, Scheme, Workbench};
use anhei_miaomiao_input::{EmergencyStop, Hotkey, InputBackend, InputError, CTRL_F12};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::{Arc, Mutex};

use crate::smart_combat::{CastDecision, CombatSnapshot, SmartCombatDecider};
use crate::timeline::{Timeline, TimelineAction, TimelineEntry};

/// 急停绑定描述。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmergencyStopBinding {
    pub hotkey: Hotkey,
}

impl Default for EmergencyStopBinding {
    fn default() -> Self {
        Self { hotkey: CTRL_F12 }
    }
}

impl EmergencyStopBinding {
    /// 判断按键是否为急停键。
    pub fn matches(&self, hotkey: Hotkey) -> bool {
        hotkey == self.hotkey
    }
}

/// 宏执行节奏（复刻原版 1.3.4「兼容模式」与 1.2.6「1ms 极速时间线」）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ExecutionMode {
    /// 兼容节奏：8ms 最小间隔，不占高精度定时器。
    #[default]
    Compat,
    /// 极速节奏：1ms。
    Turbo,
}

impl ExecutionMode {
    pub fn tick_ms(self) -> u64 {
        match self {
            ExecutionMode::Compat => 8,
            ExecutionMode::Turbo => 1,
        }
    }
}

/// 宏运行阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MacroPhase {
    #[default]
    Idle,
    Running,
    Paused,
    Stopped,
}

/// 状态广播内容。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MacroStatus {
    pub phase: MacroPhase,
    pub reason: Option<String>,
    pub degraded: bool,
}

impl MacroStatus {
    fn new(phase: MacroPhase, reason: Option<String>, degraded: bool) -> Self {
        Self {
            phase,
            reason,
            degraded,
        }
    }
}

/// 状态广播出口；application 层桥接到事件总线。
pub trait StatusEmitter: Send + Sync {
    fn emit_status(&self, status: &MacroStatus);
}

/// 调度器错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MacroError {
    NotRunning,
    NoActiveScheme,
    DisabledScheme,
    Backend(String),
}

impl fmt::Display for MacroError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotRunning => write!(formatter, "macro is not running"),
            Self::NoActiveScheme => write!(formatter, "no active scheme"),
            Self::DisabledScheme => write!(formatter, "scheme is disabled"),
            Self::Backend(reason) => write!(formatter, "input backend error: {reason}"),
        }
    }
}

impl std::error::Error for MacroError {}

impl From<InputError> for MacroError {
    fn from(error: InputError) -> Self {
        Self::Backend(error.to_string())
    }
}

#[derive(Debug)]
struct SchedulerInner {
    phase: MacroPhase,
    scheme: Option<Scheme>,
    timeline: Timeline,
    decider: Option<SmartCombatDecider>,
    allowed_processes: Vec<String>,
    elapsed_ms: u64,
    tick_ms: u64,
    loop_enabled: bool,
    degraded_reason: Option<String>,
}

impl Default for SchedulerInner {
    fn default() -> Self {
        Self {
            phase: MacroPhase::Idle,
            scheme: None,
            timeline: Timeline::default(),
            decider: None,
            allowed_processes: Vec::new(),
            elapsed_ms: 0,
            tick_ms: 16,
            loop_enabled: false,
            degraded_reason: None,
        }
    }
}

/// 宏调度器。
pub struct Scheduler {
    backend: Arc<dyn InputBackend>,
    emitter: Arc<dyn StatusEmitter>,
    inner: Mutex<SchedulerInner>,
}

impl fmt::Debug for Scheduler {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Scheduler")
            .field("backend", &self.backend.name())
            .field("phase", &self.phase())
            .finish()
    }
}

impl Scheduler {
    /// 创建调度器。
    pub fn new(backend: Arc<dyn InputBackend>, emitter: Arc<dyn StatusEmitter>) -> Self {
        Self {
            backend,
            emitter,
            inner: Mutex::new(SchedulerInner::default()),
        }
    }

    /// 设置每次 `tick()` 推进的毫秒数。
    /// 是否循环回放时间线（默认开启；回放期间按住的键跨循环保持按下）。
    pub fn set_loop_enabled(&self, enabled: bool) {
        self.inner.lock().unwrap_or_else(|error| error.into_inner()).loop_enabled = enabled;
    }

    /// 当前调度周期（毫秒）。
    pub fn tick_ms(&self) -> u64 {
        self.inner.lock().unwrap_or_else(|error| error.into_inner()).tick_ms
    }

    /// 设置执行节奏；同时把调度 tick 调整为 8ms/1ms。
    pub fn set_execution_mode(&self, mode: ExecutionMode) {
        self.set_tick_ms(mode.tick_ms());
    }

    pub fn set_tick_ms(&self, tick_ms: u64) {
        self.inner.lock().unwrap_or_else(|error| error.into_inner()).tick_ms = tick_ms.max(1);
    }

    /// 设置允许的前台进程名；空列表表示不限制。
    pub fn set_allowed_processes(&self, processes: Vec<String>) {
        let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        inner.allowed_processes = processes.clone();
        if let Some(decider) = inner.decider.as_mut() {
            *decider = decider.clone().with_allowed_processes(processes);
        }
    }

    /// 启动方案：只做本地状态迁移与降级处理，没有任何额外条件分支。
    pub fn start(&self, scheme: Scheme) -> Result<MacroStatus, MacroError> {
        if !scheme.enabled {
            return Err(MacroError::DisabledScheme);
        }
        let gamepad = scheme.input_backend == InputBackendKind::Gamepad;
        let mut effective = scheme.clone();
        let mut degraded_reason = None;
        if gamepad && effective.all_skill_slots().iter().any(|slot| slot.has_stationary_whirlwind()) {
            degraded_reason = Some("gamepad-stationary-whirlwind-disabled".to_owned());
            effective.skill_slots = effective
                .skill_slots
                .iter()
                .map(|slot| slot.without_stationary_whirlwind())
                .collect();
            effective.skill_slot = effective.skill_slot.without_stationary_whirlwind();
        }

        let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        inner.decider = Some(
            SmartCombatDecider::new(effective.smart_combat.clone())
                .with_allowed_processes(inner.allowed_processes.clone()),
        );
        inner.timeline = Timeline::from_scheme(&effective);
        inner.scheme = Some(effective);
        inner.elapsed_ms = 0;
        inner.degraded_reason = degraded_reason.clone();
        inner.phase = MacroPhase::Running;
        let status = MacroStatus::new(
            MacroPhase::Running,
            degraded_reason.clone(),
            degraded_reason.is_some(),
        );
        self.emitter.emit_status(&status);
        Ok(status)
    }

    /// 从工作台启动选中的方案；仅按本地存储内容选择，不做外部查询。
    pub fn start_from_workbench(&self, workbench: &Workbench) -> Result<MacroStatus, MacroError> {
        let scheme = workbench
            .find_scheme(workbench.chosen_scheme_id())
            .ok_or(MacroError::NoActiveScheme)?;
        let mut processes = workbench.game_process_names.clone();
        if !workbench.target_process_name.is_empty() {
            processes.push(workbench.target_process_name.clone());
        }
        self.set_allowed_processes(processes);
        self.start(scheme.clone())
    }

    /// 当前阶段。
    pub fn phase(&self) -> MacroPhase {
        self.inner.lock().unwrap_or_else(|error| error.into_inner()).phase
    }

    /// 当前状态快照（不触发广播）。
    pub fn status(&self) -> MacroStatus {
        let inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        MacroStatus::new(
            inner.phase,
            inner.degraded_reason.clone(),
            inner.degraded_reason.is_some(),
        )
    }

    /// 推进一个调度周期，返回本周期实际下发的事件。
    pub fn tick(&self, snapshot: &CombatSnapshot) -> Result<Vec<TimelineEntry>, MacroError> {
        let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        if inner.phase != MacroPhase::Running {
            return Ok(Vec::new());
        }
        let decision = inner
            .decider
            .as_ref()
            .map_or(CastDecision::Cast, |decider| decider.decide(snapshot));
        if decision == CastDecision::Pause {
            inner.phase = MacroPhase::Paused;
            let status = MacroStatus::new(MacroPhase::Paused, Some("foreground-mismatch".to_owned()), false);
            self.emitter.emit_status(&status);
            return Ok(Vec::new());
        }

        inner.elapsed_ms = inner.elapsed_ms.saturating_add(inner.tick_ms);
        let elapsed = inner.elapsed_ms;
        let due = inner.timeline.advance(elapsed);
        if decision == CastDecision::NoCast {
            return Ok(Vec::new());
        }
        for entry in &due {
            apply_entry(self.backend.as_ref(), entry)?;
        }
        if inner.loop_enabled && !inner.timeline.is_empty() && inner.timeline.cursor() >= inner.timeline.len() {
            inner.timeline.reset_cursor();
            // 回到时间线起点重新计时；按下的键不主动释放，形成「跨循环保持按住」。
            inner.elapsed_ms = 0;
        }
        Ok(due)
    }

    /// 停止宏并释放所有按键。
    pub fn stop(&self) -> MacroStatus {
        let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        inner.phase = MacroPhase::Stopped;
        let _ = self.backend.release_all();
        let status = MacroStatus::new(MacroPhase::Stopped, None, false);
        self.emitter.emit_status(&status);
        status
    }

    /// 注册急停清理：由 CTRL+F12 触发，逆序执行并释放按键。
    pub fn attach_emergency_stop(self: &Arc<Self>, stop: &Arc<EmergencyStop>) {
        stop.register_backend(self.backend.clone());
        let scheduler = Arc::clone(self);
        stop.register("宏", move || {
            scheduler.stop();
        });
    }
}

fn apply_entry(backend: &dyn InputBackend, entry: &TimelineEntry) -> Result<(), MacroError> {
    match entry.action {
        TimelineAction::KeyTap(code) if code > 0 => backend.tap(code)?,
        TimelineAction::KeyDown(code) if code > 0 => backend.down(code)?,
        TimelineAction::KeyUp(code) if code > 0 => backend.up(code)?,
        TimelineAction::MouseClick(button) if button > 0 => {
            backend.mouse_click(button, 0, 0)?;
        }
        TimelineAction::MouseWheel(delta) => backend.mouse_wheel(delta)?,
        TimelineAction::MouseClick(_)
        | TimelineAction::KeyTap(_)
        | TimelineAction::KeyDown(_)
        | TimelineAction::KeyUp(_)
        | TimelineAction::Wait => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{EmergencyStopBinding, MacroError, MacroPhase, MacroStatus, Scheduler, StatusEmitter};
    use crate::smart_combat::CombatSnapshot;
    use super::ExecutionMode;
    use anhei_miaomiao_input::InputEventKind;
    use anhei_miaomiao_domain::scheme::{
        InputBackendKind, RotationStep, Scheme, SkillSlot, SmartCombatConfig, StationaryWhirlwind,
        TimedAction, Workbench,
    };
    use anhei_miaomiao_input::{EmergencyStop, Hotkey, InputBackend, MockBackend, CTRL_F12};
    use std::sync::{Arc, Mutex};

    #[derive(Debug, Default)]
    struct StatusLog {
        statuses: Mutex<Vec<MacroStatus>>,
    }

    impl StatusEmitter for StatusLog {
        fn emit_status(&self, status: &MacroStatus) {
            self.statuses.lock().expect("lock").push(status.clone());
        }
    }

    fn full_scheme() -> Scheme {
        Scheme {
            id: "s1".to_owned(),
            name: "战斗方案".to_owned(),
            enabled: true,
            input_backend: InputBackendKind::Standard,
            skill_slot: SkillSlot {
                key: "Q".to_owned(),
                ..SkillSlot::default()
            },
            rotation_steps: vec![
                RotationStep {
                    id: "r1".to_owned(),
                    action: "down".to_owned(),
                    key: "Shift".to_owned(),
                    delay_ms: 1,
                    enabled: true,
                },
                RotationStep {
                    id: "r2".to_owned(),
                    action: "tap".to_owned(),
                    key: "Q".to_owned(),
                    delay_ms: 2,
                    enabled: true,
                },
                RotationStep {
                    id: "r3".to_owned(),
                    action: "up".to_owned(),
                    key: "Shift".to_owned(),
                    delay_ms: 1,
                    enabled: true,
                },
            ],
            timed_actions: vec![TimedAction {
                id: "t1".to_owned(),
                at_ms: 2,
                action: "mouseClick".to_owned(),
                key: "LeftMouse".to_owned(),
                enabled: true,
            }],
            smart_combat: SmartCombatConfig::default(),
            ..Scheme::default()
        }
    }

    fn new_scheduler() -> (Arc<MockBackend>, Arc<StatusLog>, Scheduler) {
        let backend = Arc::new(MockBackend::default());
        let log = Arc::new(StatusLog::default());
        let scheduler = Scheduler::new(backend.clone() as Arc<dyn InputBackend>, log.clone());
        (backend, log, scheduler)
    }

    #[test]
    fn execution_mode_sets_tick_and_wheel_dispatches() {
        let (backend, _log, scheduler) = new_scheduler();
        scheduler.set_execution_mode(ExecutionMode::Turbo);
        assert_eq!(scheduler.tick_ms(), 1);
        scheduler.set_execution_mode(ExecutionMode::Compat);
        assert_eq!(scheduler.tick_ms(), 8);
        let mut scheme = full_scheme();
        scheme.rotation_steps.clear();
        scheme.timed_actions = vec![TimedAction {
            id: "wheel".to_owned(),
            at_ms: 0,
            action: "wheelUp".to_owned(),
            key: String::new(),
            enabled: true,
        }];
        scheduler.start(scheme).expect("start");
        let applied = scheduler
            .tick(&CombatSnapshot::new(1, "game.exe", 100))
            .expect("tick");
        assert_eq!(applied.len(), 1);
        let events = backend.events();
        assert!(events
            .iter()
            .any(|event| event.kind == InputEventKind::Wheel && event.x == 120));
    }

    #[test]
    fn loop_replays_and_keeps_held_keys() {
        let (backend, _log, scheduler) = new_scheduler();
        let scheme = Scheme {
            enabled: true,
            rotation_steps: vec![
                RotationStep {
                    id: "hold".to_owned(),
                    action: "down".to_owned(),
                    key: "Shift".to_owned(),
                    delay_ms: 1,
                    enabled: true,
                },
                RotationStep {
                    id: "tap".to_owned(),
                    action: "tap".to_owned(),
                    key: "Q".to_owned(),
                    delay_ms: 1,
                    enabled: true,
                },
            ],
            timed_actions: vec![],
            ..Scheme::default()
        };
        scheduler.start(scheme).expect("start");
        scheduler.set_loop_enabled(true);
        let snapshot = CombatSnapshot::new(1, "game.exe", 100);
        let _ = scheduler.tick(&snapshot).expect("tick 1");
        let _ = scheduler.tick(&snapshot).expect("tick 2");
        let events = backend.events();
        assert_eq!(events.len(), 4, "events={events:?}");
        assert_eq!(events[0].kind, InputEventKind::Down);
        assert_eq!(events[1].kind, InputEventKind::Tap);
        assert_eq!(events[2].kind, InputEventKind::Down);
        assert_eq!(events[3].kind, InputEventKind::Tap);
        // 跨循环 Shift 仍保持按下，没有被释放。
        assert!(backend.pressed_keys().contains(&16));
        // 关闭循环后，已复位的时间线还会完整跑最后一遍，再之后不再下发。
        scheduler.set_loop_enabled(false);
        let _ = scheduler.tick(&snapshot).expect("tick 3");
        assert_eq!(backend.events().len(), 6);
        let _ = scheduler.tick(&snapshot).expect("tick 4");
        assert_eq!(backend.events().len(), 6);
    }

    #[test]
    fn start_directly_enters_running_without_extra_conditions() {
        let (_backend, log, scheduler) = new_scheduler();
        let status = scheduler.start(full_scheme()).expect("start");
        assert_eq!(status.phase, MacroPhase::Running);
        assert!(!status.degraded);
        assert_eq!(scheduler.phase(), MacroPhase::Running);
        assert_eq!(log.statuses.lock().expect("lock")[0].phase, MacroPhase::Running);
    }

    #[test]
    fn disabled_scheme_is_rejected() {
        let (_backend, _log, scheduler) = new_scheduler();
        let scheme = Scheme {
            enabled: false,
            ..full_scheme()
        };
        assert_eq!(scheduler.start(scheme), Err(MacroError::DisabledScheme));
        assert_eq!(scheduler.phase(), MacroPhase::Idle);
    }

    #[test]
    fn tick_before_start_emits_no_input() {
        let (backend, _log, scheduler) = new_scheduler();
        let applied = scheduler
            .tick(&CombatSnapshot::new(9, "game.exe", 100))
            .expect("tick");
        assert!(applied.is_empty());
        assert!(backend.events().is_empty());
    }

    #[test]
    fn tick_applies_full_combo_sequence_without_duplicates() {
        let (backend, _log, scheduler) = new_scheduler();
        scheduler.set_tick_ms(5);
        scheduler.start(full_scheme()).expect("start");
        let snapshot = CombatSnapshot::new(9, "game.exe", 100);
        scheduler.tick(&snapshot).expect("first tick");
        scheduler.tick(&snapshot).expect("second tick");
        scheduler.tick(&snapshot).expect("third tick");
        let kinds = backend
            .events()
            .iter()
            .map(|event| (event.kind, event.key_code))
            .collect::<Vec<_>>();
        assert_eq!(kinds.len(), 4);
        assert_eq!(kinds[0].1, 16);
        assert_eq!(kinds[1].1, 1);
        assert_eq!(kinds[2].1, 81);
        assert_eq!(kinds[3].1, 16);
        assert!(backend.pressed_keys().is_empty());
    }

    #[test]
    fn smart_combat_below_threshold_writes_no_attack_key() {
        let (backend, _log, scheduler) = new_scheduler();
        let scheme = Scheme {
            smart_combat: SmartCombatConfig {
                enabled: true,
                min_monster_count: 2,
                ..SmartCombatConfig::default()
            },
            ..full_scheme()
        };
        scheduler.start(scheme).expect("start");
        scheduler.set_tick_ms(100);
        scheduler
            .tick(&CombatSnapshot::new(1, "game.exe", 100))
            .expect("tick");
        let attacks: Vec<u16> = backend
            .events()
            .iter()
            .filter(|event| event.key_code == 81)
            .map(|event| event.key_code)
            .collect();
        assert!(attacks.is_empty());
    }

    #[test]
    fn foreground_mismatch_pauses_and_emits_status() {
        let (backend, log, scheduler) = new_scheduler();
        let scheme = Scheme {
            smart_combat: SmartCombatConfig {
                require_game_foreground: true,
                ..SmartCombatConfig::default()
            },
            ..full_scheme()
        };
        scheduler.start(scheme).expect("start");
        scheduler.set_allowed_processes(vec!["game.exe".to_owned()]);
        scheduler
            .tick(&CombatSnapshot::new(3, "other.exe", 100))
            .expect("tick");
        assert_eq!(scheduler.phase(), MacroPhase::Paused);
        assert!(backend.events().is_empty());
        let statuses = log.statuses.lock().expect("lock");
        assert!(statuses.iter().any(|status| status.phase == MacroPhase::Paused));
    }

    #[test]
    fn gamepad_mode_disables_stationary_whirlwind_and_emits_degradation() {
        let (_backend, log, scheduler) = new_scheduler();
        let scheme = Scheme {
            input_backend: InputBackendKind::Gamepad,
            skill_slot: SkillSlot {
                key: "Q".to_owned(),
                stationary_whirlwind: StationaryWhirlwind {
                    enabled: true,
                    ..StationaryWhirlwind::default()
                },
                ..SkillSlot::default()
            },
            ..full_scheme()
        };
        let status = scheduler.start(scheme).expect("start");
        assert!(status.degraded);
        assert_eq!(
            status.reason.as_deref(),
            Some("gamepad-stationary-whirlwind-disabled")
        );
        assert!(scheduler.status().degraded);
        assert!(log.statuses.lock().expect("lock").iter().any(|item| item.degraded));
    }

    #[test]
    fn gamepad_mode_without_stationary_whirlwind_does_not_degrade() {
        let (_backend, log, scheduler) = new_scheduler();
        let scheme = Scheme {
            input_backend: InputBackendKind::Gamepad,
            skill_slot: SkillSlot {
                key: "Q".to_owned(),
                stationary_whirlwind: StationaryWhirlwind::default(),
                ..SkillSlot::default()
            },
            ..full_scheme()
        };
        let status = scheduler.start(scheme).expect("start");
        assert!(!status.degraded);
        assert_eq!(status.reason, None);
        let statuses = log.statuses.lock().expect("lock");
        assert!(!statuses
            .iter()
            .any(|item| item.degraded || item.reason.is_some()));
    }

    #[test]
    fn start_from_workbench_uses_selected_scheme_id() {
        let (_backend, _log, scheduler) = new_scheduler();
        let bench = Workbench {
            selected_scheme_id: "s1".to_owned(),
            target_process_name: "game.exe".to_owned(),
            schemes: vec![full_scheme()],
            ..Workbench::default()
        };
        let status = scheduler.start_from_workbench(&bench).expect("start");
        assert_eq!(status.phase, MacroPhase::Running);
    }

    #[test]
    fn stop_releases_keys_and_broadcasts_stopped() {
        let (backend, log, scheduler) = new_scheduler();
        backend.down(16).expect("down");
        scheduler.start(full_scheme()).expect("start");
        let status = scheduler.stop();
        assert_eq!(status.phase, MacroPhase::Stopped);
        assert!(backend.pressed_keys().is_empty());
        assert_eq!(log.statuses.lock().expect("lock").last().expect("last").phase, MacroPhase::Stopped);
    }

    #[test]
    fn ctrl_f12_stops_all_with_reverse_cleanup_order() {
        let (backend, _log, scheduler) = new_scheduler();
        backend.down(16).expect("down");
        let scheduler = Arc::new(scheduler);
        scheduler.start(full_scheme()).expect("start");
        let stop = Arc::new(EmergencyStop::new());
        scheduler.attach_emergency_stop(&stop);
        let calls = Arc::new(Mutex::new(Vec::new()));
        for name in ["罗盘", "手柄"] {
            let calls = Arc::clone(&calls);
            stop.register(name, move || calls.lock().expect("lock").push(name));
        }
        let fired = stop.handle_hotkey(CTRL_F12);
        assert_eq!(fired, vec!["手柄", "罗盘", "宏", "release-all"]);
        assert_eq!(*calls.lock().expect("lock"), vec!["手柄", "罗盘"]);
        assert_eq!(scheduler.phase(), MacroPhase::Stopped);
        assert!(backend.pressed_keys().is_empty());
    }

    #[test]
    fn emergency_stop_binding_only_matches_ctrl_f12() {
        let binding = EmergencyStopBinding::default();
        assert!(binding.matches(CTRL_F12));
        assert!(!binding.matches(Hotkey { control: false, key_code: 123 }));
    }
}
