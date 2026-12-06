//! HUD 胶囊堆叠与出入场动画（复刻原版 0.9.7 / 1.1.0「胶囊堆叠、入场退场」）。
//!
//! 纯逻辑：维护胶囊列表与每条的进入/退出进度，输出可直接用于渲染的帧
//! （堆叠位置、纵向偏移、透明度）。渲染由 `overlay_d3d::draw_hud_stack` 负责。

/// 胶囊输入内容。
#[derive(Debug, Clone, PartialEq)]
pub struct CapsuleInput {
    /// 稳定标识（用于 diff；缺省时用 text）。
    pub id: String,
    pub text: String,
    pub detail: String,
    pub progress: Option<f32>,
}

impl CapsuleInput {
    pub fn new(id: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            detail: String::new(),
            progress: None,
        }
    }
}

/// 动画阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapsulePhase {
    Entering,
    Visible,
    Exiting,
}

/// 单条渲染帧。
#[derive(Debug, Clone, PartialEq)]
pub struct CapsuleFrame {
    pub id: String,
    pub text: String,
    pub detail: String,
    pub progress: Option<f32>,
    /// 堆叠序号（0 最上；退出中的胶囊不占位）。
    pub index: usize,
    /// 纵向偏移（入场从负值滑入，退场向上滑出）。
    pub offset_y: i32,
    /// 透明度 0..1。
    pub alpha: f32,
    pub phase: CapsulePhase,
}

/// 堆叠几何参数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StackGeometry {
    pub capsule_width: u32,
    pub capsule_height: u32,
    pub spacing: i32,
    /// 入场/退场滑动距离（像素）。
    pub slide_px: i32,
}

impl Default for StackGeometry {
    fn default() -> Self {
        Self {
            capsule_width: 360,
            capsule_height: 72,
            spacing: 8,
            slide_px: 12,
        }
    }
}

/// 计算第 `index` 条胶囊相对原点的纵向偏移。
pub fn stack_offset(index: usize, geometry: &StackGeometry) -> i32 {
    index as i32 * (geometry.capsule_height as i32 + geometry.spacing)
}

fn ease_out(progress: f32) -> f32 {
    let t = progress.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t)
}

#[derive(Debug, Clone)]
struct Item {
    input: CapsuleInput,
    phase: CapsulePhase,
    elapsed_ms: u64,
}

/// 胶囊堆叠动画器。
#[derive(Debug, Clone)]
pub struct StackAnimator {
    geometry: StackGeometry,
    enter_ms: u64,
    exit_ms: u64,
    items: Vec<Item>,
}

impl StackAnimator {
    pub fn new(geometry: StackGeometry, enter_ms: u64, exit_ms: u64) -> Self {
        Self {
            geometry,
            enter_ms: enter_ms.max(1),
            exit_ms: exit_ms.max(1),
            items: Vec::new(),
        }
    }

    pub fn geometry(&self) -> StackGeometry {
        self.geometry
    }

    /// 用新列表做 diff：新增进入、保留的更新内容、缺失的开始退场。
    pub fn set_items(&mut self, inputs: Vec<CapsuleInput>) {
        let mut next: Vec<Item> = Vec::with_capacity(inputs.len());
        let mut previous: Vec<Item> = std::mem::take(&mut self.items);
        for input in inputs {
            if let Some(position) = previous.iter().position(|item| item.input.id == input.id) {
                let mut item = previous.remove(position);
                item.input = input;
                if item.phase == CapsulePhase::Exiting {
                    item.phase = CapsulePhase::Entering;
                    item.elapsed_ms = 0;
                }
                next.push(item);
            } else {
                next.push(Item {
                    input,
                    phase: CapsulePhase::Entering,
                    elapsed_ms: 0,
                });
            }
        }
        for mut item in previous {
            if item.phase != CapsulePhase::Exiting {
                item.phase = CapsulePhase::Exiting;
                item.elapsed_ms = 0;
            }
            next.push(item);
        }
        self.items = next;
    }

    /// 推进时间；退场完成的条目被移除。
    pub fn tick(&mut self, delta_ms: u64) {
        for item in &mut self.items {
            item.elapsed_ms = item.elapsed_ms.saturating_add(delta_ms);
            match item.phase {
                CapsulePhase::Entering if item.elapsed_ms >= self.enter_ms => {
                    item.phase = CapsulePhase::Visible;
                    item.elapsed_ms = 0;
                }
                CapsulePhase::Exiting if item.elapsed_ms >= self.exit_ms => {
                    // 标记为完成，稍后统一清理（elapsed 保留用于判断）。
                }
                _ => {}
            }
        }
        self.items.retain(|item| {
            !(item.phase == CapsulePhase::Exiting && item.elapsed_ms >= self.exit_ms)
        });
    }

    /// 是否还有动画在进行（用于驱动线程/节流）。
    pub fn animating(&self) -> bool {
        self.items
            .iter()
            .any(|item| item.phase != CapsulePhase::Visible)
    }

