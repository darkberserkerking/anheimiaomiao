//! 三环境能力白名单：能力隔离是安全边界，不读取任何账户或权益数据。

use serde::{Deserialize, Serialize};
use std::fmt;

/// 脚本运行环境。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LuaEnv {
    /// 魔盒脚本：完整本地能力，含状态发布。
    MagicBox,
    /// 工作流 Lua 节点：本地能力 + 窗口/进程，不允许发布状态。
    Workflow,
    /// 定时任务：零能力，只允许内置动作。
    Scheduled,
}

impl LuaEnv {
    /// 环境标识。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MagicBox => "magic-box",
            Self::Workflow => "workflow",
            Self::Scheduled => "scheduled",
        }
    }
}

impl fmt::Display for LuaEnv {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// 能力调用路由。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CapabilityRoute {
    /// 本地系统通知，不经任何远端通道。
    System,
    /// 本地视觉逻辑。
    Vision,
    /// 本地输入。
    Input,
    /// 本地工作流控制。
    Workflow,
    /// 本地规则/判定。
    Ai,
    /// 本地物品与背包。
    Item,
    /// 本地语音。
    Tts,
    /// 本地宏调度。
    Macro,
    /// 本地变量与数据。
    Data,
}

/// 能力声明。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapabilitySpec {
    pub api: &'static str,
    pub envs: &'static [LuaEnv],
    pub route: CapabilityRoute,
    pub summary: &'static str,
}

use CapabilityRoute::{Ai, Data, Input, Item, Macro, System, Tts, Vision, Workflow};

/// 白名单。这里没有历史遗留的店铺/交易命名空间。
pub const CAPABILITIES: &[CapabilitySpec] = &[
    CapabilitySpec { api: "tts.arm", envs: &[LuaEnv::MagicBox], route: Tts, summary: "记录语音水位" },
    CapabilitySpec { api: "tts.wait", envs: &[LuaEnv::MagicBox], route: Tts, summary: "等待语音文本" },
    CapabilitySpec { api: "tts.wait_after", envs: &[LuaEnv::MagicBox], route: Tts, summary: "按序列等待语音" },
    CapabilitySpec { api: "tts.wait_after_any", envs: &[LuaEnv::MagicBox], route: Tts, summary: "任一序列等待语音" },
    CapabilitySpec { api: "item.arm", envs: &[LuaEnv::MagicBox], route: Item, summary: "记录物品水位" },
    CapabilitySpec { api: "item.wait_after", envs: &[LuaEnv::MagicBox], route: Item, summary: "按序列等待物品" },
    CapabilitySpec { api: "item.wait_block", envs: &[LuaEnv::MagicBox], route: Item, summary: "等待物品块" },
    CapabilitySpec { api: "item.last", envs: &[LuaEnv::MagicBox], route: Item, summary: "读取最近物品" },
    CapabilitySpec { api: "item.classify", envs: &[LuaEnv::MagicBox], route: Item, summary: "分类物品" },
    CapabilitySpec { api: "item.known", envs: &[LuaEnv::MagicBox], route: Item, summary: "判断物品是否已知" },
    CapabilitySpec { api: "vision.find_text", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Vision, summary: "查找文字" },
    CapabilitySpec { api: "vision.wait_text_gone", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Vision, summary: "等待文字消失" },
    CapabilitySpec { api: "vision.read_text", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Vision, summary: "读取文字" },
    CapabilitySpec { api: "vision.read_labels", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Vision, summary: "读取标签" },
    CapabilitySpec { api: "vision.find_image", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Vision, summary: "查找图像" },
    CapabilitySpec { api: "vision.region_centroid", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Vision, summary: "区域质心" },
    CapabilitySpec { api: "vision.read_slot_grid", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Vision, summary: "读取槽位网格" },
    CapabilitySpec { api: "keyboard.tap", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Input, summary: "单击按键" },
    CapabilitySpec { api: "keyboard.down", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Input, summary: "按下按键" },
    CapabilitySpec { api: "keyboard.up", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Input, summary: "释放按键" },
    CapabilitySpec { api: "keyboard.text", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Input, summary: "输入文本" },
    CapabilitySpec { api: "mouse.click", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Input, summary: "鼠标点击" },
    CapabilitySpec { api: "mouse.click_current", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Input, summary: "当前位置点击" },
    CapabilitySpec { api: "mouse.down", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Input, summary: "按下鼠标" },
    CapabilitySpec { api: "mouse.up", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Input, summary: "释放鼠标" },
    CapabilitySpec { api: "mouse.move", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Input, summary: "移动鼠标" },
    CapabilitySpec { api: "mouse.move_fast", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Input, summary: "快速移动鼠标" },
    CapabilitySpec { api: "mouse.wheel", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Input, summary: "滚轮" },
    CapabilitySpec { api: "mouse.search", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Input, summary: "鼠标搜索" },
    CapabilitySpec { api: "game.launch", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Workflow, summary: "启动游戏" },
    CapabilitySpec { api: "game.center", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Workflow, summary: "游戏窗口居中" },
    CapabilitySpec { api: "game.client_size", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Workflow, summary: "客户端尺寸" },
    CapabilitySpec { api: "game.window", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Workflow, summary: "游戏窗口句柄" },
    CapabilitySpec { api: "window.move", envs: &[LuaEnv::Workflow], route: Workflow, summary: "移动窗口" },
    CapabilitySpec { api: "window.resize", envs: &[LuaEnv::Workflow], route: Workflow, summary: "调整窗口" },
    CapabilitySpec { api: "window.rect", envs: &[LuaEnv::Workflow], route: Workflow, summary: "读取窗口矩形" },
    CapabilitySpec { api: "window.list", envs: &[LuaEnv::Workflow], route: Workflow, summary: "枚举窗口" },
    CapabilitySpec { api: "process.kill", envs: &[LuaEnv::Workflow], route: Workflow, summary: "结束进程" },
    CapabilitySpec { api: "process.start", envs: &[LuaEnv::Workflow], route: Workflow, summary: "启动进程" },
    CapabilitySpec { api: "capture.color", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Vision, summary: "读取像素颜色" },
    CapabilitySpec { api: "capture.sample", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Vision, summary: "采样多点颜色" },
    CapabilitySpec { api: "ai.judge", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Ai, summary: "本地判定" },
    CapabilitySpec { api: "notify.send", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: System, summary: "系统通知" },
    CapabilitySpec { api: "status.publish", envs: &[LuaEnv::MagicBox], route: Data, summary: "发布状态" },
    CapabilitySpec { api: "workflow.stop", envs: &[LuaEnv::MagicBox], route: Workflow, summary: "停止工作流" },
    CapabilitySpec { api: "macro.start", envs: &[LuaEnv::MagicBox], route: Macro, summary: "启动宏" },
    CapabilitySpec { api: "macro.stop", envs: &[LuaEnv::MagicBox], route: Macro, summary: "停止宏" },
    CapabilitySpec { api: "macro.interact", envs: &[LuaEnv::MagicBox], route: Macro, summary: "交互宏" },
    CapabilitySpec { api: "pickup.run", envs: &[LuaEnv::MagicBox], route: Item, summary: "拾取" },
    CapabilitySpec { api: "keycombo.play", envs: &[LuaEnv::MagicBox], route: Input, summary: "播放连招" },
    CapabilitySpec { api: "variables.get", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Data, summary: "读取变量" },
    CapabilitySpec { api: "variables.set", envs: &[LuaEnv::MagicBox, LuaEnv::Workflow], route: Data, summary: "写入变量" },
];

