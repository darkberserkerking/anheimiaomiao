//! 感知 → 决策 → 执行 的最小闭环。
//!
//! 数据流：轮询回环桥的 `/api/vision/find`（抓屏 + 模板匹配）→ 命中则调用
//! `/api/click` 点击命中点 → 记录动作与耗时。支持演练模式（只决策不点击）、
//! 动作上限、错误熔断与外部停止信号。
//!
//! 设计成可注入的 `BridgeClient`，因此闭环逻辑可以用假客户端完整测试，
//! 不依赖真实桌面。

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

pub mod runlog;

/// 屏幕矩形（物理像素）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// 模板命中结果。
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub x: f32,
    pub y: f32,
    pub confidence: f32,
}

/// 闭环需要的最小桥能力。
pub trait BridgeClient {
    fn find(&mut self, template: &str, threshold: f32, region: Option<Rect>) -> Result<Option<Hit>, String>;
    fn click(&mut self, x: f32, y: f32) -> Result<(), String>;
    /// 当前前台窗口标题（失焦拉回策略用）；默认不支持。
    fn foreground_title(&mut self) -> Result<Option<String>, String> {
        Ok(None)
    }
    /// 把指定标题窗口拉到前台；默认不支持。
    fn activate_window(&mut self, _title: &str) -> Result<(), String> {
        Err("当前客户端不支持窗口激活".to_owned())
    }
}

/// 轮询配置。
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub template: String,
    pub threshold: f32,
    pub region: Option<Rect>,
    pub interval_ms: u64,
    pub settle_ms: u64,
    pub max_actions: u32,
    pub max_errors: u32,
    pub dry_run: bool,
    /// 需要保持前台的窗口标题（None = 不启用失焦拉回）。
    pub pull_back: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            template: String::new(),
            threshold: 0.8,
            region: None,
            interval_ms: 500,
            settle_ms: 250,
            max_actions: 10,
            max_errors: 3,
            dry_run: true,
            pull_back: None,
        }
    }
}

impl Config {
    /// 从 JSON 读取；未知字段忽略，缺省字段用默认值。`template` 必填。
    pub fn from_json(value: &Value) -> Result<Self, String> {
        let template = value
            .get("template")
            .and_then(|item| item.as_str())
            .unwrap_or("")
            .trim()
            .to_owned();
        if template.is_empty() {
            return Err("配置缺少 template".to_owned());
        }
        let mut config = Config {
            template,
            ..Config::default()
        };
        if let Some(item) = value.get("threshold").and_then(|item| item.as_f64()) {
            config.threshold = (item as f32).clamp(0.0, 1.0);
        }
        if let Some(item) = value.get("region") {
            config.region = Some(parse_rect(item)?);
        }
        let number = |key: &str, fallback: u64| {
            value
                .get(key)
                .and_then(|item| item.as_u64())
                .unwrap_or(fallback)
        };
        config.interval_ms = number("intervalMs", config.interval_ms).clamp(10, 60_000);
        config.settle_ms = number("settleMs", config.settle_ms).min(60_000);
        config.max_actions = number("maxActions", config.max_actions as u64).clamp(1, 10_000) as u32;
        config.max_errors = number("maxErrors", config.max_errors as u64).clamp(1, 100) as u32;
        if let Some(item) = value.get("dryRun").and_then(|item| item.as_bool()) {
            config.dry_run = item;
        }
        if let Some(item) = value.get("pullBack").and_then(|item| item.as_str()) {
            let title = item.trim();
            if !title.is_empty() {
                if title.chars().count() > 128 {
                    return Err("pullBack 过长（≤128 字符）".to_owned());
                }
                config.pull_back = Some(title.to_owned());
            }
        }
        Ok(config)
    }
}

fn parse_rect(value: &Value) -> Result<Rect, String> {
    let number = |key: &str| {
        value
            .get(key)
            .and_then(|item| item.as_u64())
            .ok_or_else(|| format!("region.{key} 缺失或不是非负整数"))
    };
    let x = number("x")? as u32;
    let y = number("y")? as u32;
    let width = number("width")? as u32;
    let height = number("height")? as u32;
    if width == 0 || height == 0 {
        return Err("region 宽高必须大于 0".to_owned());
    }
    Ok(Rect {
        x,
        y,
        width,
        height,
    })
}

