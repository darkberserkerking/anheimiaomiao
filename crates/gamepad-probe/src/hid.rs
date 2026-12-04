//! HID 枚举桩：无硬件访问权限时返回空列表，不让诊断进程崩溃。

/// 枚举 HID 手柄节点名称；桩恒为空。
pub fn enumerate_hid_pads() -> Vec<String> {
    Vec::new()
}

/// HID 访问是否可用；桩恒为 false。
pub fn hid_available() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_enumeration_is_empty() {
        assert!(enumerate_hid_pads().is_empty());
        assert!(!hid_available());
    }
}
