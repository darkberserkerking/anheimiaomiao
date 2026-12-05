//! 内存输入后端：记录全部事件与当前按下状态，供序列与时序断言。

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use crate::backend_trait::{
    shared_clock, Clock, InputBackend, InputError, InputEvent, InputEventKind, SystemClock,
};

/// 记录型输入后端。
#[derive(Debug)]
pub struct MockBackend {
    events: Mutex<Vec<InputEvent>>,
    pressed: Mutex<HashSet<u16>>,
    texts: Mutex<Vec<String>>,
    clock: Arc<dyn Clock>,
}

impl Default for MockBackend {
    fn default() -> Self {
        Self::with_clock(shared_clock(SystemClock))
    }
}

impl MockBackend {
    /// 使用指定时钟创建后端。
    pub fn with_clock(clock: Arc<dyn Clock>) -> Self {
        Self {
            events: Mutex::new(Vec::new()),
            pressed: Mutex::new(HashSet::new()),
            texts: Mutex::new(Vec::new()),
            clock,
        }
    }

    /// 返回已记录事件。
    pub fn events(&self) -> Vec<InputEvent> {
        self.events.lock().unwrap_or_else(|error| error.into_inner()).clone()
    }

    /// 返回仍按下的键码（升序）。
    pub fn pressed_keys(&self) -> Vec<u16> {
        let mut keys: Vec<u16> = self
            .pressed
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .copied()
            .collect();
        keys.sort_unstable();
        keys
    }

    /// 已记录的文本输入（按调用顺序）。
    pub fn typed_texts(&self) -> Vec<String> {
        self.texts.lock().unwrap_or_else(|error| error.into_inner()).clone()
    }

    /// 清空记录与按下状态。
    pub fn clear(&self) {
        self.events.lock().unwrap_or_else(|error| error.into_inner()).clear();
        self.pressed.lock().unwrap_or_else(|error| error.into_inner()).clear();
        self.texts.lock().unwrap_or_else(|error| error.into_inner()).clear();
    }

    fn push(&self, event: InputEvent) {
        self.events.lock().unwrap_or_else(|error| error.into_inner()).push(event);
    }
}

