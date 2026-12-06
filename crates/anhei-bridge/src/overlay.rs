//! 覆盖层窗口：置顶、点击穿透、分层透明，用 GDI 画一行状态文本。
//!
//! 用途：游戏内 HUD（宏状态/拾取提示/视觉匹配结果）。窗口不带焦点、不阻塞输入，
//! 也不出现在任务栏。所有操作都在回环桥进程内，通过 `/api/overlay/*` 控制。

#![cfg(windows)]

use std::sync::mpsc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush, DeleteDC,
    DeleteObject, DrawTextW, EndPaint, FillRect, GetDC, InvalidateRect, ReleaseDC, SelectObject,
    SetBkMode, SetTextColor, UpdateWindow, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS,
    HGDIOBJ, PAINTSTRUCT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    UpdateLayeredWindow, ULW_ALPHA,
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, GetWindowLongPtrW,
    IsWindowVisible, MoveWindow, PostQuitMessage, RegisterClassW, SetLayeredWindowAttributes,
    SetWindowLongPtrW, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, LWA_ALPHA,
    MSG, SW_HIDE, SW_SHOW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_DESTROY, WM_PAINT, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const CLASS_NAME: &str = "anhei-overlay";
const WINDOW_TITLE: &str = "anhei-overlay";
const TRANSPARENT_MODE: i32 = 1;
const DT_SINGLELINE: u32 = 0x0020;
const DT_VCENTER: u32 = 0x0004;
const DT_NOPREFIX: u32 = 0x0800;

#[derive(Debug, Clone, Default)]
struct OverlayState {
    text: String,
    width: i32,
    height: i32,
    alpha: u8,
}

struct Overlay {
    hwnd: isize,
    state: Arc<Mutex<OverlayState>>,
}

static PAINTS: AtomicU32 = AtomicU32::new(0);
static OVERLAY: OnceLock<Mutex<Option<Overlay>>> = OnceLock::new();

fn slot() -> &'static Mutex<Option<Overlay>> {
    OVERLAY.get_or_init(|| Mutex::new(None))
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn state_of(hwnd: HWND) -> Option<Arc<Mutex<OverlayState>>> {
    let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if raw == 0 {
        return None;
    }
    let arc = Arc::from_raw(raw as *const Mutex<OverlayState>);
    let cloned = arc.clone();
    std::mem::forget(arc);
    Some(cloned)
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_PAINT => {
            PAINTS.fetch_add(1, Ordering::Relaxed);
            let mut paint: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut paint);
            if !dc.is_null() {
                let background = CreateSolidBrush(0x0010_1014);
                FillRect(dc, &paint.rcPaint, background);
                DeleteObject(background);
                let face = wide("Microsoft YaHei");
                let font = CreateFontW(
                    -16, 0, 0, 0, 500, 0, 0, 0, 1, 0, 0, 0, 0, face.as_ptr(),
                );
                let previous = SelectObject(dc, font);
                SetBkMode(dc, TRANSPARENT_MODE);
                SetTextColor(dc, 0x00F0_F0F0);
                if let Some(state) = state_of(hwnd) {
                    let text = state.lock().map(|item| item.text.clone()).unwrap_or_default();
                    if !text.is_empty() {
                        let buffer = wide(&text);
                        let mut rect = paint.rcPaint;
                        DrawTextW(
                            dc,
                            buffer.as_ptr(),
                            -1,
                            &mut rect,
                            DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
                        );
                    }
                }
                SelectObject(dc, previous);
                DeleteObject(font);
                EndPaint(hwnd, &paint);
            }
            let _ = (wparam, lparam);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn create_window(state: Arc<Mutex<OverlayState>>) -> Result<isize, String> {
    let (sender, receiver) = mpsc::channel::<Result<isize, String>>();
    std::thread::spawn(move || unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let class_name = wide(CLASS_NAME);
        let mut class: WNDCLASSW = std::mem::zeroed();
        class.style = CS_HREDRAW | CS_VREDRAW;
        class.lpfnWndProc = Some(window_proc);
        class.hInstance = instance;
        class.lpszClassName = class_name.as_ptr();
        if RegisterClassW(&class) == 0 {
            let _ = sender.send(Err("RegisterClassW 失败（窗口类已存在或参数无效）".to_owned()));
            return;
        }
        let ex_style: WINDOW_EX_STYLE = WS_EX_LAYERED
            | WS_EX_TRANSPARENT
            | WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE;
        let style: WINDOW_STYLE = WS_POPUP;
        let title = wide(WINDOW_TITLE);
        let hwnd = CreateWindowExW(
            ex_style,
            class_name.as_ptr(),
            title.as_ptr(),
            style,
            0,
            0,
            10,
            10,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            let _ = sender.send(Err("CreateWindowExW 失败".to_owned()));
            return;
        }
        let raw = Arc::into_raw(state.clone());
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as isize);
        let _ = sender.send(Ok(hwnd as isize));
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    });

    match receiver.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(hwnd)) => Ok(hwnd),
        Ok(Err(error)) => Err(error),
        Err(_) => Err("创建覆盖层窗口超时".to_owned()),
    }
}

