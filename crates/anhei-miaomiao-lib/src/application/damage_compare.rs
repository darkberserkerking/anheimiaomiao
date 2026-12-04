//! 装备伤害对比：本地规则计算前后差异并给出结论，不调用远端服务。

use anhei_miaomiao_domain::equipment::Affix;

/// 对比结论。
#[derive(Debug, Clone, PartialEq)]
pub struct DamageSummary {
    pub before_score: f64,
    pub after_score: f64,
    /// 变化百分比；`before` 为 0 时按 100% 或 0% 处理。
    pub delta_percent: f64,
    pub verdict: String,
}

/// 词缀替换后的伤害分：以各词缀上限值之和近似。
pub fn score(affixes: &[Affix]) -> f64 {
    affixes.iter().map(|affix| affix.max_value).sum()
}

/// 比较换装前后。
pub fn compare(before: &[Affix], after: &[Affix]) -> DamageSummary {
    let before_score = score(before);
    let after_score = score(after);
    let delta_percent = if before_score <= f64::EPSILON {
        if after_score > 0.0 {
            100.0
        } else {
            0.0
        }
    } else {
        (after_score - before_score) / before_score * 100.0
    };
    let verdict = if delta_percent >= 10.0 {
        "明显提升".to_owned()
    } else if delta_percent > 0.0 {
        "小幅提升".to_owned()
    } else if delta_percent <= -10.0 {
        "明显下降".to_owned()
    } else if delta_percent < 0.0 {
        "小幅下降".to_owned()
    } else {
        "基本持平".to_owned()
    };
    DamageSummary {
        before_score,
        after_score,
        delta_percent,
        verdict,
    }
}

/// 找出变化最大的词缀 id。
pub fn biggest_change(before: &[Affix], after: &[Affix]) -> Option<String> {
    let mut best: Option<(f64, String)> = None;
    for affix in before.iter().chain(after.iter()) {
        let old = value_of(before, &affix.id);
        let new = value_of(after, &affix.id);
        let change = (new - old).abs();
        if best.as_ref().map(|(current, _)| change > *current).unwrap_or(true) {
            best = Some((change, affix.id.clone()));
        }
    }
    best.map(|(_, id)| id)
}

fn value_of(affixes: &[Affix], id: &str) -> f64 {
    affixes
        .iter()
        .find(|affix| affix.id == id)
        .map(|affix| affix.max_value)
        .unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn affix(id: &str, value: f64) -> Affix {
        Affix {
            id: id.to_owned(),
            name: id.to_owned(),
            min_value: value / 2.0,
            max_value: value,
        }
    }

    #[test]
    fn improvement_is_reported_as_percentage() {
        let before = vec![affix("a", 10.0)];
        let after = vec![affix("a", 12.0)];
        let summary = compare(&before, &after);
        assert!((summary.delta_percent - 20.0).abs() < 0.001);
        assert_eq!(summary.verdict, "明显提升");
    }

    #[test]
    fn decrease_is_reported() {
        let before = vec![affix("a", 20.0)];
        let after = vec![affix("a", 10.0)];
        let summary = compare(&before, &after);
        assert!((summary.delta_percent + 50.0).abs() < 0.001);
        assert_eq!(summary.verdict, "明显下降");
    }

    #[test]
    fn equal_scores_are_flat() {
        let before = vec![affix("a", 10.0)];
        let after = vec![affix("a", 10.0)];
        assert_eq!(compare(&before, &after).verdict, "基本持平");
    }

    #[test]
    fn empty_before_with_after_counts_as_gain() {
        let summary = compare(&[], &[affix("a", 5.0)]);
        assert_eq!(summary.delta_percent, 100.0);
    }

    #[test]
    fn biggest_change_finds_the_dominant_affix() {
        let before = vec![affix("a", 10.0), affix("b", 10.0)];
        let after = vec![affix("a", 11.0), affix("b", 30.0)];
        assert_eq!(biggest_change(&before, &after).as_deref(), Some("b"));
    }
}
