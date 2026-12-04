//! 工作流运行辅助程序：本地运行器入口，只使用系统通知通道。

mod notify;
mod runner;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match runner::RunnerConfig::parse(&args) {
        Ok(config) => {
            let outcome = runner::run(&config);
            let notification = notify::SystemNotification::new("暗黑喵喵", outcome.summary);
            println!("{}", notification.render());
        }
        Err(error) => {
            let notification = notify::SystemNotification::new("参数错误", error);
            println!("{}", notification.render());
        }
    }
}
