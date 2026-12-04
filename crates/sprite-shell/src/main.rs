//! sprite-shell：独立覆盖层外壳，本地状态 + 版本化 IPC，无网络监听。

mod ipc;
mod key_dispatch;
mod overlay;
mod script_host;

use anhei_miaomiao_platform::overlay::OverlayFrame;
use ipc::{payload_str, script_host_message, ShellIpc};
use key_dispatch::KeyDispatcher;
use overlay::ShellOverlay;
use script_host::ScriptHost;

fn main() {
    let ipc = ShellIpc::new("sprite-shell");
    let hello = ipc.connect().unwrap_or_else(|error| format!("ipc-error:{error}"));
    let mut overlay = ShellOverlay::new();
    let mut dispatcher = KeyDispatcher::new();
    dispatcher.bind("F12", "emergency-stop");
    let mut scripts = ScriptHost::new();
    scripts.load("magic-box/discard_junk.lua");
    overlay.apply(anhei_miaomiao_platform::overlay::OverlayEvent::GameStarted);

    ipc.inject("{\"version\":0,\"kind\":\"ping\",\"payload\":{}}");
    let _ = ipc.send_key("F10");
    let _ = ipc.recv();
    let _ = ipc.recv();
    let host_message = script_host_message("discard_junk.lua");
    let host_name = payload_str(&host_message, "script").unwrap_or_default();
    let frame = OverlayFrame {
        title: "暗黑喵喵".to_owned(),
        lines: vec!["覆盖层待机".to_owned()],
    };
    let rendered = overlay.render(&frame);
    println!(
        "sprite-shell ready: role={} hello={hello} state={:?} wheel={:?} script={} scripts={} empty={} host={} bindings={} rendered={} snapshot={:?}",
        ipc.role(),
        overlay.state(),
        dispatcher.dispatch("F10"),
        scripts.contains("magic-box/discard_junk.lua"),
        scripts.len(),
        scripts.is_empty(),
        host_name,
        dispatcher.bindings().len(),
        rendered,
        overlay.snapshot().map_visible
    );
}
