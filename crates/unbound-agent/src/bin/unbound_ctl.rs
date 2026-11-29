//! 开发期多应用控制面调试入口（`unbound-ctl`）。
//!
//! 宿主应用默认内置 `<app> ctl` 单二进制入口；本可执行文件仅作为开发期
//! 跨应用调试辅助入口保留在工作区。

fn main() {
    std::process::exit(unbound_app::ctl::run_ctl_cli_from_env(None));
}
