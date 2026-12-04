//! CTRL+F12 急停注册中心：cleanup 逆序执行并释放全部按键。

use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::{Arc, Mutex};

use crate::backend_trait::{InputBackend, RecordingSession};

/// 急停状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StopState {
    /// 正常运行。
    #[default]
    Running,
    /// 已停止。
    Stopped,
}

/// 组合键描述。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hotkey {
    pub control: bool,
    pub key_code: u16,
}

/// CTRL+F12，F12 的键码为 123。
pub const CTRL_F12: Hotkey = Hotkey {
    control: true,
    key_code: 123,
};

type Cleanup = Arc<dyn Fn() + Send + Sync>;

/// 急停注册中心。
#[derive(Default)]
pub struct EmergencyStop {
    cleanups: Mutex<Vec<(String, Cleanup)>>,
    recorders: Mutex<Vec<Arc<dyn RecordingSession>>>,
    state: Mutex<StopState>,
    fired: Mutex<Vec<String>>,
    backend: Mutex<Option<Arc<dyn InputBackend>>>,
}

impl fmt::Debug for EmergencyStop {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("EmergencyStop")
            .field("state", &self.state())
            .field("cleanups", &self.cleanup_count())
            .field("recorders", &self.recorder_count())
            .field("fired", &self.fired())
            .finish()
    }
}

impl EmergencyStop {
    /// 创建空注册中心。
    pub fn new() -> Self {
        Self::default()
    }

    /// 创建带默认输入后端的注册中心。
    pub fn with_backend(backend: Arc<dyn InputBackend>) -> Self {
        let stop = Self::new();
        stop.register_backend(backend);
        stop
    }

    /// 设置按键释放目标。
    pub fn register_backend(&self, backend: Arc<dyn InputBackend>) {
        *self.backend.lock().unwrap_or_else(|error| error.into_inner()) = Some(backend);
    }

    /// 注册 cleanup；执行顺序为注册的逆序。
    pub fn register(
        &self,
        name: impl Into<String>,
        cleanup: impl Fn() + Send + Sync + 'static,
    ) {
        self.cleanups
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push((name.into(), Arc::new(cleanup)));
    }

    /// 已注册 cleanup 数量。
    pub fn cleanup_count(&self) -> usize {
        self.cleanups.lock().unwrap_or_else(|error| error.into_inner()).len()
    }

    /// 注册急停时需要停止的录制会话。
    pub fn register_recorder(&self, recorder: Arc<dyn RecordingSession>) {
        self.recorders
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(recorder);
    }

    /// 已注册录制会话数量。
    pub fn recorder_count(&self) -> usize {
        self.recorders.lock().unwrap_or_else(|error| error.into_inner()).len()
    }

    /// 判断组合键是否为急停键。
    pub fn matches(&self, hotkey: Hotkey) -> bool {
        hotkey == CTRL_F12
    }

    /// 当前状态。
    pub fn state(&self) -> StopState {
        *self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    /// 是否已停止。
    pub fn is_stopped(&self) -> bool {
        self.state() == StopState::Stopped
    }

    /// 已执行过的 cleanup 名称序列。
    pub fn fired(&self) -> Vec<String> {
        self.fired.lock().unwrap_or_else(|error| error.into_inner()).clone()
    }

    /// 组合键入口：仅急停键触发，其余按键不产生任何副作用。
    pub fn handle_hotkey(&self, hotkey: Hotkey) -> Vec<String> {
        if !self.matches(hotkey) {
            return Vec::new();
        }
        self.fire()
    }

    /// 触发急停：停止录制、逆序执行 cleanup、释放全部按键、状态置为 stopped。
    /// 重复触发不再执行 cleanup。
    pub fn fire(&self) -> Vec<String> {
        // 先把状态切到 stopped，避免并发重复触发 cleanup。
        {
            let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            if *state == StopState::Stopped {
                return Vec::new();
            }
            *state = StopState::Stopped;
        }
        let mut fired = Vec::new();

        // 先停止录制：补发的 ReleaseAll 事件带急停时刻的时钟，且不会被后续事件覆盖。
        let recorders = self.recorders.lock().unwrap_or_else(|error| error.into_inner()).clone();
        for recorder in recorders {
            let _ = recorder.stop_recording();
            fired.push("recording-stopped".to_owned());
        }

        let cleanups = self.cleanups.lock().unwrap_or_else(|error| error.into_inner()).clone();
        for (name, cleanup) in cleanups.iter().rev() {
            cleanup();
            fired.push(name.clone());
        }

        let backend = self.backend.lock().unwrap_or_else(|error| error.into_inner()).clone();
        if let Some(backend) = backend {
            let _ = backend.release_all();
            fired.push("release-all".to_owned());
        }
        *self.fired.lock().unwrap_or_else(|error| error.into_inner()) = fired.clone();
        fired
    }

    /// 复位到运行状态，用于下一次会话。
    pub fn reset(&self) {
        *self.state.lock().unwrap_or_else(|error| error.into_inner()) = StopState::Running;
        self.fired.lock().unwrap_or_else(|error| error.into_inner()).clear();
    }
}

#[cfg(test)]
mod tests {
    use super::{EmergencyStop, Hotkey, StopState, CTRL_F12};
    use crate::backend_trait::InputBackend;
    use crate::mock::MockBackend;
    use std::sync::Arc;

