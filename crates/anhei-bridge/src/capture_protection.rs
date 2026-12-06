//! 覆盖层捕获保护（复刻原版 1.0.0「HUD 捕获保护开关」）。
//!
//! 用 `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` 让覆盖层不出现在抓屏/录屏里，
//! 但用户仍能在屏幕上看到。纯状态机只记录"期望值 / 已应用值"，避免重复调用系统 API。

/// 捕获保护状态。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CaptureProtection {
    applied: Option<bool>,
}

impl CaptureProtection {
    pub fn new() -> Self {
        Self { applied: None }
    }

    /// 当前已应用的保护状态（None = 尚未调用过系统 API）。
    pub fn current(&self) -> Option<bool> {
        self.applied
    }

    /// 计算需要应用的值：与已应用值相同返回 None（避免重复调用）。
    pub fn plan(&mut self, desired: bool) -> Option<bool> {
        if self.applied == Some(desired) {
            None
        } else {
            Some(desired)
        }
    }

    /// 标记系统 API 已成功应用。
    pub fn mark_applied(&mut self, desired: bool) {
        self.applied = Some(desired);
    }

}

#[cfg(test)]
mod tests {
    use super::CaptureProtection;

    #[test]
    fn first_plan_needs_apply() {
        let mut protection = CaptureProtection::new();
        assert_eq!(protection.current(), None);
        assert_eq!(protection.plan(true), Some(true));
    }

    #[test]
    fn repeated_same_value_is_skipped() {
        let mut protection = CaptureProtection::new();
        assert_eq!(protection.plan(true), Some(true));
        protection.mark_applied(true);
        assert_eq!(protection.plan(true), None);
        assert_eq!(protection.plan(false), Some(false));
        protection.mark_applied(false);
        assert_eq!(protection.plan(false), None);
        assert_eq!(protection.current(), Some(false));
    }
}
