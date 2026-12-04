//! 默认 Standard 驱动：直接包装内存安全的默认输入后端。

use anhei_miaomiao_input::{InputBackend, StandardBackend};
use std::sync::Arc;

use super::backend_trait::{DriverBackend, DriverKind};

/// 标准输入驱动。
#[derive(Debug, Default)]
pub struct StandardDriver {
    backend: Arc<StandardBackend>,
}

impl StandardDriver {
    /// 创建驱动。
    pub fn new() -> Self {
        Self {
            backend: Arc::new(StandardBackend::default()),
        }
    }
}

impl DriverBackend for StandardDriver {
    fn kind(&self) -> DriverKind {
        DriverKind::Standard
    }

    fn name(&self) -> &'static str {
        "standard"
    }

    fn is_signed(&self) -> bool {
        true
    }

    fn is_available(&self) -> bool {
        true
    }

    fn input_backend(&self) -> Arc<dyn InputBackend> {
        self.backend.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::{DriverBackend, StandardDriver};
    use super::super::backend_trait::DriverKind;

    #[test]
    fn standard_driver_is_always_available() {
        let driver = StandardDriver::new();
        assert_eq!(driver.kind(), DriverKind::Standard);
        assert!(driver.is_available());
        assert!(driver.is_signed());
        assert_eq!(driver.input_backend().name(), "standard");
    }
}
