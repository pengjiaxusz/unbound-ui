//! L2 控制面网关集成测试：安全策略、鉴权、DNS Rebinding 防护、多窗口路由、命令、扩展、`settle` 与 `/mcp`。

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use unbound_app::control_plane::{
    resolve_enabled_policy, run_headless_control_host, select_manifest, ControlPlaneConfig,
    ControlPlaneGateway, ControlPlanePolicy, ExtensionCallback, WindowSummary,
};
use unbound_app::{
    AppContext, AppEvent, AppRuntime, Application, DirtyFlags, EventOutcome, ViewBuilder,
};
use unbound_input::{CommandMeta, CommandSource};
use unbound_math::{Rect, Vec2};
use unbound_widgets::button::emit_button;
use unbound_widgets::{ButtonDesc, ButtonVariant};

const BTN_KEY: u64 = 7001;
const STATUS_KEY: u64 = 7002;

struct ControlTestApp {
    window_tag: String,
}

impl ControlTestApp {
    fn new(tag: &str) -> Self {
        Self {
            window_tag: tag.to_owned(),
        }
    }
}

struct ControlTestState {
    clicks: u32,
    commands_run: u32,
    ext_note: String,
}

impl Application for ControlTestApp {
    type State = ControlTestState;

    fn init(&mut self, _ctx: &mut AppContext) -> Self::State {
        ControlTestState {
            clicks: 0,
            commands_run: 0,
            ext_note: "initial".to_owned(),
        }
    }

    fn reduce(
        &mut self,
        state: &mut Self::State,
        event: AppEvent,
        _ctx: &mut AppContext,
    ) -> EventOutcome {
        let dirty = match event {
            AppEvent::Click { node, .. } if node == BTN_KEY => {
                state.clicks += 1;
                DirtyFlags::PAINT | DirtyFlags::A11Y
            }
            AppEvent::Command { id, .. } if id.0 == "test.increment" => {
                state.commands_run += 1;
                DirtyFlags::PAINT | DirtyFlags::A11Y
            }
            _ => DirtyFlags::NONE,
        };
        EventOutcome::new(dirty)
    }

    fn view(&mut self, state: &Self::State, ui: &mut ViewBuilder<'_>) {
        let btn_rect = Rect::new(24.0, 24.0, 180.0, 44.0);
        let label = format!("{} Action {}", self.window_tag, state.clicks);
        let mut btn = ButtonDesc::new(btn_rect, label);
        btn.variant = ButtonVariant::Primary;
        let ctrl = ui.ctx.control_state(BTN_KEY, false, false);
        let out = emit_button(BTN_KEY, &btn, ctrl, &mut []);
        ui.push(BTN_KEY, out);

        let status_rect = Rect::new(24.0, 84.0, 280.0, 32.0);
        let status_text = format!(
            "clicks={} cmds={} ext={}",
            state.clicks, state.commands_run, state.ext_note
        );
        let mut status_btn = ButtonDesc::new(status_rect, status_text);
        status_btn.variant = ButtonVariant::Secondary;
        let status_ctrl = ui.ctx.control_state(STATUS_KEY, false, false);
        let status_out = emit_button(STATUS_KEY, &status_btn, status_ctrl, &mut []);
        ui.push(STATUS_KEY, status_out);
    }
}

fn temp_runtime_dir(name: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "unbound-ctl-test-{name}-{}-{nanos}",
        std::process::id()
    ))
}

