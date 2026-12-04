//! 沙箱执行模型：默认纯 Rust 解析/预算/中断；`luau` feature 下可切到真实 Luau 运行时。

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::callbacks::{CapabilityCall, CapabilityInvoker};
use crate::capabilities::{CapabilityError, CapabilityRegistry, LuaEnv};

/// 中断标志。
pub trait InterruptFlag: Send + Sync {
    fn is_interrupted(&self) -> bool;
}

/// 原子中断标志。
#[derive(Debug, Default)]
pub struct AtomicInterrupt {
    flag: AtomicBool,
}

impl AtomicInterrupt {
    /// 创建未中断标志。
    pub fn new() -> Self {
        Self::default()
    }

    /// 触发中断。
    pub fn interrupt(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }

    /// 清除中断。
    pub fn clear(&self) {
        self.flag.store(false, Ordering::SeqCst);
    }
}

impl InterruptFlag for AtomicInterrupt {
    fn is_interrupted(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

/// 永不中断。
#[derive(Debug, Clone, Copy, Default)]
pub struct NeverInterrupt;

impl InterruptFlag for NeverInterrupt {
    fn is_interrupted(&self) -> bool {
        false
    }
}

/// 沙箱配置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxConfig {
    pub timeout_ms: u64,
    pub max_script_bytes: usize,
    /// 显式步数预算；为空时按 `timeout_ms` 一步一毫秒折算。
    pub step_budget: Option<usize>,
}

impl Default for SandboxConfig {
    fn default() -> Self {
        Self {
            timeout_ms: 100,
            max_script_bytes: 64 * 1024,
            step_budget: None,
        }
    }
}

/// 沙箱错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxError {
    Timeout { limit_ms: u64 },
    Interrupted,
    Forbidden(CapabilityError),
    ScriptTooLarge { limit: usize },
    Parse(String),
    Runtime(String),
}

impl fmt::Display for SandboxError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Timeout { limit_ms } => write!(formatter, "脚本超时（{limit_ms}ms）"),
            Self::Interrupted => formatter.write_str("脚本已中断"),
            Self::Forbidden(error) => write!(formatter, "{error}"),
            Self::ScriptTooLarge { limit } => write!(formatter, "脚本超过 {limit} 字节上限"),
            Self::Parse(reason) => write!(formatter, "脚本解析失败：{reason}"),
            Self::Runtime(reason) => write!(formatter, "脚本运行失败：{reason}"),
        }
    }
}

impl std::error::Error for SandboxError {}

impl From<CapabilityError> for SandboxError {
    fn from(error: CapabilityError) -> Self {
        Self::Forbidden(error)
    }
}

/// 沙箱执行报告。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SandboxReport {
    pub env: LuaEnv,
    pub calls: Vec<CapabilityCall>,
    pub steps_executed: usize,
    pub runtime: String,
}

impl SandboxReport {
    /// JSON 形式，便于事件广播。
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_owned())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    Call { api: String, args: Vec<String> },
    LoopForever,
    Noop,
}

/// 纯 Rust 沙箱：解析最小调用语法，按预算执行并响应中断。
#[derive(Debug, Clone)]
pub struct Sandbox {
    config: SandboxConfig,
}

impl Default for Sandbox {
    fn default() -> Self {
        Self::new(SandboxConfig::default())
    }
}

impl Sandbox {
    /// 创建沙箱。
    pub fn new(config: SandboxConfig) -> Self {
        Self { config }
    }

    /// 当前配置。
    pub fn config(&self) -> &SandboxConfig {
        &self.config
    }

    /// 执行脚本。
    pub fn run(
        &self,
        source: &str,
        env: LuaEnv,
        invoker: Arc<dyn CapabilityInvoker>,
        interrupt: &dyn InterruptFlag,
    ) -> Result<SandboxReport, SandboxError> {
        if source.len() > self.config.max_script_bytes {
            return Err(SandboxError::ScriptTooLarge {
                limit: self.config.max_script_bytes,
            });
        }
        #[cfg(feature = "luau")]
        {
            luau::run(self, source, env, invoker, interrupt)
        }
        #[cfg(not(feature = "luau"))]
        {
            self.run_model(source, env, invoker, interrupt, "model")
        }
    }

