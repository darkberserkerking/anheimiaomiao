//! 紧凑标签坐标系 `A + B + C + [D] + E`。
//!
//! A 架构层、B 功能域、C 重要性（9→1）、D 可选轴（仅当 Meta 声明字典时可用）、
//! E 规模（L>400 / M 200-400 / S 100-200 / T<100）。点分写法仅为读取兼容。

use std::collections::BTreeSet;
use std::fmt;

/// S 字段的字符配额，按重要性档位收敛信息密度。
pub const S_QUOTA_HIGH: usize = 600;
/// 中高重要性配额。
pub const S_QUOTA_MID: usize = 200;
/// 低重要性配额。
pub const S_QUOTA_LOW: usize = 50;

/// 标签解析或校验失败。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagError {
    /// 结构不符合 `A+B+C+[D]+E`。
    Format(String),
    /// 架构层字母不在当前 Meta 字典中。
    UnknownLayer(char),
    /// 功能域字母不在当前 Meta 字典中。
    UnknownModule(char),
    /// 规模字母不在当前 Meta 字典中。
    UnknownScale(char),
    /// 使用了未声明的 D 轴。
    UndeclaredAxis(char),
}

impl fmt::Display for TagError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(text) => write!(formatter, "标签结构非法: {text}"),
            Self::UnknownLayer(value) => write!(formatter, "未声明的架构层: {value}"),
            Self::UnknownModule(value) => write!(formatter, "未声明的功能域: {value}"),
            Self::UnknownScale(value) => write!(formatter, "未声明的规模: {value}"),
            Self::UndeclaredAxis(value) => write!(formatter, "未声明的扩展轴: {value}"),
        }
    }
}

impl std::error::Error for TagError {}

/// 单个对象的紧凑标签。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tag {
    pub layer: char,
    pub module: char,
    pub importance: u8,
    pub axis: Option<char>,
    pub scale: char,
}

impl Tag {
    /// 解析紧凑或点分标签。
    pub fn parse(text: &str) -> Result<Self, TagError> {
        let compact: String = text.chars().filter(|value| *value != '.').collect();
        let chars: Vec<char> = compact.chars().collect();
        if !(4..=5).contains(&chars.len()) {
            return Err(TagError::Format(text.to_owned()));
        }
        if !chars[0].is_ascii_uppercase() || !chars[1].is_ascii_uppercase() {
            return Err(TagError::Format(text.to_owned()));
        }
        let importance = chars[2]
            .to_digit(10)
            .filter(|value| (1..=9).contains(value))
            .ok_or_else(|| TagError::Format(text.to_owned()))? as u8;
        let scale = *chars.last().expect("non-empty");
        if !matches!(scale, 'L' | 'M' | 'S' | 'T') {
            return Err(TagError::Format(text.to_owned()));
        }
        let axis = if chars.len() == 5 {
            let value = chars[3];
            if !value.is_ascii_uppercase() || matches!(value, 'L' | 'M' | 'S' | 'T') {
                return Err(TagError::Format(text.to_owned()));
            }
            Some(value)
        } else {
            None
        };
        Ok(Self {
            layer: chars[0],
            module: chars[1],
            importance,
            axis,
            scale,
        })
    }

    /// 渲染为紧凑标签。
    pub fn render(&self) -> String {
        let mut text = String::with_capacity(5);
        text.push(self.layer);
        text.push(self.module);
        text.push(char::from_digit(u32::from(self.importance), 10).expect("digit"));
        if let Some(axis) = self.axis {
            text.push(axis);
        }
        text.push(self.scale);
        text
    }

    /// 该标签下 S 字段允许的最大字符数。
    pub fn s_quota(&self) -> usize {
        s_quota(self.importance)
    }

