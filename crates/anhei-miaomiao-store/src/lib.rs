//! 本地 JSON 存储：原子写、文件锁、容错反序列化。

pub mod json_store;
pub mod schema;

pub use json_store::{file_lock, JsonStore, StoreError};
pub use schema::{
    validate_schema_version, AppearanceSettings, GeneralSettings, McpSettings, OfflineDataSettings,
    SchemaError, Settings, SETTINGS_FILE, WORKBENCH_FILE,
};

#[cfg(test)]
mod tests {
    use super::json_store::file_lock;
    use super::schema::{
        validate_schema_version, McpSettings, OfflineDataSettings, Settings, SETTINGS_FILE,
        WORKBENCH_FILE,
    };
    use super::JsonStore;
    use serde_json::json;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;
    use std::thread;

    static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "anhei-miaomiao-store-{tag}-{}-{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp directory");
        dir
    }

    fn cleanup(dir: &Path) {
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn save_then_load_roundtrip() {
        let dir = temp_dir("roundtrip");
        let store = JsonStore::new(&dir);
        let mut settings = Settings::default();
        settings.general.language = "en-US".to_owned();
        store.save(SETTINGS_FILE, &settings).expect("save");
        let loaded: Settings = store.load(SETTINGS_FILE).expect("load");
        assert_eq!(loaded, settings);
        cleanup(&dir);
    }

    #[test]
    fn load_missing_file_returns_error() {
        let dir = temp_dir("missing");
        let store = JsonStore::new(&dir);
        assert!(store.load::<Settings>(SETTINGS_FILE).is_err());
        cleanup(&dir);
    }

    #[test]
    fn load_with_defaults_uses_default_when_missing() {
        let dir = temp_dir("defaults");
        let store = JsonStore::new(&dir);
        let settings: Settings = store.load_with_defaults(SETTINGS_FILE);
        assert_eq!(settings, Settings::default());
        assert!(!store.path(SETTINGS_FILE).exists());
        cleanup(&dir);
    }

    #[test]
    fn load_ignores_unknown_fields() {
        let dir = temp_dir("unknown");
        let store = JsonStore::new(&dir);
        fs::write(
            store.path(SETTINGS_FILE),
            json!({"general": {"language": "zh-CN", "futureField": 1}, "unknownRoot": "x"}).to_string(),
        )
        .expect("write fixture");
        let settings: Settings = store.load(SETTINGS_FILE).expect("load tolerant");
        assert_eq!(settings.general.language, "zh-CN");
        assert_eq!(settings.mcp, McpSettings::default());
        cleanup(&dir);
    }

    #[test]
    fn legacy_settings_load_without_error() {
        let dir = temp_dir("legacy");
        let store = JsonStore::new(&dir);
        let legacy = json!({
            "schemaVersion": 1,
            "general": {"language": "zh-CN", "startMinimized": false},
            "appearance": {"theme": "dark"},
            "authPreferences": {"remember": true, "method": "none"},
            "qiandaoLocalSession": {"token": "ignored", "expiry": 0},
            "telemetry": {"enabled": false},
            "wafRelayStub": {"url": "ignored"}
        });
        fs::write(store.path(SETTINGS_FILE), legacy.to_string()).expect("write legacy");
        let settings = store.load_with_defaults::<Settings>(SETTINGS_FILE);
        assert_eq!(settings.general.language, "zh-CN");
        assert_eq!(settings.offline_data, OfflineDataSettings::default());
        assert_eq!(settings.mcp, McpSettings::default());
        let saved = serde_json::to_string(&settings).expect("serialize");
        assert!(!saved.contains("authPreferences"));
        assert!(!saved.contains("qiandaoLocalSession"));
        assert!(!saved.contains("telemetry"));
        assert!(!saved.contains("wafRelayStub"));
        cleanup(&dir);
    }

    #[test]
    fn new_fields_use_defaults_when_absent() {
        let dir = temp_dir("newfields");
        let store = JsonStore::new(&dir);
        fs::write(store.path(SETTINGS_FILE), json!({"general": {}}).to_string()).expect("write");
        let settings = store.load_with_defaults::<Settings>(SETTINGS_FILE);
        assert_eq!(settings.offline_data.data_dir, "data/offline");
        assert_eq!(settings.mcp.bind_address, "127.0.0.1");
        assert!(!settings.mcp.enabled);
        assert_eq!(settings.schema_version, 1);
        cleanup(&dir);
    }

    #[test]
    fn corrupt_json_falls_back_to_default() {
        let dir = temp_dir("corrupt");
        let store = JsonStore::new(&dir);
        fs::write(store.path(SETTINGS_FILE), "{ truncated").expect("write corrupt");
        let settings = store.load_with_defaults::<Settings>(SETTINGS_FILE);
        assert_eq!(settings, Settings::default());
        cleanup(&dir);
    }

    #[test]
    fn atomic_write_leaves_no_temporary_file() {
        let dir = temp_dir("atomic");
        let store = JsonStore::new(&dir);
        store.save(SETTINGS_FILE, &Settings::default()).expect("save");
        let entries: Vec<PathBuf> = fs::read_dir(&dir)
            .expect("read dir")
            .map(|entry| entry.expect("entry").path())
            .collect();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].file_name().expect("name"), SETTINGS_FILE);
        cleanup(&dir);
    }

    #[test]
    fn atomic_overwrite_keeps_valid_json() {
        let dir = temp_dir("overwrite");
        let store = JsonStore::new(&dir);
        let mut first = Settings::default();
        first.general.language = "zh-CN".to_owned();
        store.save(SETTINGS_FILE, &first).expect("first save");
        let mut second = Settings::default();
        second.general.language = "en-US".to_owned();
        store.save(SETTINGS_FILE, &second).expect("second save");
        let loaded: Settings = store.load(SETTINGS_FILE).expect("load");
        assert_eq!(loaded.general.language, "en-US");
        assert_eq!(fs::read_dir(&dir).expect("read dir").count(), 1);
        cleanup(&dir);
    }

    #[test]
    fn concurrent_saves_keep_file_consistent() {
        let dir = temp_dir("concurrent");
        let store = Arc::new(JsonStore::new(&dir));
        let mut handles = Vec::new();
        for index in 0..8 {
            let store = Arc::clone(&store);
            handles.push(thread::spawn(move || {
                let mut settings = Settings::default();
                settings.general.language = format!("locale-{index}");
                store.save(SETTINGS_FILE, &settings).expect("thread save");
            }));
        }
        for handle in handles {
            handle.join().expect("thread join");
        }
        let loaded: Settings = store.load(SETTINGS_FILE).expect("load after threads");
        assert!(loaded.general.language.starts_with("locale-"));
        cleanup(&dir);
    }

    #[test]
    fn same_path_shares_file_lock() {
        let dir = temp_dir("lock");
        let first = file_lock(&dir.join(SETTINGS_FILE));
        let second = file_lock(&dir.join(SETTINGS_FILE));
        let guard = first.lock();
        let attempted = second.try_lock();
        assert!(attempted.is_none());
        drop(guard);
        assert!(second.try_lock().is_some());
        cleanup(&dir);
    }

    #[test]
    fn different_paths_have_independent_locks() {
        let dir = temp_dir("locks2");
        let first = file_lock(&dir.join(SETTINGS_FILE));
        let second = file_lock(&dir.join(WORKBENCH_FILE));
        let guard = first.lock();
        assert!(second.try_lock().is_some());
        drop(guard);
        cleanup(&dir);
    }

    #[test]
    fn schema_version_validation() {
        assert!(validate_schema_version(1).is_ok());
        assert!(validate_schema_version(0).is_err());
        assert!(validate_schema_version(99).is_err());
    }

    #[test]
    fn store_creates_missing_directory() {
        let dir = temp_dir("createdir");
        let nested = dir.join("nested").join("config");
        let store = JsonStore::new(&nested);
        store.save(SETTINGS_FILE, &Settings::default()).expect("save");
        assert!(nested.join(SETTINGS_FILE).is_file());
        cleanup(&dir);
    }

    #[test]
    fn separate_files_do_not_overlap() {
        let dir = temp_dir("separate");
        let store = JsonStore::new(&dir);
        let mut settings = Settings::default();
        settings.general.language = "zh-CN".to_owned();
        store.save(SETTINGS_FILE, &settings).expect("save settings");
        store
            .save(WORKBENCH_FILE, &anhei_miaomiao_domain::scheme::Workbench::default())
            .expect("save workbench");
        let loaded: Settings = store.load(SETTINGS_FILE).expect("load settings");
        assert_eq!(loaded.general.language, "zh-CN");
        assert!(store.path(WORKBENCH_FILE).is_file());
        cleanup(&dir);
    }
}
