//! `anhei-aoci`：AOCI 认知卷的本地命令行入口。
//!
//! 命令只操作仓库内的纯文本索引与 `.aoci` 状态，不联网、不读取凭据。

use std::path::PathBuf;
use std::process::ExitCode;

use anhei_miaomiao_aoci::repository::{ApplyRequest, EntryDraft, Repository};
use anhei_miaomiao_aoci::validate::Report;
use serde_json::json;

#[derive(Debug, Default)]
struct Args {
    command: Option<String>,
    positional: Vec<String>,
    repo: PathBuf,
    json: bool,
    strict: bool,
    file: Option<PathBuf>,
    out: Option<PathBuf>,
    expect: Option<String>,
    remove: Vec<String>,
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("anhei-aoci: {error}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<u8, String> {
    let args = parse_args()?;
    let repository = Repository::locate(&args.repo).map_err(|error| error.to_string())?;
    match args.command.as_deref() {
        Some("status") => command_status(&repository, &args),
        Some("verify") => command_verify(&repository, &args),
        Some("inventory") => command_inventory(&repository, &args),
        Some("entries") => command_entries(&repository, &args),
        Some("show") => command_show(&repository, &args),
        Some("search") => command_search(&repository, &args),
        Some("scaffold") => command_scaffold(&repository, &args),
        Some("apply") => command_apply(&repository, &args),
        Some("scan") => command_scan(&repository, &args),
        Some("format") => command_format(&repository, &args),
        Some("help") | Some("--help") | Some("-h") | None => {
            print_usage();
            Ok(if args.command.is_none() { 2 } else { 0 })
        }
        Some(other) => Err(format!("未知命令 `{other}`；运行 help 查看用法")),
    }
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        repo: PathBuf::from("."),
        ..Args::default()
    };
    let mut iter = std::env::args().skip(1);
    while let Some(value) = iter.next() {
        match value.as_str() {
            "--repo" => args.repo = PathBuf::from(take(&mut iter, "--repo")?),
            "--json" => args.json = true,
            "--strict" => args.strict = true,
            "--file" => args.file = Some(PathBuf::from(take(&mut iter, "--file")?)),
            "--out" => args.out = Some(PathBuf::from(take(&mut iter, "--out")?)),
            "--expect-sha256" => args.expect = Some(take(&mut iter, "--expect-sha256")?),
            "--remove" => args.remove.push(take(&mut iter, "--remove")?),
            other if other.starts_with("--") => return Err(format!("未知参数 `{other}`")),
            other => {
                if args.command.is_none() {
                    args.command = Some(other.to_owned());
                } else {
                    args.positional.push(other.to_owned());
                }
            }
        }
    }
    Ok(args)
}

fn take(iter: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    iter.next().ok_or_else(|| format!("{flag} 缺少取值"))
}

fn command_status(repository: &Repository, args: &Args) -> Result<u8, String> {
    let status = repository.status().map_err(|error| error.to_string())?;
    let index_sha256 = repository
        .index_sha256()
        .map_err(|error| error.to_string())?;
    if args.json {
        println!(
            "{}",
            json!({
                "entryCount": status.entry_count,
                "fileCount": status.file_count,
                "errors": status.errors,
                "warnings": status.warnings,
                "stale": status.stale,
                "missing": status.missing,
                "orphan": status.orphan,
                "aligned": status.aligned,
                "indexSha256": index_sha256,
            })
        );
    } else {
        println!("条目 {} / 受管文件 {}", status.entry_count, status.file_count);
        println!(
            "错误 {} · 警告 {} · stale {} · missing {} · orphan {}",
            status.errors, status.warnings, status.stale, status.missing, status.orphan
        );
        println!(
            "状态 {} · 索引 {}",
            if status.aligned { "aligned" } else { "drift" },
            &index_sha256[..16]
        );
    }
    Ok(if status.errors == 0 { 0 } else { 1 })
}

