//! 手柄拓扑枚举（桩实现）：无驱动/无硬件时返回空列表，绝不 panic。

use serde::{Deserialize, Serialize};

/// 单个手柄节点。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GamepadInfo {
    pub id: String,
    pub name: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub connected: bool,
    pub xinput: bool,
}

/// 拓扑快照。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GamepadTopology {
    pub pads: Vec<GamepadInfo>,
    /// 驱动后端是否可用；默认构建恒为 false。
    pub driver_available: bool,
}

impl GamepadTopology {
    /// 当前已连接手柄数。
    pub fn connected_count(&self) -> usize {
        self.pads.iter().filter(|pad| pad.connected).count()
    }

    /// 第一个已连接手柄。
    pub fn first_connected(&self) -> Option<&GamepadInfo> {
        self.pads.iter().find(|pad| pad.connected)
    }
}

/// 枚举手柄；本环境无 HID/XInput 访问，返回空拓扑并标记驱动不可用。
pub fn enumerate() -> GamepadTopology {
    GamepadTopology {
        pads: Vec::new(),
        driver_available: false,
    }
}

/// 用注入的设备列表构造拓扑，仅供诊断与单测。
pub fn topology_from(pads: Vec<GamepadInfo>, driver_available: bool) -> GamepadTopology {
    GamepadTopology {
        pads,
        driver_available,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(id: &str, connected: bool) -> GamepadInfo {
        GamepadInfo {
            id: id.to_owned(),
            name: format!("手柄-{id}"),
            vendor_id: 0x1234,
            product_id: 0x5678,
            connected,
            xinput: true,
        }
    }

    #[test]
    fn enumeration_without_hardware_is_empty_and_safe() {
        let topology = enumerate();
        assert!(topology.pads.is_empty());
        assert!(!topology.driver_available);
        assert_eq!(topology.connected_count(), 0);
    }

    #[test]
    fn topology_counts_only_connected_pads() {
        let topology = topology_from(vec![pad("a", true), pad("b", false)], true);
        assert_eq!(topology.connected_count(), 1);
        assert_eq!(topology.first_connected().map(|p| p.id.as_str()), Some("a"));
    }
}
