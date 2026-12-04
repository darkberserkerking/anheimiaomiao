//! 沙箱重导出：worker 与上层共用同一套预算/中断契约。

pub use anhei_miaomiao_lua::{
    AtomicInterrupt, InterruptFlag, NeverInterrupt, Sandbox, SandboxConfig, SandboxError,
    SandboxReport,
};
