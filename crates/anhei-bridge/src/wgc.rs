//! WGC（Windows Graphics Capture）抓屏：按窗口标题抓取该窗口的画面。
//!
//! 与 GDI 抓屏的区别：走 DWM 合成表面，窗口被遮挡也能拿到内容，也能抓 GPU 渲染的
//! 游戏窗口；代价是每次捕获要建 WinRT 帧池，单次调用比 GDI 慢。
//!
//! 流程：D3D11 设备 → WinRT 设备包装 → GraphicsCaptureItem（按 HWND）→
//! 帧池/会话 → TryGetNextFrame → 取 ID3D11Texture2D → 复制到 STAGING → Map 读像素。

#![cfg(windows)]

use std::time::Duration;

use windows::core::{factory, Interface, PCWSTR};
use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem};
use windows::Graphics::DirectX::Direct3D11::{IDirect3DDevice, IDirect3DSurface};
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Resource, ID3D11Texture2D,
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::FindWindowW;

/// 一次 WGC 捕获的结果（RGBA，行优先）。
#[derive(Debug, Clone, PartialEq)]
pub struct WgcFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

fn init_apartment() {
    // 必须"每个线程"初始化：桥的 HTTP 处理跑在 worker 线程上，只初始化主线程不够，
    // 未初始化的线程调用 CreateForWindow 会得到 E_ACCESSDENIED。
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(
            windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
        );
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn find_window(title: &str) -> Result<HWND, String> {
    let wide_title = wide(title);
    let hwnd = unsafe { FindWindowW(None, PCWSTR(wide_title.as_ptr())) }
        .map_err(|_| format!("未找到窗口：{title}"))?;
    if hwnd.is_invalid() {
        return Err(format!("未找到窗口：{title}"));
    }
    Ok(hwnd)
}

fn create_device() -> Result<(ID3D11Device, ID3D11DeviceContext), String> {
    let levels = [D3D_FEATURE_LEVEL_11_0];
    let mut device: Option<ID3D11Device> = None;
    let mut context: Option<ID3D11DeviceContext> = None;
    let mut level = D3D_FEATURE_LEVEL_11_0;
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            Some(&mut level),
            Some(&mut context),
        )
        .map_err(|error| format!("创建 D3D11 设备失败：{error}"))?;
    }
    Ok((device.ok_or("D3D11 设备为空")?, context.ok_or("D3D11 上下文为空")?))
}

fn next_frame(pool: &Direct3D11CaptureFramePool) -> Result<windows::Graphics::Capture::Direct3D11CaptureFrame, String> {
    for _ in 0..200 {
        if let Ok(frame) = pool.TryGetNextFrame() {
            return Ok(frame);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Err("等待 WGC 首帧超时".to_owned())
}

/// 按窗口标题抓一帧，返回 RGBA 像素。
pub fn capture_window(title: &str) -> Result<WgcFrame, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("WGC 需要窗口标题".to_owned());
    }
    init_apartment();
    let hwnd = find_window(title)?;
    let (device, context) = create_device()?;

    unsafe {
        let dxgi: IDXGIDevice = device.cast().map_err(|error| format!("获取 DXGI 设备失败：{error}"))?;
        let inspectable = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)
            .map_err(|error| format!("包装 WinRT 设备失败：{error}"))?;
        let winrt_device: IDirect3DDevice = inspectable
            .cast()
            .map_err(|error| format!("转换 WinRT 设备失败：{error}"))?;

        let interop: IGraphicsCaptureItemInterop =
            factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
                .map_err(|error| format!("获取捕获工厂失败：{error}"))?;
        let item: GraphicsCaptureItem = interop
            .CreateForWindow(hwnd)
            .map_err(|error| { let mut message = format!("无法捕获该窗口：{error}"); if std::env::current_exe().map(|path| !path.to_string_lossy().is_ascii()).unwrap_or(false) { message.push_str("（可执行文件路径含非 ASCII 字符时系统会拒绝 WGC，请把程序放到纯英文路径）"); } message })?;
        let size = item.Size().map_err(|error| format!("读取窗口尺寸失败：{error}"))?;
        if size.Width <= 0 || size.Height <= 0 {
            return Err("窗口尺寸无效".to_owned());
        }
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &winrt_device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            size,
        )
        .map_err(|error| format!("创建帧池失败：{error}"))?;
        let session = pool
            .CreateCaptureSession(&item)
            .map_err(|error| format!("创建捕获会话失败：{error}"))?;
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetIsCursorCaptureEnabled(false);
        session.StartCapture().map_err(|error| format!("启动捕获失败：{error}"))?;

        let frame = next_frame(&pool)?;
        let surface: IDirect3DSurface = frame.Surface().map_err(|error| format!("取帧表面失败：{error}"))?;
        let access: IDirect3DDxgiInterfaceAccess = surface
            .cast()
            .map_err(|error| format!("转换帧表面失败：{error}"))?;
        let texture: ID3D11Texture2D = access
            .GetInterface()
            .map_err(|error| format!("获取 D3D11 纹理失败：{error}"))?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        texture.GetDesc(&mut desc);

        let staging_desc = D3D11_TEXTURE2D_DESC {
            Width: desc.Width,
            Height: desc.Height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut staging: Option<ID3D11Texture2D> = None;
        device
            .CreateTexture2D(&staging_desc, None, Some(&mut staging))
            .map_err(|error| format!("创建回读纹理失败：{error}"))?;
        let staging = staging.ok_or("回读纹理为空")?;
        let source: ID3D11Resource = texture.cast().map_err(|error| format!("纹理转换失败：{error}"))?;
        let target: ID3D11Resource = staging.cast().map_err(|error| format!("纹理转换失败：{error}"))?;
        context.CopyResource(&target, &source);

        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context
            .Map(&target, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .map_err(|error| format!("映射回读纹理失败：{error}"))?;
        let width = desc.Width;
        let height = desc.Height;
        let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
        for row in 0..height as usize {
            let source_row = (mapped.pData as *const u8).add(row * mapped.RowPitch as usize);
            let input = std::slice::from_raw_parts(source_row, width as usize * 4);
            let target_row = row * width as usize * 4;
            for column in 0..width as usize {
                let at = column * 4;
                rgba[target_row + at] = input[at + 2];
                rgba[target_row + at + 1] = input[at + 1];
                rgba[target_row + at + 2] = input[at];
                rgba[target_row + at + 3] = 255;
            }
        }
        context.Unmap(&target, 0);
        let _ = frame.Close();
        let _ = session.Close();
        let _ = pool.Close();
        Ok(WgcFrame {
            width,
            height,
            rgba,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::find_window;

    #[test]
    fn missing_window_reports_chinese_error() {
        let error = find_window("anhei-no-such-window-12345").expect_err("missing");
        assert!(error.contains("未找到窗口"));
    }
}
