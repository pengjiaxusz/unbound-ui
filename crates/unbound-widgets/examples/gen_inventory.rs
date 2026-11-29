//! 生成或校验 `docs/winui3-control-inventory.md` 清单文档。

use std::path::PathBuf;
use std::process::ExitCode;

fn normalize_newlines(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_else(|| "--write".to_string());
    let path = PathBuf::from(
        args.next()
            .unwrap_or_else(|| "docs/winui3-control-inventory.md".to_string()),
    );

    let generated = unbound_widgets::inventory::render_winui3_inventory_markdown();

    match mode.as_str() {
        "--write" => {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    if let Err(err) = std::fs::create_dir_all(parent) {
                        eprintln!("failed to create directory {}: {err}", parent.display());
                        return ExitCode::FAILURE;
                    }
                }
            }
            if let Err(err) = std::fs::write(&path, generated.as_bytes()) {
                eprintln!("failed to write {}: {err}", path.display());
                return ExitCode::FAILURE;
            }
            println!(
                "generated {} ({} implemented, {} planned)",
                path.display(),
                unbound_widgets::WidgetCatalogId::COUNT,
                unbound_widgets::ControlRoadmap::COUNT
            );
            ExitCode::SUCCESS
        }
        "--check" => {
            let existing = match std::fs::read_to_string(&path) {
                Ok(text) => normalize_newlines(&text),
                Err(err) => {
                    eprintln!("failed to read {}: {err}", path.display());
                    return ExitCode::FAILURE;
                }
            };
            if existing == normalize_newlines(&generated) {
                println!(
                    "inventory up-to-date: {} ({} implemented, {} planned)",
                    path.display(),
                    unbound_widgets::WidgetCatalogId::COUNT,
                    unbound_widgets::ControlRoadmap::COUNT
                );
                ExitCode::SUCCESS
            } else {
                eprintln!(
                    "inventory drift detected in {}! Run `just gen-inventory` to regenerate.",
                    path.display()
                );
                ExitCode::FAILURE
            }
        }
        other => {
            eprintln!("unknown mode '{other}': expected --write or --check");
            ExitCode::FAILURE
        }
    }
}
