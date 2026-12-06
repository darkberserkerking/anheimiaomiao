//! Windows 真实能力：GDI 抓屏（BMP）、SendInput 鼠标与键盘。
//!
//! 只在显式 API 调用时执行；单元测试不触发任何真实输入。

use std::ffi::c_void;

use windows_sys::Win32::Foundation::{GetLastError, HWND};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HGDIOBJ, SRCCOPY,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE,
    MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN,
    MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEINPUT,
    MapVirtualKeyW, VK_ESCAPE, VK_F1, VK_RETURN,
    VK_SPACE, VK_TAB,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, FindWindowW, GetCursorPos, GetForegroundWindow, GetSystemMetrics,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow,
    IsWindowVisible, PostMessageW, SetCursorPos, SetForegroundWindow, SetWindowDisplayAffinity,
    SetWindowPos, ShowWindow, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    HWND_NOTOPMOST, HWND_TOPMOST, SM_CXSCREEN, SM_CYSCREEN,
    SWP_NOMOVE, SWP_NOSIZE, SW_RESTORE, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_RBUTTONUP,
};

/// 截图结果。
pub struct ScreenShot {
    pub path: String,
    pub name: String,
    pub width: i32,
    pub height: i32,
    pub bytes: usize,
}

/// 一个可见窗口的描述。
#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub title: String,
    pub width: i32,
    pub height: i32,
}

extern "system" fn enum_proc(hwnd: HWND, lparam: isize) -> i32 {
    unsafe {
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return 1;
        }
        let mut buffer = vec![0u16; (len + 1) as usize];
        let copied = GetWindowTextW(hwnd, buffer.as_mut_ptr(), len + 1);
        if copied <= 0 {
            return 1;
        }
        let title = String::from_utf16_lossy(&buffer[..copied as usize]);
        let mut rect: windows_sys::Win32::Foundation::RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return 1;
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if width < 200 || height < 200 {
            return 1;
        }
        let list = &mut *(lparam as *mut Vec<WindowInfo>);
        list.push(WindowInfo {
            title,
            width,
            height,
        });
        1
    }
}

/// 列出所有可见且有标题的窗口（含尺寸），供上层挑选目标窗口。
pub fn list_windows() -> Vec<WindowInfo> {
    let mut list: Vec<WindowInfo> = Vec::new();
    unsafe {
        EnumWindows(Some(enum_proc), &mut list as *mut Vec<WindowInfo> as isize);
    }
    list
}

/// 屏幕矩形。
#[derive(Debug, Clone, Copy)]
struct Rect {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

/// 按标题查找可见窗口并取其屏幕矩形。
fn find_window_rect(title: &str) -> Option<Rect> {
    let mut wide: Vec<u16> = title.encode_utf16().collect();
    wide.push(0);
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), wide.as_ptr());
        if hwnd.is_null() || IsWindowVisible(hwnd) == 0 {
            return None;
        }
        let mut rect: windows_sys::Win32::Foundation::RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return None;
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if width <= 0 || height <= 0 {
            return None;
        }
        Some(Rect {
            left: rect.left,
            top: rect.top,
            width,
            height,
        })
    }
}


/// 前台窗口信息。
pub struct ForegroundWindow {
    pub title: String,
    pub pid: u32,
}

fn find_hwnd(title: &str) -> Option<HWND> {
    let mut wide: Vec<u16> = title.encode_utf16().collect();
    wide.push(0);
    let hwnd = unsafe { FindWindowW(std::ptr::null(), wide.as_ptr()) };
    if hwnd.is_null() {
        None
    } else {
        Some(hwnd)
    }
}

/// 当前前台窗口（标题可能为空字符串，例如桌面）。
pub fn foreground_window() -> Option<ForegroundWindow> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let len = GetWindowTextLengthW(hwnd);
        let mut buffer = vec![0u16; (len + 1).max(1) as usize];
        let copied = GetWindowTextW(hwnd, buffer.as_mut_ptr(), len + 1);
        let title = String::from_utf16_lossy(&buffer[..copied.max(0) as usize]);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        Some(ForegroundWindow { title, pid })
    }
}

