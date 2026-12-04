//! 本地规则引擎应用层：默认离线判定，BYOK 仅在显式配置且校验通过后启用。
//!
//! 本模块不引入任何网络依赖；`requires_network()` 用于给界面提示，
//! 默认模式下恒为 false。

use anhei_miaomiao_ai::{AiDecision, AiEngine, AiError, AiRequest, ByokConfig, ByokError, RuleEngine, RuleSet};

/// AI 运行模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiMode {
    /// 本地规则引擎（默认）。
    LocalRules,
    /// 用户自带的远端模型（BYOK，需显式开启并通过校验）。
    Byok,
}

impl AiMode {
    /// 模式标签，供界面展示。
    pub fn label(self) -> &'static str {
        match self {
            AiMode::LocalRules => "local-rules",
            AiMode::Byok => "byok",
        }
    }
}

/// 本地规则引擎。
#[derive(Debug, Clone)]
pub struct LocalRuleEngine {
    rules: RuleSet,
    byok: ByokConfig,
    mode: AiMode,
}

impl LocalRuleEngine {
    /// 默认构造：本地规则引擎，BYOK 关闭。
    pub fn new() -> Self {
        Self {
            rules: RuleSet::default_rules(),
            byok: ByokConfig::off(),
            mode: AiMode::LocalRules,
        }
    }

    /// 使用自定义规则集。
    pub fn with_rules(rules: RuleSet) -> Self {
        Self {
            rules,
            byok: ByokConfig::off(),
            mode: AiMode::LocalRules,
        }
    }

    /// 尝试启用 BYOK；配置不完整时保持本地规则并返回错误。
    pub fn try_enable_byok(&mut self, byok: ByokConfig) -> Result<(), ByokError> {
        byok.ensure_usable()?;
        self.byok = byok;
        self.mode = AiMode::Byok;
        Ok(())
    }

    /// 关闭 BYOK，回到本地规则。
    pub fn disable_byok(&mut self) {
        self.byok = ByokConfig::off();
        self.mode = AiMode::LocalRules;
    }

    /// 当前模式。
    pub fn mode(&self) -> AiMode {
        self.mode
    }

    /// BYOK 配置只读视图。
    pub fn byok(&self) -> &ByokConfig {
        &self.byok
    }

    /// 当前模式是否需要网络。默认模式恒为 false。
    pub fn requires_network(&self) -> bool {
        matches!(self.mode, AiMode::Byok)
    }

    /// 文本判定：返回选项与置信度。
    pub fn judge_text(&self, text: &str, choices: &[String]) -> Option<(String, f32)> {
        self.rules.judge(text, choices)
    }

    /// 结构化判定：走与工作流一致的 `AiEngine` 契约。
    pub fn judge_request(&self, request: &AiRequest) -> Result<AiDecision, AiError> {
        RuleEngine::new().judge(request)
    }
}

impl Default for LocalRuleEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn choices() -> Vec<String> {
        vec!["保留".to_owned(), "出售".to_owned(), "丢弃".to_owned()]
    }

    #[test]
    fn default_mode_is_local_rules_and_offline() {
        let engine = LocalRuleEngine::new();
        assert_eq!(engine.mode(), AiMode::LocalRules);
        assert!(!engine.requires_network());
        assert!(engine.byok().is_offline());
    }

    #[test]
    fn judge_text_uses_local_rules() {
        let engine = LocalRuleEngine::new();
        let (choice, confidence) = engine.judge_text("双暴 暴击", &choices()).expect("hit");
        assert_eq!(choice, "保留");
        assert!(confidence > 0.5);
    }

    #[test]
    fn byok_requires_complete_config() {
        let mut engine = LocalRuleEngine::new();
        let result = engine.try_enable_byok(ByokConfig {
            enabled: true,
            provider: String::new(),
            model: String::new(),
        });
        assert_eq!(result, Err(ByokError::NotConfigured));
        assert_eq!(engine.mode(), AiMode::LocalRules);
    }

    #[test]
    fn enabling_byok_marks_network_requirement_and_can_be_disabled() {
        let mut engine = LocalRuleEngine::new();
        engine
            .try_enable_byok(ByokConfig {
                enabled: true,
                provider: "self-hosted".to_owned(),
                model: "local".to_owned(),
            })
            .expect("enable");
        assert_eq!(engine.mode(), AiMode::Byok);
        assert!(engine.requires_network());
        engine.disable_byok();
        assert_eq!(engine.mode(), AiMode::LocalRules);
        assert!(!engine.requires_network());
    }

    #[test]
    fn judge_request_keeps_two_to_eight_choice_rule() {
        let engine = LocalRuleEngine::new();
        let nine: Vec<String> = (0..9).map(|index| format!("c{index}")).collect();
        let request = AiRequest::new(json!({"text": "x"}), nine, "").expect_err("invalid");
        assert_eq!(request, AiError::InvalidChoiceCount(9));
        let ok = AiRequest::new(json!({"text": "保留"}), choices(), "").expect("valid");
        assert!(engine.judge_request(&ok).is_ok());
    }

    #[test]
    fn ai_mode_labels_are_stable() {
        assert_eq!(AiMode::LocalRules.label(), "local-rules");
        assert_eq!(AiMode::Byok.label(), "byok");
    }
}
