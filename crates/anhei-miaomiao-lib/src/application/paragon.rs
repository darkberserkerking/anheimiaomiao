//! 巅峰盘：在预算内按深度优先选出下一个可点节点。

use serde::{Deserialize, Serialize};

/// 巅峰节点。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParagonNode {
    pub id: String,
    pub name: String,
    /// 距盘心的深度；越小越优先。
    pub depth: u32,
    /// 点亮所需点数。
    pub cost: u32,
}

/// 预置的原创示例盘面。
pub fn sample_nodes() -> Vec<ParagonNode> {
    vec![
        ParagonNode {
            id: "node.start".to_owned(),
            name: "起始节点".to_owned(),
            depth: 0,
            cost: 1,
        },
        ParagonNode {
            id: "node.crit".to_owned(),
            name: "暴击强化".to_owned(),
            depth: 1,
            cost: 1,
        },
        ParagonNode {
            id: "node.life".to_owned(),
            name: "生命强化".to_owned(),
            depth: 1,
            cost: 1,
        },
        ParagonNode {
            id: "node.glyph".to_owned(),
            name: "雕文插槽".to_owned(),
            depth: 2,
            cost: 2,
        },
    ]
}

/// 在预算内挑选下一个节点：深度最小、花费可承受。
///
/// `spent` 已点亮的节点 id 会被跳过。
pub fn next_node<'a>(
    nodes: &'a [ParagonNode],
    spent: &[String],
    remaining_points: u32,
) -> Option<&'a ParagonNode> {
    nodes
        .iter()
        .filter(|node| !spent.iter().any(|id| id == &node.id))
        .filter(|node| node.cost <= remaining_points)
        .min_by_key(|node| (node.depth, node.cost))
}

/// 校验分辨率是否满足巅峰盘识别前提（16:9 或 16:10）。
pub fn is_supported_aspect(width: u32, height: u32) -> bool {
    if height == 0 {
        return false;
    }
    let ratio = width as f32 / height as f32;
    (ratio - 16.0 / 9.0).abs() < 0.03 || (ratio - 16.0 / 10.0).abs() < 0.03
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_shallowest_affordable_node() {
        let nodes = sample_nodes();
        let picked = next_node(&nodes, &[], 1).expect("node");
        assert_eq!(picked.id, "node.start");
    }

    #[test]
    fn skips_spent_nodes() {
        let nodes = sample_nodes();
        let spent = vec!["node.start".to_owned(), "node.crit".to_owned()];
        let picked = next_node(&nodes, &spent, 1).expect("node");
        assert_eq!(picked.id, "node.life");
    }

    #[test]
    fn returns_none_when_budget_too_small() {
        let nodes = sample_nodes();
        let spent = vec![
            "node.start".to_owned(),
            "node.crit".to_owned(),
            "node.life".to_owned(),
        ];
        assert!(next_node(&nodes, &spent, 1).is_none());
    }

    #[test]
    fn aspect_check_accepts_16_9_and_16_10_only() {
        assert!(is_supported_aspect(1920, 1080));
        assert!(is_supported_aspect(1920, 1200));
        assert!(!is_supported_aspect(2560, 1080));
        assert!(!is_supported_aspect(0, 0));
    }
}