/// 一次运行的统计。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub actions: u32,
    pub misses: u32,
    pub errors: u32,
    pub stop_reason: String,
}

/// 失焦拉回最小间隔（原版 1.7.13：限频 2 秒，避免与弹窗抢焦点）。
pub const PULL_BACK_INTERVAL: Duration = Duration::from_secs(2);

/// 前台标题与目标是否匹配（去首尾空白后精确比较）。
pub fn title_matches(current: &str, target: &str) -> bool {
    current.trim() == target.trim()
}

/// 运行闭环（不写日志）。`should_stop` 每轮检查一次，返回 true 即优雅退出。
pub fn run<C: BridgeClient, S: FnMut() -> bool>(
    client: &mut C,
    config: &Config,
    duration: Option<Duration>,
    should_stop: S,
) -> Report {
    run_with_log(client, config, duration, should_stop, None)
}

/// 运行闭环，可选写工作流调试日志（`runlog::RunLog`，逐轮记录命中/失败与最终原因）。
pub fn run_with_log<C: BridgeClient, S: FnMut() -> bool>(
    client: &mut C,
    config: &Config,
    duration: Option<Duration>,
    mut should_stop: S,
    mut log: Option<&mut runlog::RunLog>,
) -> Report {
    if let Some(log) = log.as_mut() {
        log.line(
            "CONFIG",
            &format!(
                "template={} threshold={} intervalMs={} settleMs={} maxActions={} maxErrors={} dryRun={} region={:?}",
                config.template,
                config.threshold,
                config.interval_ms,
                config.settle_ms,
                config.max_actions,
                config.max_errors,
                config.dry_run,
                config.region
            ),
        );
    }
    let started = Instant::now();
    let mut miss_logs = 0u32;
    let mut last_pull_back: Option<Instant> = None;
    let mut report = Report {
        actions: 0,
        misses: 0,
        errors: 0,
        stop_reason: "completed".to_owned(),
    };
    loop {
        if should_stop() {
            report.stop_reason = "stopped".to_owned();
            break;
        }
        if let Some(limit) = duration {
            if started.elapsed() >= limit {
                report.stop_reason = "duration".to_owned();
                break;
            }
        }
        if report.actions >= config.max_actions {
            report.stop_reason = "max-actions".to_owned();
            break;
        }
        if let Some(target) = config.pull_back.clone() {
            let now = Instant::now();
            let due = last_pull_back
                .map(|last| now.duration_since(last) >= PULL_BACK_INTERVAL)
                .unwrap_or(true);
            if due {
                last_pull_back = Some(now);
                if let Ok(current) = client.foreground_title() {
                    let mismatched = current
                        .as_deref()
                        .map(|title| !title_matches(title, &target))
                        .unwrap_or(true);
                    if mismatched {
                        let outcome = client.activate_window(&target);
                        if let Some(log) = log.as_mut() {
                            match &outcome {
                                Ok(()) => log.line(
                                    "PULLBACK",
                                    &format!("foreground={current:?} -> {target}"),
                                ),
                                Err(error) => {
                                    log.line("PULLBACK", &format!("failed: {error}"))
                                }
                            }
                        }
                    }
                }
            }
        }
        match client.find(&config.template, config.threshold, config.region) {
            Ok(Some(hit)) => {
                if let Some(log) = log.as_mut() {
                    log.line(
                        "HIT",
                        &format!("x={:.1} y={:.1} conf={:.4}", hit.x, hit.y, hit.confidence),
                    );
                }
                if config.dry_run {
                    report.actions += 1;
                    if let Some(log) = log.as_mut() {
                        log.line("DRY", &format!("would click x={:.1} y={:.1}", hit.x, hit.y));
                    }
                } else {
                    match client.click(hit.x, hit.y) {
                        Ok(()) => {
                            report.actions += 1;
                            if let Some(log) = log.as_mut() {
                                log.line("CLICK", &format!("ok x={:.1} y={:.1}", hit.x, hit.y));
                            }
                        }
                        Err(error) => {
                            report.errors += 1;
                            if let Some(log) = log.as_mut() {
                                log.line("ERR", &format!("click failed: {error}"));
                            }
                            if report.errors >= config.max_errors {
                                report.stop_reason = "errors".to_owned();
                                break;
                            }
                        }
                    }
                }
                if config.settle_ms > 0 {
                    std::thread::sleep(Duration::from_millis(config.settle_ms));
                }
            }
            Ok(None) => {
                report.misses += 1;
                miss_logs += 1;
                if miss_logs % 10 == 1 {
                    if let Some(log) = log.as_mut() {
                        log.line("MISS", &format!("no hit (misses={})", report.misses));
                    }
                }
                std::thread::sleep(Duration::from_millis(config.interval_ms));
            }
            Err(error) => {
                report.errors += 1;
                if let Some(log) = log.as_mut() {
                    log.line("ERR", &format!("find failed: {error}"));
                }
                if report.errors >= config.max_errors {
                    report.stop_reason = "errors".to_owned();
                    break;
                }
                std::thread::sleep(Duration::from_millis(config.interval_ms));
            }
        }
    }
    if let Some(log) = log.as_mut() {
        log.finish(&format!(
            "stop={} actions={} misses={} errors={} elapsedMs={}",
            report.stop_reason,
            report.actions,
            report.misses,
            report.errors,
            started.elapsed().as_millis()
        ));
    }
    report
}

