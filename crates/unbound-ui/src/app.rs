//! 开箱即用的桌面应用宿主（`UnboundApp` + `run_app`）。
//!
//! 封装了外部桌面应用最容易出错的全部基础设施：
//! - 默认启用无边框自绘标题栏（`decorations: false` + `TitleBarWidget` + 拖拽/双击最大化/三键控制）；
//! - 自动初始化 Vulkan 1.3 设备、表面、交换链、`AtlasSet`（R8/RGBA8 字形图集）与 `ThemeSet::default_set()`；
//! - 内置 `FramePacer` 静止零渲染节流，仅在界面脏、尺寸变化或后台通过 `WakeHandle` 唤醒时绘制；
//! - 窗口关闭时自动 `wait_idle()` 并按逆序安全销毁全部 GPU 资源。

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use raw_window_handle::HasDisplayHandle;
use unbound_gpu::atlas::AtlasSet;
use unbound_gpu::surface::{AcquireOutcome, PresentOutcome};
use unbound_gpu::swapchain::PresentConfig;
use unbound_gpu::{Camera, Gpu, GpuConfig, PassLayer, Renderer, SceneUpload, Surface, Swapchain};
use unbound_math::{Rect, Vec2};
use unbound_platform::backend::{Flow, PlatformApp, PlatformWindow};
use unbound_platform::window::{
    ButtonState, MouseButton, PlatformEvent, PlatformState, WindowConfig,
};
use unbound_platform::{Extent, NativeWindow};
use unbound_theme::{ThemeKind, ThemeLut, ThemeSet};
use unbound_widgets::title_bar_widget::{emit_title_bar_widget_with_shaper, TitleBarWidgetDesc};
use unbound_widgets::{ControlState, PointerPhase};

use crate::canvas::UiCanvas;
use crate::text::TextSystem;

/// 交换链图像获取超时时间（1 秒）。
const ACQUIRE_TIMEOUT_NS: u64 = 1_000_000_000;
/// 自绘标题栏默认逻辑高度（与 WinUI 3 TitleBar 对齐）。
pub const DEFAULT_TITLE_BAR_HEIGHT: f32 = 36.0;
const TITLE_BAR_BTN_WIDTH: f32 = 30.0;
const TITLE_BAR_BTN_GAP: f32 = 4.0;
const TITLE_BAR_PADDING: f32 = 4.0;

/// 线程安全的窗口唤醒句柄，供后台工作线程在数据变化时唤醒静止的 UI 事件循环。
type WakerFn = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Default)]
pub struct WakeHandle {
    inner: Arc<Mutex<Option<WakerFn>>>,
}

impl std::fmt::Debug for WakeHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WakeHandle").finish_non_exhaustive()
    }
}

impl WakeHandle {
    /// 创建一个尚未绑定事件循环的唤醒句柄。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn set(&self, waker: Arc<dyn Fn() + Send + Sync>) {
        if let Ok(mut guard) = self.inner.lock() {
            *guard = Some(waker);
        }
    }

    /// 从任意线程唤醒窗口事件循环并调度重绘。
    pub fn wake(&self) {
        if let Ok(guard) = self.inner.lock() {
            if let Some(waker) = guard.as_ref() {
                waker();
            }
        }
    }
}

/// 面向外部桌面应用的高层工作区、垂直标签栏与命名工作空间开关配置。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkspaceConfig {
    /// 是否启用内置工作区容器（默认 `false`，保持既有单视图应用零改动兼容）。
    pub enabled: bool,
    /// 是否默认启用左侧垂直标签栏（默认 `false`）。
    pub vertical_tabs: bool,
    /// 垂直标签栏初始是否固定展开（默认 `true`）。
    pub vertical_strip_pinned: bool,
    /// 是否启用命名工作空间切换与管理浮层（默认 `true`）。
    pub workspace_spaces: bool,
    /// 是否启用单窗格标题栏与标签栏壳层融合（默认 `true`）。
    pub shell_fusion: bool,
}

impl Default for WorkspaceConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            vertical_tabs: false,
            vertical_strip_pinned: true,
            workspace_spaces: true,
            shell_fusion: true,
        }
    }
}

