//! 进程内离线快照：从 `data/offline/*.json` 加载，损坏逐文件兜底。
//!
//! 全程只读本地文件，不发起任何网络请求；用户替换 JSON 后重新加载即生效。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::fallback;
use crate::validate::{check_version, require_non_empty};

/// 地名条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapName {
    pub id: String,
    pub region: String,
    pub name: String,
}

/// 兴趣点。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Poi {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub x: f32,
    pub y: f32,
}

/// 区域。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegionEntry {
    pub id: String,
    pub name: String,
    pub level_min: u32,
    pub level_max: u32,
}

/// 世界事件条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventEntry {
    pub id: String,
    pub name: String,
    pub period_ms: u64,
    pub offset_ms: u64,
    pub duration_ms: u64,
}

/// 倒计时结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Countdown {
    /// 是否正处于事件进行中。
    pub active: bool,
    /// 距离下一次开始或本次结束的毫秒数。
    pub remaining_ms: u64,
    /// 当前/下一次开始时刻。
    pub start_ms: u64,
}

/// 计算事件倒计时；完全基于传入的本地时间，不做任何对时。
pub fn countdown(anchor_ms: u64, event: &EventEntry, now_ms: u64) -> Countdown {
    if event.period_ms == 0 {
        return Countdown {
            active: false,
            remaining_ms: 0,
            start_ms: 0,
        };
    }
    let base = anchor_ms as i128 + event.offset_ms as i128;
    let period = event.period_ms as i128;
    let now = now_ms as i128;
    // 当前或下一次开始的时刻：早于锚点时就是锚点本身，否则落在当前周期桶内。
    let start = if now < base {
        base
    } else {
        base + ((now - base) / period) * period
    };
    let duration = event.duration_ms as i128;
    if now >= start && now < start + duration {
        Countdown {
            active: true,
            remaining_ms: (start + duration - now).max(0) as u64,
            start_ms: start.max(0) as u64,
        }
    } else if now < start {
        Countdown {
            active: false,
            remaining_ms: (start - now).max(0) as u64,
            start_ms: start.max(0) as u64,
        }
    } else {
        // 已过本次窗口，等待下一个周期开始。
        let next = start + period;
        Countdown {
            active: false,
            remaining_ms: (next - now).max(0) as u64,
            start_ms: next.max(0) as u64,
        }
    }
}

/// 加载后的完整快照。
#[derive(Debug, Clone)]
pub struct OfflineSnapshot {
    pub dir: PathBuf,
    pub names: Vec<MapName>,
    pub pois: Vec<Poi>,
    pub regions: Vec<RegionEntry>,
    pub anchor_ms: u64,
    pub events: Vec<EventEntry>,
    pub warnings: Vec<String>,
}

impl OfflineSnapshot {
    /// 默认离线数据目录（相对仓库根）。
    pub const DEFAULT_DIR: &'static str = "data/offline";

    /// 从目录加载；任何单文件损坏都只影响该文件并产生提示，绝不 panic。
    pub fn load(dir: impl AsRef<Path>) -> Self {
        let dir = dir.as_ref().to_path_buf();
        let mut warnings = Vec::new();

        let names = load_file::<NamesFile>(&dir, "world-map-names.json", &mut warnings)
            .map(|file| file.names)
            .unwrap_or_else(fallback::fallback_names);

        let pois = load_file::<PoisFile>(&dir, "poi-locations.json", &mut warnings)
            .map(|file| file.pois)
            .unwrap_or_else(fallback::fallback_pois);

        let regions = load_file::<RegionsFile>(&dir, "regions.json", &mut warnings)
            .map(|file| file.regions)
            .unwrap_or_else(fallback::fallback_regions);

        let (anchor_ms, events) = load_file::<EventsFile>(&dir, "world-events-schedule.json", &mut warnings)
            .map(|file| (file.anchor_ms, file.events))
            .unwrap_or_else(fallback::fallback_events);

        Self {
            dir,
            names,
            pois,
            regions,
            anchor_ms,
            events,
            warnings,
        }
    }

    /// 地名列表。
    pub fn get_names(&self) -> &[MapName] {
        &self.names
    }

    /// 兴趣点列表。
    pub fn get_pois(&self) -> &[Poi] {
        &self.pois
    }

    /// 区域列表。
    pub fn get_regions(&self) -> &[RegionEntry] {
        &self.regions
    }

    /// 事件列表。
    pub fn get_events(&self) -> &[EventEntry] {
        &self.events
    }