fn command_verify(repository: &Repository, args: &Args) -> Result<u8, String> {
    let report = repository.report().map_err(|error| error.to_string())?;
    if args.json {
        println!(
            "{}",
            json!({
                "entryCount": report.entry_count,
                "fileCount": report.file_count,
                "errors": report.errors(),
                "warnings": report.warnings(),
                "aligned": report.is_aligned(),
                "findings": report.findings,
            })
        );
    } else {
        print_report(&report);
    }
    let failed = report.errors() > 0 || (args.strict && report.warnings() > 0);
    Ok(if failed { 1 } else { 0 })
}

fn print_report(report: &Report) {
    if report.findings.is_empty() {
        println!(
            "索引与基线一致：{} 个条目 / {} 个受管文件",
            report.entry_count, report.file_count
        );
        return;
    }
    for finding in &report.findings {
        println!(
            "{} [{}] {}: {}",
            finding.severity, finding.code, finding.path, finding.message
        );
    }
    println!(
        "合计 {} 个错误、{} 个警告",
        report.errors(),
        report.warnings()
    );
}

fn command_inventory(repository: &Repository, args: &Args) -> Result<u8, String> {
    let files = repository.inventory().map_err(|error| error.to_string())?;
    if args.json {
        println!("{}", serde_json::to_string_pretty(&files).map_err(|error| error.to_string())?);
    } else {
        for file in &files {
            println!("{}  {}  {}", &file.sha256[..12], file.size, file.path);
        }
        println!("合计 {} 个受管文件", files.len());
    }
    Ok(0)
}

fn command_entries(repository: &Repository, args: &Args) -> Result<u8, String> {
    let volume = repository.code().map_err(|error| error.to_string())?;
    if args.json {
        let items: Vec<_> = volume
            .entries
            .iter()
            .map(|entry| {
                json!({
                    "identity": entry.identity(),
                    "tag": entry.tag.render(),
                    "f": entry.f,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&items).map_err(|error| error.to_string())?);
    } else {
        for entry in &volume.entries {
            println!("{}  {}", entry.tag.render(), entry.identity());
        }
        println!("合计 {} 个条目", volume.entries.len());
    }
    Ok(0)
}

fn command_show(repository: &Repository, args: &Args) -> Result<u8, String> {
    let Some(target) = args.positional.first() else {
        return Err("show 需要对象身份，如 code:crates/x/src/lib.rs".to_owned());
    };
    let volume = repository.code().map_err(|error| error.to_string())?;
    let identity = if target.starts_with("code:") {
        target.clone()
    } else {
        format!("code:{target}")
    };
    let Some(entry) = volume.get(&identity) else {
        return Err(format!("索引中没有对象 {identity}"));
    };
    println!("{}  {}", entry.tag.render(), entry.identity());
    println!("F: {}", entry.f);
    println!(
        "R: {}",
        if entry.r.is_empty() {
            "-".to_owned()
        } else {
            entry.r.join(", ")
        }
    );
    println!(
        "A: {}",
        if entry.a.is_empty() {
            "-".to_owned()
        } else {
            entry.a.join(", ")
        }
    );
    println!(
        "S: {}",
        if entry.s.is_empty() { "-" } else { &entry.s }
    );
    Ok(0)
}

fn command_search(repository: &Repository, args: &Args) -> Result<u8, String> {
    let Some(keyword) = args.positional.first() else {
        return Err("search 需要关键词".to_owned());
    };
    let volume = repository.code().map_err(|error| error.to_string())?;
    let mut hits = 0;
    for entry in &volume.entries {
        let haystack = format!(
            "{} {} {} {} {}",
            entry.identity(),
            entry.f,
            entry.r.join(" "),
            entry.a.join(" "),
            entry.s
        );
        if haystack.contains(keyword.as_str()) {
            hits += 1;
            println!("{}  {}  {}", entry.tag.render(), entry.identity(), entry.f);
        }
    }
    if hits == 0 {
        println!("没有匹配 `{keyword}` 的条目");
    }
    Ok(0)
}

fn command_scaffold(repository: &Repository, args: &Args) -> Result<u8, String> {
    let drafts = repository.scaffold().map_err(|error| error.to_string())?;
    let payload = json!({ "entries": drafts });
    let text = serde_json::to_string_pretty(&payload).map_err(|error| error.to_string())?;
    match &args.out {
        Some(path) => {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            std::fs::write(path, format!("{text}\n")).map_err(|error| error.to_string())?;
            println!("已写出 {} 个待填写条目到 {}", drafts.len(), path.display());
        }
        None => println!("{text}"),
    }
    Ok(0)
}

fn command_apply(repository: &Repository, args: &Args) -> Result<u8, String> {
    let Some(path) = &args.file else {
        return Err("apply 需要 --file 提供条目 JSON".to_owned());
    };
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let raw: serde_json::Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let request = build_request(raw, &args.remove, args.expect.clone())?;
    let outcome = repository.apply(&request).map_err(|error| error.to_string())?;

    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&outcome).map_err(|error| error.to_string())?
        );
    } else {
        println!(
            "结果 {:?} · 新增 {} · 更新 {} · 删除 {} · 索引 {}",
            outcome.state,
            outcome.added,
            outcome.updated,
            outcome.removed,
            &outcome.index_sha256[..16.min(outcome.index_sha256.len())]
        );
        if outcome.reason != "ok" {
            println!("原因: {}", outcome.reason);
        }
        if !outcome.findings.is_empty() {
            println!("写入后仍有 {} 条提示，运行 verify 查看", outcome.findings.len());
        }
    }
    Ok(if outcome.state == anhei_miaomiao_aoci::repository::ApplyState::Stopped {
        1
    } else {
        0
    })
}