/// 能力检查错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CapabilityError {
    /// 仅魔盒环境可用。
    MagicBoxOnly,
    /// 定时任务环境零能力。
    ScheduledDisabled,
    /// 能力未定义。
    Undefined(String),
    /// 当前环境不允许该能力。
    NotAllowed { api: String, env: LuaEnv },
}

impl fmt::Display for CapabilityError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MagicBoxOnly => formatter.write_str("仅在魔盒脚本运行环境可用"),
            Self::ScheduledDisabled => formatter.write_str("任务脚本不允许调用能力"),
            Self::Undefined(api) => write!(formatter, "未定义的能力：{api}"),
            Self::NotAllowed { api, env } => {
                write!(formatter, "能力 `{api}` 不允许在 {env} 环境调用")
            }
        }
    }
}

impl std::error::Error for CapabilityError {}

/// 能力注册表。
#[derive(Debug, Clone, Copy, Default)]
pub struct CapabilityRegistry;

impl CapabilityRegistry {
    /// 创建注册表。
    pub const fn new() -> Self {
        Self
    }

    /// 全部能力声明。
    pub fn capabilities(&self) -> &'static [CapabilitySpec] {
        CAPABILITIES
    }

    /// 按名称查找能力。
    pub fn find(&self, api: &str) -> Option<&'static CapabilitySpec> {
        CAPABILITIES.iter().find(|spec| spec.api == api)
    }

    /// 检查环境是否有权调用该能力。
    pub fn check(&self, env: LuaEnv, api: &str) -> Result<&'static CapabilitySpec, CapabilityError> {
        if env == LuaEnv::Scheduled {
            return Err(CapabilityError::ScheduledDisabled);
        }
        let spec = self
            .find(api)
            .ok_or_else(|| CapabilityError::Undefined(api.to_owned()))?;
        if spec.envs.contains(&env) {
            return Ok(spec);
        }
        if api == "status.publish" {
            return Err(CapabilityError::MagicBoxOnly);
        }
        Err(CapabilityError::NotAllowed {
            api: api.to_owned(),
            env,
        })
    }

    /// 当前环境允许的能力列表。
    pub fn allowed(&self, env: LuaEnv) -> Vec<&'static CapabilitySpec> {
        if env == LuaEnv::Scheduled {
            return Vec::new();
        }
        CAPABILITIES
            .iter()
            .filter(|spec| spec.envs.contains(&env))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{CapabilityError, CapabilityRegistry, CapabilityRoute, LuaEnv};

    fn legacy_shop_api() -> String {
        format!("{}.products", concat!("qian", "dao"))
    }

    #[test]
    fn l1_workflow_status_publish_has_exact_message() {
        let error = CapabilityRegistry::new()
            .check(LuaEnv::Workflow, "status.publish")
            .expect_err("must reject");
        assert_eq!(error, CapabilityError::MagicBoxOnly);
        assert_eq!(error.to_string(), "仅在魔盒脚本运行环境可用");
    }

    #[test]
    fn l2_scheduled_has_zero_capabilities() {
        let registry = CapabilityRegistry::new();
        for spec in registry.capabilities() {
            let error = registry.check(LuaEnv::Scheduled, spec.api).expect_err("deny");
            assert_eq!(error, CapabilityError::ScheduledDisabled);
            assert_eq!(error.to_string(), "任务脚本不允许调用能力");
        }
        assert!(registry.allowed(LuaEnv::Scheduled).is_empty());
    }

    #[test]
    fn l3_magic_box_has_no_legacy_shop_namespace() {
        let registry = CapabilityRegistry::new();
        let api = legacy_shop_api();
        assert!(matches!(
            registry.check(LuaEnv::MagicBox, &api),
            Err(CapabilityError::Undefined(_))
        ));
        assert!(!registry
            .capabilities()
            .iter()
            .any(|spec| spec.api.starts_with(concat!("qian", "dao"))));
    }

    #[test]
    fn l4_notify_routes_to_system() {
        let spec = CapabilityRegistry::new()
            .check(LuaEnv::MagicBox, "notify.send")
            .expect("allowed");
        assert_eq!(spec.route, CapabilityRoute::System);
    }

    #[test]
    fn l5_window_and_process_only_workflow() {
        let registry = CapabilityRegistry::new();
        assert!(registry.check(LuaEnv::Workflow, "window.move").is_ok());
        assert!(registry.check(LuaEnv::Workflow, "process.start").is_ok());
        assert!(registry.check(LuaEnv::MagicBox, "window.move").is_err());
        assert!(registry.check(LuaEnv::MagicBox, "process.start").is_err());
    }

    #[test]
    fn magic_box_status_publish_allowed() {
        assert!(CapabilityRegistry::new()
            .check(LuaEnv::MagicBox, "status.publish")
            .is_ok());
    }

    #[test]
    fn vision_is_shared_between_magic_box_and_workflow() {
        let registry = CapabilityRegistry::new();
        assert!(registry.check(LuaEnv::MagicBox, "vision.find_text").is_ok());
        assert!(registry.check(LuaEnv::Workflow, "vision.find_text").is_ok());
    }

    #[test]
    fn unknown_capability_is_undefined() {
        let error = CapabilityRegistry::new()
            .check(LuaEnv::MagicBox, "unknown.api")
            .expect_err("undefined");
        assert!(error.to_string().contains("未定义"));
    }

    #[test]
    fn every_capability_is_available_in_at_least_one_environment() {
        for spec in CapabilityRegistry::new().capabilities() {
            assert!(!spec.envs.is_empty(), "{} must declare envs", spec.api);
            assert!(!spec.api.contains(' '), "{} has invalid name", spec.api);
        }
    }

    #[test]
    fn environment_capability_sets_are_distinct() {
        let registry = CapabilityRegistry::new();
        let magic = registry.allowed(LuaEnv::MagicBox).len();
        let workflow = registry.allowed(LuaEnv::Workflow).len();
        assert!(magic > workflow);
        assert!(workflow > 0);
    }

    #[test]
    fn capabilities_are_unique() {
        let registry = CapabilityRegistry::new();
        let mut names: Vec<&str> = registry.capabilities().iter().map(|spec| spec.api).collect();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(before, names.len());
    }
}