/// 窗口启动配置。
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub min_width: u32,
    pub min_height: u32,
    pub initial_theme: ThemeKind,
    /// 是否启用框架默认无边框自绘标题栏（默认开启 `true`）。
    pub custom_title_bar: bool,
    /// 工作区、垂直标签栏与命名工作空间开关配置（默认保持单视图向后兼容）。
    pub workspace: WorkspaceConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            title: String::from("Unbound UI App"),
            width: 1120,
            height: 720,
            min_width: 640,
            min_height: 420,
            initial_theme: ThemeKind::Dark,
            custom_title_bar: true,
            workspace: WorkspaceConfig::default(),
        }
    }
}

impl AppConfig {
    /// 配置工作区、垂直标签栏与命名工作空间开关。
    #[must_use]
    pub const fn with_workspace(mut self, workspace: WorkspaceConfig) -> Self {
        self.workspace = workspace;
        self
    }

    /// 便捷开关左侧垂直标签栏（同步启用工作区容器）。
    #[must_use]
    pub const fn with_vertical_tabs(mut self, vertical_tabs: bool) -> Self {
        self.workspace.enabled = true;
        self.workspace.vertical_tabs = vertical_tabs;
        self
    }

    /// 便捷开关命名工作空间切换浮层。
    #[must_use]
    pub const fn with_workspace_spaces(mut self, enabled: bool) -> Self {
        self.workspace.workspace_spaces = enabled;
        self
    }
}

/// 传递给业务应用的只读/交互上下文。
#[derive(Debug)]
pub struct AppContext {
    viewport: Rect,
    cursor: Vec2,
    scale: f32,
    theme: ThemeKind,
    title_bar_height: f32,
    dirty: bool,
    theme_dirty: bool,
    wake: WakeHandle,
}

impl AppContext {
    /// 整个窗口的逻辑像素矩形。
    #[must_use]
    pub const fn viewport(&self) -> Rect {
        self.viewport
    }

    /// 扣除自绘标题栏之后的内容区逻辑像素矩形。
    #[must_use]
    pub fn content_rect(&self) -> Rect {
        Rect::new(
            0.0,
            self.title_bar_height,
            self.viewport.size.x,
            (self.viewport.size.y - self.title_bar_height).max(0.0),
        )
    }

    /// 当前指针逻辑像素坐标。
    #[must_use]
    pub const fn cursor(&self) -> Vec2 {
        self.cursor
    }

    /// 当前 OS DPI 缩放因子。
    #[must_use]
    pub const fn scale(&self) -> f32 {
        self.scale
    }

    /// 当前主题类型（Dark / Light / HighContrast）。
    #[must_use]
    pub const fn theme(&self) -> ThemeKind {
        self.theme
    }

    /// 切换目标主题并触发重绘。
    pub fn set_theme(&mut self, theme: ThemeKind) {
        if self.theme != theme {
            self.theme = theme;
            self.theme_dirty = true;
            self.dirty = true;
        }
    }

    /// 在暗色与浅色主题间切换。
    pub fn toggle_theme(&mut self) {
        let next = match self.theme {
            ThemeKind::Dark => ThemeKind::Light,
            ThemeKind::Light | ThemeKind::HighContrast => ThemeKind::Dark,
        };
        self.set_theme(next);
    }

    /// 标记界面需要重绘。
    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    /// 获取可传入后台线程的窗口唤醒句柄。
    #[must_use]
    pub fn wake_handle(&self) -> WakeHandle {
        self.wake.clone()
    }
}

/// 外部桌面应用只需实现的极简回调契约。
pub trait UnboundApp {
    /// 窗口标题文本。
    fn title(&self) -> &str;

    /// 标题栏右侧/副标题文本。
    fn subtitle(&self) -> &str {
        ""
    }

    /// 窗口创建后注入跨线程唤醒句柄（可用于启动后台拉取线程）。
    fn attach_wakeup(&mut self, _wake: WakeHandle) {}

