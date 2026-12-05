//! 最小 BMP 解码：只支持本应用自己产出的格式（BI_RGB，24/32 位，行对齐 4 字节）。
//!
//! 存在的意义：`win::capture_region` 把抓屏写成 BMP，视觉匹配要把这份字节读回内存，
//! 不再经过第三方图像库，保持"零外部依赖、离线可构建"。

/// 解码后的位图。
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedBmp {
    pub width: u32,
    pub height: u32,
    /// 行优先 RGBA，长度严格等于 width*height*4。
    pub rgba: Vec<u8>,
}

fn u16_at(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([data[offset], data[offset + 1]])
}

fn u32_at(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ])
}

fn i32_at(data: &[u8], offset: usize) -> i32 {
    u32_at(data, offset) as i32
}

/// 解码 BMP。失败时返回一句可展示的中文原因，不 panic。
pub fn decode(data: &[u8]) -> Result<DecodedBmp, String> {
    if data.len() < 54 {
        return Err("BMP 过短：不足文件头长度".to_owned());
    }
    if &data[0..2] != b"BM" {
        return Err("BMP 魔数不匹配".to_owned());
    }
    let pixel_offset = u32_at(data, 10) as usize;
    let header_size = u32_at(data, 14);
    if header_size < 40 {
        return Err(format!("不支持的 BMP 信息头：{header_size} 字节"));
    }
    let width = i32_at(data, 18);
    let height = i32_at(data, 22);
    let planes = u16_at(data, 26);
    let bit_count = u16_at(data, 28);
    let compression = u32_at(data, 30);
    if planes != 1 {
        return Err(format!("不支持的平面数：{planes}"));
    }
    if compression != 0 {
        return Err(format!("不支持压缩的 BMP：compression={compression}"));
    }
    if bit_count != 24 && bit_count != 32 {
        return Err(format!("不支持的位深：{bit_count}"));
    }
    if width <= 0 {
        return Err(format!("BMP 宽度无效：{width}"));
    }
    let top_down = height < 0;
    let rows = if top_down { -height } else { height };
    if rows <= 0 {
        return Err(format!("BMP 高度无效：{height}"));
    }
    let width = width as u32;
    let rows = rows as u32;
    let bytes_per_pixel = (bit_count / 8) as usize;
    let stride = ((width as usize * bytes_per_pixel) + 3) & !3;
    let needed = pixel_offset
        .checked_add(stride.saturating_mul(rows as usize))
        .ok_or_else(|| "BMP 尺寸溢出".to_owned())?;
    if data.len() < needed {
        return Err(format!(
            "BMP 数据不完整：需要 {needed} 字节，实际 {}",
            data.len()
        ));
    }

    let mut rgba = vec![0u8; (width as usize) * (rows as usize) * 4];
    for row in 0..rows as usize {
        let source_row = if top_down { row } else { rows as usize - 1 - row };
        let source_start = pixel_offset + source_row * stride;
        let target_start = row * width as usize * 4;
        for column in 0..width as usize {
            let source = source_start + column * bytes_per_pixel;
            let target = target_start + column * 4;
            rgba[target] = data[source + 2];
            rgba[target + 1] = data[source + 1];
            rgba[target + 2] = data[source];
            rgba[target + 3] = if bytes_per_pixel == 4 { data[source + 3] } else { 255 };
        }
    }
    Ok(DecodedBmp {
        width,
        height: rows,
        rgba,
    })
}

