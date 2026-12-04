//! 魔盒功能族：登记内置脚本，缺失时给出「未下发」状态而不是 panic。

use std::collections::BTreeMap;

/// 单个功能项状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeatureState {
    /// 脚本已就绪，可执行。
    Ready { script: String },
    /// 内置脚本缺失，功能条应提示「未下发」。
    Missing,
}

impl FeatureState {
    /// 功能条显示文案。
    pub fn label(&self) -> &'static str {
        match self {
            FeatureState::Ready { .. } => "可用",
            FeatureState::Missing => "未下发",
        }
    }
}

/// 魔盒功能注册表。
#[derive(Debug, Clone, Default)]
pub struct MagicBox {
    features: BTreeMap<String, FeatureState>,
}

impl MagicBox {
    /// 按功能 id 与内置脚本名登记。
    pub fn register(&mut self, feature_id: &str, script: Option<&str>) {
        let state = match script {
            Some(name) if !name.is_empty() => FeatureState::Ready {
                script: name.to_owned(),
            },
            _ => FeatureState::Missing,
        };
        self.features.insert(feature_id.to_owned(), state);
    }

    /// 查询单个功能；未登记视为缺失。
    pub fn state(&self, feature_id: &str) -> FeatureState {
        self.features
            .get(feature_id)
            .cloned()
            .unwrap_or(FeatureState::Missing)
    }

    /// 功能条快照：id → 标签。缺失项显示「未下发」，不 panic。
    pub fn snapshot(&self) -> Vec<(String, String)> {
        self.features
            .iter()
            .map(|(id, state)| (id.clone(), state.label().to_owned()))
            .collect()
    }

    /// 是否有任一缺失功能。
    pub fn has_missing(&self) -> bool {
        self.features
            .values()
            .any(|state| matches!(state, FeatureState::Missing))
    }

    /// 使用随仓库分发的内置脚本清单构造。
    pub fn with_bundled_scripts(available: &[&str]) -> Self {
        let mut box_ = Self::default();
        for feature in BUNDLED_FEATURES {
            let script = available.iter().find(|name| name.starts_with(feature.script_prefix));
            box_.register(feature.id, script.copied());
        }
        box_
    }
}

/// 内置功能项定义。
pub struct BundledFeature {
    pub id: &'static str,
    pub script_prefix: &'static str,
}

/// 内置功能清单（脚本文件名前缀）。
pub const BUNDLED_FEATURES: &[BundledFeature] = &[
    BundledFeature {
        id: "discard_junk",
        script_prefix: "discard_junk",
    },
    BundledFeature {
        id: "stash_and_sell",
        script_prefix: "stash_and_sell",
    },
    BundledFeature {
        id: "enchant_reroll",
        script_prefix: "enchant_reroll",
    },
    BundledFeature {
        id: "temper_forge",
        script_prefix: "temper_forge",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_script_reports_not_delivered_without_panic() {
        let box_ = MagicBox::with_bundled_scripts(&[]);
        assert_eq!(box_.state("discard_junk"), FeatureState::Missing);
        assert_eq!(box_.state("discard_junk").label(), "未下发");
        assert!(box_.has_missing());
    }

    #[test]
    fn present_script_is_ready() {
        let box_ = MagicBox::with_bundled_scripts(&["discard_junk.lua"]);
        assert_eq!(
            box_.state("discard_junk"),
            FeatureState::Ready {
                script: "discard_junk.lua".to_owned()
            }
        );
    }

    #[test]
    fn unknown_feature_is_missing() {
        let box_ = MagicBox::default();
        assert_eq!(box_.state("not_registered"), FeatureState::Missing);
    }

    #[test]
    fn snapshot_covers_all_bundled_features() {
        let box_ = MagicBox::with_bundled_scripts(&["discard_junk.lua", "stash_and_sell.lua"]);
        let snapshot = box_.snapshot();
        assert_eq!(snapshot.len(), BUNDLED_FEATURES.len());
        assert!(snapshot
            .iter()
            .any(|(id, label)| id == "enchant_reroll" && label == "未下发"));
    }
}
