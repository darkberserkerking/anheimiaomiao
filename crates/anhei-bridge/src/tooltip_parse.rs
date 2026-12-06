//! 装备 tooltip OCR 解析（P2 打磨）：从 OCR 文本提取词条名/数值/单位/条件触发标记。
//!
//! 纯解析器可在任意平台单测；桥接口可对当前截图区域做 OCR 后解析，或直接解析传入文本。

use crate::damage_compare_api::CatalogAffix;
use serde_json::{json, Value};

/// 词条单位。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AffixUnit {
    Percent,
    Flat,
}

impl AffixUnit {
    pub fn id(self) -> &'static str {
        match self {
            Self::Percent => "percent",
            Self::Flat => "flat",
        }
    }
}

/// 解析出的词条。
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedAffix {
    pub name: String,
    pub value: f64,
    pub unit: AffixUnit,
    pub conditional: bool,
}

const CONDITIONAL_KEYWORDS: [&str; 7] = ["持续", "触发", "条件", "低于", "高于", "每", "当"];

fn is_conditional(line: &str, catalog: &[CatalogAffix]) -> bool {
    if CONDITIONAL_KEYWORDS
        .iter()
        .any(|keyword| line.contains(keyword))
    {
        return true;
    }
    catalog.iter().any(|entry| {
        line.contains(&entry.name)
            && matches!(
                entry.affix_type.trim().to_ascii_lowercase().as_str(),
                "conditional" | "condition" | "trigger" | "proc"
            )
    })
}

/// 提取文本中第一个数字（支持千分位逗号、正负号、小数）。
pub fn first_number(text: &str) -> Option<(f64, usize, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        let start = index;
        let mut end = index;
        if chars[index] == '-' || chars[index] == '+' {
            if index + 1 >= chars.len() || !chars[index + 1].is_ascii_digit() {
                index += 1;
                continue;
            }
            end = index + 1;
        } else if !chars[index].is_ascii_digit() {
            index += 1;
            continue;
        }
        let mut has_dot = false;
        while end < chars.len() {
            let ch = chars[end];
            if ch.is_ascii_digit() || ch == ',' {
                end += 1;
            } else if ch == '.' && !has_dot {
                has_dot = true;
                end += 1;
            } else {
                break;
            }
        }
        let raw: String = chars[start..end].iter().filter(|ch| **ch != ',').collect();
        if let Ok(value) = raw.parse::<f64>() {
            return Some((value, start, end));
        }
        index = end.max(start + 1);
    }
    None
}

/// 从指定字符位置之后找第一个数字。
fn first_number_after(text: &str, char_start: usize) -> Option<f64> {
    let chars: Vec<char> = text.chars().collect();
    if char_start >= chars.len() {
        return None;
    }
    let tail: String = chars[char_start..].iter().collect();
    first_number(&tail).map(|(value, _, _)| value)
}

/// 解析 tooltip 文本为词条列表。
pub fn parse_tooltip(text: &str, catalog: &[CatalogAffix]) -> Vec<ParsedAffix> {
    let mut affixes = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((value, _, _)) = first_number(line) else {
            continue;
        };
        let mut names: Vec<&CatalogAffix> = catalog
            .iter()
            .filter(|entry| !entry.name.is_empty() && line.contains(&entry.name))
            .collect();
        names.sort_by_key(|entry| std::cmp::Reverse(entry.name.chars().count()));
        let (name, value, unit, conditional) = if let Some(entry) = names.first() {
            let unit = if entry.unit == "percent" || line.contains('%') {
                AffixUnit::Percent
            } else {
                AffixUnit::Flat
            };
            let name_char_index = line
                .find(&entry.name)
                .map(|byte_index| line[..byte_index].chars().count())
                .unwrap_or(0);
            let value = first_number_after(line, name_char_index + entry.name.chars().count())
                .unwrap_or(value);
            (
                entry.name.clone(),
                value,
                unit,
                is_conditional(line, catalog) || {
                    matches!(
                        entry.affix_type.trim().to_ascii_lowercase().as_str(),
                        "conditional" | "condition" | "trigger" | "proc"
                    )
                },
            )
        } else {
            // 回退：取数字前的文本作为名称（去掉常见分隔符）。
            let number_start = first_number(line).map(|(_, start, _)| start).unwrap_or(0);
            let prefix: String = line.chars().take(number_start).collect();
            let trimmed = prefix
                .trim_matches(|ch: char| {
                    ch.is_whitespace() || ch == ':' || ch == '：' || ch == '+' || ch == '-'
                })
                .to_owned();
            if trimmed.is_empty() || trimmed.chars().count() > 24 {
                continue;
            }
            let unit = if line.contains('%') {
                AffixUnit::Percent
            } else {
                AffixUnit::Flat
            };
            (trimmed, value, unit, is_conditional(line, catalog))
        };
        affixes.push(ParsedAffix {
            name,
            value,
            unit,
            conditional,
        });
    }
    affixes
}

