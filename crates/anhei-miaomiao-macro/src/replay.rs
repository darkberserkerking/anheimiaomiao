//! 键鼠录制回放引擎（复刻原版 1.0.0/1.2.6「录制真实键鼠操作并按原时序回放」）。
//!
//! `ReplayPlan` 把录制事件按速度缩放并归零到相对时间，支持：
//! - 绝对时间推进（`next_due`）不重复下发；
//! - 阻塞回放（`play`）：按事件间隔调用注入的 sleep，事件之间可随时取消；
//! - 回放事件到任意 `InputBackend`（含滚轮/鼠标移动/释放全部）。

use anhei_miaomiao_input::{EventReplayer, InputBackend, InputError, InputEvent, InputEventKind};

/// 一次回放计划。
#[derive(Debug, Clone, Default)]
pub struct ReplayPlan {
    events: Vec<InputEvent>,
    cursor: usize,
}

impl ReplayPlan {
    /// 用录制事件创建计划；`speed` 为回放速度（1.0 原速，2.0 两倍速）。
    ///
    /// 时间戳会缩放到相对第一次事件的毫秒数（首事件固定为 0）。
    pub fn from_recording(events: &[InputEvent], speed: f32) -> Self {
        let mut rescaled = EventReplayer::rescale(events, speed);
        if let Some(origin) = rescaled.first().map(|event| event.at_ms) {
            for event in &mut rescaled {
                event.at_ms = event.at_ms.saturating_sub(origin);
            }
        }
        Self {
            events: rescaled,
            cursor: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// 计划总时长（最后一个事件的时间戳）。
    pub fn duration_ms(&self) -> u64 {
        self.events.last().map(|event| event.at_ms).unwrap_or(0)
    }

    /// 相对时间表：`(at_ms, kind 名)`，便于调试/前端展示。
    pub fn schedule(&self) -> Vec<(u64, &'static str)> {
        self.events
            .iter()
            .map(|event| (event.at_ms, kind_name(event.kind)))
            .collect()
    }

    /// 推进到 `elapsed_ms`，返回本次到期事件（重复调用不会重复返回）。
    pub fn next_due(&mut self, elapsed_ms: u64) -> Option<InputEvent> {
        let event = self.events.get(self.cursor)?;
        if event.at_ms > elapsed_ms {
            return None;
        }
        self.cursor += 1;
        Some(event.clone())
    }

    /// 回放全部事件：按间隔调用 `sleep_ms`，每个事件前检查取消；`sleep_ms` 之后再次检查，
    /// 保证“取消随时生效”。返回实际下发的事件数。
    pub fn play<B: InputBackend>(
        &mut self,
        backend: &B,
        should_cancel: &dyn Fn() -> bool,
        sleep_ms: &dyn Fn(u64),
    ) -> Result<usize, InputError> {
        let mut applied = 0usize;
        let mut last_at = 0u64;
        while self.cursor < self.events.len() {
            if should_cancel() {
                break;
            }
            let event = self.events[self.cursor].clone();
            let wait = event.at_ms.saturating_sub(last_at);
            if wait > 0 {
                sleep_ms(wait);
                if should_cancel() {
                    break;
                }
            }
            apply_event(backend, &event)?;
            last_at = event.at_ms;
            self.cursor += 1;
            applied += 1;
        }
        Ok(applied)
    }

    /// 复位回放游标（可重复回放）。
    pub fn reset(&mut self) {
        self.cursor = 0;
    }
}

/// 把单个录制事件下发到后端。
pub fn apply_event(backend: &dyn InputBackend, event: &InputEvent) -> Result<(), InputError> {
    match event.kind {
        InputEventKind::Tap => backend.tap(event.key_code),
        InputEventKind::Down => backend.down(event.key_code),
        InputEventKind::Up => backend.up(event.key_code),
        InputEventKind::MouseClick => backend.mouse_click(event.key_code, event.x, event.y),
        InputEventKind::MouseMove => backend.mouse_move(event.x, event.y),
        InputEventKind::Wheel => backend.mouse_wheel(event.x),
        InputEventKind::ReleaseAll => backend.release_all(),
    }
}

fn kind_name(kind: InputEventKind) -> &'static str {
    match kind {
        InputEventKind::Tap => "tap",
        InputEventKind::Down => "down",
        InputEventKind::Up => "up",
        InputEventKind::MouseClick => "mouseClick",
        InputEventKind::MouseMove => "mouseMove",
        InputEventKind::Wheel => "wheel",
        InputEventKind::ReleaseAll => "releaseAll",
    }
}

#[cfg(test)]
mod tests {
    use super::ReplayPlan;
    use anhei_miaomiao_input::{InputEvent, InputEventKind, MockBackend};
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn recording() -> Vec<InputEvent> {
        vec![
            InputEvent {
                kind: InputEventKind::Down,
                key_code: 16,
                x: 0,
                y: 0,
                at_ms: 1000,
            },
            InputEvent {
                kind: InputEventKind::Tap,
                key_code: 81,
                x: 0,
                y: 0,
                at_ms: 1010,
            },
            InputEvent {
                kind: InputEventKind::Wheel,
                key_code: 0,
                x: 120,
                y: 0,
                at_ms: 1020,
            },
        ]
    }

