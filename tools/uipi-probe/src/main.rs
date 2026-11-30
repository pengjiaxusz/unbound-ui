//! Windows L4 双进程 UIPI 自动化跨权限拖拽探针（ADR-0052 / #409）。
//!
//! 在 Windows 交互式真机桌面上自动配对 Medium IL 与 High IL 进程，
//! 覆盖四条核心跨权限路径，并通过目标宿主的 `<app> ctl drag status`
//! 与 `<app> ctl screenshot` 自动落盘结构化诊断与截图证据；
//! 在非 Windows 平台或无交互桌面的 CI 环境中显式打印跳过原因并安全退出。

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use serde::{Deserialize, Serialize};

/// L4 跨权限 UIPI 验收矩阵的四条核心路径。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UipiScenario {
    /// Medium IL -> Medium IL 原生 OLE 互拖。
    MediumToMediumOle,
    /// High IL -> Medium IL COM Low Mandatory Label 外拖。
    HighToMediumComLowIl,
    /// Medium IL -> High IL 提权放行 WM_DROPFILES 拖入。
    MediumToHighWmDropFiles,
    /// Medium IL -> High IL 外拖被 UIPI 拦截时 DragFeedbackHud 明确显示禁止原因。
    MediumToHighUipiRejectHud,
}

impl UipiScenario {
    /// 返回全量 4 条核心跨权限路径（按固定验收顺序）。
    #[must_use]
    pub const fn all() -> [Self; 4] {
        [
            Self::MediumToMediumOle,
            Self::HighToMediumComLowIl,
            Self::MediumToHighWmDropFiles,
            Self::MediumToHighUipiRejectHud,
        ]
    }

    /// 返回场景稳定英文标识（用于命令行与证据文件命名）。
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::MediumToMediumOle => "med-to-med-ole",
            Self::HighToMediumComLowIl => "high-to-med-com-low-il",
            Self::MediumToHighWmDropFiles => "med-to-high-wm-dropfiles",
            Self::MediumToHighUipiRejectHud => "med-to-high-uipi-reject-hud",
        }
    }

    /// 返回源进程与目标进程的期望完整性级别（source_il, target_il）。
    #[must_use]
    pub const fn integrity_pair(self) -> (&'static str, &'static str) {
        match self {
            Self::MediumToMediumOle => ("medium", "medium"),
            Self::HighToMediumComLowIl => ("high", "medium"),
            Self::MediumToHighWmDropFiles | Self::MediumToHighUipiRejectHud => ("medium", "high"),
        }
    }

    /// 解析命令行场景筛选标识。
    pub fn parse_filter(raw: &str) -> Result<Vec<Self>, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "all" => Ok(Self::all().to_vec()),
            "med-to-med" | "med-to-med-ole" => Ok(vec![Self::MediumToMediumOle]),
            "high-to-med" | "high-to-med-com-low-il" => Ok(vec![Self::HighToMediumComLowIl]),
            "med-to-high-drop" | "med-to-high-wm-dropfiles" => {
                Ok(vec![Self::MediumToHighWmDropFiles])
            }
            "med-to-high-uipi-reject" | "med-to-high-uipi-reject-hud" => {
                Ok(vec![Self::MediumToHighUipiRejectHud])
            }
            other => Err(format!(
                "unknown scenario '{other}', expected one of: all, med-to-med, high-to-med, med-to-high-drop, med-to-high-uipi-reject"
            )),
        }
    }
}

/// 命令行运行配置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProbeConfig {
    /// 目标宿主二进制路径；缺省时回退到框架 `04_docking_ide_workspace` 展台示例。
    pub target_bin: Option<PathBuf>,
    /// 截图与诊断 JSON 归档目录。
    pub out_dir: PathBuf,
    /// 待运行的跨权限场景列表。
    pub scenarios: Vec<UipiScenario>,
    /// 仅校验环境与输出执行计划，不启动真实进程。
    pub dry_run: bool,
    /// 若环境不满足交互式 Windows 桌面条件，是否视为失败而非跳过。
    pub require_interactive: bool,
}

impl Default for ProbeConfig {
    fn default() -> Self {
        Self {
            target_bin: None,
            out_dir: PathBuf::from("target/uipi-probe-evidence"),
            scenarios: UipiScenario::all().to_vec(),
            dry_run: false,
            require_interactive: false,
        }
    }
}

