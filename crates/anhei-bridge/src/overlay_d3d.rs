//! DirectX 绘制层：D3D11 离屏纹理 + Direct2D 画框/线/文字，再交给覆盖层窗口呈现。
//!
//! 用途：视觉调试与游戏内标注——把模板命中框、OCR 行框、质心十字线画在屏幕覆盖层上。
//! 绘制在 GPU 上完成，读回预乘 BGRA 后由 `overlay::present_bgra` 呈现；
//! D3D/D2D 不可用时调用方回退到 GDI 文本覆盖层（带 fallback 原因）。

#![cfg(windows)]

use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};
use windows::core::{HSTRING, Interface};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_ELLIPSE,
    D2D1_ROUNDED_RECT,
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1CreateDevice, ID2D1Bitmap1,
    ID2D1Brush, ID2D1Device, ID2D1DeviceContext, ID2D1Image, ID2D1RenderTarget,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ,
    D3D11_RESOURCE_MISC_SHARED, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Resource,
    ID3D11Texture2D,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGISurface};

const MAX_SHAPES: usize = 256;

/// 可绘制的图元。
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Rect { x: f32, y: f32, width: f32, height: f32, color: [f32; 4], stroke: f32 },
    Line { x1: f32, y1: f32, x2: f32, y2: f32, color: [f32; 4], stroke: f32 },
    Crosshair { x: f32, y: f32, size: f32, color: [f32; 4], stroke: f32 },
    Circle { x: f32, y: f32, radius: f32, color: [f32; 4], stroke: f32 },
    Fill { x: f32, y: f32, width: f32, height: f32, color: [f32; 4] },
    Text { x: f32, y: f32, text: String, size: f32, color: [f32; 4] },
}

struct Overlay {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    d2d_context: ID2D1DeviceContext,
    texture: ID3D11Texture2D,
    width: u32,
    height: u32,
}

static OVERLAY: OnceLock<Mutex<Option<Overlay>>> = OnceLock::new();
static CAPTURE_PROTECTION: OnceLock<Mutex<crate::capture_protection::CaptureProtection>> =
    OnceLock::new();

/// 最近一次绘制结果，供「HUD 跟随窗口」在不重绘的情况下平移呈现。
#[derive(Clone)]
struct CachedFrame {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

static LAST_FRAME: OnceLock<Mutex<Option<CachedFrame>>> = OnceLock::new();
static LAST_STAMP: OnceLock<Mutex<Option<crate::frame_dedupe::FrameStamp>>> = OnceLock::new();
static LAST_SKIPPED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn last_stamp() -> &'static Mutex<Option<crate::frame_dedupe::FrameStamp>> {
    LAST_STAMP.get_or_init(|| Mutex::new(None))
}

/// 最近一次呈现是否因帧去重被跳过。
pub fn last_frame_skipped() -> bool {
    LAST_SKIPPED.load(std::sync::atomic::Ordering::SeqCst)
}

/// 呈现一帧：位置/尺寸/像素与上一帧完全相同则跳过（降低空闲刷新开销）。
fn present_with_dedupe(
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    pixels: &[u8],
) -> Result<(), String> {
    let next = crate::frame_dedupe::stamp(x, y, width, height, pixels);
    let skip = {
        let guard = last_stamp().lock().map_err(|_| "帧签名锁不可用".to_owned())?;
        !crate::frame_dedupe::should_present(guard.as_ref(), &next)
    };
    if skip {
        LAST_SKIPPED.store(true, std::sync::atomic::Ordering::SeqCst);
        return Ok(());
    }
    crate::overlay::present_bgra(x, y, width, height, pixels)?;
    if let Ok(mut guard) = last_stamp().lock() {
        *guard = Some(next);
    }
    LAST_SKIPPED.store(false, std::sync::atomic::Ordering::SeqCst);
    reapply_capture_policy();
    remember_frame(x, y, width, height, pixels);
    Ok(())
}

fn reset_dedupe() {
    if let Ok(mut guard) = last_stamp().lock() {
        *guard = None;
    }
    LAST_SKIPPED.store(false, std::sync::atomic::Ordering::SeqCst);
}

