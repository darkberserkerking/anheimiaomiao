//! JSON 按路径取值（复刻原版 1.7.0「JSON 解析」节点）：支持 `a.b[0].c` 形式，
//! 取不到值时返回"未解析"，而不是报错中断流程。

use serde_json::Value;

/// 值类型标签，供工作流按类型接线。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickedType {
    Text,
    Number,
    Boolean,
    Null,
    Object,
    Array,
}

impl PickedType {
    pub fn id(self) -> &'static str {
        match self {
            PickedType::Text => "text",
            PickedType::Number => "number",
            PickedType::Boolean => "bool",
            PickedType::Null => "null",
            PickedType::Object => "object",
            PickedType::Array => "array",
        }
    }
}

pub fn value_type(value: &Value) -> PickedType {
    match value {
        Value::String(_) => PickedType::Text,
        Value::Number(_) => PickedType::Number,
        Value::Bool(_) => PickedType::Boolean,
        Value::Null => PickedType::Null,
        Value::Object(_) => PickedType::Object,
        Value::Array(_) => PickedType::Array,
    }
}

/// 解析路径为段：对象键或数组下标。
#[derive(Debug, Clone, PartialEq)]
pub enum Segment {
    Key(String),
    Index(usize),
}

/// 把 `a.b[0].c` 解析成段列表；`$` 与空路径表示根。
pub fn parse_path(path: &str) -> Result<Vec<Segment>, String> {
    let path = path.trim();
    if path.is_empty() || path == "$" {
        return Ok(Vec::new());
    }
    let path = path.strip_prefix("$.").or_else(|| path.strip_prefix("$")).unwrap_or(path);
    let mut segments = Vec::new();
    let mut current = String::new();
    let mut chars = path.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '.' => {
                if !current.is_empty() {
                    segments.push(Segment::Key(std::mem::take(&mut current)));
                }
            }
            '[' => {
                if !current.is_empty() {
                    segments.push(Segment::Key(std::mem::take(&mut current)));
                }
                let mut digits = String::new();
                for next in chars.by_ref() {
                    if next == ']' {
                        break;
                    }
                    digits.push(next);
                }
                let index: usize = digits
                    .trim()
                    .parse()
                    .map_err(|_| format!("数组下标非法：{digits:?}"))?;
                segments.push(Segment::Index(index));
            }
            ']' => return Err("路径括号不匹配".to_owned()),
            other => current.push(other),
        }
    }
    if !current.is_empty() {
        segments.push(Segment::Key(current));
    }
    Ok(segments)
}

/// 按路径取值；取不到返回 None（对应"未解析"出口）。
pub fn pick<'a>(root: &'a Value, path: &str) -> Result<Option<&'a Value>, String> {
    let segments = parse_path(path)?;
    let mut current = root;
    for segment in segments {
        current = match segment {
            Segment::Key(key) => match current.get(&key) {
                Some(value) => value,
                None => return Ok(None),
            },
            Segment::Index(index) => match current.get(index) {
                Some(value) => value,
                None => return Ok(None),
            },
        };
    }
    Ok(Some(current))
}

#[cfg(test)]
mod tests {
    use super::{parse_path, pick, value_type, PickedType, Segment};
    use serde_json::json;

    fn sample() -> serde_json::Value {
        json!({
            "hit": true,
            "score": 0.93,
            "confidence": 0.88,
            "lines": [
                {"text": "暴击伤害", "x": 10, "centerX": 20},
                {"text": "抗性", "x": 30}
            ],
            "nested": {"a": {"b": [1, 2, 3]}},
            "empty": null
        })
    }

    #[test]
    fn parses_dot_and_index_paths() {
        assert_eq!(parse_path("a.b[0].c").expect("path"), vec![
            Segment::Key("a".to_owned()),
            Segment::Key("b".to_owned()),
            Segment::Index(0),
            Segment::Key("c".to_owned()),
        ]);
        assert!(parse_path("a[abc]").is_err());
        assert!(parse_path("a]").is_err());
        assert!(parse_path("$").expect("root").is_empty());
    }

    #[test]
    fn picks_nested_values() {
        let value = sample();
        let hit = pick(&value, "hit").expect("pick").expect("exists");
        assert_eq!(hit, &json!(true));
        let text = pick(&value, "lines[0].text").expect("pick").expect("exists");
        assert_eq!(text, &json!("暴击伤害"));
        let number = pick(&value, "nested.a.b[2]").expect("pick").expect("exists");
        assert_eq!(number, &json!(3));
    }

    #[test]
    fn missing_path_returns_none() {
        let value = sample();
        assert!(pick(&value, "missing").expect("pick").is_none());
        assert!(pick(&value, "lines[9].text").expect("pick").is_none());
        assert!(pick(&value, "lines[0].missing").expect("pick").is_none());
    }

    #[test]
    fn reports_value_types() {
        let value = sample();
        assert_eq!(value_type(pick(&value, "score").expect("pick").expect("exists")), PickedType::Number);
        assert_eq!(value_type(pick(&value, "lines").expect("pick").expect("exists")), PickedType::Array);
        assert_eq!(value_type(pick(&value, "nested").expect("pick").expect("exists")), PickedType::Object);
        assert_eq!(value_type(pick(&value, "empty").expect("pick").expect("exists")), PickedType::Null);
        assert_eq!(PickedType::Text.id(), "text");
    }
}
