//! 输入后端诊断：标准 SendInput 总是可用；Interception / kmhid 是第三方内核驱动，
//! 本仓库不分发、不安装，只报告系统中是否已存在驱动文件。
//!
//! 说明：驱动级注入还需要驱动已加载、进程具备管理员权限、驱动签名有效。本模块只做
//! 只读探测，给出"能不能尝试"的结论，绝不加载驱动或修改系统。

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

fn drivers_dir() -> PathBuf {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_owned());
    Path::new(&root).join("System32").join("drivers")
}

/// 驱动文件是否存在（只读探测）。
pub fn driver_installed(name: &str) -> bool {
    probe(name).0
}

fn probe(name: &str) -> (bool, String) {
    let path = drivers_dir().join(name);
    let present = path.is_file();
    (present, path.display().to_string())
}

/// 返回各输入后端的状态。`available` 表示当前进程可以直接使用。
pub fn status() -> Value {
    let (interception, interception_path) = probe("interception.sys");
    let (kmhid, kmhid_path) = probe("kmhid.sys");
    json!({
        "ok": true,
        "backends": [
            {
                "id": "standard",
                "name": "SendInput（用户态）",
                "available": true,
                "detail": "始终可用；不绕过游戏前台限制"
            },
            {
                "id": "interception",
                "name": "Interception（内核过滤驱动）",
                "available": interception,
                "installed": interception,
                "path": interception_path,
                "detail": "需自行安装签名驱动并以管理员运行；本仓库不内置驱动"
            },
            {
                "id": "kmhid",
                "name": "kmhid（内核 HID）",
                "available": kmhid,
                "installed": kmhid,
                "path": kmhid_path,
                "detail": "需自行安装签名驱动并以管理员运行；本仓库不内置驱动"
            }
        ],
        "note": "驱动级后端只做探测与降级；注入实现需在已安装驱动的环境中验证后再启用"
    })
}

#[cfg(test)]
mod tests {
    use super::status;

    #[test]
    fn reports_standard_always_available() {
        let value = status();
        assert_eq!(value["ok"], true);
        let backends = value["backends"].as_array().expect("backends");
        let standard = backends
            .iter()
            .find(|item| item["id"] == "standard")
            .expect("standard");
        assert_eq!(standard["available"], true);
    }

    #[test]
    fn driver_paths_point_under_system32() {
        let value = status();
        for item in value["backends"].as_array().expect("backends") {
            if item["id"] == "standard" {
                continue;
            }
            let path = item["path"].as_str().unwrap_or_default().to_ascii_lowercase();
            assert!(path.contains("system32"));
            assert!(path.contains("drivers"));
        }
    }
}
