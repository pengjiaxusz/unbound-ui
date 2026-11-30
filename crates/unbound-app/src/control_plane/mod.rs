//! 框架原生控制面网关（Control Plane Gateway）与无头后台宿主。
//!
//! 为所有基于 `unbound-app` 的桌面应用自动提供回环 HTTP/JSON 与原生 `/mcp` 控制面接入，
//! 并在用户私有运行时目录写入实例发现清单；Release 构建默认关闭监听，仅在显式配置、
//! `--ctl`、`UNBOUND_CTL=1` 或 Debug/测试模式下启用。

pub mod bridge;
pub mod discovery;
pub mod protocol;
pub mod server;

use std::collections::HashMap;
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use unbound_math::Vec2;

use crate::clock::ClockMode;
use crate::{AppRuntime, Application};

pub use bridge::{
    encode_rgba_png, filter_nodes, settle_runtime, snapshot_tree, ControlBridge,
    ControlBridgeHandle, ExtensionCallback, ScreenshotCallback,
};
pub use discovery::{
    list_active_manifests, remove_manifest, resolve_instances_dir, select_manifest,
    select_manifest_with_path, write_manifest, InstanceManifest,
};
pub use protocol::{
    decode_base64, encode_base64, ActionOutcome, ClockAdvanceOutcome, CommandInfo, ControlStatus,
    DndInjectOutcome, DndInjectSpec, DndIntegrityLevelSpec, DndInterruptSpec, DndPayloadSpec,
    GestureOutcome, GestureRequest, NodeQuerySpec, NodeSnapshot, ReproBundle, ReproStep,
    ScreenshotResult, SemanticActionSpec, TreeSnapshot, WaitConditionSpec, WindowSummary,
    WindowTarget, TEST_INJECTORS_DISABLED_CODE,
};
use server::{spawn_gateway_server, GatewayState, GatewayWindowEntry};

/// 控制面启用策略。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ControlPlanePolicy {
    /// 自动策略：Release 默认关闭，除非存在 `--ctl`、`UNBOUND_CTL=1`；Debug/测试默认开启（除非 `--no-ctl` 或 `UNBOUND_CTL=0`）。
    #[default]
    Auto,
    /// 强制开启控制面网关。
    Enabled,
    /// 强制关闭控制面网关。
    Disabled,
}

/// 控制面网关启动配置。
#[derive(Clone, Debug)]
pub struct ControlPlaneConfig {
    /// 启用策略。
    pub policy: ControlPlanePolicy,
    /// 是否显式关闭本地 Bearer 令牌鉴权（仅建议开发调试期使用）。
    pub no_auth: bool,
    /// 应用名称（默认取可执行文件 stem）。
    pub app_name: String,
    /// 可选覆盖运行时目录（测试隔离用）。
    pub runtime_dir: Option<PathBuf>,
    /// 是否处于无头后台宿主模式。
    pub headless: bool,
    /// 是否允许测试注入接口（`/dnd/*` 与 `/clock/*`）。
    ///
    /// 默认仅在 `headless == true` 或 Debug 构建（`cfg!(debug_assertions)`）时允许；
    /// Release 常规 GUI 实例（`!headless && !allow_test_injectors`）默认拒绝注入并返回 HTTP 403。
    pub allow_test_injectors: bool,
}

impl Default for ControlPlaneConfig {
    fn default() -> Self {
        let app_name = std::env::current_exe()
            .ok()
            .and_then(|p| p.file_stem().and_then(|s| s.to_str()).map(str::to_owned))
            .unwrap_or_else(|| "unbound-app".to_owned());
        let args: Vec<String> = std::env::args().collect();
        let no_auth = args.iter().any(|a| a == "--ctl-no-auth")
            || std::env::var("UNBOUND_CTL_NO_AUTH")
                .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
        Self {
            policy: ControlPlanePolicy::Auto,
            no_auth,
            app_name,
            runtime_dir: None,
            headless: false,
            allow_test_injectors: cfg!(debug_assertions),
        }
    }
}

