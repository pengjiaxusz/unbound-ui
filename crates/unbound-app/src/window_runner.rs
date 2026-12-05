//! 窗口化应用宿主与运行器，将 [`AppRuntime`] 适配至 [`PlatformApp`]。

use std::sync::Arc;
use std::time::Instant;

use crate::theme_driver::{ThemeTransitionDriver, make_theme_snapshot_key};
use rustc_hash::{FxHashMap, FxHashSet};
use unbound_asset::{
    AssetId, AtlasPageId, BC7_ATLAS_PAGE_SIZE, CompressedTexturePayload,
    decode_bc7_to_rgba8_fallback,
};
use unbound_gpu::atlas::AtlasSet;
use unbound_gpu::data::PassLayer;
use unbound_gpu::debug::{RecoveryPolicy, is_device_lost, recover_with};
use unbound_gpu::device::{Gpu, GpuConfig};
use unbound_gpu::surface::{AcquireOutcome, Surface, Swapchain};
use unbound_gpu::swapchain::{CompositeAlphaMode, PresentConfig};
use unbound_gpu::{Camera, ManagedExternalTextureDesc, Renderer, SceneUpload};
use unbound_input::PointerButton;
use unbound_math::Vec2;
use unbound_platform::backend::{Flow, PlatformApp, PlatformWindow};
use unbound_platform::win32_frame::{FrameHitMetrics, WindowBackdropMaterial};
use unbound_platform::window::{
    ButtonState, ImeEvent, Modifiers, MouseButton, PlatformError, PlatformEvent, PlatformKey,
    PlatformState, ScreenRect, SurfaceAlpha, WindowConfig, WindowPosition,
};
use unbound_platform::{
    FloatingLiveSync, NativeWindow, OutboundFileDragOutcome, PopupHostRegistry, PopupWindowConfig,
    WindowId, WindowLaunchToken, begin_outbound_file_drag,
};
use unbound_theme::ThemeSet;
use unbound_widgets::ContextKey;
use unbound_widgets::context_menu::ContextMenuState;

use crate::appearance::{AppearanceCaps, AppearanceDiff, WindowAppearance};
use crate::control_plane::{
    ControlBridgeHandle, ControlPlaneConfig, ControlPlaneGateway, ExtensionCallback, WindowSummary,
};
use crate::tray_menu_host::{TrayCustomMenuHost, TrayCustomMenuPresentResult, TrayMenuRenderFrame};
use crate::{
    AppKey, AppRuntime, Application, Bc7GpuOp, ExternalTextureHandle, ExternalTextureOp, ImeUpdate,
    Modifiers as AppModifiers, ThemeKind, TileAtlasOp, VideoSurfaceOp,
};

/// 按表面能力解析交换链合成方式。
///
/// 请求预乘 alpha 但驱动不支持时回退为不透明：宁可窗口不透明，也不能让内容以
/// 未定义的 alpha 语义参与合成。回退只影响观感（原生材质被内容盖住），不会让
/// 窗口变成「透明却没有材质」的空壳。
fn resolve_composite_alpha(
    requested: SurfaceAlpha,
    surface: &Surface,
    gpu: &Gpu,
) -> CompositeAlphaMode {
    match requested {
        SurfaceAlpha::Opaque => CompositeAlphaMode::Opaque,
        SurfaceAlpha::PreMultiplied => {
            if surface.supports_premultiplied_alpha(gpu).unwrap_or(false) {
                CompositeAlphaMode::PreMultiplied
            } else {
                CompositeAlphaMode::Opaque
            }
        }
    }
}

/// 将平台后端唤醒闭包适配为运行时 [`crate::AppWaker`] 的桥接器。
struct SignalWaker(Arc<dyn Fn() + Send + Sync>);
impl core::fmt::Debug for SignalWaker {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("SignalWaker")
    }
}

impl crate::AppWaker for SignalWaker {
    fn wake(&self) {
        (self.0)();
    }
}

/// 将平台按键翻译为运行时的 [`AppKey`] 词汇表。
fn translate_app_key(key: &PlatformKey) -> AppKey {
    match key {
        PlatformKey::Named(name) => match name.as_str() {
            "Tab" => AppKey::Tab,
            "Escape" => AppKey::Escape,
            "Enter" => AppKey::Enter,
            "Backspace" => AppKey::Backspace,
            "Delete" => AppKey::Delete,
            "ArrowLeft" => AppKey::Left,
            "ArrowRight" => AppKey::Right,
            "ArrowUp" => AppKey::Up,
            "ArrowDown" => AppKey::Down,
            "Home" => AppKey::Home,
            "End" => AppKey::End,
            "PageUp" => AppKey::PageUp,
            "PageDown" => AppKey::PageDown,
            "Insert" => AppKey::Insert,
            "ContextMenu" => AppKey::ContextMenu,
            "CapsLock" => AppKey::CapsLock,
            "Copy" => AppKey::Copy,
            "Cut" => AppKey::Cut,
            "Paste" => AppKey::Paste,
            "Undo" => AppKey::Undo,
            "Redo" => AppKey::Redo,
            " " | "Space" => AppKey::Space,
            other => match other.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()) {
                Some(number) if other.len() > 1 && (1..=24).contains(&number) => AppKey::F(number),
                _ => other
                    .chars()
                    .next()
                    .map_or(AppKey::Character('\0'), AppKey::Character),
            },
        },
        PlatformKey::Character(text) => text
            .chars()
            .next()
            .map_or(AppKey::Character('\0'), AppKey::Character),
        PlatformKey::Other(_) => AppKey::Character('\0'),
    }
}

/// 将平台鼠标按键映射为运行时的 [`PointerButton`]。
fn translate_pointer_button(button: MouseButton) -> Option<PointerButton> {
    match button {
        MouseButton::Left => Some(PointerButton::Left),
        MouseButton::Right => Some(PointerButton::Right),
        MouseButton::Middle => Some(PointerButton::Middle),
        MouseButton::Back | MouseButton::Other(1) => Some(PointerButton::Back),
        MouseButton::Forward | MouseButton::Other(2) => Some(PointerButton::Forward),
        MouseButton::Other(_) => None,
    }
}

fn translate_modifiers(m: Modifiers) -> AppModifiers {
    AppModifiers {
        shift: m.shift,
        ctrl: m.control,
        alt: m.alt,
        meta: m.meta,
    }
}

/// 派生窗口呈现所需的实例扩展。
///
/// 平台相关的一半（Windows 上是 `VK_KHR_win32_surface`，X11 上是
/// `VK_KHR_xcb_surface` …）只能从窗口的*显示*句柄取得：缺少它时
/// `vkCreateWin32SurfaceKHR` 会是无法解析的函数指针；缺少 `VK_KHR_surface`
/// 则使 `VK_KHR_swapchain` 成为非法设备扩展
/// （`VUID-vkCreateDevice-ppEnabledExtensionNames-01387`）。若把这一对硬编码，
/// 运行器将只能在 Windows 工作，因此改为派生，与 `apps/showcase` 保持一致。
fn window_instance_extensions(window: &NativeWindow) -> Result<Vec<String>, String> {
    use raw_window_handle::HasDisplayHandle;

    let handle = window
        .display_handle()
        .map_err(|error| format!("window has no native display handle: {error}"))?;
    Ok(
        unbound_gpu::surface_extensions::required_instance_extensions(handle.as_raw())
            .into_iter()
            .map(str::to_owned)
            .collect(),
    )
}

/// 每帧开始时执行的宿主钩子；在 UI 线程上拿到运行时的可变引用。
type FrameHook<A> = Box<dyn FnMut(&mut AppRuntime<A>) + Send>;

/// 3D 视口自定义渲染通道工厂（用于在首次建窗与 GPU 设备恢复后重新注册通道）。
pub type ViewportPassFactory =
    Box<dyn Fn() -> Box<dyn unbound_gpu::CustomViewportPass> + Send + Sync>;

/// 判断当前运行时是否存在处于聚焦状态的文本输入控件或文本输入作用域。
pub(crate) fn is_text_input_focused<A: Application>(runtime: &AppRuntime<A>) -> bool {
    if runtime.key_context.as_deref() == Some("TextInput") {
        return true;
    }
    let Some(focused_key) = runtime.focus.focused().or(runtime.ctx.focused) else {
        return false;
    };
    let store = runtime.widget_state.borrow();
    if store
        .get::<unbound_widgets::TextEditState>(focused_key)
        .is_some()
        || store
            .get::<unbound_widgets::TextAreaState>(focused_key)
            .is_some()
        || store
            .get::<unbound_widgets::PasswordBoxState>(focused_key)
            .is_some()
    {
        return true;
    }
    if let Some((_, widget)) = runtime.mounted_widgets.get(&focused_key) {
        let any = widget.as_any();
        if any.is::<unbound_widgets::TextInputDesc>()
            || any.is::<unbound_widgets::TextAreaDesc>()
            || any.is::<unbound_widgets::PasswordBoxDesc>()
        {
            return true;
        }
        if any.is::<unbound_widgets::AddressBarDesc>() {
            return store
                .get::<unbound_widgets::AddressBarState>(focused_key)
                .is_some_and(|st| st.editing || st.search_focused);
        }
        if any.is::<unbound_widgets::NavigationViewDesc>() {
            return store
                .get::<unbound_widgets::NavigationViewState>(focused_key)
                .is_some_and(|st| st.search_focused);
        }
    }
    false
}

/// 将平台按键映射为自绘托盘菜单支持的 [`ContextKey`]。
fn translate_tray_context_key(key: &PlatformKey) -> Option<ContextKey> {
    match key {
        PlatformKey::Named(name) => match name.as_str() {
            "ArrowUp" => Some(ContextKey::Up),
            "ArrowDown" => Some(ContextKey::Down),
            "ArrowLeft" => Some(ContextKey::Left),
            "ArrowRight" => Some(ContextKey::Right),
            "Enter" => Some(ContextKey::Enter),
            "Escape" => Some(ContextKey::Escape),
            _ => None,
        },
        PlatformKey::Character(_) | PlatformKey::Other(_) => None,
    }
}

/// 预热隐藏托盘菜单原生窗的独立 Vulkan 呈现态（共享主窗口 `Gpu`，隐藏态 0 FPS 绝不渲染）。
pub(crate) struct TrayMenuWindowSurface {
    surface: Surface,
    swapchain: Swapchain,
    renderer: Renderer,
    atlases: Arc<AtlasSet>,
    /// 与 `atlases` 严格 1:1 配对的独立字形缓存，绝不与主窗口 `GlyphCache` 混用。
    glyph_cache: unbound_text::GlyphCache,
    atlas_clock: u64,
    scene_generation: u64,
    pub(crate) pointer: Vec2,
    pub(crate) swapchain_dirty: bool,
}

impl TrayMenuWindowSurface {
    pub(crate) fn new(gpu: Arc<Gpu>, window: &NativeWindow) -> Result<Self, String> {
        let size = window.inner_size();
        let (width, height) = (size.width.max(1), size.height.max(1));
        let surface = window
            .create_vulkan_surface(&gpu)
            .map_err(|err| format!("tray menu surface creation failed: {err:?}"))?;
        let composite_alpha = resolve_composite_alpha(SurfaceAlpha::PreMultiplied, &surface, &gpu);
        let present = PresentConfig::from_capabilities(&gpu.enabled_device_extensions, false)
            .with_composite_alpha(composite_alpha);
        let swapchain = match Swapchain::new(&gpu, &surface, width, height, &present) {
            Ok(sc) => sc,
            Err(err) => {
                surface.destroy(&gpu);
                return Err(format!("tray menu swapchain creation failed: {err:?}"));
            }
        };
        let mut renderer = match Renderer::new_shared(Arc::clone(&gpu), width, height) {
            Ok(r) => r,
            Err(err) => {
                swapchain.destroy(&gpu);
                surface.destroy(&gpu);
                return Err(format!("tray menu renderer creation failed: {err:?}"));
            }
        };
        let atlases = match AtlasSet::new(&renderer.gpu, 16) {
            Ok(a) => Arc::new(a),
            Err(err) => {
                swapchain.destroy(&renderer.gpu);
                surface.destroy(&renderer.gpu);
                renderer.destroy();
                return Err(format!("tray menu atlas creation failed: {err:?}"));
            }
        };
        if let Err(err) = renderer.install_atlases(Arc::clone(&atlases)) {
            atlases.free();
            swapchain.destroy(&renderer.gpu);
            surface.destroy(&renderer.gpu);
            renderer.destroy();
            return Err(format!("tray menu atlas install failed: {err:?}"));
        }
        Ok(Self {
            surface,
            swapchain,
            renderer,
            atlases,
            glyph_cache: unbound_text::GlyphCache::new(),
            atlas_clock: 0,
            scene_generation: 0,
            pointer: Vec2::ZERO,
            swapchain_dirty: false,
        })
    }

    pub(crate) fn glyph_cache_and_clock_mut(&mut self) -> (&mut unbound_text::GlyphCache, u64) {
        self.atlas_clock = self.atlas_clock.wrapping_add(1);
        (&mut self.glyph_cache, self.atlas_clock)
    }

    pub(crate) fn render_frame(
        &mut self,
        frame: &TrayMenuRenderFrame,
        theme_lut: &unbound_theme::ThemeLut,
        target_rect: ScreenRect,
    ) -> Result<(), String> {
        let target_w = target_rect.width.max(1);
        let target_h = target_rect.height.max(1);
        if self.swapchain_dirty || self.swapchain.extent() != (target_w, target_h) {
            let composite_alpha = resolve_composite_alpha(
                SurfaceAlpha::PreMultiplied,
                &self.surface,
                &self.renderer.gpu,
            );
            let present = PresentConfig::from_capabilities(
                &self.renderer.gpu.enabled_device_extensions,
                false,
            )
            .with_composite_alpha(composite_alpha);
            self.swapchain
                .recreate(
                    &self.renderer.gpu,
                    &self.surface,
                    target_w,
                    target_h,
                    &present,
                )
                .map_err(|err| format!("tray menu swapchain recreate failed: {err:?}"))?;
            let (actual_w, actual_h) = self.swapchain.extent();
            let _ = self.renderer.ensure_depth_size(actual_w, actual_h);
            self.swapchain_dirty = false;
        }

        let _ = self.renderer.write_theme_lut(theme_lut);
        if !frame.atlas_uploads.is_empty() {
            self.atlases
                .upload_batch(&self.renderer.gpu, &frame.atlas_uploads)
                .map_err(|err| format!("tray menu atlas upload failed: {err:?}"))?;
        }
        self.renderer
            .wait_for_previous_frame()
            .map_err(|err| format!("tray menu wait_for_previous_frame failed: {err:?}"))?;

        match self.swapchain.acquire_outcome(500_000_000) {
            Ok(AcquireOutcome::Ready { image, suboptimal }) => {
                if suboptimal {
                    self.swapchain_dirty = true;
                }
                self.scene_generation = self.scene_generation.wrapping_add(1).max(1);
                let (actual_w, actual_h) = self.swapchain.extent();
                let camera = Camera::ui((actual_w as f32, actual_h as f32), frame.scale_factor);
                let scene = SceneUpload {
                    primitives: &frame.primitives,
                    transforms: &[],
                    clips: &[],
                    payloads: &frame.payloads,
                    generation: self.scene_generation,
                    camera,
                    key_prefix: (PassLayer::Ui as u64) << 56,
                    dirty_ranges: &[],
                    aux_changed: true,
                    backdrops: &[],
                    canvas_camera: None,
                    canvas_primitive_count: 0,
                };
                self.renderer.set_clear_alpha(0.0);
                if let Err(err) = self
                    .renderer
                    .render_into_swapchain(&scene, &image, actual_w, actual_h)
                {
                    self.swapchain_dirty = true;
                    return Err(format!("tray menu render failed: {err:?}"));
                }
                match self.swapchain.present_outcome(
                    &self.renderer.gpu,
                    image.index,
                    image.render_finished,
                ) {
                    Ok(unbound_gpu::surface::PresentOutcome::Optimal) => Ok(()),
                    Ok(unbound_gpu::surface::PresentOutcome::Recreate) => {
                        self.swapchain_dirty = true;
                        Ok(())
                    }
                    Err(err) => {
                        self.swapchain_dirty = true;
                        Err(format!("tray menu present failed: {err:?}"))
                    }
                }
            }
            Ok(AcquireOutcome::OutOfDate) => {
                self.swapchain_dirty = true;
                Err("tray menu swapchain out of date".to_owned())
            }
            Err(err) => Err(format!("tray menu acquire failed: {err:?}")),
        }
    }

    pub(crate) fn destroy(self) {
        self.renderer.gpu.wait_idle();
        self.swapchain.destroy(&self.renderer.gpu);
        self.surface.destroy(&self.renderer.gpu);
        self.atlases.free();
        self.renderer.destroy();
    }
}