/// 窗口置顶 / 取消置顶（复刻原版 1.7.13「窗口控制节点」）。
pub fn set_topmost(title: &str, topmost: bool) -> Result<(), String> {
    let hwnd = find_hwnd(title).ok_or_else(|| format!("未找到窗口：{title}"))?;
    let insert_after = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
    let ok = unsafe { SetWindowPos(hwnd, insert_after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE) };
    if ok == 0 {
        return Err(format!(
            "SetWindowPos 失败（Win32 错误 {}）",
            unsafe { GetLastError() }
        ));
    }
    Ok(())
}

/// 把窗口拉到前台（「运行中失焦自动拉回」复用）。
pub fn activate_window(title: &str) -> Result<(), String> {
    let hwnd = find_hwnd(title).ok_or_else(|| format!("未找到窗口：{title}"))?;
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        if SetForegroundWindow(hwnd) != 0 {
            return Ok(());
        }
        // 前台锁较严格时先抬到 Z 序顶部再试一次。
        let _ = BringWindowToTop(hwnd);
        if SetForegroundWindow(hwnd) != 0 {
            return Ok(());
        }
        Err(format!(
            "SetForegroundWindow 失败（前台锁，Win32 错误 {}）",
            GetLastError()
        ))
    }
}

/// 主屏尺寸。
pub fn screen_size() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

/// 抓取主屏并保存为 BMP。
pub fn capture_screen() -> Result<ScreenShot, String> {
    let (width, height) = screen_size();
    capture_region(0, 0, width, height, "screen")
}

/// 把指定标题的窗口还原并置前；成功返回窗口矩形。
pub fn focus_window(title: &str) -> Result<(i32, i32, i32, i32), String> {
    let mut wide: Vec<u16> = title.encode_utf16().collect();
    wide.push(0);
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), wide.as_ptr());
        if hwnd.is_null() {
            return Err(format!("未找到窗口：{title}"));
        }
        ShowWindow(hwnd, SW_RESTORE);
        SetForegroundWindow(hwnd);
    }
    window_rect(title)
}

/// 按标题返回窗口在屏幕上的矩形（left, top, width, height）。
pub fn window_rect(title: &str) -> Result<(i32, i32, i32, i32), String> {
    let rect = find_window_rect(title).ok_or_else(|| format!("未找到可见窗口：{title}"))?;
    Ok((rect.left, rect.top, rect.width, rect.height))
}

/// 按窗口标题抓取该窗口区域；窗口不存在时返回明确错误。
pub fn capture_window(title: &str) -> Result<ScreenShot, String> {
    let rect = find_window_rect(title)
        .ok_or_else(|| format!("未找到可见窗口：{title}"))?;
    capture_region(rect.left, rect.top, rect.width, rect.height, "window")
}

