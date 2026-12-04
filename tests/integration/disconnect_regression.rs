//! P11 断网回归：9 条核心链路在纯本地桩环境下全部可用。
//!
//! 本文件不启动任何网络监听（MCP 仅校验回环地址策略），不读写用户目录。

use std::sync::Arc;
use std::time::Duration;

use anhei_miaomiao_domain::scheme::{Scheme, Workbench};
use anhei_miaomiao_domain::workflow::{NodeKind, WorkflowIR, WorkflowNode};
use anhei_miaomiao_input::mock::MockBackend;
use anhei_miaomiao_input::EmergencyStop;
use anhei_miaomiao_lib::application::local_rule_engine::LocalRuleEngine;
use anhei_miaomiao_lib::application::macro_engine::MacroEngine;
use anhei_miaomiao_lib::application::mcp_server::McpServer;
use anhei_miaomiao_lib::application::world_events_application::WorldEventsApplication;
use anhei_miaomiao_lib::application::world_map_application::WorldMapApplication;
use anhei_miaomiao_lib::infrastructure::offline_snapshot::OfflineStore;
use anhei_miaomiao_lib::interface::commands::system_cmd::send_system_notification;
use anhei_miaomiao_lib::interface::events::RecordingEmitter;
use anhei_miaomiao_platform::gamepad;
use anhei_miaomiao_vision::stub::{StubResponses, StubVision};
use anhei_miaomiao_vision::{Region, VisionBackend};
use anhei_miaomiao_workflow::runner::{RunMode, RecordingSink, Runner};
use serde_json::json;

fn enabled_workbench() -> Workbench {
    let scheme = Scheme {
        id: "smoke".to_owned(),
        name: "断网冒烟".to_owned(),
        enabled: true,
        ..Scheme::default()
    };
    Workbench {
        schemes: vec![scheme],
        ..Workbench::default()
    }
}

#[test]
fn chain_1_macro_start_and_stop_work_offline() {
    let emitter = Arc::new(RecordingEmitter::default());
    let backend = Arc::new(MockBackend::default());
    let engine = MacroEngine::new(backend, emitter);
    let started = engine.start(&enabled_workbench());
    assert_eq!(started.code, 0);
    assert_eq!(started.data.phase, "running");
    let stopped = engine.stop();
    assert_eq!(stopped.code, 0);
}

#[test]
fn chain_2_emergency_stop_runs_cleanups_and_releases_keys() {
    let backend = Arc::new(MockBackend::default());
    let stop = EmergencyStop::new();
    stop.register_backend(backend.clone());
    let order = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    for name in ["宏", "罗盘", "手柄"] {
        let order = order.clone();
        let label = name.to_owned();
        stop.register(label.clone(), move || {
            order.lock().unwrap_or_else(|error| error.into_inner()).push(label.clone());
        });
    }
    stop.fire();
    assert_eq!(
        *order.lock().unwrap_or_else(|error| error.into_inner()),
        vec!["手柄".to_owned(), "罗盘".to_owned(), "宏".to_owned()]
    );
    assert!(backend.pressed_keys().is_empty());
}

#[test]
fn chain_3_vision_stub_finds_text_offline() {
    let stub = StubVision::new(StubResponses {
        text: Some(anhei_miaomiao_vision::Found::at(12.0, 34.0, 0.9)),
        ..StubResponses::default()
    });
    let found = stub
        .find_text("开始", Region::new(0, 0, 1920, 1080), Duration::from_millis(5))
        .expect("found");
    assert_eq!(found.x, 12.0);
}

#[test]
fn chain_4_workflow_runs_and_dry_run_is_side_effect_free() {
    let ir = WorkflowIR {
        id: "wf-smoke".to_owned(),
        name: "冒烟".to_owned(),
        nodes: vec![WorkflowNode {
            id: "timer".to_owned(),
            kind: NodeKind::Timer,
            name: "定时".to_owned(),
            config: json!({}),
            timeout_ms: 100,
        }],
        ..WorkflowIR::default()
    };
    let sink = Arc::new(RecordingSink::new());
    let runner = Runner::new(
        Arc::new(StubVision::default()),
        Arc::new(anhei_miaomiao_ai::RuleEngine::new()),
        Arc::new(MockBackend::default()),
        sink.clone(),
    );
    let normal = runner.run(&ir, RunMode::Normal);
    assert!(!normal.deltas.is_empty(), "正常执行应产生状态增量");
    let dry = runner.run(&ir, RunMode::DryRun);
    assert!(dry.dry_run.is_some(), "演练应返回计划报告");
    assert!(sink.notifications().is_empty(), "演练不得产生通知副作用");
    let _ = sink;
}

#[test]
fn chain_5_offline_map_and_events_work_without_network() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/offline");
    let store = OfflineStore::load_from(dir);
    let mut map = WorldMapApplication::new(store.clone());
    map.open_panel();
    assert!(map.panel().visible);
    assert!(!map.search("霜谷").is_empty());
    let events = WorldEventsApplication::new(store);
    assert!(!events.countdowns_at(1_700_000_000_000).is_empty());
}

#[test]
fn chain_6_local_ai_judges_without_network() {
    let engine = LocalRuleEngine::new();
    let choices = vec!["保留".to_owned(), "出售".to_owned(), "丢弃".to_owned()];
    let (choice, confidence) = engine.judge_text("双暴 暴击", &choices).expect("judge");
    assert_eq!(choice, "保留");
    assert!(confidence > 0.5);
    assert!(!engine.requires_network());
}

#[test]
fn chain_7_notification_is_local_system_event() {
    let emitter = RecordingEmitter::default();
    let result = send_system_notification(&emitter, "冒烟", "断网通知");
    assert_eq!(result.code, 0);
    assert_eq!(emitter.events().len(), 1);
}

#[test]
fn chain_8_mcp_rejects_wildcard_and_accepts_loopback_policy() {
    assert!(McpServer::bind("0.0.0.0", 0).is_err());
    assert!(McpServer::bind("192.168.1.10", 0).is_err());
    let server = McpServer::bind("127.0.0.1", 0).expect("loopback bind");
    assert!(server.is_loopback_only());
    server.stop();
}

#[test]
fn chain_9_gamepad_diagnostics_degrade_without_drivers() {
    let report = gamepad::current_report();
    assert!(report.diagnosis_only());
    assert!(!report.warnings.is_empty());
}
