//! GPU 模板匹配：D3D11 计算着色器做 ZNCC（复刻原版 `vision::template_gpu` 的思路）。
//!
//! 只做纯计算，不创建窗口、不读屏：输入是内存里的帧与模板，输出最佳命中坐标。
//! 设备不可用（远程桌面/驱动异常/特性级别不足）时由调用方回退 CPU 匹配。

#![cfg(windows)]

use windows::core::{s, Interface};
use windows::Win32::Graphics::Direct3D::{
    D3D11_SRV_DIMENSION_BUFFEREX, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
    D3D_FEATURE_LEVEL_12_0, D3D_FEATURE_LEVEL_12_1, ID3DInclude,
};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_SHADER_RESOURCE, D3D11_BIND_UNORDERED_ACCESS,
    D3D11_BUFFEREX_SRV, D3D11_BUFFER_DESC, D3D11_BUFFER_UAV, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ,
    D3D11_RESOURCE_MISC_BUFFER_STRUCTURED, D3D11_SDK_VERSION, D3D11_SHADER_RESOURCE_VIEW_DESC,
    D3D11_SHADER_RESOURCE_VIEW_DESC_0, D3D11_SUBRESOURCE_DATA, D3D11_UAV_DIMENSION_BUFFER,
    D3D11_UNORDERED_ACCESS_VIEW_DESC, D3D11_UNORDERED_ACCESS_VIEW_DESC_0, D3D11_USAGE_DEFAULT,
    D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Buffer, ID3D11ComputeShader, ID3D11Device,
    ID3D11DeviceContext, ID3D11Resource, ID3D11ShaderResourceView, ID3D11UnorderedAccessView,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN;

use crate::bmp::DecodedBmp;

/// 着色器源码（编译期嵌入；运行时不读文件）。
const SHADER: &str = include_str!("gpu_match.hlsl");

/// 超过这个计算量（候选窗口数 × 模板像素）才值得走 GPU。
pub const GPU_WORK_THRESHOLD: u64 = 20_000_000;
/// 候选点上限，避免回读缓冲过大（4M × 4B = 16MB）。
pub const MAX_CANDIDATES: u64 = 4_000_000;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Params {
    frame_w: u32,
    frame_h: u32,
    tpl_w: u32,
    tpl_h: u32,
    region_x: u32,
    region_y: u32,
    region_w: u32,
    region_h: u32,
    tpl_mean: f32,
    tpl_var: f32,
    pad0: u32,
    pad1: u32,
}

/// 一次匹配的参数与结果。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuHit {
    pub x: f32,
    pub y: f32,
    pub score: f32,
}

struct Pipeline {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    shader: ID3D11ComputeShader,
}

