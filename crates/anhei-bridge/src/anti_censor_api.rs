//! 国服一键反和谐（P4）：本地资源/配置文件计划、备份、应用与回滚。
//!
//! 口径：**不内置任何第三方资源，不猜具体替换规则**。界面参考给出两个写入点：
//! - 战网启动参数 `Games.Fenris.AdditionalLaunchArguments`（具体参数值日志未写清 → 由用户填写）；
//! - 游戏本地配置 `WTF\Config.wtf` 的 `set OverrideArchive "0"`（界面参考明确）。
//!
//! 所有写操作默认只生成计划；应用必须 `confirm:true`，且先备份、可回滚。

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// 用户可选目标路径。
#[derive(Debug, Clone, Default)]
pub struct Targets {
    pub battle_net_config: Option<PathBuf>,
    pub game_config: Option<PathBuf>,
}

/// 计划选项。
#[derive(Debug, Clone, Default)]
pub struct Options {
    pub launch_argument: String,
    pub override_archive: Option<String>,
}

/// 单个写入项。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanItem {
    pub target: String,
    pub path: String,
    pub exists: bool,
    pub proposed: String,
    pub note: String,
}

/// 计划。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub ready: bool,
    pub items: Vec<PlanItem>,
    pub warnings: Vec<String>,
}

/// 默认战网配置路径：`%APPDATA%\Battle.net\Battle.net.config`。
pub fn default_battle_net_config() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| {
        PathBuf::from(appdata)
            .join("Battle.net")
            .join("Battle.net.config")
    })
}

/// 游戏配置：`<gameDir>\WTF\Config.wtf`。
pub fn game_config_path(game_dir: &str) -> Option<PathBuf> {
    let trimmed = game_dir.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(PathBuf::from(trimmed).join("WTF").join("Config.wtf"))
}

/// 替换/追加 `set key "value"` 行。返回 (新内容, 是否变化)。
pub fn set_cvar(content: &str, key: &str, value: &str) -> (String, bool) {
    let mut found = false;
    let mut lines: Vec<String> = content
        .lines()
        .map(|line| {
            let lower = line.trim_start().to_ascii_lowercase();
            if lower.starts_with("set ") {
                let rest = line.trim_start()[4..].trim_start();
                let name = rest
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if name == key.to_ascii_lowercase() {
                    found = true;
                    return format!("set {key} \"{value}\"");
                }
            }
            line.to_owned()
        })
        .collect();
    if !found {
        lines.push(format!("set {key} \"{value}\""));
    }
    let mut joined = lines.join("\n");
    if !joined.ends_with('\n') {
        joined.push('\n');
    }
    let changed = !found || joined != normalize(content);
    (joined, changed)
}

