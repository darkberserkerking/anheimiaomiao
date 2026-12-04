//! 能力白名单查询：worker 只暴露当前环境允许的 API 名称。

pub use anhei_miaomiao_lua::{
    CapabilityError, CapabilityRegistry, CapabilityRoute, CapabilitySpec, LuaEnv, CAPABILITIES,
};

/// 当前环境允许的 API 名称。
pub fn allowed_apis(env: LuaEnv) -> Vec<&'static str> {
    CapabilityRegistry::new()
        .allowed(env)
        .into_iter()
        .map(|spec| spec.api)
        .collect()
}

/// 判断环境是否允许某个 API。
pub fn is_allowed(env: LuaEnv, api: &str) -> bool {
    CapabilityRegistry::new().check(env, api).is_ok()
}