fn create_pipeline() -> Result<Pipeline, String> {
    let levels = [
        D3D_FEATURE_LEVEL_12_1,
        D3D_FEATURE_LEVEL_12_0,
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
    ];
    let mut device: Option<ID3D11Device> = None;
    let mut context: Option<ID3D11DeviceContext> = None;
    let mut level = D3D_FEATURE_LEVEL_11_0;
    unsafe {
        D3D11CreateDevice(
            None,
            windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE,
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
    if level.0 < D3D_FEATURE_LEVEL_11_0.0 {
        return Err(format!("设备特性级别不足（{:?}），无法运行计算着色器", level));
    }
    let device = device.ok_or("D3D11 设备为空")?;
    let context = context.ok_or("D3D11 上下文为空")?;

    let source = SHADER.trim_start_matches('\u{feff}');
    let mut blob = None;
    let mut error = None;
    let compile = unsafe {
        D3DCompile(
            source.as_ptr() as *const _,
            source.len(),
            s!("gpu_match.hlsl"),
            None,
            None::<&ID3DInclude>,
            s!("main"),
            s!("cs_5_0"),
            0,
            0,
            &mut blob,
            Some(&mut error),
        )
    };
    if let Err(compile_error) = compile {
        let detail = error
            .map(|blob| unsafe {
                String::from_utf8_lossy(std::slice::from_raw_parts(
                    blob.GetBufferPointer() as *const u8,
                    blob.GetBufferSize(),
                ))
                .to_string()
            })
            .unwrap_or_default();
        return Err(format!("计算着色器编译失败：{compile_error:?} {detail}"));
    }
    let blob = blob.ok_or("着色器字节码为空")?;
    let bytes = unsafe {
        std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize())
    };
    let mut shader: Option<ID3D11ComputeShader> = None;
    unsafe {
        device
            .CreateComputeShader(bytes, None, Some(&mut shader))
            .map_err(|error| format!("创建计算着色器失败：{error}"))?;
    }
    Ok(Pipeline {
        device,
        context,
        shader: shader.ok_or("计算着色器为空")?,
    })
}

fn buffer(
    device: &ID3D11Device,
    bytes: u32,
    bind: u32,
    usage: windows::Win32::Graphics::Direct3D11::D3D11_USAGE,
    cpu: u32,
    stride: u32,
    data: Option<&[u8]>,
) -> Result<ID3D11Buffer, String> {
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: bytes,
        Usage: usage,
        BindFlags: bind,
        CPUAccessFlags: cpu,
        MiscFlags: if stride > 0 {
            D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0 as u32
        } else {
            0
        },
        StructureByteStride: stride,
    };
    let mut handle: Option<ID3D11Buffer> = None;
    unsafe {
        match data {
            Some(slice) => {
                let initial = D3D11_SUBRESOURCE_DATA {
                    pSysMem: slice.as_ptr() as *const _,
                    SysMemPitch: 0,
                    SysMemSlicePitch: 0,
                };
                device
                    .CreateBuffer(&desc, Some(&initial), Some(&mut handle))
                    .map_err(|error| format!("创建缓冲失败：{error}"))?;
            }
            None => device
                .CreateBuffer(&desc, None, Some(&mut handle))
                .map_err(|error| format!("创建缓冲失败：{error}"))?,
        }
    }
    handle.ok_or_else(|| "缓冲为空".to_owned())
}

fn srv(
    device: &ID3D11Device,
    buffer: &ID3D11Buffer,
    elements: u32,
) -> Result<ID3D11ShaderResourceView, String> {
    let desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
        Format: DXGI_FORMAT_UNKNOWN,
        ViewDimension: D3D11_SRV_DIMENSION_BUFFEREX,
        Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
            BufferEx: D3D11_BUFFEREX_SRV {
                FirstElement: 0,
                NumElements: elements,
                Flags: 0,
            },
        },
    };
    let resource: ID3D11Resource = buffer.cast().map_err(|error| format!("资源转换失败：{error}"))?;
    let mut view: Option<ID3D11ShaderResourceView> = None;
    unsafe {
        device
            .CreateShaderResourceView(&resource, Some(&desc), Some(&mut view))
            .map_err(|error| format!("创建 SRV 失败：{error}"))?;
    }
    view.ok_or_else(|| "SRV 为空".to_owned())
}

fn uav(
    device: &ID3D11Device,
    buffer: &ID3D11Buffer,
    elements: u32,
) -> Result<ID3D11UnorderedAccessView, String> {
    let desc = D3D11_UNORDERED_ACCESS_VIEW_DESC {
        Format: DXGI_FORMAT_UNKNOWN,
        ViewDimension: D3D11_UAV_DIMENSION_BUFFER,
        Anonymous: D3D11_UNORDERED_ACCESS_VIEW_DESC_0 {
            Buffer: D3D11_BUFFER_UAV {
                FirstElement: 0,
                NumElements: elements,
                Flags: 0,
            },
        },
    };
    let resource: ID3D11Resource = buffer.cast().map_err(|error| format!("资源转换失败：{error}"))?;
    let mut view: Option<ID3D11UnorderedAccessView> = None;
    unsafe {
        device
            .CreateUnorderedAccessView(&resource, Some(&desc), Some(&mut view))
            .map_err(|error| format!("创建 UAV 失败：{error}"))?;
    }
    view.ok_or_else(|| "UAV 为空".to_owned())
}