/// 把 RGBA 编码为 32 位 BMP（自上而下、alpha 置 255），供 WGC 抓屏落盘。
pub fn encode_rgba32(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("尺寸无效".to_owned());
    }
    let expected = (width as usize) * (height as usize) * 4;
    if rgba.len() != expected {
        return Err(format!("像素长度不符：期望 {expected}，实际 {}", rgba.len()));
    }
    let pixel_bytes = expected;
    let offset = 54usize;
    let mut out = vec![0u8; offset + pixel_bytes];
    out[0] = b'B';
    out[1] = b'M';
    out[2..6].copy_from_slice(&((offset + pixel_bytes) as u32).to_le_bytes());
    out[10..14].copy_from_slice(&(offset as u32).to_le_bytes());
    out[14..18].copy_from_slice(&40u32.to_le_bytes());
    out[18..22].copy_from_slice(&(width as i32).to_le_bytes());
    out[22..26].copy_from_slice(&(-(height as i32)).to_le_bytes());
    out[26..28].copy_from_slice(&1u16.to_le_bytes());
    out[28..30].copy_from_slice(&32u16.to_le_bytes());
    for index in 0..width as usize * height as usize {
        let source = index * 4;
        let target = offset + index * 4;
        out[target] = rgba[source + 2];
        out[target + 1] = rgba[source + 1];
        out[target + 2] = rgba[source];
        out[target + 3] = 255;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::decode;

    /// 构造一张 24 位 BMP；像素按行优先、自下而上写入，颜色用 (r,g,b) 数组。
    fn build_bmp(width: u32, height: u32, pixels: &[(u8, u8, u8)]) -> Vec<u8> {
        let stride = ((width as usize * 3) + 3) & !3;
        let pixel_bytes = stride * height as usize;
        let offset = 54usize;
        let mut out = vec![0u8; offset + pixel_bytes];
        out[0] = b'B';
        out[1] = b'M';
        out[2..6].copy_from_slice(&((offset + pixel_bytes) as u32).to_le_bytes());
        out[10..14].copy_from_slice(&(offset as u32).to_le_bytes());
        out[14..18].copy_from_slice(&40u32.to_le_bytes());
        out[18..22].copy_from_slice(&(width as i32).to_le_bytes());
        out[22..26].copy_from_slice(&(height as i32).to_le_bytes());
        out[26..28].copy_from_slice(&1u16.to_le_bytes());
        out[28..30].copy_from_slice(&24u16.to_le_bytes());
        for row in 0..height as usize {
            let target_row = height as usize - 1 - row;
            for column in 0..width as usize {
                let (r, g, b) = pixels[target_row * width as usize + column];
                let at = offset + row * stride + column * 3;
                out[at] = b;
                out[at + 1] = g;
                out[at + 2] = r;
            }
        }
        out
    }

    #[test]
    fn decodes_bottom_up_rows_in_visual_order() {
        // 2x2：左上红、右上绿、左下蓝、右下白。
        let bmp = build_bmp(
            2,
            2,
            &[(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 255)],
        );
        let decoded = decode(&bmp).expect("decode");
        assert_eq!(decoded.width, 2);
        assert_eq!(decoded.height, 2);
        assert_eq!(&decoded.rgba[0..4], &[255, 0, 0, 255]);
        assert_eq!(&decoded.rgba[4..8], &[0, 255, 0, 255]);
        assert_eq!(&decoded.rgba[8..12], &[0, 0, 255, 255]);
        assert_eq!(&decoded.rgba[12..16], &[255, 255, 255, 255]);
    }

    #[test]
    fn rejects_truncated_and_foreign_data() {
        assert!(decode(b"BM").is_err());
        let mut bmp = build_bmp(1, 1, &[(1, 2, 3)]);
        bmp.truncate(57);
        assert!(decode(&bmp).is_err());
        let mut bad_magic = build_bmp(1, 1, &[(1, 2, 3)]);
        bad_magic[0] = b'X';
        assert!(decode(&bad_magic).is_err());
    }

    #[test]
    fn rejects_compressed_header() {
        let mut bmp = build_bmp(1, 1, &[(1, 2, 3)]);
        bmp[30..34].copy_from_slice(&1u32.to_le_bytes());
        let error = decode(&bmp).expect_err("compressed");
        assert!(error.contains("压缩"));
    }
}