/// 基于回环桥 HTTP API 的客户端（只连 127.0.0.1）。
pub struct HttpBridge {
    address: String,
    timeout: Duration,
}

impl HttpBridge {
    pub fn new(host: &str, port: u16) -> Self {
        Self {
            address: format!("{host}:{port}"),
            timeout: Duration::from_secs(10),
        }
    }

    fn get(&self, path: &str) -> Result<Value, String> {
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
            self.address
        );
        let mut stream = TcpStream::connect(&self.address)
            .map_err(|error| format!("连接回环桥失败：{error}"))?;
        stream
            .set_read_timeout(Some(self.timeout))
            .map_err(|error| format!("设置超时失败：{error}"))?;
        stream
            .write_all(request.as_bytes())
            .map_err(|error| format!("发送请求失败：{error}"))?;
        let mut response = Vec::new();
        stream
            .read_to_end(&mut response)
            .map_err(|error| format!("读取响应失败：{error}"))?;
        let text = String::from_utf8_lossy(&response);
        let body_start = text
            .find("\r\n\r\n")
            .ok_or_else(|| "响应没有正文".to_owned())?
            + 4;
        serde_json::from_str(&text[body_start..]).map_err(|error| format!("响应不是 JSON：{error}"))
    }

    fn post(&self, path: &str, body: &Value) -> Result<Value, String> {
        let payload = body.to_string();
        let request = format!(
            "POST {path} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            self.address,
            payload.len(),
            payload
        );
        let mut stream = TcpStream::connect(&self.address)
            .map_err(|error| format!("连接回环桥失败：{error}"))?;
        stream
            .set_read_timeout(Some(self.timeout))
            .map_err(|error| format!("设置超时失败：{error}"))?;
        stream
            .write_all(request.as_bytes())
            .map_err(|error| format!("发送请求失败：{error}"))?;
        let mut response = Vec::new();
        stream
            .read_to_end(&mut response)
            .map_err(|error| format!("读取响应失败：{error}"))?;
        let text = String::from_utf8_lossy(&response);
        let body_start = text
            .find("\r\n\r\n")
            .ok_or_else(|| "响应没有正文".to_owned())?
            + 4;
        serde_json::from_str(&text[body_start..]).map_err(|error| format!("响应不是 JSON：{error}"))
    }
}

impl BridgeClient for HttpBridge {
    fn find(&mut self, template: &str, threshold: f32, region: Option<Rect>) -> Result<Option<Hit>, String> {
        let mut body = json!({ "template": template, "threshold": threshold });
        if let Some(region) = region {
            body["region"] = json!({
                "x": region.x, "y": region.y, "width": region.width, "height": region.height
            });
        }
        let response = self.post("/api/vision/find", &body)?;
        if response.get("ok").and_then(|item| item.as_bool()) != Some(true) {
            return Err(response
                .get("error")
                .and_then(|item| item.as_str())
                .unwrap_or("视觉接口失败")
                .to_owned());
        }
        if response.get("found").and_then(|item| item.as_bool()) != Some(true) {
            return Ok(None);
        }
        Ok(Some(Hit {
            x: response.get("x").and_then(|item| item.as_f64()).unwrap_or(0.0) as f32,
            y: response.get("y").and_then(|item| item.as_f64()).unwrap_or(0.0) as f32,
            confidence: response
                .get("confidence")
                .and_then(|item| item.as_f64())
                .unwrap_or(0.0) as f32,
        }))
    }