fn last_frame() -> &'static Mutex<Option<CachedFrame>> {
    LAST_FRAME.get_or_init(|| Mutex::new(None))
}

fn remember_frame(x: i32, y: i32, width: u32, height: u32, pixels: &[u8]) {
    if let Ok(mut guard) = last_frame().lock() {
        *guard = Some(CachedFrame {
            x,
            y,
            width,
            height,
            pixels: pixels.to_vec(),
        });
    }
}

/// 把最近一次绘制结果平移到新位置（不重绘）；没有缓存时返回错误。
pub fn reposition(x: i32, y: i32) -> Result<(), String> {
    let frame = {
        let guard = last_frame().lock().map_err(|_| "覆盖层缓存锁不可用".to_owned())?;
        guard.clone().ok_or_else(|| "覆盖层还没有绘制内容，先画一次再跟随".to_owned())?
    };
    crate::overlay::present_bgra(x, y, frame.width, frame.height, &frame.pixels)?;
    reapply_capture_policy();
    if let Ok(mut guard) = last_stamp().lock() {
        *guard = Some(crate::frame_dedupe::stamp(
            x,
            y,
            frame.width,
            frame.height,
            &frame.pixels,
        ));
    }
    LAST_SKIPPED.store(false, std::sync::atomic::Ordering::SeqCst);
    if let Ok(mut guard) = last_frame().lock() {
        if let Some(cached) = guard.as_mut() {
            cached.x = x;
            cached.y = y;
        }
    }
    Ok(())
}

/// 最近一次绘制的屏幕位置（没有绘制为 None）。
pub fn frame_position() -> Option<(i32, i32)> {
    last_frame()
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|frame| (frame.x, frame.y)))
}

fn capture_protection() -> &'static Mutex<crate::capture_protection::CaptureProtection> {
    CAPTURE_PROTECTION.get_or_init(|| Mutex::new(crate::capture_protection::CaptureProtection::new()))
}

/// 应用捕获保护开关（相同值不重复调用系统 API）。
pub fn apply_capture_policy(exclude: bool) -> Result<(), String> {
    let mut guard = capture_protection()
        .lock()
        .map_err(|_| "捕获保护锁不可用".to_owned())?;
    if let Some(apply) = guard.plan(exclude) {
        crate::overlay::set_capture_excluded(apply)?;
        guard.mark_applied(apply);
    }
    Ok(())
}

/// 覆盖层窗口可能因尺寸变化重建，重建后需要重新应用一次捕获保护。
fn reapply_capture_policy() {
    let Ok(guard) = capture_protection().lock() else {
        return;
    };
    if let Some(current) = guard.current() {
        let _ = crate::overlay::set_capture_excluded(current);
    }
}

fn slot() -> &'static Mutex<Option<Overlay>> {
    OVERLAY.get_or_init(|| Mutex::new(None))
}

