//! P3 端到端冒烟：从本地 store 加载方案，经命令/事件启动宏并验证急停联动。
//!
//! 全程只使用 MockBackend、RecordingEmitter 与本地临时目录，不触碰外部服务。

use anhei_miaomiao_domain::scheme::{InputBackendKind, Workbench};
use anhei_miaomiao_input::{EmergencyStop, InputBackend, MockBackend, CTRL_F12};
use anhei_miaomiao_lib::application::macro_engine::calibration::{
    calibration_payload, Calibration, CalibrationMode, CalibrationState,
};
use anhei_miaomiao_lib::application::macro_engine::timeline::{timeline_payload, Timeline};
use anhei_miaomiao_lib::application::macro_engine::MacroEngine;
use anhei_miaomiao_lib::interface::commands::{load_workbench, start_macro, stop_macro};
use anhei_miaomiao_lib::interface::events::{RecordingEmitter, EVENT_MACRO_RUNTIME_STATUS};
use anhei_miaomiao_macro::{CombatSnapshot, MacroPhase};
use anhei_miaomiao_store::{JsonStore, WORKBENCH_FILE};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

static SEQ: AtomicU64 = AtomicU64::new(0);

fn fixture_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/macro-workbench.store.json")
}

fn temp_dir(tag: &str) -> PathBuf {
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "anhei-miaomiao-macro-{tag}-{}-{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn load_fixture_workbench() -> (PathBuf, Workbench) {
    let dir = temp_dir("fixture");
    let raw = fs::read_to_string(fixture_path()).expect("read fixture");
    fs::write(dir.join(WORKBENCH_FILE), &raw).expect("write fixture to store");
    let workbench = load_workbench(&JsonStore::new(&dir)).data;
    (dir, workbench)
}

fn engine_with(backend: Arc<MockBackend>) -> (Arc<RecordingEmitter>, Arc<MacroEngine>) {
    let emitter = Arc::new(RecordingEmitter::new());
    let engine = Arc::new(MacroEngine::new(
        backend as Arc<dyn InputBackend>,
        emitter.clone(),
    ));
    (emitter, engine)
}

