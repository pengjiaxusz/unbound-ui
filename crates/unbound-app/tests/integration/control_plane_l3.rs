//! L3 控制面网关离屏截图与 `settle` 像素/语义树一致性集成测试。

#![cfg(feature = "offscreen-test")]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;
use unbound_app::control_plane::{
    decode_base64, ControlPlaneConfig, ControlPlaneGateway, ControlPlanePolicy, ScreenshotCallback,
    WindowSummary,
};
use unbound_app::testing::{OffscreenInitError, OffscreenTestHarness};
use unbound_app::{
    AppContext, AppEvent, AppRuntime, Application, DirtyFlags, EventOutcome, ViewBuilder,
};
use unbound_math::{Color, Rect};
use unbound_widgets::button::emit_button;
use unbound_widgets::{ButtonDesc, ButtonVariant};

const TOGGLE_KEY: u64 = 8001;
const SWATCH_KEY: u64 = 8002;

#[derive(Default)]
struct VisualToggleApp;

struct VisualToggleState {
    active: bool,
}

impl Application for VisualToggleApp {
    type State = VisualToggleState;

    fn init(&mut self, _ctx: &mut AppContext) -> Self::State {
        VisualToggleState { active: false }
    }

    fn reduce(
        &mut self,
        state: &mut Self::State,
        event: AppEvent,
        _ctx: &mut AppContext,
    ) -> EventOutcome {
        let dirty = match event {
            AppEvent::Click { node, .. } if node == TOGGLE_KEY => {
                state.active = !state.active;
                DirtyFlags::PAINT | DirtyFlags::A11Y
            }
            _ => DirtyFlags::NONE,
        };
        EventOutcome::new(dirty)
    }

    fn view(&mut self, state: &Self::State, ui: &mut ViewBuilder<'_>) {
        let btn_rect = Rect::new(20.0, 20.0, 160.0, 44.0);
        let label = if state.active {
            "Active ON"
        } else {
            "Active OFF"
        };
        let mut btn = ButtonDesc::new(btn_rect, label);
        btn.variant = if state.active {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Secondary
        };
        let ctrl = ui.ctx.control_state(TOGGLE_KEY, false, false);
        let out = emit_button(TOGGLE_KEY, &btn, ctrl, &mut []);
        ui.push(TOGGLE_KEY, out);

        let swatch_rect = Rect::new(20.0, 90.0, 160.0, 120.0);
        let color = if state.active {
            Color::from_srgb8(32, 180, 96, 255)
        } else {
            Color::from_srgb8(200, 64, 64, 255)
        };
        let mut swatch_btn =
            ButtonDesc::new(swatch_rect, if state.active { "green" } else { "red" });
        swatch_btn.variant = if state.active {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Secondary
        };
        let _ = color;
        let sw_ctrl = ui.ctx.control_state(SWATCH_KEY, false, false);
        let sw_out = emit_button(SWATCH_KEY, &swatch_btn, sw_ctrl, &mut []);
        ui.push(SWATCH_KEY, sw_out);
    }
}

fn http_req(addr: &str, auth: &str, method: &str, path: &str, body: Option<&str>) -> (u16, String) {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    let body_bytes = body.unwrap_or("").as_bytes();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nAuthorization: {auth}\r\nConnection: close\r\n"
    );
    if !body_bytes.is_empty() || method == "POST" {
        req.push_str("Content-Type: application/json\r\n");
        req.push_str(&format!("Content-Length: {}\r\n", body_bytes.len()));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).expect("write");
    if !body_bytes.is_empty() {
        stream.write_all(body_bytes).expect("write body");
    }
    stream.flush().expect("flush");
    let mut raw = String::new();
    stream.read_to_string(&mut raw).expect("read");
    let (head, b) = raw.split_once("\r\n\r\n").expect("sep");
    let code = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .expect("status");
    (code, b.to_owned())
}

