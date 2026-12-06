//! 装备伤害对比：本地词缀权重模型 + 历史对比（复刻原版「装备伤害对比」的本地计算部分）。
//!
//! 说明：真实伤害乘区与角色面板采集需要游戏内数据/OCR，当前用**可解释的启发式权重模型**：
//! 每条词缀按「单位 + 是否为条件触发」给权重，条件触发类**不计入总分**、单独列出参考。
//! 全部本地计算，不联网；结果写入 `data/damage/history.json`（最多 50 条）。

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// 词缀目录条目（离线 `data/offline/affixes.json`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogAffix {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub min_value: f64,
    #[serde(default)]
    pub max_value: f64,
    #[serde(default)]
    pub affix_type: String,
    #[serde(default)]
    pub confidence: String,
}

/// 对比输入的单条词缀。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InputAffix {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub value: f64,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub conditional: bool,
}

impl InputAffix {
    fn label(&self) -> String {
        if !self.name.trim().is_empty() {
            self.name.clone()
        } else {
            self.id.clone()
        }
    }
}

/// 单侧评分结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoreDetail {
    pub score: f64,
    pub notes: Vec<String>,
    pub ignored_conditional: Vec<Value>,
}

/// 一次对比结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareOutcome {
    pub before_score: f64,
    pub after_score: f64,
    pub delta_percent: f64,
    pub verdict: String,
    pub notes: Vec<String>,
    pub ignored_conditional: Vec<Value>,
}

/// 后台加载词缀目录。
pub fn load_catalog(root: &Path) -> Result<Vec<CatalogAffix>, String> {
    let path = root.join("data").join("offline").join("affixes.json");
    let text =
        std::fs::read_to_string(&path).map_err(|error| format!("读取词缀目录失败：{error}"))?;
    let value: Value =
        serde_json::from_str(&text).map_err(|error| format!("词缀目录不是合法 JSON：{error}"))?;
    let affixes = value
        .get("affixes")
        .and_then(|affixes| affixes.as_array())
        .cloned()
        .unwrap_or_default();
    let mut catalog = Vec::with_capacity(affixes.len());
    for affix in affixes {
        match serde_json::from_value::<CatalogAffix>(affix) {
            Ok(entry) => catalog.push(entry),
            Err(_) => continue,
        }
    }
    Ok(catalog)
}

/// 词缀权重：单位 + 关键词 + 条件触发。
///
/// - 条件触发（`conditional` 或目录 `affixType != normal`）→ 0，单独列出；
/// - `percent` 且含进攻关键词 → 1.0；冷却/资源/移速等 → 0.3；其它 percent → 0.5；
/// - `flat`（护甲/生命等）→ 0.02；
/// - 其它单位按 1.0。
pub fn affix_weight(unit: &str, name: &str, conditional: bool) -> f64 {
    if conditional {
        return 0.0;
    }
    let offensive = [
        "暴击", "爆伤", "易伤", "技能", "攻速", "伤害", "元素", "精通", "压制", "穿透",
    ];
    let utility = ["冷却", "资源", "移速", "防御", "护甲", "生命", "抗性", "幸运"];
    match unit {
        "percent" => {
            if offensive.iter().any(|keyword| name.contains(keyword)) {
                1.0
            } else if utility.iter().any(|keyword| name.contains(keyword)) {
                0.3
            } else {
                0.5
            }
        }
        "flat" => 0.02,
        _ => 1.0,
    }
}

/// 目录中的条件类词缀类型（只有这些才不计入总分；`transmute`/`unclassified` 只是来源分类）。
pub fn is_conditional_type(affix_type: &str) -> bool {
    matches!(
        affix_type.trim().to_ascii_lowercase().as_str(),
        "conditional" | "condition" | "trigger" | "proc"
    )
}