fn normalize(content: &str) -> String {
    let mut text = content.replace("\r\n", "\n");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

/// 在包含 `AdditionalLaunchArguments` 的行末尾追加参数。返回 (新内容, 是否变化)。
///
/// 找不到该键时返回原内容与 false（不猜测配置结构）。
pub fn append_launch_argument(content: &str, argument: &str) -> (String, bool) {
    let argument = argument.trim();
    if argument.is_empty() {
        return (content.to_owned(), false);
    }
    let mut lines: Vec<String> = content.lines().map(str::to_owned).collect();
    let mut changed = false;
    for line in lines.iter_mut() {
        if line.contains("AdditionalLaunchArguments") {
            if line.contains(argument) {
                return (content.to_owned(), false);
            }
            if let Some(position) = line.rfind('"') {
                line.insert_str(position, &format!(" {argument}"));
            } else {
                line.push(' ');
                line.push_str(argument);
            }
            changed = true;
            break;
        }
    }
    if !changed {
        return (content.to_owned(), false);
    }
    let mut joined = lines.join("\n");
    if !joined.ends_with('\n') {
        joined.push('\n');
    }
    (joined, true)
}

/// 读取配置文件中的 `AdditionalLaunchArguments` 当前值（错误/找不到返回 None）。
pub fn read_launch_arguments(content: &str) -> Option<String> {
    for line in content.lines() {
        if !line.contains("AdditionalLaunchArguments") {
            continue;
        }
        // 兼容 JSON 风格 `"Key": "value"` 与 `Key = value` 两种格式。
        let after = line
            .split_once(':')
            .map(|(_, value)| value)
            .or_else(|| line.split_once('=').map(|(_, value)| value))
            .unwrap_or("")
            .trim();
        if after.is_empty() {
            return Some(String::new());
        }
        if let Some(start) = after.find('"') {
            if let Some(end) = after[start + 1..].find('"') {
                return Some(after[start + 1..start + 1 + end].to_owned());
            }
        }
        return Some(
            after
                .trim_matches(',')
                .trim_matches('"')
                .trim()
                .to_owned(),
        );
    }
    None
}

/// 读取 `set key "value"` 的当前值。
pub fn read_cvar(content: &str, key: &str) -> Option<String> {
    let key = key.to_ascii_lowercase();
    for line in content.lines() {
        let trimmed = line.trim();
        if !trimmed.to_ascii_lowercase().starts_with("set ") {
            continue;
        }
        let rest = trimmed[4..].trim_start();
        let name = rest.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
        if name != key {
            continue;
        }
        let after = rest[name.len()..].trim();
        let value = after.trim_matches('"').trim();
        return Some(value.to_owned());
    }
    None
}

/// 构建计划（只读文件、不写入）。
pub fn build_plan(targets: &Targets, options: &Options) -> Plan {
    let mut items = Vec::new();
    let mut warnings = Vec::new();
    if !options.launch_argument.trim().is_empty() {
        match &targets.battle_net_config {
            Some(path) => {
                let exists = path.is_file();
                let content = if exists {
                    std::fs::read_to_string(path).unwrap_or_default()
                } else {
                    String::new()
                };
                let (_, changed) = append_launch_argument(&content, &options.launch_argument);
                if exists && !changed {
                    warnings.push(format!(
                        "{} 未找到 AdditionalLaunchArguments 行，跳过（不猜测配置结构）",
                        path.display()
                    ));
                } else if !exists {
                    warnings.push(format!("{} 不存在，应用时跳过", path.display()));
                }
                items.push(PlanItem {
                    target: "battle-net-launch-args".to_owned(),
                    path: path.to_string_lossy().to_string(),
                    exists,
                    proposed: options.launch_argument.clone(),
                    note: if exists {
                        "在 AdditionalLaunchArguments 行追加参数".to_owned()
                    } else {
                        "文件不存在：应用时跳过".to_owned()
                    },
                });
            }
            None => warnings.push("未找到战网配置路径（可手动填写）".to_owned()),
        }
    }
    if let Some(value) = &options.override_archive {
        match &targets.game_config {
            Some(path) => {
                let exists = path.is_file();
                if !exists {
                    warnings.push(format!("{} 不存在，应用时跳过", path.display()));
                }
                items.push(PlanItem {
                    target: "game-override-archive".to_owned(),
                    path: path.to_string_lossy().to_string(),
                    exists,
                    proposed: format!("OverrideArchive={value}"),
                    note: if exists {
                        "修改 WTF\\Config.wtf 的 OverrideArchive".to_owned()
                    } else {
                        "文件不存在：应用时跳过".to_owned()
                    },
                });
            }
            None => warnings.push("未选择游戏目录（WTF\\Config.wtf）".to_owned()),
        }
    }
    if items.is_empty() {
        warnings.push("没有可执行的写入项：填写启动参数或选择 OverrideArchive".to_owned());
    }
    Plan {
        ready: !items.is_empty() && items.iter().any(|item| item.exists),
        items,
        warnings,
    }
}

/// 备份清单条目。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupFile {
    pub target: String,
    pub original_path: String,
    pub backup_name: String,
}

/// 备份清单。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupManifest {
    pub id: String,
    pub at_ms: u64,
    pub files: Vec<BackupFile>,
}

/// 备份目录：`<root>/data/anticensor/backups`。
pub fn backups_dir(root: &Path) -> PathBuf {
    root.join("data").join("anticensor").join("backups")
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_millis() as u64)
        .unwrap_or(0)
}