/// 解析 `shapes` 数组。非法项直接报错，避免"看起来画了其实没画"。
pub fn parse_shapes(value: &Value) -> Result<Vec<Shape>, String> {
    let array = value
        .as_array()
        .ok_or_else(|| "shapes 必须是数组".to_owned())?;
    if array.len() > MAX_SHAPES {
        return Err(format!("shapes 过多（上限 {MAX_SHAPES}）"));
    }
    let mut shapes = Vec::with_capacity(array.len());
    for item in array {
        let kind = item
            .get("type")
            .and_then(|value| value.as_str())
            .ok_or_else(|| "shape 缺少 type".to_owned())?;
        let number = |key: &str| -> Result<f32, String> {
            item.get(key)
                .and_then(|value| value.as_f64())
                .map(|value| value as f32)
                .ok_or_else(|| format!("shape.{key} 缺失或不是数字"))
        };
        let stroke = item
            .get("stroke")
            .and_then(|value| value.as_f64())
            .map(|value| (value as f32).clamp(0.5, 32.0))
            .unwrap_or(2.0);
        let color = item
            .get("color")
            .and_then(|value| value.as_array())
            .and_then(|items| {
                if items.len() != 4 {
                    return None;
                }
                let mut out = [0.0f32; 4];
                for (index, entry) in items.iter().enumerate() {
                    out[index] = entry.as_f64()? as f32;
                }
                Some(out)
            })
            .unwrap_or([0.0, 1.0, 0.0, 1.0]);
        let shape = match kind {
            "rect" => Shape::Rect {
                x: number("x")?,
                y: number("y")?,
                width: number("width")?,
                height: number("height")?,
                color,
                stroke,
            },
            "line" => Shape::Line {
                x1: number("x1")?,
                y1: number("y1")?,
                x2: number("x2")?,
                y2: number("y2")?,
                color,
                stroke,
            },
            "crosshair" => Shape::Crosshair {
                x: number("x")?,
                y: number("y")?,
                size: number("size").unwrap_or(20.0),
                color,
                stroke,
            },
            "fillRect" | "fill" => Shape::Fill {
                x: number("x")?,
                y: number("y")?,
                width: number("width")?,
                height: number("height")?,
                color,
            },
            "circle" => Shape::Circle {
                x: number("x")?,
                y: number("y")?,
                radius: number("radius")?.abs(),
                color,
                stroke,
            },
            "text" => Shape::Text {
                x: number("x")?,
                y: number("y")?,
                text: item
                    .get("text")
                    .and_then(|value| value.as_str())
                    .ok_or_else(|| "text shape 缺少 text".to_owned())?
                    .chars()
                    .take(128)
                    .collect(),
                size: number("size").unwrap_or(18.0).clamp(8.0, 96.0),
                color,
            },
            other => return Err(format!("未知 shape 类型：{other}")),
        };
        shapes.push(shape);
    }
    Ok(shapes)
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
            windows::Win32::Foundation::HMODULE::default(),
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

fn create_texture(device: &ID3D11Device, width: u32, height: u32) -> Result<ID3D11Texture2D, String> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
        CPUAccessFlags: 0,
        MiscFlags: D3D11_RESOURCE_MISC_SHARED.0 as u32,
    };
    let mut texture: Option<ID3D11Texture2D> = None;
    unsafe {
        device
            .CreateTexture2D(&desc, None, Some(&mut texture))
            .map_err(|error| format!("创建绘制纹理失败：{error}"))?;
    }
    texture.ok_or_else(|| "绘制纹理为空".to_owned())
}

fn create_d2d_context(
    device: &ID3D11Device,
    texture: &ID3D11Texture2D,
) -> Result<ID2D1DeviceContext, String> {
    unsafe {
        let dxgi_device: IDXGIDevice = device
            .cast()
            .map_err(|error| format!("获取 DXGI 设备失败：{error}"))?;
        let d2d_device: ID2D1Device = D2D1CreateDevice(&dxgi_device, None)
            .map_err(|error| format!("创建 D2D 设备失败：{error}"))?;
        let context = d2d_device
            .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
            .map_err(|error| format!("创建 D2D 上下文失败：{error}"))?;
        let surface: IDXGISurface = texture
            .cast()
            .map_err(|error| format!("纹理转 DXGI 表面失败：{error}"))?;
        let properties = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            colorContext: std::mem::ManuallyDrop::new(None),
        };
        let bitmap: ID2D1Bitmap1 = context
            .CreateBitmapFromDxgiSurface(&surface, Some(&properties))
            .map_err(|error| format!("创建 D2D 位图失败：{error}"))?;
        let image: ID2D1Image = bitmap
            .cast()
            .map_err(|error| format!("位图转图像失败：{error}"))?;
        context.SetTarget(&image);
        Ok(context)
    }
}

fn ensure(width: u32, height: u32) -> Result<(), String> {
    let mut guard = slot().lock().map_err(|_| "D3D 覆盖层锁不可用".to_owned())?;
    if let Some(overlay) = guard.as_ref() {
        if overlay.width == width && overlay.height == height {
            return Ok(());
        }
    }
    let (device, context) = create_device()?;
    let texture = create_texture(&device, width, height)?;
    let d2d_context = create_d2d_context(&device, &texture)?;
    *guard = Some(Overlay {
        device,
        context,
        d2d_context,
        texture,
        width,
        height,
    });
    Ok(())
}

