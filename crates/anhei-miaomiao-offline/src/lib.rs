//! 离线数据源：进程内加载 `data/offline/*.json`，零网络、零 HTTP 服务。

pub mod fallback;
pub mod snapshot;
pub mod validate;

pub use snapshot::{
    countdown, Countdown, EventEntry, MapName, OfflineSnapshot, Poi, RegionEntry,
};
pub use validate::{check_version, require_non_empty, ValidateError, SUPPORTED_SCHEMA_VERSION};

/// crate 标识。
pub const CRATE_ID: &str = "anhei-miaomiao-offline";
