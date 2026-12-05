//! 视觉抽象层：trait 冻结接口，桩实现承担全部可测逻辑。
//!
//! 默认 feature `stub` 不触碰 GPU/驱动/模型；`mnn` 仅为后续推理实现保留位。

pub mod backend_trait;
pub mod ocr;
pub mod recorder;
pub mod stub;
pub mod template;
pub mod yolo;

pub use backend_trait::{
    debounce, poll_budgeted, poll_until, poll_with_clock, to_global, CapturedFrame, Found,
    PixelColor, Region, SlotGrid, VisionBackend,
};
pub use ocr::{OcrEngine, OcrVisionAdapter, StubOcr};
pub use recorder::{
    decode_frames, encode_frames, VisionCall, VisionFrame, VisionRecorder, VisionReplayer,
    VisionResult,
};
pub use stub::{StubResponses, StubVision};
pub use template::{resize_gray, zncc, CpuNaiveMatcher, GrayTemplate, ScaleHit, TemplateMatcher, DENSE_SCALES};
pub use yolo::{DetectionEngine, StubDetection, YoloConfig};

/// crate 标识。
pub const CRATE_ID: &str = "anhei-miaomiao-vision";

#[cfg(test)]
mod tests {
    use super::backend_trait::poll_with_clock;
    use super::ocr::{OcrEngine, StubOcr};
    use super::recorder::{
        decode_frames, encode_frames, VisionCall, VisionRecorder, VisionReplayer, VisionResult,
    };
    use super::stub::{StubResponses, StubVision};
    use super::template::{zncc, CpuNaiveMatcher, GrayTemplate, TemplateMatcher};
    use super::yolo::{DetectionEngine, StubDetection};
    use super::{
        debounce, poll_budgeted, to_global, CapturedFrame, Found, OcrVisionAdapter, PixelColor,
        Region, SlotGrid, VisionBackend,
    };
    use std::time::Duration;

    fn timeout() -> Duration {
        Duration::from_millis(50)
    }

    #[test]
    fn stub_text_returns_injected_coordinate_and_translates_region() {
        let region = Region::new(100, 50, 400, 300);
        let backend = StubVision::new(StubResponses {
            text: Some(Found::at(25.0, 35.0, 0.9)),
            ..StubResponses::default()
        });
        let found = backend.find_text("目标", region, timeout()).expect("injected hit");
        assert_eq!(found.center(), (125.0, 85.0));
        assert_eq!(found.confidence, 0.9);
        assert_eq!(backend.calls().len(), 1);
        assert_eq!(
            backend.calls()[0],
            VisionCall::find_text("目标", region, timeout())
        );
    }

    #[test]
    fn stub_image_returns_injected_coordinate() {
        let backend = StubVision::new(StubResponses {
            image: Some(Found::at(8.0, 9.0, 0.75)),
            ..StubResponses::default()
        });
        let found = backend
            .find_image("模板", Region::new(10, 20, 100, 100), timeout())
            .expect("injected hit");
        assert_eq!(found.center(), (18.0, 29.0));
    }

    #[test]
    fn stub_wait_text_gone_and_timeout_path() {
        let backend = StubVision::new(StubResponses {
            text_gone: true,
            ..StubResponses::default()
        });
        assert!(backend.wait_text_gone("结束", Region::full(100, 100), timeout()));

        let pending = StubVision::new(StubResponses {
            text_gone: true,
            pending_polls: 20,
            ..StubResponses::default()
        });
        assert!(!pending.wait_text_gone(
            "结束",
            Region::full(100, 100),
            Duration::from_millis(3)
        ));
    }

    #[test]
    fn stub_slot_grid_and_centroid_and_color() {
        let region = Region::new(5, 7, 200, 200);
        let backend = StubVision::new(StubResponses {
            grid: vec![Some(Found::at(1.0, 2.0, 0.6)), None],
            centroid: Some(Found::at(3.0, 4.0, 0.7)),
            color: Some(PixelColor {
                r: 12,
                g: 34,
                b: 56,
            }),
            ..StubResponses::default()
        });
        let grid = backend.read_slot_grid(3, region, timeout());
        assert_eq!(grid.len(), 3);
        assert_eq!(grid.cells[0].clone().expect("first cell").center(), (6.0, 9.0));
        assert!(grid.cells[1].is_none());
        assert!(grid.cells[2].is_none());
        assert_eq!(
            backend
                .region_centroid(region, timeout())
                .expect("centroid")
                .center(),
            (8.0, 11.0)
        );
        assert_eq!(
            backend.color(1, 2, timeout()),
            Some(PixelColor {
                r: 12,
                g: 34,
                b: 56,
            })
        );
    }

