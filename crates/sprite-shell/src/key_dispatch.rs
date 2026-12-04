//! 覆盖层按键分发：只做本地键位映射，不访问网络或外部进程。

use std::collections::BTreeMap;

/// 按键分发器。
#[derive(Debug, Clone)]
pub struct KeyDispatcher {
    bindings: BTreeMap<String, String>,
}

impl Default for KeyDispatcher {
    fn default() -> Self {
        let mut bindings = BTreeMap::new();
        bindings.insert("F9".to_owned(), "calibrate".to_owned());
        bindings.insert("F10".to_owned(), "toggle-wheel".to_owned());
        bindings.insert("F11".to_owned(), "toggle-map".to_owned());
        Self { bindings }
    }
}

impl KeyDispatcher {
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册/覆盖键位。
    pub fn bind(&mut self, key: impl Into<String>, action: impl Into<String>) {
        self.bindings.insert(key.into(), action.into());
    }

    /// 分发按键，返回动作名。
    pub fn dispatch(&self, key: &str) -> Option<&str> {
        self.bindings.get(key).map(String::as_str)
    }

    /// 全部绑定。
    pub fn bindings(&self) -> &BTreeMap<String, String> {
        &self.bindings
    }
}

#[cfg(test)]
mod tests {
    use super::KeyDispatcher;

    #[test]
    fn default_bindings_are_local() {
        let dispatcher = KeyDispatcher::new();
        assert_eq!(dispatcher.dispatch("F10"), Some("toggle-wheel"));
        assert_eq!(dispatcher.dispatch("F11"), Some("toggle-map"));
        assert_eq!(dispatcher.dispatch("F12"), None);
    }

    #[test]
    fn custom_binding_overrides_default() {
        let mut dispatcher = KeyDispatcher::new();
        dispatcher.bind("F10", "custom");
        assert_eq!(dispatcher.dispatch("F10"), Some("custom"));
        assert_eq!(dispatcher.bindings().len(), 3);
    }
}