    #[cfg_attr(feature = "luau", allow(dead_code))]
    fn run_model(
        &self,
        source: &str,
        env: LuaEnv,
        invoker: Arc<dyn CapabilityInvoker>,
        interrupt: &dyn InterruptFlag,
        runtime: &str,
    ) -> Result<SandboxReport, SandboxError> {
        let steps = parse_script(source)?;
        let registry = CapabilityRegistry::new();
        let mut budget = self
            .config
            .step_budget
            .unwrap_or_else(|| self.config.timeout_ms.max(1) as usize);
        let mut executed = 0_usize;
        let mut calls = Vec::new();

        for step in steps {
            if interrupt.is_interrupted() {
                return Err(SandboxError::Interrupted);
            }
            match step {
                Step::Noop => executed += 1,
                Step::Call { api, args } => {
                    let spec = registry.check(env, &api)?;
                    let call = CapabilityCall::new(api, args, env, spec.route);
                    invoker.invoke(&call)?;
                    calls.push(call);
                    executed += 1;
                }
                Step::LoopForever => loop {
                    if interrupt.is_interrupted() {
                        return Err(SandboxError::Interrupted);
                    }
                    if budget == 0 {
                        return Err(SandboxError::Timeout {
                            limit_ms: self.config.timeout_ms,
                        });
                    }
                    budget -= 1;
                },
            }
        }

        Ok(SandboxReport {
            env,
            calls,
            steps_executed: executed,
            runtime: runtime.to_owned(),
        })
    }
}

/// 便捷入口：使用默认配置执行脚本。
pub fn run_script(
    source: &str,
    env: LuaEnv,
    invoker: Arc<dyn CapabilityInvoker>,
) -> Result<SandboxReport, SandboxError> {
    Sandbox::default().run(source, env, invoker, &NeverInterrupt)
}

/// 脚本行解析：`api("arg")`、`while true do` / `end`、注释与空行。
fn parse_script(source: &str) -> Result<Vec<Step>, SandboxError> {
    let mut steps = Vec::new();
    for raw in source.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("--") || line == "end" {
            continue;
        }
        if line.starts_with("while true do") || line.starts_with("while true loop") {
            steps.push(Step::LoopForever);
            continue;
        }
        if line.starts_with("local ") {
            steps.push(Step::Noop);
            continue;
        }
        let Some(open) = line.find('(') else {
            return Err(SandboxError::Parse(format!("无法识别的语句：{line}")));
        };
        let Some(close) = line.rfind(')') else {
            return Err(SandboxError::Parse(format!("缺少右括号：{line}")));
        };
        let api = line[..open].trim();
        if api.is_empty() || !api.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
        {
            return Err(SandboxError::Parse(format!("非法能力名：{api}")));
        }
        let args = if line[open + 1..close].trim().is_empty() {
            Vec::new()
        } else {
            line[open + 1..close]
                .split(',')
                .map(|arg| arg.trim().trim_matches('"').to_owned())
                .collect()
        };
        steps.push(Step::Call {
            api: api.to_owned(),
            args,
        });
    }
    Ok(steps)
}

#[cfg(feature = "luau")]
mod luau {
    use super::{
        parse_script, CapabilityInvoker, InterruptFlag, LuaEnv, Sandbox, SandboxError,
        SandboxReport, Step,
    };
    use crate::callbacks::CapabilityCall;
    use crate::capabilities::CapabilityRegistry;
    use mlua::{Lua, Table, Value, Variadic, VmState};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    pub(super) fn run(
        sandbox: &Sandbox,
        source: &str,
        env: LuaEnv,
        invoker: Arc<dyn CapabilityInvoker>,
        interrupt: &dyn InterruptFlag,
    ) -> Result<SandboxReport, SandboxError> {
        // 先做静态检查，确保被禁能力在进入 Luau 前就 fail closed。
        let registry = CapabilityRegistry::new();
        for step in parse_script(source)? {
            if let Step::Call { api, .. } = step {
                registry.check(env, &api)?;
            }
        }
        let lua = Lua::new();
        let started = Instant::now();
        let limit = Duration::from_millis(sandbox.config().timeout_ms);
        lua.set_interrupt(move |_| {
            if started.elapsed() >= limit {
                Err(mlua::Error::RuntimeError("脚本超时".to_owned()))
            } else {
                Ok(VmState::Continue)
            }
        });
        let recorder = Arc::new(RecordingInvoker::new(invoker));
        inject_capabilities(&lua, env, recorder.clone())?;
        if interrupt.is_interrupted() {
            return Err(SandboxError::Interrupted);
        }
        let globals = lua.globals();
        globals
            .set("__anhei_env", env.as_str())
            .map_err(runtime_error)?;
        lua.load(source)
            .set_name(format!("anhei-{}", env.as_str()))
            .exec()
            .map_err(|error| {
                let text = error.to_string();
                if text.contains("脚本超时") {
                    SandboxError::Timeout {
                        limit_ms: sandbox.config().timeout_ms,
                    }
                } else {
                    SandboxError::Runtime(text)
                }
            })?;
        let calls = recorder.snapshot();
        Ok(SandboxReport {
            env,
            steps_executed: calls.len(),
            calls,
            runtime: "luau".to_owned(),
        })
    }

