//! 装备与词缀领域定义。

use serde::{Deserialize, Serialize};

/// 装备槽位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum EquipmentSlot {
    Weapon,
    Armor,
    Helmet,
    Amulet,
    Ring,
    #[default]
    Other,
}

/// 稀有度。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Rarity {
    Common,
    Magic,
    Rare,
    #[default]
    Legendary,
}

/// 单条词缀。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Affix {
    pub id: String,
    pub name: String,
    pub min_value: f64,
    pub max_value: f64,
}

/// 装备条目。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Equipment {
    pub id: String,
    pub name: String,
    pub slot: EquipmentSlot,
    pub rarity: Rarity,
    pub item_level: u32,
    pub affixes: Vec<Affix>,
}
