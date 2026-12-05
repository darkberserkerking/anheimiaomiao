//! 「等待」节点的判定逻辑（复刻原版 0.9.3/1.0.1「等待文字/图片/颜色」与 1.7.0「等待出现/消失」）。
//!
//! 纯函数：只看一次采样结果 `found` 与等待模式，决定是否达成；关键词匹配规则也在这里，
//! 便于单测。HTTP 层负责按间隔抓屏/识别/取色直到超时。

/// 等待模式：等待出现 / 等待消失。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitMode {
    Appear,
    Disappear,
}

impl WaitMode {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "" | "appear" | "present" | "出现" => Ok(WaitMode::Appear),
            "disappear" | "absent" | "消失" => Ok(WaitMode::Disappear),
            other => Err(format!("mode 只支持 appear/disappear，收到 {other}")),
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            WaitMode::Appear => "appear",
            WaitMode::Disappear => "disappear",
        }
    }
}

/// 本次采样是否达成等待条件：出现模式要求 found，消失模式要求 !found。
pub fn condition_met(mode: WaitMode, found: bool) -> bool {
    match mode {
        WaitMode::Appear => found,
        WaitMode::Disappear => !found,
    }
}

/// 单个关键词匹配：`=` 前缀表示全等，否则按子串包含（对应原版「完全匹配」）。
pub fn keyword_matches(text: &str, keyword: &str) -> bool {
    let keyword = keyword.trim();
    if keyword.is_empty() {
        return false;
    }
    match keyword.strip_prefix('=') {
        Some(exact) => text.trim() == exact.trim(),
        None => text.contains(keyword),
    }
}

/// 任一关键词命中则返回命中的关键词（原版多关键词「任一出现即达成」）。
pub fn first_keyword_hit<'a, I>(texts: I, keywords: &[String]) -> Option<String>
where
    I: IntoIterator<Item = &'a str>,
{
    let texts: Vec<&str> = texts.into_iter().collect();
    for keyword in keywords {
        if texts
            .iter()
            .any(|text| keyword_matches(text, keyword))
        {
            return Some(keyword.clone());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{condition_met, first_keyword_hit, keyword_matches, WaitMode};

    #[test]
    fn mode_parses_and_rejects() {
        assert_eq!(WaitMode::parse("").expect("default").id(), "appear");
        assert_eq!(WaitMode::parse("disappear").expect("mode").id(), "disappear");
        assert!(WaitMode::parse("teleport").is_err());
    }

    #[test]
    fn condition_met_follows_mode() {
        assert!(condition_met(WaitMode::Appear, true));
        assert!(!condition_met(WaitMode::Appear, false));
        assert!(condition_met(WaitMode::Disappear, false));
        assert!(!condition_met(WaitMode::Disappear, true));
    }

    #[test]
    fn keyword_contains_and_exact() {
        assert!(keyword_matches("暴击伤害 +20%", "暴击"));
        assert!(keyword_matches("暴击伤害 +20%", "=暴击伤害 +20%"));
        assert!(!keyword_matches("暴击伤害 +20%", "=暴击"));
        assert!(!keyword_matches("任意文字", "  "));
    }

    #[test]
    fn any_keyword_returns_first_match() {
        let keywords = vec!["冰霜".to_owned(), "抗性".to_owned()];
        let texts = ["冰霜抗性 +15%"];
        assert_eq!(
            first_keyword_hit(texts, &keywords),
            Some("冰霜".to_owned())
        );
        assert_eq!(first_keyword_hit(["火球"], &keywords), None);
    }
}
