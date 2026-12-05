//! 输入事件录制与回放（对应规格 I1~I4）。

use std::sync::{Arc, Mutex};

use crate::backend_trait::{
    shared_clock, Clock, InputBackend, InputError, InputEvent, InputEventKind, RecordingSession,
    SystemClock,
};

/// 包装后端并记录每次操作及其时间戳。
#[derive(Debug)]
pub struct EventRecorder<B: InputBackend> {
    backend: B,
    events: Mutex<Vec<InputEvent>>,
    recording: Mutex<bool>,
    clock: Arc<dyn Clock>,
}

impl<B: InputBackend> EventRecorder<B> {
    /// 创建录制器。
    pub fn new(backend: B) -> Self {
        Self::with_clock(backend, shared_clock(SystemClock))
    }

    /// 使用指定时钟创建录制器。
    pub fn with_clock(backend: B, clock: Arc<dyn Clock>) -> Self {
        Self {
            backend,
            events: Mutex::new(Vec::new()),
            recording: Mutex::new(true),
            clock,
        }
    }

    /// 返回已录制事件。
    pub fn events(&self) -> Vec<InputEvent> {
        self.events.lock().unwrap_or_else(|error| error.into_inner()).clone()
    }

    /// 是否仍在录制。
    pub fn is_recording(&self) -> bool {
        *self.recording.lock().unwrap_or_else(|error| error.into_inner())
    }

    /// 停止录制，并自动补一条「全部按键释放」事件；重复调用不重复补事件。
    pub fn stop_recording(&self) -> Result<(), InputError> {
        if !self.is_recording() {
            return Ok(());
        }
        self.release_all()?;
        *self.recording.lock().unwrap_or_else(|error| error.into_inner()) = false;
        Ok(())
    }

    fn push(&self, event: InputEvent) {
        if !self.is_recording() {
            return;
        }
        self.events.lock().unwrap_or_else(|error| error.into_inner()).push(event);
    }

    fn stamp(&self, kind: InputEventKind, key_code: u16, x: i32, y: i32) -> InputEvent {
        InputEvent {
            kind,
            key_code,
            x,
            y,
            at_ms: self.clock.now_ms(),
        }
    }
}

impl<B: InputBackend> InputBackend for EventRecorder<B> {
    fn name(&self) -> &'static str {
        self.backend.name()
    }

    fn tap(&self, key_code: u16) -> Result<(), InputError> {
        self.backend.tap(key_code)?;
        self.push(self.stamp(InputEventKind::Tap, key_code, 0, 0));
        Ok(())
    }

    fn down(&self, key_code: u16) -> Result<(), InputError> {
        self.backend.down(key_code)?;
        self.push(self.stamp(InputEventKind::Down, key_code, 0, 0));
        Ok(())
    }

    fn up(&self, key_code: u16) -> Result<(), InputError> {
        self.backend.up(key_code)?;
        self.push(self.stamp(InputEventKind::Up, key_code, 0, 0));
        Ok(())
    }

    fn mouse_click(&self, button: u16, x: i32, y: i32) -> Result<(), InputError> {
        self.backend.mouse_click(button, x, y)?;
        self.push(self.stamp(InputEventKind::MouseClick, button, x, y));
        Ok(())
    }

    fn mouse_move(&self, x: i32, y: i32) -> Result<(), InputError> {
        self.backend.mouse_move(x, y)?;
        self.push(self.stamp(InputEventKind::MouseMove, 0, x, y));
        Ok(())
    }

    fn release_all(&self) -> Result<(), InputError> {
        self.backend.release_all()?;
        self.push(self.stamp(InputEventKind::ReleaseAll, 0, 0, 0));
        Ok(())
    }

    fn mouse_wheel(&self, delta: i32) -> Result<(), InputError> {
        self.backend.mouse_wheel(delta)?;
        self.push(self.stamp(InputEventKind::Wheel, 0, delta, 0));
        Ok(())
    }
}

impl<B: InputBackend> RecordingSession for EventRecorder<B> {
    fn stop_recording(&self) -> Result<(), InputError> {
        EventRecorder::stop_recording(self)
    }
}

/// 回放器：按相对时间缩放事件，并应用到目标后端。
#[derive(Debug, Clone, Default)]
pub struct EventReplayer {
    events: Vec<InputEvent>,
}

impl EventReplayer {
    /// 用录制事件创建回放器。
    pub fn new(events: Vec<InputEvent>) -> Self {
        Self { events }
    }

    /// 按 speed 缩放相对时间戳；speed 必须为正数，非法值按 0.01 处理。
    pub fn rescale(events: &[InputEvent], speed: f32) -> Vec<InputEvent> {
        let Some(origin) = events.first().map(|event| event.at_ms) else {
            return Vec::new();
        };
        let factor = speed.max(0.01);
        events
            .iter()
            .map(|event| InputEvent {
                at_ms: origin
                    + ((event.at_ms.saturating_sub(origin)) as f32 / factor).round() as u64,
                ..event.clone()
            })
            .collect()
    }

    /// 返回按 speed 缩放后的事件序列。
    pub fn replay(&self, speed: f32) -> Vec<InputEvent> {
        Self::rescale(&self.events, speed)
    }