    /// 绘制当前内容区（标题栏由框架自动绘制与处理交互）。
    fn draw(&mut self, ctx: &AppContext, canvas: &mut UiCanvas<'_>);

    /// 响应内容区内的鼠标左键点击事件（坐标已按逻辑像素对齐）。
    fn on_click(&mut self, _ctx: &mut AppContext, _x: f32, _y: f32) {}

    /// 每次唤醒且准备绘制前的状态同步钩子（应保持非阻塞！）。
    fn poll_updates(&mut self, _ctx: &mut AppContext) {}
}

/// 自绘标题栏三键的几何计算（与 `TitleBarWidget` 严格一致）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TitleBarRegions {
    pub bar: Rect,
    pub min_btn: Rect,
    pub max_btn: Rect,
    pub close_btn: Rect,
}

impl TitleBarRegions {
    /// 计算逻辑宽度 `width` 下的标题栏及三键矩形。
    #[must_use]
    pub fn compute(width: f32, height: f32) -> Self {
        let bar = Rect::new(0.0, 0.0, width, height);
        let btn_h = (height - TITLE_BAR_PADDING * 2.0).max(16.0);
        let btn_y = TITLE_BAR_PADDING;
        let right_edge = width - TITLE_BAR_PADDING;
        let close_btn = Rect::new(
            right_edge - TITLE_BAR_BTN_WIDTH,
            btn_y,
            TITLE_BAR_BTN_WIDTH,
            btn_h,
        );
        let max_btn = Rect::new(
            close_btn.origin.x - TITLE_BAR_BTN_GAP - TITLE_BAR_BTN_WIDTH,
            btn_y,
            TITLE_BAR_BTN_WIDTH,
            btn_h,
        );
        let min_btn = Rect::new(
            max_btn.origin.x - TITLE_BAR_BTN_GAP - TITLE_BAR_BTN_WIDTH,
            btn_y,
            TITLE_BAR_BTN_WIDTH,
            btn_h,
        );
        Self {
            bar,
            min_btn,
            max_btn,
            close_btn,
        }
    }
}

/// 标题栏命中动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleBarHit {
    Minimize,
    ToggleMaximize,
    Close,
    Drag,
}

/// 判定逻辑坐标 `(x, y)` 命中的标题栏区域。
#[must_use]
pub fn hit_test_title_bar(regions: TitleBarRegions, x: f32, y: f32) -> Option<TitleBarHit> {
    if !contains(regions.bar, x, y) {
        return None;
    }
    if contains(regions.close_btn, x, y) {
        Some(TitleBarHit::Close)
    } else if contains(regions.max_btn, x, y) {
        Some(TitleBarHit::ToggleMaximize)
    } else if contains(regions.min_btn, x, y) {
        Some(TitleBarHit::Minimize)
    } else {
        Some(TitleBarHit::Drag)
    }
}

fn contains(r: Rect, x: f32, y: f32) -> bool {
    x >= r.origin.x && x <= r.origin.x + r.size.x && y >= r.origin.y && y <= r.origin.y + r.size.y
}

struct GpuResources {
    renderer: Option<Renderer>,
    swapchain: Option<Swapchain>,
    surface: Option<Surface>,
    atlases: Option<Arc<AtlasSet>>,
    present: PresentConfig,
}

impl Drop for GpuResources {
    fn drop(&mut self) {
        if let Some(renderer) = self.renderer.take() {
            renderer.gpu.wait_idle();
            drop(self.atlases.take());
            if let Some(swapchain) = self.swapchain.take() {
                swapchain.destroy(&renderer.gpu);
            }
            if let Some(surface) = self.surface.take() {
                surface.destroy(&renderer.gpu);
            }
            renderer.destroy();
        }
    }
}

struct RunnerHost<A: UnboundApp> {
    app: A,
    ctx: AppContext,
    custom_title_bar: bool,
    theme_set: ThemeSet,
    text: TextSystem,
    gpu: Option<GpuResources>,
    init_error: Arc<Mutex<Option<String>>>,
    scene_generation: u64,
    swapchain_dirty: bool,
    last_title_press: Option<(Instant, Vec2)>,
}

impl<A: UnboundApp> RunnerHost<A> {
    fn record_error(&self, msg: String) {
        if let Ok(mut guard) = self.init_error.lock() {
            *guard = Some(msg);
        }
    }