fn raw_http_request(
    addr: &str,
    method: &str,
    path: &str,
    host: Option<&str>,
    auth_header: Option<&str>,
    body: Option<&str>,
) -> (u16, String) {
    let mut stream = TcpStream::connect(addr).expect("connect loopback gateway");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("set read timeout");
    let body_bytes = body.unwrap_or("").as_bytes();
    let mut req = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\n");
    if let Some(h) = host {
        req.push_str(&format!("Host: {h}\r\n"));
    }
    if let Some(a) = auth_header {
        req.push_str(&format!("Authorization: {a}\r\n"));
    }
    if !body_bytes.is_empty() || method == "POST" {
        req.push_str("Content-Type: application/json\r\n");
        req.push_str(&format!("Content-Length: {}\r\n", body_bytes.len()));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).expect("write header");
    if !body_bytes.is_empty() {
        stream.write_all(body_bytes).expect("write body");
    }
    stream.flush().expect("flush");

    let mut raw = String::new();
    stream.read_to_string(&mut raw).expect("read response");
    let (head, resp_body) = raw.split_once("\r\n\r\n").expect("http separator");
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .expect("http status code");
    (status, resp_body.to_owned())
}

#[test]
fn release_default_policy_does_not_open_port() {
    let empty_args: Vec<String> = vec!["my-app".to_owned()];
    assert!(!resolve_enabled_policy(
        ControlPlanePolicy::Auto,
        false,
        &empty_args,
        None
    ));
    assert!(resolve_enabled_policy(
        ControlPlanePolicy::Auto,
        true,
        &empty_args,
        None
    ));
    let ctl_args = vec!["my-app".to_owned(), "--ctl".to_owned()];
    assert!(resolve_enabled_policy(
        ControlPlanePolicy::Auto,
        false,
        &ctl_args,
        None
    ));
    assert!(resolve_enabled_policy(
        ControlPlanePolicy::Auto,
        false,
        &empty_args,
        Some("1")
    ));
    assert!(!resolve_enabled_policy(
        ControlPlanePolicy::Auto,
        true,
        &empty_args,
        Some("0")
    ));
    let no_ctl_args = vec!["my-app".to_owned(), "--no-ctl".to_owned()];
    assert!(!resolve_enabled_policy(
        ControlPlanePolicy::Auto,
        true,
        &no_ctl_args,
        Some("1")
    ));

    let dir = temp_runtime_dir("disabled");
    let cfg = ControlPlaneConfig::default()
        .with_policy(ControlPlanePolicy::Disabled)
        .with_runtime_dir(dir.clone());
    let gw = ControlPlaneGateway::start_if_enabled(cfg).expect("start_if_enabled");
    assert!(gw.is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn gateway_enforces_loopback_host_and_bearer_auth_with_private_manifest() {
    let dir = temp_runtime_dir("auth");
    let cfg = ControlPlaneConfig::default()
        .with_app_name("test-auth-app")
        .with_policy(ControlPlanePolicy::Enabled)
        .with_no_auth(false)
        .with_runtime_dir(dir.clone());
    let gw = ControlPlaneGateway::start(cfg).expect("start gateway");
    assert!(gw.addr().ip().is_loopback());
    let token = gw.token().expect("token must be generated").to_owned();
    assert!(token.len() >= 64);
    assert!(gw.manifest_path().exists());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(gw.manifest_path())
            .expect("manifest metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }

    let addr = gw.addr().to_string();
    let (status_no_host, _) = raw_http_request(&addr, "GET", "/health", None, None, None);
    assert_eq!(status_no_host, 403);

    let (status_evil_host, _) = raw_http_request(
        &addr,
        "GET",
        "/health",
        Some("evil.example:8080"),
        Some(&format!("Bearer {token}")),
        None,
    );
    assert_eq!(status_evil_host, 403);

    let (status_no_auth, _) = raw_http_request(&addr, "GET", "/health", Some(&addr), None, None);
    assert_eq!(status_no_auth, 401);

    let (status_bad_auth, _) = raw_http_request(
        &addr,
        "GET",
        "/health",
        Some(&addr),
        Some("Bearer wrong-token"),
        None,
    );
    assert_eq!(status_bad_auth, 401);

    let (status_ok, body_ok) = raw_http_request(
        &addr,
        "GET",
        "/health",
        Some(&addr),
        Some(&format!("Bearer {token}")),
        None,
    );
    assert_eq!(status_ok, 200);
    assert!(body_ok.contains("\"ok\":true"));

    drop(gw);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn gateway_multi_window_routing_commands_extensions_settle_and_mcp() {
    let dir = temp_runtime_dir("multiwin");
    let cfg = ControlPlaneConfig::default()
        .with_app_name("multiwin-app")
        .with_policy(ControlPlanePolicy::Enabled)
        .with_runtime_dir(dir.clone());
    let gw = ControlPlaneGateway::start(cfg).expect("start gateway");
    let addr = gw.addr().to_string();
    let auth = format!("Bearer {}", gw.token().expect("token"));

    let handle_main = gw.register_window(WindowSummary {
        id: 1,
        title: "Main Window".to_owned(),
        is_main: true,
        is_focused: false,
        width: 800,
        height: 600,
    });
    let handle_aux = gw.register_window(WindowSummary {
        id: 2,
        title: "Aux Window".to_owned(),
        is_main: false,
        is_focused: true,
        width: 640,
        height: 480,
    });

    let stop = Arc::new(AtomicBool::new(false));
    let stop_ui = Arc::clone(&stop);
    let ui_thread = std::thread::spawn(move || {
        let mut rt_main = AppRuntime::new(ControlTestApp::new("Main"), Vec2::new(800.0, 600.0));
        rt_main.register_command(
            CommandMeta::new("test.increment", "Increment", "Test")
                .with_source(CommandSource::Host),
        );
        let _ = rt_main.frame(0.0);

        let mut rt_aux = AppRuntime::new(ControlTestApp::new("Aux"), Vec2::new(640.0, 480.0));
        rt_aux.register_command(
            CommandMeta::new("test.increment", "Increment", "Test")
                .with_source(CommandSource::Host),
        );
        let _ = rt_aux.frame(0.0);

        let mut ext: ExtensionCallback<ControlTestApp> =
            Box::new(|rt, method, params| match method {
                "app.set_note" => {
                    let note = params
                        .get("note")
                        .and_then(Value::as_str)
                        .unwrap_or("updated")
                        .to_owned();
                    rt.state_mut().ext_note = note.clone();
                    rt.invalidate();
                    Ok(json!({ "note": note }))
                }
                other => Err(format!("unknown extension `{other}`")),
            });

        while !stop_ui.load(Ordering::Relaxed) {
            handle_main.drain(&mut rt_main, 1, Some(&mut ext), None, None);
            handle_aux.drain(&mut rt_aux, 2, Some(&mut ext), None, None);
            std::thread::sleep(Duration::from_millis(5));
        }
    });

    // 1. 多窗口列表与路由（main vs focused）
    let (st, body) = raw_http_request(&addr, "GET", "/windows", Some(&addr), Some(&auth), None);
    assert_eq!(st, 200);
    let wins: Value = serde_json::from_str(&body).expect("windows json");
    assert_eq!(wins.as_array().map(Vec::len), Some(2));

    let (st, body_main) = raw_http_request(
        &addr,
        "GET",
        "/tree?window=main",
        Some(&addr),
        Some(&auth),
        None,
    );
    assert_eq!(st, 200);
    assert!(body_main.contains("Main Action 0"));

    let (st, body_focused) = raw_http_request(
        &addr,
        "GET",
        "/tree?window=focused",
        Some(&addr),
        Some(&auth),
        None,
    );
    assert_eq!(st, 200);
    assert!(body_focused.contains("Aux Action 0"));

    // 2. 语义动作 + settle 同步验证（在窗口 2 上点击按钮）
    let (st, act_body) = raw_http_request(
        &addr,
        "POST",
        "/act",
        Some(&addr),
        Some(&auth),
        Some(
            r#"{"window":"2","settle":true,"includeTree":true,"action":{"kind":"click","node":7001}}"#,
        ),
    );
    assert_eq!(st, 200);
    assert!(act_body.contains("Aux Action 1"));
    assert!(act_body.contains("clicks=1 cmds=0 ext=initial"));

    // 3. CommandRegistry 列举与执行
    let (st, cmds_body) = raw_http_request(
        &addr,
        "GET",
        "/commands?window=main",
        Some(&addr),
        Some(&auth),
        None,
    );
    assert_eq!(st, 200);
    assert!(cmds_body.contains("test.increment"));

    let (st, _) = raw_http_request(
        &addr,
        "POST",
        "/commands/run",
        Some(&addr),
        Some(&auth),
        Some(r#"{"window":"main","id":"test.increment","settle":true}"#),
    );
    assert_eq!(st, 200);

    // 4. app.* 扩展调用与非 app.* 拒绝
    let (st, ext_body) = raw_http_request(
        &addr,
        "POST",
        "/ext",
        Some(&addr),
        Some(&auth),
        Some(
            r#"{"window":"main","method":"app.set_note","params":{"note":"from-ext"},"settle":true}"#,
        ),
    );
    assert_eq!(st, 200);
    assert!(ext_body.contains("from-ext"));

    let (st_bad_ext, _) = raw_http_request(
        &addr,
        "POST",
        "/ext",
        Some(&addr),
        Some(&auth),
        Some(r#"{"window":"main","method":"sys.forbidden"}"#),
    );
    assert_eq!(st_bad_ext, 400);

    let (st, tree_after) = raw_http_request(
        &addr,
        "GET",
        "/tree?window=main",
        Some(&addr),
        Some(&auth),
        None,
    );
    assert_eq!(st, 200);
    assert!(tree_after.contains("clicks=0 cmds=1 ext=from-ext"));

    // 5. 原生 /mcp 端点验证
    let (st, mcp_init) = raw_http_request(
        &addr,
        "POST",
        "/mcp",
        Some(&addr),
        Some(&auth),
        Some(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#),
    );
    assert_eq!(st, 200);
    assert!(mcp_init.contains("protocolVersion"));

    let (st, mcp_list) = raw_http_request(
        &addr,
        "POST",
        "/mcp",
        Some(&addr),
        Some(&auth),
        Some(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#),
    );
    assert_eq!(st, 200);
    assert!(mcp_list.contains("perform_action"));
    assert!(mcp_list.contains("run_command"));

    let (st, mcp_call) = raw_http_request(
        &addr,
        "POST",
        "/mcp",
        Some(&addr),
        Some(&auth),
        Some(
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_tree","arguments":{"window":"focused"}}}"#,
        ),
    );
    assert_eq!(st, 200);
    assert!(mcp_call.contains("Aux Action 1"));

    stop.store(true, Ordering::Relaxed);
    ui_thread.join().expect("join ui thread");
    drop(gw);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn headless_control_host_serves_and_cleans_manifest_on_shutdown() {
    let dir = temp_runtime_dir("headless");
    let instances_dir = dir.join("instances");
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = Arc::clone(&stop);
    let dir_bg = dir.clone();

    let host_thread = std::thread::spawn(move || {
        let cfg = ControlPlaneConfig::default()
            .with_app_name("headless-test-app")
            .with_runtime_dir(dir_bg);
        run_headless_control_host(
            ControlTestApp::new("Headless"),
            cfg,
            800,
            600,
            None,
            None,
            Some(stop_bg),
        )
        .expect("run headless control host");
    });

    let manifest = (0..50)
        .find_map(|_| {
            std::thread::sleep(Duration::from_millis(20));
            select_manifest(&instances_dir, Some("headless-test-app"), None).ok()
        })
        .expect("discover headless manifest");
    assert!(manifest.headless);
    let auth = format!("Bearer {}", manifest.token.as_deref().expect("token"));

    let (st, status_body) = raw_http_request(
        &manifest.addr,
        "GET",
        "/status",
        Some(&manifest.addr),
        Some(&auth),
        None,
    );
    assert_eq!(st, 200);
    assert!(status_body.contains("\"headless\":true"));

    let (st, act_body) = raw_http_request(
        &manifest.addr,
        "POST",
        "/act",
        Some(&manifest.addr),
        Some(&auth),
        Some(r#"{"settle":true,"includeTree":true,"action":{"kind":"click","node":7001}}"#),
    );
    assert_eq!(st, 200);
    assert!(act_body.contains("Headless Action 1"));

    stop.store(true, Ordering::Relaxed);
    host_thread.join().expect("join headless host");
    assert!(select_manifest(&instances_dir, Some("headless-test-app"), None).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn stale_manifest_pruned_on_closed_port_even_with_live_pid() {
    let dir = temp_runtime_dir("stale_prune");
    let instances_dir = dir.join("instances");
    std::fs::create_dir_all(&instances_dir).expect("mkdir");

    // 绑定一个临时端口后立即释放，模拟进程被强杀或 OS PID 复用后的陈旧清单
    let closed_port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind temp");
        l.local_addr().expect("addr").port()
    };
    let stale_manifest = unbound_app::control_plane::InstanceManifest {
        app_name: "stale-test-app".to_owned(),
        pid: std::process::id(), // 故意使用当前存活 PID 模拟 OS PID 复用
        addr: format!("127.0.0.1:{closed_port}"),
        token: Some("stale-token".to_owned()),
        no_auth: false,
        headless: false,
        started_at_ms: 1,
        executable: "stale-test-app".to_owned(),
        windows: Vec::new(),
    };
    let stale_path = instances_dir.join("stale-test-app-999999.json");
    std::fs::write(
        &stale_path,
        serde_json::to_vec(&stale_manifest).expect("json"),
    )
    .expect("write");
    assert!(stale_path.exists());

    // 启动真实存活网关
    let gw = ControlPlaneGateway::start(ControlPlaneConfig {
        app_name: "stale-test-app".to_owned(),
        policy: unbound_app::control_plane::ControlPlanePolicy::Enabled,
        no_auth: false,
        headless: false,
        runtime_dir: Some(dir.clone()),
    })
    .expect("start live gateway");

    // list_active_manifests 与 select_manifest 必须自动清理陈旧清单，且只选中唯一存活实例
    let selected = select_manifest(&instances_dir, Some("stale-test-app"), None)
        .expect("should auto-prune stale manifest and select live instance");
    assert_eq!(selected.addr, gw.addr().to_string());
    assert!(!stale_path.exists(), "stale manifest file must be deleted");

    drop(gw);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn same_process_duplicate_manifest_path_rejected() {
    let dir = temp_runtime_dir("dup_guard");
    let gw1 = ControlPlaneGateway::start(ControlPlaneConfig {
        app_name: "dup-app".to_owned(),
        policy: unbound_app::control_plane::ControlPlanePolicy::Enabled,
        no_auth: true,
        headless: false,
        runtime_dir: Some(dir.clone()),
    })
    .expect("start first gateway");

    let err = ControlPlaneGateway::start(ControlPlaneConfig {
        app_name: "dup-app".to_owned(),
        policy: unbound_app::control_plane::ControlPlanePolicy::Enabled,
        no_auth: true,
        headless: false,
        runtime_dir: Some(dir.clone()),
    })
    .err()
    .expect("duplicate gateway on same manifest path must fail");
    assert_eq!(err.kind(), std::io::ErrorKind::AddrInUse);

    drop(gw1);
    // 销毁后应允许重新启动
    let gw2 = ControlPlaneGateway::start(ControlPlaneConfig {
        app_name: "dup-app".to_owned(),
        policy: unbound_app::control_plane::ControlPlanePolicy::Enabled,
        no_auth: true,
        headless: false,
        runtime_dir: Some(dir.clone()),
    })
    .expect("restart after drop must succeed");
    drop(gw2);
    let _ = std::fs::remove_dir_all(dir);
}