    fn runtime_error(error: mlua::Error) -> SandboxError {
        SandboxError::Runtime(error.to_string())
    }

    struct RecordingInvoker {
        inner: Arc<dyn CapabilityInvoker>,
        calls: std::sync::Mutex<Vec<CapabilityCall>>,
    }

    impl RecordingInvoker {
        fn new(inner: Arc<dyn CapabilityInvoker>) -> Self {
            Self {
                inner,
                calls: std::sync::Mutex::new(Vec::new()),
            }
        }

        fn snapshot(&self) -> Vec<CapabilityCall> {
            self.calls
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .clone()
        }
    }

    impl CapabilityInvoker for RecordingInvoker {
        fn invoke(
            &self,
            call: &CapabilityCall,
        ) -> Result<String, crate::capabilities::CapabilityError> {
            let result = self.inner.invoke(call);
            if result.is_ok() {
                self.calls
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .push(call.clone());
            }
            result
        }
    }

    /// 字符串实参取原文；其他类型保留可读表示。
    fn luau_arg(value: &Value) -> String {
        match value {
            Value::String(text) => text.to_string_lossy().to_string(),
            other => format!("{other:?}"),
        }
    }

    fn inject_capabilities(
        lua: &Lua,
        env: LuaEnv,
        invoker: Arc<dyn CapabilityInvoker>,
    ) -> Result<(), SandboxError> {
        let registry = CapabilityRegistry::new();
        let globals = lua.globals();
        for spec in registry.capabilities() {
            if registry.check(env, spec.api).is_err() {
                continue;
            }
            let Some((namespace, name)) = spec.api.split_once('.') else {
                continue;
            };
            let table = match globals.get::<Option<Table>>(namespace).map_err(runtime_error)? {
                Some(table) => table,
                None => {
                    let table = lua.create_table().map_err(runtime_error)?;
                    globals.set(namespace, table.clone()).map_err(runtime_error)?;
                    table
                }
            };
            let api = spec.api.to_owned();
            let route = spec.route;
            let invoker = Arc::clone(&invoker);
            let function = lua
                .create_function(move |_, args: Variadic<Value>| {
                    let values = args.iter().map(luau_arg).collect();
                    let call = CapabilityCall::new(api.clone(), values, env, route);
                    invoker.invoke(&call).map_err(mlua::Error::external)
                })
                .map_err(runtime_error)?;
            table.set(name, function).map_err(runtime_error)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        run_script, AtomicInterrupt, InterruptFlag, Sandbox, SandboxConfig, SandboxError,
    };
    use crate::capabilities::{CapabilityError, LuaEnv};
    use crate::mock_capabilities::MockCapabilities;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    fn mock() -> Arc<MockCapabilities> {
        Arc::new(MockCapabilities::new())
    }

    #[test]
    fn finite_script_records_calls_in_order() {
        let mock = mock();
        let report = run_script(
            "notify.send(\"开始\")\nvision.find_text(\"确认\")\n",
            LuaEnv::MagicBox,
            mock.clone(),
        )
        .expect("run");
        assert_eq!(report.calls.len(), 2);
        assert_eq!(report.calls[0].api, "notify.send");
        assert_eq!(report.calls[1].api, "vision.find_text");
        assert_eq!(mock.count(), 2);
    }

    #[test]
    fn l6_infinite_loop_stops_at_budget() {
        let mock = mock();
        let sandbox = Sandbox::new(SandboxConfig {
            timeout_ms: 100,
            ..SandboxConfig::default()
        });
        let start = Instant::now();
        let error = sandbox
            .run("while true do\nend\n", LuaEnv::MagicBox, mock.clone(), &AtomicInterrupt::new())
            .expect_err("timeout");
        assert_eq!(error, SandboxError::Timeout { limit_ms: 100 });
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "预算中断不应挂起线程"
        );
        assert_eq!(mock.count(), 0);
    }