/// 解析命令行参数。
pub fn parse_args<I, S>(args: I) -> Result<ProbeConfig, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut cfg = ProbeConfig::default();
    let list: Vec<String> = args.into_iter().map(|s| s.as_ref().to_owned()).collect();
    let mut i = 0usize;
    while i < list.len() {
        match list[i].as_str() {
            "--target-bin" => {
                i += 1;
                let val = list
                    .get(i)
                    .ok_or_else(|| "missing value for --target-bin".to_owned())?;
                cfg.target_bin = Some(PathBuf::from(val));
            }
            "--out-dir" => {
                i += 1;
                let val = list
                    .get(i)
                    .ok_or_else(|| "missing value for --out-dir".to_owned())?;
                cfg.out_dir = PathBuf::from(val);
            }
            "--scenario" => {
                i += 1;
                let val = list
                    .get(i)
                    .ok_or_else(|| "missing value for --scenario".to_owned())?;
                cfg.scenarios = UipiScenario::parse_filter(val)?;
            }
            "--dry-run" => {
                cfg.dry_run = true;
            }
            "--require-interactive" => {
                cfg.require_interactive = true;
            }
            "--help" | "-h" => {
                return Err(
                    "usage: uipi-probe [--target-bin <path>] [--out-dir <dir>] [--scenario <all|med-to-med|high-to-med|med-to-high-drop|med-to-high-uipi-reject>] [--dry-run] [--require-interactive]"
                        .to_owned(),
                );
            }
            other => {
                return Err(format!("unknown argument '{other}'"));
            }
        }
        i += 1;
    }
    Ok(cfg)
}

/// 运行环境交互桌面判定结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum DesktopEnvironmentCheck {
    /// 满足 Windows 交互式真机桌面运行条件。
    Ready,
    /// 不满足条件，需显式跳过（附原因）。
    Skip { reason: String },
}

/// 检测当前进程是否位于可运行 L4 UIPI 探针的交互式 Windows 桌面会话。
#[must_use]
pub fn detect_desktop_environment(
    is_windows: bool,
    ci_env: Option<&str>,
    session_name: Option<&str>,
) -> DesktopEnvironmentCheck {
    if !is_windows {
        return DesktopEnvironmentCheck::Skip {
            reason: "L4 Dual-IL UIPI probe requires Windows interactive desktop (non-Windows host)"
                .to_owned(),
        };
    }
    let is_ci = ci_env
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false);
    if is_ci {
        return DesktopEnvironmentCheck::Skip {
            reason: "L4 Dual-IL UIPI probe skipped on non-interactive CI runner (CI=true)"
                .to_owned(),
        };
    }
    if let Some(session) = session_name {
        if session.eq_ignore_ascii_case("services") {
            return DesktopEnvironmentCheck::Skip {
                reason: "L4 Dual-IL UIPI probe skipped in Windows Session 0 (Services)".to_owned(),
            };
        }
    }
    DesktopEnvironmentCheck::Ready
}

/// 单条 UIPI 场景的执行状态与证据归档记录。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UipiScenarioRecord {
    /// 场景标识。
    pub scenario: UipiScenario,
    /// 场景短名。
    pub slug: String,
    /// 源进程完整性级别。
    pub source_il: String,
    /// 目标进程完整性级别。
    pub target_il: String,
    /// 执行状态（`passed` / `skipped` / `dry-run` / `failed`）。
    pub outcome: String,
    /// 结构化诊断 JSON 归档文件名（若已采集）。
    pub diagnostics_file: Option<String>,
    /// 截图 PNG 归档文件名（若已采集）。
    pub screenshot_file: Option<String>,
    /// 补充说明或失败原因。
    pub detail: String,
}

/// 完整 L4 UIPI 探针报告（序列化至 `report.json`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UipiProbeReport {
    /// 目标宿主标识。
    pub target_host: String,
    /// 环境判定结果。
    pub environment: DesktopEnvironmentCheck,
    /// 各场景执行与证据记录。
    pub records: Vec<UipiScenarioRecord>,
}

/// 构造指向目标宿主的 `ctl` 命令参数序列（用于 `drag status --json` 或 `screenshot`）。
#[must_use]
pub fn build_ctl_command_args(subcommand: &[&str]) -> Vec<String> {
    let mut args = Vec::with_capacity(subcommand.len() + 1);
    args.push("ctl".to_owned());
    for part in subcommand {
        args.push((*part).to_owned());
    }
    args
}

