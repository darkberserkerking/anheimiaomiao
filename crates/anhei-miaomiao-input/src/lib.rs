//! 输入抽象层：统一时间线、默认后端、录制回放与急停注册中心。
//!
//! 默认实现全部在内存中运行，不触碰真实输入设备或任何外部服务。

pub mod backend_trait;
pub mod emergency_stop;
pub mod mock;
pub mod recorder;
pub mod standard;

pub use backend_trait::{
    shared_clock, Clock, FakeClock, InputBackend, InputError, InputEvent, InputEventKind,
    RecordingSession, SystemClock,
};
pub use emergency_stop::{EmergencyStop, Hotkey, StopState, CTRL_F12};
pub use mock::MockBackend;
pub use recorder::{EventReplayer, EventRecorder};
pub use standard::{ProcessTarget, StandardBackend, STANDARD_BACKEND_NAME};

/// crate 标识。
pub const CRATE_ID: &str = "anhei-miaomiao-input";

#[cfg(test)]
mod tests {
    use super::{InputEvent, InputEventKind};

    #[test]
    fn input_event_serializes_with_camel_case_fields() {
        let event = InputEvent::mouse(InputEventKind::MouseClick, 1, 5, 6, 42);
        let json = serde_json::to_value(&event).expect("serialize");
        assert_eq!(json["keyCode"], 1);
        assert_eq!(json["atMs"], 42);
        assert_eq!(json["kind"], "mouseClick");
    }
}