    #[test]
    fn hotkey_recognizes_only_ctrl_f12() {
        let stop = EmergencyStop::new();
        assert!(stop.matches(CTRL_F12));
        assert!(!stop.matches(Hotkey {
            control: false,
            key_code: 123
        }));
        assert!(!stop.matches(Hotkey {
            control: true,
            key_code: 122
        }));
    }

    #[test]
    fn cleanups_run_in_reverse_registration_order() {
        let stop = EmergencyStop::new();
        let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
        for name in ["宏", "罗盘", "手柄"] {
            let calls = Arc::clone(&calls);
            stop.register(name, move || calls.lock().expect("lock").push(name));
        }
        let fired = stop.fire();
        assert_eq!(fired, vec!["手柄", "罗盘", "宏"]);
        assert_eq!(
            *calls.lock().expect("lock"),
            vec!["手柄", "罗盘", "宏"]
        );
    }

    #[test]
    fn fire_releases_all_keys_and_marks_stopped() {
        let backend = Arc::new(MockBackend::default());
        backend.down(16).expect("down shift");
        backend.down(30).expect("down a");
        let stop = EmergencyStop::with_backend(Arc::clone(&backend) as Arc<dyn InputBackend>);
        let fired = stop.fire();
        assert_eq!(stop.state(), StopState::Stopped);
        assert!(stop.is_stopped());
        assert!(backend.pressed_keys().is_empty());
        assert!(fired.contains(&"release-all".to_owned()));
    }

    #[test]
    fn fire_is_idempotent_and_reset_restores_running() {
        let calls = Arc::new(std::sync::Mutex::new(0));
        let stop = EmergencyStop::new();
        let calls_ref = Arc::clone(&calls);
        stop.register("cleanup", move || *calls_ref.lock().expect("lock") += 1);
        assert_eq!(stop.fire().len(), 1);
        assert!(stop.fire().is_empty());
        assert_eq!(*calls.lock().expect("lock"), 1);
        stop.reset();
        assert_eq!(stop.state(), StopState::Running);
        assert_eq!(stop.fire().len(), 1);
        assert_eq!(*calls.lock().expect("lock"), 2);
    }

    #[test]
    fn debug_snapshot_reports_state_and_counts() {
        let stop = EmergencyStop::new();
        stop.register("cleanup", || {});
        let text = format!("{stop:?}");
        assert!(text.contains("Running"));
        assert!(text.contains("cleanups: 1"));
    }

    #[test]
    fn ctrl_f12_hotkey_triggers_registered_cleanups() {
        let stop = EmergencyStop::with_backend(Arc::new(MockBackend::default()));
        let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
        for name in ["宏", "罗盘", "手柄"] {
            let calls = Arc::clone(&calls);
            stop.register(name, move || calls.lock().expect("lock").push(name));
        }
        assert!(stop
            .handle_hotkey(Hotkey {
                control: true,
                key_code: 30,
            })
            .is_empty());
        assert_eq!(stop.state(), StopState::Running);

        let fired = stop.handle_hotkey(CTRL_F12);
        assert_eq!(fired, vec!["手柄", "罗盘", "宏", "release-all"]);
        assert_eq!(
            *calls.lock().expect("lock"),
            vec!["手柄", "罗盘", "宏"]
        );
        assert!(stop.is_stopped());
    }
}