    /// 将事件按序应用到目标后端。
    pub fn apply<B: InputBackend>(&self, backend: &B) -> Result<(), InputError> {
        for event in &self.events {
            match event.kind {
                InputEventKind::Tap => backend.tap(event.key_code)?,
                InputEventKind::Down => backend.down(event.key_code)?,
                InputEventKind::Up => backend.up(event.key_code)?,
                InputEventKind::MouseClick => {
                    backend.mouse_click(event.key_code, event.x, event.y)?;
                }
                InputEventKind::MouseMove => backend.mouse_move(event.x, event.y)?,
                InputEventKind::ReleaseAll => backend.release_all()?,
                InputEventKind::Wheel => backend.mouse_wheel(event.x)?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{EventReplayer, EventRecorder};
    use crate::backend_trait::{
        shared_clock, FakeClock, InputBackend, InputEvent, InputEventKind,
    };
    use crate::mock::MockBackend;
    use std::sync::Arc;

    fn clock_and_recorder() -> (Arc<FakeClock>, EventRecorder<MockBackend>) {
        let clock = Arc::new(FakeClock::new(1000));
        let backend = MockBackend::with_clock(clock.clone());
        let recorder = EventRecorder::with_clock(backend, clock.clone());
        (clock, recorder)
    }

    #[test]
    fn records_and_replays_mouse_wheel() {
        let (_clock, recorder) = clock_and_recorder();
        recorder.mouse_wheel(120).expect("wheel");
        let events = recorder.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, InputEventKind::Wheel);
        assert_eq!(events[0].x, 120);
        let replay = EventReplayer::new(events);
        let target = MockBackend::with_clock(Arc::new(FakeClock::new(0)));
        replay.apply(&target).expect("apply");
        assert!(target
            .events()
            .iter()
            .any(|event| event.kind == InputEventKind::Wheel && event.x == 120));
    }

    #[test]
    fn i1_recorder_captures_timestamped_sequence() {
        let (clock, recorder) = clock_and_recorder();
        recorder.tap(30).expect("tap");
        clock.advance_ms(1);
        recorder.down(16).expect("down");
        clock.advance_ms(1);
        recorder.mouse_click(1, 100, 200).expect("click");
        clock.advance_ms(1);
        recorder.up(16).expect("up");
        let events = recorder.events();
        let kinds: Vec<InputEventKind> = events.iter().map(|event| event.kind).collect();
        assert_eq!(
            kinds,
            vec![
                InputEventKind::Tap,
                InputEventKind::Down,
                InputEventKind::MouseClick,
                InputEventKind::Up
            ]
        );
        assert_eq!(
            events.iter().map(|event| event.at_ms).collect::<Vec<_>>(),
            vec![1000, 1001, 1002, 1003]
        );
        assert_eq!(events[2].key_code, 1);
        assert_eq!((events[2].x, events[2].y), (100, 200));
    }

    #[test]
    fn i2_replay_is_idempotent_on_fresh_backend() {
        let (clock, recorder) = clock_and_recorder();
        recorder.tap(30).expect("tap");
        clock.advance_ms(2);
        recorder.down(16).expect("down");
        recorder.up(16).expect("up");
        let original = recorder.events();

        let target_clock = FakeClock::new(0);
        let target = MockBackend::with_clock(shared_clock(target_clock));
        let replayer = EventReplayer::new(original.clone());
        replayer.apply(&target).expect("apply");
        let replayed = replayer.replay(1.0);
        assert_eq!(replayed, original);
        let target_events = target.events();
        assert_eq!(target_events.len(), original.len());
        for (source, applied) in original.iter().zip(target_events.iter()) {
            assert_eq!(source.kind, applied.kind);
            assert_eq!(source.key_code, applied.key_code);
        }
    }

    #[test]
    fn i3_speed_scales_relative_timestamps() {
        let events = vec![
            InputEvent::key(InputEventKind::Tap, 30, 1000),
            InputEvent::key(InputEventKind::Down, 16, 1010),
            InputEvent::key(InputEventKind::Up, 16, 1020),
        ];
        let scaled = EventReplayer::rescale(&events, 2.0);
        assert_eq!(
            scaled.iter().map(|event| event.at_ms).collect::<Vec<_>>(),
            vec![1000, 1005, 1010]
        );
        assert_eq!(
            scaled.iter().map(|event| event.key_code).collect::<Vec<_>>(),
            vec![30, 16, 16]
        );
        assert!(EventReplayer::rescale(&[], 2.0).is_empty());
    }

    #[test]
    fn stop_recording_is_idempotent() {
        let (_clock, recorder) = clock_and_recorder();
        recorder.tap(30).expect("tap");
        recorder.stop_recording().expect("first stop");
        recorder.stop_recording().expect("second stop");
        recorder.tap(31).expect("tap after stop");
        assert_eq!(
            recorder
                .events()
                .iter()
                .filter(|event| event.kind == InputEventKind::ReleaseAll)
                .count(),
            1
        );
        assert_eq!(recorder.events().len(), 2);
    }

    #[test]
    fn i4_emergency_stop_appends_release_all_and_replay_is_clean() {
        let (clock, recorder) = clock_and_recorder();
        recorder.down(16).expect("down");
        clock.advance_ms(1);
        recorder.tap(30).expect("tap");

        let recorder = Arc::new(recorder);
        let stop = crate::EmergencyStop::new();
        stop.register_recorder(recorder.clone());
        let fired = stop.handle_hotkey(crate::CTRL_F12);
        assert!(stop.is_stopped());
        assert_eq!(fired, vec!["recording-stopped".to_owned()]);
        assert!(!recorder.is_recording());

        let events = recorder.events();
        assert_eq!(events.last().expect("last").kind, InputEventKind::ReleaseAll);
        assert_eq!(events.last().expect("last").at_ms, 1001);

        let target = MockBackend::default();
        let replayer = EventReplayer::new(events);
        replayer.apply(&target).expect("apply");
        assert!(target.pressed_keys().is_empty());
    }
}