impl ControlPlaneConfig {
    /// 指定应用名称。
    #[must_use]
    pub fn with_app_name(mut self, name: impl Into<String>) -> Self {
        self.app_name = name.into();
        self
    }

    /// 指定启用策略。
    #[must_use]
    pub const fn with_policy(mut self, policy: ControlPlanePolicy) -> Self {
        self.policy = policy;
        self
    }

    /// 指定是否关闭鉴权。
    #[must_use]
    pub const fn with_no_auth(mut self, no_auth: bool) -> Self {
        self.no_auth = no_auth;
        self
    }

    /// 指定运行时目录覆盖路径。
    #[must_use]
    pub fn with_runtime_dir(mut self, dir: PathBuf) -> Self {
        self.runtime_dir = Some(dir);
        self
    }

    /// 标记是否以无头后台宿主模式运行。
    #[must_use]
    pub const fn with_headless(mut self, headless: bool) -> Self {
        self.headless = headless;
        self
    }

    /// 显式控制是否允许测试注入接口（`/dnd/*` 与 `/clock/*`）。
    #[must_use]
    pub const fn with_test_injectors(mut self, allow: bool) -> Self {
        self.allow_test_injectors = allow;
        self
    }

    /// 判定当前配置下是否允许测试注入接口（`/dnd/*` 与 `/clock/*`）。
    #[must_use]
    pub const fn test_injectors_enabled(&self) -> bool {
        self.headless || self.allow_test_injectors
    }

    /// 判定当前环境与配置下是否应当启动控制面网关。
    #[must_use]
    pub fn should_enable(&self) -> bool {
        let args: Vec<String> = std::env::args().collect();
        let env_val = std::env::var("UNBOUND_CTL").ok();
        resolve_enabled_policy(
            self.policy,
            cfg!(debug_assertions),
            &args,
            env_val.as_deref(),
        )
    }
}

/// 纯函数判定控制面是否开启（便于单测独立验证 Release 默认关闭策略）。
#[must_use]
pub fn resolve_enabled_policy(
    policy: ControlPlanePolicy,
    is_debug: bool,
    args: &[String],
    env_ctl: Option<&str>,
) -> bool {
    match policy {
        ControlPlanePolicy::Enabled => true,
        ControlPlanePolicy::Disabled => false,
        ControlPlanePolicy::Auto => {
            if args.iter().any(|a| a == "--no-ctl") {
                return false;
            }
            if let Some(val) = env_ctl {
                if val == "0" || val.eq_ignore_ascii_case("false") {
                    return false;
                }
                if val == "1" || val.eq_ignore_ascii_case("true") {
                    return true;
                }
            }
            if args.iter().any(|a| a == "--ctl") {
                return true;
            }
            is_debug
        }
    }
}

/// 生成 256-bit 随机十六进制 Bearer 令牌。
fn generate_bearer_token() -> Result<String, std::io::Error> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|e| std::io::Error::other(format!("getrandom failed: {e}")))?;
    let mut hex = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(hex, "{b:02x}");
    }
    Ok(hex)
}

/// 运行中的控制面网关句柄（进程内单实例，可注册多窗口）。
pub struct ControlPlaneGateway {
    state: Arc<GatewayState>,
    manifest_path: PathBuf,
    instances_dir: PathBuf,
    started_at_ms: u64,
    server_thread: Option<JoinHandle<()>>,
}

impl ControlPlaneGateway {
    /// 按配置启动控制面网关：绑定 `127.0.0.1:0`、生成令牌并写入发现清单。
    pub fn start(config: ControlPlaneConfig) -> std::io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let token = if config.no_auth {
            None
        } else {
            Some(generate_bearer_token()?)
        };
        let started_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        let state = Arc::new(GatewayState {
            app_name: config.app_name.clone(),
            addr,
            token,
            headless: config.headless,
            allow_test_injectors: config.allow_test_injectors,
            started_at: Instant::now(),
            windows: Mutex::new(HashMap::new()),
            waker: Mutex::new(None),
            repro_steps: Mutex::new(Vec::new()),
            shutdown: AtomicBool::new(false),
        });