    /// 校验标签是否落在当前 Meta 字典内。
    pub fn validate(&self, dictionary: &TagDictionary) -> Result<(), TagError> {
        if !dictionary.layers.contains(&self.layer) {
            return Err(TagError::UnknownLayer(self.layer));
        }
        if !dictionary.modules.contains(&self.module) {
            return Err(TagError::UnknownModule(self.module));
        }
        if !dictionary.scales.contains(&self.scale) {
            return Err(TagError::UnknownScale(self.scale));
        }
        if let Some(axis) = self.axis {
            if !dictionary.axis_declared {
                return Err(TagError::UndeclaredAxis(axis));
            }
        }
        Ok(())
    }
}

/// 重要性档位到 S 字符配额的映射。
pub fn s_quota(importance: u8) -> usize {
    match importance {
        8..=9 => S_QUOTA_HIGH,
        4..=7 => S_QUOTA_MID,
        _ => S_QUOTA_LOW,
    }
}

/// Meta 卷声明的标签字典。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TagDictionary {
    pub layers: BTreeSet<char>,
    pub modules: BTreeSet<char>,
    pub scales: BTreeSet<char>,
    /// 是否显式声明了 D 轴字典；未声明时禁止使用 D。
    pub axis_declared: bool,
}

impl TagDictionary {
    /// 是否已解析出可用字典。
    pub fn is_usable(&self) -> bool {
        !self.layers.is_empty() && !self.modules.is_empty() && !self.scales.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::{s_quota, Tag, TagDictionary, TagError};
    use std::collections::BTreeSet;

    fn dictionary() -> TagDictionary {
        TagDictionary {
            layers: "CEADKMPIRLFOSTXZ".chars().collect(),
            modules: "GUBDINMSCORPWAHLVEQZ".chars().collect(),
            scales: "LMST".chars().collect(),
            axis_declared: false,
        }
    }

    #[test]
    fn parses_compact_tag() {
        let tag = Tag::parse("CG9L").expect("valid");
        assert_eq!(tag.layer, 'C');
        assert_eq!(tag.module, 'G');
        assert_eq!(tag.importance, 9);
        assert_eq!(tag.axis, None);
        assert_eq!(tag.scale, 'L');
        assert_eq!(tag.render(), "CG9L");
    }

    #[test]
    fn parses_dotted_legacy_form() {
        let tag = Tag::parse("C.G.7.S").expect("legacy dotted");
        assert_eq!(tag.render(), "CG7S");
    }

    #[test]
    fn rejects_broken_shapes() {
        for text in ["", "C", "CG", "CG0L", "CG9X", "cG9L", "CG99L", "CG9LT"] {
            assert!(Tag::parse(text).is_err(), "{text} should fail");
        }
    }

    #[test]
    fn validates_against_dictionary() {
        let dictionary = dictionary();
        assert!(Tag::parse("CG9L").expect("tag").validate(&dictionary).is_ok());
        assert_eq!(
            Tag::parse("QG9L").expect("tag").validate(&dictionary),
            Err(TagError::UnknownLayer('Q'))
        );
        assert_eq!(
            Tag::parse("CY9L").expect("tag").validate(&dictionary),
            Err(TagError::UnknownModule('Y'))
        );
        assert_eq!(
            Tag::parse("CG9XL").expect("tag").validate(&dictionary),
            Err(TagError::UndeclaredAxis('X'))
        );
    }

    #[test]
    fn quota_follows_importance_bands() {
        assert_eq!(s_quota(9), 600);
        assert_eq!(s_quota(8), 600);
        assert_eq!(s_quota(7), 200);
        assert_eq!(s_quota(4), 200);
        assert_eq!(s_quota(3), 50);
        assert_eq!(s_quota(1), 50);
    }

    #[test]
    fn declared_axis_is_allowed() {
        let mut dictionary = dictionary();
        dictionary.axis_declared = true;
        assert!(Tag::parse("CG9XL").expect("tag").validate(&dictionary).is_ok());
        assert!(dictionary.is_usable());
        assert!(!TagDictionary {
            layers: BTreeSet::new(),
            ..TagDictionary::default()
        }
        .is_usable());
    }
}