    fn click(&mut self, x: f32, y: f32) -> Result<(), String> {
        let body = json!({
            "confirm": true,
            "x": x.round() as i64,
            "y": y.round() as i64,
            "clicks": 1,
            "intervalMs": 80
        });
        let response = self.post("/api/click", &body)?;
        if response.get("ok").and_then(|item| item.as_bool()) == Some(true) {
            Ok(())
        } else {
            Err(response
                .get("error")
                .and_then(|item| item.as_str())
                .unwrap_or("点击失败")
                .to_owned())
        }
    }

    fn foreground_title(&mut self) -> Result<Option<String>, String> {
        let response = self.get("/api/window/foreground")?;
        if response.get("ok").and_then(|item| item.as_bool()) != Some(true) {
            return Err(response
                .get("error")
                .and_then(|item| item.as_str())
                .unwrap_or("前台窗口查询失败")
                .to_owned());
        }
        Ok(response
            .get("title")
            .and_then(|item| item.as_str())
            .map(|title| title.to_owned()))
    }

    fn activate_window(&mut self, title: &str) -> Result<(), String> {
        let response = self.post("/api/window/activate", &json!({ "title": title }))?;
        if response.get("ok").and_then(|item| item.as_bool()) == Some(true) {
            Ok(())
        } else {
            Err(response
                .get("error")
                .and_then(|item| item.as_str())
                .unwrap_or("窗口激活失败")
                .to_owned())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{run, BridgeClient, Config, Hit, Rect};
    use std::time::Duration;

    struct FakeBridge {
        hits: Vec<Option<Hit>>,
        clicks: Vec<(f32, f32)>,
        fail_click: bool,
        foreground: Option<String>,
        activations: Vec<String>,
    }

    impl FakeBridge {
        fn new(hits: Vec<Option<Hit>>) -> Self {
            Self {
                hits,
                clicks: Vec::new(),
                fail_click: false,
                foreground: None,
                activations: Vec::new(),
            }
        }
    }

    impl BridgeClient for FakeBridge {
        fn find(&mut self, _template: &str, _threshold: f32, _region: Option<Rect>) -> Result<Option<Hit>, String> {
            if self.hits.is_empty() {
                return Ok(None);
            }
            Ok(self.hits.remove(0))
        }

        fn click(&mut self, x: f32, y: f32) -> Result<(), String> {
            if self.fail_click {
                return Err("点击被拒绝".to_owned());
            }
            self.clicks.push((x, y));
            Ok(())
        }

        fn foreground_title(&mut self) -> Result<Option<String>, String> {
            Ok(self.foreground.clone())
        }

        fn activate_window(&mut self, title: &str) -> Result<(), String> {
            self.activations.push(title.to_owned());
            Ok(())
        }
    }

    fn config() -> Config {
        Config {
            template: "target.bmp".to_owned(),
            interval_ms: 1,
            settle_ms: 0,
            max_actions: 3,
            max_errors: 2,
            dry_run: false,
            ..Config::default()
        }
    }

    #[test]
    fn clicks_on_hits_until_action_limit() {
        let hit = Hit { x: 10.0, y: 20.0, confidence: 0.95 };
        let mut bridge = FakeBridge::new(vec![Some(hit.clone()), Some(hit.clone()), Some(hit)]);
        let report = run(&mut bridge, &config(), None, || false);
        assert_eq!(report.actions, 3);
        assert_eq!(report.stop_reason, "max-actions");
        assert_eq!(bridge.clicks.len(), 3);
    }

    #[test]
    fn dry_run_decides_without_clicking() {
        let hit = Hit { x: 1.0, y: 2.0, confidence: 0.9 };
        let mut bridge = FakeBridge::new(vec![Some(hit)]);
        let mut config = config();
        config.dry_run = true;
        config.max_actions = 1;
        let report = run(&mut bridge, &config, None, || false);
        assert_eq!(report.actions, 1);
        assert!(bridge.clicks.is_empty());
    }

    #[test]
    fn stop_signal_ends_run_with_reason() {
        let mut bridge = FakeBridge::new(vec![]);
        let mut calls = 0;
        let report = run(&mut bridge, &config(), None, || {
            calls += 1;
            calls > 2
        });
        assert_eq!(report.stop_reason, "stopped");
        assert_eq!(report.actions, 0);
    }

    #[test]
    fn error_streak_trips_breaker() {
        let hit = Hit { x: 0.0, y: 0.0, confidence: 0.9 };
        let mut bridge = FakeBridge::new(vec![Some(hit.clone()), Some(hit)]);
        bridge.fail_click = true;
        let report = run(&mut bridge, &config(), None, || false);
        assert_eq!(report.errors, 2);
        assert_eq!(report.stop_reason, "errors");
    }

    #[test]
    fn config_requires_template_and_clamps_values() {
        assert!(Config::from_json(&serde_json::json!({})).is_err());
        let config = Config::from_json(&serde_json::json!({
            "template": "a.bmp",
            "threshold": 3.0,
            "maxActions": 0,
            "intervalMs": 1
        }))
        .expect("parse");
        assert!((config.threshold - 1.0).abs() < 1e-6);
        assert_eq!(config.max_actions, 1);
        assert_eq!(config.interval_ms, 10);
    }

    #[test]
    fn duration_limit_stops_idle_loop() {
        let mut bridge = FakeBridge::new(Vec::new());
        let report = run(&mut bridge, &config(), Some(Duration::from_millis(5)), || false);
        assert_eq!(report.stop_reason, "duration");
        assert!(report.misses >= 1);
    }

    #[test]
    fn run_with_log_records_hits_clicks_and_summary() {
        use super::run_with_log;
        let dir = std::env::temp_dir().join(format!("anhei-runlog-lib-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut log = super::runlog::RunLog::create(&dir).expect("log");
        let hit = Hit { x: 3.0, y: 4.0, confidence: 0.8 };
        let mut bridge = FakeBridge::new(vec![Some(hit), None, None]);
        // 命中后桥一直返回 miss；用停止信号在 15 轮后结束，覆盖 MISS 日志与汇总。
        let mut rounds = 0;
        let report = run_with_log(&mut bridge, &config(), None, || {
            rounds += 1;
            rounds > 15
        }, Some(&mut log));
        let path = log.path().to_path_buf();
        drop(log);
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(text.contains("[HIT]"), "log={text}");
        assert!(text.contains("[CLICK]"), "log={text}");
        assert!(text.contains("stop=stopped"), "log={text}");
        assert_eq!(report.stop_reason, "stopped");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn title_matches_trims_and_compares_exactly() {
        assert!(super::title_matches("Game", "Game"));
        assert!(super::title_matches("  Game  ", "Game"));
        assert!(!super::title_matches("Game - 1.0", "Game"));
        assert!(!super::title_matches("Other", "Game"));
    }

    #[test]
    fn pull_back_activates_once_per_interval() {
        use super::run_with_log;
        let mut config = config();
        config.pull_back = Some("Game".to_owned());
        config.max_actions = 1000;
        let mut bridge = FakeBridge::new(Vec::new());
        bridge.foreground = Some("Other".to_owned());
        let dir = std::env::temp_dir().join(format!("anhei-pullback-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut log = super::runlog::RunLog::create(&dir).expect("log");
        let mut rounds = 0;
        let report = run_with_log(
            &mut bridge,
            &config,
            None,
            || {
                rounds += 1;
                rounds > 6
            },
            Some(&mut log),
        );
        assert_eq!(report.stop_reason, "stopped");
        // 2 秒限频：快速跑完 6 轮只应拉回 1 次。
        assert_eq!(bridge.activations, vec!["Game".to_owned()]);
        let path = log.path().to_path_buf();
        drop(log);
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(text.contains("PULLBACK"), "log={text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pull_back_skips_when_foreground_matches() {
        use super::run_with_log;
        let mut config = config();
        config.pull_back = Some("Game".to_owned());
        config.max_actions = 1000;
        let mut bridge = FakeBridge::new(Vec::new());
        bridge.foreground = Some("Game".to_owned());
        let mut rounds = 0;
        let _ = run_with_log(
            &mut bridge,
            &config,
            None,
            || {
                rounds += 1;
                rounds > 4
            },
            None,
        );
        assert!(bridge.activations.is_empty());
    }
}
