//! 纯领域类型：只描述数据结构与容错反序列化，不执行任何 IO。

pub mod equipment;
pub mod offline_pack;
pub mod scheme;
pub mod vision;
pub mod workflow;

use serde::de::DeserializeOwned;

/// 当前领域数据 schema 版本。
pub const SCHEMA_VERSION: u32 = 1;

/// 从 JSON 文本容错反序列化：未知字段被忽略，缺失字段由各自的 `Default` 补齐。
pub fn from_tolerant_json<T: DeserializeOwned>(input: &str) -> Result<T, serde_json::Error> {
    serde_json::from_str(input)
}

/// 从 JSON 值容错反序列化，语义与 [`from_tolerant_json`] 一致。
pub fn from_tolerant_value<T: DeserializeOwned>(
    value: serde_json::Value,
) -> Result<T, serde_json::Error> {
    serde_json::from_value(value)
}

#[cfg(test)]
mod tests {
    use super::equipment::{Equipment, EquipmentSlot};
    use super::offline_pack::{OfflinePack, OfflinePackMeta};
    use super::scheme::{Scheme, SmartCombatConfig, Workbench};
    use super::vision::VisionConfig;
    use super::workflow::{NodeKind, WorkflowIR};
    use super::{from_tolerant_json, from_tolerant_value, SCHEMA_VERSION};
    use serde_json::json;

    #[test]
    fn scheme_ignores_unknown_and_removed_fields() {
        let raw = json!({
            "id": "s1",
            "name": "示例方案",
            "enabled": true,
            "legacyRemovedFlag": 42,
            "smartCombat": {"enabled": false, "detectRadius": 420, "minMonsterCount": 2, "requireGameForeground": true},
            "rotationSteps": []
        });
        let scheme: Scheme = from_tolerant_value(raw).expect("scheme should deserialize");
        assert_eq!(scheme.id, "s1");
        assert_eq!(scheme.rotation_steps.len(), 0);
        assert_eq!(scheme.smart_combat.min_monster_count, 2);
    }

    #[test]
    fn scheme_fills_defaults_for_missing_fields() {
        let scheme: Scheme = from_tolerant_json(r#"{"id":"only-id"}"#).expect("valid");
        assert_eq!(scheme.id, "only-id");
        assert!(scheme.name.is_empty());
        assert!(scheme.rotation_steps.is_empty());
        assert_eq!(scheme.smart_combat, SmartCombatConfig::default());
    }

    #[test]
    fn workbench_keeps_empty_legacy_collections() {
        let raw = json!({
            "schemaVersion": 1,
            "activeSchemeId": "s1",
            "schemes": [{"id": "s1", "name": "默认"}],
            "strategies": [],
            "rotationProfiles": [],
            "deletedSection": {"x": 1}
        });
        let bench: Workbench = from_tolerant_value(raw).expect("workbench should deserialize");
        assert_eq!(bench.schemes.len(), 1);
        assert!(bench.strategies.is_empty());
        assert!(bench.rotation_profiles.is_empty());
    }

    #[test]
    fn workflow_ir_roundtrip() {
        let raw = json!({
            "schemaVersion": 1,
            "id": "wf-1",
            "name": "本地流程",
            "nodes": [
                {"id": "n1", "kind": "timer", "name": "定时", "config": {"intervalMs": 1000}, "timeoutMs": 0},
                {"id": "n2", "kind": "aiJudge", "name": "判断", "config": {}, "timeoutMs": 500}
            ],
            "edges": [{"from": "n1", "to": "n2"}]
        });
        let ir: WorkflowIR = from_tolerant_value(raw).expect("ir should deserialize");
        assert_eq!(ir.nodes.len(), 2);
        assert_eq!(ir.nodes[0].kind, NodeKind::Timer);
        assert_eq!(ir.edges[0].to, "n2");
        let encoded = serde_json::to_string(&ir).expect("serialize");
        let decoded: WorkflowIR = from_tolerant_json(&encoded).expect("decode roundtrip");
        assert_eq!(decoded.id, ir.id);
    }

    #[test]
    fn workflow_unknown_node_kind_is_tolerated() {
        let raw = json!({
            "id": "wf-2",
            "nodes": [{"id": "n1", "kind": "futureNode", "name": "未来节点", "config": {}}]
        });
        let ir: WorkflowIR = from_tolerant_value(raw).expect("unknown kind tolerated");
        assert_eq!(ir.nodes[0].kind, NodeKind::Unknown);
        assert_eq!(ir.schema_version, SCHEMA_VERSION);
    }

    #[test]
    fn vision_config_defaults_and_tolerance() {
        let raw = json!({"enabled": true, "findTextTimeoutMs": 3000, "obsoleteOption": "x"});
        let config: VisionConfig = from_tolerant_value(raw).expect("vision config");
        assert!(config.enabled);
        assert_eq!(config.find_text_timeout_ms, 3000);
        assert!(config.template_dir.as_os_str().is_empty());
    }

    #[test]
    fn equipment_ignores_unknown_fields() {
        let raw = json!({
            "id": "e1",
            "name": "示例装备",
            "slot": "weapon",
            "itemLevel": 800,
            "affixes": [{"id": "a1", "name": "攻击", "minValue": 10, "maxValue": 20, "unused": true}],
            "retiredStat": 1
        });
        let item: Equipment = from_tolerant_value(raw).expect("equipment");
        assert_eq!(item.slot, EquipmentSlot::Weapon);
        assert_eq!(item.affixes.len(), 1);
        assert_eq!(item.affixes[0].max_value, 20.0);
    }

    #[test]
    fn offline_pack_meta_and_entries() {
        let raw = json!({
            "meta": {"schemaVersion": 1, "generatedAt": "2026-12-03", "source": "original", "checksum": "abc"},
            "names": ["甲", "乙"],
            "poiIds": ["p1"],
            "ignored": []
        });
        let pack: OfflinePack = from_tolerant_value(raw).expect("offline pack");
        assert_eq!(pack.meta.schema_version, SCHEMA_VERSION);
        assert_eq!(pack.names.len(), 2);
        assert_eq!(pack.meta, OfflinePackMeta {
            schema_version: 1,
            generated_at: "2026-12-03".to_owned(),
            source: "original".to_owned(),
            checksum: "abc".to_owned(),
        });
    }

    #[test]
    fn malformed_json_returns_error_without_panic() {
        let result = from_tolerant_json::<Scheme>("{not json");
        assert!(result.is_err());
    }

    #[test]
    fn all_domain_types_are_serializable() {
        let scheme = Scheme::default();
        let bench = Workbench::default();
        let ir = WorkflowIR::default();
        let config = VisionConfig::default();
        let item = Equipment::default();
        let pack = OfflinePack::default();
        assert!(serde_json::to_string(&scheme).is_ok());
        assert!(serde_json::to_string(&bench).is_ok());
        assert!(serde_json::to_string(&ir).is_ok());
        assert!(serde_json::to_string(&config).is_ok());
        assert!(serde_json::to_string(&item).is_ok());
        assert!(serde_json::to_string(&pack).is_ok());
    }
}