/// 驱动 [`AppRuntime`] 的通用窗口化宿主适配器。
pub struct WindowedRunner<A: Application> {
    runtime: AppRuntime<A>,
    renderer: Option<Renderer>,
    surface: Option<Surface>,
    swapchain: Option<Swapchain>,
    atlases: Option<Arc<AtlasSet>>,
    pointer: Vec2,
    modifiers: Modifiers,
    last_frame: Instant,
    swapchain_dirty: bool,
    committed_request: (u32, u32),
    app_icon: crate::icon::AppIcon,
    applied_icon_dark: Option<bool>,
    /// 请求的表面合成方式；每条交换链创建时按表面能力解析一次。
    ///
    /// 它必须与 `WindowConfig` 一致并贯穿整个窗口生命周期：交换链一旦按不透明
    /// 合成建出来，原生后景的内容层就再也透不出来，只能靠重建窗口纠正。
    surface_alpha: SurfaceAlpha,
    scene_generation: u64,
    /// 上一帧是否已执行场景构建但未能送达 GPU（例如交换链过期或获取图像失败）。
    ///
    /// 运行时每次构建都会推进 diff 基准；若上一帧被丢弃，下一帧必须推进代次并执行全量上传。
    frame_dropped: bool,
    /// 当前窗口的系统物理显示 DPI 缩放比（`window.scale_factor()`）。
    os_scale: f32,
    frame_metrics: Option<Arc<FrameHitMetrics>>,
    /// 框架级统一主题过渡驱动器（ADR 0034）。
    theme_driver: ThemeTransitionDriver,
    /// 原生窗口句柄创建完成后的可选宿主回调（例如供下游渲染工具注册主窗口 HWND）。
    on_hwnd_created: Option<Box<dyn FnMut(isize) + Send>>,
    /// 每帧开始时的可选宿主回调，拿到运行时的可变引用。
    ///
    /// 这条钩子存在只有一个理由：**Agent 能力必须住在 UI 线程上**。
    /// 界面状态不离开 UI 线程，跨线程的只有纯值请求与回执——这样
    /// Agent 操作界面时既不抢真实鼠标，也不会把渲染栈的线程约束
    /// 传染给业务代码。
    on_frame: Option<FrameHook<A>>,
    /// 窗口外观意图账本。
    appearance: WindowAppearance,
    /// 已上传至当前渲染器的外部纹理句柄映射：`handle -> (slot, width, height, srgb)`。
    external_gpu_slots: FxHashMap<
        ExternalTextureHandle,
        (
            u32,
            u32,
            u32,
            bool,
            unbound_gpu::ExternalTextureFilter,
            unbound_gpu::TextureAddressMode,
        ),
    >,
    /// 外部纹理与视频表面零拷贝 GPU 高斯模糊槽位复用跟踪器。
    blur_tracker: unbound_gpu::TextureBlurSlotTracker,
    /// 非 BC7 硬件降级路径下的 RGBA8 图集页缓冲：`page_id -> (bindless_slot, rgba_canvas)`。
    bc7_fallback_pages: FxHashMap<AtlasPageId, (u32, Vec<u8>)>,
    /// 非 BC7 硬件降级路径下的独立大图外部槽映射：`asset_id -> bindless_slot`。
    bc7_fallback_standalone: FxHashMap<AssetId, u32>,
    /// 主窗口平台 ID（用于与原生弹出窗区分，避免弹出窗覆写或销毁主窗口渲染资源）。
    primary_window_id: Option<WindowId>,
    /// 主窗口客户区左上角在屏幕坐标系中的物理像素原点。
    main_screen_origin: (i32, i32),
    /// Outer frame bounds of the primary window in physical screen coordinates.
    outer_bounds: ScreenRect,
    /// 主窗口在非最大化普通状态下的外框矩形。
    normal_bounds: Option<ScreenRect>,
    /// 已创建的原生弹出窗 `WindowId -> popup_id` 映射。
    native_popup_windows: FxHashMap<WindowId, u64>,
    /// 越界原生弹出窗状态注册表。
    popup_host: PopupHostRegistry,
    /// 待平台后端在事件循环安全点同步的越界弹出窗请求队列。
    pending_popup_syncs: Vec<(u64, PopupWindowConfig)>,
    /// 待平台后端显式关闭的越界弹出窗 ID 队列。
    pending_popup_closes: Vec<u64>,
    /// 上一帧是否处于最小化/遮挡暂停态，用于在恢复可见后强制刷新首帧。
    was_suspended: bool,
    /// 零窗后台常驻与托盘休眠状态机（跟踪可见性与 `HideToTray` 恢复意图）。
    residency: crate::WindowResidencyState,
    /// 隐藏态复显保护：从隐藏态恢复可见时先渲染并提交一帧新画面，再显式显示与按需激活窗口。
    deferred_reveal: crate::DeferredRevealState,
    /// 已注册的 3D 视口自定义渲染通道工厂集合（建窗初始化与设备恢复后自动重注册）。
    viewport_pass_factories: Vec<ViewportPassFactory>,
    /// 缓存最近一次同步到原生窗口的 IME 允许状态，仅在变化时下发平台调用。
    ime_allowed: Option<bool>,
    /// 控制面网关配置。
    control_config: ControlPlaneConfig,
    /// 原生托管的控制面网关实例（按安全策略按需启用）。
    control_gateway: Option<ControlPlaneGateway>,
    /// 主窗口控制面接收句柄（每帧由 UI 线程自动排空）。
    control_handle: Option<ControlBridgeHandle>,
    /// 宿主自定义 `app.*` 扩展处理器。
    control_extension: Option<ExtensionCallback<A>>,
    /// 主窗口标题快照。
    control_title: String,
    /// 自绘 Fluent 托盘上下文菜单宿主状态机。
    tray_menu_host: TrayCustomMenuHost,
    /// 预热隐藏托盘菜单原生窗的独立 Vulkan 呈现态（隐藏态 0 FPS 绝不渲染）。
    tray_menu_surface: Option<TrayMenuWindowSurface>,
    /// 待本轮事件泵末尾同步到预热托盘菜单原生窗的定位与显隐指令。
    pending_tray_menu_sync: Option<(WindowId, FloatingLiveSync)>,
    /// GPU 恢复销毁旧托盘表面后待关闭的旧预热窗口标识。
    pending_tray_menu_close: Option<WindowId>,
    /// 托盘菜单窗是否需要重新渲染一帧（仅在首次打开、视觉变化或系统重绘时置位并在渲染后清零）。
    tray_menu_dirty: bool,
    /// 预热托盘菜单窗当前是否已完成显示与前置焦点切换。
    tray_menu_shown: bool,
    /// 最近一次同步到预热托盘菜单窗的物理弹窗矩形，用于去重定位与尺寸下发。
    tray_menu_last_rect: Option<ScreenRect>,
    /// Chrome 风格独立原生 DevTools 窗口表面（仅在 `Undocked` 模式按需创建）。
    devtools_window: Option<crate::devtools_window::DevToolsWindowSurface>,
    /// 是否已向平台循环提交独立 DevTools 窗口创建请求、等待 `window_created` 回调。
    devtools_window_pending: bool,
    /// 待本轮事件泵末尾由平台关闭销毁的独立 DevTools 原生窗口 ID。
    pending_devtools_close: Option<WindowId>,
    /// 单窗 GPU 设备丢失恢复熔断器（ADR-0069）。
    gpu_recovery_breaker: crate::crash::GpuRecoveryBreaker,
}

impl<A: Application> WindowedRunner<A> {
    /// 为 `app` 创建新的窗口运行器。
    pub fn new(app: A, config: &WindowConfig) -> Self {
        Self::with_tray_backend(app, config, unbound_platform::default_tray_backend())
    }

    /// 使用指定托管托盘后端为 `app` 创建窗口运行器（便于无头测试在 `init` 前注入 `MockTrayBackend`）。
    pub fn with_tray_backend(
        app: A,
        config: &WindowConfig,
        tray_backend: Arc<dyn unbound_platform::TrayBackend>,
    ) -> Self {
        let (w, h) = (config.width.max(1), config.height.max(1));
        let viewport = Vec2::new(w as f32, h as f32);
        let initial_outer_bounds = match config.position {
            WindowPosition::Physical { x, y } | WindowPosition::Logical { x, y } => {
                ScreenRect::new(x, y, w, h)
            }
            _ => ScreenRect::new(0, 0, w, h),
        };
        let mut runtime = AppRuntime::with_tray_backend(app, viewport, tray_backend);
        runtime.set_window_outer_bounds(initial_outer_bounds);
        runtime.set_backdrop(config.backdrop);
        runtime.set_clipboard(Box::new(unbound_platform::SystemClipboard::new()));
        let ctx = runtime.context();
        let theme_driver = ThemeTransitionDriver::new(
            ThemeSet::for_product_with_system_accent(
                ctx.preset,
                ctx.accent,
                ctx.resolved_system_accent(),
            ),
            ctx.theme,
        );

        // 根据 ADR 0014 与建窗契约：建窗计算 surface_alpha 时，只有当配置中显式意图开启原生后景
        // （config.backdrop 存在且非 WindowBackdropMaterial::None）时，才强制覆盖为 PreMultiplied；
        // 当意图关闭（None 或 Some(WindowBackdropMaterial::None)）时，严格保持 config.surface_alpha（默认 Opaque），
        // 保证改造前后逐字节一致，不破坏原有不透明交换链。
        let surface_alpha = match config.backdrop {
            Some(material) if material != WindowBackdropMaterial::None => {
                SurfaceAlpha::PreMultiplied
            }
            _ => config.surface_alpha,
        };

        Self {
            runtime,
            theme_driver,
            on_hwnd_created: None,
            on_frame: None,
            renderer: None,
            surface: None,
            swapchain: None,
            atlases: None,
            pointer: Vec2::ZERO,
            modifiers: Modifiers::default(),
            last_frame: Instant::now(),
            swapchain_dirty: false,
            committed_request: (w, h),
            app_icon: crate::icon::AppIcon::framework_default(),
            applied_icon_dark: None,
            surface_alpha,
            scene_generation: 0,
            frame_dropped: false,
            os_scale: 1.0,
            frame_metrics: None,
            appearance: WindowAppearance::new(),
            external_gpu_slots: FxHashMap::default(),
            blur_tracker: unbound_gpu::TextureBlurSlotTracker::new(),
            bc7_fallback_pages: FxHashMap::default(),
            bc7_fallback_standalone: FxHashMap::default(),
            primary_window_id: None,
            main_screen_origin: (initial_outer_bounds.x, initial_outer_bounds.y),
            outer_bounds: initial_outer_bounds,
            normal_bounds: Some(initial_outer_bounds),
            native_popup_windows: FxHashMap::default(),
            popup_host: PopupHostRegistry::new(),
            pending_popup_syncs: Vec::new(),
            pending_popup_closes: Vec::new(),
            was_suspended: false,
            residency: {
                let mut residency = crate::WindowResidencyState::new();
                residency.set_visible(config.visible);
                residency
            },
            deferred_reveal: crate::DeferredRevealState::new(),
            viewport_pass_factories: Vec::new(),
            ime_allowed: None,
            control_config: ControlPlaneConfig::default(),
            control_gateway: None,
            control_handle: None,
            control_extension: None,
            control_title: config.title.clone(),
            tray_menu_host: TrayCustomMenuHost::new(),
            tray_menu_surface: None,
            pending_tray_menu_sync: None,
            pending_tray_menu_close: None,
            tray_menu_dirty: false,
            tray_menu_shown: false,
            tray_menu_last_rect: None,
            devtools_window: None,
            devtools_window_pending: false,
            pending_devtools_close: None,
            gpu_recovery_breaker: crate::crash::GpuRecoveryBreaker::default(),
        }
    }

    /// 注册原生窗口句柄（Win32 `HWND`）就绪时的回调函数。
    #[must_use]
    pub fn with_hwnd_callback(mut self, callback: impl FnMut(isize) + Send + 'static) -> Self {
        self.on_hwnd_created = Some(Box::new(callback));
        self
    }

    /// 注册每帧回调，回调拿到运行时的可变引用。
    ///
    /// 回调在每帧的**最前面**执行——此时上一帧的场景已经提交，
    /// 本帧尚未构建。Agent 能力在这里排空跨线程请求：动作会走完整的
    /// 事件管线（合成输入 → 归约 → 重建），语义树与像素随之更新。
    #[must_use]
    pub fn with_frame_callback(
        mut self,
        callback: impl FnMut(&mut AppRuntime<A>) + Send + 'static,
    ) -> Self {
        self.on_frame = Some(Box::new(callback));
        self
    }

    /// 覆盖控制面网关启动配置（如显式策略或测试隔离目录）。
    #[must_use]
    pub fn with_control_plane_config(mut self, config: ControlPlaneConfig) -> Self {
        self.control_config = config;
        self
    }

    /// 注册宿主自定义 `app.*` 控制面扩展处理器。
    #[must_use]
    pub fn with_control_extension(
        mut self,
        handler: impl FnMut(
            &mut AppRuntime<A>,
            &str,
            serde_json::Value,
        ) -> Result<serde_json::Value, String>
        + Send
        + 'static,
    ) -> Self {
        self.control_extension = Some(Box::new(handler));
        self
    }

    fn ensure_control_gateway_started(&mut self, waker: Option<Arc<dyn Fn() + Send + Sync>>) {
        if self.control_gateway.is_none() {
            if let Ok(Some(gw)) = ControlPlaneGateway::start_if_enabled(self.control_config.clone())
            {
                let (w, h) = self.committed_request;
                let handle = gw.register_window(WindowSummary {
                    id: 1,
                    title: self.control_title.clone(),
                    is_main: true,
                    is_focused: true,
                    width: w,
                    height: h,
                });
                self.control_handle = Some(handle);
                self.control_gateway = Some(gw);
            }
        }
        if let (Some(gw), Some(w)) = (&self.control_gateway, waker) {
            gw.set_waker(w);
        }
    }

    /// 访问底层应用运行时。
    #[must_use]
    pub fn runtime(&self) -> &AppRuntime<A> {
        &self.runtime
    }

    /// 可变访问底层应用运行时。
    pub fn runtime_mut(&mut self) -> &mut AppRuntime<A> {
        &mut self.runtime
    }

    /// 设置当前窗口活跃的 2D 画布世界相机（供 `PassLayer::Canvas` 渲染通道使用）。
    pub fn set_canvas_camera(&mut self, camera: Option<crate::CanvasCamera2D>) {
        self.runtime.set_canvas_camera(camera);
    }

    /// 读取当前窗口活跃的 2D 画布世界相机配置。
    #[must_use]
    pub const fn canvas_camera(&self) -> Option<crate::CanvasCamera2D> {
        self.runtime.canvas_camera()
    }

    /// 返回当前窗口的零窗后台常驻状态快照。
    #[must_use]
    pub const fn residency(&self) -> crate::WindowResidencyState {
        self.residency
    }

    /// Returns the primary window outer top-left position in physical screen coordinates.
    #[must_use]
    pub const fn outer_position(&self) -> (i32, i32) {
        (self.outer_bounds.x, self.outer_bounds.y)
    }

    /// Returns the primary window outer bounds in physical screen coordinates.
    #[must_use]
    pub const fn outer_bounds(&self) -> ScreenRect {
        self.outer_bounds
    }

    /// 返回主窗口非最大化普通状态下的外框矩形。
    #[must_use]
    pub const fn normal_bounds(&self) -> Option<ScreenRect> {
        self.normal_bounds
    }

    /// Updates the cached physical outer bounds and synchronizes them to `AppRuntime` and `AppContext`.
    pub fn set_outer_bounds(&mut self, bounds: ScreenRect) {
        self.outer_bounds = bounds;
        self.main_screen_origin = (bounds.x, bounds.y);
        let id = self.primary_window_id.unwrap_or(WindowId(0));
        self.runtime
            .set_window_screen_origin(self.main_screen_origin, id);
        self.runtime.set_window_outer_bounds(bounds);
        self.sync_geometry_snapshot_to_runtime();
    }

    /// Returns physical screen geometry snapshots for all windows hosted by this runner.
    #[must_use]
    pub fn all_window_geometries(&self) -> Vec<crate::WindowGeometry> {
        let id = self.primary_window_id.unwrap_or(WindowId(0));
        vec![crate::WindowGeometry {
            id,
            role: unbound_platform::WindowRole::Standard,
            outer_position: (self.outer_bounds.x, self.outer_bounds.y),
            outer_bounds: self.outer_bounds,
            client_origin: self.main_screen_origin,
            effective_scale: self.runtime.context().effective_scale(),
            visible: self.residency.is_visible(),
            click_through: false,
        }]
    }

    /// Hit-tests the primary window in physical screen coordinates.
    #[must_use]
    pub fn window_at_screen_pos(&self, screen_x: i32, screen_y: i32) -> Option<WindowId> {
        self.all_window_geometries()
            .into_iter()
            .find(|geom| {
                geom.visible && !geom.click_through && geom.contains_screen_pos(screen_x, screen_y)
            })
            .map(|geom| geom.id)
    }

    fn sync_geometry_snapshot_to_runtime(&mut self) {
        let snapshot = Arc::new(self.all_window_geometries());
        self.runtime.set_all_window_geometries(snapshot);
    }

    fn sync_live_window_geometry(&mut self, window: &NativeWindow) {
        let id = WindowId(window.id().0 as u64);
        self.primary_window_id = Some(id);
        let client_screen = window.client_rect_on_screen();
        let size = window.inner_size();
        let width = client_screen.width.max(size.width).max(1);
        let height = client_screen.height.max(size.height).max(1);
        let (outer_x, outer_y) = window
            .outer_position()
            .unwrap_or((client_screen.x, client_screen.y));
        let maximized = window.is_maximized();
        self.main_screen_origin = (client_screen.x, client_screen.y);
        self.outer_bounds = ScreenRect::new(outer_x, outer_y, width, height);
        if let Some(native_normal) = window.normal_bounds() {
            self.normal_bounds = Some(native_normal);
        } else if !maximized {
            self.normal_bounds = Some(self.outer_bounds);
        }
        self.runtime.context_mut().window_maximized = maximized;
        self.runtime
            .set_window_screen_origin(self.main_screen_origin, id);
        self.runtime.set_window_outer_bounds(self.outer_bounds);
        self.runtime.set_window_normal_bounds(self.normal_bounds);
        self.sync_geometry_snapshot_to_runtime();
    }

    /// 注册 3D 视口自定义渲染通道工厂（首次建窗与 GPU 设备恢复后自动重注册到渲染器）。
    #[must_use]
    pub fn with_viewport_pass_factory(
        mut self,
        factory: impl Fn() -> Box<dyn unbound_gpu::CustomViewportPass> + Send + Sync + 'static,
    ) -> Self {
        self.viewport_pass_factories.push(Box::new(factory));
        self
    }

    /// 在运行期追加 3D 视口自定义渲染通道工厂；若渲染器已就绪则立即注册（首帧渲染完成前保持占位槽位 `None`）。
    pub fn register_viewport_pass_factory(
        &mut self,
        factory: impl Fn() -> Box<dyn unbound_gpu::CustomViewportPass> + Send + Sync + 'static,
    ) {
        let boxed: ViewportPassFactory = Box::new(factory);
        if let Some(renderer) = self.renderer.as_mut() {
            let pass = boxed();
            let viewport_id = pass.viewport_id();
            match renderer.register_viewport_pass(pass) {
                Ok(_slot) => {
                    let committed = renderer.viewport_bindless_slot(viewport_id);
                    self.runtime.commit_viewport_3d_slot(viewport_id, committed);
                }
                Err(error) => {
                    eprintln!(
                        "[unbound-app] Could not register 3D viewport pass {viewport_id:?}: {error:?}"
                    );
                }
            }
        }
        self.viewport_pass_factories.push(boxed);
    }

