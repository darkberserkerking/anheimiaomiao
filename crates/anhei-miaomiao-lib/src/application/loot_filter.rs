//! 战利品筛选：基于离线词缀库与本地规则给出保留/出售/丢弃标记。
//!
//! 全部数据来自随仓库分发的 `assets/loot/affixes.json`，不联网、不依赖远端服务。

use serde::{Deserialize, Serialize};

use anhei_miaomiao_domain::equipment::Equipment;

/// 离线词缀定义。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AffixDef {
    pub id: String,
    pub name: String,
    pub min_value: f64,
    pub max_value: f64,
}

/// 离线词缀目录。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct AffixCatalog {
    pub schema_version: u32,
    pub affixes: Vec<AffixDef>,
    pub disclaimer: String,
}

impl AffixCatalog {
    /// 随二进制内嵌的原创最小集。
    pub const EMBEDDED_JSON: &'static str = include_str!("../../../../assets/loot/affixes.json");

    /// 解析内嵌目录；解析失败时返回空目录而不是 panic。
    pub fn embedded() -> Self {
        Self::from_json(Self::EMBEDDED_JSON).unwrap_or_default()
    }

    /// 从 JSON 文本解析。
    pub fn from_json(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|error| format!("词缀目录解析失败: {error}"))
    }

    /// 按 id 查询词缀。
    pub fn get(&self, id: &str) -> Option<&AffixDef> {
        self.affixes.iter().find(|affix| affix.id == id)
    }

    /// 词缀是否已收录。
    pub fn contains(&self, id: &str) -> bool {
        self.get(id).is_some()
    }

    /// 目录条目数。
    pub fn len(&self) -> usize {
        self.affixes.len()
    }

    /// 是否为空目录。
    pub fn is_empty(&self) -> bool {
        self.affixes.is_empty()
    }
}

/// 筛选结果标记。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LootDecision {
    Keep,
    Sell,
    Discard,
}

impl LootDecision {
    /// 用于功能条/日志的中文标签。
    pub fn label(self) -> &'static str {
        match self {
            LootDecision::Keep => "保留",
            LootDecision::Sell => "出售",
            LootDecision::Discard => "丢弃",
        }
    }
}

/// 单条本地筛选规则；命中第一条即返回。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LootRule {
    pub name: String,
    /// 必须同时具备的词缀 id；空表示不限制。
    pub require_affixes: Vec<String>,
    /// 最低物品等级；0 表示不限制。
    pub min_item_level: u32,
    pub decision: LootDecision,
}

/// 单件装备的判定结果。
#[derive(Debug, Clone, PartialEq)]
pub struct LootVerdict {
    pub item_id: String,
    pub item_name: String,
    pub decision: LootDecision,
    pub rule: Option<String>,
    /// 命中规则要求的、但在离线目录中缺失的词缀（用于提示数据陈旧）。
    pub unknown_affixes: Vec<String>,
}

/// 本地筛选器。
#[derive(Debug, Clone)]
pub struct LootFilter {
    rules: Vec<LootRule>,
    catalog: AffixCatalog,
}

impl LootFilter {
    /// 构造筛选器。
    pub fn new(rules: Vec<LootRule>, catalog: AffixCatalog) -> Self {
        Self { rules, catalog }
    }

    /// 使用内嵌目录与默认规则构造。
    pub fn with_defaults() -> Self {
        Self::new(default_rules(), AffixCatalog::embedded())
    }

    /// 规则只读视图。
    pub fn rules(&self) -> &[LootRule] {
        &self.rules
    }

    /// 词缀目录只读视图。
    pub fn catalog(&self) -> &AffixCatalog {
        &self.catalog
    }

    /// 判定单件装备。
    pub fn classify(&self, item: &Equipment) -> LootVerdict {
        let owned: Vec<&str> = item.affixes.iter().map(|affix| affix.id.as_str()).collect();
        let unknown: Vec<String> = owned
            .iter()
            .filter(|id| !self.catalog.contains(id))
            .map(|id| (*id).to_owned())
            .collect();

        for rule in &self.rules {
            let level_ok = item.item_level >= rule.min_item_level;
            let affix_ok = rule
                .require_affixes
                .iter()
                .all(|required| owned.iter().any(|id| id == required));
            if level_ok && affix_ok {
                return LootVerdict {
                    item_id: item.id.clone(),
                    item_name: item.name.clone(),
                    decision: rule.decision,
                    rule: Some(rule.name.clone()),
                    unknown_affixes: unknown,
                };
            }
        }

        LootVerdict {
            item_id: item.id.clone(),
            item_name: item.name.clone(),
            decision: LootDecision::Discard,
            rule: None,
            unknown_affixes: unknown,
        }
    }