/// 应用计划：先备份存在的文件，再写入。返回备份 id 与写入项。
pub fn apply_plan(
    targets: &Targets,
    options: &Options,
    root: &Path,
) -> Result<(String, Vec<String>, Vec<String>), String> {
    let plan = build_plan(targets, options);
    if !plan.ready {
        let reason = if plan.warnings.is_empty() {
            "没有可写入的现有文件".to_owned()
        } else {
            plan.warnings.join("；")
        };
        return Err(format!("计划不可执行：{reason}"));
    }
    let id = format!("{}", now_ms());
    let dir = backups_dir(root).join(&id);
    std::fs::create_dir_all(&dir).map_err(|error| format!("创建备份目录失败：{error}"))?;
    let mut files = Vec::new();
    let mut written = Vec::new();
    let mut skipped = Vec::new();

    if !options.launch_argument.trim().is_empty() {
        if let Some(path) = &targets.battle_net_config {
            if path.is_file() {
                let content =
                    std::fs::read_to_string(path).map_err(|error| format!("读取战网配置失败：{error}"))?;
                let (next, changed) = append_launch_argument(&content, &options.launch_argument);
                if changed {
                    backup_file(&dir, "battle-net-launch-args", path, &mut files)?;
                    std::fs::write(path, next).map_err(|error| format!("写战网配置失败：{error}"))?;
                    written.push(format!("battle-net-launch-args:{}", path.display()));
                } else {
                    skipped.push(format!("battle-net-launch-args:{}", path.display()));
                }
            } else {
                skipped.push(format!("battle-net-launch-args:{}（不存在）", path.display()));
            }
        }
    }
    if let Some(value) = &options.override_archive {
        if let Some(path) = &targets.game_config {
            if path.is_file() {
                let content =
                    std::fs::read_to_string(path).map_err(|error| format!("读取游戏配置失败：{error}"))?;
                let (next, _) = set_cvar(&content, "OverrideArchive", value);
                backup_file(&dir, "game-override-archive", path, &mut files)?;
                std::fs::write(path, next).map_err(|error| format!("写游戏配置失败：{error}"))?;
                written.push(format!("game-override-archive:{}", path.display()));
            } else {
                skipped.push(format!("game-override-archive:{}（不存在）", path.display()));
            }
        }
    }
    let manifest = BackupManifest {
        id: id.clone(),
        at_ms: now_ms(),
        files,
    };
    let text = serde_json::to_string_pretty(&manifest)
        .map_err(|error| format!("序列化备份清单失败：{error}"))?;
    std::fs::write(dir.join("manifest.json"), text)
        .map_err(|error| format!("写备份清单失败：{error}"))?;
    Ok((id, written, skipped))
}

fn backup_file(
    dir: &Path,
    target: &str,
    path: &Path,
    files: &mut Vec<BackupFile>,
) -> Result<(), String> {
    let name = format!("{target}.bak");
    std::fs::copy(path, dir.join(&name)).map_err(|error| format!("备份失败：{error}"))?;
    files.push(BackupFile {
        target: target.to_owned(),
        original_path: path.to_string_lossy().to_string(),
        backup_name: name,
    });
    Ok(())
}

/// 回滚备份。
pub fn rollback(root: &Path, backup_id: &str) -> Result<Vec<String>, String> {
    let dir = backups_dir(root).join(backup_id);
    let text = std::fs::read_to_string(dir.join("manifest.json"))
        .map_err(|error| format!("读取备份清单失败：{error}"))?;
    let manifest: BackupManifest =
        serde_json::from_str(&text).map_err(|error| format!("备份清单格式错误：{error}"))?;
    let mut restored = Vec::new();
    for file in manifest.files {
        std::fs::copy(dir.join(&file.backup_name), &file.original_path)
            .map_err(|error| format!("回滚失败：{error}"))?;
        restored.push(file.original_path);
    }
    Ok(restored)
}

