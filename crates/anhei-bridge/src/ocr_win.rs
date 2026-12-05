//! Windows 原生 OCR 后端（Windows.Media.Ocr）。
//!
//! 不走文件：直接把内存里的 BGRA 像素包装成 `SoftwareBitmap`，避开 StorageFile 的
//! 代理访问限制（受限进程读不到桌面文件时会报"拒绝访问"）。识别语言来自系统安装的
//! OCR 语言包，例如 `zh-Hans-CN`、`en-GB`。

use windows::core::HSTRING;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

/// 单个词的文本与包围盒（像素，原点在图像左上角）。
#[derive(Debug, Clone, PartialEq)]
pub struct OcrWord {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// 一行文本及其合并包围盒。
#[derive(Debug, Clone, PartialEq)]
pub struct OcrLine {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub words: Vec<OcrWord>,
}

/// 一次识别的完整结果。
#[derive(Debug, Clone, PartialEq)]
pub struct OcrText {
    pub text: String,
    pub language: String,
    pub lines: Vec<OcrLine>,
}

fn to_message(error: windows::core::Error) -> String {
    format!("Windows OCR 失败：{error}")
}

/// 识别 BGRA 像素中的文字。`language` 为空时使用系统用户配置语言。
/// 预热：跑一次极小的识别，让 OCR 引擎与语言包完成初始化。
pub fn warmup(language: &str) -> Result<(), String> {
    let bgra = vec![255u8; 8 * 8 * 4];
    recognize(&bgra, 8, 8, language).map(|_| ())
}

pub fn recognize(bgra: &[u8], width: u32, height: u32, language: &str) -> Result<OcrText, String> {
    if width == 0 || height == 0 {
        return Err("图像尺寸无效".to_owned());
    }
    let expected = (width as usize) * (height as usize) * 4;
    if bgra.len() != expected {
        return Err(format!(
            "像素长度不符：期望 {expected}，实际 {}",
            bgra.len()
        ));
    }

        let writer = DataWriter::new().map_err(to_message)?;
        writer.WriteBytes(bgra).map_err(to_message)?;
        let buffer = writer.DetachBuffer().map_err(to_message)?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &buffer,
            BitmapPixelFormat::Bgra8,
            width as i32,
            height as i32,
        )
        .map_err(to_message)?;

        let engine = if language.is_empty() {
            OcrEngine::TryCreateFromUserProfileLanguages().map_err(to_message)?
        } else {
            let requested = Language::CreateLanguage(&HSTRING::from(language))
                .ok()
                .and_then(|lang| OcrEngine::TryCreateFromLanguage(&lang).ok());
            requested
                .or_else(|| OcrEngine::TryCreateFromUserProfileLanguages().ok())
                .ok_or_else(|| "系统没有可用的 OCR 语言包".to_owned())?
        };

        let result = engine
            .RecognizeAsync(&bitmap)
            .map_err(to_message)?
            .get()
            .map_err(to_message)?;

        let text = result.Text().map_err(to_message)?.to_string_lossy();
        let language_tag = engine
            .RecognizerLanguage()
            .ok()
            .and_then(|item| item.LanguageTag().ok())
            .map(|item| item.to_string_lossy())
            .unwrap_or_default();

        let mut lines = Vec::new();
        let line_count = result.Lines().map_err(to_message)?.Size().map_err(to_message)?;
        for line_index in 0..line_count {
            let line = result
                .Lines()
                .map_err(to_message)?
                .GetAt(line_index)
                .map_err(to_message)?;
            let words_view = line.Words().map_err(to_message)?;
            let word_count = words_view.Size().map_err(to_message)?;
            let mut words = Vec::new();
            let (mut min_x, mut min_y, mut max_x, mut max_y) =
                (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            let mut line_text = String::new();
            for word_index in 0..word_count {
                let word = words_view.GetAt(word_index).map_err(to_message)?;
                let rect = word.BoundingRect().map_err(to_message)?;
                let content = word.Text().map_err(to_message)?.to_string_lossy();
                min_x = min_x.min(rect.X);
                min_y = min_y.min(rect.Y);
                max_x = max_x.max(rect.X + rect.Width);
                max_y = max_y.max(rect.Y + rect.Height);
                line_text.push_str(&content);
                words.push(OcrWord {
                    text: content,
                    x: rect.X,
                    y: rect.Y,
                    width: rect.Width,
                    height: rect.Height,
                });
            }
            if words.is_empty() {
                continue;
            }
            lines.push(OcrLine {
                text: line_text,
                x: min_x,
                y: min_y,
                width: max_x - min_x,
                height: max_y - min_y,
                words,
            });
        }

        Ok(OcrText {
            text,
            language: language_tag,
            lines,
        })
}