    /// 将所有已登记的 3D 视口通道工厂重新注册到当前渲染器（首帧离屏渲染完成前不提前暴露槽位）。
    fn register_all_viewport_passes(&mut self) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        for factory in &self.viewport_pass_factories {
            let pass = factory();
            let viewport_id = pass.viewport_id();
            match renderer.register_viewport_pass(pass) {
                Ok(_slot) => {
                    let committed = renderer.viewport_bindless_slot(viewport_id);
                    self.runtime.commit_viewport_3d_slot(viewport_id, committed);
                }
                Err(error) => {
                    eprintln!(
                        "[unbound-app] Could not register 3D viewport pass {viewport_id:?}: {error:?}"
                    );
                }
            }
        }
    }

    /// 同步窗口当前系统 DPI 缩放因子（`os_scale`）。
    fn sync_os_scale(&mut self, window: &NativeWindow) -> f32 {
        let raw = window.scale_factor() as f32;
        if raw.is_finite() && raw > 0.0 {
            self.os_scale = raw.clamp(0.5, 4.0);
        }
        self.os_scale
    }

    /// 让渲染器的 4 KiB 颜色表与运行时主题保持同步。
    ///
    /// `Renderer::new` 只写入 5 个占位 token，其余 token 一律解析为透明黑，
    /// 而 `SURFACE` 清屏为白色。在写入真正的 `ThemeLut` 之前，整窗就是一片
    /// 纯白：图元确实绘制了，但颜色全透明。showcase 自行上传 LUT，通用运行器
    /// 必须为每个示例做同样的事，并在设备重建后重新上传。
    fn sync_theme(&mut self, window: &NativeWindow) {
        let (key, sys_accent, transition_cfg) = {
            let ctx = self.runtime.context();
            let sys_accent = ctx.resolved_system_accent();
            (
                make_theme_snapshot_key(ctx.theme, ctx.preset, ctx.accent, sys_accent),
                sys_accent,
                ctx.theme_transition,
            )
        };
        if self.renderer.is_none() {
            return;
        }
        let outcome =
            self.theme_driver
                .sync_preset(key, sys_accent, transition_cfg, self.renderer.as_mut());
        self.runtime.context_mut().theme_transition_remaining_secs = outcome.remaining_secs;
        if outcome.lut_updated {
            // 切换主题或强调色只改变 4 KiB LUT：既不重排也不重传图元，
            // 过渡期间逐帧请求重绘，收敛后自动停止请求并回落 0% 占用。
            window.request_redraw();
        }
    }

    /// 将外观意图账本同步至窗口与渲染器。
    fn sync_appearance(&mut self, window: &NativeWindow) {
        let caps = AppearanceCaps::new(
            unbound_platform::windows_build(),
            self.runtime.premultiplied_surface(),
            unbound_platform::accent_policy_export_available(),
        );
        // 修订后 ADR 0034：原生后景在 t = 0 即刻同步目标深浅模式，与系统 Mica 渐变同步起跑。
        let theme = self.theme_driver.effective_backdrop_theme();
        self.appearance
            .set_host_clear_alpha(self.runtime.clear_alpha());
        let diff = self
            .appearance
            .set_intent(self.runtime.backdrop_intent(), caps, theme);
        self.apply_appearance_diff(window, diff);
        let is_dark = theme == ThemeKind::Dark;
        if self.applied_icon_dark != Some(is_dark) {
            let icon = self.app_icon.to_window_icon_for_theme(is_dark);
            if !icon.is_empty() {
                let _ = window.set_window_icon(&icon);
            }
            self.applied_icon_dark = Some(is_dark);
        }
    }

    /// 执行外观变更 Diff。
    fn apply_appearance_diff(&mut self, window: &NativeWindow, diff: AppearanceDiff) {
        crate::appearance::apply_appearance_diff_to_window(
            &diff,
            window,
            self.frame_metrics.as_deref(),
        );
        if let Some(clear_alpha) = diff.clear_alpha {
            if let Some(renderer) = &mut self.renderer {
                renderer.set_clear_alpha(clear_alpha);
            }
        }
    }

    /// 判断给定平台窗口是否为原生弹出窗并返回其业务浮层 ID。
    fn resolve_popup_id(&self, window: &NativeWindow) -> Option<u64> {
        if let Some(id) = window.popup_id() {
            return Some(id);
        }
        let win_id = WindowId(window.id().0 as u64);
        self.native_popup_windows
            .get(&win_id)
            .copied()
            .or_else(|| self.popup_host.get_by_window(win_id).map(|e| e.id))
    }

    /// 将原生弹出窗内的局部物理像素指针坐标按屏幕原点偏移换算为主窗口逻辑坐标。
    #[must_use]
    pub fn map_popup_pointer_to_main_logical(
        &self,
        popup_screen_rect: unbound_platform::ScreenRect,
        local_x: f64,
        local_y: f64,
    ) -> Vec2 {
        let effective_scale = self.runtime.context().effective_scale().max(0.01);
        let main_phys_x = local_x as f32 + (popup_screen_rect.x - self.main_screen_origin.0) as f32;
        let main_phys_y = local_y as f32 + (popup_screen_rect.y - self.main_screen_origin.1) as f32;
        Vec2::new(main_phys_x / effective_scale, main_phys_y / effective_scale)
    }

    /// 判断当前帧是否因窗口最小化或遮挡暂停而应跳过构建与交换链提交。
    ///
    /// 从暂停态恢复可见时会自动置位 `frame_dropped` 并失效运行时脏状态，
    /// 确保恢复后的首帧立即产出完整画面且不丢失期间积累的脏状态。
    pub fn should_skip_frame_for_throttle(&mut self, state: &PlatformState) -> bool {
        if state.pacer.is_suspended() {
            self.was_suspended = true;
            return true;
        }
        if self.was_suspended {
            self.was_suspended = false;
            self.frame_dropped = true;
            self.runtime.invalidate();
        }
        false
    }

    /// 处理窗口最小化状态切换；恢复可见时强制全量失效并标记交换链重建，返回是否应立即请求重绘。
    pub(crate) fn apply_minimized_event(
        &mut self,
        state: &mut PlatformState,
        minimized: bool,
    ) -> bool {
        state.pacer.set_minimized(minimized);
        if minimized {
            self.was_suspended = true;
            false
        } else {
            self.was_suspended = false;
            self.frame_dropped = true;
            self.swapchain_dirty = true;
            self.runtime.invalidate();
            state.pacer.request_immediate(Instant::now());
            true
        }
    }

    /// 结合挂起复显状态判断是否应因无可见窗口且无存活托盘而触发防僵尸退出。
    #[must_use]
    pub(crate) fn should_exit_zombie_now(&self) -> bool {
        !self.deferred_reveal.is_pending()
            && self
                .residency
                .should_exit_zombie(self.runtime.has_live_tray())
    }

    /// 若窗口处于隐藏态或已在等待复显，则挂起延迟复显并立即解除节流、标记脏与请求重绘。
    fn arm_deferred_reveal(
        &mut self,
        state: &mut PlatformState,
        window: &NativeWindow,
        activate_foreground: bool,
    ) -> bool {
        if !self
            .deferred_reveal
            .request_show(self.residency.is_visible(), activate_foreground)
        {
            return false;
        }
        let now = Instant::now();
        state.pacer.set_visible(true);
        state.pacer.set_occluded(false);
        state.pacer.set_minimized(false);
        self.was_suspended = false;
        self.frame_dropped = true;
        self.runtime.invalidate();
        state.pacer.request_immediate(now);
        window.request_redraw();
        true
    }

    /// 在新帧成功 `present` 或进入兜底路径时消费挂起复显状态，立刻显示窗口并按需激活到前台。
    fn finish_deferred_reveal(
        &mut self,
        state: &mut PlatformState,
        window: &NativeWindow,
        fallback: bool,
    ) -> Option<crate::DeferredRevealAction> {
        let action = if fallback {
            self.deferred_reveal.fallback_reveal()
        } else {
            self.deferred_reveal.on_frame_presented()
        }?;
        window.set_visible(true);
        if action.activate_foreground {
            window.activate_foreground();
        }
        self.residency.set_visible(true);
        state.visible = true;
        state.occluded = false;
        state.minimized = false;
        state.pacer.set_visible(true);
        state.pacer.set_occluded(false);
        state.pacer.set_minimized(false);
        state.occlusion.set_visible(true);
        Some(action)
    }

    /// 处理窗口可见性切换；恢复可见时强制全量失效并标记交换链重建，返回是否应立即请求重绘。
    pub(crate) fn apply_visibility_changed_event(
        &mut self,
        state: &mut PlatformState,
        visible: bool,
    ) -> bool {
        state.pacer.set_visible(visible);
        self.residency.set_visible(visible);
        if visible {
            let _ = self.deferred_reveal.cancel();
            self.was_suspended = false;
            self.frame_dropped = true;
            self.swapchain_dirty = true;
            self.runtime.invalidate();
            state.pacer.request_immediate(Instant::now());
            true
        } else {
            self.was_suspended = true;
            false
        }
    }

    /// 处理窗口遮挡状态切换；解除遮挡时强制全量失效，返回是否应立即请求重绘。
    pub(crate) fn apply_occluded_event(
        &mut self,
        state: &mut PlatformState,
        occluded: bool,
    ) -> bool {
        state.pacer.set_occluded(occluded);
        let _ = self.runtime.set_window_occluded(occluded);
        if occluded {
            self.was_suspended = true;
            false
        } else {
            self.was_suspended = false;
            self.frame_dropped = true;
            self.runtime.invalidate();
            state.pacer.request_immediate(Instant::now());
            true
        }
    }

    /// 排空应用运行时产生的窗口控制命令并执行平台动作。
    fn drain_runtime_commands(&mut self, state: &mut PlatformState, window: &NativeWindow) -> Flow {
        self.drain_runtime_commands_with_outcome(state, window).0
    }

    /// 排空窗口控制命令并返回 `(flow, explicit_visible)`，便于托盘唤醒路径区分应用是否显式保持隐藏。
    fn drain_runtime_commands_with_outcome(
        &mut self,
        state: &mut PlatformState,
        window: &NativeWindow,
    ) -> (Flow, Option<bool>) {
        let mut outbound_drag = None;
        let mut explicit_visible = None;
        for cmd in self.runtime.drain_window_commands() {
            match cmd {
                crate::WindowCommand::StartDrag => {
                    let _ = window.drag_window();
                }
                crate::WindowCommand::Minimize => {
                    window.set_minimized(true);
                }
                crate::WindowCommand::ToggleMaximize => {
                    window.set_maximized(!window.is_maximized());
                }
                crate::WindowCommand::Close => {
                    self.destroy_vulkan();
                    return (Flow::Exit, explicit_visible);
                }
                crate::WindowCommand::SetThrottlePolicy(policy) => {
                    state.pacer.set_throttle_policy(policy);
                }
                crate::WindowCommand::BeginExternalFileDrag(request) => {
                    outbound_drag = Some(request);
                }
                crate::WindowCommand::SyncNativePopup { id, config } => {
                    if self.popup_host.sync_popup(id, config).is_some() {
                        self.pending_popup_syncs.push((id, config));
                    }
                }
                crate::WindowCommand::CloseNativePopup { id } => {
                    if self.popup_host.close_popup(id).is_some() {
                        self.pending_popup_closes.push(id);
                    }
                }
                crate::WindowCommand::OpenWindow(_) => {
                    eprintln!(
                        "[unbound-app] WindowCommand::OpenWindow requires MultiWindowCoordinator"
                    );
                }
                crate::WindowCommand::CloseWindow(target)
                | crate::WindowCommand::CloseFloatingWindow(target) => {
                    if target == WindowId(window.id().0 as u64) {
                        self.destroy_vulkan();
                        return (Flow::Exit, explicit_visible);
                    }
                }
                crate::WindowCommand::SetImeCursorArea {
                    x,
                    y,
                    width,
                    height,
                } => {
                    window.set_ime_cursor_area(
                        unbound_platform::PhysicalPosition::new(x, y),
                        unbound_platform::PhysicalSize::new(width, height),
                    );
                }
                crate::WindowCommand::SetVisible(visible) => {
                    explicit_visible = Some(visible);
                    if visible {
                        if !self.arm_deferred_reveal(state, window, false) {
                            window.set_visible(true);
                            state.pacer.set_visible(true);
                            self.residency.set_visible(true);
                            self.was_suspended = false;
                            self.frame_dropped = true;
                            self.runtime.invalidate();
                            state.pacer.request_immediate(Instant::now());
                            window.request_redraw();
                        }
                    } else {
                        let _ = self.deferred_reveal.cancel();
                        window.set_visible(false);
                        state.pacer.set_visible(false);
                        self.residency.set_visible(false);
                        self.was_suspended = true;
                    }
                }
                crate::WindowCommand::ActivateForeground => {
                    if !self.deferred_reveal.note_activate_foreground() {
                        window.activate_foreground();
                    }
                }
                crate::WindowCommand::SetOuterPosition { x, y } => {
                    window.set_outer_position(x, y);
                }
                crate::WindowCommand::SetInnerSize { width, height } => {
                    window.set_inner_size(width, height);
                }
                crate::WindowCommand::SetMaximized(maximized) => {
                    window.set_maximized(maximized);
                }
                crate::WindowCommand::SetAlwaysOnTop(topmost) => {
                    let effective = topmost && window.capabilities().supports_topmost;
                    window.set_always_on_top(effective);
                    self.runtime.sync_window_always_on_top(effective);
                }
                crate::WindowCommand::SetWindowRegion(region) => {
                    window.set_window_region(region.as_ref());
                }
                crate::WindowCommand::SetFullscreen(fullscreen) => {
                    window.set_fullscreen(fullscreen);
                    self.runtime.sync_window_fullscreen(window.is_fullscreen());
                }
                crate::WindowCommand::SetWindowFullscreen { id, fullscreen } => {
                    if id == WindowId(window.id().0 as u64) {
                        window.set_fullscreen(fullscreen);
                        self.runtime.sync_window_fullscreen(window.is_fullscreen());
                    }
                }
                crate::WindowCommand::SetTaskbarProgress {
                    completed,
                    total,
                    state: progress_state,
                } => {
                    if let Some(raw_window_handle::RawWindowHandle::Win32(handle)) =
                        unbound_platform::backend::raw_window_handle(window)
                    {
                        unbound_platform::set_taskbar_progress(
                            handle.hwnd.get(),
                            completed,
                            total,
                            progress_state,
                        );
                    }
                }
                crate::WindowCommand::OpenFloatingWindow { .. }
                | crate::WindowCommand::OpenFloatingWindowWithTag { .. } => {
                    eprintln!(
                        "[unbound-app] WindowCommand::OpenFloatingWindow requires MultiWindowCoordinator"
                    );
                }
                crate::WindowCommand::UpdateFloatingPolicy { id, policy } => {
                    if id == WindowId(window.id().0 as u64) {
                        let caps = window.capabilities();
                        let eff = crate::effective_policy(policy, caps);
                        window.set_always_on_top(eff.always_on_top);
                        window.set_click_through(eff.click_through);
                        self.runtime.sync_window_always_on_top(eff.always_on_top);
                    }
                }
                crate::WindowCommand::SetWindowVisibleNoActivate { id, visible } => {
                    if id == WindowId(window.id().0 as u64) {
                        window.set_visible_no_activate(visible);
                    }
                }
                crate::WindowCommand::SetWindowAlwaysOnTop { id, topmost } => {
                    if id == WindowId(window.id().0 as u64) {
                        let caps = window.capabilities();
                        let effective = topmost && caps.supports_topmost;
                        window.set_always_on_top(effective);
                        self.runtime.sync_window_always_on_top(effective);
                    }
                }
                crate::WindowCommand::SetWindowClickThrough { id, click_through } => {
                    if id == WindowId(window.id().0 as u64) {
                        let caps = window.capabilities();
                        window.set_click_through(click_through && caps.supports_click_through);
                    }
                }
                crate::WindowCommand::SetWindowOuterRect { id, rect } => {
                    if id == WindowId(window.id().0 as u64)
                        && window.capabilities().supports_global_positioning
                    {
                        window.set_outer_rect(rect);
                    }
                }
                crate::WindowCommand::SnapFloatingWindow { .. } => {
                    eprintln!(
                        "[unbound-app] WindowCommand::SnapFloatingWindow requires MultiWindowCoordinator"
                    );
                }
                crate::WindowCommand::BeginCrossWindowDrag { .. }
                | crate::WindowCommand::EndCrossWindowDrag { .. }
                | crate::WindowCommand::SyncDragProxyGhost { .. }
                | crate::WindowCommand::CloseDragProxyGhost
                | crate::WindowCommand::SetTargetOuterPosition { .. }
                | crate::WindowCommand::SetTargetVisible { .. }
                | crate::WindowCommand::ActivateTargetWindow { .. } => {
                    eprintln!(
                        "[unbound-app] Cross-window drag commands require MultiWindowCoordinator"
                    );
                }
            }
        }
        if let Some(request) = outbound_drag {
            let _ = self.runtime.cancel_pointer();
            let outcome = match begin_outbound_file_drag(&request) {
                Ok(outcome) => outcome,
                Err(error) => {
                    eprintln!("[unbound-app] Outbound OLE file drag failed: {error:?}");
                    OutboundFileDragOutcome::Cancelled
                }
            };
            let _ = self.runtime.notify_external_file_drag_finished(outcome);
            state.pacer.note_activity(Instant::now());
            window.request_redraw();
        }
        let desired_cursor = crate::cursor_icon_from_kind(self.runtime.cursor());
        if window.current_cursor() != desired_cursor {
            window.set_cursor(desired_cursor);
        }
        (Flow::Continue, explicit_visible)
    }

    /// 排队将自绘托盘菜单弹窗的定位与显隐状态同步至预热原生窗。
    fn queue_tray_menu_sync(&mut self, visible: Option<bool>, outer_rect: Option<ScreenRect>) {
        if let Some(win_id) = self.tray_menu_host.prewarmed_window_id() {
            self.pending_tray_menu_sync = Some((
                win_id,
                FloatingLiveSync {
                    visible,
                    topmost: Some(true),
                    click_through: Some(false),
                    outer_rect,
                    fullscreen: None,
                },
            ));
        }
    }

    /// 隐藏预热托盘菜单窗并同步平台可见性与帧节拍器，确保事件循环彻底回归 0 FPS 休眠。
    fn hide_tray_menu_window(&mut self, state: &mut PlatformState, window: &NativeWindow) {
        window.set_visible(false);
        state.visible = false;
        state.pacer.set_visible(false);
        self.tray_menu_shown = false;
        self.tray_menu_last_rect = None;
        self.tray_menu_dirty = false;
    }

    /// 排空来自托盘后端的自定义上下文菜单请求并按认领协议驱动预热弹窗或 0ms 退回原生菜单。
    fn drain_custom_tray_menu_requests_live(&mut self) {
        let requests = self.runtime.drain_custom_menu_requests();
        if requests.is_empty() {
            return;
        }
        for request in requests {
            let scale_factor = request.anchor.scale_factor;
            let result = {
                let host_rc = self.runtime.tray_host_handle();
                let host = host_rc.borrow();
                let text_engine = self.runtime.text_engine_mut();
                let theme_driver = &self.theme_driver;
                let tray_menu_surface = &mut self.tray_menu_surface;
                // 首帧渲染前移至 `prepare_surface`（`claim_custom_menu` 之前）：
                // 任一交换链/字形/绘制错误立即触发 `reject_custom_menu` 实现 0ms 原生回退。
                self.tray_menu_host.present_request(
                    &host,
                    request,
                    |popup_rect, menu_desc, theme| {
                        let Some(surface) = tray_menu_surface.as_mut() else {
                            return Err("prewarmed tray menu surface not ready".to_owned());
                        };
                        let initial_state = ContextMenuState::new();
                        let (glyph_cache, clock) = surface.glyph_cache_and_clock_mut();
                        let frame = TrayCustomMenuHost::build_render_frame_for(
                            menu_desc,
                            &initial_state,
                            theme,
                            scale_factor,
                            text_engine,
                            glyph_cache,
                            clock,
                        );
                        let (theme_lut, _) = theme_driver.lut_for_tray_theme(theme);
                        surface.render_frame(&frame, &theme_lut, popup_rect)
                    },
                )
            };
            if let TrayCustomMenuPresentResult::PresentedCustom { popup_rect } = result {
                self.tray_menu_dirty = true;
                self.tray_menu_shown = false;
                self.tray_menu_last_rect = None;
                // 先在隐藏态调整外框并唤醒重绘，待 `frame()` 以精确尺寸完成渲染后再显式显示与激活，杜绝首帧拉伸闪烁。
                self.queue_tray_menu_sync(None, Some(popup_rect));
            }
        }
    }

    /// 在预热托盘菜单原生窗的独立交换链上渲染当前活动自绘菜单帧，返回是否处于深色主题。
    fn render_active_tray_menu_surface(&mut self) -> Result<bool, String> {
        let Some(popup_rect) = self.tray_menu_host.active_popup_rect() else {
            return Ok(false);
        };
        let Some(surface) = self.tray_menu_surface.as_mut() else {
            return Err("tray menu surface unavailable".to_owned());
        };
        let text_engine = self.runtime.text_engine_mut();
        let (glyph_cache, clock) = surface.glyph_cache_and_clock_mut();
        let Some(frame) = self
            .tray_menu_host
            .build_render_frame(text_engine, glyph_cache, clock)
        else {
            return Ok(false);
        };
        let (theme_lut, is_dark) = self.theme_driver.lut_for_tray_theme(frame.theme);
        surface.render_frame(&frame, &theme_lut, popup_rect)?;
        Ok(is_dark)
    }

    /// 排空托盘事件、上报心跳，并在零窗休眠态下处理 `HideToTray` 自动唤醒恢复与无托盘防僵尸退出。
    fn drain_tray_and_sync_residency(
        &mut self,
        state: &mut PlatformState,
        window: &NativeWindow,
    ) -> Flow {
        self.drain_custom_tray_menu_requests_live();
        let (tray_dirty, tray_events) = self.runtime.drain_tray_events_with_list();
        self.runtime.report_tray_heartbeats();
        let saw_activated = tray_events
            .iter()
            .any(|ev| matches!(ev, unbound_platform::TrayEvent::Activated { .. }));

        let (flow, explicit_visible) =
            if tray_dirty != crate::DirtyFlags::NONE || !tray_events.is_empty() {
                self.drain_runtime_commands_with_outcome(state, window)
            } else {
                (Flow::Continue, None)
            };
        if flow == Flow::Exit {
            return Flow::Exit;
        }

        if saw_activated
            && explicit_visible != Some(false)
            && !self.deferred_reveal.is_pending()
            && self
                .residency
                .should_restore_on_tray_activate(self.runtime.window_close_policy())
        {
            // 先保持不可见直到新帧完成 present，避免托盘唤醒先闪现隐藏前的旧帧。
            self.residency.set_visible(false);
            let _ = self.arm_deferred_reveal(state, window, true);
        }

        if self.should_exit_zombie_now() {
            self.destroy_vulkan();
            return Flow::Exit;
        }

        Flow::Continue
    }

    /// 无头排空运行时窗口命令（仅处理显隐与关闭），返回 `(should_exit, explicit_visible)`。
    fn drain_runtime_commands_headless(
        &mut self,
        state: &mut PlatformState,
    ) -> (bool, Option<bool>) {
        let mut explicit_visible = None;
        for cmd in self.runtime.drain_window_commands() {
            match cmd {
                crate::WindowCommand::Close
                | crate::WindowCommand::CloseWindow(_)
                | crate::WindowCommand::CloseFloatingWindow(_) => {
                    return (true, explicit_visible);
                }
                crate::WindowCommand::SetVisible(visible) => {
                    state.pacer.set_visible(visible);
                    self.residency.set_visible(visible);
                    explicit_visible = Some(visible);
                    if visible {
                        self.was_suspended = false;
                        self.frame_dropped = true;
                        self.runtime.invalidate();
                    } else {
                        self.was_suspended = true;
                    }
                }
                crate::WindowCommand::SetThrottlePolicy(policy) => {
                    state.pacer.set_throttle_policy(policy);
                }
                _ => {}
            }
        }
        (false, explicit_visible)
    }

    /// 无头模拟处理一次原生关闭请求（供 L2 集成测试验证 `WindowClosePolicy` 与 0 FPS 休眠闭环）。
    ///
    /// 返回 `true` 表示运行器应退出进程，返回 `false` 表示保持存活（已隐藏到托盘或被应用拦截）。
    pub fn handle_close_requested_headless(&mut self, state: &mut PlatformState) -> bool {
        let policy = self.runtime.window_close_policy();
        let visible_count = usize::from(self.residency.is_visible());
        let has_live_tray = self.runtime.has_live_tray();
        match self
            .residency
            .handle_close_request(policy, visible_count, has_live_tray)
        {
            crate::CloseAction::HideToTray => {
                state.pacer.set_visible(false);
                self.was_suspended = true;
                false
            }
            crate::CloseAction::Exit => true,
            crate::CloseAction::DispatchToApp => {
                let _ = self.runtime.request_close();
                let (should_exit, _) = self.drain_runtime_commands_headless(state);
                if should_exit {
                    return true;
                }
                self.residency
                    .should_exit_zombie(self.runtime.has_live_tray())
            }
        }
    }

    /// 无头推进一次托盘事件排空与常驻状态同步（供 L2 集成测试验证托盘唤醒恢复与无托盘防僵尸退出）。
    ///
    /// 返回 `true` 表示运行器应退出进程，返回 `false` 表示继续运行。
    pub fn step_tray_residency_headless(&mut self, state: &mut PlatformState) -> bool {
        let (_, tray_events) = self.runtime.drain_tray_events_with_list();
        self.runtime.report_tray_heartbeats();
        let saw_activated = tray_events
            .iter()
            .any(|ev| matches!(ev, unbound_platform::TrayEvent::Activated { .. }));

        let (should_exit, explicit_visible) = self.drain_runtime_commands_headless(state);
        if should_exit {
            return true;
        }

        if saw_activated
            && explicit_visible != Some(false)
            && self
                .residency
                .should_restore_on_tray_activate(self.runtime.window_close_policy())
        {
            state.pacer.set_visible(true);
            self.was_suspended = false;
            self.frame_dropped = true;
            self.runtime.invalidate();
        }

        self.residency
            .should_exit_zombie(self.runtime.has_live_tray())
    }

    /// 无头推进一次自定义托盘菜单请求排空与认领仲裁（供 L2 集成测试使用）。
    ///
    /// `prepare_ok` 为 `false` 时模拟弹窗/渲染准备失败并验证 0ms 退票回退原生路径。
    pub fn step_custom_tray_menu_headless(
        &mut self,
        prepare_ok: bool,
    ) -> Vec<TrayCustomMenuPresentResult> {
        let requests = self.runtime.drain_custom_menu_requests();
        let mut results = Vec::with_capacity(requests.len());
        let host = self.runtime.tray_host();
        for request in requests {
            let res =
                self.tray_menu_host
                    .present_request(&host, request, |_rect, _desc, _theme| {
                        if prepare_ok {
                            Ok(())
                        } else {
                            Err("headless tray menu surface prepare failed".to_owned())
                        }
                    });
            results.push(res);
        }
        results
    }

    /// 只读访问自绘 Fluent 托盘菜单宿主状态机。
    #[must_use]
    pub const fn tray_menu_host(&self) -> &TrayCustomMenuHost {
        &self.tray_menu_host
    }

    /// 可变访问自绘 Fluent 托盘菜单宿主状态机。
    pub fn tray_menu_host_mut(&mut self) -> &mut TrayCustomMenuHost {
        &mut self.tray_menu_host
    }

    /// 无头测试辅助：向当前打开的自绘托盘菜单派发单次键盘按键。
    pub fn handle_tray_menu_key_headless(
        &mut self,
        key: ContextKey,
    ) -> Option<unbound_platform::TrayMenuId> {
        let host = self.runtime.tray_host();
        self.tray_menu_host.handle_key(&host, key)
    }

    /// 无头测试辅助：向当前打开的自绘托盘菜单派发单次逻辑坐标点击。
    pub fn handle_tray_menu_click_headless(
        &mut self,
        logical_pos: Vec2,
    ) -> Option<unbound_platform::TrayMenuId> {
        let host = self.runtime.tray_host();
        self.tray_menu_host.handle_pointer_click(&host, logical_pos)
    }

    fn process_external_texture_ops(&mut self, ops: Vec<ExternalTextureOp>, window: &NativeWindow) {
        if ops.is_empty() {
            return;
        }
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        let mut needs_redraw = false;
        for op in ops {
            match op {
                ExternalTextureOp::Upload {
                    handle,
                    width,
                    height,
                    srgb,
                    filter,
                    address_mode,
                    rgba,
                } => {
                    let desc = ManagedExternalTextureDesc::new(width, height, srgb)
                        .with_filter(filter)
                        .with_address_mode(address_mode);
                    match renderer.upload_external_rgba8(desc, &rgba) {
                        Ok(slot) => {
                            self.external_gpu_slots
                                .insert(handle, (slot, width, height, srgb, filter, address_mode));
                            self.runtime
                                .asset_hub_mut()
                                .commit_external_texture_slot(handle, Ok(slot));
                            needs_redraw = true;
                        }
                        Err(error) => {
                            eprintln!(
                                "[unbound-app] Could not upload external texture {handle:?} ({width}x{height}): {error:?}"
                            );
                            self.runtime
                                .asset_hub_mut()
                                .commit_external_texture_slot(handle, Err(format!("{error:?}")));
                            needs_redraw = true;
                        }
                    }
                }
                ExternalTextureOp::Update {
                    handle,
                    width,
                    height,
                    rgba,
                } => {
                    let Some((slot, cur_w, cur_h, srgb, filter, address_mode)) =
                        self.external_gpu_slots.get(&handle).copied()
                    else {
                        eprintln!(
                            "[unbound-app] Skipping update for unbound external texture {handle:?}"
                        );
                        continue;
                    };
                    if cur_w == width && cur_h == height {
                        if let Err(error) = renderer.update_external_rgba8(slot, &rgba) {
                            eprintln!(
                                "[unbound-app] Could not update external texture {handle:?} (slot {slot}): {error:?}"
                            );
                            self.runtime
                                .asset_hub_mut()
                                .commit_external_texture_slot(handle, Err(format!("{error:?}")));
                        }
                        needs_redraw = true;
                    } else {
                        if let Some(blur_slot) = self.blur_tracker.remove_source(slot) {
                            let _ = renderer.destroy_external_texture(blur_slot);
                            self.runtime
                                .asset_hub_mut()
                                .commit_blurred_texture_slot(slot, None);
                        }
                        if let Err(error) = renderer.destroy_external_texture(slot) {
                            eprintln!(
                                "[unbound-app] Could not destroy resized external texture {handle:?} (slot {slot}): {error:?}"
                            );
                        }
                        self.external_gpu_slots.remove(&handle);
                        let desc = ManagedExternalTextureDesc::new(width, height, srgb)
                            .with_filter(filter)
                            .with_address_mode(address_mode);
                        match renderer.upload_external_rgba8(desc, &rgba) {
                            Ok(new_slot) => {
                                self.external_gpu_slots.insert(
                                    handle,
                                    (new_slot, width, height, srgb, filter, address_mode),
                                );
                                self.runtime
                                    .asset_hub_mut()
                                    .commit_external_texture_slot(handle, Ok(new_slot));
                            }
                            Err(error) => {
                                eprintln!(
                                    "[unbound-app] Could not re-upload resized external texture {handle:?} ({width}x{height}): {error:?}"
                                );
                                self.runtime.asset_hub_mut().commit_external_texture_slot(
                                    handle,
                                    Err(format!("{error:?}")),
                                );
                            }
                        }
                        needs_redraw = true;
                    }
                }
                ExternalTextureOp::SetSampler {
                    handle,
                    filter,
                    address_mode,
                } => {
                    if let Some(entry) = self.external_gpu_slots.get_mut(&handle) {
                        let slot = entry.0;
                        if let Err(error) =
                            renderer.set_external_texture_sampler(slot, filter, address_mode)
                        {
                            eprintln!(
                                "[unbound-app] Could not update sampler for external texture {handle:?} (slot {slot}): {error:?}"
                            );
                        } else {
                            entry.4 = filter;
                            entry.5 = address_mode;
                            needs_redraw = true;
                        }
                    }
                }
                ExternalTextureOp::Release { handle } => {
                    if let Some((slot, _, _, _, _, _)) = self.external_gpu_slots.remove(&handle) {
                        if let Some(blur_slot) = self.blur_tracker.remove_source(slot) {
                            let _ = renderer.destroy_external_texture(blur_slot);
                            self.runtime
                                .asset_hub_mut()
                                .commit_blurred_texture_slot(slot, None);
                        }
                        if let Err(error) = renderer.destroy_external_texture(slot) {
                            eprintln!(
                                "[unbound-app] Could not destroy external texture {handle:?} (slot {slot}): {error:?}"
                            );
                        }
                    }
                }
            }
        }
        if needs_redraw {
            self.runtime.invalidate();
            window.request_redraw();
        }
    }

    /// 消费本帧视频表面上传、离屏驱逐与主动释放操作，并将分配结果回写至 `AssetHub`。
    fn process_video_surface_ops(&mut self, ops: Vec<VideoSurfaceOp>, window: &NativeWindow) {
        if ops.is_empty() {
            return;
        }
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        let mut needs_redraw = false;
        for op in ops {
            match op {
                VideoSurfaceOp::UploadFrame {
                    handle,
                    frame,
                    target_slot,
                } => match renderer.upload_video_frame(target_slot, &frame) {
                    Ok(result) => {
                        let old_slot = self.runtime.asset_hub_mut().commit_video_surface_slot(
                            handle,
                            result.slot,
                            frame.width,
                            frame.height,
                            frame.format,
                            result.vram_bytes,
                        );
                        if let Some(stale_slot) = old_slot {
                            if let Some(blur_slot) = self.blur_tracker.remove_source(stale_slot) {
                                let _ = renderer.destroy_external_texture(blur_slot);
                                self.runtime
                                    .asset_hub_mut()
                                    .commit_blurred_texture_slot(stale_slot, None);
                            }
                            if let Err(error) = renderer.destroy_video_surface(stale_slot) {
                                eprintln!(
                                    "[unbound-app] Could not destroy previous video surface {handle:?} (slot {stale_slot}): {error:?}"
                                );
                            }
                        }
                        if target_slot != Some(result.slot) {
                            needs_redraw = true;
                        }
                    }
                    Err(error) => {
                        eprintln!(
                            "[unbound-app] Could not upload video frame for {handle:?} ({}x{}): {error:?}",
                            frame.width, frame.height
                        );
                        if let Some(stale_slot) = self
                            .runtime
                            .asset_hub_mut()
                            .mark_video_surface_upload_failed(
                                handle,
                                frame.width,
                                frame.height,
                                frame.format,
                            )
                        {
                            if let Some(blur_slot) = self.blur_tracker.remove_source(stale_slot) {
                                let _ = renderer.destroy_external_texture(blur_slot);
                                self.runtime
                                    .asset_hub_mut()
                                    .commit_blurred_texture_slot(stale_slot, None);
                            }
                            if let Err(destroy_err) = renderer.destroy_video_surface(stale_slot) {
                                eprintln!(
                                    "[unbound-app] Could not destroy failed video surface {handle:?} (slot {stale_slot}): {destroy_err:?}"
                                );
                            }
                        }
                        needs_redraw = true;
                    }
                },
                VideoSurfaceOp::Evict { handle, slot } => {
                    if let Some(blur_slot) = self.blur_tracker.remove_source(slot) {
                        let _ = renderer.destroy_external_texture(blur_slot);
                        self.runtime
                            .asset_hub_mut()
                            .commit_blurred_texture_slot(slot, None);
                    }
                    if let Err(error) = renderer.destroy_video_surface(slot) {
                        eprintln!(
                            "[unbound-app] Could not destroy evicted video surface {handle:?} (slot {slot}): {error:?}"
                        );
                    }
                    needs_redraw = true;
                }
                VideoSurfaceOp::Release { handle, slot } => {
                    if let Some(slot) = slot {
                        if let Some(blur_slot) = self.blur_tracker.remove_source(slot) {
                            let _ = renderer.destroy_external_texture(blur_slot);
                            self.runtime
                                .asset_hub_mut()
                                .commit_blurred_texture_slot(slot, None);
                        }
                        if let Err(error) = renderer.destroy_video_surface(slot) {
                            eprintln!(
                                "[unbound-app] Could not destroy released video surface {handle:?} (slot {slot}): {error:?}"
                            );
                        }
                    }
                }
            }
        }
        if needs_redraw {
            self.runtime.invalidate();
            window.request_redraw();
        }
    }

    /// 同步本帧活跃的 3D 视口离屏渲染目标、暂停未挂载/零尺寸视口，并回写 Bindless 槽位及派发计数。
    /// 执行本帧外部纹理与视频表面的零拷贝 GPU 高斯模糊 Pass 并缓存输出槽位。
    fn process_texture_blurs(
        &mut self,
        requests: &[crate::TextureBlurRequest],
        window: &NativeWindow,
    ) -> bool {
        if requests.is_empty() {
            return false;
        }
        let Some(renderer) = self.renderer.as_mut() else {
            return false;
        };
        let slot_changed = crate::process_texture_blurs(
            renderer,
            &mut self.blur_tracker,
            self.runtime.asset_hub_mut(),
            requests,
        );
        if slot_changed {
            self.runtime.backfill_blurred_texture_slots();
            self.runtime.invalidate();
            window.request_redraw();
        }
        slot_changed
    }

    fn sync_viewports_3d(
        &mut self,
        entries: &[crate::Viewport3DFrameEntry],
        window: &NativeWindow,
    ) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let mut active_ids = std::collections::HashSet::with_capacity(entries.len());
        let mut slot_changed = false;
        let mut awaiting_first_render = false;
        for entry in entries {
            active_ids.insert(entry.viewport_id);
            if let Err(error) = renderer.sync_viewport_layout(
                entry.viewport_id,
                entry.logical_rect,
                entry.render_scale,
                entry.physical_size,
            ) {
                eprintln!(
                    "[unbound-app] Could not sync 3D viewport target {:?}: {error:?}",
                    entry.viewport_id
                );
            }
            let committed = renderer.viewport_bindless_slot(entry.viewport_id);
            if self.runtime.viewport_3d_slot(entry.viewport_id) != committed {
                slot_changed = true;
            }
            if committed.is_none() && entry.physical_size.is_some() {
                awaiting_first_render = true;
            }
            self.runtime
                .commit_viewport_3d_slot(entry.viewport_id, committed);
        }
        // 本帧未挂载或退化为零尺寸的已注册视口需显式暂停，避免继续离屏渲染。
        for id in renderer.viewport_ids() {
            if !active_ids.contains(&id) {
                if let Err(error) =
                    renderer.sync_viewport_layout(id, unbound_math::Rect::ZERO, 1.0, None)
                {
                    eprintln!(
                        "[unbound-app] Could not pause inactive 3D viewport target {id:?}: {error:?}"
                    );
                }
            }
        }
        let dispatches = renderer.take_viewport_pass_dispatches();
        if dispatches > 0 {
            self.runtime.record_viewport_pass_dispatches(dispatches);
        }
        if slot_changed {
            self.runtime.invalidate();
            window.request_redraw();
        } else if awaiting_first_render {
            window.request_redraw();
        }
    }

    fn process_bc7_ops(&mut self, ops: Vec<Bc7GpuOp>, window: &NativeWindow) {
        if ops.is_empty() {
            return;
        }
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        let supports_bc7 = renderer.compressed_texture_capabilities().supports_bc7;
        let mut needs_redraw = false;
        let mut dirty_fallback_pages: FxHashSet<AtlasPageId> = FxHashSet::default();

        for op in ops {
            match op {
                Bc7GpuOp::CreateAtlasPage { page_id } => {
                    if supports_bc7 {
                        match renderer.create_bc7_atlas_page(page_id.0) {
                            Ok(slot) => {
                                self.runtime
                                    .asset_hub_mut()
                                    .commit_bc7_page_slot(page_id, Ok(slot));
                                needs_redraw = true;
                            }
                            Err(error) => {
                                eprintln!(
                                    "[unbound-app] Could not create BC7 atlas page {page_id:?}: {error:?}"
                                );
                                self.runtime
                                    .asset_hub_mut()
                                    .commit_bc7_page_slot(page_id, Err(format!("{error:?}")));
                                needs_redraw = true;
                            }
                        }
                    } else {
                        let page_bytes =
                            (BC7_ATLAS_PAGE_SIZE as usize) * (BC7_ATLAS_PAGE_SIZE as usize) * 4;
                        let canvas = vec![0u8; page_bytes];
                        let desc = ManagedExternalTextureDesc::new(
                            BC7_ATLAS_PAGE_SIZE,
                            BC7_ATLAS_PAGE_SIZE,
                            false,
                        );
                        match renderer.upload_external_rgba8(desc, &canvas) {
                            Ok(slot) => {
                                self.bc7_fallback_pages.insert(page_id, (slot, canvas));
                                self.runtime
                                    .asset_hub_mut()
                                    .commit_bc7_page_slot(page_id, Ok(slot));
                                needs_redraw = true;
                            }
                            Err(error) => {
                                eprintln!(
                                    "[unbound-app] Could not create RGBA8 fallback atlas page {page_id:?}: {error:?}"
                                );
                                self.runtime
                                    .asset_hub_mut()
                                    .commit_bc7_page_slot(page_id, Err(format!("{error:?}")));
                                needs_redraw = true;
                            }
                        }
                    }
                }
                Bc7GpuOp::UploadAtlasRegion {
                    page_id,
                    x,
                    y,
                    width,
                    height,
                    bytes,
                } => {
                    if supports_bc7 {
                        if let Err(error) = renderer
                            .stage_bc7_atlas_subregion(page_id.0, x, y, width, height, &bytes)
                        {
                            eprintln!(
                                "[unbound-app] Could not stage BC7 atlas region on {page_id:?} ({x}, {y}, {width}x{height}): {error:?}"
                            );
                        } else {
                            needs_redraw = true;
                        }
                    } else if let Some((_, canvas)) = self.bc7_fallback_pages.get_mut(&page_id) {
                        match CompressedTexturePayload::bc7_unorm(width, height, bytes) {
                            Ok(payload) => {
                                let rgba = decode_bc7_to_rgba8_fallback(&payload);
                                let page_stride = (BC7_ATLAS_PAGE_SIZE as usize) * 4;
                                let row_bytes = (width as usize) * 4;
                                for row in 0..(height as usize) {
                                    let dst_offset =
                                        ((y as usize) + row) * page_stride + (x as usize) * 4;
                                    let src_offset = row * row_bytes;
                                    if dst_offset + row_bytes <= canvas.len()
                                        && src_offset + row_bytes <= rgba.len()
                                    {
                                        canvas[dst_offset..dst_offset + row_bytes].copy_from_slice(
                                            &rgba[src_offset..src_offset + row_bytes],
                                        );
                                    }
                                }
                                dirty_fallback_pages.insert(page_id);
                            }
                            Err(error) => {
                                eprintln!(
                                    "[unbound-app] Invalid BC7 payload for RGBA8 fallback page {page_id:?}: {error}"
                                );
                            }
                        }
                    }
                }
                Bc7GpuOp::DestroyAtlasPage { page_id } => {
                    if supports_bc7 {
                        if let Err(error) = renderer.destroy_bc7_atlas_page(page_id.0) {
                            eprintln!(
                                "[unbound-app] Could not destroy BC7 atlas page {page_id:?}: {error:?}"
                            );
                        }
                    } else if let Some((slot, _)) = self.bc7_fallback_pages.remove(&page_id) {
                        dirty_fallback_pages.remove(&page_id);
                        if let Err(error) = renderer.destroy_external_texture(slot) {
                            eprintln!(
                                "[unbound-app] Could not destroy RGBA8 fallback atlas page {page_id:?} (slot {slot}): {error:?}"
                            );
                        }
                    }
                }
                Bc7GpuOp::UploadStandalone {
                    asset_id,
                    width,
                    height,
                    bytes,
                } => {
                    if supports_bc7 {
                        match renderer.upload_external_bc7(width, height, &bytes) {
                            Ok(slot) => {
                                self.runtime
                                    .asset_hub_mut()
                                    .commit_bc7_standalone_slot(asset_id, Ok(slot));
                                needs_redraw = true;
                            }
                            Err(error) => {
                                eprintln!(
                                    "[unbound-app] Could not upload standalone BC7 texture {asset_id:?} ({width}x{height}): {error:?}"
                                );
                                self.runtime.asset_hub_mut().commit_bc7_standalone_slot(
                                    asset_id,
                                    Err(format!("{error:?}")),
                                );
                                needs_redraw = true;
                            }
                        }
                    } else {
                        match CompressedTexturePayload::bc7_unorm(width, height, bytes) {
                            Ok(payload) => {
                                let rgba = decode_bc7_to_rgba8_fallback(&payload);
                                let desc = ManagedExternalTextureDesc::new(width, height, false);
                                match renderer.upload_external_rgba8(desc, &rgba) {
                                    Ok(slot) => {
                                        self.bc7_fallback_standalone.insert(asset_id, slot);
                                        self.runtime
                                            .asset_hub_mut()
                                            .commit_bc7_standalone_slot(asset_id, Ok(slot));
                                        needs_redraw = true;
                                    }
                                    Err(error) => {
                                        eprintln!(
                                            "[unbound-app] Could not upload standalone RGBA8 fallback texture {asset_id:?}: {error:?}"
                                        );
                                        self.runtime.asset_hub_mut().commit_bc7_standalone_slot(
                                            asset_id,
                                            Err(format!("{error:?}")),
                                        );
                                        needs_redraw = true;
                                    }
                                }
                            }
                            Err(error) => {
                                eprintln!(
                                    "[unbound-app] Invalid standalone BC7 payload for {asset_id:?}: {error}"
                                );
                                self.runtime
                                    .asset_hub_mut()
                                    .commit_bc7_standalone_slot(asset_id, Err(error.to_string()));
                                needs_redraw = true;
                            }
                        }
                    }
                }
                Bc7GpuOp::DestroyStandalone { asset_id, slot } => {
                    if supports_bc7 {
                        if let Err(error) = renderer.destroy_external_bc7(slot) {
                            eprintln!(
                                "[unbound-app] Could not destroy standalone BC7 texture {asset_id:?} (slot {slot}): {error:?}"
                            );
                        }
                    } else {
                        let target_slot = self
                            .bc7_fallback_standalone
                            .remove(&asset_id)
                            .unwrap_or(slot);
                        if let Err(error) = renderer.destroy_external_texture(target_slot) {
                            eprintln!(
                                "[unbound-app] Could not destroy standalone RGBA8 fallback texture {asset_id:?} (slot {target_slot}): {error:?}"
                            );
                        }
                    }
                }
            }
        }

        for page_id in dirty_fallback_pages {
            if let Some((slot, canvas)) = self.bc7_fallback_pages.get(&page_id) {
                if let Err(error) = renderer.update_external_rgba8(*slot, canvas) {
                    eprintln!(
                        "[unbound-app] Could not update RGBA8 fallback atlas page {page_id:?}: {error:?}"
                    );
                } else {
                    needs_redraw = true;
                }
            }
        }

        if needs_redraw {
            // 常规 BC7 纹理上传仅更新像素内容，按需标记 PAINT 避免无条件触发整树布局重建与命中表刷新。
            self.runtime.invalidate_paint();
            window.request_redraw();
        }
    }

    /// 同步独立 DevTools 窗口生命周期：退出 `Undocked` 或关闭检查器时销毁表面并请求关闭原生窗口。
    fn process_tile_atlas_ops(&mut self, ops: Vec<TileAtlasOp>, window: &NativeWindow) {
        if ops.is_empty() {
            return;
        }
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        let mut needs_redraw = false;

        for op in ops {
            match op {
                TileAtlasOp::CreatePage {
                    page_id,
                    layout,
                    srgb,
                } => match renderer.create_tile_atlas_page(page_id, layout, srgb) {
                    Ok(slot) => {
                        self.runtime
                            .asset_hub_mut()
                            .commit_tile_atlas_page_slot(page_id, Ok(slot));
                        needs_redraw = true;
                    }
                    Err(error) => {
                        eprintln!(
                            "[unbound-app] Could not create tile atlas page {page_id}: {error:?}"
                        );
                        self.runtime
                            .asset_hub_mut()
                            .commit_tile_atlas_page_slot(page_id, Err(format!("{error:?}")));
                        needs_redraw = true;
                    }
                },
                TileAtlasOp::UploadCell {
                    page_id,
                    cell_index,
                    x,
                    y,
                    width,
                    height,
                    rgba,
                } => {
                    if let Err(error) = renderer
                        .stage_tile_atlas_cell(page_id, cell_index, x, y, width, height, rgba)
                    {
                        eprintln!(
                            "[unbound-app] Could not stage tile atlas cell {cell_index} on page {page_id} ({x}, {y}, {width}x{height}): {error:?}"
                        );
                    } else {
                        needs_redraw = true;
                    }
                }
                TileAtlasOp::DestroyPage { page_id } => {
                    if let Err(error) = renderer.destroy_tile_atlas_page(page_id) {
                        eprintln!(
                            "[unbound-app] Could not destroy tile atlas page {page_id}: {error:?}"
                        );
                    }
                }
            }
        }

        if needs_redraw {
            self.runtime.invalidate();
            window.request_redraw();
        }
    }

    fn sync_devtools_window_lifecycle(&mut self) {
        if !self.runtime.devtools_wants_undocked_window() {
            self.devtools_window_pending = false;
            if let Some(surf) = self.devtools_window.take() {
                let wid = surf.window_id();
                surf.destroy();
                self.pending_devtools_close = Some(wid);
            }
        }
    }

    fn destroy_vulkan(&mut self) {
        self.devtools_window_pending = false;
        if let Some(devtools_surface) = self.devtools_window.take() {
            let wid = devtools_surface.window_id();
            devtools_surface.destroy();
            self.pending_devtools_close = Some(wid);
        }
        if let Some(tray_surface) = self.tray_menu_surface.take() {
            tray_surface.destroy();
        }
        self.tray_menu_host.dismiss();
        self.pending_tray_menu_sync = None;
        self.tray_menu_shown = false;
        self.tray_menu_last_rect = None;
        self.tray_menu_dirty = false;
        self.external_gpu_slots.clear();
        self.blur_tracker = unbound_gpu::TextureBlurSlotTracker::new();
        self.bc7_fallback_pages.clear();
        self.bc7_fallback_standalone.clear();
        self.runtime
            .asset_hub_mut()
            .invalidate_all_external_textures();
        self.runtime.asset_hub_mut().invalidate_all_video_surfaces();
        self.runtime.invalidate_all_viewport_3d_slots();
        self.runtime.asset_hub_mut().invalidate_all_bc7_pages();
        self.runtime.asset_hub_mut().invalidate_all_tile_atlas();
        self.runtime.asset_hub_mut().set_bc7_gpu_backed(false);
        self.runtime
            .asset_hub_mut()
            .set_tile_atlas_gpu_backed(false);
        let renderer = self.renderer.take();
        let swapchain = self.swapchain.take();
        let surface = self.surface.take();
        self.atlases = None;
        if let Some(renderer) = renderer {
            // 必须先等待队列空闲，确保在途帧信号量与交换链图像全部退役后再销毁。
            renderer.gpu.wait_idle();
            if let Some(swapchain) = swapchain {
                swapchain.destroy(&renderer.gpu);
            }
            if let Some(surface) = surface {
                surface.destroy(&renderer.gpu);
            }
            renderer.destroy();
        }
    }

    /// 触发单窗 GPU 设备恢复并在达到熔断阈值时上报非 Panic 运行期故障（ADR-0069）。
    fn recover_gpu_or_trip_breaker(&mut self, window: &NativeWindow, detail: &str) -> Flow {
        crate::crash::record_breadcrumb(0, "gpu_recovery", "single_window_device_lost");
        if self.gpu_recovery_breaker.record_failure(Instant::now()) {
            let failures = self.gpu_recovery_breaker.consecutive_failures();
            let _ = crate::crash::report_runtime_fault(
                crate::crash::RuntimeFaultKind::GpuDeviceLostCircuitBreaker {
                    consecutive_failures: failures,
                },
                format!("GPU device lost {failures} consecutive times; halting recovery."),
                detail,
            );
            return Flow::Exit;
        }
        self.recover_gpu(window);
        if self.renderer.is_none() && self.gpu_recovery_breaker.record_failure(Instant::now()) {
            let failures = self.gpu_recovery_breaker.consecutive_failures();
            let _ = crate::crash::report_runtime_fault(
                crate::crash::RuntimeFaultKind::GpuDeviceLostCircuitBreaker {
                    consecutive_failures: failures,
                },
                format!("GPU recovery failed after {failures} attempts."),
                detail,
            );
            return Flow::Exit;
        }
        Flow::Continue
    }

    fn recover_gpu(&mut self, window: &NativeWindow) {
        if let Some(tray_surface) = self.tray_menu_surface.take() {
            tray_surface.destroy();
        }
        if let Some(prewarmed_win) = self.tray_menu_host.prewarmed_window_id() {
            self.pending_tray_menu_close = Some(prewarmed_win);
            let _ = self.tray_menu_host.unbind_prewarmed_window(prewarmed_win);
        } else {
            self.tray_menu_host.dismiss();
        }
        self.pending_tray_menu_sync = None;
        self.tray_menu_shown = false;
        self.tray_menu_last_rect = None;
        self.tray_menu_dirty = false;
        // 所有 Vulkan 对象都没有 `Drop`：过去直接置 `None` 会泄漏全部句柄。
        // 尤其是旧 `VkSurfaceKHR` 仍绑定在 HWND 上，导致第一次重建就报
        // `ERROR_NATIVE_WINDOW_IN_USE_KHR`。必须先销毁子对象，再让持有设备的
        // renderer 拆除设备本身。
        self.external_gpu_slots.clear();
        self.blur_tracker = unbound_gpu::TextureBlurSlotTracker::new();
        self.bc7_fallback_pages.clear();
        self.bc7_fallback_standalone.clear();
        self.runtime
            .asset_hub_mut()
            .invalidate_all_external_textures();
        self.runtime.asset_hub_mut().invalidate_all_video_surfaces();
        self.runtime.invalidate_all_viewport_3d_slots();
        self.runtime.asset_hub_mut().invalidate_all_bc7_pages();
        self.runtime.asset_hub_mut().invalidate_all_tile_atlas();
        self.runtime.asset_hub_mut().set_bc7_gpu_backed(false);
        self.runtime
            .asset_hub_mut()
            .set_tile_atlas_gpu_backed(false);
        let renderer = self.renderer.take();
        let swapchain = self.swapchain.take();
        let surface = self.surface.take();
        self.atlases = None;
        if let Some(renderer) = renderer {
            renderer.gpu.wait_idle();
            if let Some(swapchain) = swapchain {
                swapchain.destroy(&renderer.gpu);
            }
            if let Some(surface) = surface {
                surface.destroy(&renderer.gpu);
            }
            renderer.destroy();
        }

        let instance_extensions = match window_instance_extensions(window) {
            Ok(extensions) => extensions,
            Err(error) => {
                eprintln!("[unbound-app] GPU recovery cannot continue: {error}");
                return;
            }
        };

        let size = window.inner_size();
        let (width, height) = (size.width.max(1), size.height.max(1));
        let policy = RecoveryPolicy::default();
        let requested_alpha = self.surface_alpha;
        let device_config = GpuConfig {
            app_name: "Unbound App (Recovered)".to_string(),
            instance_extensions,
            device_extensions: vec![
                "VK_KHR_swapchain".to_string(),
                "VK_EXT_swapchain_maintenance1".to_string(),
                "VK_KHR_present_mode_fifo_latest_ready".to_string(),
                "VK_EXT_present_mode_fifo_latest_ready".to_string(),
                "VK_KHR_present_wait".to_string(),
                "VK_KHR_dynamic_rendering".to_string(),
                "VK_KHR_synchronization2".to_string(),
            ],
            ..Default::default()
        };

        let recovered = recover_with(policy, || {
            let gpu = Gpu::new(device_config.clone())?;
            let surface = match window.create_vulkan_surface(&gpu) {
                Ok(s) => s,
                Err(err) => {
                    gpu.destroy();
                    return Err(err);
                }
            };
            let composite_alpha = resolve_composite_alpha(requested_alpha, &surface, &gpu);
            let present = PresentConfig::from_capabilities(&gpu.enabled_device_extensions, false)
                .with_composite_alpha(composite_alpha);
            let swapchain = match Swapchain::new(&gpu, &surface, width, height, &present) {
                Ok(sc) => sc,
                Err(err) => {
                    surface.destroy(&gpu);
                    gpu.destroy();
                    return Err(err);
                }
            };
            let mut renderer = match Renderer::new(gpu, width, height) {
                Ok(r) => r,
                Err(err) => {
                    return Err(err);
                }
            };
            let atlases = match AtlasSet::new(&renderer.gpu, 64) {
                Ok(a) => Arc::new(a),
                Err(err) => {
                    swapchain.destroy(&renderer.gpu);
                    surface.destroy(&renderer.gpu);
                    renderer.destroy();
                    return Err(err);
                }
            };
            if let Err(err) = renderer.install_atlases(atlases.clone()) {
                drop(atlases);
                swapchain.destroy(&renderer.gpu);
                surface.destroy(&renderer.gpu);
                renderer.destroy();
                return Err(err);
            }
            let premultiplied = composite_alpha == CompositeAlphaMode::PreMultiplied;
            Ok((renderer, swapchain, surface, atlases, premultiplied))
        });

        match recovered {
            Ok(((renderer, swapchain, surface, atlases, premultiplied), attempts)) => {
                eprintln!("[unbound-app] GPU recovered successfully after {attempts} attempt(s).");
                let video_tier = renderer.video_upload_capabilities().active_tier;
                self.runtime
                    .asset_hub_mut()
                    .set_video_upload_tier(video_tier);
                let bc7_caps = renderer.compressed_texture_capabilities();
                self.runtime.asset_hub_mut().set_bc7_capabilities(bc7_caps);
                self.runtime.asset_hub_mut().set_bc7_gpu_backed(true);
                self.runtime.asset_hub_mut().set_tile_atlas_gpu_backed(true);
                self.renderer = Some(renderer);
                self.swapchain = Some(swapchain);
                self.surface = Some(surface);
                self.atlases = Some(atlases);
                self.register_all_viewport_passes();
                self.runtime.set_premultiplied_surface(premultiplied);
                self.swapchain_dirty = true;
                self.frame_dropped = true;
                // 新建的渲染器此时只有占位 LUT。
                self.theme_driver.invalidate_uploaded();
                self.sync_theme(window);
                self.runtime.request_full_rebuild();
                window.request_redraw();
            }
            Err(e) => {
                eprintln!("[unbound-app] GPU recovery failed: {e:?}");
            }
        }
    }
}