fn color(shape: [f32; 4]) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: shape[0],
        g: shape[1],
        b: shape[2],
        a: shape[3],
    }
}

fn brush(context: &ID2D1DeviceContext, value: [f32; 4]) -> Result<ID2D1Brush, String> {
    unsafe {
        let target: ID2D1RenderTarget = context
            .cast()
            .map_err(|error| format!("上下文转渲染目标失败：{error}"))?;
        let solid = target
            .CreateSolidColorBrush(&color(value), None)
            .map_err(|error| format!("创建画刷失败：{error}"))?;
        let brush: ID2D1Brush = solid
            .cast()
            .map_err(|error| format!("画刷转换失败：{error}"))?;
        Ok(brush)
    }
}

fn draw_shapes(context: &ID2D1DeviceContext, shapes: &[Shape]) -> Result<(), String> {
    for shape in shapes {
        match shape {
            Shape::Rect {
                x,
                y,
                width,
                height,
                color,
                stroke,
            } => {
                let rect = D2D_RECT_F {
                    left: *x,
                    top: *y,
                    right: x + width,
                    bottom: y + height,
                };
                let paint = brush(context, *color)?;
                unsafe { context.DrawRectangle(&rect, &paint, *stroke, None) };
            }
            Shape::Line {
                x1,
                y1,
                x2,
                y2,
                color,
                stroke,
            } => {
                let paint = brush(context, *color)?;
                unsafe {
                    context.DrawLine(
                        D2D_POINT_2F { x: *x1, y: *y1 },
                        D2D_POINT_2F { x: *x2, y: *y2 },
                        &paint,
                        *stroke,
                        None,
                    )
                };
            }
            Shape::Crosshair {
                x,
                y,
                size,
                color,
                stroke,
            } => {
                let paint = brush(context, *color)?;
                unsafe {
                    context.DrawLine(
                        D2D_POINT_2F { x: x - size, y: *y },
                        D2D_POINT_2F { x: x + size, y: *y },
                        &paint,
                        *stroke,
                        None,
                    );
                    context.DrawLine(
                        D2D_POINT_2F { x: *x, y: y - size },
                        D2D_POINT_2F { x: *x, y: y + size },
                        &paint,
                        *stroke,
                        None,
                    );
                }
            }
            Shape::Fill {
                x,
                y,
                width,
                height,
                color,
            } => {
                let paint = brush(context, *color)?;
                let rect = D2D_RECT_F {
                    left: *x,
                    top: *y,
                    right: x + width,
                    bottom: y + height,
                };
                unsafe { context.FillRectangle(&rect, &paint); }
            }
            Shape::Circle {
                x,
                y,
                radius,
                color,
                stroke,
            } => {
                let paint = brush(context, *color)?;
                let ellipse = D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: *x, y: *y },
                    radiusX: *radius,
                    radiusY: *radius,
                };
                unsafe { context.DrawEllipse(&ellipse, &paint, *stroke, None) };
            }
            Shape::Text {
                x,
                y,
                text,
                size,
                color,
            } => unsafe {
                let factory: IDWriteFactory =
                    windows::Win32::Graphics::DirectWrite::DWriteCreateFactory(
                        DWRITE_FACTORY_TYPE_SHARED,
                    )
                    .map_err(|error| format!("创建 DirectWrite 工厂失败：{error}"))?;
                let format: IDWriteTextFormat = factory
                    .CreateTextFormat(
                        &HSTRING::from("Microsoft YaHei"),
                        None,
                        DWRITE_FONT_WEIGHT_NORMAL,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        *size,
                        &HSTRING::from("zh-cn"),
                    )
                    .map_err(|error| format!("创建文本格式失败：{error}"))?;
                let wide: Vec<u16> = text.encode_utf16().collect();
                let layout = factory
                    .CreateTextLayout(&wide, &format, 2000.0, 200.0)
                    .map_err(|error| format!("创建文本布局失败：{error}"))?;
                let paint = brush(context, *color)?;
                context.DrawTextLayout(
                    D2D_POINT_2F { x: *x, y: *y },
                    &layout,
                    &paint,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            },
        }
    }
    Ok(())
}

