//! L2 `<app> ctl` 控制端 CLI 参数解析、6 组子命令、截图落盘与 stdio MCP 桥接测试。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use unbound_app::control_plane::{
    run_headless_control_host, select_manifest, ControlPlaneConfig, ExtensionCallback,
    ScreenshotCallback,
};
use unbound_app::ctl::run_ctl_args;
use unbound_app::{AppContext, AppEvent, Application, DirtyFlags, EventOutcome, ViewBuilder};
use unbound_math::Rect;
use unbound_widgets::button::emit_button;
use unbound_widgets::{ButtonDesc, ButtonVariant};

const CTL_BTN_KEY: u64 = 9101;

#[derive(Default)]
struct CtlDemoApp;

struct CtlDemoState {
    count: u32,
    note: String,
}

impl Application for CtlDemoApp {
    type State = CtlDemoState;

    fn init(&mut self, _ctx: &mut AppContext) -> Self::State {
        CtlDemoState {
            count: 0,
            note: "ready".to_owned(),
        }
    }

    fn reduce(
        &mut self,
        state: &mut Self::State,
        event: AppEvent,
        _ctx: &mut AppContext,
    ) -> EventOutcome {
        let dirty = match event {
            AppEvent::Click { node, .. } if node == CTL_BTN_KEY => {
                state.count += 1;
                DirtyFlags::PAINT | DirtyFlags::A11Y
            }
            _ => DirtyFlags::NONE,
        };
        EventOutcome::new(dirty)
    }

    fn view(&mut self, state: &Self::State, ui: &mut ViewBuilder<'_>) {
        let rect = Rect::new(24.0, 24.0, 180.0, 44.0);
        let mut btn = ButtonDesc::new(rect, format!("Ctl Count {} {}", state.count, state.note));
        btn.variant = ButtonVariant::Primary;
        let ctrl = ui.ctx.control_state(CTL_BTN_KEY, false, false);
        let out = emit_button(CTL_BTN_KEY, &btn, ctrl, &mut []);
        ui.push(CTL_BTN_KEY, out);
    }
}

#[test]
fn ctl_cli_executes_all_subcommands_against_headless_host() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("unbound-ctl-cli-{}-{nanos}", std::process::id()));
    let instances_dir = dir.join("instances");
    let shot_path = dir.join("shot.png");
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = Arc::clone(&stop);
    let dir_bg = dir.clone();

    let host = std::thread::spawn(move || {
        let cfg = ControlPlaneConfig::default()
            .with_app_name("ctl-cli-test")
            .with_runtime_dir(dir_bg);
        let ext: ExtensionCallback<CtlDemoApp> = Box::new(|rt, method, params| match method {
            "app.set_note" => {
                let note = params
                    .get("note")
                    .and_then(Value::as_str)
                    .unwrap_or("ok")
                    .to_owned();
                rt.state_mut().note = note.clone();
                rt.invalidate();
                Ok(json!({ "note": note }))
            }
            other => Err(format!("unknown extension `{other}`")),
        });
        let shot: ScreenshotCallback<CtlDemoApp> = Box::new(|_rt| {
            // 2x2 纯色 RGBA8 像素用于验证 PNG 编码与落盘闭环
            Ok((2, 2, vec![255u8; 2 * 2 * 4]))
        });
        run_headless_control_host(
            CtlDemoApp,
            cfg,
            400,
            300,
            Some(ext),
            Some(shot),
            Some(stop_bg),
        )
        .expect("run headless host");
    });

    let manifest = (0..50)
        .find_map(|_| {
            std::thread::sleep(Duration::from_millis(20));
            select_manifest(&instances_dir, Some("ctl-cli-test"), None).ok()
        })
        .expect("discover manifest");
    let addr = manifest.addr;
    let tok = manifest.token.expect("token");

    let run = |extra: &[&str]| {
        let mut args = vec![
            "--addr".to_owned(),
            addr.clone(),
            "--token".to_owned(),
            tok.clone(),
        ];
        args.extend(extra.iter().map(|s| (*s).to_owned()));
        run_ctl_args(&args, Some("ctl-cli-test"))
    };

    run(&["--json", "status"]).expect("ctl status");
    run(&["windows"]).expect("ctl windows");
    run(&["tree"]).expect("ctl tree");
    run(&["find", "--name-contains", "Ctl Count"]).expect("ctl find");
    run(&["click", "9101"]).expect("ctl click");
    run(&["wait", "settled"]).expect("ctl wait");
    run(&["cmd", "list"]).expect("ctl cmd list");
    run(&["ext", "app.set_note", r#"{"note":"updated"}"#]).expect("ctl ext");
    run(&["repro"]).expect("ctl repro");
    run(&["screenshot", shot_path.to_str().expect("shot path")]).expect("ctl screenshot");
    assert!(shot_path.exists());
    let png_bytes = std::fs::read(&shot_path).expect("read png");
    assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

    stop.store(true, Ordering::Relaxed);
    host.join().expect("join host");
    let _ = std::fs::remove_dir_all(dir);
}