    fn upload_pending_glyphs(&mut self) {
        let updates = self.text.take_updates();
        if updates.is_empty() {
            return;
        }
        let Some(gpu_res) = &self.gpu else {
            self.text.restore_updates(updates);
            return;
        };
        let (Some(atlases), Some(renderer)) = (&gpu_res.atlases, &gpu_res.renderer) else {
            self.text.restore_updates(updates);
            return;
        };
        let uploads = TextSystem::to_gpu_uploads(&updates);
        if let Err(err) = atlases.upload_batch(&renderer.gpu, &uploads) {
            eprintln!("warning: failed to upload glyph atlas batch: {err}");
            self.text.restore_updates(updates);
        }
    }
}

impl<A: UnboundApp> PlatformApp for RunnerHost<A> {
    fn attach_waker(&mut self, waker: Arc<dyn Fn() + Send + Sync>) {
        self.ctx.wake.set(waker);
        self.app.attach_wakeup(self.ctx.wake.clone());
    }

    fn resumed(&mut self, state: &mut PlatformState, window: &NativeWindow) {
        if self.gpu.is_some() {
            return;
        }

        let instance_extensions = window
            .display_handle()
            .map(|handle| {
                unbound_gpu::surface_extensions::required_instance_extensions(handle.as_raw())
            })
            .map(|exts| exts.into_iter().map(str::to_owned).collect())
            .unwrap_or_else(|_| vec![String::from("VK_KHR_surface")]);

        let gpu_config = GpuConfig {
            instance_extensions,
            device_extensions: vec![
                String::from("VK_KHR_swapchain"),
                String::from("VK_EXT_swapchain_maintenance1"),
                String::from("VK_KHR_present_wait"),
            ],
            ..Default::default()
        };

        let gpu = match Gpu::new(gpu_config) {
            Ok(gpu) => Arc::new(gpu),
            Err(err) => {
                let msg = format!(
                    "failed to initialize Vulkan device: {err}\n{}",
                    err.diagnostic_report()
                );
                eprintln!("{msg}");
                self.record_error(msg);
                window.request_close();
                return;
            }
        };

        let surface = match window.create_vulkan_surface(&gpu) {
            Ok(surface) => surface,
            Err(err) => {
                let msg = format!(
                    "failed to create Vulkan surface: {err}\n{}",
                    err.diagnostic_report()
                );
                eprintln!("{msg}");
                if let Ok(owned) = Arc::try_unwrap(gpu) {
                    owned.destroy();
                }
                self.record_error(msg);
                window.request_close();
                return;
            }
        };

        let size = window.inner_size();
        let (width, height) = (size.width.max(1), size.height.max(1));
        self.ctx.scale = (window.scale_factor() as f32).max(0.5);
        self.ctx.viewport = Rect::new(
            0.0,
            0.0,
            width as f32 / self.ctx.scale,
            height as f32 / self.ctx.scale,
        );
        self.ctx.dirty = true;

        let present = PresentConfig::from_capabilities(&gpu.enabled_device_extensions, false);
        let swapchain = match Swapchain::new(&gpu, &surface, width, height, &present) {
            Ok(sc) => sc,
            Err(err) => {
                let msg = format!(
                    "failed to create swapchain ({width}x{height}): {err}\n{}",
                    err.diagnostic_report()
                );
                eprintln!("{msg}");
                surface.destroy(&gpu);
                if let Ok(owned) = Arc::try_unwrap(gpu) {
                    owned.destroy();
                }
                self.record_error(msg);
                window.request_close();
                return;
            }
        };

        let mut renderer = match Renderer::new_shared(Arc::clone(&gpu), width, height) {
            Ok(r) => r,
            Err(err) => {
                let msg = format!(
                    "failed to create renderer ({width}x{height}): {err}\n{}",
                    err.diagnostic_report()
                );
                eprintln!("{msg}");
                swapchain.destroy(&gpu);
                surface.destroy(&gpu);
                if let Ok(owned) = Arc::try_unwrap(gpu) {
                    owned.destroy();
                }
                self.record_error(msg);
                window.request_close();
                return;
            }
        };

        let atlases = match AtlasSet::new(&renderer.gpu, 64) {
            Ok(a) => Arc::new(a),
            Err(err) => {
                let msg = format!("failed to create glyph atlases: {err}");
                eprintln!("{msg}");
                swapchain.destroy(&renderer.gpu);
                surface.destroy(&renderer.gpu);
                renderer.destroy();
                self.record_error(msg);
                window.request_close();
                return;
            }
        };

        if let Err(err) = renderer.install_atlases(Arc::clone(&atlases)) {
            let msg = format!("failed to bind glyph atlases: {err}");
            eprintln!("{msg}");
            drop(atlases);
            swapchain.destroy(&renderer.gpu);
            surface.destroy(&renderer.gpu);
            renderer.destroy();
            self.record_error(msg);
            window.request_close();
            return;
        }

        let lut = ThemeLut::from_palette(self.theme_set.palette(self.ctx.theme));
        if let Err(err) = renderer.write_theme_lut(&lut) {
            eprintln!("warning: failed to write initial theme LUT: {err}");
        }
        self.ctx.theme_dirty = false;

        state.set_present_extensions(&gpu.enabled_device_extensions);
        state.pacer.request_immediate(Instant::now());

        self.gpu = Some(GpuResources {
            renderer: Some(renderer),
            swapchain: Some(swapchain),
            surface: Some(surface),
            atlases: Some(atlases),
            present,
        });
        window.request_redraw();
    }