fn readback(overlay: &Overlay) -> Result<Vec<u8>, String> {
    unsafe {
        let staging_desc = D3D11_TEXTURE2D_DESC {
            Width: overlay.width,
            Height: overlay.height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut staging: Option<ID3D11Texture2D> = None;
        overlay
            .device
            .CreateTexture2D(&staging_desc, None, Some(&mut staging))
            .map_err(|error| format!("创建回读纹理失败：{error}"))?;
        let staging = staging.ok_or("回读纹理为空")?;
        let source: ID3D11Resource = overlay
            .texture
            .cast()
            .map_err(|error| format!("纹理转换失败：{error}"))?;
        let target: ID3D11Resource = staging
            .cast()
            .map_err(|error| format!("纹理转换失败：{error}"))?;
        overlay.context.CopyResource(&target, &source);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        overlay
            .context
            .Map(&target, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .map_err(|error| format!("映射回读纹理失败：{error}"))?;
        let mut pixels = vec![0u8; (overlay.width * overlay.height * 4) as usize];
        for row in 0..overlay.height as usize {
            let start = (mapped.pData as *const u8).add(row * mapped.RowPitch as usize);
            let row_bytes = overlay.width as usize * 4;
            let source_row = std::slice::from_raw_parts(start, row_bytes);
            let target_start = row * row_bytes;
            pixels[target_start..target_start + row_bytes].copy_from_slice(source_row);
        }
        overlay.context.Unmap(&target, 0);
        Ok(pixels)
    }
}

/// 绘制并呈现。`x/y` 是覆盖层左上角的屏幕坐标。
pub fn draw(x: i32, y: i32, width: u32, height: u32, shapes: &[Shape]) -> Result<(), String> {
    let width = width.clamp(16, 4096);
    let height = height.clamp(16, 2160);
    ensure(width, height)?;
    let guard = slot().lock().map_err(|_| "D3D 覆盖层锁不可用".to_owned())?;
    let overlay = guard.as_ref().ok_or("D3D 覆盖层未初始化")?;
    unsafe {
        overlay.d2d_context.BeginDraw();
        overlay.d2d_context.Clear(Some(&D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }));
    }
    draw_shapes(&overlay.d2d_context, shapes)?;
    unsafe {
        overlay
            .d2d_context
            .EndDraw(None, None)
            .map_err(|error| format!("结束绘制失败：{error}"))?;
    }
    let pixels = readback(overlay)?;
    present_with_dedupe(x, y, width, height, &pixels)?;
    Ok(())
}

/// 隐藏覆盖层。
pub fn hide() -> Result<(), String> {
    reset_dedupe();
    crate::overlay::hide()
}

/// 状态。
pub fn status() -> Value {
    let Ok(guard) = slot().lock() else {
        return json!({ "ok": false, "error": "D3D 覆盖层锁不可用" });
    };
    match guard.as_ref() {
        None => json!({ "ok": true, "created": false, "backend": "d3d" }),
        Some(overlay) => json!({
            "ok": true,
            "created": true,
            "backend": "d3d",
            "width": overlay.width,
            "height": overlay.height,
        }),
    }
}

/// HUD 胶囊参数（原版「魔盒状态胶囊两行版 / 自动罗盘顶部胶囊」的通用复刻）。
#[derive(Debug, Clone, PartialEq)]
pub struct HudSpec {
    pub text: String,
    pub detail: String,
    pub progress: Option<f32>,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: u32,
    pub height: u32,
}

impl HudSpec {
    /// 从 JSON 解析并做边界收敛：text 必填，进度 0..1，宽高有上下限。
    pub fn from_value(value: &Value) -> Result<Self, String> {
        let text = value
            .get("text")
            .and_then(|item| item.as_str())
            .map(str::trim)
            .unwrap_or("");
        if text.is_empty() {
            return Err("HUD 缺少 text".to_owned());
        }
        let text: String = text.chars().take(120).collect();
        let detail: String = value
            .get("detail")
            .and_then(|item| item.as_str())
            .unwrap_or("")
            .chars()
            .take(160)
            .collect();
        let progress = value
            .get("progress")
            .and_then(|item| item.as_f64())
            .map(|value| (value as f32).clamp(0.0, 1.0));
        let x = value
            .get("x")
            .and_then(|item| item.as_i64())
            .map(|value| value.clamp(-8192, 16384) as i32);
        let y = value
            .get("y")
            .and_then(|item| item.as_i64())
            .map(|value| value.clamp(-8192, 16384) as i32);
        let width = value
            .get("width")
            .and_then(|item| item.as_u64())
            .map(|value| value.clamp(240, 1000) as u32)
            .unwrap_or(360);
        let height = value
            .get("height")
            .and_then(|item| item.as_u64())
            .map(|value| value.clamp(56, 200) as u32)
            .unwrap_or(72);
        Ok(Self {
            text,
            detail,
            progress,
            x,
            y,
            width,
            height,
        })
    }
}

fn draw_text(
    context: &ID2D1DeviceContext,
    text: &str,
    size: f32,
    origin: D2D_POINT_2F,
    color: [f32; 4],
) -> Result<(), String> {
    unsafe {
        let factory: IDWriteFactory = windows::Win32::Graphics::DirectWrite::DWriteCreateFactory(
            DWRITE_FACTORY_TYPE_SHARED,
        )
        .map_err(|error| format!("创建 DirectWrite 工厂失败：{error}"))?;
        let format: IDWriteTextFormat = factory
            .CreateTextFormat(
                &HSTRING::from("Microsoft YaHei"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                &HSTRING::from("zh-cn"),
            )
            .map_err(|error| format!("创建文本格式失败：{error}"))?;
        let wide: Vec<u16> = text.encode_utf16().collect();
        let layout = factory
            .CreateTextLayout(&wide, &format, 2000.0, 80.0)
            .map_err(|error| format!("创建文本布局失败：{error}"))?;
        let paint = brush(context, color)?;
        context.DrawTextLayout(origin, &layout, &paint, D2D1_DRAW_TEXT_OPTIONS_NONE);
    }
    Ok(())
}

/// 渲染 HUD 胶囊：圆角背景、边框、标题、副标题、可选进度条。
/// 返回实际呈现位置（未指定时默认屏幕顶部居中）。
pub fn draw_hud(spec: &HudSpec) -> Result<(i32, i32), String> {
    ensure(spec.width, spec.height)?;
    let guard = slot().lock().map_err(|_| "D3D 覆盖层锁不可用".to_owned())?;
    let overlay = guard.as_ref().ok_or("D3D 覆盖层未初始化")?;
    let width = spec.width as f32;
    let height = spec.height as f32;
    let rect = D2D_RECT_F {
        left: 1.0,
        top: 1.0,
        right: width - 1.0,
        bottom: height - 1.0,
    };
    let rounded = D2D1_ROUNDED_RECT {
        rect,
        radiusX: 14.0,
        radiusY: 14.0,
    };
    let target: ID2D1RenderTarget = overlay
        .d2d_context
        .cast()
        .map_err(|error| format!("上下文转渲染目标失败：{error}"))?;
    unsafe {
        overlay.d2d_context.BeginDraw();
        overlay.d2d_context.Clear(Some(&D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }));
        let background = brush(&overlay.d2d_context, [0.07, 0.09, 0.12, 0.82])?;
        let border = brush(&overlay.d2d_context, [0.25, 0.9, 0.7, 0.9])?;
        target.FillRoundedRectangle(&rounded, &background);
        target.DrawRoundedRectangle(&rounded, &border, 1.5, None);
        if let Some(progress) = spec.progress {
            let pad = 14.0;
            let bar_top = height - 14.0;
            let track = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: pad,
                    top: bar_top,
                    right: width - pad,
                    bottom: bar_top + 6.0,
                },
                radiusX: 3.0,
                radiusY: 3.0,
            };
            let track_brush = brush(&overlay.d2d_context, [1.0, 1.0, 1.0, 0.14])?;
            target.FillRoundedRectangle(&track, &track_brush);
            let filled = (width - pad * 2.0) * progress;
            if filled > 0.5 {
                let fill = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: pad,
                        top: bar_top,
                        right: pad + filled,
                        bottom: bar_top + 6.0,
                    },
                    radiusX: 3.0,
                    radiusY: 3.0,
                };
                let accent = brush(&overlay.d2d_context, [0.25, 0.9, 0.7, 1.0])?;
                target.FillRoundedRectangle(&fill, &accent);
            }
        }
    }
    draw_text(
        &overlay.d2d_context,
        &spec.text,
        18.0,
        D2D_POINT_2F { x: 14.0, y: 8.0 },
        [1.0, 1.0, 1.0, 1.0],
    )?;
    if !spec.detail.is_empty() {
        draw_text(
            &overlay.d2d_context,
            &spec.detail,
            12.0,
            D2D_POINT_2F { x: 14.0, y: 34.0 },
            [0.78, 0.85, 0.9, 0.95],
        )?;
    }
    unsafe {
        overlay
            .d2d_context
            .EndDraw(None, None)
            .map_err(|error| format!("结束绘制失败：{error}"))?;
    }
    let pixels = readback(overlay)?;
    let (screen_width, _) = crate::win::screen_size();
    let x = spec
        .x
        .unwrap_or_else(|| ((screen_width - spec.width as i32) / 2).max(0));
    let y = spec.y.unwrap_or(20);
    present_with_dedupe(x, y, spec.width, spec.height, &pixels)?;
    Ok((x, y))
}
/// 堆叠渲染的一条胶囊（相对堆叠原点的偏移与透明度）。
#[derive(Debug, Clone, PartialEq)]
pub struct StackCapsule {
    pub text: String,
    pub detail: String,
    pub progress: Option<f32>,
    /// 相对堆叠原点的绝对纵向位置（含堆叠序号与入场/退场偏移）。
    pub top: i32,
    pub alpha: f32,
}

