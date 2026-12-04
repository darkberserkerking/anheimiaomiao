//! 视觉 worker 状态机：游戏未运行时保持 standby，不初始化 GPU 桩。

/// Worker 状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkerState {
    /// 游戏未运行，无资源占用。
    #[default]
    Standby,
    /// 游戏已运行，后台预热完成。
    Warmed,
    /// 预热完成并处于崩溃监督中。
    Supervising,
}

/// 状态迁移结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    None,
    ToStandby,
    ToWarmed,
    ToSupervising,
    Restarted,
}

/// 游戏存在性观测。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GamePresence {
    pub running: bool,
    pub foreground: bool,
}

impl GamePresence {
    /// 构造观测值。
    pub fn new(running: bool, foreground: bool) -> Self {
        Self {
            running,
            foreground,
        }
    }

    /// 是否处于活跃状态（以后台进程是否存在为准）。
    pub fn active(&self) -> bool {
        self.running
    }
}

/// 可计数的 GPU 桩，用来证明 standby 阶段没有占用。
#[derive(Debug, Clone, Default)]
pub struct GpuStub {
    initialized: bool,
    initializations: u32,
}

impl GpuStub {
    /// 初始化桩。重复调用不累加计数。
    pub fn initialize(&mut self) {
        if !self.initialized {
            self.initialized = true;
            self.initializations += 1;
        }
    }

    /// 释放桩。
    pub fn release(&mut self) {
        self.initialized = false;
    }

    /// 当前是否占用。
    pub fn initialized(&self) -> bool {
        self.initialized
    }

    /// 历史初始化次数。
    pub fn initializations(&self) -> u32 {
        self.initializations
    }
}

/// 视觉 worker 生命周期协调器。
#[derive(Debug, Default)]
pub struct VisionWorker {
    state: WorkerState,
    gpu: GpuStub,
    restarts: u32,
    observations: u32,
}

impl VisionWorker {
    /// 新建 worker，初始为 standby 且不占用任何资源。
    pub fn new() -> Self {
        Self::default()
    }

    /// 当前状态。
    pub fn state(&self) -> WorkerState {
        self.state
    }

    /// 返回 GPU 桩引用，供断言占用情况。
    pub fn gpu(&self) -> &GpuStub {
        &self.gpu
    }

    /// 监督重启次数。
    pub fn restarts(&self) -> u32 {
        self.restarts
    }

    /// 观测次数。
    pub fn observations(&self) -> u32 {
        self.observations
    }

    /// 根据游戏存在性推进状态机。
    pub fn observe(&mut self, presence: GamePresence) -> Transition {
        self.observations += 1;
        if !presence.active() {
            if self.state == WorkerState::Standby && !self.gpu.initialized() {
                return Transition::None;
            }
            self.gpu.release();
            self.state = WorkerState::Standby;
            return Transition::ToStandby;
        }
        match self.state {
            WorkerState::Standby => {
                self.gpu.initialize();
                self.state = WorkerState::Warmed;
                Transition::ToWarmed
            }
            WorkerState::Warmed => {
                self.state = WorkerState::Supervising;
                Transition::ToSupervising
            }
            WorkerState::Supervising => Transition::None,
        }
    }

    /// 报告 worker 崩溃；仅在监督状态下重启。
    pub fn report_crash(&mut self) -> Transition {
        if self.state != WorkerState::Supervising {
            return Transition::None;
        }
        self.restarts += 1;
        self.gpu.release();
        self.gpu.initialize();
        self.state = WorkerState::Warmed;
        Transition::Restarted
    }
}

#[cfg(test)]
mod tests {
    use super::{GamePresence, Transition, VisionWorker, WorkerState};

    #[test]
    fn vision_worker_starts_standby_without_gpu() {
        let worker = VisionWorker::new();
        assert_eq!(worker.state(), WorkerState::Standby);
        assert!(!worker.gpu().initialized());
        assert_eq!(worker.gpu().initializations(), 0);
    }

    #[test]
    fn vision_worker_idle_observation_does_not_initialize_gpu() {
        let mut worker = VisionWorker::new();
        assert_eq!(
            worker.observe(GamePresence::new(false, false)),
            Transition::None
        );
        assert_eq!(worker.state(), WorkerState::Standby);
        assert_eq!(worker.gpu().initializations(), 0);
        assert_eq!(worker.observations(), 1);
    }

    #[test]
    fn vision_worker_warms_when_game_starts() {
        let mut worker = VisionWorker::new();
        assert_eq!(
            worker.observe(GamePresence::new(true, false)),
            Transition::ToWarmed
        );
        assert_eq!(worker.state(), WorkerState::Warmed);
        assert!(worker.gpu().initialized());
        assert_eq!(worker.gpu().initializations(), 1);
    }

    #[test]
    fn vision_worker_enters_supervising_after_warm() {
        let mut worker = VisionWorker::new();
        worker.observe(GamePresence::new(true, false));
        assert_eq!(
            worker.observe(GamePresence::new(true, true)),
            Transition::ToSupervising
        );
        assert_eq!(worker.state(), WorkerState::Supervising);
        assert_eq!(
            worker.observe(GamePresence::new(true, true)),
            Transition::None
        );
    }

    #[test]
    fn vision_worker_releases_gpu_when_game_stops() {
        let mut worker = VisionWorker::new();
        worker.observe(GamePresence::new(true, true));
        worker.observe(GamePresence::new(true, true));
        assert_eq!(
            worker.observe(GamePresence::new(false, false)),
            Transition::ToStandby
        );
        assert_eq!(worker.state(), WorkerState::Standby);
        assert!(!worker.gpu().initialized());
        assert_eq!(worker.gpu().initializations(), 1);
    }

    #[test]
    fn vision_worker_crash_restarts_only_while_supervising() {
        let mut worker = VisionWorker::new();
        assert_eq!(worker.report_crash(), Transition::None);
        worker.observe(GamePresence::new(true, true));
        assert_eq!(worker.report_crash(), Transition::None);
        worker.observe(GamePresence::new(true, true));
        assert_eq!(worker.report_crash(), Transition::Restarted);
        assert_eq!(worker.restarts(), 1);
        assert_eq!(worker.state(), WorkerState::Warmed);
        assert_eq!(worker.gpu().initializations(), 2);
    }
}
