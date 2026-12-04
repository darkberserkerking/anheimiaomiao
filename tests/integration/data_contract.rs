//! 数据契约测试：来源、版本、可信度与区间自洽。
//!
//! 这些断言保证"面向游戏事实的数据"必须带出处，避免把占位值当成真实数值。

use std::path::PathBuf;

use serde_json::Value;

fn offline(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/offline")
        .join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("读取 {name} 失败: {error}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("解析 {name} 失败: {error}"))
}

#[test]
fn schema_declares_provenance_policy_and_unsupported_sources() {
    let schema = offline("offline-pack.schema.json");
    let policy = &schema["provenancePolicy"];
    assert!(policy["requiredTopLevel"].is_array());
    assert!(policy["confidenceValues"].is_array());

    let unsupported = schema["unsupportedSources"].as_array().expect("unsupportedSources");
    assert!(unsupported.len() >= 4, "必须列明站点未覆盖/不可机读的数据");
    for item in unsupported {
        assert!(item["data"].is_string());
        assert!(item["reason"].is_string());
    }
}

#[test]
fn affixes_carry_source_version_and_confidence() {
    let doc = offline("affixes.json");
    assert_eq!(doc["game"], "diablo4");
    assert_eq!(doc["season"], "S16");
    assert!(doc["gameVersion"].as_str().unwrap_or("").starts_with('3'));
    assert_eq!(doc["source"]["site"], "d2core.com");
    assert!(doc["source"]["url"]
        .as_str()
        .unwrap_or("")
        .contains("/d4/data/affix"));

    let entries = doc["affixes"].as_array().expect("affixes");
    assert_eq!(entries.len(), 10);

    let mut verified = 0;
    let mut unverified = Vec::new();
    for entry in entries {
        assert!(entry["id"].as_str().is_some(), "缺少 id");
        assert!(entry["name"].as_str().is_some(), "缺少 name");
        let confidence = entry["confidence"].as_str().expect("confidence");
        assert!(matches!(confidence, "verified" | "partial" | "unverified"));
        assert!(entry["sourceUrl"].as_str().unwrap_or("").starts_with("https://"));
        let low = entry["minValue"].as_f64().expect("minValue");
        let high = entry["maxValue"].as_f64().expect("maxValue");
        assert!(low <= high, "{} 的 minValue > maxValue", entry["id"]);
        if confidence == "verified" {
            verified += 1;
        }
        if confidence == "unverified" {
            unverified.push(entry["id"].as_str().unwrap_or(""));
        }
    }
    assert!(verified >= 7, "至少应有 7 条已核对词缀");
    assert_eq!(unverified, vec!["affix.crit_damage"], "未核对项必须显式标注");
}

#[test]
fn horadric_affixes_are_all_verified_and_slotted() {
    let doc = offline("d4-horadric-affixes-s16.json");
    assert_eq!(doc["season"], "S16");
    assert!(doc["source"]["url"]
        .as_str()
        .unwrap_or("")
        .contains("horadricAffix"));

    let entries = doc["affixes"].as_array().expect("affixes");
    assert_eq!(entries.len(), 6);
    for entry in entries {
        assert_eq!(entry["confidence"], "verified", "{} 未标注已验证", entry["id"]);
        let slot = entry["slot"].as_str().unwrap_or("");
        assert!(matches!(slot, "weapon" | "armor"), "未知部位 {slot}");
        assert!(entry["setId"].as_str().is_some(), "缺少套装名");
        let low = entry["minValue"].as_f64().expect("minValue");
        let high = entry["maxValue"].as_f64().expect("maxValue");
        assert!(low <= high);
    }
}

#[test]
fn value_model_explains_item_power_scaling() {
    let doc = offline("affixes.json");
    assert_eq!(doc["valueModel"]["type"], "item-power-scaled");
    let notes = doc["notes"].as_array().expect("notes");
    assert!(notes.iter().any(|note| note
        .as_str()
        .unwrap_or("")
        .contains("嬗变")));
}