impl<A: Application> PlatformApp for WindowedRunner<A> {
    fn attach_waker(&mut self, waker: Arc<dyn Fn() + Send + Sync>) {
        self.ensure_control_gateway_started(Some(Arc::clone(&waker)));
        self.runtime.set_waker(Arc::new(SignalWaker(waker)));
    }

    fn next_wake(&self) -> Option<Instant> {
        if self.deferred_reveal.is_pending() {
            return Some(Instant::now());
        }
        self.runtime
            .next_wake_in()
            .map(|delay| self.last_frame + delay)
    }

    fn take_popup_sync_requests(&mut self) -> Vec<(u64, PopupWindowConfig)> {
        core::mem::take(&mut self.pending_popup_syncs)
    }

    fn take_window_request(&mut self) -> Option<WindowConfig> {
        if self.surface.is_some()
            && self.runtime.devtools_wants_undocked_window()
            && self.devtools_window.is_none()
            && !self.devtools_window_pending
        {
            let token = WindowLaunchToken::next();
            self.devtools_window_pending = true;
            return Some(
                crate::devtools_window::devtools_window_config(&self.control_title)
                    .with_launch_token(token),
            );
        }
        if self.surface.is_some()
            && self.tray_menu_host.should_prewarm(
                self.runtime.has_live_tray(),
                self.runtime.supports_custom_menu(),
            )
        {
            let token = WindowLaunchToken::next();
            self.tray_menu_host.mark_prewarm_requested(token);
            return Some(TrayCustomMenuHost::prewarm_window_config().with_launch_token(token));
        }
        None
    }