    /// 是否有兜底提示。
    pub fn has_warnings(&self) -> bool {
        !self.warnings.is_empty()
    }

    /// 快照整体校验。
    pub fn validate(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if let Err(error) = require_non_empty(self.names.len(), "names") {
            problems.push(error.to_string());
        }
        if let Err(error) = require_non_empty(self.pois.len(), "pois") {
            problems.push(error.to_string());
        }
        if let Err(error) = require_non_empty(self.events.len(), "events") {
            problems.push(error.to_string());
        }
        problems
    }

    /// 按本地时间计算某事件倒计时。
    pub fn countdown_at(&self, event_id: &str, now_ms: u64) -> Option<Countdown> {
        self.events
            .iter()
            .find(|event| event.id == event_id)
            .map(|event| countdown(self.anchor_ms, event, now_ms))
    }
}

fn load_file<T>(dir: &Path, file: &str, warnings: &mut Vec<String>) -> Option<T>
where
    T: for<'de> Deserialize<'de> + HasVersion,
{
    let path = dir.join(file);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            warnings.push(fallback::warning(file, &format!("读取失败: {error}")));
            return None;
        }
    };
    let parsed: T = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            warnings.push(fallback::warning(file, &format!("解析失败: {error}")));
            return None;
        }
    };
    if let Err(error) = check_version(parsed.schema_version()) {
        warnings.push(fallback::warning(file, &error.to_string()));
        return None;
    }
    Some(parsed)
}

