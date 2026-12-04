//! 手柄诊断辅助程序：探测实体手柄、输出诊断，并在需要时写恢复文件。
//!
//! 无驱动/无硬件时优雅降级为“仅诊断”，不 panic、不修改系统配置。

mod hid;
mod hidhide;
mod recovery;
mod xinput;

use std::path::PathBuf;

use anhei_miaomiao_platform::gamepad::{self, DiagnosticReport};
use recovery::RecoveryRecord;

/// 命令行动作。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// 探测并打印诊断。
    Probe,
    /// 探测后写恢复文件（可选自定义路径）。
    Recover(Option<PathBuf>),
    /// 打印帮助。
    Help,
}

/// 参数解析错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliError(pub String);

/// 解析命令行参数（跳过程序名）。
pub fn parse_args(args: &[String]) -> Result<Command, CliError> {
    let mut iter = args.iter().skip(1);
    let mut command = Command::Probe;
    let mut seen = false;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--probe" | "-p" => {
                if seen {
                    return Err(CliError("重复的动作参数".to_owned()));
                }
                command = Command::Probe;
                seen = true;
            }
            "--recover" | "-r" => {
                if seen {
                    return Err(CliError("重复的动作参数".to_owned()));
                }
                command = Command::Recover(iter.next().map(PathBuf::from));
                seen = true;
            }
            "--help" | "-h" => return Ok(Command::Help),
            other => {
                return Err(CliError(format!("未知参数: {other}")));
            }
        }
    }
    Ok(command)
}

fn render(report: &DiagnosticReport) -> String {
    let mut lines = vec![
        format!("手柄数量: {}", report.pad_count),
        format!("驱动可用: {}", report.driver_available),
        format!("HidHide: {}", report.hidhide_enabled),
        format!("仅诊断模式: {}", report.diagnosis_only()),
    ];
    for warning in &report.warnings {
        lines.push(format!("提示: {warning}"));
    }
    lines.join("\n")
}

fn probe() -> DiagnosticReport {
    let topology = gamepad::enumerate();
    gamepad::run_diagnostics(&topology)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match parse_args(&args) {
        Ok(Command::Help) => {
            println!("用法: gamepad-probe [--probe | --recover [路径]]");
        }
        Ok(Command::Probe) => {
            let report = probe();
            println!("{}", render(&report));
            println!("HID 可用: {}", hid::hid_available());
            println!("HID 设备数: {}", hid::enumerate_hid_pads().len());
            println!("XInput 手柄数: {}", xinput::connected_pads());
            println!("XInput 可用: {}", xinput::xinput_available());
            println!("HidHide 状态: {}", hidhide::status().label());
        }
        Ok(Command::Recover(path)) => {
            let report = probe();
            let record = RecoveryRecord::from_probe(Vec::new(), report.driver_available);
            let target = path.unwrap_or_else(recovery::default_path);
            match recovery::write_recovery(&target, &record) {
                Ok(()) => match recovery::read_recovery(&target) {
                    Ok(loaded) => println!(
                        "恢复文件已写入: {}（版本 {}，手柄 {}）",
                        target.display(),
                        loaded.version,
                        loaded.pad_ids.len()
                    ),
                    Err(error) => eprintln!("恢复文件写入后读取失败: {error}"),
                },
                Err(error) => eprintln!("写入恢复文件失败: {error}"),
            }
        }
        Err(error) => {
            eprintln!("{}", error.0);
            eprintln!("用法: gamepad-probe [--probe | --recover [路径]]");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        std::iter::once("gamepad-probe".to_owned())
            .chain(list.iter().map(|item| (*item).to_owned()))
            .collect()
    }

    #[test]
    fn probe_flag_is_parsed() {
        assert_eq!(parse_args(&args(&["--probe"])), Ok(Command::Probe));
        assert_eq!(parse_args(&args(&["-p"])), Ok(Command::Probe));
    }

    #[test]
    fn recover_takes_optional_path() {
        assert_eq!(parse_args(&args(&["--recover"])), Ok(Command::Recover(None)));
        assert_eq!(
            parse_args(&args(&["--recover", "C:/tmp/x.json"])),
            Ok(Command::Recover(Some(PathBuf::from("C:/tmp/x.json"))))
        );
    }

    #[test]
    fn help_flag_wins() {
        assert_eq!(parse_args(&args(&["--help"])), Ok(Command::Help));
        assert_eq!(parse_args(&args(&["-h"])), Ok(Command::Help));
    }

    #[test]
    fn unknown_flag_is_rejected() {
        assert!(parse_args(&args(&["--nope"])).is_err());
    }

    #[test]
    fn duplicate_action_is_rejected() {
        assert!(parse_args(&args(&["--probe", "--probe"])).is_err());
    }

    #[test]
    fn no_args_defaults_to_probe() {
        assert_eq!(parse_args(&args(&[])), Ok(Command::Probe));
    }
}
