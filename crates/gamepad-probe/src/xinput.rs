//! XInput 探测桩：无 XInput 运行时返回 0，不触发任何系统调用。

/// 已连接 XInput 手柄数量；桩恒为 0。
pub fn connected_pads() -> u32 {
    0
}

/// XInput 是否可用；桩恒为 false。
pub fn xinput_available() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_reports_no_pads() {
        assert_eq!(connected_pads(), 0);
        assert!(!xinput_available());
    }
}