/// 带版本号的离线文件。
pub trait HasVersion {
    fn schema_version(&self) -> u32;
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NamesFile {
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    names: Vec<MapName>,
}

impl HasVersion for NamesFile {
    fn schema_version(&self) -> u32 {
        self.schema_version
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PoisFile {
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    pois: Vec<Poi>,
}

impl HasVersion for PoisFile {
    fn schema_version(&self) -> u32 {
        self.schema_version
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegionsFile {
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    regions: Vec<RegionEntry>,
}

impl HasVersion for RegionsFile {
    fn schema_version(&self) -> u32 {
        self.schema_version
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EventsFile {
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    anchor_ms: u64,
    #[serde(default)]
    events: Vec<EventEntry>,
}

impl HasVersion for EventsFile {
    fn schema_version(&self) -> u32 {
        self.schema_version
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_offline_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/offline")
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("anhei-offline-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn loads_full_dataset_from_repo() {
        let snapshot = OfflineSnapshot::load(repo_offline_dir());
        assert_eq!(snapshot.get_names().len(), 1762);
        assert_eq!(snapshot.get_pois().len(), 59);
        assert!(!snapshot.get_events().is_empty());
        assert!(snapshot.validate().is_empty());
        assert!(!snapshot.has_warnings());
    }

    #[test]
    fn missing_files_fall_back_with_warnings() {
        let dir = temp_dir("missing");
        let snapshot = OfflineSnapshot::load(&dir);
        assert!(snapshot.has_warnings());
        assert_eq!(snapshot.warnings.len(), 4);
        assert!(!snapshot.get_names().is_empty());
        assert!(!snapshot.get_pois().is_empty());
    }

    #[test]
    fn corrupt_json_falls_back_for_that_file_only() {
        let dir = temp_dir("corrupt");
        std::fs::write(dir.join("world-map-names.json"), "{ broken").expect("write");
        std::fs::write(dir.join("poi-locations.json"), "{\"schemaVersion\":1,\"pois\":[]}").expect("write");
        let snapshot = OfflineSnapshot::load(&dir);
        assert_eq!(snapshot.get_names().len(), 2, "损坏文件应回退到兜底地名");
        assert_eq!(snapshot.get_pois().len(), 0, "空集合按文件内容保留");
        assert!(snapshot
            .warnings
            .iter()
            .any(|warning| warning.contains("world-map-names.json")));
    }

    #[test]
    fn version_mismatch_falls_back() {
        let dir = temp_dir("version");
        std::fs::write(
            dir.join("regions.json"),
            "{\"schemaVersion\":99,\"regions\":[{\"id\":\"r\",\"name\":\"n\",\"levelMin\":1,\"levelMax\":2}]}",
        )
        .expect("write");
        let snapshot = OfflineSnapshot::load(&dir);
        assert_eq!(snapshot.get_regions(), &fallback::fallback_regions()[..]);
        assert!(snapshot
            .warnings
            .iter()
            .any(|warning| warning.contains("schemaVersion")));
    }

    #[test]
    fn replacing_json_takes_effect_on_reload() {
        let dir = temp_dir("replace");
        std::fs::write(
            dir.join("announcements.json"),
            "{\"schemaVersion\":1,\"announcements\":[]}",
        )
        .expect("write");
        std::fs::write(
            dir.join("world-map-names.json"),
            "{\"schemaVersion\":1,\"names\":[{\"id\":\"n1\",\"region\":\"r\",\"name\":\"新地名\"}]}",
        )
        .expect("write");
        let first = OfflineSnapshot::load(&dir);
        assert_eq!(first.get_names()[0].name, "新地名");
        std::fs::write(
            dir.join("world-map-names.json"),
            "{\"schemaVersion\":1,\"names\":[{\"id\":\"n2\",\"region\":\"r\",\"name\":\"替换后地名\"}]}",
        )
        .expect("write");
        let second = OfflineSnapshot::load(&dir);
        assert_eq!(second.get_names()[0].name, "替换后地名");
    }

    #[test]
    fn countdown_before_anchor_returns_waiting_time() {
        let event = EventEntry {
            id: "e".to_owned(),
            name: "e".to_owned(),
            period_ms: 1000,
            offset_ms: 0,
            duration_ms: 100,
        };
        let result = countdown(10_000, &event, 9_500);
        assert!(!result.active);
        assert_eq!(result.remaining_ms, 500);
    }

    #[test]
    fn countdown_inside_window_is_active_with_end_remaining() {
        let event = EventEntry {
            id: "e".to_owned(),
            name: "e".to_owned(),
            period_ms: 1000,
            offset_ms: 0,
            duration_ms: 300,
        };
        let result = countdown(0, &event, 150);
        assert!(result.active);
        assert_eq!(result.remaining_ms, 150);
    }

    #[test]
    fn countdown_after_window_waits_for_next_period() {
        let event = EventEntry {
            id: "e".to_owned(),
            name: "e".to_owned(),
            period_ms: 1000,
            offset_ms: 0,
            duration_ms: 300,
        };
        let result = countdown(0, &event, 500);
        assert!(!result.active);
        assert_eq!(result.remaining_ms, 500);
    }

    #[test]
    fn zero_period_is_inactive_without_panic() {
        let event = EventEntry {
            id: "e".to_owned(),
            name: "e".to_owned(),
            period_ms: 0,
            offset_ms: 0,
            duration_ms: 100,
        };
        let result = countdown(0, &event, 12345);
        assert!(!result.active);
        assert_eq!(result.remaining_ms, 0);
    }

    #[test]
    fn countdown_is_deterministic_without_network() {
        let event = EventEntry {
            id: "e".to_owned(),
            name: "e".to_owned(),
            period_ms: 3_600_000,
            offset_ms: 600_000,
            duration_ms: 900_000,
        };
        let first = countdown(1_700_000_000_000, &event, 1_700_000_100_000);
        let second = countdown(1_700_000_000_000, &event, 1_700_000_100_000);
        assert_eq!(first, second);
    }

    #[test]
    fn snapshot_countdown_lookup_by_id() {
        let snapshot = OfflineSnapshot::load(repo_offline_dir());
        let result = snapshot.countdown_at("event.world_boss", 1_700_000_000_000);
        assert!(result.is_some());
        assert!(snapshot.countdown_at("event.missing", 0).is_none());
    }

    #[test]
    fn bad_fixture_is_rejected_by_version_or_parse() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/offline_pack_bad.json");
        let text = std::fs::read_to_string(&fixture).expect("fixture readable");

        // 该样本的 pois 字段类型错误，解析必须失败而不是 panic。
        let parsed: Result<PoisFile, _> = serde_json::from_str(&text);
        assert!(parsed.is_err(), "损坏样本必须解析失败");

        // 即使字段类型正确，版本 99 也必须被校验拒绝。
        let version_only: Result<NamesFile, _> = serde_json::from_str(&text);
        let names_file = version_only.expect("names 部分可解析");
        assert!(check_version(names_file.schema_version()).is_err());
    }

    #[test]
    fn bad_fixture_in_directory_falls_back_with_warning() {
        let dir = temp_dir("bad-fixture");
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/offline_pack_bad.json");
        let text = std::fs::read_to_string(&fixture).expect("fixture readable");
        std::fs::write(dir.join("poi-locations.json"), text).expect("write");
        let snapshot = OfflineSnapshot::load(&dir);
        assert_eq!(snapshot.get_pois(), &fallback::fallback_pois()[..]);
        assert!(snapshot
            .warnings
            .iter()
            .any(|warning| warning.contains("poi-locations.json")));
    }
}