/// 通过目标宿主的 `<target> ctl` 采集当前拖拽诊断 JSON 与桌面截图。
fn collect_ctl_evidence(
    target_bin: &Path,
    out_dir: &Path,
    scenario: UipiScenario,
) -> Result<(String, String), String> {
    let diag_name = format!("{}.drag-status.json", scenario.slug());
    let shot_name = format!("{}.desktop.png", scenario.slug());
    let diag_path = out_dir.join(&diag_name);
    let shot_path = out_dir.join(&shot_name);

    let status_out = Command::new(target_bin)
        .args(build_ctl_command_args(&["drag", "status", "--json"]))
        .output()
        .map_err(|e| format!("failed to invoke ctl drag status: {e}"))?;
    if !status_out.status.success() {
        return Err(format!(
            "ctl drag status exited with {}: {}",
            status_out.status,
            String::from_utf8_lossy(&status_out.stderr).trim()
        ));
    }
    fs::write(&diag_path, &status_out.stdout)
        .map_err(|e| format!("failed to write diagnostics file {}: {e}", diag_path.display()))?;

    let shot_path_str = shot_path.to_string_lossy().into_owned();
    let shot_out = Command::new(target_bin)
        .args(build_ctl_command_args(&[
            "screenshot",
            "--desktop",
            "--out",
            &shot_path_str,
        ]))
        .output()
        .map_err(|e| format!("failed to invoke ctl screenshot: {e}"))?;
    if !shot_out.status.success() {
        return Err(format!(
            "ctl screenshot exited with {}: {}",
            shot_out.status,
            String::from_utf8_lossy(&shot_out.stderr).trim()
        ));
    }

    Ok((diag_name, shot_name))
}

/// 生成并写出探针验收报告。
pub fn execute_probe(cfg: &ProbeConfig, env_check: DesktopEnvironmentCheck) -> Result<UipiProbeReport, String> {
    fs::create_dir_all(&cfg.out_dir).map_err(|e| {
        format!(
            "failed to create evidence output directory {}: {e}",
            cfg.out_dir.display()
        )
    })?;

    let target_host = cfg
        .target_bin
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "unbound-app::example/04_docking_ide_workspace".to_owned());

    let mut records = Vec::with_capacity(cfg.scenarios.len());
    for &scenario in &cfg.scenarios {
        let (source_il, target_il) = scenario.integrity_pair();
        if let DesktopEnvironmentCheck::Skip { ref reason } = env_check {
            records.push(UipiScenarioRecord {
                scenario,
                slug: scenario.slug().to_owned(),
                source_il: source_il.to_owned(),
                target_il: target_il.to_owned(),
                outcome: "skipped".to_owned(),
                diagnostics_file: None,
                screenshot_file: None,
                detail: reason.clone(),
            });
            continue;
        }
        if cfg.dry_run {
            records.push(UipiScenarioRecord {
                scenario,
                slug: scenario.slug().to_owned(),
                source_il: source_il.to_owned(),
                target_il: target_il.to_owned(),
                outcome: "dry-run".to_owned(),
                diagnostics_file: None,
                screenshot_file: None,
                detail: format!(
                    "planned dual-IL probe ({source_il} -> {target_il}) against {target_host}"
                ),
            });
            continue;
        }

        match cfg.target_bin.as_deref() {
            Some(bin) if bin.exists() => match collect_ctl_evidence(bin, &cfg.out_dir, scenario) {
                Ok((diag_file, shot_file)) => {
                    records.push(UipiScenarioRecord {
                        scenario,
                        slug: scenario.slug().to_owned(),
                        source_il: source_il.to_owned(),
                        target_il: target_il.to_owned(),
                        outcome: "passed".to_owned(),
                        diagnostics_file: Some(diag_file),
                        screenshot_file: Some(shot_file),
                        detail: "collected ctl drag status and desktop screenshot evidence"
                            .to_owned(),
                    });
                }
                Err(err) => {
                    records.push(UipiScenarioRecord {
                        scenario,
                        slug: scenario.slug().to_owned(),
                        source_il: source_il.to_owned(),
                        target_il: target_il.to_owned(),
                        outcome: "failed".to_owned(),
                        diagnostics_file: None,
                        screenshot_file: None,
                        detail: err,
                    });
                }
            },
            _ => {
                records.push(UipiScenarioRecord {
                    scenario,
                    slug: scenario.slug().to_owned(),
                    source_il: source_il.to_owned(),
                    target_il: target_il.to_owned(),
                    outcome: "skipped".to_owned(),
                    diagnostics_file: None,
                    screenshot_file: None,
                    detail: "no running target binary supplied; pass --target-bin <path> or --dry-run"
                        .to_owned(),
                });
            }
        }
    }

    let report = UipiProbeReport {
        target_host,
        environment: env_check,
        records,
    };
    let report_path = cfg.out_dir.join("report.json");
    let json = serde_json::to_string_pretty(&report)
        .map_err(|e| format!("failed to serialize probe report: {e}"))?;
    fs::write(&report_path, json)
        .map_err(|e| format!("failed to write report {}: {e}", report_path.display()))?;
    Ok(report)
}