    /// 批量扫描，返回每件装备的标记。
    pub fn scan(&self, items: &[Equipment]) -> Vec<LootVerdict> {
        items.iter().map(|item| self.classify(item)).collect()
    }

    /// 统计各标记数量，供功能条汇总。
    pub fn summarize(&self, items: &[Equipment]) -> LootSummary {
        let mut summary = LootSummary::default();
        for verdict in self.scan(items) {
            match verdict.decision {
                LootDecision::Keep => summary.keep += 1,
                LootDecision::Sell => summary.sell += 1,
                LootDecision::Discard => summary.discard += 1,
            }
        }
        summary
    }
}

impl Default for LootFilter {
    fn default() -> Self {
        Self::with_defaults()
    }
}

/// 批量筛选汇总。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LootSummary {
    pub keep: usize,
    pub sell: usize,
    pub discard: usize,
}

impl LootSummary {
    /// 总件数。
    pub fn total(&self) -> usize {
        self.keep + self.sell + self.discard
    }
}

/// 默认规则：先保留双暴，再出售高装等，其余丢弃。
pub fn default_rules() -> Vec<LootRule> {
    vec![
        LootRule {
            name: "双暴保留".to_owned(),
            require_affixes: vec!["affix.crit_chance".to_owned(), "affix.crit_damage".to_owned()],
            min_item_level: 60,
            decision: LootDecision::Keep,
        },
        LootRule {
            name: "高速出售".to_owned(),
            require_affixes: vec!["affix.attack_speed".to_owned()],
            min_item_level: 50,
            decision: LootDecision::Sell,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use anhei_miaomiao_domain::equipment::{Affix, EquipmentSlot, Rarity};

    fn item(id: &str, level: u32, affix_ids: &[&str]) -> Equipment {
        Equipment {
            id: id.to_owned(),
            name: format!("装备{id}"),
            slot: EquipmentSlot::Ring,
            rarity: Rarity::Rare,
            item_level: level,
            affixes: affix_ids
                .iter()
                .map(|affix_id| Affix {
                    id: (*affix_id).to_owned(),
                    name: String::new(),
                    min_value: 1.0,
                    max_value: 2.0,
                })
                .collect(),
        }
    }

    #[test]
    fn embedded_catalog_loads_and_has_ten_affixes() {
        let catalog = AffixCatalog::embedded();
        assert_eq!(catalog.schema_version, 2, "数据文件已升级到带来源的 v2 契约");
        assert_eq!(catalog.len(), 10);
        assert!(catalog.contains("affix.crit_chance"));
    }

    #[test]
    fn keep_rule_matches_double_crit() {
        let filter = LootFilter::with_defaults();
        let verdict = filter.classify(&item("a", 70, &["affix.crit_chance", "affix.crit_damage"]));
        assert_eq!(verdict.decision, LootDecision::Keep);
        assert_eq!(verdict.rule.as_deref(), Some("双暴保留"));
    }

    #[test]
    fn sell_rule_matches_attack_speed_only() {
        let filter = LootFilter::with_defaults();
        let verdict = filter.classify(&item("b", 55, &["affix.attack_speed"]));
        assert_eq!(verdict.decision, LootDecision::Sell);
    }

    #[test]
    fn unmatched_or_low_level_item_is_discarded() {
        let filter = LootFilter::with_defaults();
        // 双暴但装等不足 → 落到丢弃
        let low = filter.classify(&item("c", 30, &["affix.crit_chance", "affix.crit_damage"]));
        assert_eq!(low.decision, LootDecision::Discard);
        assert!(low.rule.is_none());
    }

    #[test]
    fn unknown_affix_is_reported_against_offline_catalog() {
        let filter = LootFilter::with_defaults();
        let verdict = filter.classify(&item("d", 70, &["affix.not_in_catalog"]));
        assert_eq!(verdict.unknown_affixes, vec!["affix.not_in_catalog".to_owned()]);
        assert_eq!(verdict.decision, LootDecision::Discard);
    }

    #[test]
    fn scan_summarizes_three_decisions() {
        let filter = LootFilter::with_defaults();
        let items = vec![
            item("a", 70, &["affix.crit_chance", "affix.crit_damage"]),
            item("b", 55, &["affix.attack_speed"]),
            item("c", 10, &[]),
        ];
        let summary = filter.summarize(&items);
        assert_eq!(summary.keep, 1);
        assert_eq!(summary.sell, 1);
        assert_eq!(summary.discard, 1);
        assert_eq!(summary.total(), 3);
    }

    #[test]
    fn decision_labels_are_chinese() {
        assert_eq!(LootDecision::Keep.label(), "保留");
        assert_eq!(LootDecision::Sell.label(), "出售");
        assert_eq!(LootDecision::Discard.label(), "丢弃");
    }
}