fn f32_bytes(values: &[f32]) -> &[u8] {
    unsafe {
        std::slice::from_raw_parts(
            values.as_ptr() as *const u8,
            std::mem::size_of_val(values),
        )
    }
}

fn gray_of(pixel: [u8; 4]) -> f32 {
    (0.299 * f32::from(pixel[0]) + 0.587 * f32::from(pixel[1]) + 0.114 * f32::from(pixel[2])) / 255.0
}

/// 帧区域转灰度（行优先）。
pub fn gray_region(frame: &DecodedBmp, region: (u32, u32, u32, u32)) -> Result<Vec<f32>, String> {
    let (x, y, width, height) = region;
    let x1 = x.saturating_add(width).min(frame.width);
    let y1 = y.saturating_add(height).min(frame.height);
    if x1 <= x || y1 <= y {
        return Err("region 不在画面内".to_owned());
    }
    let width = x1 - x;
    let height = y1 - y;
    if (width as usize) * (height as usize) > 4 * 1024 * 1024 {
        return Err("region 过大（超过 4M 像素）".to_owned());
    }
    let mut out = Vec::with_capacity((width * height) as usize);
    for row in y..y1 {
        for column in x..x1 {
            let at = ((row as usize) * (frame.width as usize) + column as usize) * 4;
            out.push(gray_of([
                frame.rgba[at],
                frame.rgba[at + 1],
                frame.rgba[at + 2],
                frame.rgba[at + 3],
            ]));
        }
    }
    Ok(out)
}

/// 灰度模板与统计量。
pub fn gray_template(template: &DecodedBmp) -> Result<(Vec<f32>, f32, f32), String> {
    let mut values = Vec::with_capacity((template.width * template.height) as usize);
    for index in 0..(template.width as usize) * (template.height as usize) {
        let at = index * 4;
        if at + 3 >= template.rgba.len() {
            return Err("模板像素数据不完整".to_owned());
        }
        values.push(gray_of([
            template.rgba[at],
            template.rgba[at + 1],
            template.rgba[at + 2],
            template.rgba[at + 3],
        ]));
    }
    let count = values.len() as f32;
    let mean = values.iter().sum::<f32>() / count;
    let var = values.iter().map(|value| value * value).sum::<f32>() / count - mean * mean;
    Ok((values, mean, var))
}

/// 是否值得走 GPU。
pub fn should_use_gpu(frame: &DecodedBmp, template: &DecodedBmp, region: (u32, u32, u32, u32)) -> bool {
    let (x, y, width, height) = region;
    let width = width.min(frame.width.saturating_sub(x));
    let height = height.min(frame.height.saturating_sub(y));
    if template.width > width || template.height > height {
        return false;
    }
    let candidates =
        (width - template.width + 1) as u64 * (height - template.height + 1) as u64;
    let work = candidates * template.width as u64 * template.height as u64;
    candidates > 0 && candidates <= MAX_CANDIDATES && work >= GPU_WORK_THRESHOLD
}