/// 列出备份（最新在前）。
pub fn list_backups(root: &Path) -> Vec<Value> {
    let dir = backups_dir(root);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let manifest = entry.path().join("manifest.json");
        let Ok(text) = std::fs::read_to_string(manifest) else {
            continue;
        };
        if let Ok(manifest) = serde_json::from_str::<BackupManifest>(&text) {
            items.push(json!({
                "id": manifest.id,
                "atMs": manifest.at_ms,
                "files": manifest.files.len(),
            }));
        }
    }
    items.sort_by(|left, right| right["atMs"].as_u64().cmp(&left["atMs"].as_u64()));
    items
}

fn targets_from_value(value: &Value) -> Targets {
    let battle = value
        .get("battleNetConfig")
        .and_then(|item| item.as_str())
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(default_battle_net_config);
    let game = value
        .get("gameDir")
        .and_then(|item| item.as_str())
        .and_then(game_config_path);
    Targets {
        battle_net_config: battle,
        game_config: game,
    }
}

fn options_from_value(value: &Value) -> Options {
    let override_archive = value
        .get("overrideArchive")
        .and_then(|item| item.as_str())
        .map(|item| item.trim().to_owned())
        .filter(|item| !item.is_empty());
    Options {
        launch_argument: value
            .get("launchArgument")
            .and_then(|item| item.as_str())
            .unwrap_or("")
            .trim()
            .to_owned(),
        override_archive,
    }
}

/// `GET /api/anticensor/detect`
pub fn detect_handler(request: &crate::Request) -> Value {
    let root = crate::state::root_dir();
    let battle = default_battle_net_config();
    let game_dir = request.param("gameDir").unwrap_or("");
    let game = game_config_path(game_dir);
    let battle_launch = battle.as_ref().and_then(|path| {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|content| read_launch_arguments(&content))
    });
    let game_override = game.as_ref().and_then(|path| {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|content| read_cvar(&content, "OverrideArchive"))
    });
    let enabled = game_override.as_deref() == Some("0");
    json!({
        "ok": true,
        "battleNetConfig": battle.as_ref().map(|path| json!({
            "path": path.to_string_lossy(),
            "exists": path.is_file(),
            "launchArguments": battle_launch,
        })),
        "gameConfig": game.as_ref().map(|path| json!({
            "path": path.to_string_lossy(),
            "exists": path.is_file(),
            "overrideArchive": game_override,
        })),
        "enabled": enabled,
        "backups": list_backups(&root),
    })
}

/// `POST /api/anticensor/plan`
pub fn plan_handler(request: &crate::Request) -> Value {
    let value = crate::payload(request).unwrap_or(Value::Null);
    let targets = targets_from_value(&value);
    let options = options_from_value(&value);
    let plan = build_plan(&targets, &options);
    json!({ "ok": true, "plan": plan })
}