    fn take_window_close_requests(&mut self) -> Vec<WindowId> {
        let mut closes = Vec::new();
        if let Some(wid) = self.pending_tray_menu_close.take() {
            closes.push(wid);
        }
        if let Some(wid) = self.pending_devtools_close.take() {
            closes.push(wid);
        }
        closes
    }

    fn take_pending_floating_syncs(&mut self) -> Vec<(WindowId, FloatingLiveSync)> {
        self.pending_tray_menu_sync.take().into_iter().collect()
    }

    fn take_popup_close_requests(&mut self) -> Vec<u64> {
        core::mem::take(&mut self.pending_popup_closes)
    }

    fn window_created(&mut self, state: &mut PlatformState, window: &NativeWindow) {
        if let Some(popup_id) = self.resolve_popup_id(window) {
            let win_id = WindowId(window.id().0 as u64);
            self.native_popup_windows.insert(win_id, popup_id);
            let _ = self.popup_host.bind_native_window(popup_id, win_id);
            return;
        }
        if self.surface.is_some() && self.devtools_window_pending {
            self.devtools_window_pending = false;
            if let Some(renderer) = &self.renderer {
                let shared_gpu = renderer.shared_gpu();
                match crate::devtools_window::DevToolsWindowSurface::create(
                    shared_gpu,
                    window,
                    &self.control_title,
                ) {
                    Ok(devtools_surface) => {
                        self.devtools_window = Some(devtools_surface);
                        window.request_redraw();
                    }
                    Err(err) => {
                        eprintln!("[unbound-app] {err}");
                    }
                }
            }
            return;
        }
        if self.surface.is_some() && self.tray_menu_host.is_prewarm_pending() {
            let win_id = WindowId(window.id().0 as u64);
            self.tray_menu_host.bind_prewarmed_window(win_id);
            if let Some(renderer) = &self.renderer {
                let shared_gpu = renderer.shared_gpu();
                match TrayMenuWindowSurface::new(shared_gpu, window) {
                    Ok(tray_surface) => {
                        self.tray_menu_surface = Some(tray_surface);
                    }
                    Err(err) => {
                        eprintln!("[unbound-app] {err}");
                    }
                }
            }
            return;
        }
        if self.surface.is_some() {
            return;
        }
        self.resumed(state, window);
    }

