//! P11 离线契约：离线数据完整、损坏兜底、无权限门槛、倒计时可用本地时间。

use std::path::PathBuf;

use anhei_miaomiao_lib::application::world_events_application::WorldEventsApplication;
use anhei_miaomiao_lib::application::world_map_application::WorldMapApplication;
use anhei_miaomiao_lib::infrastructure::offline_snapshot::OfflineStore;

fn offline_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/offline")
}

#[test]
fn full_offline_dataset_loads_without_warnings() {
    let store = OfflineStore::load_from(offline_dir());
    assert_eq!(store.name_count(), 1762);
    assert_eq!(store.poi_count(), 59);
    assert!(store.warnings().is_empty());
    assert!(!store.events().is_empty());
}

#[test]
fn corrupt_file_falls_back_and_reports_warning() {
    let dir = std::env::temp_dir().join(format!("p11-corrupt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    std::fs::write(dir.join("poi-locations.json"), "{ broken").expect("write");

    let store = OfflineStore::load_from(&dir);
    assert!(!store.warnings().is_empty());
    assert!(!store.pois_of_kind("misc").is_empty(), "应回退到兜底点位");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn map_panel_opens_repeatedly_without_any_gate() {
    let mut app = WorldMapApplication::new(OfflineStore::load_from(offline_dir()));
    for _ in 0..64 {
        app.close_panel();
        app.open_panel();
        assert!(app.panel().visible);
    }
}

#[test]
fn event_countdowns_are_deterministic_and_local_only() {
    let app = WorldEventsApplication::new(OfflineStore::load_from(offline_dir()));
    let now = 1_700_000_500_000;
    let first = app.countdowns_at(now);
    let second = app.countdowns_at(now);
    assert_eq!(first, second);
    assert!(!first.is_empty());
    // 同一输入下结果完全确定，说明没有引入任何外部时间源。
    let shifted = app.countdowns_at(now + 1000);
    assert_ne!(first, shifted);
}

#[test]
fn name_search_covers_full_dataset() {
    let app = WorldMapApplication::new(OfflineStore::load_from(offline_dir()));
    assert_eq!(app.search("").len(), 1762);
    assert!(!app.search("灰烬").is_empty());
}

#[test]
fn announcements_and_routes_are_present_in_offline_pack() {
    let dir = offline_dir();
    let announcements = std::fs::read_to_string(dir.join("announcements.json")).expect("公告");
    assert!(announcements.contains("离线"));
    let routes = std::fs::read_to_string(dir.join("worm-routes.json")).expect("路线");
    assert!(routes.contains("route.ash_wastes"));
}

#[test]
fn mcp_tool_manifest_has_no_store_or_trade_tools() {
    let dir = offline_dir();
    let manifest = std::fs::read_to_string(dir.join("mcp-tools.json")).expect("工具清单");
    for forbidden in ["store", "shop", "trade", "order", "publish"] {
        assert!(
            !manifest.to_lowercase().contains(forbidden),
            "工具清单不得包含 {forbidden}"
        );
    }
}

#[test]
fn offline_schema_declares_all_required_files() {
    let dir = offline_dir();
    let schema = std::fs::read_to_string(dir.join("offline-pack.schema.json")).expect("schema");
    for file in [
        "world-map-names.json",
        "poi-locations.json",
        "world-events-schedule.json",
        "announcements.json",
    ] {
        assert!(schema.contains(file), "schema 未登记 {file}");
    }
}