fn build_request(
    raw: serde_json::Value,
    remove: &[String],
    expect: Option<String>,
) -> Result<ApplyRequest, String> {
    let (entries_value, mut request) = match raw {
        serde_json::Value::Array(items) => (serde_json::Value::Array(items), ApplyRequest::default()),
        serde_json::Value::Object(mut map) => {
            let entries = map.remove("entries").unwrap_or_else(|| json!([]));
            let rest = serde_json::Value::Object(map);
            let request: ApplyRequest =
                serde_json::from_value(rest).map_err(|error| error.to_string())?;
            (entries, request)
        }
        _ => return Err("条目文件必须是数组或含 entries 的对象".to_owned()),
    };
    request.entries = serde_json::from_value::<Vec<EntryDraft>>(entries_value)
        .map_err(|error| error.to_string())?;
    request.remove.extend(remove.iter().cloned());
    if request.expect_index_sha256.is_none() {
        request.expect_index_sha256 = expect;
    }
    Ok(request)
}

fn command_scan(repository: &Repository, args: &Args) -> Result<u8, String> {
    let baseline = repository.scan().map_err(|error| error.to_string())?;
    if args.json {
        println!(
            "{}",
            json!({
                "files": baseline.files.len(),
                "entries": baseline.entry_count(),
                "updatedAt": baseline.updated_at,
            })
        );
    } else {
        println!(
            "基线已建立：{} 个文件 / {} 个条目（{}）",
            baseline.files.len(),
            baseline.entry_count(),
            baseline.updated_at
        );
    }
    Ok(0)
}

fn command_format(repository: &Repository, args: &Args) -> Result<u8, String> {
    let changed = repository.format().map_err(|error| error.to_string())?;
    if args.json {
        println!("{}", json!({ "changed": changed }));
    } else {
        println!("{}", if changed { "已重排索引" } else { "索引已是规范顺序" });
    }
    Ok(0)
}

fn print_usage() {
    println!(
        "anhei-aoci —— AOCI 认知卷本地工具

用法:
  anhei-aoci [--repo <路径>] <命令> [参数]

命令:
  status                索引/文件计数与漂移摘要
  verify [--strict]     全量校验；有结构性错误返回 1
  inventory            列出受管文件与指纹
  entries              列出全部条目
  show <身份>           查看单条 FRAS
  search <关键词>       在 F/R/A/S 中检索
  scaffold [--out 文件] 为未入库文件生成待填写草稿
  apply --file 文件     治理写入（支持 --expect-sha256、--remove）
  scan                  建立/刷新基线
  format                按规范顺序重排索引

全局参数:
  --repo <路径>         仓库根（默认从当前目录向上查找）
  --json                以 JSON 输出
  --strict              verify 时把警告也视为失败"
    );
}
