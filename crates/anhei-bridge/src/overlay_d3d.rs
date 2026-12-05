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
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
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
    crate::overlay::present_bgra(x, y, width, height, &pixels)
}

/// 隐藏覆盖层。
pub fn hide() -> Result<(), String> {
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
    fn text_is_truncated() {
        let long = "a".repeat(300);
        let shapes = parse_shapes(&json!([{"type": "text", "x": 0, "y": 0, "text": long}])).expect("parse");
        match &shapes[0] {
            super::Shape::Text { text, .. } => assert_eq!(text.chars().count(), 128),
            _ => panic!("expected text"),
        }
    }
}