/// 渲染胶囊堆叠：一次呈现多行（入场/退场由调用方给 offset_y 与 alpha），
/// 返回实际呈现的 (width, total_height)。
pub fn draw_hud_stack(
    capsules: &[StackCapsule],
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    spacing: i32,
) -> Result<(u32, u32), String> {
    if capsules.is_empty() {
        return Err("胶囊堆叠至少需要一条".to_owned());
    }
    let width = width.clamp(240, 1000);
    let height = height.clamp(56, 200);
    let spacing = spacing.clamp(0, 64);
    let count = capsules.len() as u32;
    let total_height = count
        .saturating_mul(height)
        .saturating_add((count - 1).saturating_mul(spacing as u32))
        .min(2160);
    ensure(width, total_height)?;
    let guard = slot().lock().map_err(|_| "D3D 覆盖层锁不可用".to_owned())?;
    let overlay = guard.as_ref().ok_or("D3D 覆盖层未初始化")?;
    let target: ID2D1RenderTarget = overlay
        .d2d_context
        .cast()
        .map_err(|error| format!("上下文转渲染目标失败：{error}"))?;
    unsafe {
        overlay.d2d_context.BeginDraw();
        overlay.d2d_context.Clear(Some(&D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }));
    }
    let width_f = width as f32;
    let height_f = height as f32;
    for capsule in capsules {
        let alpha = capsule.alpha.clamp(0.0, 1.0);
        if alpha <= 0.01 {
            continue;
        }
        let base = capsule.top;
        let rounded = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: 1.0,
                top: base as f32 + 1.0,
                right: width_f - 1.0,
                bottom: base as f32 + height_f - 1.0,
            },
            radiusX: 14.0,
            radiusY: 14.0,
        };
        let background = brush(&overlay.d2d_context, [0.07, 0.09, 0.12, 0.82 * alpha])?;
        let border = brush(&overlay.d2d_context, [0.25, 0.9, 0.7, 0.9 * alpha])?;
        unsafe {
            target.FillRoundedRectangle(&rounded, &background);
            target.DrawRoundedRectangle(&rounded, &border, 1.5, None);
        }
        if let Some(progress) = capsule.progress {
            let pad = 14.0;
            let bar_top = base as f32 + height_f - 14.0;
            let track = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: pad,
                    top: bar_top,
                    right: width_f - pad,
                    bottom: bar_top + 6.0,
                },
                radiusX: 3.0,
                radiusY: 3.0,
            };
            let track_brush = brush(&overlay.d2d_context, [1.0, 1.0, 1.0, 0.14 * alpha])?;
            unsafe {
                target.FillRoundedRectangle(&track, &track_brush);
            }
            let filled = (width_f - pad * 2.0) * progress.clamp(0.0, 1.0);
            if filled > 0.5 {
                let fill = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: pad,
                        top: bar_top,
                        right: pad + filled,
                        bottom: bar_top + 6.0,
                    },
                    radiusX: 3.0,
                    radiusY: 3.0,
                };
                let accent = brush(&overlay.d2d_context, [0.25, 0.9, 0.7, alpha])?;
                unsafe {
                    target.FillRoundedRectangle(&fill, &accent);
                }
            }
        }
        draw_text(
            &overlay.d2d_context,
            &capsule.text,
            18.0,
            D2D_POINT_2F {
                x: 14.0,
                y: base as f32 + 8.0,
            },
            [1.0, 1.0, 1.0, alpha],
        )?;
        if !capsule.detail.is_empty() {
            draw_text(
                &overlay.d2d_context,
                &capsule.detail,
                12.0,
                D2D_POINT_2F {
                    x: 14.0,
                    y: base as f32 + 34.0,
                },
                [0.78, 0.85, 0.9, 0.95 * alpha],
            )?;
        }
    }
    unsafe {
        overlay
            .d2d_context
            .EndDraw(None, None)
            .map_err(|error| format!("结束绘制失败：{error}"))?;
    }
    let pixels = readback(overlay)?;
    present_with_dedupe(x, y, width, total_height, &pixels)?;
    Ok((width, total_height))
}