    fn event(
        &mut self,
        state: &mut PlatformState,
        window: &NativeWindow,
        event: PlatformEvent,
    ) -> Flow {
        match event {
            PlatformEvent::CloseRequested => Flow::Exit,
            PlatformEvent::Resized(extent) | PlatformEvent::RecreateSwapchain(extent) => {
                if extent.width > 0 && extent.height > 0 {
                    self.ctx.viewport = Rect::new(
                        0.0,
                        0.0,
                        extent.width as f32 / self.ctx.scale,
                        extent.height as f32 / self.ctx.scale,
                    );
                    self.swapchain_dirty = true;
                    self.ctx.dirty = true;
                    state.pacer.request_immediate(Instant::now());
                    window.request_redraw();
                }
                Flow::Continue
            }
            PlatformEvent::ScaleFactorChanged(factor) => {
                self.ctx.scale = (factor as f32).max(0.5);
                let size = window.inner_size();
                if size.width > 0 && size.height > 0 {
                    self.ctx.viewport = Rect::new(
                        0.0,
                        0.0,
                        size.width as f32 / self.ctx.scale,
                        size.height as f32 / self.ctx.scale,
                    );
                    self.ctx.dirty = true;
                    state.pacer.request_immediate(Instant::now());
                    window.request_redraw();
                }
                Flow::Continue
            }
            PlatformEvent::CursorMoved { x, y } => {
                self.ctx.cursor = Vec2::new(x as f32, y as f32);
                Flow::Continue
            }
            PlatformEvent::MouseInput {
                state: ButtonState::Pressed,
                button: MouseButton::Left,
            } => {
                let pos = self.ctx.cursor;
                if self.custom_title_bar {
                    let regions = TitleBarRegions::compute(
                        self.ctx.viewport.size.x,
                        self.ctx.title_bar_height,
                    );
                    if let Some(hit) = hit_test_title_bar(regions, pos.x, pos.y) {
                        match hit {
                            TitleBarHit::Close => return Flow::Exit,
                            TitleBarHit::Minimize => {
                                window.set_minimized(true);
                                return Flow::Continue;
                            }
                            TitleBarHit::ToggleMaximize => {
                                window.set_maximized(!window.is_maximized());
                                self.ctx.dirty = true;
                                state.pacer.request_immediate(Instant::now());
                                window.request_redraw();
                                return Flow::Continue;
                            }
                            TitleBarHit::Drag => {
                                let now = Instant::now();
                                let is_double =
                                    self.last_title_press.is_some_and(|(prev_t, prev_p)| {
                                        now.duration_since(prev_t) <= Duration::from_millis(400)
                                            && (pos - prev_p).length() <= 6.0
                                    });
                                if is_double {
                                    self.last_title_press = None;
                                    window.set_maximized(!window.is_maximized());
                                    self.ctx.dirty = true;
                                    state.pacer.request_immediate(Instant::now());
                                    window.request_redraw();
                                } else {
                                    self.last_title_press = Some((now, pos));
                                    let _ = window.drag_window();
                                }
                                return Flow::Continue;
                            }
                        }
                    }
                }

                self.app.on_click(&mut self.ctx, pos.x, pos.y);
                if self.ctx.dirty {
                    state.pacer.request_immediate(Instant::now());
                    window.request_redraw();
                }
                Flow::Continue
            }
            _ => Flow::Continue,
        }
    }