/// 抓取屏幕上的指定区域并保存为 BMP。
fn capture_region(offset_x: i32, offset_y: i32, width: i32, height: i32, tag: &str) -> Result<ScreenShot, String> {
    unsafe {
        if width <= 0 || height <= 0 {
            return Err("区域尺寸无效".to_owned());
        }

        let screen_dc = GetDC(std::ptr::null_mut() as HWND);
        if screen_dc.is_null() {
            return Err("GetDC 失败".to_owned());
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_null() {
            ReleaseDC(std::ptr::null_mut() as HWND, screen_dc);
            return Err("CreateCompatibleDC 失败".to_owned());
        }
        let bitmap = CreateCompatibleBitmap(screen_dc, width, height);
        if bitmap.is_null() {
            DeleteDC(mem_dc);
            ReleaseDC(std::ptr::null_mut() as HWND, screen_dc);
            return Err("CreateCompatibleBitmap 失败".to_owned());
        }
        let previous = SelectObject(mem_dc, bitmap as HGDIOBJ);
        if BitBlt(mem_dc, 0, 0, width, height, screen_dc, offset_x, offset_y, SRCCOPY) == 0 {
            SelectObject(mem_dc, previous);
            DeleteObject(bitmap as HGDIOBJ);
            DeleteDC(mem_dc);
            ReleaseDC(std::ptr::null_mut() as HWND, screen_dc);
            return Err("BitBlt 失败".to_owned());
        }

        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = 0;

        let pixel_bytes = (width as usize) * (height as usize) * 4;
        let mut pixels = vec![0u8; pixel_bytes];
        let scanned = GetDIBits(
            mem_dc,
            bitmap,
            0,
            height as u32,
            pixels.as_mut_ptr() as *mut c_void,
            &mut info,
            DIB_RGB_COLORS,
        );
        SelectObject(mem_dc, previous);
        DeleteObject(bitmap as HGDIOBJ);
        DeleteDC(mem_dc);
        ReleaseDC(std::ptr::null_mut() as HWND, screen_dc);

        if scanned == 0 {
            return Err("GetDIBits 失败".to_owned());
        }

        let dir = crate::state::shots_dir();
        std::fs::create_dir_all(&dir).map_err(|error| format!("创建截图目录失败: {error}"))?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let name = format!("{tag}-{stamp}.bmp");
        let path = dir.join(&name);

        let data = encode_bmp(width, height, &pixels);
        std::fs::write(&path, &data).map_err(|error| format!("写入截图失败: {error}"))?;

        Ok(ScreenShot {
            path: path.to_string_lossy().to_string(),
            name,
            width,
            height,
            bytes: data.len(),
        })
    }
}

fn encode_bmp(width: i32, height: i32, pixels: &[u8]) -> Vec<u8> {
    let pixel_bytes = pixels.len() as u32;
    let file_size = 14 + 40 + pixel_bytes;
    let mut out = Vec::with_capacity(file_size as usize);

    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());

    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&(-height).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&pixel_bytes.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    out.extend_from_slice(pixels);
    out
}

/// 移动鼠标到指定坐标。
/// 读取当前光标位置（复刻原版移动节点时用于计算起点）。
pub fn cursor_pos() -> Result<(i32, i32), String> {
    let mut point = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
    let ok = unsafe { GetCursorPos(&mut point) };
    if ok == 0 {
        return Err("GetCursorPos 失败".to_owned());
    }
    Ok((point.x, point.y))
}

pub fn move_to(x: i32, y: i32) -> Result<(), String> {
    let (width, height) = screen_size();
    if x < 0 || y < 0 || x >= width || y >= height {
        return Err(format!("坐标越界：({x}, {y}) 不在 {width}×{height} 屏幕内"));
    }
    unsafe {
        if SetCursorPos(x, y) != 0 {
            return Ok(());
        }
    }
    let code = unsafe { windows_sys::Win32::Foundation::GetLastError() };
    // 某些受限桌面/沙箱里 SetCursorPos 会被拒绝，退回 SendInput 绝对移动。
    if send_input_absolute_move(x, y).is_ok() {
        return Ok(());
    }
    Err(format!("SetCursorPos 失败（Win32 错误 {code}），SendInput 回退也失败"))
}

/// 用 SendInput 把光标绝对移动（归一化到 0..65535）。
fn send_input_absolute_move(x: i32, y: i32) -> Result<(), String> {
    let (width, height) = screen_size();
    if width <= 1 || height <= 1 {
        return Err("屏幕尺寸异常".to_owned());
    }
    let nx = ((x as i64 * 65535) / i64::from(width - 1)).clamp(0, 65535) as i32;
    let ny = ((y as i64 * 65535) / i64::from(height - 1)).clamp(0, 65535) as i32;
    let mut input: INPUT = unsafe { std::mem::zeroed() };
    input.r#type = INPUT_MOUSE;
    input.Anonymous = unsafe { std::mem::zeroed() };
    input.Anonymous.mi = MOUSEINPUT {
        dx: nx,
        dy: ny,
        mouseData: 0,
        dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE,
        time: 0,
        dwExtraInfo: 0,
    };
    let written = unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
    if written == 0 {
        Err("SendInput 绝对移动失败".to_owned())
    } else {
        Ok(())
    }
}

