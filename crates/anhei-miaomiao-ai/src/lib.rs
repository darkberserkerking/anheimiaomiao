//! 本地规则判定引擎：确定性、零网络、零模型运行时。
//!
//! 真实模型推理不在本阶段；上层只依赖 `AiEngine` trait，测试使用 `MockAi`。

pub mod byok;
pub mod rules;

pub use byok::{ByokConfig, ByokError};
pub use rules::{RuleSet, WeightedRule};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;
use std::sync::Mutex;

/// AI 判定请求。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiRequest {
    pub context: Value,
    pub choices: Vec<String>,
    pub instructions: String,
}

impl AiRequest {
    /// 构造请求并校验选项数 2~8。
    pub fn new(context: Value, choices: Vec<String>, instructions: impl Into<String>) -> Result<Self, AiError> {
        if choices.len() < 2 || choices.len() > 8 {
            return Err(AiError::InvalidChoiceCount(choices.len()));
        }
        Ok(Self {
            context,
            choices,
            instructions: instructions.into(),
        })
    }
}

/// AI 判定结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiDecision {
    pub choice: String,
    pub confidence: f32,
    pub probabilities: Vec<f32>,
}

/// AI 错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiError {
    InvalidChoiceCount(usize),
    EmptyContext,
}

impl fmt::Display for AiError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidChoiceCount(count) => {
                write!(formatter, "选项须 2~8 个，实际 {count} 个")
            }
            Self::EmptyContext => formatter.write_str("判定上下文为空"),
        }
    }
}

impl std::error::Error for AiError {}

/// 判定引擎 trait。
pub trait AiEngine: Send + Sync {
    fn judge(&self, request: &AiRequest) -> Result<AiDecision, AiError>;
}

/// 确定性关键词规则引擎：按选项在上下文中的命中次数打分。
#[derive(Debug, Clone, Default)]
pub struct RuleEngine;

impl RuleEngine {
    /// 创建规则引擎。
    pub fn new() -> Self {
        Self
    }
}

impl AiEngine for RuleEngine {
    fn judge(&self, request: &AiRequest) -> Result<AiDecision, AiError> {
        if request.context.is_null() {
            return Err(AiError::EmptyContext);
        }
        let haystack = request.context.to_string().to_ascii_lowercase();
        let mut scores = Vec::with_capacity(request.choices.len());
        for choice in &request.choices {
            let needle = choice.to_ascii_lowercase();
            let hits = haystack.matches(&needle).count() as f32;
            scores.push(hits + 0.1);
        }
        let total: f32 = scores.iter().sum();
        let probabilities: Vec<f32> = scores.iter().map(|score| score / total).collect();
        let best = scores
            .iter()
            .enumerate()
            .max_by(|left, right| left.1.total_cmp(right.1))
            .map(|(index, _)| index)
            .unwrap_or(0);
        Ok(AiDecision {
            choice: request.choices[best].clone(),
            confidence: probabilities[best],
            probabilities,
        })
    }
}

/// 记录型 AI 桩：用于证明演练/失败路径零调用。
#[derive(Debug, Default)]
pub struct MockAi {
    calls: Mutex<usize>,
    decision: Mutex<Option<AiDecision>>,
}

impl MockAi {
    /// 创建桩。
    pub fn new() -> Self {
        Self::default()
    }

    /// 预置返回结果。
    pub fn with_decision(decision: AiDecision) -> Self {
        let mock = Self::new();
        *mock.decision.lock().unwrap_or_else(|error| error.into_inner()) = Some(decision);
        mock
    }

    /// 已调用次数。
    pub fn calls(&self) -> usize {
        *self.calls.lock().unwrap_or_else(|error| error.into_inner())
    }
}

impl AiEngine for MockAi {
    fn judge(&self, request: &AiRequest) -> Result<AiDecision, AiError> {
        *self.calls.lock().unwrap_or_else(|error| error.into_inner()) += 1;
        if let Some(decision) = self
            .decision
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
        {
            return Ok(decision);
        }
        Ok(AiDecision {
            choice: request.choices.first().cloned().unwrap_or_default(),
            confidence: 1.0,
            probabilities: vec![1.0],
        })
    }
}

/// crate 标识。
pub const CRATE_ID: &str = "anhei-miaomiao-ai";

#[cfg(test)]
mod tests {
    use super::{AiDecision, AiEngine, AiError, AiRequest, MockAi, RuleEngine};
    use serde_json::json;

    #[test]
    fn choice_count_is_limited_to_two_through_eight() {
        assert!(AiRequest::new(json!({}), vec!["a".to_owned()], "").is_err());
        let nine: Vec<String> = (0..9).map(|index| format!("c{index}")).collect();
        assert_eq!(
            AiRequest::new(json!({}), nine, ""),
            Err(AiError::InvalidChoiceCount(9))
        );
        assert!(AiRequest::new(json!({}), vec!["a".to_owned(), "b".to_owned()], "").is_ok());
    }

    #[test]
    fn rule_engine_prefers_keyword_hits() {
        let request = AiRequest::new(
            json!({"text": "keep this item"}),
            vec!["keep".to_owned(), "salvage".to_owned()],
            "按词缀",
        )
        .expect("request");
        let decision = RuleEngine::new().judge(&request).expect("judge");
        assert_eq!(decision.choice, "keep");
        assert!(decision.confidence > 0.5);
    }

    #[test]
    fn mock_ai_records_calls_and_can_return_fixed_choice() {
        let mock = MockAi::with_decision(AiDecision {
            choice: "salvage".to_owned(),
            confidence: 1.0,
            probabilities: vec![0.0, 1.0],
        });
        let request = AiRequest::new(
            json!({"text": "x"}),
            vec!["keep".to_owned(), "salvage".to_owned()],
            "",
        )
        .expect("request");
        let decision = mock.judge(&request).expect("judge");
        assert_eq!(decision.choice, "salvage");
        assert_eq!(mock.calls(), 1);
    }

    #[test]
    fn null_context_is_rejected() {
        let request = AiRequest::new(serde_json::Value::Null, vec!["a".to_owned(), "b".to_owned()], "")
            .expect("request");
        assert_eq!(RuleEngine::new().judge(&request), Err(AiError::EmptyContext));
    }
}
