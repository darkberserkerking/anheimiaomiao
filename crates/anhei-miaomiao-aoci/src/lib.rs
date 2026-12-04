//! AOCI 认知卷内核：解析、校验、基线与治理写入。
//!
//! 本 crate 只实现 Volumes v1 的只读与治理部分，不生成模型语义：
//! F/R/A/S 由写索引的 agent 或人负责，程序只保证结构、字典、配额、
//! 所有权与基线事实成立。

pub mod baseline;
pub mod config;
pub mod entry;
pub mod fsutil;
pub mod inventory;
pub mod repository;
pub mod sha256;
pub mod tag;
pub mod validate;
pub mod volume;

pub use baseline::{Baseline, BASELINE_PATH};
pub use config::{AociConfig, CONFIG_PATH};
pub use entry::{Entry, EntryError};
pub use inventory::{ManagedFile, InventoryError};
pub use repository::{
    ApplyOutcome, ApplyRequest, ApplyState, EntryDraft, RepoError, Repository, LEDGER_PATH,
};
pub use tag::{Tag, TagDictionary, TagError};
pub use validate::{Finding, Report, Severity, Status};
pub use volume::{CodeVolume, MetaVolume, RootManifest, VolumeError};

/// crate 标识。
pub const CRATE_ID: &str = "anhei-miaomiao-aoci";

#[cfg(test)]
mod tests {
    use super::{CodeVolume, MetaVolume, Repository};
    use std::path::Path;

    /// 仓库自身的索引必须始终可用：结构性错误为零，且条目与文件一一对应。
    #[test]
    fn repository_index_is_structurally_valid() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let repository = Repository::open(&root).expect("open repository");
        let report = repository.report().expect("report");
        assert!(
            report.is_usable(),
            "索引存在结构性错误: {:?}",
            report
                .findings
                .iter()
                .filter(|finding| finding.severity == super::Severity::Error)
                .collect::<Vec<_>>()
        );
        let config = repository.config();
        let index_assets = [&config.index_path, &config.meta_path, &config.code_path]
            .iter()
            .filter(|path| root.join(path).is_file())
            .count();
        assert_eq!(report.entry_count, report.file_count - index_assets);
        assert!(report.entry_count > 0);
    }

    #[test]
    fn repository_volumes_parse() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let code = std::fs::read_to_string(root.join("aoci.code.txt")).expect("code");
        let meta = std::fs::read_to_string(root.join("aoci.meta.txt")).expect("meta");
        assert!(!CodeVolume::parse(&code).expect("volume").entries.is_empty());
        assert!(MetaVolume::parse(&meta).expect("meta").dictionary.is_usable());
    }

    /// 零网络原则：索引内核不得引入网络/加密/TLS 依赖。
    #[test]
    fn crate_has_no_network_dependencies() {
        let manifest = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"),
        )
        .expect("manifest");
        for forbidden in ["reqwest", "hyper", "tokio", "openssl", "rustls", "ureq"] {
            assert!(
                !manifest.contains(forbidden),
                "AOCI crate 不应依赖 {forbidden}"
            );
        }
    }
}
