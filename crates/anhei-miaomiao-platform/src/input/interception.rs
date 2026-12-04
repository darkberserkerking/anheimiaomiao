//! Interception 驱动桩；真实分支仅在 Windows + win-driver 下编译。

use anhei_miaomiao_input::{InputBackend, MockBackend};
use std::sync::Arc;

use super::backend_trait::{DriverBackend, DriverKind};

/// Interception 驱动降级桩。
#[derive(Debug, Default)]
pub struct InterceptionDriver {
    backend: Arc<MockBackend>,
}

impl InterceptionDriver {
    /// 创建降级桩。
    pub fn new() -> Self {
        Self {
            backend: Arc::new(MockBackend::default()),
        }
    }
}

impl DriverBackend for InterceptionDriver {
    fn kind(&self) -> DriverKind {
        DriverKind::Interception
    }

    fn name(&self) -> &'static str {
        "interception"
    }

    fn is_signed(&self) -> bool {
        false
    }

    fn is_available(&self) -> bool {
        false
    }

    fn input_backend(&self) -> Arc<dyn InputBackend> {
        self.backend.clone()
    }
}
