//! 本地脚本沙箱：三环境能力白名单、调用分发、预算中断与记录。
//!
//! 默认构建是纯 Rust 沙箱模型，不引入 Luau 运行时；显式启用 `luau` feature 后
//! 才链接 mlua（Luau，JIT=false），默认构建不受本机 C 工具链影响。

pub mod callbacks;
pub mod capabilities;
pub mod mock_capabilities;
pub mod sandbox;

pub use callbacks::{CapabilityCall, CapabilityInvoker};
pub use capabilities::{
    CapabilityError, CapabilityRegistry, CapabilityRoute, CapabilitySpec, LuaEnv, CAPABILITIES,
};
pub use mock_capabilities::MockCapabilities;
pub use sandbox::{
    run_script, AtomicInterrupt, InterruptFlag, NeverInterrupt, Sandbox, SandboxConfig,
    SandboxError, SandboxReport,
};

/// crate 标识。
pub const CRATE_ID: &str = "anhei-miaomiao-lua";

/// 真实 Luau 运行时是否已链接。
#[cfg(feature = "luau")]
pub fn luau_linked() -> bool {
    // 仅用于证明 feature 分支可编译；默认构建不会进入这里。
    let lua = mlua::Lua::new();
    lua.globals().set("__anhei_luau", "0.663").is_ok()
}

/// 默认构建不链接 Luau。
#[cfg(not(feature = "luau"))]
pub fn luau_linked() -> bool {
    false
}