    /// 当前帧：可见与入场/退场中的胶囊按堆叠顺序排列。
    pub fn frames(&self) -> Vec<CapsuleFrame> {
        let mut frames = Vec::with_capacity(self.items.len());
        let visible_count = self
            .items
            .iter()
            .filter(|item| item.phase != CapsulePhase::Exiting)
            .count();
        let mut index = 0usize;
        let mut exit_index = visible_count;
        for item in &self.items {
            let (offset_y, alpha) = match item.phase {
                CapsulePhase::Entering => {
                    let progress = ease_out(item.elapsed_ms as f32 / self.enter_ms as f32);
                    (
                        -((self.geometry.slide_px as f32) * (1.0 - progress)).round() as i32,
                        progress,
                    )
                }
                CapsulePhase::Visible => (0, 1.0),
                CapsulePhase::Exiting => {
                    let progress = ease_out(item.elapsed_ms as f32 / self.exit_ms as f32);
                    (
                        -((self.geometry.slide_px as f32) * progress).round() as i32,
                        1.0 - progress,
                    )
                }
            };
            let slot = if item.phase == CapsulePhase::Exiting {
                let slot = exit_index;
                exit_index += 1;
                slot
            } else {
                let slot = index;
                index += 1;
                slot
            };
            frames.push(CapsuleFrame {
                id: item.input.id.clone(),
                text: item.input.text.clone(),
                detail: item.input.detail.clone(),
                progress: item.input.progress,
                index: slot,
                offset_y,
                alpha,
                phase: item.phase,
            });
        }
        frames
    }
}

#[cfg(test)]
mod tests {
    use super::{stack_offset, CapsuleInput, CapsulePhase, StackAnimator, StackGeometry};

    fn animator() -> StackAnimator {
        StackAnimator::new(StackGeometry::default(), 100, 80)
    }

    fn input(id: &str, text: &str) -> CapsuleInput {
        CapsuleInput::new(id, text)
    }

    #[test]
    fn stack_offset_accumulates_height_and_spacing() {
        let geometry = StackGeometry::default();
        assert_eq!(stack_offset(0, &geometry), 0);
        assert_eq!(stack_offset(1, &geometry), 72 + 8);
        assert_eq!(stack_offset(2, &geometry), 2 * (72 + 8));
    }

    #[test]
    fn entering_slides_in_and_fades() {
        let mut stack = animator();
        stack.set_items(vec![input("a", "A")]);
        let frames = stack.frames();
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].phase, CapsulePhase::Entering);
        assert_eq!(frames[0].offset_y, -12);
        assert_eq!(frames[0].alpha, 0.0);
        stack.tick(50);
        let mid = stack.frames();
        assert!(mid[0].offset_y < 0);
        assert!(mid[0].alpha > 0.0 && mid[0].alpha < 1.0);
        stack.tick(60);
        let done = stack.frames();
        assert_eq!(done[0].phase, CapsulePhase::Visible);
        assert_eq!(done[0].offset_y, 0);
        assert_eq!(done[0].alpha, 1.0);
    }

    #[test]
    fn removal_animates_then_disappears() {
        let mut stack = animator();
        stack.set_items(vec![input("a", "A"), input("b", "B")]);
        stack.tick(200);
        assert_eq!(stack.frames().len(), 2);
        stack.set_items(vec![input("a", "A")]);
        assert_eq!(stack.frames()[1].phase, CapsulePhase::Exiting);
        stack.tick(90);
        assert_eq!(stack.frames().len(), 1);
        assert!(!stack.animating());
    }

    #[test]
    fn existing_items_update_without_reentering() {
        let mut stack = animator();
        stack.set_items(vec![input("a", "A")]);
        stack.tick(200);
        stack.set_items(vec![CapsuleInput {
            id: "a".to_owned(),
            text: "A2".to_owned(),
            detail: "细节".to_owned(),
            progress: Some(0.5),
        }]);
        let frames = stack.frames();
        assert_eq!(frames[0].phase, CapsulePhase::Visible);
        assert_eq!(frames[0].text, "A2");
        assert_eq!(frames[0].detail, "细节");
        assert_eq!(frames[0].progress, Some(0.5));
    }

    #[test]
    fn new_items_append_after_existing() {
        let mut stack = animator();
        stack.set_items(vec![input("a", "A")]);
        stack.tick(200);
        stack.set_items(vec![input("a", "A"), input("b", "B")]);
        let frames = stack.frames();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].index, 0);
        assert_eq!(frames[1].index, 1);
        assert_eq!(frames[1].phase, CapsulePhase::Entering);
    }

    #[test]
    fn exiting_items_do_not_take_slots() {
        let mut stack = animator();
        stack.set_items(vec![input("a", "A"), input("b", "B"), input("c", "C")]);
        stack.tick(200);
        stack.set_items(vec![input("a", "A"), input("c", "C")]);
        let frames = stack.frames();
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[2].id, "b");
        assert_eq!(frames[2].phase, CapsulePhase::Exiting);
        // 退出中的 b 不占位，c 仍是第 2 条。
        assert_eq!(frames[1].id, "c");
        assert_eq!(frames[1].index, 1);
    }
}
