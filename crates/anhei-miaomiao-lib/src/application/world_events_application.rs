//! 世界事件应用层：基于本地系统时间计算倒计时，不做任何网络对时。

use anhei_miaomiao_offline::Countdown;

use crate::infrastructure::offline_snapshot::OfflineStore;

/// 单个事件的倒计时视图。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventCountdown {
    pub id: String,
    pub name: String,
    pub active: bool,
    pub remaining_ms: u64,
}

/// 世界事件应用。
#[derive(Debug, Clone)]
pub struct WorldEventsApplication {
    store: OfflineStore,
}

impl WorldEventsApplication {
    /// 构造。
    pub fn new(store: OfflineStore) -> Self {
        Self { store }
    }

    /// 使用默认数据目录构造。
    pub fn with_default_data() -> Self {
        Self::new(OfflineStore::load_default())
    }

    /// 按给定时刻计算全部事件倒计时（按剩余时间升序）。
    pub fn countdowns_at(&self, now_ms: u64) -> Vec<EventCountdown> {
        let mut items: Vec<EventCountdown> = self
            .store
            .events()
            .iter()
            .filter_map(|event| {
                self.store
                    .countdown_at(&event.id, now_ms)
                    .map(|countdown| EventCountdown {
                        id: event.id.clone(),
                        name: event.name.clone(),
                        active: countdown.active,
                        remaining_ms: countdown.remaining_ms,
                    })
            })
            .collect();
        items.sort_by_key(|item| (item.remaining_ms, item.id.clone()));
        items
    }

    /// 用本地系统时间计算倒计时。
    pub fn countdowns_now(&self) -> Vec<EventCountdown> {
        self.countdowns_at(OfflineStore::now_ms())
    }

    /// 原始倒计时（含开始时刻）。
    pub fn raw_countdown(&self, event_id: &str, now_ms: u64) -> Option<Countdown> {
        self.store.countdown_at(event_id, now_ms)
    }

    /// 数据兜底提示。
    pub fn warnings(&self) -> &[String] {
        self.store.warnings()
    }

    /// 世界事件提醒：返回在 `window_ms` 内即将开始或正在进行的条目。
    pub fn reminders_within(&self, now_ms: u64, window_ms: u64) -> Vec<EventCountdown> {
        self.countdowns_at(now_ms)
            .into_iter()
            .filter(|item| item.active || item.remaining_ms <= window_ms)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn app() -> WorldEventsApplication {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/offline");
        WorldEventsApplication::new(OfflineStore::load_from(dir))
    }

    #[test]
    fn countdowns_are_sorted_by_remaining_time() {
        let items = app().countdowns_at(1_700_000_000_000);
        assert!(!items.is_empty());
        assert!(items.windows(2).all(|pair| pair[0].remaining_ms <= pair[1].remaining_ms));
    }

    #[test]
    fn countdown_is_deterministic_for_same_input() {
        let app = app();
        let first = app.countdowns_at(1_700_000_123_456);
        let second = app.countdowns_at(1_700_000_123_456);
        assert_eq!(first, second);
    }

    #[test]
    fn active_flag_matches_raw_countdown() {
        let app = app();
        let now = 1_700_000_000_000;
        for item in app.countdowns_at(now) {
            let raw = app.raw_countdown(&item.id, now).expect("raw");
            assert_eq!(item.active, raw.active);
            assert_eq!(item.remaining_ms, raw.remaining_ms);
        }
    }

    #[test]
    fn reminders_filter_by_window() {
        let app = app();
        let now = 1_700_000_000_000;
        let all = app.countdowns_at(now);
        let reminders = app.reminders_within(now, 0);
        assert!(reminders.len() <= all.len());
        assert!(reminders
            .iter()
            .all(|item| item.active || item.remaining_ms == 0));
    }

    #[test]
    fn unknown_event_has_no_countdown() {
        assert!(app().raw_countdown("event.unknown", 0).is_none());
    }
}
