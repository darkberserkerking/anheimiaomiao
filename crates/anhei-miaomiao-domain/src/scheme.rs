//! 宏方案与工作台的领域定义。
//!
//! 所有字段均带 `serde(default)`：旧版 `macro-workbench.store.json` 可以缺字段加载，
//! 未知字段被忽略，空数组按原样保留，不做任何字段重写。

use serde::{Deserialize, Serialize};

use crate::SCHEMA_VERSION;

/// 输入后端类型，默认使用系统标准输入。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum InputBackendKind {
    /// 系统标准输入。
    #[default]
    Standard,
    /// 手柄输入。
    Gamepad,
    /// 驱动后端，切换时按签名/权限条件降级。
    Interception,
    /// kmhid 驱动后端。
    #[serde(rename = "kmhid")]
    Kmhud,
    /// ghub 驱动后端。
    Ghub,
}

/// 触发器模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TriggerMode {
    /// 按一次开/关。
    #[default]
    Toggle,
    /// 按住运行。
    Hold,
}

/// 手柄按键绑定。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct GamepadBinding {
    pub buttons: Vec<String>,
}

/// 原地持续技能配置；手柄模式下必须禁用。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct StationaryWhirlwind {
    pub enabled: bool,
    pub trigger_mode: String,
    pub cast_mode: String,
    pub mouse_y_offset_percent: f32,
}

/// 技能槽配置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct SkillSlot {
    pub id: String,
    pub name: String,
    pub key: String,
    pub gamepad_binding: GamepadBinding,
    /// 旧版布尔字段，保留兼容；新版用 `stationary_whirlwind` 对象。
    pub legacy_stationary_whirlwind: bool,
    pub stationary_whirlwind: StationaryWhirlwind,
    pub cooldown_ms: u64,
    pub smart_combat_min_monster_count: u32,
}

impl SkillSlot {
    /// 该槽位是否启用了原地持续技能。
    pub fn has_stationary_whirlwind(&self) -> bool {
        self.stationary_whirlwind.enabled || self.legacy_stationary_whirlwind
    }

    /// 返回禁用原地持续技能后的副本。
    pub fn without_stationary_whirlwind(&self) -> Self {
        let mut slot = self.clone();
        slot.stationary_whirlwind.enabled = false;
        slot.legacy_stationary_whirlwind = false;
        slot
    }
}

/// 连招中的单步动作。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct RotationStep {
    pub id: String,
    /// `tap` / `down` / `up` / `mouseClick` / `skill` / `wait`。
    pub action: String,
    pub key: String,
    pub delay_ms: u64,
    pub enabled: bool,
}

/// 定时触发的动作。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct TimedAction {
    pub id: String,
    pub at_ms: u64,
    pub action: String,
    pub key: String,
    pub enabled: bool,
}

/// 移动与闪避配置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct MovementConfig {
    pub pointer_mode: String,
    pub engage_mode: String,
    pub auto_travel: bool,
    pub desired_min_px: u32,
    pub desired_max_px: u32,
    pub strafe_ms: u64,
    pub attack_window_ms: u64,
    pub dodge_enabled: bool,
    pub dodge_key: String,
    pub dodge_gap_px: u32,
    pub dodge_cooldown_ms: u64,
    pub dodge_side: String,
    pub mode_preset: String,
}

/// 智能战斗判定条件。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct SmartCombatConfig {
    pub enabled: bool,
    pub detect_radius: u32,
    pub min_monster_count: u32,
    pub aim_enabled: bool,
    pub aim_y_offset_px: i32,
    pub show_radius: bool,
    pub require_game_foreground: bool,
    pub movement: MovementConfig,
    pub dodge_floor_skills: Vec<String>,
    pub dodge_floor_key: String,
    pub dodge_floor_mode: String,
    pub dodge_floor_interval_ms: u64,
}

/// 触发配置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct TriggerConfig {
    pub key: String,
    pub gamepad_binding: GamepadBinding,
    pub mode: TriggerMode,
}