/// 在指定坐标执行真实点击，返回实际发送次数。
pub fn click_at(
    x: i32,
    y: i32,
    button: &str,
    clicks: u32,
    interval_ms: u64,
    should_stop: &dyn Fn() -> bool,
) -> Result<u32, String> {
    let (down, up) = match button {
        "left" => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        other => return Err(format!("未知鼠标键: {other}")),
    };

    move_to(x, y)?;

    let mut sent = 0u32;
    for index in 0..clicks {
        if should_stop() {
            break;
        }
        for flag in [down, up] {
            let mut input: INPUT = unsafe { std::mem::zeroed() };
            input.r#type = INPUT_MOUSE;
            input.Anonymous = unsafe { std::mem::zeroed() };
            input.Anonymous.mi = MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
                dwFlags: flag,
                time: 0,
                dwExtraInfo: 0,
            };
            let written = unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
            if written == 0 {
                return Err("SendInput 被系统拒绝".to_owned());
            }
        }
        sent += 1;
        if index + 1 < clicks {
            std::thread::sleep(std::time::Duration::from_millis(interval_ms));
        }
    }
    Ok(sent)
}

/// 查询按键当前是否按下（连点器「按住触发」用）。
pub fn is_key_down(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(i32::from(vk)) < 0 }
}

/// 发送一次键盘按下/抬起（不等待）。
pub fn key_event(vk: u16, down: bool) -> Result<(), String> {
    unsafe {
        let mut input: INPUT = std::mem::zeroed();
        input.r#type = INPUT_KEYBOARD;
        input.Anonymous = std::mem::zeroed();
        input.Anonymous.ki = KEYBDINPUT {
            wVk: vk,
            wScan: 0,
            dwFlags: if down { 0 } else { KEYEVENTF_KEYUP },
            time: 0,
            dwExtraInfo: 0,
        };
        if SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) == 0 {
            return Err(if down {
                "按下按键被系统拒绝".to_owned()
            } else {
                "释放按键被系统拒绝".to_owned()
            });
        }
    }
    Ok(())
}

fn send_mouse_button(flag: u32) -> Result<(), String> {
    let mut input: INPUT = unsafe { std::mem::zeroed() };
    input.r#type = INPUT_MOUSE;
    input.Anonymous = unsafe { std::mem::zeroed() };
    input.Anonymous.mi = MOUSEINPUT {
        dx: 0,
        dy: 0,
        mouseData: 0,
        dwFlags: flag,
        time: 0,
        dwExtraInfo: 0,
    };
    let written = unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
    if written == 0 {
        return Err("SendInput 被系统拒绝".to_owned());
    }
    Ok(())
}

/// 按下鼠标并保持（连点器「按住」模式）。
pub fn mouse_down(button: &str) -> Result<(), String> {
    let flag = match button {
        "left" => MOUSEEVENTF_LEFTDOWN,
        "right" => MOUSEEVENTF_RIGHTDOWN,
        "middle" => MOUSEEVENTF_MIDDLEDOWN,
        other => return Err(format!("未知鼠标键: {other}")),
    };
    send_mouse_button(flag)
}

/// 释放鼠标（连点器停止时必须调用，避免残留按下状态）。
pub fn mouse_up(button: &str) -> Result<(), String> {
    let flag = match button {
        "left" => MOUSEEVENTF_LEFTUP,
        "right" => MOUSEEVENTF_RIGHTUP,
        "middle" => MOUSEEVENTF_MIDDLEUP,
        other => return Err(format!("未知鼠标键: {other}")),
    };
    send_mouse_button(flag)
}

/// 解析按键名到虚拟键码。
///
/// 支持 `A`~`Z`、`0`~`9`、`F1`~`F12` 与常见功能键。
pub fn parse_key(name: &str) -> Result<u16, String> {
    let upper = name.trim().to_ascii_uppercase();
    if upper.is_empty() {
        return Err("按键名为空".to_owned());
    }
    if upper.len() == 1 {
        let ch = upper.chars().next().unwrap_or(' ');
        if ch.is_ascii_alphabetic() {
            return Ok(ch.to_ascii_uppercase() as u16);
        }
        if ch.is_ascii_digit() {
            return Ok(ch as u16);
        }
    }
    let special = match upper.as_str() {
        "ENTER" | "RETURN" => Some(VK_RETURN),
        "ESC" | "ESCAPE" => Some(VK_ESCAPE),
        "SPACE" => Some(VK_SPACE),
        "TAB" => Some(VK_TAB),
        other if other.starts_with('F') && other.len() <= 3 => other[1..]
            .parse::<u16>()
            .ok()
            .filter(|index| (1..=12).contains(index))
            .map(|index| VK_F1 + index - 1),
        _ => None,
    };
    special.ok_or_else(|| format!("不支持的按键: {name}"))
}

