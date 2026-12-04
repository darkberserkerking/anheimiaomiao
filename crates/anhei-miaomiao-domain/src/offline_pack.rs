//! 离线数据包元信息。

use serde::{Deserialize, Serialize};

use crate::SCHEMA_VERSION;

/// 离线包元数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct OfflinePackMeta {
    pub schema_version: u32,
    pub generated_at: String,
    pub source: String,
    pub checksum: String,
}

/// 离线包最小内容描述。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct OfflinePack {
    pub meta: OfflinePackMeta,
    pub names: Vec<String>,
    pub poi_ids: Vec<String>,
}

impl OfflinePack {
    /// 构造一个符合当前 schema 版本的空包。
    pub fn empty() -> Self {
        Self {
            meta: OfflinePackMeta {
                schema_version: SCHEMA_VERSION,
                ..OfflinePackMeta::default()
            },
            names: Vec::new(),
            poi_ids: Vec::new(),
        }
    }
}
