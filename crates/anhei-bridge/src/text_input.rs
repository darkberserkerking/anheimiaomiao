//! 文本输入请求的校验与 UTF-16 码元换算（复刻原版 1.6.1「文本输入」的桥接层）。
//!
//! 纯函数：平台无关的校验/换算放在这里便于单测；真正发送在 `win::type_text`（SendInput Unicode）。

/// 单次输入的最大字符数。
pub const MAX_CHARS: usize = 1000;
/// 字符间隔上限（毫秒）。
pub const MAX_INTERVAL_MS: u64 = 500;

/// 文本转 UTF-16 码元（中文/英文/符号/表情都覆盖；代理对拆成两个码元）。
pub fn utf16_units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// 校验文本输入参数。
pub fn validate(text: &str, interval_ms: u64) -> Result<(), String> {
    if text.is_empty() {
        return Err("text 不能为空".to_owned());
    }
    if text.chars().count() > MAX_CHARS {
        return Err(format!("text 过长（上限 {MAX_CHARS} 字符）"));
    }
    if interval_ms > MAX_INTERVAL_MS {
        return Err(format!("intervalMs 上限 {MAX_INTERVAL_MS}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{utf16_units, validate, MAX_CHARS, MAX_INTERVAL_MS};

    #[test]
    fn utf16_units_cover_ascii_cjk_and_emoji() {
        assert_eq!(utf16_units("abc"), vec![97, 98, 99]);
        assert_eq!(utf16_units("中文"), vec![0x4E2D, 0x6587]);
        assert_eq!(utf16_units("😀").len(), 2);
        assert!(utf16_units("").is_empty());
    }

    #[test]
    fn validate_rejects_empty_long_and_slow_interval() {
        assert!(validate("a", 0).is_ok());
        assert!(validate("", 0).is_err());
        assert!(validate(&"a".repeat(MAX_CHARS + 1), 0).is_err());
        assert!(validate("a", MAX_INTERVAL_MS + 1).is_err());
        // 中文按字符计数，不按字节。
        assert!(validate(&"中".repeat(MAX_CHARS), 10).is_ok());
    }
}
