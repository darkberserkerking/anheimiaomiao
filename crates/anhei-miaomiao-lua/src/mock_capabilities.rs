//! 记录型能力分发器，用于证明路由与调用次数。

use std::sync::Mutex;

use crate::callbacks::{CapabilityCall, CapabilityInvoker};
use crate::capabilities::CapabilityError;

/// 记录全部调用的内存实现。
#[derive(Debug, Default)]
pub struct MockCapabilities {
    calls: Mutex<Vec<CapabilityCall>>,
}

impl MockCapabilities {
    /// 创建空记录器。
    pub fn new() -> Self {
        Self::default()
    }

    /// 已记录的调用。
    pub fn calls(&self) -> Vec<CapabilityCall> {
        self.calls.lock().unwrap_or_else(|error| error.into_inner()).clone()
    }

    /// 调用次数。
    pub fn count(&self) -> usize {
        self.calls.lock().unwrap_or_else(|error| error.into_inner()).len()
    }
}

impl CapabilityInvoker for MockCapabilities {
    fn invoke(&self, call: &CapabilityCall) -> Result<String, CapabilityError> {
        self.calls
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(call.clone());
        Ok(format!("ok:{}", call.api))
    }
}

#[cfg(test)]
mod tests {
    use super::MockCapabilities;
    use crate::callbacks::{CapabilityCall, CapabilityInvoker};
    use crate::capabilities::{CapabilityRegistry, CapabilityRoute, LuaEnv};

    #[test]
    fn l4_mock_records_system_route_for_notify() {
        let registry = CapabilityRegistry::new();
        let spec = registry.check(LuaEnv::MagicBox, "notify.send").expect("allowed");
        let mock = MockCapabilities::new();
        let call = CapabilityCall::new("notify.send", vec!["x".to_owned()], LuaEnv::MagicBox, spec.route);
        mock.invoke(&call).expect("invoke");
        assert_eq!(mock.count(), 1);
        assert_eq!(mock.calls()[0].route, CapabilityRoute::System);
        assert_eq!(mock.calls()[0].env, LuaEnv::MagicBox);
    }
}