fn resolve(catalog: &[CatalogAffix], affix: &InputAffix) -> (String, String, bool) {
    let found = catalog.iter().find(|entry| {
        (!affix.id.is_empty() && entry.id == affix.id)
            || (!affix.name.is_empty() && entry.name == affix.name)
    });
    let unit = if !affix.unit.is_empty() {
        affix.unit.clone()
    } else {
        found
            .map(|entry| entry.unit.clone())
            .filter(|unit| !unit.is_empty())
            .unwrap_or_else(|| "flat".to_owned())
    };
    let name = if !affix.name.is_empty() {
        affix.name.clone()
    } else {
        found.map(|entry| entry.name.clone()).unwrap_or_default()
    };
    let conditional = affix.conditional
        || found
            .map(|entry| is_conditional_type(&entry.affix_type))
            .unwrap_or(false);
    (name, unit, conditional)
}

/// 计算单侧评分。
pub fn score(affixes: &[InputAffix], catalog: &[CatalogAffix]) -> ScoreDetail {
    let mut total = 0.0f64;
    let mut notes = Vec::new();
    let mut ignored = Vec::new();
    for affix in affixes {
        let (name, unit, conditional) = resolve(catalog, affix);
        let weight = affix_weight(&unit, &name, conditional);
        if weight <= f64::EPSILON {
            ignored.push(json!({ "name": affix.label(), "value": affix.value, "reason": "条件/非普通词条，未计入总分" }));
            notes.push(format!("{} 为条件触发性，单独参考（未计入）", affix.label()));
            continue;
        }
        total += affix.value * weight;
    }
    ScoreDetail {
        score: (total * 1000.0).round() / 1000.0,
        notes,
        ignored_conditional: ignored,
    }
}

/// 比较换装前后。
pub fn compare(
    before: &[InputAffix],
    after: &[InputAffix],
    catalog: &[CatalogAffix],
) -> CompareOutcome {
    let before_detail = score(before, catalog);
    let after_detail = score(after, catalog);
    let delta_percent = if before_detail.score.abs() <= f64::EPSILON {
        if after_detail.score > 0.0 {
            100.0
        } else {
            0.0
        }
    } else {
        ((after_detail.score - before_detail.score) / before_detail.score * 100.0 * 10.0).round()
            / 10.0
    };
    let verdict = if delta_percent >= 10.0 {
        "明显提升"
    } else if delta_percent > 0.0 {
        "小幅提升"
    } else if delta_percent <= -10.0 {
        "明显下降"
    } else if delta_percent < 0.0 {
        "小幅下降"
    } else {
        "持平"
    }
    .to_owned();
    let mut notes = before_detail.notes;
    notes.extend(after_detail.notes);
    let mut ignored = before_detail.ignored_conditional;
    ignored.extend(after_detail.ignored_conditional);
    CompareOutcome {
        before_score: before_detail.score,
        after_score: after_detail.score,
        delta_percent,
        verdict,
        notes,
        ignored_conditional: ignored,
    }
}

/// 历史文件路径。
pub fn history_path(dir: &Path) -> PathBuf {
    dir.join("history.json")
}

/// 追加历史（最多 50 条，原子写）。
pub fn append_history(dir: &Path, entry: Value) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|error| format!("创建历史目录失败：{error}"))?;
    let path = history_path(dir);
    let mut items: Vec<Value> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    items.push(entry);
    if items.len() > 50 {
        let keep = items.len() - 50;
        items.drain(0..keep);
    }
    let temp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(&items)
        .map_err(|error| format!("序列化历史失败：{error}"))?;
    std::fs::write(&temp, text).map_err(|error| format!("写历史失败：{error}"))?;
    std::fs::rename(&temp, &path).map_err(|error| {
        let _ = std::fs::remove_file(&temp);
        format!("替换历史失败：{error}")
    })?;
    Ok(path)
}

/// 读取历史（最新在前）。
pub fn load_history(dir: &Path) -> Vec<Value> {
    let mut items: Vec<Value> = std::fs::read_to_string(history_path(dir))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    items.reverse();
    items
}

/// 清空历史。
pub fn clear_history(dir: &Path) -> Result<(), String> {
    std::fs::remove_file(history_path(dir)).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                String::new()
            } else {
                format!("清空历史失败：{error}")
            }
        })
}

