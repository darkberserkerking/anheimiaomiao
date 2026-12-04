//! 加权关键词规则表：本地确定性判定，零网络、零模型。
//!
//! 规则按权重累加，命中最高者胜出；没有任何命中时使用默认选项。

use serde::{Deserialize, Serialize};

/// 单条加权规则。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeightedRule {
    /// 上下文中的关键词（大小写不敏感）。
    pub keyword: String,
    /// 命中后加权的选项。
    pub choice: String,
    pub weight: f32,
}

/// 规则集。
#[derive(Debug, Clone, Default)]
pub struct RuleSet {
    rules: Vec<WeightedRule>,
    default_choice: Option<String>,
}

impl RuleSet {
    /// 构造。
    pub fn new(rules: Vec<WeightedRule>, default_choice: Option<String>) -> Self {
        Self {
            rules,
            default_choice,
        }
    }

    /// 默认规则集：保留/出售/丢弃三分类。
    pub fn default_rules() -> Self {
        Self::new(
            vec![
                WeightedRule {
                    keyword: "双暴".to_owned(),
                    choice: "保留".to_owned(),
                    weight: 3.0,
                },
                WeightedRule {
                    keyword: "crit".to_owned(),
                    choice: "保留".to_owned(),
                    weight: 2.0,
                },
                WeightedRule {
                    keyword: "攻速".to_owned(),
                    choice: "出售".to_owned(),
                    weight: 2.0,
                },
                WeightedRule {
                    keyword: "杂物".to_owned(),
                    choice: "丢弃".to_owned(),
                    weight: 4.0,
                },
            ],
            Some("丢弃".to_owned()),
        )
    }

    /// 规则数量。
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// 是否为空规则集。
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// 判定：返回（选项，归一化置信度）。候选为空时返回 None。
    pub fn judge(&self, text: &str, choices: &[String]) -> Option<(String, f32)> {
        if choices.is_empty() {
            return None;
        }
        let haystack = text.to_lowercase();
        let mut scores: Vec<f32> = vec![0.0; choices.len()];
        for rule in &self.rules {
            let keyword = rule.keyword.to_lowercase();
            if keyword.is_empty() || !haystack.contains(&keyword) {
                continue;
            }
            if let Some(index) = choices.iter().position(|choice| choice == &rule.choice) {
                scores[index] += rule.weight;
            }
        }
        let total: f32 = scores.iter().sum();
        if total <= f32::EPSILON {
            // 无命中：使用默认选项（若在候选内），置信度标记为低。
            let fallback = self
                .default_choice
                .as_ref()
                .filter(|choice| choices.contains(choice))
                .cloned()
                .unwrap_or_else(|| choices[0].clone());
            return Some((fallback, 0.0));
        }
        let best = scores
            .iter()
            .enumerate()
            .max_by(|left, right| left.1.total_cmp(right.1))
            .map(|(index, _)| index)
            .unwrap_or(0);
        Some((choices[best].clone(), scores[best] / total))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choices() -> Vec<String> {
        vec!["保留".to_owned(), "出售".to_owned(), "丢弃".to_owned()]
    }

    #[test]
    fn double_crit_maps_to_keep() {
        let result = RuleSet::default_rules().judge("双暴 暴击伤害", &choices()).expect("hit");
        assert_eq!(result.0, "保留");
        assert!(result.1 > 0.5);
    }

    #[test]
    fn attack_speed_maps_to_sell() {
        let result = RuleSet::default_rules().judge("攻速 6%", &choices()).expect("hit");
        assert_eq!(result.0, "出售");
    }

    #[test]
    fn junk_maps_to_discard_with_highest_weight() {
        let result = RuleSet::default_rules().judge("杂物 灰色", &choices()).expect("hit");
        assert_eq!(result.0, "丢弃");
    }

    #[test]
    fn no_hit_uses_default_choice_with_zero_confidence() {
        let result = RuleSet::default_rules().judge("未知文本", &choices()).expect("hit");
        assert_eq!(result.0, "丢弃");
        assert_eq!(result.1, 0.0);
    }

    #[test]
    fn keyword_match_is_case_insensitive() {
        let result = RuleSet::default_rules().judge("CRIT DAMAGE", &choices()).expect("hit");
        assert_eq!(result.0, "保留");
    }

    #[test]
    fn empty_choices_returns_none() {
        assert!(RuleSet::default_rules().judge("双暴", &[]).is_none());
    }

    #[test]
    fn empty_rule_set_falls_back_to_first_choice() {
        let set = RuleSet::new(vec![], None);
        let result = set.judge("任意", &choices()).expect("hit");
        assert_eq!(result.0, "保留");
    }
}
