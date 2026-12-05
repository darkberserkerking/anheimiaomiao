//! Interception 驱动注入：动态加载官方 `interception.dll`，用它的 C API 发送键鼠事件。
//!
//! 不自己写 IOCTL：Interception 的驱动协议只保证与其 SDK 配套，直接调用官方 DLL
//! 更稳、也更容易随驱动升级。DLL 或驱动缺失时 `load()` 返回明确错误，由上层回退。

#![cfg(windows)]

use std::ffi::{c_void, CString};
use std::path::PathBuf;

use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::MapVirtualKeyW;

/// 键盘 stroke（官方 `InterceptionKeyStroke`，8 字节）。
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyStroke {
    pub code: u16,
    pub state: u16,
    pub information: u32,
}

/// 鼠标 stroke（官方 `InterceptionMouseStroke`，20 字节，含对齐）。
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MouseStroke {
    pub state: u16,
    pub flags: u16,
    pub rolling: i16,
    pub x: i32,
    pub y: i32,
    pub information: u32,
}

pub const KEY_DOWN: u16 = 0x00;
pub const KEY_UP: u16 = 0x01;

pub const MOUSE_LEFT_DOWN: u16 = 0x001;
pub const MOUSE_LEFT_UP: u16 = 0x002;
pub const MOUSE_RIGHT_DOWN: u16 = 0x004;
pub const MOUSE_RIGHT_UP: u16 = 0x008;
pub const MOUSE_MIDDLE_DOWN: u16 = 0x010;
pub const MOUSE_MIDDLE_UP: u16 = 0x020;
pub const MOUSE_MOVE_ABSOLUTE: u16 = 0x001;
pub const MOUSE_VIRTUAL_DESKTOP: u16 = 0x002;

type CreateContext = unsafe extern "C" fn() -> *mut c_void;
type DestroyContext = unsafe extern "C" fn(*mut c_void);
type IsInvalid = unsafe extern "C" fn(i32) -> i32;
type SendFn = unsafe extern "C" fn(*mut c_void, i32, *const c_void, u32) -> i32;

/// 已加载的 interception.dll。
pub struct InterceptionApi {
    #[allow(dead_code)]
    module: *mut c_void,
    create_context: CreateContext,
    destroy_context: DestroyContext,
    is_invalid: IsInvalid,
    send: SendFn,

}

unsafe impl Send for InterceptionApi {}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn resolve<T: Copy>(module: *mut c_void, name: &str) -> Result<T, String> {
    let c_name = CString::new(name).map_err(|_| "导出名含 NUL".to_owned())?;
    let export = unsafe { GetProcAddress(module, c_name.as_ptr() as *const u8) };
    match export {
        Some(function) => Ok(unsafe { std::mem::transmute_copy(&function) }),
        None => Err(format!("interception.dll 缺少导出：{name}")),
    }
}

impl InterceptionApi {
    /// 从 `ANHEI_INTERCEPTION_DLL` 或系统 PATH 加载。
    pub fn load() -> Result<Self, String> {
        let path = std::env::var("ANHEI_INTERCEPTION_DLL")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("interception.dll"));
        let module = unsafe { LoadLibraryW(wide(&path.to_string_lossy()).as_ptr()) };
        if module.is_null() {
            return Err(format!(
                "加载 interception.dll 失败（{}）：驱动/运行库未安装",
                path.display()
            ));
        }
        let api = Self {
            module,
            create_context: resolve(module, "interception_create_context")?,
            destroy_context: resolve(module, "interception_destroy_context")?,
            is_invalid: resolve(module, "interception_is_invalid")?,
            send: resolve(module, "interception_send")?,
        };
        Ok(api)
    }

    /// 创建上下文。驱动未安装时返回 None。
    pub fn create(&self) -> Option<Context<'_>> {
        let raw = unsafe { (self.create_context)() };
        if raw.is_null() {
            return None;
        }
        Some(Context { api: self, raw })
    }
}

/// 一个 Interception 上下文。
pub struct Context<'a> {
    api: &'a InterceptionApi,
    raw: *mut c_void,
}