        let server_thread = spawn_gateway_server(listener, Arc::clone(&state))?;
        let instances_dir = resolve_instances_dir(config.runtime_dir.as_deref());
        let manifest_path =
            discovery::manifest_path(&instances_dir, &config.app_name, std::process::id());
        register_active_manifest_path(&manifest_path)?;

        let gateway = Self {
            state,
            manifest_path,
            instances_dir,
            started_at_ms,
            server_thread: Some(server_thread),
        };
        gateway.sync_manifest()?;
        Ok(gateway)
    }

    /// 按策略条件启动：若未开启则返回 `Ok(None)`，绝不监听端口。
    pub fn start_if_enabled(config: ControlPlaneConfig) -> std::io::Result<Option<Self>> {
        if !config.should_enable() {
            return Ok(None);
        }
        Self::start(config).map(Some)
    }

    /// 返回实际监听的回环地址。
    #[must_use]
    pub fn addr(&self) -> SocketAddr {
        self.state.addr
    }

    /// 返回本地 Bearer 令牌（若开启了鉴权）。
    #[must_use]
    pub fn token(&self) -> Option<&str> {
        self.state.token.as_deref()
    }

    /// 返回当前写入磁盘的发现清单路径。
    #[must_use]
    pub fn manifest_path(&self) -> &std::path::Path {
        &self.manifest_path
    }

    /// 返回当前网关是否允许测试注入接口（`/dnd/*` 与 `/clock/*`）。
    #[must_use]
    pub fn test_injectors_enabled(&self) -> bool {
        self.state.test_injectors_enabled()
    }

    /// 注册唤醒回调函数，收到控制面请求时立即唤醒 UI 事件循环。
    pub fn set_waker(&self, waker: Arc<dyn Fn() + Send + Sync>) {
        if let Ok(mut guard) = self.state.waker.lock() {
            *guard = Some(waker);
        }
    }

    /// 注册一个受管窗口并返回其 UI 线程接收句柄。
    pub fn register_window(&self, summary: WindowSummary) -> ControlBridgeHandle {
        let clock_mode = if self.state.test_injectors_enabled() {
            ClockMode::Virtual
        } else {
            ClockMode::Wall
        };
        let (bridge, handle) = ControlBridge::new_with_clock(summary.id, clock_mode);
        {
            let mut guard = self.state.windows.lock().expect("windows lock poisoned");
            guard.insert(summary.id, GatewayWindowEntry { summary, bridge });
        }
        let _ = self.sync_manifest();
        handle
    }

    /// 更新已注册窗口的摘要元数据（如标题、焦点、尺寸）。
    pub fn update_window(&self, summary: WindowSummary) {
        let changed = {
            let mut guard = self.state.windows.lock().expect("windows lock poisoned");
            if let Some(entry) = guard.get_mut(&summary.id) {
                if entry.summary != summary {
                    entry.summary = summary;
                    true
                } else {
                    false
                }
            } else {
                false
            }
        };
        if changed {
            let _ = self.sync_manifest();
        }
    }

    /// 标记指定窗口获得焦点（同时清除其余窗口的焦点标记）。
    pub fn set_focused_window(&self, window_id: u64) {
        let changed = {
            let mut guard = self.state.windows.lock().expect("windows lock poisoned");
            let mut updated = false;
            for (&id, entry) in guard.iter_mut() {
                let want = id == window_id;
                if entry.summary.is_focused != want {
                    entry.summary.is_focused = want;
                    updated = true;
                }
            }
            updated
        };
        if changed {
            let _ = self.sync_manifest();
        }
    }

    /// 注销已关闭的窗口。
    pub fn unregister_window(&self, window_id: u64) {
        let removed = {
            let mut guard = self.state.windows.lock().expect("windows lock poisoned");
            guard.remove(&window_id).is_some()
        };
        if removed {
            let _ = self.sync_manifest();
        }
    }

    /// 读取已录制的最小复现步骤。
    #[must_use]
    pub fn repro_steps(&self) -> Vec<ReproStep> {
        self.state
            .repro_steps
            .lock()
            .expect("repro lock poisoned")
            .clone()
    }

    /// 将当前步骤追加至网关级复现账本。
    pub fn record_repro_steps(&self, steps: Vec<ReproStep>) {
        if steps.is_empty() {
            return;
        }
        if let Ok(mut guard) = self.state.repro_steps.lock() {
            for mut step in steps {
                step.index = guard.len();
                guard.push(step);
            }
        }
    }

    fn sync_manifest(&self) -> std::io::Result<()> {
        let executable = std::env::current_exe()
            .ok()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let manifest = InstanceManifest {
            pid: std::process::id(),
            app_name: self.state.app_name.clone(),
            executable,
            addr: self.state.addr.to_string(),
            token: self.state.token.clone(),
            no_auth: self.state.token.is_none(),
            headless: self.state.headless,
            started_at_ms: self.started_at_ms,
            windows: self.state.windows_snapshot(),
        };
        write_manifest(&self.instances_dir, &manifest)?;
        Ok(())
    }
}