    fn frame(&mut self, state: &mut PlatformState, window: &NativeWindow) -> Flow {
        if let Ok(guard) = self.init_error.lock() {
            if guard.is_some() {
                return Flow::Exit;
            }
        }

        // 让应用同步检查后台线程推送的脏状态（非阻塞）
        self.app.poll_updates(&mut self.ctx);

        let now = Instant::now();
        // 静止零功耗核心门控：若无脏数据、无交换链重建且节拍器未请求帧，立即返回不占 CPU/GPU
        if !self.ctx.dirty && !self.swapchain_dirty && !state.pacer.should_render(now) {
            return Flow::Continue;
        }

        // 先处理 swapchain 重建与主题更新
        {
            let Some(gpu_res) = self.gpu.as_mut() else {
                return Flow::Continue;
            };
            let (Some(renderer), Some(swapchain), Some(surface)) = (
                gpu_res.renderer.as_mut(),
                gpu_res.swapchain.as_mut(),
                gpu_res.surface.as_ref(),
            ) else {
                return Flow::Continue;
            };

            if self.swapchain_dirty {
                let size = window.inner_size();
                if size.width == 0 || size.height == 0 {
                    return Flow::Continue;
                }
                if let Err(err) = swapchain.recreate(
                    &renderer.gpu,
                    surface,
                    size.width,
                    size.height,
                    &gpu_res.present,
                ) {
                    eprintln!("warning: failed to recreate swapchain: {err}");
                    return Flow::Continue;
                }
                self.swapchain_dirty = false;
            }

            if self.ctx.theme_dirty {
                let lut = ThemeLut::from_palette(self.theme_set.palette(self.ctx.theme));
                if let Err(err) = renderer.write_theme_lut(&lut) {
                    eprintln!("warning: failed to write theme LUT: {err}");
                }
                self.ctx.theme_dirty = false;
            }
        }

        // 在借用 GPU 之前构建本帧场景并光栅化所需字形
        let scale = self.ctx.scale;
        let mut canvas = UiCanvas::new(&mut self.text, scale);
        self.app.draw(&self.ctx, &mut canvas);

        if self.custom_title_bar {
            let regions =
                TitleBarRegions::compute(self.ctx.viewport.size.x, self.ctx.title_bar_height);
            let title_desc =
                TitleBarWidgetDesc::new(regions.bar, self.app.title(), self.app.subtitle())
                    .with_z(1000.0);
            let cursor = self.ctx.cursor;
            let bar_hovered = contains(regions.bar, cursor.x, cursor.y);
            let bar_state = ControlState {
                phase: if bar_hovered {
                    PointerPhase::Hovered
                } else {
                    PointerPhase::Idle
                },
                ..ControlState::default()
            };
            let output =
                emit_title_bar_widget_with_shaper(1, &title_desc, bar_state, |text, pos, size| {
                    canvas.text_system_mut().shape_line(text, pos, size, scale)
                });
            canvas.widget(output);
        }

        let primitives = canvas.primitives;
        let transforms = canvas.transforms;
        let clips = canvas.clips;
        let payloads = canvas.payloads;

        // 批量上传新光栅化的字形到 GPU AtlasSet
        self.upload_pending_glyphs();
        self.scene_generation = self.scene_generation.wrapping_add(1).max(1);
        self.ctx.dirty = false;

        let Some(gpu_res) = self.gpu.as_mut() else {
            return Flow::Continue;
        };
        let (Some(renderer), Some(swapchain)) =
            (gpu_res.renderer.as_mut(), gpu_res.swapchain.as_mut())
        else {
            return Flow::Continue;
        };

        let (width, height) = swapchain.extent();
        if width == 0 || height == 0 {
            return Flow::Continue;
        }

        if let Err(err) = renderer.wait_for_previous_frame() {
            eprintln!("warning: wait_for_previous_frame failed: {err}");
            return Flow::Continue;
        }

        let image = match swapchain.acquire_outcome(ACQUIRE_TIMEOUT_NS) {
            Ok(AcquireOutcome::Ready { image, suboptimal }) => {
                if suboptimal {
                    self.swapchain_dirty = true;
                }
                image
            }
            Ok(AcquireOutcome::OutOfDate) => {
                self.swapchain_dirty = true;
                state.resize.mark_out_of_date(Extent::new(width, height));
                return Flow::Continue;
            }
            Err(err) => {
                eprintln!("warning: acquire_outcome failed: {err}");
                return Flow::Continue;
            }
        };

        let upload = SceneUpload {
            primitives: &primitives,
            transforms: &transforms,
            clips: &clips,
            payloads: &payloads,
            generation: self.scene_generation,
            camera: Camera::ui((width as f32, height as f32), scale),
            key_prefix: (PassLayer::Ui as u64) << 56,
            dirty_ranges: &[],
            aux_changed: true,
            backdrops: &[],
            canvas_camera: None,
            canvas_primitive_count: 0,
        };

        if let Err(err) = renderer.render_into_swapchain(&upload, &image, width, height) {
            eprintln!("warning: render_into_swapchain failed: {err}");
            return Flow::Continue;
        }

        match swapchain.present_outcome(&renderer.gpu, image.index, image.render_finished) {
            Ok(PresentOutcome::Optimal) => {}
            Ok(PresentOutcome::Recreate) => {
                self.swapchain_dirty = true;
                state.resize.mark_out_of_date(Extent::new(width, height));
            }
            Err(err) => {
                eprintln!("warning: present_outcome failed: {err}");
            }
        }
        state.pacer.on_present(Instant::now());
        Flow::Continue
    }
}