fn ensure() -> Result<(), String> {
    let mut guard = slot().lock().map_err(|_| "覆盖层状态锁不可用".to_owned())?;
    if guard.is_some() {
        return Ok(());
    }
    let state = Arc::new(Mutex::new(OverlayState::default()));
    let hwnd = create_window(Arc::clone(&state))?;
    *guard = Some(Overlay { hwnd, state });
    Ok(())
}

/// 显示/更新覆盖层。坐标与尺寸为屏幕像素。
pub fn show(text: &str, x: i32, y: i32, width: i32, height: i32, alpha: u8) -> Result<(), String> {
    if text.chars().count() > 500 {
        return Err("覆盖层文本过长（上限 500 字符）".to_owned());
    }
    let width = width.clamp(80, 4096);
    let height = height.clamp(24, 2160);
    ensure()?;
    let guard = slot().lock().map_err(|_| "覆盖层状态锁不可用".to_owned())?;
    let overlay = guard.as_ref().ok_or("覆盖层未初始化")?;
    {
        let mut state = overlay
            .state
            .lock()
            .map_err(|_| "覆盖层状态锁不可用".to_owned())?;
        state.text = text.to_owned();
        state.width = width;
        state.height = height;
        state.alpha = alpha;
    }
    let hwnd = overlay.hwnd as HWND;
    unsafe {
        MoveWindow(hwnd, x, y, width, height, 1);
        SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
        ShowWindow(hwnd, SW_SHOW);
        InvalidateRect(hwnd, std::ptr::null(), 0);
        UpdateWindow(hwnd);
    }
    Ok(())
}

/// 隐藏覆盖层（窗口保留，便于下次秒开）。
pub fn hide() -> Result<(), String> {
    let guard = slot().lock().map_err(|_| "覆盖层状态锁不可用".to_owned())?;
    if let Some(overlay) = guard.as_ref() {
        unsafe {
            ShowWindow(overlay.hwnd as HWND, SW_HIDE);
        }
    }
    Ok(())
}

/// 当前状态；未创建时 created=false。
pub fn status() -> Value {
    let Ok(guard) = slot().lock() else {
        return json!({ "ok": false, "error": "覆盖层状态锁不可用" });
    };
    match guard.as_ref() {
        None => json!({ "ok": true, "created": false, "visible": false, "text": "" }),
        Some(overlay) => {
            let state = overlay.state.lock().map(|item| item.clone()).unwrap_or_default();
            let visible = unsafe { IsWindowVisible(overlay.hwnd as HWND) != 0 };
            json!({
                "ok": true,
                "created": true,
                "visible": visible,
                "text": state.text,
                "width": state.width,
                "height": state.height,
                "alpha": state.alpha,
                "paints": PAINTS.load(Ordering::Relaxed),
            })
        }
    }
}


/// 设置覆盖层捕获保护（抓屏/录屏是否能看到覆盖层）。
pub fn set_capture_excluded(exclude: bool) -> Result<(), String> {
    ensure()?;
    let guard = slot().lock().map_err(|_| "覆盖层状态锁不可用".to_owned())?;
    let overlay = guard.as_ref().ok_or("覆盖层未初始化")?;
    crate::win::set_display_affinity(overlay.hwnd, exclude)
}

/// 用预乘 BGRA 像素直接呈现覆盖层（供 D3D/D2D 绘制结果使用）。
pub fn present_bgra(x: i32, y: i32, width: u32, height: u32, pixels: &[u8]) -> Result<(), String> {
    if pixels.len() != (width as usize) * (height as usize) * 4 {
        return Err("像素长度与尺寸不符".to_owned());
    }
    ensure()?;
    let guard = slot().lock().map_err(|_| "覆盖层状态锁不可用".to_owned())?;
    let overlay = guard.as_ref().ok_or("覆盖层未初始化")?;
    let hwnd = overlay.hwnd as HWND;
    unsafe {
        MoveWindow(hwnd, x, y, width as i32, height as i32, 1);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width as i32;
        info.bmiHeader.biHeight = -(height as i32);
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = 0;
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(
            std::ptr::null_mut(),
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if dib.is_null() || bits.is_null() {
            return Err("创建 DIB 失败".to_owned());
        }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());
        let screen = GetDC(std::ptr::null_mut());
        let memory = CreateCompatibleDC(screen);
        let previous = SelectObject(memory, dib as HGDIOBJ);
        let destination = POINT { x, y };
        let size = SIZE {
            cx: width as i32,
            cy: height as i32,
        };
        let source = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: 1,
        };
        let ok = UpdateLayeredWindow(
            hwnd,
            screen,
            &destination,
            &size,
            memory,
            &source,
            0,
            &blend,
            ULW_ALPHA,
        );
        SelectObject(memory, previous);
        DeleteObject(dib as HGDIOBJ);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
        if ok == 0 {
            return Err("UpdateLayeredWindow 失败".to_owned());
        }
        ShowWindow(hwnd, SW_SHOW);
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::{status, wide};

    #[test]
    fn wide_string_is_nul_terminated() {
        assert_eq!(wide("ab"), vec![97, 98, 0]);
    }

    #[test]
    fn status_before_creation_is_explicit() {
        let value = status();
        assert_eq!(value["ok"], true);
        assert_eq!(value["created"], false);
    }
}
