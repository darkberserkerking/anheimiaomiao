//! 离线数据校验：版本号与必需字段的非空检查。

/// 支持的 schema 版本。
pub const SUPPORTED_SCHEMA_VERSION: u32 = 1;

/// 校验失败原因。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidateError {
    /// 版本号不匹配。
    SchemaVersion { found: u32, expected: u32 },
    /// 必需字段为空。
    EmptyField(&'static str),
}

impl std::fmt::Display for ValidateError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ValidateError::SchemaVersion { found, expected } => {
                write!(formatter, "schemaVersion 不匹配：期望 {expected}，实际 {found}")
            }
            ValidateError::EmptyField(field) => write!(formatter, "必需字段为空：{field}"),
        }
    }
}

impl std::error::Error for ValidateError {}

/// 校验版本号。
pub fn check_version(found: u32) -> Result<(), ValidateError> {
    if found == SUPPORTED_SCHEMA_VERSION {
        Ok(())
    } else {
        Err(ValidateError::SchemaVersion {
            found,
            expected: SUPPORTED_SCHEMA_VERSION,
        })
    }
}

/// 校验集合非空。
pub fn require_non_empty(len: usize, field: &'static str) -> Result<(), ValidateError> {
    if len == 0 {
        Err(ValidateError::EmptyField(field))
    } else {
        Ok(())
    }
}

/// 一次性校验版本与若干必需集合。
pub fn validate_pack(schema_version: u32, fields: &[(&'static str, usize)]) -> Vec<ValidateError> {
    let mut errors = Vec::new();
    if let Err(error) = check_version(schema_version) {
        errors.push(error);
    }
    for (name, len) in fields {
        if let Err(error) = require_non_empty(*len, name) {
            errors.push(error);
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_version_passes() {
        assert!(check_version(1).is_ok());
    }

    #[test]
    fn mismatched_version_reports_expected_and_found() {
        let error = check_version(9).expect_err("should fail");
        assert_eq!(
            error,
            ValidateError::SchemaVersion {
                found: 9,
                expected: 1
            }
        );
        assert!(error.to_string().contains("期望 1"));
    }

    #[test]
    fn empty_field_is_rejected() {
        let error = require_non_empty(0, "names").expect_err("should fail");
        assert_eq!(error, ValidateError::EmptyField("names"));
    }

    #[test]
    fn non_empty_field_passes() {
        assert!(require_non_empty(1762, "names").is_ok());
    }

    #[test]
    fn validate_pack_collects_all_errors() {
        let errors = validate_pack(2, &[("names", 0), ("pois", 3)]);
        assert_eq!(errors.len(), 2);
    }
}