    #[test]
    fn pre_interrupted_script_stops_immediately() {
        let mock = mock();
        let interrupt = AtomicInterrupt::new();
        interrupt.interrupt();
        assert!(interrupt.is_interrupted());
        let error = Sandbox::default()
            .run("notify.send(\"x\")\n", LuaEnv::MagicBox, mock.clone(), &interrupt)
            .expect_err("interrupted");
        assert_eq!(error, SandboxError::Interrupted);
        assert_eq!(mock.count(), 0);
    }

    #[test]
    fn scheduled_script_is_denied_before_any_call() {
        let mock = mock();
        let error = run_script("vision.find_text(\"x\")\n", LuaEnv::Scheduled, mock.clone())
            .expect_err("denied");
        assert_eq!(
            error,
            SandboxError::Forbidden(CapabilityError::ScheduledDisabled)
        );
        assert_eq!(mock.count(), 0);
    }

    #[test]
    fn workflow_status_publish_is_denied_with_exact_message() {
        let mock = mock();
        let error = run_script("status.publish(\"running\")\n", LuaEnv::Workflow, mock.clone())
            .expect_err("denied");
        assert!(error.to_string().contains("仅在魔盒脚本运行环境可用"));
        assert_eq!(mock.count(), 0);
    }

    #[test]
    fn oversized_script_is_rejected() {
        let mock = mock();
        let sandbox = Sandbox::new(SandboxConfig {
            max_script_bytes: 8,
            ..SandboxConfig::default()
        });
        let error = sandbox
            .run("notify.send(\"x\")\n", LuaEnv::MagicBox, mock.clone(), &AtomicInterrupt::new())
            .expect_err("too large");
        assert!(matches!(error, SandboxError::ScriptTooLarge { .. }));
    }

    #[test]
    fn unparsable_line_is_reported() {
        let mock = mock();
        let error = run_script("this is not a call\n", LuaEnv::MagicBox, mock.clone())
            .expect_err("parse");
        assert!(matches!(error, SandboxError::Parse(_)));
    }

    #[test]
    fn notify_route_is_system_in_model_report() {
        let mock = mock();
        let report = run_script("notify.send(\"x\")\n", LuaEnv::MagicBox, mock.clone()).expect("run");
        assert_eq!(
            report.calls[0].route,
            crate::capabilities::CapabilityRoute::System
        );
    }

    #[cfg(feature = "luau")]
    #[test]
    fn luau_string_args_keep_original_text_without_quotes() {
        let mock = mock();
        let content = "x".repeat(5000);
        let source = format!("notify.send(\"{content}\")\n");
        run_script(&source, LuaEnv::MagicBox, mock.clone()).expect("luau run");
        let calls = mock.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].args[0].len(), 5000);
        assert_eq!(calls[0].args[0], content);
    }

    #[cfg(feature = "luau")]
    #[test]
    #[ignore = "Luau 特性冒烟：需显式 --features luau"]
    fn luau_runtime_executes_notify_and_denies_status_publish() {
        let mock = mock();
        let report = run_script(
            "notify.send(\"hello\")\n",
            LuaEnv::MagicBox,
            mock.clone(),
        )
        .expect("luau run");
        assert_eq!(report.runtime, "luau");
        assert_eq!(mock.count(), 1);
        let error = run_script("status.publish(\"x\")\n", LuaEnv::Workflow, mock.clone())
            .expect_err("denied");
        assert!(matches!(error, SandboxError::Forbidden(_)));
    }
}