impl InputBackend for MockBackend {
    fn name(&self) -> &'static str {
        "mock"
    }

    fn tap(&self, key_code: u16) -> Result<(), InputError> {
        if key_code == 0 {
            return Err(InputError::InvalidKey(key_code));
        }
        self.push(InputEvent::key(
            InputEventKind::Tap,
            key_code,
            self.clock.now_ms(),
        ));
        Ok(())
    }

    fn down(&self, key_code: u16) -> Result<(), InputError> {
        if key_code == 0 {
            return Err(InputError::InvalidKey(key_code));
        }
        self.pressed.lock().unwrap_or_else(|error| error.into_inner()).insert(key_code);
        self.push(InputEvent::key(
            InputEventKind::Down,
            key_code,
            self.clock.now_ms(),
        ));
        Ok(())
    }

    fn up(&self, key_code: u16) -> Result<(), InputError> {
        if key_code == 0 {
            return Err(InputError::InvalidKey(key_code));
        }
        self.pressed.lock().unwrap_or_else(|error| error.into_inner()).remove(&key_code);
        self.push(InputEvent::key(
            InputEventKind::Up,
            key_code,
            self.clock.now_ms(),
        ));
        Ok(())
    }

    fn mouse_wheel(&self, delta: i32) -> Result<(), InputError> {
        self.push(InputEvent::mouse(
            InputEventKind::Wheel,
            0,
            delta,
            0,
            self.clock.now_ms(),
        ));
        Ok(())
    }

    fn type_text(&self, text: &str, _interval_ms: u64) -> Result<(), InputError> {
        if text.is_empty() {
            return Err(InputError::Blocked("文本不能为空".to_owned()));
        }
        self.texts
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(text.to_owned());
        Ok(())
    }

    fn mouse_click(&self, button: u16, x: i32, y: i32) -> Result<(), InputError> {
        self.push(InputEvent::mouse(
            InputEventKind::MouseClick,
            button,
            x,
            y,
            self.clock.now_ms(),
        ));
        Ok(())
    }

    fn mouse_move(&self, x: i32, y: i32) -> Result<(), InputError> {
        self.push(InputEvent::mouse(
            InputEventKind::MouseMove,
            0,
            x,
            y,
            self.clock.now_ms(),
        ));
        Ok(())
    }

    fn release_all(&self) -> Result<(), InputError> {
        self.pressed.lock().unwrap_or_else(|error| error.into_inner()).clear();
        self.push(InputEvent::key(
            InputEventKind::ReleaseAll,
            0,
            self.clock.now_ms(),
        ));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::MockBackend;
    use crate::backend_trait::{FakeClock, InputBackend, InputError, InputEventKind};
    use std::sync::Arc;

    #[test]
    fn mock_records_timeline_with_injected_clock() {
        let clock = Arc::new(FakeClock::new(1000));
        let backend = MockBackend::with_clock(clock.clone());
        backend.tap(30).expect("tap");
        clock.advance_ms(2);
        backend.down(16).expect("down");
        clock.advance_ms(3);
        backend.up(16).expect("up");
        let events = backend.events();
        assert_eq!(events.len(), 3);
        assert_eq!(
            events.iter().map(|event| event.at_ms).collect::<Vec<_>>(),
            vec![1000, 1002, 1005]
        );
        assert_eq!(
            events.iter().map(|event| event.kind).collect::<Vec<_>>(),
            vec![
                InputEventKind::Tap,
                InputEventKind::Down,
                InputEventKind::Up
            ]
        );
    }

    #[test]
    fn mock_tracks_pressed_keys_and_release_all() {
        let backend = MockBackend::default();
        backend.down(16).expect("down shift");
        backend.down(30).expect("down a");
        assert_eq!(backend.pressed_keys(), vec![16, 30]);
        backend.up(16).expect("up shift");
        assert_eq!(backend.pressed_keys(), vec![30]);
        backend.release_all().expect("release");
        assert!(backend.pressed_keys().is_empty());
        assert_eq!(
            backend.events().last().expect("last").kind,
            InputEventKind::ReleaseAll
        );
    }

    #[test]
    fn mock_records_mouse_coordinates() {
        let backend = MockBackend::default();
        backend.mouse_click(1, 120, 240).expect("click");
        backend.mouse_move(130, 250).expect("move");
        let events = backend.events();
        assert_eq!((events[0].x, events[0].y), (120, 240));
        assert_eq!((events[1].x, events[1].y), (130, 250));
    }

    #[test]
    fn combo_timeline_matches_expected_sequence_at_ms_precision() {
        let clock = Arc::new(FakeClock::new(5000));
        let backend = MockBackend::with_clock(clock.clone());
        // 连招：Shift 按下 -> A 单击 -> 鼠标点击 -> A 释放 -> Shift 释放。
        backend.down(16).expect("shift down");
        clock.advance_ms(1);
        backend.tap(30).expect("a tap");
        clock.advance_ms(2);
        backend.mouse_click(1, 320, 240).expect("click");
        clock.advance_ms(1);
        backend.up(30).expect("a up");
        clock.advance_ms(1);
        backend.up(16).expect("shift up");

        let events = backend.events();
        let actual: Vec<(InputEventKind, u16, i32, i32, u64)> = events
            .iter()
            .map(|event| {
                (
                    event.kind,
                    event.key_code,
                    event.x,
                    event.y,
                    event.at_ms,
                )
            })
            .collect();
        let expected = vec![
            (InputEventKind::Down, 16, 0, 0, 5000),
            (InputEventKind::Tap, 30, 0, 0, 5001),
            (InputEventKind::MouseClick, 1, 320, 240, 5003),
            (InputEventKind::Up, 30, 0, 0, 5004),
            (InputEventKind::Up, 16, 0, 0, 5005),
        ];
        assert_eq!(actual, expected, "连招时间线与预期不一致");
        assert!(backend.pressed_keys().is_empty());
    }

    #[test]
    fn mock_rejects_zero_key_code() {
        let backend = MockBackend::default();
        assert_eq!(backend.tap(0), Err(InputError::InvalidKey(0)));
        assert!(backend.events().is_empty());
    }
}
