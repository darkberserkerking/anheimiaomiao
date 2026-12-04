//! JSON 文件存储实现：进程内文件锁 + 临时文件写入 + 重命名提交。

use parking_lot::Mutex;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

type LockRegistry = Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>;

static FILE_LOCKS: OnceLock<LockRegistry> = OnceLock::new();

fn registry() -> &'static LockRegistry {
    FILE_LOCKS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 获取路径对应的进程内互斥锁。同一路径返回同一把锁。
pub fn file_lock(path: &Path) -> Arc<Mutex<()>> {
    let mut registry = registry().lock();
    Arc::clone(registry.entry(path.to_path_buf()).or_default())
}

/// 存储层错误。
#[derive(Debug)]
pub enum StoreError {
    /// 文件读写失败。
    Io(io::Error),
    /// JSON 编码或解码失败。
    Json(serde_json::Error),
}

impl fmt::Display for StoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "store io error: {error}"),
            Self::Json(error) => write!(formatter, "store json error: {error}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<io::Error> for StoreError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for StoreError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

/// 基于本地目录的 JSON 存储。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonStore {
    root: PathBuf,
}

impl JsonStore {
    /// 创建存储实例；目录在首次保存时自动创建。
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// 返回存储根目录。
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 计算文件名对应的完整路径。
    pub fn path(&self, file_name: &str) -> PathBuf {
        self.root.join(file_name)
    }

    /// 读取并反序列化；未知字段忽略，缺失字段按类型默认值补齐。
    pub fn load<T: DeserializeOwned>(&self, file_name: &str) -> Result<T, StoreError> {
        let path = self.path(file_name);
        let lock = file_lock(&path);
        let _guard = lock.lock();
        let content = fs::read_to_string(&path)?;
        let value = serde_json::from_str(&content)?;
        Ok(value)
    }

    /// 保存数据：先完整写入临时文件并刷盘，再重命名为目标文件。
    pub fn save<T: Serialize>(&self, file_name: &str, value: &T) -> Result<(), StoreError> {
        let path = self.path(file_name);
        let lock = file_lock(&path);
        let _guard = lock.lock();
        fs::create_dir_all(&self.root)?;
        let bytes = serde_json::to_vec_pretty(value)?;
        let temporary = temporary_path(&path);
        let mut file = fs::File::create(&temporary)?;
        file.write_all(&bytes)?;
        file.flush()?;
        file.sync_all()?;
        drop(file);
        commit(&temporary, &path)?;
        Ok(())
    }

    /// 读取失败（文件缺失、损坏或版本不匹配）时返回类型默认值。
    pub fn load_with_defaults<T: DeserializeOwned + Default>(&self, file_name: &str) -> T {
        self.load(file_name).unwrap_or_default()
    }
}

/// 临时文件路径与目标文件同目录，保证重命名是原子操作。
fn temporary_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    PathBuf::from(name)
}

/// 提交临时文件。Windows 上目标存在时 `rename` 会失败，需先移除目标。
fn commit(temporary: &Path, target: &Path) -> Result<(), StoreError> {
    match fs::rename(temporary, target) {
        Ok(()) => Ok(()),
        Err(_error) if target.exists() => {
            fs::remove_file(target)?;
            fs::rename(temporary, target)?;
            Ok(())
        }
        Err(error) => {
            let _ = fs::remove_file(temporary);
            Err(StoreError::Io(error))
        }
    }
}
