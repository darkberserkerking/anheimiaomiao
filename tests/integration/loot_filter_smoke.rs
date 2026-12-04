//! P7 端到端冒烟：离线词缀筛选 + 缺失脚本提示。
//!
//! 只使用内嵌原创数据与内存对象，不读取真实游戏、不联网。

use anhei_miaomiao_domain::equipment::{Affix, Equipment, EquipmentSlot, Rarity};
use anhei_miaomiao_lib::application::loot_filter::{AffixCatalog, LootDecision, LootFilter};
use anhei_miaomiao_lib::application::magic_box::{FeatureState, MagicBox};

fn sample_item(id: &str, level: u32, affix_ids: &[&str]) -> Equipment {
    Equipment {
        id: id.to_owned(),
        name: format!("样例装备-{id}"),
        slot: EquipmentSlot::Weapon,
        rarity: Rarity::Legendary,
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
fn offline_catalog_filters_inventory_end_to_end() {
    let catalog = AffixCatalog::embedded();
    assert_eq!(catalog.len(), 10, "内嵌词缀目录应为 10 条");

    let filter = LootFilter::with_defaults();
    let items = vec![
        sample_item("keep", 70, &["affix.crit_chance", "affix.crit_damage"]),
        sample_item("sell", 55, &["affix.attack_speed"]),
        sample_item("discard", 12, &[]),
    ];
    let verdicts = filter.scan(&items);

    assert_eq!(verdicts.len(), 3);
    assert_eq!(verdicts[0].decision, LootDecision::Keep);
    assert_eq!(verdicts[0].decision.label(), "保留");
    assert_eq!(verdicts[1].decision, LootDecision::Sell);
    assert_eq!(verdicts[2].decision, LootDecision::Discard);
}

#[test]
fn missing_bundled_script_reports_not_delivered() {
    let magic_box = MagicBox::with_bundled_scripts(&[]);
    assert_eq!(magic_box.state("discard_junk"), FeatureState::Missing);
    assert_eq!(magic_box.state("discard_junk").label(), "未下发");
    // 快照必须覆盖全部内置功能且不 panic
    assert!(magic_box.snapshot().iter().all(|(_, label)| label == "未下发"));
}

#[test]
fn present_script_is_reported_ready() {
    let magic_box = MagicBox::with_bundled_scripts(&["discard_junk.lua", "enchant_reroll.lua"]);
    assert!(matches!(
        magic_box.state("discard_junk"),
        FeatureState::Ready { .. }
    ));
    assert_eq!(magic_box.state("temper_forge").label(), "未下发");
}