/// `POST /api/anticensor/apply`（需要 confirm:true）
pub fn apply_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    if let Err(error) = crate::require_confirm(&value) {
        return json!({ "ok": false, "error": error });
    }
    let targets = targets_from_value(&value);
    let options = options_from_value(&value);
    let root = crate::state::root_dir();
    match apply_plan(&targets, &options, &root) {
        Ok((id, written, skipped)) => {
            json!({ "ok": true, "backupId": id, "written": written, "skipped": skipped })
        }
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

/// `POST /api/anticensor/rollback` `{backupId}`
pub fn rollback_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let backup_id = value
        .get("backupId")
        .and_then(|item| item.as_str())
        .unwrap_or("");
    if backup_id.is_empty() || !backup_id.chars().all(|ch| ch.is_ascii_digit()) {
        return json!({ "ok": false, "error": "backupId 必须是数字时间戳" });
    }
    match rollback(&crate::state::root_dir(), backup_id) {
        Ok(restored) => json!({ "ok": true, "restored": restored }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        append_launch_argument, apply_plan, build_plan, list_backups, rollback, set_cvar, Options,
        Targets,
    };

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("anhei-anticensor-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[test]
    fn set_cvar_replaces_or_appends() {
        let (replaced, changed) = set_cvar("set Old \"1\"\nset OverrideArchive \"1\"\n", "OverrideArchive", "0");
        assert!(changed);
        assert!(replaced.contains("set OverrideArchive \"0\""));
        let (appended, _) = set_cvar("set Other \"1\"\n", "OverrideArchive", "0");
        assert!(appended.contains("set OverrideArchive \"0\""));
    }

    #[test]
    fn launch_argument_append_is_safe() {
        let original = "Games = {\n  Fenris = {\n    AdditionalLaunchArguments = \"-abc\"\n  }\n}\n";
        let (next, changed) = append_launch_argument(original, "-launch");
        assert!(changed);
        assert!(next.contains("-abc -launch"));
        let (same, changed) = append_launch_argument(&next, "-launch");
        assert!(!changed);
        assert_eq!(same, next);
        let (missing, changed) = append_launch_argument("no key here\n", "-launch");
        assert!(!changed);
        assert_eq!(missing, "no key here\n");
    }

    #[test]
    fn reads_current_config_values() {
        assert_eq!(
            super::read_launch_arguments("AdditionalLaunchArguments = \"-abc -launch\"\n"),
            Some("-abc -launch".to_owned())
        );
        assert_eq!(
            super::read_launch_arguments("\"AdditionalLaunchArguments\": \"-enableagentmanager\"\n"),
            Some("-enableagentmanager".to_owned())
        );
        assert_eq!(super::read_launch_arguments("no key\n"), None);
        assert_eq!(
            super::read_cvar("set Old \"1\"\nset OverrideArchive \"0\"\n", "OverrideArchive"),
            Some("0".to_owned())
        );
        assert_eq!(super::read_cvar("set Other \"1\"\n", "OverrideArchive"), None);
    }

    #[test]
    fn plan_requires_existing_target() {
        let targets = Targets {
            battle_net_config: Some(std::path::PathBuf::from("missing.config")),
            game_config: None,
        };
        let options = Options {
            launch_argument: "-launch".to_owned(),
            override_archive: None,
        };
        let plan = build_plan(&targets, &options);
        assert!(!plan.ready);
        assert!(!plan.items[0].exists);
        assert!(!plan.warnings.is_empty());
    }

    #[test]
    fn apply_backs_up_writes_and_rolls_back() {
        let dir = temp_dir("apply");
        let battle = dir.join("Battle.net.config");
        let wtf = dir.join("WTF");
        std::fs::create_dir_all(&wtf).expect("wtf");
        let game = wtf.join("Config.wtf");
        std::fs::write(
            &battle,
            "Games = {\n Fenris = {\n  AdditionalLaunchArguments = \"-abc\"\n }\n}\n",
        )
        .expect("battle");
        std::fs::write(&game, "set OverrideArchive \"1\"\n").expect("game");
        let targets = Targets {
            battle_net_config: Some(battle.clone()),
            game_config: Some(game.clone()),
        };
        let options = Options {
            launch_argument: "-launch".to_owned(),
            override_archive: Some("0".to_owned()),
        };
        let root = dir.join("root");
        let (backup_id, written, skipped) = apply_plan(&targets, &options, &root).expect("apply");
        assert_eq!(written.len(), 2);
        assert!(skipped.is_empty());
        assert!(std::fs::read_to_string(&battle).expect("battle").contains("-launch"));
        assert!(std::fs::read_to_string(&game).expect("game").contains("OverrideArchive \"0\""));
        assert_eq!(list_backups(&root).len(), 1);

        let restored = rollback(&root, &backup_id).expect("rollback");
        assert_eq!(restored.len(), 2);
        assert!(!std::fs::read_to_string(&battle).expect("battle").contains("-launch"));
        assert!(std::fs::read_to_string(&game).expect("game").contains("OverrideArchive \"1\""));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_requires_ready_plan() {
        let targets = Targets {
            battle_net_config: Some(std::path::PathBuf::from("missing.config")),
            game_config: None,
        };
        let options = Options {
            launch_argument: "-launch".to_owned(),
            override_archive: None,
        };
        let root = temp_dir("not-ready").join("root");
        assert!(apply_plan(&targets, &options, &root).is_err());
    }
}
