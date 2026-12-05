//! 命令行：`anhei-runtime --config loop.json` 或 `--template a.bmp`。

use std::process::ExitCode;
use std::time::Duration;

use anhei_runtime::{run, Config, HttpBridge};
use serde_json::json;

struct Args {
    config: Option<String>,
    template: Option<String>,
    host: String,
    port: u16,
    max_actions: Option<u32>,
    dry_run: Option<bool>,
    duration_ms: Option<u64>,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        config: None,
        template: None,
        host: "127.0.0.1".to_owned(),
        port: 17_890,
        max_actions: None,
        dry_run: None,
        duration_ms: None,
    };
    let mut iter = std::env::args().skip(1);
    while let Some(arg) = iter.next() {
        let mut value = |name: &str| iter.next().ok_or_else(|| format!("{name} 缺少参数值"));
        match arg.as_str() {
            "--config" => args.config = Some(value("--config")?),
            "--template" => args.template = Some(value("--template")?),
            "--host" => args.host = value("--host")?,
            "--port" => {
                args.port = value("--port")?
                    .parse::<u16>()
                    .map_err(|_| "--port 不是合法端口".to_owned())?
            }
            "--max-actions" => {
                args.max_actions = Some(
                    value("--max-actions")?
                        .parse::<u32>()
                        .map_err(|_| "--max-actions 不是数字".to_owned())?,
                )
            }
            "--duration-ms" => {
                args.duration_ms = Some(
                    value("--duration-ms")?
                        .parse::<u64>()
                        .map_err(|_| "--duration-ms 不是数字".to_owned())?,
                )
            }
            "--dry-run" => args.dry_run = Some(true),
            "--no-dry-run" => args.dry_run = Some(false),
            "--help" | "-h" => {
                return Err(
                    "用法：anhei-runtime --config loop.json | --template x.bmp [--max-actions N] [--duration-ms N] [--dry-run|--no-dry-run] [--host 127.0.0.1] [--port 17890]"
                        .to_owned(),
                )
            }
            other => return Err(format!("未知参数：{other}")),
        }
    }
    if args.config.is_none() && args.template.is_none() {
        return Err("必须提供 --config 或 --template".to_owned());
    }
    Ok(args)
}

fn load_config(args: &Args) -> Result<Config, String> {
    let mut config = match (&args.config, &args.template) {
        (Some(path), _) => {
            let text = std::fs::read_to_string(path)
                .map_err(|error| format!("读取配置失败：{error}"))?;
            let value: serde_json::Value =
                serde_json::from_str(&text).map_err(|error| format!("配置不是 JSON：{error}"))?;
            Config::from_json(&value)?
        }
        (None, Some(template)) => Config {
            template: template.clone(),
            ..Config::default()
        },
        _ => unreachable!("parse_args 已保证二者之一存在"),
    };
    if let Some(max_actions) = args.max_actions {
        config.max_actions = max_actions;
    }
    if let Some(dry_run) = args.dry_run {
        config.dry_run = dry_run;
    }
    Ok(config)
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    let config = match load_config(&args) {
        Ok(config) => config,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };

    println!(
        "[runtime] template={} threshold={} actions≤{} mode={} bridge={}:{}",
        config.template,
        config.threshold,
        config.max_actions,
        if config.dry_run { "演练" } else { "执行" },
        args.host,
        args.port
    );

    let mut client = HttpBridge::new(&args.host, args.port);
    let duration = args.duration_ms.map(Duration::from_millis);
    let report = run(&mut client, &config, duration, || false);
    println!(
        "{}",
        json!({
            "actions": report.actions,
            "misses": report.misses,
            "errors": report.errors,
            "stopReason": report.stop_reason,
            "dryRun": config.dry_run,
        })
    );
    if report.stop_reason == "errors" {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
