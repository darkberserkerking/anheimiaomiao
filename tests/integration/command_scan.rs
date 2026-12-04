//! P11 机械扫描：被删命令族与外部端点字符串必须为零。
//!
//! 只扫描源码、前端与离线数据；索引文件（aoci.*.txt）与依赖锁文件不参与，
//! 因为它们包含治理说明或哈希，属于已知允许项。

use std::path::{Path, PathBuf};

const SCAN_ROOTS: &[&str] = &["crates", "frontend/src", "data/offline", "assets"];
const SCAN_EXTS: &[&str] = &["rs", "ts", "tsx", "json", "lua", "luau", "md"];

/// 必须为零的外部端点与已删命令族。
const FORBIDDEN: &[&str] = &[
    "/api/v2",
    "qiandao.com",
    "d4mmw.top",
    "qirelay.localhost",
    "wxpusher",
    "start_login",
    "CAPABILITY_REQUIRED",
    "membership:open-dialog",
    "entitlement-leases",
    "feature-usage/sessions",
    "get_membership_snapshot",
    "create_donation_order",
    "assistant/points",
];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            // 跳过构建产物与依赖目录
            let name = path.file_name().and_then(|value| value.to_str()).unwrap_or("");
            if matches!(name, "target" | "node_modules" | "dist" | ".git") {
                continue;
            }
            collect(&path, out);
        } else if let Some(ext) = path.extension().and_then(|value| value.to_str()) {
            if SCAN_EXTS.contains(&ext) {
                out.push(path);
            }
        }
    }
}

#[test]
fn forbidden_endpoints_and_removed_families_are_absent() {
    let root = repo_root();
    let mut files = Vec::new();
    for relative in SCAN_ROOTS {
        collect(&root.join(relative), &mut files);
    }
    assert!(files.len() > 100, "扫描文件数异常少: {}", files.len());

    let mut hits = Vec::new();
    for file in &files {
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        for needle in FORBIDDEN {
            if text.contains(needle) {
                hits.push(format!("{} 命中 {}", file.display(), needle));
            }
        }
    }
    assert!(hits.is_empty(), "发现被删端点/命令族:\n{}", hits.join("\n"));
}

#[test]
fn frontend_event_names_are_declared_in_backend_whitelist() {
    let root = repo_root();
    let events_ts = std::fs::read_to_string(root.join("frontend/src/api/events.ts"))
        .expect("读取前端事件常量");
    let backend = std::fs::read_to_string(root.join("crates/anhei-miaomiao-lib/src/interface/events.rs"))
        .expect("读取后端事件常量");

    // 前端以 `EVENT_X = 'name'` 形式声明；逐个核对后端白名单包含该名字。
    let mut checked = 0;
    for line in events_ts.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("export const") || !trimmed.contains('=') {
            continue;
        }
        let Some(start) = trimmed.find('\'') else { continue };
        let Some(end) = trimmed[start + 1..].find('\'') else { continue };
        let name = &trimmed[start + 1..start + 1 + end];
        if name.is_empty() {
            continue;
        }
        checked += 1;
        assert!(
            backend.contains(&format!("\"{name}\"")),
            "前端事件 {name} 未在后端 ALL_EVENTS 中声明"
        );
    }
    assert!(checked >= 8, "前端事件常量数量异常: {checked}");
}

#[test]
fn index_files_are_not_ignored_by_git() {
    let root = repo_root();
    let ignore = std::fs::read_to_string(root.join(".gitignore")).expect("读取 .gitignore");
    for required in ["aoci.txt", "aoci.meta.txt", "aoci.code.txt"] {
        assert!(
            !ignore.lines().any(|line| line.trim() == required),
            "{required} 不得被 .gitignore 忽略"
        );
    }
    assert!(ignore.contains(".aoci/ledger.jsonl"), "账本必须被忽略");
}
