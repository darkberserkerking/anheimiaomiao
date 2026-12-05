//! 视觉触发器观察器：颜色/文字/图像采样与连续帧去抖。

use anhei_miaomiao_vision::{Region, VisionBackend};

use crate::timing::TriggerLimit;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// 触发源类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TriggerKind {
    Color,
    Text,
    Image,
}

/// 触发配置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggerSpec {
    pub kind: TriggerKind,
    /// 颜色触发为 `r,g,b`；文字/图像触发为匹配文本或模板名。
    pub value: String,
    pub region: Region,
    pub timeout_ms: u64,
}

impl Default for TriggerSpec {
    fn default() -> Self {
        Self {
            kind: TriggerKind::Color,
            value: "255,0,0".to_owned(),
            region: Region::full(1280, 800),
            timeout_ms: 100,
        }
    }
}

/// 一次触发事件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggerEvent {
    pub kind: TriggerKind,
    pub value: String,
    pub detail: String,
}

/// 观察器：连续相同采样不重复触发。
#[derive(Debug, Clone, Default)]
pub struct Observer {
    spec: TriggerSpec,
    previous: Option<String>,
    limit: Option<TriggerLimit>,
}

impl Observer {
    /// 创建观察器。
    pub fn new(spec: TriggerSpec) -> Self {
        Self {
            spec,
            previous: None,
            limit: None,
        }
    }

    /// 带触发限制（次数 / 定时停止）的观察器。
    pub fn with_limit(spec: TriggerSpec, limit: TriggerLimit) -> Self {
        Self {
            spec,
            previous: None,
            limit: Some(limit),
        }
    }

    /// 当前配置。
    pub fn spec(&self) -> &TriggerSpec {
        &self.spec
    }

    /// 采样一次；命中且与上一帧不同才返回事件。
    pub fn sample(&mut self, vision: &dyn VisionBackend) -> Option<TriggerEvent> {
        let observation = match self.spec.kind {
            TriggerKind::Color => {
                let color = vision.color(0, 0, Duration::from_millis(self.spec.timeout_ms));
                color.map(|color| format!("{},{},{}", color.r, color.g, color.b))
            }
            TriggerKind::Text => vision
                .find_text(
                    &self.spec.value,
                    self.spec.region,
                    Duration::from_millis(self.spec.timeout_ms),
                )
                .map(|found| format!("{},{}", found.x, found.y)),
            TriggerKind::Image => vision
                .find_image(
                    &self.spec.value,
                    self.spec.region,
                    Duration::from_millis(self.spec.timeout_ms),
                )
                .map(|found| format!("{},{}", found.x, found.y)),
        };
        let observation = observation?;
        if !self.spec.value.is_empty()
            && self.spec.kind == TriggerKind::Color
            && observation != self.spec.value
        {
            self.previous = Some(observation);
            return None;
        }
        if self.previous.as_deref() == Some(observation.as_str()) {
            return None;
        }
        self.previous = Some(observation.clone());
        if let Some(limit) = self.limit.as_mut() {
            if !limit.allow(Instant::now()) {
                return None;
            }
        }
        Some(TriggerEvent {
            kind: self.spec.kind,
            value: self.spec.value.clone(),
            detail: observation,
        })
    }

    /// 清空去抖状态。
    pub fn reset(&mut self) {
        self.previous = None;
    }
}

#[cfg(test)]
mod tests {
    use super::{Observer, TriggerKind, TriggerSpec};
    use anhei_miaomiao_vision::{Found, PixelColor, Region, StubResponses, StubVision};

    fn color_observer() -> (Observer, StubVision) {
        let observer = Observer::new(TriggerSpec {
            kind: TriggerKind::Color,
            value: "255,0,0".to_owned(),
            region: Region::full(100, 100),
            timeout_ms: 10,
        });
        let vision = StubVision::new(StubResponses {
            color: Some(PixelColor { r: 255, g: 0, b: 0 }),
            ..StubResponses::default()
        });
        (observer, vision)
    }

    #[test]
    fn w4_matching_frame_triggers_once() {
        let (mut observer, vision) = color_observer();
        let event = observer.sample(&vision).expect("trigger");
        assert_eq!(event.kind, TriggerKind::Color);
        assert_eq!(event.value, "255,0,0");
    }

    #[test]
    fn w4_same_frame_does_not_trigger_twice() {
        let (mut observer, vision) = color_observer();
        assert!(observer.sample(&vision).is_some());
        assert!(observer.sample(&vision).is_none());
    }

    #[test]
    fn changed_frame_triggers_again_after_reset() {
        let (mut observer, vision) = color_observer();
        assert!(observer.sample(&vision).is_some());
        observer.reset();
        assert!(observer.sample(&vision).is_some());
    }

    #[test]
    fn non_matching_color_is_ignored() {
        let (mut observer, _vision) = color_observer();
        let vision = StubVision::new(StubResponses {
            color: Some(PixelColor { r: 0, g: 255, b: 0 }),
            ..StubResponses::default()
        });
        assert!(observer.sample(&vision).is_none());
    }

    #[test]
    fn limited_observer_stops_after_max_fires() {
        use crate::timing::TriggerLimit;
        let (mut observer, vision) = color_observer();
        let spec = observer.spec().clone();
        let mut limited = Observer::with_limit(spec, TriggerLimit::new(Some(2), None));
        assert!(limited.sample(&vision).is_some());
        limited.reset();
        assert!(limited.sample(&vision).is_some());
        limited.reset();
        assert!(limited.sample(&vision).is_none());
        let _ = &mut observer;
    }

    #[test]
    fn text_trigger_uses_found_coordinates() {
        let mut observer = Observer::new(TriggerSpec {
            kind: TriggerKind::Text,
            value: "确认".to_owned(),
            region: Region::full(100, 100),
            timeout_ms: 10,
        });
        let vision = StubVision::new(StubResponses {
            text: Some(Found::at(12.0, 34.0, 1.0)),
            ..StubResponses::default()
        });
        let event = observer.sample(&vision).expect("trigger");
        assert!(event.detail.contains("12"));
        assert!(observer.sample(&vision).is_none());
    }
}
