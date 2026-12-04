//! 截图与录屏：只依赖注入的捕获服务，不直连系统图形接口。

/// 捕获服务抽象；真实实现属于平台层，默认使用内存桩。
pub trait CaptureService {
    /// 抓取一帧，返回编码后的字节。
    fn screenshot(&self) -> Result<Vec<u8>, String>;
    /// 开始录制。
    fn start_record(&mut self) -> Result<(), String>;
    /// 停止录制，返回帧数。
    fn stop_record(&mut self) -> Result<u32, String>;
}

/// 内存桩：记录调用次数，供单测断言。
#[derive(Debug, Default)]
pub struct MockCaptureService {
    pub screenshots: usize,
    pub recording: bool,
    pub frames: u32,
    pub fail: bool,
}

impl CaptureService for MockCaptureService {
    fn screenshot(&self) -> Result<Vec<u8>, String> {
        if self.fail {
            return Err("捕获不可用".to_owned());
        }
        Ok(vec![0x89, b'P', b'N', b'G'])
    }

    fn start_record(&mut self) -> Result<(), String> {
        if self.fail {
            return Err("捕获不可用".to_owned());
        }
        self.recording = true;
        Ok(())
    }

    fn stop_record(&mut self) -> Result<u32, String> {
        if !self.recording {
            return Err("未在录制".to_owned());
        }
        self.recording = false;
        self.frames = 3;
        Ok(self.frames)
    }
}

/// 截图并校验非空。
pub fn take_screenshot(service: &dyn CaptureService) -> Result<Vec<u8>, String> {
    let bytes = service.screenshot()?;
    if bytes.is_empty() {
        return Err("截图为空".to_owned());
    }
    Ok(bytes)
}

/// 录屏一轮：开始 → 停止，返回帧数。
pub fn record_once(service: &mut dyn CaptureService) -> Result<u32, String> {
    service.start_record()?;
    service.stop_record()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshot_returns_bytes() {
        let service = MockCaptureService::default();
        let bytes = take_screenshot(&service).expect("screenshot");
        assert_eq!(bytes.len(), 4);
    }

    #[test]
    fn screenshot_propagates_failure() {
        let service = MockCaptureService {
            fail: true,
            ..MockCaptureService::default()
        };
        assert!(take_screenshot(&service).is_err());
    }

    #[test]
    fn record_once_returns_frame_count() {
        let mut service = MockCaptureService::default();
        let frames = record_once(&mut service).expect("record");
        assert_eq!(frames, 3);
        assert!(!service.recording);
    }

    #[test]
    fn stop_without_start_fails() {
        let mut service = MockCaptureService::default();
        assert!(service.stop_record().is_err());
    }
}