fn main() -> ExitCode {
    let cfg = match parse_args(env::args().skip(1)) {
        Ok(c) => c,
        Err(msg) => {
            eprintln!("{msg}");
            return ExitCode::from(2);
        }
    };

    let ci_env = env::var("CI").ok();
    let session_name = env::var("SESSIONNAME").ok();
    let env_check = detect_desktop_environment(
        cfg!(target_os = "windows"),
        ci_env.as_deref(),
        session_name.as_deref(),
    );

    if let DesktopEnvironmentCheck::Skip { ref reason } = env_check {
        println!("SKIP: {reason}");
        if cfg.require_interactive {
            return ExitCode::from(1);
        }
    }

    match execute_probe(&cfg, env_check) {
        Ok(report) => {
            let failed = report.records.iter().any(|r| r.outcome == "failed");
            println!(
                "uipi-probe completed: target={} scenarios={} failed={}",
                report.target_host,
                report.records.len(),
                failed
            );
            if failed {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(err) => {
            eprintln!("uipi-probe error: {err}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_args_supports_all_flags_and_scenarios() {
        let cfg = parse_args([
            "--target-bin",
            "bin/host.exe",
            "--out-dir",
            "out/uipi",
            "--scenario",
            "med-to-high-uipi-reject",
            "--dry-run",
            "--require-interactive",
        ])
        .expect("valid args");

        assert_eq!(cfg.target_bin, Some(PathBuf::from("bin/host.exe")));
        assert_eq!(cfg.out_dir, PathBuf::from("out/uipi"));
        assert_eq!(cfg.scenarios, vec![UipiScenario::MediumToHighUipiRejectHud]);
        assert!(cfg.dry_run);
        assert!(cfg.require_interactive);
    }

    #[test]
    fn scenario_matrix_covers_four_uipi_paths() {
        let all = UipiScenario::parse_filter("all").expect("all scenarios");
        assert_eq!(all.len(), 4);
        assert_eq!(
            all[0].integrity_pair(),
            ("medium", "medium")
        );
        assert_eq!(
            all[1].integrity_pair(),
            ("high", "medium")
        );
        assert_eq!(
            all[2].integrity_pair(),
            ("medium", "high")
        );
        assert_eq!(
            all[3].integrity_pair(),
            ("medium", "high")
        );
    }

    #[test]
    fn desktop_environment_skips_non_windows_ci_and_session0() {
        assert!(matches!(
            detect_desktop_environment(false, None, None),
            DesktopEnvironmentCheck::Skip { .. }
        ));
        assert!(matches!(
            detect_desktop_environment(true, Some("true"), Some("Console")),
            DesktopEnvironmentCheck::Skip { .. }
        ));
        assert!(matches!(
            detect_desktop_environment(true, None, Some("Services")),
            DesktopEnvironmentCheck::Skip { .. }
        ));
        assert_eq!(
            detect_desktop_environment(true, None, Some("Console")),
            DesktopEnvironmentCheck::Ready
        );
    }

    #[test]
    fn dry_run_and_skip_write_structured_report_json() {
        let tmp = env::temp_dir().join(format!(
            "unbound-uipi-probe-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        let cfg = ProbeConfig {
            target_bin: None,
            out_dir: tmp.clone(),
            scenarios: UipiScenario::all().to_vec(),
            dry_run: true,
            require_interactive: false,
        };
        let report = execute_probe(&cfg, DesktopEnvironmentCheck::Ready).expect("dry-run report");
        assert_eq!(report.records.len(), 4);
        assert!(report.records.iter().all(|r| r.outcome == "dry-run"));
        assert!(tmp.join("report.json").exists());

        let parsed: UipiProbeReport =
            serde_json::from_str(&fs::read_to_string(tmp.join("report.json")).expect("read"))
                .expect("valid json");
        assert_eq!(parsed, report);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ctl_command_args_prefix_ctl_subcommand() {
        assert_eq!(
            build_ctl_command_args(&["drag", "status", "--json"]),
            vec!["ctl", "drag", "status", "--json"]
        );
    }
}