/// 历史目录：`<repo>/data/damage`。
pub fn store_dir() -> PathBuf {
    crate::state::root_dir().join("data").join("damage")
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_millis() as u64)
        .unwrap_or(0)
}

fn parse_affixes(value: Option<&Value>) -> Result<Vec<InputAffix>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let Some(items) = value.as_array() else {
        return Err("before/after 必须是词缀数组".to_owned());
    };
    if items.len() > 32 {
        return Err("单侧词缀最多 32 条".to_owned());
    }
    let mut affixes = Vec::with_capacity(items.len());
    for item in items {
        let affix: InputAffix = serde_json::from_value(item.clone())
            .map_err(|error| format!("词缀格式错误：{error}"))?;
        if affix.value.abs() > 1_000_000.0 {
            return Err("词缀数值超出允许范围".to_owned());
        }
        affixes.push(affix);
    }
    Ok(affixes)
}

/// `POST /api/damage/compare`
pub fn compare_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let before = match parse_affixes(value.get("before")) {
        Ok(affixes) => affixes,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let after = match parse_affixes(value.get("after")) {
        Ok(affixes) => affixes,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    if before.is_empty() && after.is_empty() {
        return json!({ "ok": false, "error": "before/after 至少一侧需要词缀" });
    }
    let root = crate::state::root_dir();
    let catalog = load_catalog(&root).unwrap_or_default();
    let outcome = compare(&before, &after, &catalog);
    let label = value
        .get("label")
        .and_then(|item| item.as_str())
        .unwrap_or("手动对比")
        .chars()
        .take(60)
        .collect::<String>();
    let damage_type = value
        .get("damageType")
        .and_then(|item| item.as_str())
        .unwrap_or("物理");
    let hud_shown = value
        .get("hud")
        .and_then(|item| item.as_bool())
        .unwrap_or(false);
    if hud_shown {
        let ignored: Vec<String> = outcome
            .ignored_conditional
            .iter()
            .filter_map(|item| item.get("name").and_then(|name| name.as_str()).map(str::to_owned))
            .collect();
        let _ = crate::damage_hud::show(
            &outcome.verdict,
            outcome.before_score,
            outcome.after_score,
            outcome.delta_percent,
            &ignored,
        );
    }
    let entry = json!({
        "atMs": now_ms(),
        "label": label,
        "damageType": damage_type,
        "beforeScore": outcome.before_score,
        "afterScore": outcome.after_score,
        "deltaPercent": outcome.delta_percent,
        "verdict": outcome.verdict,
    });
    let _ = append_history(&store_dir(), entry.clone());
    json!({
        "ok": true,
        "beforeScore": outcome.before_score,
        "afterScore": outcome.after_score,
        "deltaPercent": outcome.delta_percent,
        "verdict": outcome.verdict,
        "notes": outcome.notes,
        "ignoredConditional": outcome.ignored_conditional,
        "historyEntry": entry,
    })
}

/// `GET /api/damage/catalog?query=`
pub fn catalog_handler(request: &crate::Request) -> Value {
    let query = request
        .param("query")
        .unwrap_or("")
        .trim()
        .to_lowercase();
    let root = crate::state::root_dir();
    match load_catalog(&root) {
        Ok(catalog) => {
            let filtered: Vec<Value> = catalog
                .iter()
                .filter(|entry| {
                    query.is_empty()
                        || entry.name.to_lowercase().contains(&query)
                        || entry.id.to_lowercase().contains(&query)
                })
                .take(200)
                .map(|entry| {
                    json!({
                        "id": entry.id,
                        "name": entry.name,
                        "unit": entry.unit,
                        "affixType": entry.affix_type,
                        "confidence": entry.confidence,
                    })
                })
                .collect();
            json!({ "ok": true, "count": filtered.len(), "affixes": filtered })
        }
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

/// `GET /api/damage/history`
pub fn history_handler(_request: &crate::Request) -> Value {
    json!({ "ok": true, "history": load_history(&store_dir()) })
}

/// `POST /api/damage/clear`
pub fn clear_handler(_request: &crate::Request) -> Value {
    match clear_history(&store_dir()) {
        Ok(()) => json!({ "ok": true, "cleared": true }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        affix_weight, append_history, clear_history, compare, load_history, score, CatalogAffix,
        InputAffix,
    };

    fn affix(name: &str, value: f64, unit: &str) -> InputAffix {
        InputAffix {
            id: String::new(),
            name: name.to_owned(),
            value,
            unit: unit.to_owned(),
            conditional: false,
        }
    }

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("anhei-damage-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn weights_follow_unit_and_keywords() {
        assert_eq!(affix_weight("percent", "暴击伤害", false), 1.0);
        assert_eq!(affix_weight("percent", "冷却时间缩减", false), 0.3);
        assert_eq!(affix_weight("percent", "其它百分比", false), 0.5);
        assert_eq!(affix_weight("flat", "护甲值", false), 0.02);
        assert_eq!(affix_weight("percent", "暴击伤害", true), 0.0);
    }

    #[test]
    fn conditional_affixes_are_listed_but_not_scored() {
        let mut conditional = affix("条件增伤", 50.0, "percent");
        conditional.conditional = true;
        let detail = score(&[affix("暴击伤害", 10.0, "percent"), conditional], &[]);
        assert_eq!(detail.score, 10.0);
        assert_eq!(detail.ignored_conditional.len(), 1);
        assert!(detail.notes.join(" ").contains("单独参考"));
    }

    #[test]
    fn compare_reports_upgrade_downgrade_and_flat() {
        let catalog: Vec<CatalogAffix> = Vec::new();
        let upgrade = compare(&[affix("暴击伤害", 10.0, "percent")], &[affix("暴击伤害", 12.0, "percent")], &catalog);
        assert_eq!(upgrade.verdict, "明显提升");
        assert!((upgrade.delta_percent - 20.0).abs() < 0.01);
        let downgrade = compare(&[affix("暴击伤害", 20.0, "percent")], &[affix("暴击伤害", 10.0, "percent")], &catalog);
        assert_eq!(downgrade.verdict, "明显下降");
        let flat = compare(&[affix("暴击伤害", 10.0, "percent")], &[affix("暴击伤害", 10.0, "percent")], &catalog);
        assert_eq!(flat.verdict, "持平");
        assert_eq!(flat.delta_percent, 0.0);
    }

    #[test]
    fn only_explicit_conditional_types_are_ignored() {
        assert!(super::is_conditional_type("conditional"));
        assert!(super::is_conditional_type("Trigger"));
        assert!(!super::is_conditional_type("transmute"));
        assert!(!super::is_conditional_type("unclassified"));
        assert!(!super::is_conditional_type("normal"));
    }

    #[test]
    fn catalog_resolves_unit_for_missing_input_unit() {
        let catalog = vec![CatalogAffix {
            id: "affix.test".to_owned(),
            name: "测试词缀".to_owned(),
            unit: "percent".to_owned(),
            min_value: 0.0,
            max_value: 100.0,
            affix_type: "normal".to_owned(),
            confidence: "verified".to_owned(),
        }];
        let input = InputAffix {
            id: "affix.test".to_owned(),
            name: String::new(),
            value: 10.0,
            unit: String::new(),
            conditional: false,
        };
        let detail = score(&[input], &catalog);
        assert_eq!(detail.score, 5.0);
    }

    #[test]
    fn history_is_appended_newest_first_and_pruned() {
        let dir = temp_dir("history");
        for index in 0..55 {
            append_history(&dir, serde_json::json!({ "index": index })).expect("append");
        }
        let history = load_history(&dir);
        assert_eq!(history.len(), 50);
        assert_eq!(history[0]["index"], 54);
        assert_eq!(history[49]["index"], 5);
        clear_history(&dir).expect("clear");
        assert!(load_history(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
