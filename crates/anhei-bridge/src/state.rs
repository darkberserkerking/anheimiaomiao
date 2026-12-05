//! 仓库根解析与离线状态快照。
//!
//! 从桌面快捷方式启动时工作目录不是仓库根，因此不能依赖相对路径：
//! 依次尝试 环境变量 → 可执行文件所在目录向上查找 → 当前目录向上查找。

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

/// 环境变量：显式指定仓库根。
pub const ENV_HOME: &str = "ANHEI_HOME";
/// 环境变量：显式指定离线目录。
pub const ENV_OFFLINE_DIR: &str = "ANHEI_OFFLINE_DIR";

/// 定位仓库根（包含 `data/offline` 的目录）。
pub fn root_dir() -> PathBuf {
    if let Ok(value) = std::env::var(ENV_HOME) {
        let path = PathBuf::from(value);
        if path.is_dir() {
            return path;
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(found) = search_upwards(exe.parent()) {
            return found;
        }
    }

    if let Ok(cwd) = std::env::current_dir() {
        if let Some(found) = search_upwards(Some(cwd.as_path())) {
            return found;
        }
        return cwd;
    }

    PathBuf::from(".")
}

/// 从起点逐级向上查找含 `data/offline` 的目录（最多 6 层）。
fn search_upwards(start: Option<&Path>) -> Option<PathBuf> {
    let mut current = start?.to_path_buf();
    for _ in 0..6 {
        if current.join("data").join("offline").is_dir() {
            return Some(current);
        }
        if !current.pop() {
            break;
        }
    }
    None
}

/// 离线数据目录。
pub fn offline_dir() -> PathBuf {
    if let Ok(value) = std::env::var(ENV_OFFLINE_DIR) {
        let path = PathBuf::from(value);
        if path.is_dir() {
            return path;
        }
    }
    root_dir().join("data").join("offline")
}

/// 截图目录：跟随仓库根（便携安装可用），不写系统临时目录。
///
/// 之前写 `%TEMP%/anhei-shots`，在受限账户/沙箱里会因临时目录不可写而抓屏失败；
/// 放进数据目录后与 `data/` 同级，行为和 `ANHEI_HOME` 一致。
pub fn shots_dir() -> PathBuf {
    root_dir().join("shots")
}

/// 汇总离线数据规模与事件定义。
pub fn snapshot() -> Value {
    let dir = offline_dir();
    let names = count_array(&dir.join("world-map-names.json"), "names");
    let pois = count_array(&dir.join("poi-locations.json"), "pois");
    let (anchor, events) = read_events(&dir.join("world-events-schedule.json"));

    let mut warnings = Vec::new();
    if names == 0 {
        warnings.push("地名数据缺失或不可读".to_owned());
    }
    if pois == 0 {
        warnings.push("兴趣点数据缺失或不可读".to_owned());
    }
    if events.is_empty() {
        warnings.push("事件时间表缺失或不可读".to_owned());
    }

    json!({
        "ok": true,
        "root": root_dir().display().to_string(),
        "dir": dir.display().to_string(),
        "names": names,
        "pois": pois,
        "anchorMs": anchor,
        "events": events,
        "warnings": warnings,
    })
}

fn count_array(path: &Path, key: &str) -> usize {
    let Ok(text) = std::fs::read_to_string(path) else {
        return 0;
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return 0;
    };
    value
        .get(key)
        .and_then(|items| items.as_array())
        .map(|items| items.len())
        .unwrap_or(0)
}

fn read_events(path: &Path) -> (u64, Vec<Value>) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return (0, Vec::new());
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return (0, Vec::new());
    };
    let anchor = value
        .get("anchorMs")
        .and_then(|item| item.as_u64())
        .unwrap_or(0);
    let events = value
        .get("events")
        .and_then(|items| items.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    Some(json!({
                        "id": item.get("id")?.as_str()?,
                        "name": item.get("name")?.as_str()?,
                        "periodMs": item.get("periodMs")?.as_u64()?,
                        "offsetMs": item.get("offsetMs").and_then(|v| v.as_u64()).unwrap_or(0),
                        "durationMs": item.get("durationMs").and_then(|v| v.as_u64()).unwrap_or(0),
                    }))
                })
                .collect()
        })
        .unwrap_or_default();
    (anchor, events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_reports_root_and_counts() {
        let value = snapshot();
        assert_eq!(value["ok"], true);
        assert!(value["root"].is_string());
        assert!(value["names"].is_number());
    }

    #[test]
    fn search_upwards_finds_repo_root() {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let found = search_upwards(Some(&manifest)).expect("root");
        assert!(found.join("data").join("offline").is_dir());
    }

    #[test]
    fn counting_missing_file_is_zero() {
        assert_eq!(count_array(Path::new("Z:/nope.json"), "names"), 0);
    }

    #[test]
    fn read_events_on_missing_file_is_empty() {
        let (anchor, events) = read_events(Path::new("Z:/nope.json"));
        assert_eq!(anchor, 0);
        assert!(events.is_empty());
    }
}