/// 强制移动配置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ForceMoveConfig {
    pub enabled: bool,
    pub binding: String,
}

/// HUD 状态配置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct MacroStatusHud {
    pub enabled: bool,
    pub exclude_from_capture: bool,
    pub font_size: u32,
    pub background_opacity_percent: u32,
    pub style_version: u32,
}

/// 单套宏方案。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Scheme {
    pub id: String,
    pub class_id: String,
    pub game_id: String,
    pub name: String,
    pub enabled: bool,
    pub require_game_foreground: bool,
    pub input_backend: InputBackendKind,
    pub output_mode: String,
    pub rotation_timing_mode: String,
    pub timing_profile: String,
    pub ready_baseline: u64,
    /// 旧版单技能槽，保留兼容。
    pub skill_slot: SkillSlot,
    /// 新版技能槽列表。
    pub skill_slots: Vec<SkillSlot>,
    pub rotation_steps: Vec<RotationStep>,
    pub timed_actions: Vec<TimedAction>,
    pub smart_combat: SmartCombatConfig,
    pub strategies: Vec<String>,
    pub rotation_profiles: Vec<String>,
    pub active_rotation_profile_id: String,
    pub separate_trigger_mode_bindings: bool,
    pub toggle_trigger_binding: String,
    pub hold_trigger_binding: String,
    pub force_move: ForceMoveConfig,
    pub trigger: TriggerConfig,
    pub gamepad_binding: GamepadBinding,
}

impl Scheme {
    /// 返回全部技能槽（新版优先，旧版非空时作为补充）。
    pub fn all_skill_slots(&self) -> Vec<SkillSlot> {
        if self.skill_slots.is_empty() && self.skill_slot != SkillSlot::default() {
            vec![self.skill_slot.clone()]
        } else {
            self.skill_slots.clone()
        }
    }

    /// 是否为手柄模式。
    pub fn is_gamepad(&self) -> bool {
        self.input_backend == InputBackendKind::Gamepad
    }
}

/// 策略定义。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Strategy {
    pub id: String,
    pub name: String,
    pub enabled: bool,
}

/// 连招档案。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct RotationProfile {
    pub id: String,
    pub name: String,
    pub step_ids: Vec<String>,
}

/// 宏工作台：保存多套方案与策略。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Workbench {
    pub schema_version: u32,
    /// 旧版选中方案 ID。
    pub active_scheme_id: String,
    /// 新版选中方案 ID。
    pub selected_scheme_id: String,
    pub schemes: Vec<Scheme>,
    pub custom_classes: Vec<String>,
    pub strategies: Vec<Strategy>,
    pub rotation_profiles: Vec<RotationProfile>,
    pub emergency_stop_binding: String,
    pub target_process_name: String,
    pub game_process_names: Vec<String>,
    pub skill_calibration_binding: String,
    pub macro_status_hud: MacroStatusHud,
}

impl Default for Workbench {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            active_scheme_id: String::new(),
            selected_scheme_id: String::new(),
            schemes: Vec::new(),
            custom_classes: Vec::new(),
            strategies: Vec::new(),
            rotation_profiles: Vec::new(),
            emergency_stop_binding: "CTRL+F12".to_owned(),
            target_process_name: String::new(),
            game_process_names: Vec::new(),
            skill_calibration_binding: "F9".to_owned(),
            macro_status_hud: MacroStatusHud::default(),
        }
    }
}

impl Workbench {
    /// 当前选中的方案 ID（优先新版字段）。
    pub fn chosen_scheme_id(&self) -> &str {
        if self.selected_scheme_id.is_empty() {
            &self.active_scheme_id
        } else {
            &self.selected_scheme_id
        }
    }

    /// 按 ID 查找方案；ID 为空时返回第一套启用的方案。
    pub fn find_scheme(&self, scheme_id: &str) -> Option<&Scheme> {
        if scheme_id.is_empty() {
            return self.schemes.iter().find(|scheme| scheme.enabled);
        }
        self.schemes.iter().find(|scheme| scheme.id == scheme_id)
    }
}