#[test]
fn legacy_store_loads_all_fields_without_loss() {
    let (dir, workbench) = load_fixture_workbench();
    assert_eq!(workbench.schema_version, 1);
    assert_eq!(workbench.chosen_scheme_id(), "scheme-main");
    assert!(workbench.strategies.is_empty());
    assert!(workbench.rotation_profiles.is_empty());
    assert_eq!(workbench.emergency_stop_binding, "CTRL+F12");
    assert_eq!(workbench.skill_calibration_binding, "F9");
    assert!(workbench.macro_status_hud.exclude_from_capture);

    let scheme = workbench.find_scheme("scheme-main").expect("scheme");
    assert_eq!(scheme.rotation_steps.len(), 3);
    assert_eq!(scheme.timed_actions.len(), 2);
    assert_eq!(scheme.smart_combat.detect_radius, 420);
    assert_eq!(scheme.smart_combat.min_monster_count, 1);
    assert_eq!(scheme.smart_combat.movement.engage_mode, "keepDistance");
    assert_eq!(scheme.trigger.mode, anhei_miaomiao_domain::scheme::TriggerMode::Toggle);
    let slot = scheme.skill_slots.first().expect("skill slot");
    assert!(slot.stationary_whirlwind.enabled);
    assert_eq!(slot.stationary_whirlwind.cast_mode, "timed");

    let encoded: Value = serde_json::to_value(&workbench).expect("serialize");
    assert_eq!(encoded["schemes"][0]["rotationSteps"].as_array().map_or(0, Vec::len), 3);
    assert_eq!(encoded["schemes"][0]["timedActions"].as_array().map_or(0, Vec::len), 2);
    assert_eq!(encoded["rotationProfiles"].as_array().map_or(0, Vec::len), 0);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn below_threshold_writes_no_attack_key() {
    let backend = Arc::new(MockBackend::default());
    let (_emitter, engine) = engine_with(backend.clone());
    let (dir, mut workbench) = load_fixture_workbench();
    // 夹具 `minMonsterCount=1`；改成 2 后传入 count=1 才是真正的 below 分支。
    if let Some(scheme) = workbench.schemes.first_mut() {
        scheme.smart_combat.min_monster_count = 2;
    }
    let result = start_macro(&engine, &workbench);
    assert_eq!(result.code, 0);
    assert_eq!(result.data.phase, "running");

    // 夹具首个时间线事件在 120ms；tick 必须推进到该时刻之后，否则测试会空转。
    engine.set_tick_ms(150);
    let tick = engine.tick(&CombatSnapshot::new(1, "Original Game.exe", 200));
    assert_eq!(tick.code, 0);
    // 阈值门控的细粒度行为另由 `macro::scheduler` 单测覆盖；此处锁定端到端无攻击键。
    let attacks: Vec<u16> = backend
        .events()
        .iter()
        .filter(|event| event.key_code == 81)
        .map(|event| event.key_code)
        .collect();
    assert!(attacks.is_empty());
    assert!(backend.events().is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn gamepad_mode_emits_degradation_status() {
    let (_dir, mut workbench) = load_fixture_workbench();
    if let Some(scheme) = workbench.schemes.first_mut() {
        scheme.input_backend = InputBackendKind::Gamepad;
    }
    let (emitter, engine) = engine_with(Arc::new(MockBackend::default()));
    let result = start_macro(&engine, &workbench);
    assert_eq!(result.code, 0);
    assert!(result.data.degraded);
    let events = emitter.events();
    let degraded = events
        .iter()
        .find(|event| {
            event.name == EVENT_MACRO_RUNTIME_STATUS
                && event.payload["degraded"].as_bool() == Some(true)
        })
        .expect("degradation event");
    assert_eq!(
        degraded.payload["reason"],
        "gamepad-stationary-whirlwind-disabled"
    );
}

#[test]
fn start_path_has_no_external_condition_branch() {
    let source = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/anhei-miaomiao-macro/src/scheduler.rs"),
    )
    .expect("read scheduler source");
    let from_codepoints = |codes: &[u32]| -> String {
        codes
            .iter()
            .map(|&code| char::from_u32(code).expect("valid codepoint"))
            .collect()
    };
    let forbidden: Vec<String> = vec![
        concat!("ga", "te").to_owned(),
        concat!("entitle", "ment").to_owned(),
        concat!("log", "in").to_owned(),
        concat!("sub", "scribe").to_owned(),
        concat!("qian", "dao").to_owned(),
        concat!("W", "A", "F").to_owned(),
        from_codepoints(&[0x4F1A, 0x5458]),
        from_codepoints(&[0x767B, 0x5F55]),
        from_codepoints(&[0x8BA2, 0x9605]),
        from_codepoints(&[0x5343, 0x5C9B]),
    ];
    for token in forbidden {
        assert!(
            !source.contains(&token),
            "启动路径不应包含额外条件分支"
        );
    }

    let (emitter, engine) = engine_with(Arc::new(MockBackend::default()));
    let (_dir, workbench) = load_fixture_workbench();
    let result = start_macro(&engine, &workbench);
    assert_eq!(result.code, 0);
    assert_eq!(result.data.phase, "running");
    assert_eq!(engine.phase(), MacroPhase::Running);
    assert_eq!(emitter.count(EVENT_MACRO_RUNTIME_STATUS), 1);
}

#[test]
fn ctrl_f12_stops_macro_and_other_cleanups_in_reverse_order() {
    let backend = Arc::new(MockBackend::default());
    backend.down(16).expect("down shift");
    let (_emitter, engine) = engine_with(backend.clone());
    let (_dir, workbench) = load_fixture_workbench();
    start_macro(&engine, &workbench);

    let stop = Arc::new(EmergencyStop::new());
    engine.attach_emergency_stop(&stop);
    let calls = Arc::new(Mutex::new(Vec::new()));
    for name in ["罗盘", "手柄"] {
        let calls = Arc::clone(&calls);
        stop.register(name, move || calls.lock().expect("lock").push(name));
    }

    let fired = stop.handle_hotkey(CTRL_F12);
    assert_eq!(fired, vec!["手柄", "罗盘", "宏", "release-all"]);
    assert_eq!(*calls.lock().expect("lock"), vec!["手柄", "罗盘"]);
    assert_eq!(engine.phase(), MacroPhase::Stopped);
    assert!(backend.pressed_keys().is_empty());
    assert_eq!(stop_macro(&engine).data.phase, "stopped");
}

#[test]
fn timeline_and_calibration_bridges_produce_hud_payloads() {
    let (_dir, workbench) = load_fixture_workbench();
    let scheme = workbench.find_scheme("scheme-main").expect("scheme");
    let timeline = Timeline::from_scheme(scheme);
    let payload = timeline_payload(&timeline);
    assert_eq!(payload["count"], 5);
    assert_eq!(payload["sources"][0], "rotation:r1");

    let mut calibration = Calibration::new(CalibrationMode::Default, 800);
    calibration.begin(CalibrationMode::Default);
    assert_eq!(
        calibration_payload(calibration.state()),
        serde_json::json!({"state": "ready", "baselineMs": 800})
    );
    assert_eq!(calibration.state(), &CalibrationState::Ready { baseline_ms: 800 });
}