static ACTIVE_MANIFEST_PATHS: std::sync::OnceLock<Mutex<Vec<PathBuf>>> = std::sync::OnceLock::new();

fn active_manifest_registry() -> &'static Mutex<Vec<PathBuf>> {
    ACTIVE_MANIFEST_PATHS.get_or_init(|| Mutex::new(Vec::new()))
}

fn register_active_manifest_path(path: &Path) -> std::io::Result<()> {
    let mut guard = active_manifest_registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if guard.iter().any(|p| p == path) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AddrInUse,
            format!(
                "control plane gateway already active for manifest {}",
                path.display()
            ),
        ));
    }
    guard.push(path.to_path_buf());
    Ok(())
}

fn unregister_active_manifest_path(path: &Path) {
    let mut guard = active_manifest_registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    guard.retain(|p| p != path);
}

impl Drop for ControlPlaneGateway {
    fn drop(&mut self) {
        self.state.shutdown.store(true, Ordering::Relaxed);
        remove_manifest(&self.manifest_path);
        unregister_active_manifest_path(&self.manifest_path);
        if let Some(handle) = self.server_thread.take() {
            let _ = handle.join();
        }
    }
}

/// 在无窗口后台宿主模式下运行 [`Application`] 并托管控制面网关（`<app> --headless --ctl`）。
pub fn run_headless_control_host<A: Application>(
    app: A,
    config: ControlPlaneConfig,
    width: u32,
    height: u32,
    extension: Option<ExtensionCallback<A>>,
    screenshot: Option<ScreenshotCallback<A>>,
    stop_signal: Option<Arc<AtomicBool>>,
) -> std::io::Result<()> {
    let config = config
        .with_headless(true)
        .with_test_injectors(true)
        .with_policy(ControlPlanePolicy::Enabled);
    let gateway = ControlPlaneGateway::start(config)?;
    let handle = gateway.register_window(WindowSummary {
        id: 1,
        title: "Headless Main".to_owned(),
        is_main: true,
        is_focused: true,
        width: width.max(1),
        height: height.max(1),
    });

    let mut runtime = AppRuntime::new(app, Vec2::new(width.max(1) as f32, height.max(1) as f32));
    let _ = runtime.tick(1.0 / 60.0);
    let _ = runtime.frame(0.0);

    let mut ext = extension;
    let mut shot = screenshot;

    loop {
        if let Some(ref flag) = stop_signal {
            if flag.load(Ordering::Relaxed) {
                break;
            }
        }
        let mut step_repro = Vec::new();
        handle.drain(
            &mut runtime,
            1,
            ext.as_mut(),
            shot.as_mut(),
            Some(&mut step_repro),
        );
        gateway.record_repro_steps(step_repro);
        if !handle.has_active_gesture() {
            let _ = runtime.tick(1.0 / 60.0);
            let _ = runtime.frame(0.0);
        }
        if runtime
            .drain_window_commands()
            .iter()
            .any(|cmd| matches!(cmd, crate::WindowCommand::Close))
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(16));
    }

    Ok(())
}