    fn resumed(&mut self, state: &mut PlatformState, window: &NativeWindow) {
        if self.resolve_popup_id(window).is_some() || self.surface.is_some() {
            return;
        }
        self.sync_live_window_geometry(window);
        let os_scale = self.sync_os_scale(window);
        let size = window.inner_size();
        let (width, height) = (size.width.max(1), size.height.max(1));
        self.committed_request = (width, height);
        self.runtime
            .sync_physical_viewport(Vec2::new(width as f32, height as f32), os_scale);

        let instance_extensions = match window_instance_extensions(window) {
            Ok(extensions) => extensions,
            Err(error) => {
                eprintln!("[unbound-app] Window display handle initialization failed: {error}");
                window.request_close();
                return;
            }
        };
        let config = GpuConfig {
            app_name: "Unbound App".to_string(),
            instance_extensions,
            device_extensions: vec![
                "VK_KHR_swapchain".to_string(),
                "VK_EXT_swapchain_maintenance1".to_string(),
                "VK_KHR_present_mode_fifo_latest_ready".to_string(),
                "VK_EXT_present_mode_fifo_latest_ready".to_string(),
                "VK_KHR_present_wait".to_string(),
                "VK_KHR_dynamic_rendering".to_string(),
                "VK_KHR_synchronization2".to_string(),
            ],
            ..Default::default()
        };

        let gpu = match Gpu::new(config) {
            Ok(gpu) => gpu,
            Err(error) => {
                eprintln!(
                    "[unbound-app] Vulkan device initialization failed:\n{}",
                    error.diagnostic_report()
                );
                window.request_close();
                return;
            }
        };

        let surface = match window.create_vulkan_surface(&gpu) {
            Ok(surface) => surface,
            Err(error) => {
                eprintln!(
                    "[unbound-app] Could not create Vulkan surface:\n{}",
                    error.diagnostic_report()
                );
                gpu.destroy();
                window.request_close();
                return;
            }
        };

        let composite_alpha = resolve_composite_alpha(self.surface_alpha, &surface, &gpu);
        self.runtime
            .set_premultiplied_surface(composite_alpha == CompositeAlphaMode::PreMultiplied);
        let present = PresentConfig::from_capabilities(&gpu.enabled_device_extensions, false)
            .with_composite_alpha(composite_alpha);
        let swapchain = match Swapchain::new(&gpu, &surface, width, height, &present) {
            Ok(swapchain) => swapchain,
            Err(error) => {
                eprintln!(
                    "[unbound-app] Could not create swapchain ({width}x{height}):\n{}",
                    error.diagnostic_report()
                );
                surface.destroy(&gpu);
                gpu.destroy();
                window.request_close();
                return;
            }
        };

        let device_extensions = gpu.enabled_device_extensions.clone();
        let mut renderer = match Renderer::new(gpu, width, height) {
            Ok(renderer) => renderer,
            Err(error) => {
                eprintln!(
                    "[unbound-app] Could not create renderer ({width}x{height}):\n{}",
                    error.diagnostic_report()
                );
                window.request_close();
                return;
            }
        };

        let atlases = match AtlasSet::new(&renderer.gpu, 64) {
            Ok(atlases) => Arc::new(atlases),
            Err(error) => {
                eprintln!(
                    "[unbound-app] Could not create atlas set:\n{}",
                    error.diagnostic_report()
                );
                swapchain.destroy(&renderer.gpu);
                surface.destroy(&renderer.gpu);
                renderer.destroy();
                window.request_close();
                return;
            }
        };

        if let Err(error) = renderer.install_atlases(atlases.clone()) {
            eprintln!(
                "[unbound-app] Could not install atlases:\n{}",
                error.diagnostic_report()
            );
            drop(atlases);
            swapchain.destroy(&renderer.gpu);
            surface.destroy(&renderer.gpu);
            renderer.destroy();
            window.request_close();
            return;
        }

        let (chain_w, chain_h) = swapchain.extent();
        self.runtime.sync_physical_viewport(
            Vec2::new(chain_w.max(1) as f32, chain_h.max(1) as f32),
            os_scale,
        );

        let bc7_caps = renderer.compressed_texture_capabilities();
        self.runtime.asset_hub_mut().set_bc7_capabilities(bc7_caps);
        self.runtime.asset_hub_mut().set_bc7_gpu_backed(true);
        self.runtime.asset_hub_mut().set_tile_atlas_gpu_backed(true);
        self.atlases = Some(atlases);
        self.swapchain = Some(swapchain);
        let video_tier = renderer.video_upload_capabilities().active_tier;
        self.runtime
            .asset_hub_mut()
            .set_video_upload_tier(video_tier);
        self.surface = Some(surface);
        self.renderer = Some(renderer);
        self.register_all_viewport_passes();
        #[cfg(windows)]
        if let (Some(cb), Some(hwnd)) = (&mut self.on_hwnd_created, window.win32_hwnd()) {
            cb(hwnd);
        }

        let metrics = Arc::new(FrameHitMetrics::new());
        metrics.set_scale_factor(os_scale);
        window.install_custom_frame(metrics.clone());
        self.frame_metrics = Some(metrics);

        state.set_present_extensions(&device_extensions);
        self.sync_theme(window);
        self.sync_appearance(window);
        self.last_frame = Instant::now();
    }

    fn event(
        &mut self,
        state: &mut PlatformState,
        window: &NativeWindow,
        event: PlatformEvent,
    ) -> Flow {
        if let Some(popup_id) = self.resolve_popup_id(window) {
            let popup_rect = {
                let live = window.client_rect_on_screen();
                if live.width > 0 && live.height > 0 {
                    live
                } else {
                    self.popup_host
                        .get(popup_id)
                        .map_or(live, |entry| entry.config.screen_rect)
                }
            };
            match event {
                PlatformEvent::CursorMoved { x, y } => {
                    self.pointer = self.map_popup_pointer_to_main_logical(popup_rect, x, y);
                    state.pacer.note_activity(Instant::now());
                    self.runtime.pointer_move(self.pointer);
                }
                PlatformEvent::MouseInput {
                    state: btn_state,
                    button,
                } => {
                    if let Some(btn) = translate_pointer_button(button) {
                        if btn_state == ButtonState::Pressed {
                            self.runtime.pointer_down(self.pointer, btn);
                        } else {
                            self.runtime.pointer_up(self.pointer, btn);
                        }
                        state.pacer.note_activity(Instant::now());
                    }
                }
                PlatformEvent::MouseWheel { delta_x, delta_y } => {
                    state.pacer.note_activity(Instant::now());
                    self.runtime
                        .wheel(self.pointer, Vec2::new(delta_x as f32, delta_y as f32));
                }
                PlatformEvent::CaptureLost => {
                    let _ = self.runtime.cancel_pointer();
                    state.pacer.note_activity(Instant::now());
                }
                PlatformEvent::CloseRequested => {
                    let _ = self.popup_host.close_popup(popup_id);
                    let _ = self.runtime.notify_native_popup_dismissed(popup_id);
                    state.pacer.note_activity(Instant::now());
                }
                _ => {}
            }
            if self.drain_runtime_commands(state, window) == Flow::Exit {
                return Flow::Exit;
            }
            if self.runtime.dirty() != crate::DirtyFlags::NONE && !state.pacer.is_suspended() {
                state.pacer.request_immediate(Instant::now());
                window.request_redraw();
            }
            return Flow::Continue;
        }
        let win_id = WindowId(window.id().0 as u64);
        if self
            .devtools_window
            .as_ref()
            .is_some_and(|surf| surf.window_id() == win_id)
        {
            let mut needs_redraw = false;
            let (dt_vp, dt_scale) = self
                .devtools_window
                .as_ref()
                .map_or((Vec2::new(960.0, 640.0), 1.0), |s| {
                    (s.viewport(), s.scale())
                });
            match &event {
                PlatformEvent::Resized(extent) | PlatformEvent::RecreateSwapchain(extent) => {
                    let next_scale = (window.scale_factor() as f32).clamp(0.5, 4.0);
                    if let Some(surf) = self.devtools_window.as_mut() {
                        surf.resize(extent.width, extent.height, next_scale);
                    }
                    needs_redraw = true;
                }
                PlatformEvent::ScaleFactorChanged(sf) => {
                    let size = window.inner_size();
                    if let Some(surf) = self.devtools_window.as_mut() {
                        surf.resize(size.width, size.height, (*sf as f32).clamp(0.5, 4.0));
                    }
                    needs_redraw = true;
                }
                PlatformEvent::RedrawRequested => {
                    if let Some(surf) = self.devtools_window.as_mut() {
                        surf.mark_dirty();
                    }
                }
                PlatformEvent::CursorMoved { x, y } => {
                    let logical_event = PlatformEvent::CursorMoved {
                        x: *x / f64::from(dt_scale),
                        y: *y / f64::from(dt_scale),
                    };
                    if self
                        .runtime
                        .handle_undocked_devtools_window_event(&logical_event, dt_vp)
                    {
                        needs_redraw = true;
                    }
                }
                _ => {
                    if self
                        .runtime
                        .handle_undocked_devtools_window_event(&event, dt_vp)
                    {
                        needs_redraw = true;
                    }
                }
            }
            self.sync_devtools_window_lifecycle();
            if needs_redraw {
                if let Some(surf) = self.devtools_window.as_mut() {
                    surf.mark_dirty();
                    window.request_redraw();
                }
            }
            return Flow::Continue;
        }
        let tray_win_id = win_id;
        if self.tray_menu_host.is_prewarmed_window(tray_win_id) {
            let scale = self
                .tray_menu_host
                .active_scale_factor()
                .unwrap_or_else(|| (window.scale_factor() as f32).clamp(0.5, 4.0));
            match event {
                PlatformEvent::CursorMoved { x, y } => {
                    let logical = Vec2::new(x as f32 / scale, y as f32 / scale);
                    if let Some(surf) = self.tray_menu_surface.as_mut() {
                        surf.pointer = logical;
                    }
                    if self.tray_menu_host.handle_pointer_move(logical) {
                        self.tray_menu_dirty = true;
                        window.request_redraw();
                    }
                }
                PlatformEvent::MouseInput {
                    state: ButtonState::Pressed,
                    button: MouseButton::Left,
                } => {
                    let logical = self
                        .tray_menu_surface
                        .as_ref()
                        .map_or(Vec2::ZERO, |s| s.pointer);
                    {
                        let host = self.runtime.tray_host();
                        let _ = self.tray_menu_host.handle_pointer_click(&host, logical);
                    }
                    if !self.tray_menu_host.is_open() {
                        self.hide_tray_menu_window(state, window);
                    } else {
                        self.tray_menu_dirty = true;
                        window.request_redraw();
                    }
                }
                PlatformEvent::KeyInput {
                    state: ButtonState::Pressed,
                    key,
                    ..
                } => {
                    if let Some(ck) = translate_tray_context_key(&key) {
                        {
                            let host = self.runtime.tray_host();
                            let _ = self.tray_menu_host.handle_key(&host, ck);
                        }
                        if !self.tray_menu_host.is_open() {
                            self.hide_tray_menu_window(state, window);
                        } else {
                            self.tray_menu_dirty = true;
                            window.request_redraw();
                        }
                    }
                }
                PlatformEvent::Focused(false) => {
                    if self.tray_menu_host.handle_focus_lost() {
                        self.hide_tray_menu_window(state, window);
                    }
                }
                PlatformEvent::CloseRequested => {
                    self.tray_menu_host.dismiss();
                    self.hide_tray_menu_window(state, window);
                }
                PlatformEvent::Resized(_) | PlatformEvent::RecreateSwapchain(_) => {
                    if let Some(surf) = self.tray_menu_surface.as_mut() {
                        surf.swapchain_dirty = true;
                    }
                    if self.tray_menu_host.is_open() {
                        self.tray_menu_dirty = true;
                    }
                }
                PlatformEvent::RedrawRequested if self.tray_menu_host.is_open() => {
                    self.tray_menu_dirty = true;
                }
                _ => {}
            }
            return Flow::Continue;
        }
        let os_scale = self.sync_os_scale(window);
        match event {
            PlatformEvent::Resized(_) => {
                if window.is_minimized() {
                    return Flow::Continue;
                }
                // 始终读取窗口当前实时客户区尺寸（而非事件中可能滞后的历史尺寸），
                // 并且仅标记 `swapchain_dirty = true`，不在交换链真正重建前提前覆写 `committed_request`。
                let size = window.inner_size();
                if size.width > 0 && size.height > 0 {
                    self.runtime.sync_physical_viewport(
                        Vec2::new(size.width as f32, size.height as f32),
                        os_scale,
                    );
                    self.swapchain_dirty = true;
                    self.sync_live_window_geometry(window);
                }
            }
            PlatformEvent::RecreateSwapchain(_) => {
                self.swapchain_dirty = true;
            }
            PlatformEvent::CursorMoved { x, y } => {
                let effective_scale = self.runtime.context().effective_scale();
                self.pointer = Vec2::new(x as f32 / effective_scale, y as f32 / effective_scale);
                state.pacer.note_activity(Instant::now());
                self.runtime.pointer_move(self.pointer);
            }
            PlatformEvent::MouseInput {
                state: input_state,
                button,
            } => {
                if let Some(btn) = translate_pointer_button(button) {
                    if input_state == ButtonState::Pressed {
                        self.runtime.pointer_down(self.pointer, btn);
                    } else {
                        self.runtime.pointer_up(self.pointer, btn);
                    }
                    state.pacer.note_activity(Instant::now());
                }
            }
            PlatformEvent::MouseWheel { delta_x, delta_y } => {
                state.pacer.note_activity(Instant::now());
                if self.modifiers.control {
                    let step = if delta_y > 0.0 {
                        1
                    } else if delta_y < 0.0 {
                        -1
                    } else {
                        0
                    };
                    if step != 0 {
                        let _ = self.runtime.context_mut().step_ui_scale(step);
                        let size = window.inner_size();
                        self.runtime.sync_physical_viewport(
                            Vec2::new(size.width.max(1) as f32, size.height.max(1) as f32),
                            os_scale,
                        );
                        window.request_redraw();
                    }
                } else {
                    self.runtime
                        .wheel(self.pointer, Vec2::new(delta_x as f32, delta_y as f32));
                }
            }
            PlatformEvent::KeyInput {
                state: input_state,
                key,
                repeat,
                ..
            } => {
                let app_k = translate_app_key(&key);
                let pressed = input_state == ButtonState::Pressed;
                let modifiers = translate_modifiers(self.modifiers);
                state.pacer.note_activity(Instant::now());
                self.runtime
                    .key_with_repeat(app_k, pressed, modifiers, repeat);
            }
            PlatformEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers;
                self.runtime.set_modifiers(translate_modifiers(modifiers));
            }
            PlatformEvent::Ime(ime) => match ime {
                ImeEvent::Preedit(text, selection) => {
                    self.runtime.ime(ImeUpdate {
                        enabled: true,
                        preedit: text,
                        cursor_range: selection,
                        commit: None,
                        cancelled: false,
                    });
                }
                ImeEvent::Commit(text) => {
                    self.runtime.ime(ImeUpdate {
                        enabled: false,
                        preedit: String::new(),
                        cursor_range: None,
                        commit: Some(text),
                        cancelled: false,
                    });
                }
                ImeEvent::Disabled => {
                    self.runtime.ime(ImeUpdate {
                        enabled: false,
                        preedit: String::new(),
                        cursor_range: None,
                        commit: None,
                        cancelled: true,
                    });
                }
                ImeEvent::Enabled => {}
            },
            PlatformEvent::ScaleFactorChanged(scale) => {
                let new_os_scale = (scale as f32).clamp(0.5, 4.0);
                self.os_scale = new_os_scale;
                if let Some(metrics) = &self.frame_metrics {
                    metrics.set_scale_factor(new_os_scale);
                }
                let size = window.inner_size();
                self.runtime.sync_physical_viewport(
                    Vec2::new(size.width.max(1) as f32, size.height.max(1) as f32),
                    new_os_scale,
                );
                self.swapchain_dirty = true;
                window.request_redraw();
            }
            PlatformEvent::ThemeChanged { dark } => {
                // 非客户区永远跟随系统（标题栏/边框由 DWM 绘制），
                // 内容主题只在应用声明「跟随系统」时才切换。
                if self.runtime.follows_system_theme() {
                    self.runtime.set_theme(if dark {
                        ThemeKind::Dark
                    } else {
                        ThemeKind::Light
                    });
                }
                self.sync_appearance(window);
            }
            PlatformEvent::FileHover(path) => {
                self.runtime.file_hover(vec![path]);
            }
            PlatformEvent::FileDrop(path) => {
                self.runtime.file_drop(vec![path]);
            }
            PlatformEvent::FileHoverCancelled => {
                self.runtime.file_hover_cancelled();
            }
            PlatformEvent::Focused(focused) => {
                state.pacer.set_focused(focused);
                if focused {
                    state.pacer.note_activity(Instant::now());
                } else {
                    self.modifiers = Modifiers::default();
                }
                let _ = self.runtime.set_window_focused(focused);
            }
            PlatformEvent::CaptureLost => {
                let _ = self.runtime.cancel_pointer();
                state.pacer.note_activity(Instant::now());
            }
            PlatformEvent::Minimized(minimized) => {
                if self.apply_minimized_event(state, minimized) {
                    window.request_redraw();
                }
            }
            PlatformEvent::VisibilityChanged(visible) => {
                if self.apply_visibility_changed_event(state, visible) {
                    window.request_redraw();
                }
            }
            PlatformEvent::Occluded(occluded) => {
                if self.apply_occluded_event(state, occluded) {
                    window.request_redraw();
                }
            }
            PlatformEvent::Moved { x, y } => {
                let (outer_x, outer_y) = window.outer_position().unwrap_or((x, y));
                let maximized = window.is_maximized();
                self.main_screen_origin = (x, y);
                self.outer_bounds.x = outer_x;
                self.outer_bounds.y = outer_y;
                if let Some(native_normal) = window.normal_bounds() {
                    self.normal_bounds = Some(native_normal);
                } else if !maximized {
                    self.normal_bounds = Some(self.outer_bounds);
                }
                let id = WindowId(window.id().0 as u64);
                self.primary_window_id = Some(id);
                self.runtime.context_mut().window_maximized = maximized;
                self.runtime.set_window_screen_origin((x, y), id);
                self.runtime.set_window_outer_bounds(self.outer_bounds);
                self.runtime.set_window_normal_bounds(self.normal_bounds);
                self.sync_geometry_snapshot_to_runtime();
                let _ = self.runtime.window_moved(outer_x, outer_y);
            }
            PlatformEvent::PopupDismissed { id } => {
                let _ = self.popup_host.close_popup(id);
                let _ = self.runtime.notify_native_popup_dismissed(id);
                state.pacer.note_activity(Instant::now());
            }
            PlatformEvent::CloseRequested => {
                let policy = self.runtime.window_close_policy();
                let visible_count = usize::from(self.residency.is_visible());
                let has_live_tray = self.runtime.has_live_tray();
                match self
                    .residency
                    .handle_close_request(policy, visible_count, has_live_tray)
                {
                    crate::CloseAction::HideToTray => {
                        let _ = self.deferred_reveal.cancel();
                        window.set_visible(false);
                        state.pacer.set_visible(false);
                        self.was_suspended = true;
                    }
                    crate::CloseAction::Exit => {
                        self.destroy_vulkan();
                        return Flow::Exit;
                    }
                    crate::CloseAction::DispatchToApp => {
                        // 先转发给应用层决定拦截或放行，紧随其后的 `drain_runtime_commands` 会执行显式关闭命令。
                        let _ = self.runtime.request_close();
                        state.pacer.note_activity(Instant::now());
                    }
                }
            }
            PlatformEvent::RedrawRequested => {
                window.request_redraw();
            }
            _ => {}
        }