/// 发送一次按键（可指定按住时长）。
/// 键入一段文本（SendInput Unicode，字符间隔 `interval_ms`）。
pub fn type_text(text: &str, interval_ms: u64) -> Result<(), String> {
    if text.is_empty() {
        return Err("text 不能为空".to_owned());
    }
    for unit in text.encode_utf16() {
        send_unicode_unit(unit, false)?;
        send_unicode_unit(unit, true)?;
        if interval_ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(interval_ms));
        }
    }
    Ok(())
}

fn send_unicode_unit(unit: u16, up: bool) -> Result<(), String> {
    let mut input: INPUT = unsafe { std::mem::zeroed() };
    input.r#type = INPUT_KEYBOARD;
    input.Anonymous = unsafe { std::mem::zeroed() };
    input.Anonymous.ki = KEYBDINPUT {
        wVk: 0,
        wScan: unit,
        dwFlags: if up {
            KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
        } else {
            KEYEVENTF_UNICODE
        },
        time: 0,
        dwExtraInfo: 0,
    };
    let written = unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
    if written == 0 {
        return Err("SendInput（Unicode）被系统拒绝".to_owned());
    }
    Ok(())
}

/// 设置窗口捕获保护：`exclude=true` 时抓屏/录屏看不到该窗口（WDA_EXCLUDEFROMCAPTURE）。
pub fn set_display_affinity(hwnd: isize, exclude: bool) -> Result<(), String> {
    let hwnd = hwnd as HWND;
    let affinity = if exclude { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
    let ok = unsafe { SetWindowDisplayAffinity(hwnd, affinity) };
    if ok == 0 {
        return Err(format!(
            "SetWindowDisplayAffinity 失败（Win32 错误 {}）",
            unsafe { GetLastError() }
        ));
    }
    Ok(())
}

/// 后台输入前置校验：窗口必须存在、可见且未最小化。
fn background_target(title: &str) -> Result<HWND, String> {
    let hwnd = find_hwnd(title).ok_or_else(|| format!("未找到窗口：{title}"))?;
    let valid = unsafe { IsWindow(hwnd) } != 0;
    let visible = unsafe { IsWindowVisible(hwnd) } != 0;
    let iconic = unsafe { IsIconic(hwnd) } != 0;
    crate::background_input::validate_window_state(valid, visible, iconic)?;
    Ok(hwnd)
}

/// 后台投递键盘消息（不要求窗口在前台）。
pub fn background_post_key(title: &str, vk: u16, down: bool) -> Result<(), String> {
    let hwnd = background_target(title)?;
    let scan = unsafe { MapVirtualKeyW(u32::from(vk), 0) } as isize;
    let mut lparam = 1isize | ((scan & 0xFF) << 16);
    if !down {
        lparam |= (1isize << 30) | (1isize << 31);
    }
    let message = if down { WM_KEYDOWN } else { WM_KEYUP };
    let ok = unsafe { PostMessageW(hwnd, message, vk as usize, lparam) };
    if ok == 0 {
        return Err(format!(
            "PostMessage(WM_KEY) 失败（Win32 错误 {}）",
            unsafe { GetLastError() }
        ));
    }
    Ok(())
}

fn post_mouse_message(hwnd: HWND, message: u32, wparam: usize, x: i32, y: i32) -> Result<(), String> {
    let lparam = (((y as u32) & 0xFFFF) << 16 | ((x as u32) & 0xFFFF)) as isize;
    let ok = unsafe { PostMessageW(hwnd, message, wparam, lparam) };
    if ok == 0 {
        return Err(format!(
            "PostMessage(WM_MOUSE) 失败（Win32 错误 {}）",
            unsafe { GetLastError() }
        ));
    }
    Ok(())
}

/// 后台投递鼠标消息（客户区坐标）。
pub fn background_post_mouse(title: &str, x: i32, y: i32, button: &str) -> Result<(), String> {
    let hwnd = background_target(title)?;
    let (down_message, up_message, mask) = match button {
        // 鼠标按下时的 wParam 修饰键状态：左=MK_LBUTTON(1)、右=MK_RBUTTON(2)、中=MK_MBUTTON(16)。
        "left" => (WM_LBUTTONDOWN, WM_LBUTTONUP, 1usize),
        "right" => (WM_RBUTTONDOWN, WM_RBUTTONUP, 2usize),
        "middle" => (WM_MBUTTONDOWN, WM_MBUTTONUP, 16usize),
        other => return Err(format!("未知鼠标键：{other}")),
    };
    post_mouse_message(hwnd, WM_MOUSEMOVE, 0, x, y)?;
    post_mouse_message(hwnd, down_message, mask, x, y)?;
    post_mouse_message(hwnd, up_message, 0, x, y)?;
    Ok(())
}

/// 后台投递鼠标移动（客户区坐标）。
pub fn background_post_move(title: &str, x: i32, y: i32) -> Result<(), String> {
    let hwnd = background_target(title)?;
    post_mouse_message(hwnd, WM_MOUSEMOVE, 0, x, y)
}

pub fn press_key(vk: u16, hold_ms: u64) -> Result<(), String> {
    unsafe {
        let mut down: INPUT = std::mem::zeroed();
        down.r#type = INPUT_KEYBOARD;
        down.Anonymous = std::mem::zeroed();
        down.Anonymous.ki = KEYBDINPUT {
            wVk: vk,
            wScan: 0,
            dwFlags: 0,
            time: 0,
            dwExtraInfo: 0,
        };
        if SendInput(1, &down, std::mem::size_of::<INPUT>() as i32) == 0 {
            return Err("按下按键被系统拒绝".to_owned());
        }
        if hold_ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(hold_ms));
        }
        let mut up: INPUT = std::mem::zeroed();
        up.r#type = INPUT_KEYBOARD;
        up.Anonymous = std::mem::zeroed();
        up.Anonymous.ki = KEYBDINPUT {
            wVk: vk,
            wScan: 0,
            dwFlags: KEYEVENTF_KEYUP,
            time: 0,
            dwExtraInfo: 0,
        };
        if SendInput(1, &up, std::mem::size_of::<INPUT>() as i32) == 0 {
            return Err("释放按键被系统拒绝".to_owned());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_digits_map_to_vk() {
        assert_eq!(parse_key("a").expect("A"), 'A' as u16);
        assert_eq!(parse_key("Z").expect("Z"), 'Z' as u16);
        assert_eq!(parse_key("7").expect("7"), '7' as u16);
    }

    #[test]
    fn named_keys_map_to_vk() {
        assert_eq!(parse_key("enter").expect("enter"), VK_RETURN);
        assert_eq!(parse_key("esc").expect("esc"), VK_ESCAPE);
        assert_eq!(parse_key("space").expect("space"), VK_SPACE);
        assert_eq!(parse_key("tab").expect("tab"), VK_TAB);
        assert_eq!(parse_key("f9").expect("f9"), VK_F1 + 8);
    }

    #[test]
    fn unknown_key_is_rejected() {
        assert!(parse_key("").is_err());
        assert!(parse_key("F13").is_err());
        assert!(parse_key("HYPER").is_err());
    }

    #[test]
    fn bmp_header_is_well_formed() {
        let pixels = vec![0u8; 4 * 2 * 2];
        let data = encode_bmp(2, 2, &pixels);
        assert_eq!(&data[0..2], b"BM");
        assert_eq!(data.len(), 54 + 16);
        assert_eq!(
            u32::from_le_bytes([data[2], data[3], data[4], data[5]]) as usize,
            data.len()
        );
    }
}