/// `POST /api/damage/parse-tooltip` `{text?, region?, engine?}`
pub fn parse_tooltip_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let root = crate::state::root_dir();
    let catalog = crate::damage_compare_api::load_catalog(&root).unwrap_or_default();
    let supplied = value
        .get("text")
        .and_then(|item| item.as_str())
        .map(str::to_owned);
    let (text, source) = match supplied {
        Some(text) => (text, "text"),
        None => {
            let frame = match crate::capture_frame() {
                Ok(frame) => frame,
                Err(error) => return json!({ "ok": false, "error": error }),
            };
            let region = value.get("region").map(|item| {
                anhei_miaomiao_vision::Region {
                    x: item.get("x").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
                    y: item.get("y").and_then(|y| y.as_u64()).unwrap_or(0) as u32,
                    width: item.get("width").and_then(|w| w.as_u64()).unwrap_or(frame.width as u64) as u32,
                    height: item.get("height").and_then(|h| h.as_u64()).unwrap_or(frame.height as u64) as u32,
                }
            });
            let engine = value
                .get("engine")
                .and_then(|item| item.as_str())
                .unwrap_or("auto");
            match crate::ocr::recognize(&root, &frame, region, "zh-cn", engine) {
                Ok(result) => {
                    let text = result
                        .get("text")
                        .and_then(|item| item.as_str())
                        .unwrap_or("")
                        .to_owned();
                    (text, "ocr")
                }
                Err(error) => return json!({ "ok": false, "error": format!("OCR 失败：{error}") }),
            }
        }
    };
    let affixes = parse_tooltip(&text, &catalog);
    let items: Vec<Value> = affixes
        .iter()
        .map(|affix| {
            json!({
                "name": affix.name,
                "value": affix.value,
                "unit": affix.unit.id(),
                "conditional": affix.conditional,
            })
        })
        .collect();
    json!({ "ok": true, "source": source, "text": text, "count": items.len(), "affixes": items })
}

#[cfg(test)]
mod tests {
    use super::{first_number, parse_tooltip, AffixUnit};
    use crate::damage_compare_api::CatalogAffix;

    fn catalog() -> Vec<CatalogAffix> {
        vec![
            CatalogAffix {
                id: "affix.crit_damage".to_owned(),
                name: "暴击伤害".to_owned(),
                unit: "percent".to_owned(),
                min_value: 0.0,
                max_value: 100.0,
                affix_type: "unclassified".to_owned(),
                confidence: "unverified".to_owned(),
            },
            CatalogAffix {
                id: "affix.armor".to_owned(),
                name: "护甲值".to_owned(),
                unit: "flat".to_owned(),
                min_value: 0.0,
                max_value: 2000.0,
                affix_type: "normal".to_owned(),
                confidence: "verified".to_owned(),
            },
            CatalogAffix {
                id: "affix.cooldown".to_owned(),
                name: "冷却时间缩减".to_owned(),
                unit: "percent".to_owned(),
                min_value: 0.0,
                max_value: 20.0,
                affix_type: "normal".to_owned(),
                confidence: "verified".to_owned(),
            },
        ]
    }

    #[test]
    fn extracts_number_with_separators_and_signs() {
        assert_eq!(first_number("+12.5%"), Some((12.5, 0, 5)));
        assert_eq!(first_number("1,234 点"), Some((1234.0, 0, 5)));
        assert_eq!(first_number("抗性 -20%"), Some((-20.0, 3, 6)));
        assert!(first_number("没有数字").is_none());
    }

    #[test]
    fn parses_percent_affix_from_catalog() {
        let affixes = parse_tooltip("暴击伤害 +12.5%", &catalog());
        assert_eq!(affixes.len(), 1);
        assert_eq!(affixes[0].name, "暴击伤害");
        assert_eq!(affixes[0].value, 12.5);
        assert_eq!(affixes[0].unit, AffixUnit::Percent);
        assert!(!affixes[0].conditional);
    }

    #[test]
    fn parses_flat_affix_with_thousand_separator() {
        let affixes = parse_tooltip("护甲值 1,234", &catalog());
        assert_eq!(affixes[0].name, "护甲值");
        assert_eq!(affixes[0].value, 1234.0);
        assert_eq!(affixes[0].unit, AffixUnit::Flat);
    }

    #[test]
    fn conditional_lines_are_flagged() {
        let catalog = catalog();
        let affixes = parse_tooltip("持续 6 秒内暴击伤害提高 15%", &catalog);
        assert_eq!(affixes.len(), 1);
        assert!(affixes[0].conditional);
        assert_eq!(affixes[0].value, 15.0);
    }

    #[test]
    fn falls_back_to_prefix_name() {
        let affixes = parse_tooltip("力量 +45\n敏捷 12%", &catalog());
        assert_eq!(affixes.len(), 2);
        assert_eq!(affixes[0].name, "力量");
        assert_eq!(affixes[0].unit, AffixUnit::Flat);
        assert_eq!(affixes[1].name, "敏捷");
        assert_eq!(affixes[1].unit, AffixUnit::Percent);
    }

    #[test]
    fn ignores_lines_without_numbers_or_names() {
        assert!(parse_tooltip("传说\n神符\n没有数值", &catalog()).is_empty());
        assert!(parse_tooltip("", &catalog()).is_empty());
    }
}
