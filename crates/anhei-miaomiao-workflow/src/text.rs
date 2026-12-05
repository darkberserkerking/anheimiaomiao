//! 文本能力：模板拼接（复刻原版 1.6.2「文本模板」）与提取第一段数字
//! （复刻 1.6.8「文本转数字」：忽略千分位逗号、支持负号与小数）。
//!
//! 纯函数，便于单测。

use serde_json::{Map, Value};

/// 用 `{name}` 占位符渲染模板。
///
/// - 值存在：字符串原样，其它类型用 JSON 紧凑形式；
/// - 值不存在：保留原占位符（宁可露出 `{x}` 也不静默吞掉，便于发现漏传变量）。
pub fn render_template(template: &str, variables: &Map<String, Value>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut chars = template.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '{' {
            out.push(ch);
            continue;
        }
        let mut name = String::new();
        let mut closed = false;
        for next in chars.by_ref() {
            if next == '}' {
                closed = true;
                break;
            }
            name.push(next);
        }
        let valid = closed
            && !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !valid {
            out.push('{');
            out.push_str(&name);
            if closed {
                out.push('}');
            }
            continue;
        }
        match variables.get(&name) {
            Some(Value::String(text)) => out.push_str(text),
            Some(value) => out.push_str(&value.to_string()),
            None => {
                out.push('{');
                out.push_str(&name);
                out.push('}');
            }
        }
    }
    out
}

/// 提取文本里的第一段数字（忽略千分位逗号，支持负号与小数）。
pub fn extract_first_number(text: &str) -> Option<f64> {
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        let start = index;
        let mut end = index;
        if chars[index] == '-' {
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
            return Some(value);
        }
        index = end.max(start + 1);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{extract_first_number, render_template};
    use serde_json::{json, Map, Value};

    fn vars(pairs: &[(&str, Value)]) -> Map<String, Value> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect()
    }

    #[test]
    fn renders_strings_numbers_and_missing_placeholders() {
        let variables = vars(&[("a", json!("冰霜")), ("b", json!(2)), ("t", json!("抗性"))]);
        assert_eq!(render_template("{a} {b} {t} +15%", &variables), "冰霜 2 抗性 +15%");
        assert_eq!(render_template("{missing}", &variables), "{missing}");
        assert_eq!(render_template("{} {a", &variables), "{} {a");
        assert_eq!(render_template("普通文本", &variables), "普通文本");
    }

    #[test]
    fn extracts_plain_integer() {
        assert_eq!(extract_first_number("背包数量：123 件"), Some(123.0));
    }

    #[test]
    fn extracts_thousand_separators_as_one_number() {
        assert_eq!(extract_first_number("一共 1,234 件"), Some(1234.0));
        assert_eq!(extract_first_number("金额 12,345,678"), Some(12_345_678.0));
    }

    #[test]
    fn extracts_negative_and_decimal() {
        assert_eq!(extract_first_number("抗性 -20%"), Some(-20.0));
        assert_eq!(extract_first_number("暴击伤害 +12.5%"), Some(12.5));
        assert_eq!(extract_first_number("第一段 7 第二段 9"), Some(7.0));
    }

    #[test]
    fn returns_none_without_digits() {
        assert_eq!(extract_first_number("没有数字"), None);
        assert_eq!(extract_first_number(""), None);
        assert_eq!(extract_first_number("- 号不是数字"), None);
    }
}