impl Context<'_> {
    /// 键盘设备号：`INTERCEPTION_KEYBOARD(0)` = 1。
    pub const KEYBOARD: i32 = 1;
    /// 鼠标设备号：`INTERCEPTION_MOUSE(0)` = 11。
    pub const MOUSE: i32 = 11;

    fn send<T>(&self, device: i32, stroke: &T) -> Result<(), String> {
        let result = unsafe {
            (self.api.send)(
                self.raw,
                device,
                stroke as *const T as *const c_void,
                1,
            )
        };
        if result == 0 {
            Err("interception_send 返回 0（设备不可用）".to_owned())
        } else {
            Ok(())
        }
    }

    pub fn key(&self, vk: u16, down: bool) -> Result<(), String> {
        if unsafe { (self.api.is_invalid)(Self::KEYBOARD) } != 0 {
            return Err("Interception 键盘设备无效".to_owned());
        }
        let code = unsafe { MapVirtualKeyW(u32::from(vk), 0) } as u16;
        if code == 0 {
            return Err(format!("VK 0x{vk:02X} 无法映射为扫描码"));
        }
        let stroke = KeyStroke {
            code,
            state: if down { KEY_DOWN } else { KEY_UP },
            information: 0,
        };
        self.send(Self::KEYBOARD, &stroke)
    }

    pub fn mouse_button(&self, button: &str, down: bool) -> Result<(), String> {
        let state = match (button, down) {
            ("left", true) => MOUSE_LEFT_DOWN,
            ("left", false) => MOUSE_LEFT_UP,
            ("right", true) => MOUSE_RIGHT_DOWN,
            ("right", false) => MOUSE_RIGHT_UP,
            ("middle", true) => MOUSE_MIDDLE_DOWN,
            ("middle", false) => MOUSE_MIDDLE_UP,
            other => return Err(format!("未知鼠标键：{other:?}/{down}")),
        };
        let stroke = MouseStroke {
            state,
            ..Default::default()
        };
        self.send(Self::MOUSE, &stroke)
    }

    /// 绝对移动到虚拟桌面归一化坐标（0..65535）。
    pub fn mouse_move_absolute(&self, x: u16, y: u16) -> Result<(), String> {
        let stroke = MouseStroke {
            flags: MOUSE_MOVE_ABSOLUTE | MOUSE_VIRTUAL_DESKTOP,
            x: i32::from(x),
            y: i32::from(y),
            ..Default::default()
        };
        self.send(Self::MOUSE, &stroke)
    }
}

impl Drop for Context<'_> {
    fn drop(&mut self) {
        unsafe { (self.api.destroy_context)(self.raw) };
    }
}

/// 屏幕坐标 → 0..65535 归一化坐标。
pub fn normalize(x: i32, y: i32, width: i32, height: i32) -> (u16, u16) {
    if width <= 1 || height <= 1 {
        return (0, 0);
    }
    let nx = (x.clamp(0, width - 1) as f64 * 65535.0 / (width - 1) as f64).round() as u16;
    let ny = (y.clamp(0, height - 1) as f64 * 65535.0 / (height - 1) as f64).round() as u16;
    (nx, ny)
}

#[cfg(test)]
mod tests {
    use super::{normalize, KeyStroke, MouseStroke, KEY_DOWN};

    #[test]
    fn stroke_layouts_match_official_header() {
        assert_eq!(std::mem::size_of::<KeyStroke>(), 8);
        assert_eq!(std::mem::size_of::<MouseStroke>(), 20);
        assert_eq!(std::mem::align_of::<MouseStroke>(), 4);
    }

    #[test]
    fn key_state_defaults_to_down() {
        let stroke = KeyStroke {
            code: 0x11,
            state: KEY_DOWN,
            information: 0,
        };
        assert_eq!(stroke.state, 0);
    }

    #[test]
    fn normalization_covers_corners() {
        assert_eq!(normalize(0, 0, 1920, 1080), (0, 0));
        assert_eq!(normalize(1919, 1079, 1920, 1080), (65535, 65535));
        assert_eq!(normalize(5000, -5, 1920, 1080), (65535, 0));
        assert_eq!(normalize(0, 0, 0, 0), (0, 0));
    }
}
