//! 脚本宿主占位：只记录本地脚本名，真实执行交给主程序沙箱。

use std::collections::BTreeSet;

/// 脚本宿主。
#[derive(Debug, Default)]
pub struct ScriptHost {
    scripts: BTreeSet<String>,
}

impl ScriptHost {
    pub fn new() -> Self {
        Self::default()
    }

    /// 登记脚本名。
    pub fn load(&mut self, name: &str) -> bool {
        if name.trim().is_empty() {
            return false;
        }
        self.scripts.insert(name.to_owned())
    }

    /// 是否已登记。
    pub fn contains(&self, name: &str) -> bool {
        self.scripts.contains(name)
    }

    /// 已登记脚本数量。
    pub fn len(&self) -> usize {
        self.scripts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.scripts.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::ScriptHost;

    #[test]
    fn script_host_records_names_without_executing() {
        let mut host = ScriptHost::new();
        assert!(host.load("daily.lua"));
        assert!(!host.load("  "));
        assert!(host.contains("daily.lua"));
        assert_eq!(host.len(), 1);
    }
}
