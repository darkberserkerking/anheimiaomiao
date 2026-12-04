//! kmhid 驱动降级桩：不加载内核驱动，只提供内存后端以便测试降级路径。

use anhei_miaomiao_input::{InputBackend, MockBackend};
use std::sync::Arc;

use super::backend_trait::{DriverBackend, DriverKind};

/// kmhid 驱动降级桩。
#[derive(Debug, Default)]
pub struct KmhidDriver {
    backend: Arc<MockBackend>,
}

impl KmhidDriver {
    /// 创建降级桩。
    pub fn new() -> Self {
        Self {
            backend: Arc::new(MockBackend::default()),
        }
    }
}

impl DriverBackend for KmhidDriver {
    fn kind(&self) -> DriverKind {
        DriverKind::Kmhid
    }

    fn name(&self) -> &'static str {
        "kmhid"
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