        if self.drain_tray_and_sync_residency(state, window) == Flow::Exit {
            return Flow::Exit;
        }

        if self.drain_runtime_commands(state, window) == Flow::Exit {
            return Flow::Exit;
        }

        if self.should_exit_zombie_now() {
            self.destroy_vulkan();
            return Flow::Exit;
        }

        self.sync_devtools_window_lifecycle();
        if (self.runtime.dirty() != crate::DirtyFlags::NONE && !state.pacer.is_suspended())
            || self.deferred_reveal.is_pending()
        {
            state.pacer.request_immediate(Instant::now());
            window.request_redraw();
        }

        Flow::Continue
    }

    fn frame(&mut self, state: &mut PlatformState, window: &NativeWindow) -> Flow {
        if self.resolve_popup_id(window).is_some() {
            return Flow::Continue;
        }
        let win_id = WindowId(window.id().0 as u64);
        if self
            .devtools_window
            .as_ref()
            .is_some_and(|surf| surf.window_id() == win_id)
        {
            if !self.runtime.devtools_wants_undocked_window() {
                self.sync_devtools_window_lifecycle();
                return Flow::Continue;
            }
            let theme_lut = unbound_theme::ThemeLut::from_palette(&self.runtime.active_palette());
            if let Some(mut surf) = self.devtools_window.take() {
                surf.set_title(window, &self.control_title);
                if surf.dirty {
                    let vp = surf.viewport();
                    let scale = surf.scale();
                    let frame = {
                        let (text_engine, glyph_cache) = surf.text_and_glyph_cache_mut();
                        self.runtime.render_undocked_devtools_frame(
                            vp,
                            scale,
                            text_engine,
                            glyph_cache,
                        )
                    };
                    if let Err(err) = surf.render(&frame, &theme_lut) {
                        eprintln!("[unbound-app] {err}");
                    }
                }
                self.devtools_window = Some(surf);
            }
            return Flow::Continue;
        }
        let tray_win_id = win_id;
        if self.tray_menu_host.is_prewarmed_window(tray_win_id) {
            if !self.tray_menu_host.is_open() {
                if self.tray_menu_shown {
                    self.hide_tray_menu_window(state, window);
                }
                return Flow::Continue;
            }
            if let Some(popup_rect) = self.tray_menu_host.active_popup_rect() {
                let needs_geometry_or_show =
                    !self.tray_menu_shown || self.tray_menu_last_rect != Some(popup_rect);
                if needs_geometry_or_show {
                    window.set_outer_position(popup_rect.x, popup_rect.y);
                    window.set_inner_size(popup_rect.width, popup_rect.height);
                }
                if self.tray_menu_dirty || needs_geometry_or_show {
                    self.tray_menu_dirty = false;
                    match self.render_active_tray_menu_surface() {
                        Ok(is_dark) => window.set_dark_mode(is_dark),
                        Err(_) => {
                            self.tray_menu_host.dismiss();
                            self.hide_tray_menu_window(state, window);
                            return Flow::Continue;
                        }
                    }
                }
                if needs_geometry_or_show {
                    window.set_visible(true);
                    window.activate_foreground();
                    state.visible = true;
                    state.occluded = false;
                    state.minimized = false;
                    state.pacer.set_visible(true);
                    state.pacer.set_occluded(false);
                    state.pacer.set_minimized(false);
                    self.tray_menu_shown = true;
                    self.tray_menu_last_rect = Some(popup_rect);
                }
            }
            return Flow::Continue;
        }
        // 在节流/休眠跳过之前先排空托盘事件、上报心跳并同步零窗常驻状态，
        // 保证隐藏休眠态可被托盘立即唤醒，且无存活托盘时能干净退出。
        if self.drain_tray_and_sync_residency(state, window) == Flow::Exit {
            return Flow::Exit;
        }
        if self.should_skip_frame_for_throttle(state) || window.is_minimized() {
            let _ = self.finish_deferred_reveal(state, window, true);
            return Flow::Continue;
        }
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            let _ = self.finish_deferred_reveal(state, window, true);
            return Flow::Continue;
        }
        self.sync_live_window_geometry(window);
        let (width, height) = (size.width.max(1), size.height.max(1));
        let os_scale = self.sync_os_scale(window);
        let now = Instant::now();
        let raw_dt = now.saturating_duration_since(self.last_frame).as_secs_f32();
        let dt = raw_dt.min(0.1);
        self.last_frame = now;

        // 1. 在构建场景与求解布局*之前*先检查并重建交换链（对齐 `Showcase::frame_impl`）：
        //    驱动决定交换链图像的真实呈现尺寸，提前重建可确保本帧直接按最终新尺寸布局与渲染，
        //    杜绝“先按旧视口排版一帧、渲染阶段才发现视口不一致”的单帧滞后与反复重排。
        let settled = state.poll_resize(now);
        if self.swapchain_dirty || settled.is_some() || self.committed_request != (width, height) {
            if let (Some(renderer), Some(swapchain), Some(surface)) =
                (&mut self.renderer, &mut self.swapchain, &self.surface)
            {
                // 合成方式跟随窗口配置：原生后景需要预乘 alpha，且必须在每次重建时
                // 保持同一取值，否则驱动会按新方式重配表面、后景在重建瞬间被盖住。
                let composite_alpha =
                    resolve_composite_alpha(self.surface_alpha, surface, &renderer.gpu);
                let present = PresentConfig::from_capabilities(
                    &renderer.gpu.enabled_device_extensions,
                    false,
                )
                .with_composite_alpha(composite_alpha);
                if let Err(error) =
                    swapchain.recreate(&renderer.gpu, surface, width, height, &present)
                {
                    eprintln!("[unbound-app] Could not recreate swapchain: {error:?}");
                    self.swapchain_dirty = true;
                    let _ = self.finish_deferred_reveal(state, window, true);
                    return Flow::Continue;
                }
                let (actual_w, actual_h) = swapchain.extent();
                if crate::multi_window::should_retry_swapchain_after_recreate(
                    (width, height),
                    (actual_w, actual_h),
                ) {
                    self.swapchain_dirty = true;
                    state.pacer.request_immediate(now);
                    window.request_redraw();
                    if actual_w == 0 || actual_h == 0 {
                        let _ = self.finish_deferred_reveal(state, window, true);
                        return Flow::Continue;
                    }
                } else {
                    self.committed_request = (width, height);
                    self.swapchain_dirty = false;
                }
                if let Err(error) = renderer.ensure_depth_size(actual_w, actual_h) {
                    eprintln!("[unbound-app] Could not resize depth buffer: {error:?}");
                }
            }
        }

        // 2. 将运行时物理视口对齐到交换链已提交范围，并在 `runtime.frame` 之前同步最大化状态与帧时钟。
        let (chain_w, chain_h) = self
            .swapchain
            .as_ref()
            .map_or((width, height), Swapchain::extent);
        self.runtime.sync_physical_viewport(
            Vec2::new(chain_w.max(1) as f32, chain_h.max(1) as f32),
            os_scale,
        );
        self.runtime.context_mut().window_maximized = window.is_maximized();
        self.runtime.context_mut().window_always_on_top = window.is_always_on_top();
        self.runtime.context_mut().window_fullscreen = window.is_fullscreen();

        // 3. 原生托管控制面网关与宿主帧回调先于运行时推进执行。
        if let Some(handle) = self.control_handle.as_ref() {
            let mut step_repro = Vec::new();
            handle.drain(
                &mut self.runtime,
                1,
                self.control_extension.as_mut(),
                None,
                Some(&mut step_repro),
            );
            if let Some(gw) = self.control_gateway.as_ref() {
                gw.record_repro_steps(step_repro);
            }
        }
        if let Some(callback) = self.on_frame.as_mut() {
            callback(&mut self.runtime);
        }

        let _ = self.runtime.tick_with_clock(dt, raw_dt);
        let report = self.runtime.frame(0.0);
        if self.drain_runtime_commands(state, window) == Flow::Exit {
            return Flow::Exit;
        }
        if self.should_exit_zombie_now() {
            self.destroy_vulkan();
            return Flow::Exit;
        }

        // `reduce` 可能改动 `ctx.theme`，每帧检查 4 KiB LUT 是否需要上传。
        self.sync_theme(window);
        self.sync_appearance(window);

        let mut wait_device_lost = false;
        let mut wait_failed = false;
        if let Some(renderer) = &mut self.renderer {
            if let Err(error) = renderer.wait_for_previous_frame() {
                eprintln!("[unbound-app] Waiting for the previous frame failed: {error:?}");
                self.frame_dropped = true;
                wait_failed = true;
                if is_device_lost(&error) {
                    wait_device_lost = true;
                }
            }
        }
        if wait_device_lost {
            let _ = self.finish_deferred_reveal(state, window, true);
            return self.recover_gpu_or_trip_breaker(window, "wait_for_previous_frame: DeviceLost");
        }
        if wait_failed {
            let _ = self.finish_deferred_reveal(state, window, true);
            return Flow::Continue;
        }

        self.process_external_texture_ops(report.external_texture_ops, window);
        self.process_video_surface_ops(report.video_surface_ops, window);
        let blur_backfilled = self.process_texture_blurs(&report.texture_blurs, window);
        self.sync_viewports_3d(&report.viewports_3d, window);
        self.process_bc7_ops(report.bc7_ops, window);
        self.process_tile_atlas_ops(report.tile_atlas_ops, window);

        let mut frame_presented = false;
        if let (Some(renderer), Some(atlases)) = (&mut self.renderer, &self.atlases) {
            if !report.atlas_uploads.is_empty() {
                if let Err(error) = atlases.upload_batch(&renderer.gpu, &report.atlas_uploads) {
                    eprintln!("[unbound-app] Could not upload atlas glyphs: {error:?}");
                }
            }

            if let Some(swapchain) = &mut self.swapchain {
                match swapchain.acquire_outcome(1_000_000_000) {
                    Ok(AcquireOutcome::Ready { image, suboptimal }) => {
                        if suboptimal {
                            self.swapchain_dirty = true;
                            window.request_redraw();
                        }
                        if self.scene_generation == 0
                            || report.diff.bumps_generation()
                            || self.frame_dropped
                            || blur_backfilled
                        {
                            self.scene_generation = self.scene_generation.wrapping_add(1).max(1);
                        }
                        let dirty_ranges = if self.frame_dropped || blur_backfilled {
                            &[][..]
                        } else {
                            report.diff.ranges()
                        };
                        let (actual_w, actual_h) = swapchain.extent();
                        let effective_scale = self.runtime.context().effective_scale();
                        // `Camera::ui` 接收物理像素视口并在内部除以 `dpi_scale` 得到逻辑中心点；
                        // 此处必须传入交换链物理尺寸 `(actual_w, actual_h)`，严禁传入已除以缩放比的逻辑尺寸。
                        let camera =
                            Camera::ui((actual_w as f32, actual_h as f32), effective_scale);
                        let active_theme = self.runtime.context().theme;
                        let active_palette = self.runtime.active_palette();
                        let backdrops = crate::collect_backdrops_for_theme(
                            &report.backdrops,
                            effective_scale,
                            active_theme,
                            &active_palette,
                            true,
                        );
                        let canvas_camera = self.runtime.resolved_canvas_gpu_camera();
                        let scene_data = self.runtime.scene();
                        let scene = crate::scene_upload_with_canvas_camera(
                            scene_data,
                            &backdrops,
                            camera,
                            canvas_camera,
                            self.scene_generation,
                            dirty_ranges,
                            report.aux_changed,
                        );

                        // 根背景清屏 alpha 由外观账本统一派生：原生后景要 0 让 DWM 材质
                        // 透出，自绘与纯色路径要 1。它只影响清屏色，不重配交换链。
                        // 按需同步 GPU 时间戳采集开关：监测关闭时零 GPU query 开销（ADR-0071）。
                        let _ = renderer
                            .set_timing_enabled(self.runtime.is_performance_monitor_active());
                        let clear_alpha = self.appearance.applied_clear_alpha();
                        renderer.set_clear_alpha(clear_alpha);
                        let render_started = Instant::now();
                        let render_ok = if let Err(ref err) =
                            renderer.render_into_swapchain(&scene, &image, actual_w, actual_h)
                        {
                            self.frame_dropped = true;
                            if is_device_lost(err) {
                                eprintln!(
                                    "[unbound-app] GPU device lost during render. Triggering recovery..."
                                );
                                let _ = self.finish_deferred_reveal(state, window, true);
                                return self.recover_gpu_or_trip_breaker(
                                    window,
                                    "render_into_swapchain: DeviceLost",
                                );
                            }
                            eprintln!("[unbound-app] render failed: {err:?}");
                            // 渲染失败时 `image.render_finished` 未被置位，严禁调用 present 造成队列死锁。
                            self.swapchain_dirty = true;
                            false
                        } else {
                            self.frame_dropped = false;
                            let render_ms = render_started.elapsed().as_secs_f32() * 1000.0;
                            let gpu_stats = renderer.last_stats();
                            let (visible_primitives, retired_draw_calls) =
                                renderer.retired_draw_stats();
                            let gpu_timing = renderer.last_retired_gpu_timing();
                            let gpu_watermark = renderer.memory_watermark();
                            let incremental_upload =
                                !matches!(report.diff, crate::SceneDiff::Whole);
                            let now_ms = self.runtime.context().time * 1000.0;
                            self.runtime
                                .record_frame_telemetry(crate::FrameTelemetryInput {
                                    now_ms,
                                    work_ms: render_ms,
                                    cpu: crate::CpuStageTiming {
                                        render_ms,
                                        ..crate::CpuStageTiming::default()
                                    },
                                    gpu_timing,
                                    gpu_stats,
                                    visible_primitives,
                                    retired_draw_calls,
                                    glyph_count: 0,
                                    incremental_upload,
                                    gpu_watermark,
                                    glyph_atlas_bytes: 0,
                                });
                            true
                        };

                        if !render_ok {
                            let _ = self.finish_deferred_reveal(state, window, true);
                            return Flow::Continue;
                        }

                        let present_ok = match swapchain.present_outcome(
                            &renderer.gpu,
                            image.index,
                            image.render_finished,
                        ) {
                            Ok(unbound_gpu::surface::PresentOutcome::Optimal) => true,
                            Ok(unbound_gpu::surface::PresentOutcome::Recreate) => {
                                self.swapchain_dirty = true;
                                state.resize.mark_out_of_date(unbound_platform::Extent::new(
                                    actual_w, actual_h,
                                ));
                                state.pacer.request_immediate(Instant::now());
                                window.request_redraw();
                                true
                            }
                            Err(ref err) => {
                                if is_device_lost(err) {
                                    eprintln!(
                                        "[unbound-app] GPU device lost during present. Triggering recovery..."
                                    );
                                    let _ = self.finish_deferred_reveal(state, window, true);
                                    return self.recover_gpu_or_trip_breaker(
                                        window,
                                        "present_outcome: DeviceLost",
                                    );
                                }
                                self.swapchain_dirty = true;
                                false
                            }
                        };
                        if present_ok {
                            frame_presented = true;
                        }
                        state.pacer.on_present(Instant::now());
                        self.gpu_recovery_breaker.record_healthy_frame();
                    }
                    Ok(AcquireOutcome::OutOfDate) => {
                        self.swapchain_dirty = true;
                        self.frame_dropped = true;
                        state
                            .resize
                            .mark_out_of_date(unbound_platform::Extent::new(width, height));
                        state.pacer.request_immediate(Instant::now());
                        window.request_redraw();
                    }
                    Err(ref err) if is_device_lost(err) => {
                        self.frame_dropped = true;
                        eprintln!(
                            "[unbound-app] GPU device lost during acquire. Triggering recovery..."
                        );
                        let _ = self.finish_deferred_reveal(state, window, true);
                        return self
                            .recover_gpu_or_trip_breaker(window, "acquire_outcome: DeviceLost");
                    }
                    _ => {
                        self.frame_dropped = true;
                    }
                }
            }
        }

        // 新帧成功 present 后立即显窗；若因无交换链/渲染器、OutOfDate 或呈现失败未能 present，
        // 则立刻走兜底路径显窗，绝不允许窗口永久卡在不可见状态。
        if self.deferred_reveal.is_pending() {
            let _ = self.finish_deferred_reveal(state, window, !frame_presented);
        }

        if let Some(metrics) = &self.frame_metrics {
            let effective_scale = self.runtime.context().effective_scale();
            // 统一遵循 ADR-0029 热区契约：仅提交最大化按钮矩形供 Win11 Snap Layout
            //（`HTMAXBUTTON`），最小化与关闭清零留给框架 UI 事件层分发。
            let (_, max_id, _) = self.runtime.primary_title_bar_buttons().unwrap_or((
                unbound_widgets::TITLE_BAR_MINIMIZE_ID,
                unbound_widgets::TITLE_BAR_MAXIMIZE_ID,
                unbound_widgets::TITLE_BAR_CLOSE_ID,
            ));
            metrics.apply_caption_hit_contract(
                self.runtime.widget_rect(max_id),
                effective_scale,
                os_scale,
            );
        }

        self.sync_devtools_window_lifecycle();
        if let Some(surf) = self.devtools_window.as_mut() {
            surf.mark_dirty();
        }
        let keep_animating =
            self.runtime.context().scale_osd_remaining > 0.0 || report.dirty.needs_rebuild();
        state.pacer.set_animating(keep_animating);
        if keep_animating {
            window.request_redraw();
        }

        // 每帧渲染后同步 IME 门控：仅在文本输入焦点态变化时调用平台层，避免非输入态吞吃单键热键。
        let ime_needed = is_text_input_focused(&self.runtime);
        if self.ime_allowed != Some(ime_needed) {
            self.ime_allowed = Some(ime_needed);
            window.set_ime_allowed(ime_needed);
        }

        Flow::Continue
    }

    fn window_closing(&mut self, window: &NativeWindow) {
        let win_id = WindowId(window.id().0 as u64);
        if self
            .devtools_window
            .as_ref()
            .is_some_and(|surf| surf.window_id() == win_id)
        {
            if let Some(surf) = self.devtools_window.take() {
                surf.destroy();
            }
            self.devtools_window_pending = false;
            if self.runtime.devtools_wants_undocked_window() {
                self.runtime.inspector_mut().close();
            }
            return;
        }
        if self.tray_menu_host.unbind_prewarmed_window(win_id) {
            if let Some(tray_surface) = self.tray_menu_surface.take() {
                tray_surface.destroy();
            }
            self.pending_tray_menu_sync = None;
            self.tray_menu_shown = false;
            self.tray_menu_last_rect = None;
            self.tray_menu_dirty = false;
            return;
        }
        if let Some(popup_id) = self
            .native_popup_windows
            .remove(&win_id)
            .or_else(|| self.resolve_popup_id(window))
        {
            let _ = self.popup_host.close_popup(popup_id);
            return;
        }
        if self.primary_window_id.is_some_and(|pid| pid != win_id) {
            return;
        }
        self.destroy_vulkan();
    }
}

