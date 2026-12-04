//! TTS 播报桥：TTS 不可用时回退到最近一次 `item.last` 文本 + 离线词缀库。

use crate::application::loot_filter::AffixCatalog;

/// 一次查询结果。
#[derive(Debug, Clone, PartialEq)]
pub enum ItemLookup {
    /// TTS 实时播报文本。
    Tts(String),
    /// 回退到最近一次完整播报。
    Fallback(String),
    /// 两者都不可用。
    Empty,
}

/// TTS 桥。
#[derive(Debug, Clone, Default)]
pub struct TtsBridge {
    /// TTS 能力是否可用（真实环境由平台层注入）。
    pub available: bool,
    /// 最近一次完整播报的背包装备文本。
    pub last_item: Option<String>,
}

impl TtsBridge {
    /// 新建。
    pub fn new(available: bool) -> Self {
        Self {
            available,
            last_item: None,
        }
    }

    /// 记录一次播报。
    pub fn record(&mut self, text: &str) {
        if !text.is_empty() {
            self.last_item = Some(text.to_owned());
        }
    }

    /// 等待一件装备的播报；TTS 不可用时回退。
    pub fn wait_item(&self) -> ItemLookup {
        if !self.available {
            return match &self.last_item {
                Some(text) => ItemLookup::Fallback(text.clone()),
                None => ItemLookup::Empty,
            };
        }
        match &self.last_item {
            Some(text) => ItemLookup::Tts(text.clone()),
            None => ItemLookup::Empty,
        }
    }

    /// 用离线词缀库把播报文本归类：命中的词缀 id 列表。
    pub fn classify(&self, text: &str, catalog: &AffixCatalog) -> Vec<String> {
        catalog
            .affixes
            .iter()
            .filter(|affix| !affix.name.is_empty() && text.contains(&affix.name))
            .map(|affix| affix.id.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_tts_falls_back_to_last_item() {
        let mut bridge = TtsBridge::new(false);
        bridge.record("余烬之环 暴击几率 4.5%");
        match bridge.wait_item() {
            ItemLookup::Fallback(text) => assert!(text.contains("余烬之环")),
            other => panic!("expected fallback, got {other:?}"),
        }
    }

    #[test]
    fn unavailable_tts_without_history_is_empty() {
        let bridge = TtsBridge::new(false);
        assert_eq!(bridge.wait_item(), ItemLookup::Empty);
    }

    #[test]
    fn available_tts_returns_tts_text() {
        let mut bridge = TtsBridge::new(true);
        bridge.record("霜冠");
        assert_eq!(bridge.wait_item(), ItemLookup::Tts("霜冠".to_owned()));
    }

    #[test]
    fn classify_matches_offline_affix_names() {
        let bridge = TtsBridge::new(false);
        let catalog = AffixCatalog::embedded();
        let mut ids = bridge.classify("暴击几率 4.5% 攻击速度 6%", &catalog);
        ids.sort();
        let mut expected = vec!["affix.crit_chance".to_owned(), "affix.attack_speed".to_owned()];
        expected.sort();
        assert_eq!(ids, expected, "命中集合应与词缀库顺序无关");
    }

    #[test]
    fn empty_text_is_not_recorded() {
        let mut bridge = TtsBridge::new(false);
        bridge.record("");
        assert!(bridge.last_item.is_none());
    }
}
