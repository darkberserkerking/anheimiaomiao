//! 时间相关能力：随机延迟（复刻原版 1.6.2「延迟节点支持随机延迟」）与
//! 触发限流（复刻原版 0.9.3/0.9.4「按次数执行 / 无限循环 / 定时停止」）。
//!
//! 纯逻辑，时间由调用方传入 `Instant`，便于单测。

use std::time::{Duration, Instant};

/// 生成 `min..=max` 之间的随机延迟（毫秒）。`seed` 由调用方提供，便于测试可复现。
pub fn random_delay_ms(min_ms: u64, max_ms: u64, seed: u64) -> u64 {
    let (low, high) = if min_ms <= max_ms {
        (min_ms, max_ms)
    } else {
        (max_ms, min_ms)
    };
    let low = low.min(60_000);
    let high = high.min(60_000);
    if high == low {
        return low;
    }
    let span = high - low + 1;
    // xorshift64*：不引入 rand 依赖，序列足够打散。
    let mut state = seed | 1;
    state ^= state >> 12;
    state ^= state << 25;
    state ^= state >> 27;
    low + state.wrapping_mul(0x2545_F491_4F6C_DD1D) % span
}

/// 触发器执行限制：最多执行 `max_fires` 次，或最多持续 `window` 时长。
#[derive(Debug, Clone)]
pub struct TriggerLimit {
    max_fires: Option<u64>,
    window: Option<Duration>,
    fired: u64,
    started: Option<Instant>,
}

impl TriggerLimit {
    /// `max_fires = None` 表示不限次数（无限循环）；`window = None` 表示不限时长。
    pub fn new(max_fires: Option<u64>, window: Option<Duration>) -> Self {
        Self {
            max_fires,
            window,
            fired: 0,
            started: None,
        }
    }

    /// 是否允许本次触发；同一时刻重复调用会持续放行直到次数/时长用尽。
    pub fn allow(&mut self, now: Instant) -> bool {
        match self.started {
            Some(started) => {
                if let Some(window) = self.window {
                    if now.duration_since(started) > window {
                        return false;
                    }
                }
            }
            None => self.started = Some(now),
        }
        if let Some(max) = self.max_fires {
            if self.fired >= max {
                return false;
            }
        }
        self.fired += 1;
        true
    }

    pub fn fired(&self) -> u64 {
        self.fired
    }

    pub fn stopped(&mut self) {
        self.fired = self.max_fires.unwrap_or(u64::MAX);
        self.started = self.window.map(|window| Instant::now() - window - Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::{random_delay_ms, TriggerLimit};
    use std::time::{Duration, Instant};

    #[test]
    fn random_delay_stays_within_bounds() {
        for seed in 0..200u64 {
            let value = random_delay_ms(10, 20, seed);
            assert!((10..=20).contains(&value), "seed={seed} value={value}");
        }
        assert_eq!(random_delay_ms(5, 5, 42), 5);
        // 参数写反也能自动纠正。
        assert!((10..=20).contains(&random_delay_ms(20, 10, 7)));
    }

    #[test]
    fn random_delay_clamps_to_sixty_seconds() {
        assert!(random_delay_ms(0, 10_000_000, 1) <= 60_000);
    }

    #[test]
    fn trigger_limit_counts() {
        let now = Instant::now();
        let mut limit = TriggerLimit::new(Some(2), None);
        assert!(limit.allow(now));
        assert!(limit.allow(now));
        assert!(!limit.allow(now));
        assert_eq!(limit.fired(), 2);
    }

    #[test]
    fn trigger_limit_infinite() {
        let now = Instant::now();
        let mut limit = TriggerLimit::new(None, None);
        for _ in 0..100 {
            assert!(limit.allow(now));
        }
        assert_eq!(limit.fired(), 100);
    }

    #[test]
    fn trigger_limit_window_stops() {
        let start = Instant::now();
        let mut limit = TriggerLimit::new(None, Some(Duration::from_millis(100)));
        assert!(limit.allow(start));
        assert!(limit.allow(start + Duration::from_millis(50)));
        assert!(!limit.allow(start + Duration::from_millis(150)));
    }
}