    #[test]
    fn speed_scales_and_zeroes_timeline() {
        let plan = ReplayPlan::from_recording(&recording(), 2.0);
        assert_eq!(plan.len(), 3);
        assert_eq!(plan.duration_ms(), 10);
        assert_eq!(
            plan.schedule(),
            vec![(0, "down"), (5, "tap"), (10, "wheel")]
        );
    }

    #[test]
    fn play_applies_in_order_with_waits() {
        let mut plan = ReplayPlan::from_recording(&recording(), 2.0);
        let backend = MockBackend::default();
        let sleeps = std::sync::Mutex::new(Vec::new());
        let applied = plan
            .play(&backend, &|| false, &|ms| {
                sleeps.lock().expect("lock").push(ms);
            })
            .expect("play");
        assert_eq!(applied, 3);
        assert_eq!(*sleeps.lock().expect("lock"), vec![5, 5]);
        let events = backend.events();
        assert_eq!(events[0].kind, InputEventKind::Down);
        assert_eq!(events[1].kind, InputEventKind::Tap);
        assert_eq!(events[2].kind, InputEventKind::Wheel);
        assert_eq!(events[2].x, 120);
    }

    #[test]
    fn cancel_stops_between_events() {
        let mut plan = ReplayPlan::from_recording(&recording(), 1.0);
        let backend = MockBackend::default();
        let calls = AtomicUsize::new(0);
        let applied = plan
            .play(&backend, &|| calls.fetch_add(1, Ordering::SeqCst) >= 1, &|_| {})
            .expect("play");
        assert_eq!(applied, 1);
        assert_eq!(plan.cursor(), 1);
        assert_eq!(backend.events().len(), 1);
    }

    #[test]
    fn next_due_never_repeats() {
        let mut plan = ReplayPlan::from_recording(&recording(), 1.0);
        assert_eq!(plan.next_due(0).expect("first").at_ms, 0);
        assert!(plan.next_due(4).is_none());
        assert_eq!(plan.next_due(10).expect("second").at_ms, 10);
        assert_eq!(plan.next_due(20).expect("third").kind, InputEventKind::Wheel);
        assert!(plan.next_due(1000).is_none());
    }

    #[test]
    fn empty_recording_plays_zero() {
        let mut plan = ReplayPlan::from_recording(&[], 1.0);
        assert!(plan.is_empty());
        let backend = MockBackend::default();
        assert_eq!(plan.play(&backend, &|| false, &|_| {}).expect("play"), 0);
    }
}