/// 在帧的指定区域内匹配模板；返回全局坐标（区域偏移已加回）。
pub fn find(
    frame: &DecodedBmp,
    template: &DecodedBmp,
    region: (u32, u32, u32, u32),
    threshold: f32,
) -> Result<Option<GpuHit>, String> {
    let (x, y, width, height) = region;
    let width = width.min(frame.width.saturating_sub(x));
    let height = height.min(frame.height.saturating_sub(y));
    if template.width == 0 || template.height == 0 || template.width > width || template.height > height {
        return Err("模板与区域尺寸不匹配".to_owned());
    }
    let candidates = (width - template.width + 1) as u64 * (height - template.height + 1) as u64;
    if candidates > MAX_CANDIDATES {
        return Err("候选点过多，请缩小 region".to_owned());
    }

    let frame_gray = gray_region(frame, (x, y, width, height))?;
    let (tpl_gray, tpl_mean, tpl_var) = gray_template(template)?;
    if tpl_var <= 1e-8 {
        return Ok(None);
    }
    let params = Params {
        frame_w: width,
        frame_h: height,
        tpl_w: template.width,
        tpl_h: template.height,
        region_x: 0,
        region_y: 0,
        region_w: width,
        region_h: height,
        tpl_mean,
        tpl_var,
        pad0: 0,
        pad1: 0,
    };

    let pipeline = create_pipeline()?;
    let frame_buf = buffer(
        &pipeline.device,
        (frame_gray.len() * 4) as u32,
        D3D11_BIND_SHADER_RESOURCE.0 as u32,
        D3D11_USAGE_DEFAULT,
        0,
        4,
        Some(f32_bytes(&frame_gray)),
    )?;
    let tpl_buf = buffer(
        &pipeline.device,
        (tpl_gray.len() * 4) as u32,
        D3D11_BIND_SHADER_RESOURCE.0 as u32,
        D3D11_USAGE_DEFAULT,
        0,
        4,
        Some(f32_bytes(&tpl_gray)),
    )?;
    let score_buf = buffer(
        &pipeline.device,
        (candidates * 4) as u32,
        D3D11_BIND_UNORDERED_ACCESS.0 as u32,
        D3D11_USAGE_DEFAULT,
        0,
        4,
        None,
    )?;
    let staging = buffer(
        &pipeline.device,
        (candidates * 4) as u32,
        0,
        D3D11_USAGE_STAGING,
        D3D11_CPU_ACCESS_READ.0 as u32,
        4,
        None,
    )?;
    let params_buf = buffer(
        &pipeline.device,
        std::mem::size_of::<Params>() as u32,
        D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        D3D11_USAGE_DEFAULT,
        0,
        0,
        Some(unsafe {
            std::slice::from_raw_parts(
                &params as *const Params as *const u8,
                std::mem::size_of::<Params>(),
            )
        }),
    )?;

    let frame_view = srv(&pipeline.device, &frame_buf, frame_gray.len() as u32)?;
    let tpl_view = srv(&pipeline.device, &tpl_buf, tpl_gray.len() as u32)?;
    let score_view = uav(&pipeline.device, &score_buf, candidates as u32)?;

    unsafe {
        pipeline.context.CSSetShader(&pipeline.shader, None);
        pipeline
            .context
            .CSSetConstantBuffers(0, Some(&[Some(params_buf.clone())]));
        pipeline
            .context
            .CSSetShaderResources(0, Some(&[Some(frame_view), Some(tpl_view)]));
        let views = [Some(score_view)];
        pipeline
            .context
            .CSSetUnorderedAccessViews(0, 1, Some(views.as_ptr()), None);
        let groups = candidates.div_ceil(64) as u32;
        pipeline.context.Dispatch(groups, 1, 1);

        let source: ID3D11Resource = score_buf.cast().map_err(|error| format!("资源转换失败：{error}"))?;
        let target: ID3D11Resource = staging.cast().map_err(|error| format!("资源转换失败：{error}"))?;
        pipeline.context.CopyResource(&target, &source);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        pipeline
            .context
            .Map(&target, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .map_err(|error| format!("读回结果失败：{error}"))?;
        let scores = std::slice::from_raw_parts(mapped.pData as *const f32, candidates as usize);
        let mut best_score = f32::MIN;
        let mut best_index = 0usize;
        for (index, score) in scores.iter().enumerate() {
            if *score > best_score {
                best_score = *score;
                best_index = index;
            }
        }
        pipeline.context.Unmap(&target, 0);
        if best_score < threshold {
            return Ok(None);
        }
        let cols = (width - template.width + 1) as usize;
        let ox = (best_index % cols) as f32;
        let oy = (best_index / cols) as f32;
        Ok(Some(GpuHit {
            x: x as f32 + ox + template.width as f32 / 2.0,
            y: y as f32 + oy + template.height as f32 / 2.0,
            score: best_score,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::{find, gray_region, gray_template, should_use_gpu};
    use crate::bmp::DecodedBmp;

    fn solid(width: u32, height: u32, color: [u8; 4]) -> DecodedBmp {
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..width * height {
            rgba.extend_from_slice(&color);
        }
        DecodedBmp {
            width,
            height,
            rgba,
        }
    }

    #[test]
    fn gray_region_matches_pixel_order_and_bounds() {
        let frame = solid(4, 4, [255, 0, 0, 255]);
        let gray = gray_region(&frame, (1, 1, 2, 2)).expect("gray");
        assert_eq!(gray.len(), 4);
        assert!((gray[0] - 0.299).abs() < 1e-3);
        assert!(gray_region(&frame, (4, 4, 1, 1)).is_err());
    }

    #[test]
    fn template_stats_are_computed() {
        let template = solid(2, 2, [0, 255, 0, 255]);
        let (values, mean, var) = gray_template(&template).expect("template");
        assert_eq!(values.len(), 4);
        assert!((mean - 0.587).abs() < 1e-3);
        assert!(var.abs() < 1e-6);
    }

    #[test]
    fn gpu_matches_cpu_when_device_available() {
        use anhei_miaomiao_vision::{
            CapturedFrame, CpuNaiveMatcher, GrayTemplate, Region, TemplateMatcher,
        };
        use std::time::Duration;

        let width = 200u32;
        let height = 150u32;
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        let mut state: u32 = 0x9E37_79B9;
        for index in 0..(width * height) as usize {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let value = (state >> 16) as u8;
            let at = index * 4;
            rgba[at] = value;
            rgba[at + 1] = value.wrapping_add(17);
            rgba[at + 2] = value.wrapping_mul(3);
            rgba[at + 3] = 255;
        }
        let frame = DecodedBmp { width, height, rgba };
        let (tw, th, ox, oy) = (24u32, 24u32, 60u32, 40u32);
        let mut template_rgba = Vec::with_capacity((tw * th * 4) as usize);
        for row in 0..th {
            for column in 0..tw {
                let at = (((row + oy) * width + column + ox) * 4) as usize;
                template_rgba.extend_from_slice(&frame.rgba[at..at + 4]);
            }
        }
        let template = DecodedBmp { width: tw, height: th, rgba: template_rgba };

        let gpu = match find(&frame, &template, (0, 0, width, height), 0.9) {
            Ok(value) => value.expect("gpu hit"),
            Err(error) => {
                eprintln!("跳过 GPU 对照测试（设备不可用）：{error}");
                return;
            }
        };
        let captured = CapturedFrame::new(width, height, frame.rgba.clone());
        let gray = GrayTemplate::from_rgba(&template.rgba, tw, th);
        let cpu = CpuNaiveMatcher::new(0.9)
            .match_template(&captured, &gray, Region::full(width, height), Duration::ZERO)
            .expect("cpu hit");
        assert!(
            (gpu.x - cpu.x).abs() <= 1.0 && (gpu.y - cpu.y).abs() <= 1.0,
            "gpu=({},{}) cpu=({},{})",
            gpu.x,
            gpu.y,
            cpu.x,
            cpu.y
        );
        assert!((gpu.score - cpu.confidence).abs() < 1e-3);
    }

    #[test]
    fn gpu_policy_only_picks_heavy_work() {
        let frame = solid(400, 300, [10, 10, 10, 255]);
        let small = solid(8, 8, [1, 1, 1, 255]);
        let big = solid(48, 48, [1, 1, 1, 255]);
        assert!(!should_use_gpu(&frame, &small, (0, 0, 400, 300)));
        assert!(should_use_gpu(&frame, &big, (0, 0, 400, 300)));
        assert!(!should_use_gpu(&frame, &big, (0, 0, 10, 10)));
        let huge = solid(64, 64, [1, 1, 1, 255]);
        assert!(should_use_gpu(&frame, &huge, (0, 0, 400, 300)));
    }
}