#[cfg(test)]
mod tests {
    use super::parse_shapes;
    use serde_json::json;

    #[test]
    fn parses_known_shapes() {
        let shapes = parse_shapes(&json!([
            {"type": "rect", "x": 1, "y": 2, "width": 30, "height": 40},
            {"type": "line", "x1": 0, "y1": 0, "x2": 10, "y2": 10},
            {"type": "crosshair", "x": 5, "y": 5},
            {"type": "text", "x": 1, "y": 1, "text": "hi"}
        ]))
        .expect("parse");
        assert_eq!(shapes.len(), 4);
    }

    #[test]
    fn rejects_unknown_and_missing_fields() {
        assert!(parse_shapes(&json!([{"type": "circle", "x": 1}])).is_err());
        assert!(parse_shapes(&json!([{"type": "rect", "x": 1}])).is_err());
        assert!(parse_shapes(&json!({"not": "array"})).is_err());
    }

    #[test]
    fn parses_circle_and_clamps_hud() {
        let shapes = parse_shapes(&json!([{"type": "circle", "x": 10, "y": 10, "radius": 40}])).expect("parse");
        assert!(matches!(shapes[0], super::Shape::Circle { radius, .. } if (radius - 40.0).abs() < 1e-3));
        let hud = super::HudSpec::from_value(&json!({
            "text": "  自动罗盘 第 3 波  ",
            "detail": "清理魂塔",
            "progress": 1.7,
            "width": 10,
            "height": 9999
        }))
        .expect("hud");
        assert_eq!(hud.text, "自动罗盘 第 3 波");
        assert_eq!(hud.progress, Some(1.0));
        assert_eq!(hud.width, 240);
        assert_eq!(hud.height, 200);
        assert!(super::HudSpec::from_value(&json!({"text": "   "})).is_err());
    }

    #[test]
    fn text_is_truncated() {
        let long = "a".repeat(300);
        let shapes = parse_shapes(&json!([{"type": "text", "x": 0, "y": 0, "text": long}])).expect("parse");
        match &shapes[0] {
            super::Shape::Text { text, .. } => assert_eq!(text.chars().count(), 128),
            _ => panic!("expected text"),
        }
    }
}