    #[test]
    fn stub_clamps_timeout_and_records_calls() {
        let backend = StubVision::default().with_timeout(Duration::from_millis(10));
        assert_eq!(
            backend.clamped_timeout(Duration::from_secs(5)),
            Duration::from_millis(10)
        );
        assert_eq!(
            backend.clamped_timeout(Duration::from_millis(2)),
            Duration::from_millis(2)
        );
        let _ = backend.find_text("任意", Region::full(10, 10), Duration::from_secs(1));
        assert_eq!(
            backend.calls()[0],
            VisionCall::find_text("任意", Region::full(10, 10), Duration::from_millis(10))
        );
    }

    #[test]
    fn timeout_returns_none_without_panic() {
        let backend = StubVision::new(StubResponses {
            text: Some(Found::at(1.0, 1.0, 1.0)),
            pending_polls: u32::MAX,
            ..StubResponses::default()
        });
        assert_eq!(
            backend.find_text("永不出现", Region::full(50, 50), Duration::from_millis(2)),
            None
        );
    }

    #[test]
    fn coordinate_translation_is_pure() {
        let found = to_global(
            Region::new(200, 300, 100, 100),
            Found::at(10.5, 20.5, 0.8),
        );
        assert_eq!(found.center(), (210.5, 320.5));
    }

    #[test]
    fn poll_with_clock_stops_at_deadline() {
        let mut elapsed = Duration::ZERO;
        let result = poll_with_clock(Duration::from_millis(5), || None::<u8>, || {
            elapsed += Duration::from_millis(1);
            elapsed
        });
        assert_eq!(result, None);
    }

    #[test]
    fn poll_budgeted_returns_value_inside_budget() {
        let mut attempts = 0u32;
        let result = poll_budgeted(Duration::from_millis(10), || {
            attempts += 1;
            if attempts == 3 {
                Some(42)
            } else {
                None
            }
        });
        assert_eq!(result, Some(42));
        assert_eq!(attempts, 3);
    }

    #[test]
    fn debounce_requires_consecutive_samples() {
        let samples = [1, 1, 2, 2, 2, 3];
        assert_eq!(debounce(&samples, 2), Some(1));
        assert_eq!(debounce(&[1, 2, 1, 2, 2], 2), Some(2));
        assert_eq!(debounce(&[1, 2, 1], 2), None);
        assert_eq!(debounce(&samples, 0), None);
    }

    #[test]
    fn captured_frame_crop_and_pixel_work_without_backend() {
        let mut frame = CapturedFrame::solid(8, 8, PixelColor { r: 10, g: 20, b: 30 });
        let offset = (3 * 8 + 4) * 4;
        frame.rgba[offset] = 200;
        frame.rgba[offset + 1] = 100;
        frame.rgba[offset + 2] = 50;
        assert_eq!(frame.pixel(4, 3), Some(PixelColor { r: 200, g: 100, b: 50 }));
        assert_eq!(frame.pixel(8, 3), None);
        let crop = frame.crop(Region::new(4, 3, 2, 2));
        assert_eq!(crop.width, 2);
        assert_eq!(crop.pixel(0, 0), Some(PixelColor { r: 200, g: 100, b: 50 }));
    }

    #[test]
    fn stub_ocr_returns_fixture_coordinate() {
        let engine = StubOcr {
            text: "目标".to_owned(),
            found: Some(Found::at(3.0, 4.0, 0.8)),
            pending_polls: 2,
        };
        let frame = CapturedFrame::solid(64, 64, PixelColor::default());
        let found = engine
            .recognize(&frame, "目标", Region::new(10, 20, 64, 64), timeout())
            .expect("fixture hit");
        assert_eq!(found.center(), (13.0, 24.0));
        assert_eq!(engine.recognize(&frame, "其他", Region::full(64, 64), timeout()), None);
    }

    #[test]
    fn ocr_adapter_exposes_find_text() {
        let adapter = OcrVisionAdapter::new(StubOcr {
            text: "文字".to_owned(),
            found: Some(Found::at(7.0, 8.0, 0.9)),
            ..StubOcr::default()
        });
        let found = adapter
            .find_text("文字", Region::new(3, 4, 30, 30), timeout())
            .expect("adapter hit");
        assert_eq!(found.center(), (10.0, 12.0));
        assert_eq!(adapter.find_image("模板", Region::full(30, 30), timeout()), None);
    }

    #[test]
    fn zncc_of_identical_varying_data_is_one() {
        let data = vec![0.1, 0.9, 0.2, 0.8, 0.3, 0.7];
        assert!((zncc(&data, &data) - 1.0).abs() < 1e-5);
        assert_eq!(zncc(&[], &[]), 0.0);
    }

