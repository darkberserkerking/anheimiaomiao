//! 能力调用结构与分发 trait。

use serde::{Deserialize, Serialize};

use crate::capabilities::{CapabilityError, CapabilityRoute, LuaEnv};

/// 一次能力调用。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityCall {
    pub api: String,
    pub args: Vec<String>,
    pub env: LuaEnv,
    pub route: CapabilityRoute,
}

impl CapabilityCall {
    /// 构造调用。
    pub fn new(
        api: impl Into<String>,
        args: Vec<String>,
        env: LuaEnv,
        route: CapabilityRoute,
    ) -> Self {
        Self {
            api: api.into(),
            args,
            env,
            route,
        }
    }
}

/// 能力分发器。
pub trait CapabilityInvoker: Send + Sync {
    /// 执行一次能力调用，返回可序列化的结果文本。
    fn invoke(&self, call: &CapabilityCall) -> Result<String, CapabilityError>;
}