#[test]
fn control_plane_settle_keeps_tree_and_offscreen_screenshot_consistent() {
    let mut harness = match OffscreenTestHarness::try_new(VisualToggleApp, 320, 260) {
        Ok(h) => h,
        Err(OffscreenInitError::NoVulkanDevice(reason)) => {
            eprintln!("[skip L3 control_plane_l3] {reason}");
            return;
        }
        Err(err) => panic!("OffscreenTestHarness init failed: {err}"),
    };
    let _ = harness.render_frame(0.0);

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("unbound-ctl-l3-{}-{nanos}", std::process::id()));
    let cfg = ControlPlaneConfig::default()
        .with_app_name("l3-visual-app")
        .with_policy(ControlPlanePolicy::Enabled)
        .with_runtime_dir(dir.clone());
    let gw = ControlPlaneGateway::start(cfg).expect("start gateway");
    let addr = gw.addr().to_string();
    let auth = format!("Bearer {}", gw.token().expect("token"));

    let handle = gw.register_window(WindowSummary {
        id: 1,
        title: "L3 Offscreen".to_owned(),
        is_main: true,
        is_focused: true,
        width: 320,
        height: 260,
    });

    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = Arc::clone(&stop);
    let addr_bg = addr.clone();
    let auth_bg = auth.clone();

    struct StopOnDrop(Arc<AtomicBool>);
    impl Drop for StopOnDrop {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }

    let client = std::thread::spawn(move || {
        let _guard = StopOnDrop(stop_bg);
        // 1. 初始树与初始截图
        let (st, tree_before) = http_req(&addr_bg, &auth_bg, "GET", "/tree", None);
        assert_eq!(st, 200);
        assert!(tree_before.contains("Active OFF"));

        let (st, shot_before_json) = http_req(&addr_bg, &auth_bg, "GET", "/screenshot", None);
        assert_eq!(st, 200);
        let shot_before: Value = serde_json::from_str(&shot_before_json).expect("shot before json");
        let png_before =
            decode_base64(shot_before["base64"].as_str().expect("base64")).expect("decode png");

        // 2. 点击切换按钮并等待 settle 帧稳定
        let (st, act_res) = http_req(
            &addr_bg,
            &auth_bg,
            "POST",
            "/act",
            Some(r#"{"settle":true,"includeTree":true,"action":{"kind":"click","node":8001}}"#),
        );
        assert_eq!(st, 200);
        assert!(act_res.contains("Active ON"));

        std::thread::sleep(Duration::from_millis(50));
        // 3. 再次截图（通过 MCP tools/call 验证）
        let (st, mcp_shot) = http_req(
            &addr_bg,
            &auth_bg,
            "POST",
            "/mcp",
            Some(
                r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"screenshot","arguments":{}}}"#,
            ),
        );
        assert_eq!(st, 200);
        let mcp_val: Value = serde_json::from_str(&mcp_shot).expect("mcp json");
        let b64_after = mcp_val["result"]["content"][0]["data"]
            .as_str()
            .expect("mcp image data");
        let png_after = decode_base64(b64_after).expect("decode after png");

        assert_ne!(
            png_before, png_after,
            "settled screenshot pixels must reflect semantic action state change"
        );
    });

    // 在当前线程用 OffscreenTestHarness 驱动运行时并响应截图回读
    let latest_frame = std::sync::Arc::new(std::sync::Mutex::new(
        harness.render_frame(0.0).expect("initial render_frame"),
    ));
    let mut last_updates = harness.runtime().semantics().updates();
    while !stop.load(Ordering::Relaxed) {
        let cur_updates = harness.runtime().semantics().updates();
        if cur_updates != last_updates {
            last_updates = cur_updates;
            harness.runtime_mut().invalidate();
            let img = harness.render_frame(0.0).expect("render_frame");
            *latest_frame.lock().expect("frame lock") = img;
        }

        let frame_ref = std::sync::Arc::clone(&latest_frame);
        let mut local_shot: ScreenshotCallback<VisualToggleApp> = Box::new(move |_rt| {
            let guard = frame_ref.lock().expect("frame lock");
            Ok((guard.width, guard.height, guard.rgba.clone()))
        });

        let rt_mut: &mut AppRuntime<VisualToggleApp> = harness.runtime_mut();
        handle.drain(rt_mut, 1, None, Some(&mut local_shot), None);
        std::thread::sleep(Duration::from_millis(10));
    }

    client.join().expect("join client");
    drop(gw);
    let _ = std::fs::remove_dir_all(dir);
}