/// 启动并运行桌面应用事件循环直至窗口关闭。
pub fn run_app<A: UnboundApp>(config: AppConfig, app: A) -> Result<(), String> {
    let win_cfg = WindowConfig {
        title: config.title,
        width: config.width,
        height: config.height,
        resizable: true,
        decorations: !config.custom_title_bar,
        min_width: config.min_width,
        min_height: config.min_height,
        visible: true,
        ..Default::default()
    };

    let window =
        PlatformWindow::new(&win_cfg).map_err(|err| format!("failed to open window: {err}"))?;

    let title_bar_height = if config.custom_title_bar {
        DEFAULT_TITLE_BAR_HEIGHT
    } else {
        0.0
    };
    let init_error = Arc::new(Mutex::new(None));
    let host = RunnerHost {
        app,
        ctx: AppContext {
            viewport: Rect::new(0.0, 0.0, config.width as f32, config.height as f32),
            cursor: Vec2::ZERO,
            scale: 1.0,
            theme: config.initial_theme,
            title_bar_height,
            dirty: true,
            theme_dirty: true,
            wake: WakeHandle::new(),
        },
        custom_title_bar: config.custom_title_bar,
        theme_set: ThemeSet::default_set(),
        text: TextSystem::new(),
        gpu: None,
        init_error: Arc::clone(&init_error),
        scene_generation: 0,
        swapchain_dirty: false,
        last_title_press: None,
    };

    window
        .run(host)
        .map_err(|err| format!("window event loop error: {err}"))?;

    if let Ok(mut guard) = init_error.lock() {
        if let Some(err) = guard.take() {
            return Err(err);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_app_config_uses_custom_title_bar_and_hit_tests_caption_buttons() {
        let cfg = AppConfig::default();
        assert!(cfg.custom_title_bar);

        let regions = TitleBarRegions::compute(1120.0, DEFAULT_TITLE_BAR_HEIGHT);
        assert_eq!(
            hit_test_title_bar(regions, regions.close_btn.origin.x + 5.0, 12.0),
            Some(TitleBarHit::Close)
        );
        assert_eq!(
            hit_test_title_bar(regions, regions.max_btn.origin.x + 5.0, 12.0),
            Some(TitleBarHit::ToggleMaximize)
        );
        assert_eq!(
            hit_test_title_bar(regions, regions.min_btn.origin.x + 5.0, 12.0),
            Some(TitleBarHit::Minimize)
        );
        assert_eq!(
            hit_test_title_bar(regions, 120.0, 12.0),
            Some(TitleBarHit::Drag)
        );
        assert_eq!(hit_test_title_bar(regions, 120.0, 120.0), None);
    }
}