impl<A: Application> Drop for WindowedRunner<A> {
    fn drop(&mut self) {
        self.destroy_vulkan();
    }
}

/// 单行窗口化应用入口函数。
pub fn run_windowed<A: Application + 'static>(
    app: A,
    mut config: WindowConfig,
) -> Result<(), PlatformError> {
    // `WindowedRunner` 一律自带客户端自绘标题栏并安装自定义边框子类，
    // 因此必须按无边框窗口创建。此前沿用 `WindowConfig::default()` 的
    // `decorations = true`，样式上仍带 `WS_CAPTION`，只是被子类事后把非客户区
    // 削成 0；配置与外观不一致，且子类安装前可能露出系统原生标题栏。
    config.decorations = false;
    let config = crate::icon::AppIcon::framework_default().apply_to_window_config(config);
    let runner = WindowedRunner::new(app, &config);
    PlatformWindow::new(&config)?.run(runner)
}

/// 带原生窗口句柄（`HWND`）就绪回调的单行窗口化应用入口函数。
pub fn run_windowed_with_hwnd<A: Application + 'static>(
    app: A,
    mut config: WindowConfig,
    on_hwnd: impl FnMut(isize) + Send + 'static,
) -> Result<(), PlatformError> {
    config.decorations = false;
    let runner = WindowedRunner::new(app, &config).with_hwnd_callback(on_hwnd);
    PlatformWindow::new(&config)?.run(runner)
}

/// 带宿主帧回调的窗口化应用入口函数。
///
/// 帧回调拿到运行时的可变引用，因此宿主可以在 UI 线程上做任何事——
/// 最典型的用法是排空 Agent 的跨线程请求。
pub fn run_windowed_with_frame_callback<A: Application + 'static>(
    app: A,
    mut config: WindowConfig,
    on_frame: impl FnMut(&mut AppRuntime<A>) + Send + 'static,
) -> Result<(), PlatformError> {
    config.decorations = false;
    let runner = WindowedRunner::new(app, &config).with_frame_callback(on_frame);
    PlatformWindow::new(&config)?.run(runner)
}

/// 同时带窗口句柄回调与宿主帧回调的窗口化应用入口函数。
///
/// 两个钩子各司其职：句柄回调在窗口创建后触发一次，帧回调每帧触发。
pub fn run_windowed_with_hooks<A: Application + 'static>(
    app: A,
    mut config: WindowConfig,
    on_hwnd: impl FnMut(isize) + Send + 'static,
    on_frame: impl FnMut(&mut AppRuntime<A>) + Send + 'static,
) -> Result<(), PlatformError> {
    config.decorations = false;
    let runner = WindowedRunner::new(app, &config)
        .with_hwnd_callback(on_hwnd)
        .with_frame_callback(on_frame);
    PlatformWindow::new(&config)?.run(runner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AppContext, AppEvent, DirtyFlags, EventOutcome, ViewBuilder};
    use unbound_platform::{Extent, PresentWaitPolicy, RenderThrottlePolicy};

    struct DummyApp;
    impl Application for DummyApp {
        type State = ();
        fn init(&mut self, _: &mut AppContext) {}
        fn reduce(&mut self, _: &mut (), _: AppEvent, _: &mut AppContext) -> EventOutcome {
            EventOutcome::new(DirtyFlags::NONE)
        }
        fn view(&mut self, _: &(), _: &mut ViewBuilder<'_>) {}
    }

    #[test]
    fn throttle_suspends_on_minimized_or_occluded_and_recovers_dirty_frame() {
        let config = WindowConfig::default();
        let mut runner = WindowedRunner::new(DummyApp, &config);
        let mut state = PlatformState::new(
            &config,
            Extent::new(800, 600),
            PresentWaitPolicy::from_extensions(&[]),
        );
        state
            .pacer
            .set_throttle_policy(RenderThrottlePolicy::default());

        assert!(!runner.should_skip_frame_for_throttle(&state));

        state.pacer.set_minimized(true);
        assert!(runner.should_skip_frame_for_throttle(&state));
        assert!(runner.was_suspended);

        state.pacer.set_minimized(false);
        assert!(!runner.should_skip_frame_for_throttle(&state));
        assert!(!runner.was_suspended);
        assert!(runner.frame_dropped);
        assert_ne!(runner.runtime().dirty(), DirtyFlags::NONE);
        assert!(runner.runtime().needs_full_rebuild());

        runner.frame_dropped = false;
        let _ = runner.runtime_mut().frame(0.0);
        assert!(!runner.runtime().needs_full_rebuild());
        state.pacer.set_occluded(true);
        assert!(runner.should_skip_frame_for_throttle(&state));
        state.pacer.set_occluded(false);
        assert!(!runner.should_skip_frame_for_throttle(&state));
        assert!(runner.frame_dropped);
        assert!(runner.runtime().needs_full_rebuild());
    }

    #[test]
    fn minimized_occluded_and_visibility_restore_force_full_rebuild_even_without_throttled_tick() {
        let config = WindowConfig::default();
        let mut runner = WindowedRunner::new(DummyApp, &config);
        let mut state = PlatformState::new(
            &config,
            Extent::new(800, 600),
            PresentWaitPolicy::from_extensions(&[]),
        );
        state
            .pacer
            .set_throttle_policy(RenderThrottlePolicy::default());

        // 先消费初始帧，使 dirty 与 force_rebuild 均归零。
        let _ = runner.runtime_mut().frame(0.0);
        runner.frame_dropped = false;
        runner.swapchain_dirty = false;
        assert!(!runner.runtime().needs_full_rebuild());

        // 1. 最小化期间未触发任何节流 tick，直接还原也必须触发全量重建与交换链重建。
        assert!(!runner.apply_minimized_event(&mut state, true));
        assert!(runner.was_suspended);
        assert!(runner.apply_minimized_event(&mut state, false));
        assert!(!runner.was_suspended);
        assert!(runner.frame_dropped);
        assert!(runner.swapchain_dirty);
        assert_eq!(runner.runtime().dirty(), DirtyFlags::ALL);
        assert!(runner.runtime().needs_full_rebuild());

        // 2. 遮挡期间未触发任何节流 tick，解除遮挡也必须触发全量重建。
        let _ = runner.runtime_mut().frame(0.0);
        runner.frame_dropped = false;
        runner.swapchain_dirty = false;
        assert!(!runner.apply_occluded_event(&mut state, true));
        assert!(runner.was_suspended);
        assert!(runner.apply_occluded_event(&mut state, false));
        assert!(!runner.was_suspended);
        assert!(runner.frame_dropped);
        assert_eq!(runner.runtime().dirty(), DirtyFlags::ALL);
        assert!(runner.runtime().needs_full_rebuild());

        // 3. 隐藏后恢复可见也必须触发全量重建与交换链重建。
        let _ = runner.runtime_mut().frame(0.0);
        runner.frame_dropped = false;
        runner.swapchain_dirty = false;
        assert!(!runner.apply_visibility_changed_event(&mut state, false));
        assert!(runner.was_suspended);
        assert!(runner.apply_visibility_changed_event(&mut state, true));
        assert!(!runner.was_suspended);
        assert!(runner.frame_dropped);
        assert!(runner.swapchain_dirty);
        assert_eq!(runner.runtime().dirty(), DirtyFlags::ALL);
        assert!(runner.runtime().needs_full_rebuild());
    }

    #[test]
    fn popup_pointer_maps_with_screen_origin_offset_and_effective_scale() {
        let config = WindowConfig::default();
        let mut runner = WindowedRunner::new(DummyApp, &config);
        runner.main_screen_origin = (100, 200);
        runner
            .runtime_mut()
            .sync_physical_viewport(Vec2::new(1600.0, 1200.0), 2.0);
        let popup_rect = unbound_platform::ScreenRect::new(900, 300, 200, 160);
        let logical = runner.map_popup_pointer_to_main_logical(popup_rect, 40.0, 20.0);
        // (900 - 100 + 40) / 2.0 = 420.0, (300 - 200 + 20) / 2.0 = 60.0
        assert!((logical.x - 420.0).abs() < 1e-4);
        assert!((logical.y - 60.0).abs() < 1e-4);
    }

    #[test]
    fn pointer_activity_wakes_pacer_from_idle_state() {
        let config = WindowConfig::default();
        let mut state = PlatformState::new(
            &config,
            Extent::new(800, 600),
            PresentWaitPolicy::from_extensions(&[]),
        );
        state
            .pacer
            .set_throttle_policy(RenderThrottlePolicy::default());
        let now = Instant::now();
        state.pacer.note_activity(now);
        assert_eq!(
            state.pacer.throttle_state(now),
            unbound_platform::RenderThrottleState::Active
        );
    }

    #[test]
    fn default_throttle_policy_keeps_unfocused_visible_window_active_in_runner() {
        let config = WindowConfig::default();
        let mut runner = WindowedRunner::new(DummyApp, &config);
        let mut state = PlatformState::new(
            &config,
            Extent::new(800, 600),
            PresentWaitPolicy::from_extensions(&[]),
        );
        state
            .pacer
            .set_throttle_policy(RenderThrottlePolicy::default());

        let now = Instant::now();
        state.pacer.note_activity(now);
        state.pacer.set_focused(false);
        let after_grace = now + std::time::Duration::from_secs(5);
        assert_eq!(
            state.pacer.throttle_state(after_grace),
            unbound_platform::RenderThrottleState::Active
        );
        assert!(!runner.should_skip_frame_for_throttle(&state));
    }

    #[test]
    fn translate_pointer_button_preserves_side_buttons() {
        assert_eq!(
            translate_pointer_button(MouseButton::Back),
            Some(PointerButton::Back)
        );
        assert_eq!(
            translate_pointer_button(MouseButton::Forward),
            Some(PointerButton::Forward)
        );
        assert_eq!(
            translate_pointer_button(MouseButton::Other(1)),
            Some(PointerButton::Back)
        );
        assert_eq!(
            translate_pointer_button(MouseButton::Other(2)),
            Some(PointerButton::Forward)
        );
        assert_eq!(translate_pointer_button(MouseButton::Other(3)), None);
    }

    #[test]
    fn window_runner_exposes_outer_geometry_and_screen_hit_testing() {
        let config = WindowConfig {
            width: 960,
            height: 640,
            position: WindowPosition::Physical { x: 120, y: 80 },
            ..WindowConfig::default()
        };
        let mut runner = WindowedRunner::new(DummyApp, &config);
        assert_eq!(runner.outer_position(), (120, 80));
        assert_eq!(runner.outer_bounds(), ScreenRect::new(120, 80, 960, 640));

        runner.primary_window_id = Some(WindowId(11));
        runner.set_outer_bounds(ScreenRect::new(300, 200, 800, 500));

        assert_eq!(runner.outer_position(), (300, 200));
        assert_eq!(runner.outer_bounds(), ScreenRect::new(300, 200, 800, 500));
        assert_eq!(runner.runtime().outer_position(), (300, 200));
        assert_eq!(
            runner.runtime().outer_bounds(),
            ScreenRect::new(300, 200, 800, 500)
        );
        assert_eq!(runner.window_at_screen_pos(450, 350), Some(WindowId(11)));
        assert_eq!(runner.window_at_screen_pos(299, 350), None);
        assert_eq!(
            runner.runtime().window_at_screen_pos(450, 350),
            Some(WindowId(11))
        );
        assert_eq!(runner.all_window_geometries().len(), 1);
        assert_eq!(runner.runtime().all_window_geometries().len(), 1);
    }

    #[test]
    fn is_text_input_focused_tracks_widget_and_key_context() {
        let mut runner = WindowedRunner::new(DummyApp, &WindowConfig::default());
        assert!(!is_text_input_focused(runner.runtime()));

        // 切换到 TextInput 快捷键作用域时应启用 IME。
        runner.runtime.set_key_context(Some("TextInput"));
        assert!(is_text_input_focused(runner.runtime()));

        // 切回列表作用域且无聚焦文本控件时应禁用 IME。
        runner.runtime.set_key_context(Some("FileList"));
        assert!(!is_text_input_focused(runner.runtime()));

        // 聚焦带有 TextEditState 的控件键时应启用 IME，失焦后恢复禁用。
        runner.runtime.context().set_text_input_value(101, "hello");
        runner.runtime.focus_node(Some(101));
        assert!(is_text_input_focused(runner.runtime()));

        runner.runtime.focus_node(None);
        assert!(!is_text_input_focused(runner.runtime()));
    }

    #[test]
    fn window_runner_deferred_reveal_protects_zombie_exit_and_schedules_immediate_wake() {
        let mut runner = WindowedRunner::new(DummyApp, &WindowConfig::default());
        runner.residency.set_visible(false);
        assert!(runner.should_exit_zombie_now());
        assert!(runner.next_wake().is_none());

        // 隐藏态请求复显并合并 ActivateForeground：阻止僵尸退出并立即安排唤醒驱动新帧。
        assert!(runner.deferred_reveal.request_show(false, false));
        assert!(runner.deferred_reveal.note_activate_foreground());
        assert!(!runner.should_exit_zombie_now());
        assert!(runner.next_wake().is_some());

        // 中途收到 SetVisible(false) 取消挂起后，恢复常规退出与休眠判定。
        assert!(runner.deferred_reveal.cancel());
        assert!(runner.should_exit_zombie_now());
        assert!(runner.next_wake().is_none());

        // 再次挂起后模拟 present 成功消费动作。
        assert!(runner.deferred_reveal.request_show(false, true));
        assert_eq!(
            runner.deferred_reveal.on_frame_presented(),
            Some(crate::DeferredRevealAction {
                activate_foreground: true,
            })
        );
        assert!(!runner.deferred_reveal.is_pending());
    }
}
