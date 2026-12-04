//! 最近背包事件环形缓冲：为 TTS 回退与筛选提供最近一次装备文本。

/// 定长环形缓冲。
#[derive(Debug, Clone)]
pub struct InventoryRing {
    capacity: usize,
    items: Vec<String>,
}

impl InventoryRing {
    /// 新建；容量为 0 时按 1 处理。
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            items: Vec::new(),
        }
    }

    /// 记录一条装备播报文本。
    pub fn push(&mut self, text: impl Into<String>) {
        let text = text.into();
        if text.is_empty() {
            return;
        }
        self.items.push(text);
        while self.items.len() > self.capacity {
            self.items.remove(0);
        }
    }

    /// 最近一次文本。
    pub fn last(&self) -> Option<&str> {
        self.items.last().map(|text| text.as_str())
    }

    /// 当前条目数。
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// 全部条目（旧 → 新）。
    pub fn items(&self) -> &[String] {
        &self.items
    }
}

impl Default for InventoryRing {
    fn default() -> Self {
        Self::new(8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_last_item() {
        let mut ring = InventoryRing::new(3);
        ring.push("a");
        ring.push("b");
        assert_eq!(ring.last(), Some("b"));
    }

    #[test]
    fn drops_oldest_beyond_capacity() {
        let mut ring = InventoryRing::new(2);
        ring.push("a");
        ring.push("b");
        ring.push("c");
        assert_eq!(ring.items(), &["b".to_owned(), "c".to_owned()]);
        assert_eq!(ring.len(), 2);
    }

    #[test]
    fn ignores_empty_text() {
        let mut ring = InventoryRing::new(2);
        ring.push("");
        assert!(ring.is_empty());
    }

    #[test]
    fn zero_capacity_is_treated_as_one() {
        let mut ring = InventoryRing::new(0);
        ring.push("a");
        ring.push("b");
        assert_eq!(ring.items(), &["b".to_owned()]);
    }
}
