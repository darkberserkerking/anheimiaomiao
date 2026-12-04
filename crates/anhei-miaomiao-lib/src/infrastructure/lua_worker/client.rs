//! 脚本 worker 客户端：在本地同步执行沙箱脚本，不启动子进程或网络监听。

use anhei_miaomiao_lua::{
    AtomicInterrupt, CapabilityInvoker, LuaEnv, Sandbox, SandboxConfig, SandboxError,
    SandboxReport,
};
use std::sync::Arc;

/// 本地脚本 worker。
pub struct LuaWorkerClient {
    sandbox: Sandbox,
    invoker: Arc<dyn CapabilityInvoker>,
}

impl std::fmt::Debug for LuaWorkerClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LuaWorkerClient")
            .field("timeout_ms", &self.sandbox.config().timeout_ms)
            .finish()
    }
}

impl LuaWorkerClient {
    /// 创建 worker。
    pub fn new(invoker: Arc<dyn CapabilityInvoker>, config: SandboxConfig) -> Self {
        Self {
            sandbox: Sandbox::new(config),
            invoker,
        }
    }

    /// 使用默认预算创建 worker。
    pub fn with_defaults(invoker: Arc<dyn CapabilityInvoker>) -> Self {
        Self::new(invoker, SandboxConfig::default())
    }

    /// 当前沙箱配置。
    pub fn config(&self) -> &SandboxConfig {
        self.sandbox.config()
    }

    /// 执行脚本；中断由调用方通过 `AtomicInterrupt` 注入。
    pub fn run(
        &self,
        source: &str,
        env: LuaEnv,
        interrupt: &AtomicInterrupt,
    ) -> Result<SandboxReport, SandboxError> {
        self.sandbox.run(source, env, Arc::clone(&self.invoker), interrupt)
    }

    /// 在默认中断标志下执行脚本。
    pub fn run_once(&self, source: &str, env: LuaEnv) -> Result<SandboxReport, SandboxError> {
        self.run(source, env, &AtomicInterrupt::new())
    }
}

#[cfg(test)]
mod tests {
    use super::LuaWorkerClient;
    use anhei_miaomiao_lua::{LuaEnv, MockCapabilities, SandboxConfig, SandboxError};
    use std::sync::Arc;

    #[test]
    fn worker_runs_finite_script() {
        let mock = Arc::new(MockCapabilities::new());
        let worker = LuaWorkerClient::with_defaults(mock.clone());
        let report = worker
            .run_once("notify.send(\"x\")\n", LuaEnv::MagicBox)
            .expect("run");
        assert_eq!(report.calls.len(), 1);
        assert_eq!(mock.count(), 1);
    }

    #[test]
    fn worker_denies_scheduled_capability() {
        let mock = Arc::new(MockCapabilities::new());
        let worker = LuaWorkerClient::with_defaults(mock);
        let error = worker
            .run_once("vision.find_text(\"x\")\n", LuaEnv::Scheduled)
            .expect_err("denied");
        assert!(error.to_string().contains("任务脚本不允许调用能力"));
        assert!(matches!(error, SandboxError::Forbidden(_)));
    }

    #[test]
    fn worker_timeout_budget_is_respected() {
        let mock = Arc::new(MockCapabilities::new());
        let worker = LuaWorkerClient::new(
            mock,
            SandboxConfig {
                timeout_ms: 20,
                ..SandboxConfig::default()
            },
        );
        let error = worker
            .run_once("while true do\nend\n", LuaEnv::MagicBox)
            .expect_err("timeout");
        assert!(matches!(error, SandboxError::Timeout { limit_ms: 20 }));
        assert_eq!(worker.config().timeout_ms, 20);
    }
}
