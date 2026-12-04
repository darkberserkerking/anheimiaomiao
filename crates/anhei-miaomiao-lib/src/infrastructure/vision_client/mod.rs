//! 视觉客户端：worker 生命周期与共享捕获句柄。

pub mod runtime;
pub mod shared_capture;

pub use runtime::{GamePresence, GpuStub, Transition, VisionWorker, WorkerState};
pub use shared_capture::SharedCapture;
