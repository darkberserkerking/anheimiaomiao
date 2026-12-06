//! HUD 帧去重（复刻原版 0.9.1/0.9.4/0.9.5「降低 HUD 空闲刷新开销」）。
//!
//! 同一位置、同一尺寸、像素完全相同的帧不再提交给窗口，避免空转刷新；
//! 位置/尺寸/内容任一变化都会重新呈现。

/// 一帧的签名。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameStamp {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub hash: u64,
}

/// FNV-1a 64 位哈希（对像素足够快，碰撞概率可接受）。
pub fn hash_pixels(pixels: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in pixels {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// 构造帧签名。
pub fn stamp(x: i32, y: i32, width: u32, height: u32, pixels: &[u8]) -> FrameStamp {
    FrameStamp {
        x,
        y,
        width,
        height,
        hash: hash_pixels(pixels),
    }
}

/// 是否需要呈现：与上一帧签名不同才呈现。
pub fn should_present(previous: Option<&FrameStamp>, next: &FrameStamp) -> bool {
    previous != Some(next)
}

#[cfg(test)]
mod tests {
    use super::{hash_pixels, should_present, stamp};

    #[test]
    fn fnv_known_vectors() {
        assert_eq!(hash_pixels(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(hash_pixels(b"a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn identical_frame_is_skipped() {
        let previous = stamp(0, 0, 4, 4, &[1, 2, 3, 4]);
        let next = stamp(0, 0, 4, 4, &[1, 2, 3, 4]);
        assert!(!should_present(Some(&previous), &next));
    }

    #[test]
    fn content_position_and_size_changes_present() {
        let previous = stamp(0, 0, 4, 4, &[1, 2, 3, 4]);
        assert!(should_present(Some(&previous), &stamp(0, 0, 4, 4, &[1, 2, 3, 5])));
        assert!(should_present(Some(&previous), &stamp(10, 0, 4, 4, &[1, 2, 3, 4])));
        assert!(should_present(Some(&previous), &stamp(0, 0, 5, 4, &[1, 2, 3, 4, 5])));
    }

    #[test]
    fn first_frame_always_presents() {
        assert!(should_present(None, &stamp(0, 0, 1, 1, &[0])));
    }
}