    #[test]
    fn cpu_matcher_locates_template_in_frame() {
        let mut frame = CapturedFrame::solid(32, 32, PixelColor { r: 20, g: 20, b: 20 });
        for y in 12..16usize {
            for x in 10..14usize {
                let value = if (x + y) % 2 == 0 { 240 } else { 40 };
                let offset = (y * 32 + x) * 4;
                frame.rgba[offset] = value;
                frame.rgba[offset + 1] = value;
                frame.rgba[offset + 2] = value;
            }
        }
        let crop = frame.crop(Region::new(10, 12, 4, 4));
        let template = GrayTemplate::from_rgba(&crop.rgba, 4, 4);
        let matcher = CpuNaiveMatcher::new(0.9);
        let found = matcher
            .match_template(&frame, &template, Region::full(32, 32), timeout())
            .expect("template hit");
        assert_eq!((found.x as i32, found.y as i32), (12, 14));
        assert!(found.confidence >= 0.9);
    }

    #[test]
    fn recorder_captures_calls_and_results() {
        let backend = StubVision::new(StubResponses {
            text: Some(Found::at(1.0, 2.0, 0.6)),
            color: Some(PixelColor { r: 1, g: 2, b: 3 }),
            ..StubResponses::default()
        });
        let recorder = VisionRecorder::new(backend);
        let _ = recorder.find_text("文本", Region::full(10, 10), timeout());
        let _ = recorder.color(1, 1, timeout());
        let frames = recorder.frames();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].result.as_ref(), Some(&VisionResult::Found(Found::at(1.0, 2.0, 0.6))));
        assert!(matches!(&frames[1].result, Some(VisionResult::Pixel(_))));
    }

    #[test]
    fn record_then_replay_is_frame_identical() {
        let backend = StubVision::new(StubResponses {
            text: Some(Found::at(4.0, 5.0, 0.7)),
            grid: vec![Some(Found::at(1.0, 1.0, 0.5))],
            color: Some(PixelColor { r: 9, g: 8, b: 7 }),
            ..StubResponses::default()
        });
        let recorder = VisionRecorder::new(backend);
        let region = Region::new(10, 20, 100, 100);
        let first = recorder.find_text("文本", region, timeout());
        let second = recorder.read_slot_grid(1, region, timeout());
        let third = recorder.color(2, 3, timeout());
        let frames = recorder.into_frames();

        let replayer = VisionReplayer::new(frames.clone());
        assert_eq!(replayer.find_text("文本", region, timeout()), first);
        assert_eq!(replayer.read_slot_grid(1, region, timeout()), second);
        assert_eq!(replayer.color(2, 3, timeout()), third);
        assert_eq!(replayer.remaining(), 0);
        assert_eq!(replayer.mismatches(), 0);
        let calls: Vec<Option<VisionCall>> = frames.iter().map(|frame| frame.call.clone()).collect();
        assert_eq!(replayer.replayed_calls(), calls);
    }

    #[test]
    fn recorded_frames_survive_json_roundtrip() {
        let backend = StubVision::new(StubResponses {
            text: Some(Found::at(1.0, 2.0, 0.4)),
            ..StubResponses::default()
        });
        let recorder = VisionRecorder::new(backend);
        let _ = recorder.find_text("文本", Region::full(10, 10), timeout());
        let frames = recorder.into_frames();
        let json = encode_frames(&frames).expect("encode");
        assert!(json.contains("findText"));
        assert_eq!(decode_frames(&json).expect("decode"), frames);
    }

    #[test]
    fn replayer_mismatch_degrades_without_panic() {
        let frames = vec![super::VisionFrame::new(
            VisionCall::find_text("文本", Region::full(10, 10), timeout()),
            VisionResult::Missing,
        )];
        let replayer = VisionReplayer::new(frames);
        assert_eq!(replayer.find_image("模板", Region::full(10, 10), timeout()), None);
        assert_eq!(replayer.mismatches(), 1);
        assert_eq!(replayer.remaining(), 1);
    }

    #[test]
    fn stub_detection_returns_injected_boxes() {
        let detection = StubDetection {
            detections: vec![Found::at(30.0, 40.0, 0.85)],
        };
        let frame = CapturedFrame::solid(64, 64, PixelColor::default());
        let found = detection.detect(&frame, Region::full(64, 64), timeout());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].center(), (30.0, 40.0));
    }

    #[test]
    fn empty_grid_is_explicitly_supported() {
        let grid = SlotGrid::default();
        assert!(grid.is_empty());
        assert_eq!(grid.len(), 0);
    }
}
