//! HUD 跟随窗口（复刻原版 0.9.7 / 1.1.0「HUD 跟随游戏窗口 / 前后台切换」）。
//!
//! 纯决策：根据目标窗口矩形与当前前台窗口，算出下一步动作（平移 / 隐藏 / 重新显示）。
//! 真正移动覆盖层由调用方执行（`overlay_d3d::reposition`）。

/// 跟随目标。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FollowTarget {
    pub title: String,
    /// 相对目标窗口左上角的偏移。
    pub dx: i32,
    pub dy: i32,
    /// 目标不在前台时是否隐藏 HUD。
    pub hide_when_unfocused: bool,
}

/// 跟随动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowAction {
    /// 无需动作。
    None,
    /// 平移到新位置。
    Move(i32, i32),
    /// 隐藏。
    Hide,
    /// 从隐藏恢复并显示到新位置。
    Show(i32, i32),
}

/// 标题匹配：去首尾空白后精确比较。
pub fn title_matches(current: &str, target: &str) -> bool {
    current.trim() == target.trim()
}

/// 目标窗口左上角 + 偏移。
pub fn compute_position(window: (i32, i32, i32, i32), dx: i32, dy: i32) -> (i32, i32) {
    (window.0.saturating_add(dx), window.1.saturating_add(dy))
}

/// 跟随状态机。
#[derive(Debug, Clone)]
pub struct FollowTracker {
    target: FollowTarget,
    last: Option<(i32, i32)>,
    hidden: bool,
}

impl FollowTracker {
    pub fn new(target: FollowTarget) -> Self {
        Self {
            target,
            last: None,
            // 视为初始隐藏：首次 update 返回 Show，确保跟随时先把 HUD 显示出来。
            hidden: true,
        }
    }

    /// 标记覆盖层当前可见（用于跟随开始时已有绘制内容、不应再走一次 Show 的场景）。
    pub fn mark_visible(&mut self, position: Option<(i32, i32)>) {
        self.hidden = false;
        self.last = position;
    }

    #[cfg(test)]
    pub fn last_position(&self) -> Option<(i32, i32)> {
        self.last
    }

    #[cfg(test)]
    pub fn hidden(&self) -> bool {
        self.hidden
    }

    /// 根据目标窗口矩形（left,top,w,h）与前台标题算出下一步动作。
    pub fn update(
        &mut self,
        window: Option<(i32, i32, i32, i32)>,
        foreground: Option<&str>,
    ) -> FollowAction {
        let Some(rect) = window else {
            if self.hidden {
                return FollowAction::None;
            }
            self.hidden = true;
            return FollowAction::Hide;
        };
        let unfocused = self.target.hide_when_unfocused
            && foreground
                .map(|title| !title_matches(title, &self.target.title))
                .unwrap_or(true);
        if unfocused {
            if self.hidden {
                return FollowAction::None;
            }
            self.hidden = true;
            return FollowAction::Hide;
        }
        let position = compute_position(rect, self.target.dx, self.target.dy);
        if self.hidden {
            self.hidden = false;
            self.last = Some(position);
            return FollowAction::Show(position.0, position.1);
        }
        if self.last != Some(position) {
            self.last = Some(position);
            return FollowAction::Move(position.0, position.1);
        }
        FollowAction::None
    }
}

#[cfg(test)]
mod tests {
    use super::{compute_position, title_matches, FollowAction, FollowTarget, FollowTracker};

    fn tracker(hide_when_unfocused: bool) -> FollowTracker {
        FollowTracker::new(FollowTarget {
            title: "Game".to_owned(),
            dx: 10,
            dy: 20,
            hide_when_unfocused,
        })
    }

    const RECT: (i32, i32, i32, i32) = (100, 50, 800, 600);

    #[test]
    fn first_update_shows_at_window_offset() {
        let mut tracker = tracker(true);
        assert_eq!(
            tracker.update(Some(RECT), Some("Game")),
            FollowAction::Show(110, 70)
        );
        assert_eq!(tracker.last_position(), Some((110, 70)));
        assert_eq!(compute_position(RECT, 10, 20), (110, 70));
    }

    #[test]
    fn same_position_is_noop() {
        let mut tracker = tracker(false);
        let _ = tracker.update(Some(RECT), None);
        assert_eq!(tracker.update(Some(RECT), None), FollowAction::None);
    }

    #[test]
    fn moves_when_window_moves() {
        let mut tracker = tracker(false);
        let _ = tracker.update(Some(RECT), None);
        assert_eq!(
            tracker.update(Some((300, 200, 800, 600)), None),
            FollowAction::Move(310, 220)
        );
    }

    #[test]
    fn hides_on_focus_loss_and_shows_on_return() {
        let mut tracker = tracker(true);
        assert_eq!(
            tracker.update(Some(RECT), Some("Game")),
            FollowAction::Show(110, 70)
        );
        assert_eq!(tracker.update(Some(RECT), Some("Browser")), FollowAction::Hide);
        assert!(tracker.hidden());
        assert_eq!(tracker.update(Some(RECT), Some("Browser")), FollowAction::None);
        assert_eq!(tracker.update(Some(RECT), Some("Game")), FollowAction::Show(110, 70));
    }

    #[test]
    fn hides_when_target_window_disappears() {
        let mut tracker = tracker(false);
        let _ = tracker.update(Some(RECT), None);
        assert_eq!(tracker.update(None, None), FollowAction::Hide);
        assert_eq!(tracker.update(None, None), FollowAction::None);
    }

    #[test]
    fn mark_visible_makes_hide_policy_effective_on_first_tick() {
        let mut tracker = tracker(true);
        tracker.mark_visible(Some((500, 400)));
        assert!(!tracker.hidden());
        assert_eq!(tracker.update(Some(RECT), Some("Browser")), FollowAction::Hide);
    }

    #[test]
    fn mark_visible_skips_redundant_show() {
        let mut tracker = tracker(false);
        tracker.mark_visible(Some((110, 70)));
        assert_eq!(tracker.update(Some(RECT), None), FollowAction::None);
    }

    #[test]
    fn title_matching_trims() {
        assert!(title_matches(" Game ", "Game"));
        assert!(!title_matches("Game - 1.0", "Game"));
    }
}
