//! 工作区窗口外壳（[`WorkspaceWindowShell`]）。
//!
//! 整合 [`unbound_workspace::Workspace`] 与 [`WorkspaceDelegate`]，提供开箱即用的窗口级工作区外壳：
//! - 可配置单窗格壳层融合（单 `TabGroup` 融进标题栏，分屏自动退回各窗格内嵌标签栏）；
//! - 单窗格沉浸顶栏折叠 `allow_chrome_collapse`（悬停顶边滑出、`700ms` 停顿 + `500ms` 淡出、
//!   拖拽停靠期强制展开、分屏自动展开）；
//! - 嵌套工作台渲染自动级联传递 `top_inset` 避让外层标题栏、按深度递进主题视觉 Token、
//!   并强制所有节点 `min_size = 0 + NodeFlags::CLIP`；
//! - 窄分屏标签栏最小宽度钳制（`100..=240dp`）+ 横向滚轮滚动 + 右侧溢出下拉清单；
//! - 同窗内始终以 `ContentId` 作为稳定挂载键实现跨组/分屏零重建；
//! - 当前聚焦窗格提供轻量视觉高亮；
//! - 固化 6 级窗口标准 Z 序插槽（`工作区窗格 < 融合标签条 < DockingOverlay <
//!   WindowContentOverlay < TitleBar L1 控制钮 < 模态弹窗/菜单/Tooltip`），
//!   内容覆盖层或模态框激活时自动屏蔽底层分屏与标签拖拽。

use std::sync::{Arc, Mutex};

use rustc_hash::FxHashMap;
use unbound_abi::{Dim, Edges, NodeFlags, RawNodeDesc};
use unbound_gpu::data::{GpuPrimitiveInstance, PrimType, SubElement};
use unbound_input::{CursorKind, HitRegion, PointerButton};
use unbound_math::{Rect, Vec2};
use unbound_theme::Token;
use unbound_widgets::overlay::OverlayEntry;
use unbound_widgets::primitive::{instance, surface};
use unbound_widgets::{
    build_drag_hud_layout, compute_fused_title_bar_layout, emit_drag_feedback_hud_with_text,
    format_unnamed_nested_title, position_drag_hud_rect, workspace_color_group_header_node,
    workspace_overflow_item_node, workspace_tab_add_node, workspace_tab_card_node,
    workspace_tab_close_node, workspace_tab_overflow_node, ButtonDesc, ChromeCollapseConfig,
    ChromeCollapseInput, ChromeCollapsePhase, ChromeCollapseState, ControlState,
    DragFeedbackHudSpec, DragHudTokens, FusedTitleBarLayout, NestedFrameMetrics, SplitPane,
    TextCtx, TitleBarDesc, UiWidget, WidgetOutput, WindowCaptionButtons,
    vertical_tab_pin_toggle_node, vertical_tab_resize_edge_node, VerticalTabStripLayout,
    VerticalTabStripWidget, WorkspaceContentOverlayScrim, WorkspacePaneFrameWidget,
    WorkspaceTabColorGroupTag, WorkspaceTabStripLayout, WorkspaceTabStripWidget,
    WorkspaceTabVisualItem, WorkspaceZLayer, VERTICAL_STRIP_COLLAPSED_WIDTH,
    DRAG_HUD_CURSOR_OFFSET, MULTI_SPLIT_GUTTER_SIZE, TITLE_BAR_DRAG_ID, TITLE_BAR_FUSED_HEIGHT,
    TITLE_BAR_HEIGHT, WORKSPACE_TAB_MAX_WIDTH, WORKSPACE_TAB_MIN_WIDTH,
};
use unbound_workspace::{
    resolve_restore_plan, BatchRestoreItemPlan, CloneOutcome, CloseTabOutcome,
    ClosedTabCapturePolicy, ClosedTabHistory, ClosedTabPayload, ColorGroupId, ContentId,
    DockCandidate,
    DragSource, EscCancelContext, EscCancelStep, LastTabPolicy, LayoutNode, LayoutRect, LevelStep,
    NodeId as WorkspaceNodeId, Point2D, RestoreAnchor, RestoreContext, RestorePlan, SlotId,
    SnapshotLayoutMetrics, SplitNode, SplitOrientation, TabGroupNode, TabSlot, TabSlotKind,
    WindowId as WorkspaceWindowId, WorkAreaRect, Workspace, WorkspaceCommand,
    WorkspaceLifecycleEvent,
};

use crate::workspace_delegate::{
    DelegateCloneProvider, DelegateCloseHook, DragHudCustomizeContext,
    WorkspaceContentRenderContext, WorkspaceDelegate,
};
use crate::workspace_drag::{
    DragCancelReason, DragCoordinatorUpdate, LivePreviewRenderMode, SecondaryDockPackaging,
    SlotTransferRequest, TabDragStartParams, TitleBarDragAction, WorkspaceDragCommit,
    WorkspaceDragCoordinator, WorkspaceDragModifiers, WorkspaceWindowDescriptor,
    DEFAULT_PREVIEW_BORDER_ALPHA, DEFAULT_PREVIEW_BORDER_WIDTH_DP, DEFAULT_SECONDARY_DRAG_OPACITY,
};
use crate::{mix_key, AppContext, AppEvent, AppKey, DirtyFlags, EventOutcome, ViewBuilder};

/// 工作区窗口外壳默认基础节点键（避开 `ROOT` 与标题栏保留键段）。
pub const WORKSPACE_SHELL_BASE_KEY: u64 = 0x5753_5348_0000_0000;

/// `L3 WindowContentOverlay` 拦截层默认节点键。
pub const WORKSPACE_CONTENT_OVERLAY_NODE_KEY: u64 =
    WORKSPACE_SHELL_BASE_KEY ^ 0x0000_0000_0000_00A1;

/// 最大化窗口在多窗标题栏拖动时触发自动还原的指针位移阈值（4 dp）。
pub const MAXIMIZED_DRAG_RESTORE_THRESHOLD_DP: f64 = 4.0;

/// 多窗标题栏空白区拖拽的智能分流结论（#587, Q2）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MultiWindowTitleBarDragMode {
    /// 仅存单个工作区窗口（`live_window_count <= 1`）：走 OS 原生移动，保留系统 Snap Layout。
    OsNativeMove,
    /// 存在 2 个及以上存活工作区窗口（`live_window_count >= 2`）：
    /// 统一走框架 100% 不透明整窗停靠拖拽（废除 0.55 半透明与 500ms 悬停延迟）。
    WholeWindowDockDrag,
}

impl MultiWindowTitleBarDragMode {
    /// 是否启用框架软件整窗停靠拖拽（`true`）而非 OS 原生移动（`false`）。
    #[must_use]
    pub const fn uses_software_drag(self) -> bool {
        matches!(self, Self::WholeWindowDockDrag)
    }
}

/// 按当前存活工作区窗口总数决定标题栏空白区拖动的分流策略（#587, Q2）。
#[must_use]
pub const fn resolve_title_bar_drag_mode(live_window_count: usize) -> MultiWindowTitleBarDragMode {
    if live_window_count <= 1 {
        MultiWindowTitleBarDragMode::OsNativeMove
    } else {
        MultiWindowTitleBarDragMode::WholeWindowDockDrag
    }
}

/// 最大化窗口多窗拖动越过阈值自动还原后的窗口矩形与光标锚定偏移（#587, Q7）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaximizedDragRestoreBounds {
    /// 还原后的窗口外框矩形（尺寸取自 `normal_bounds`，位置按水平点击比例锚定）。
    pub restored_bounds: LayoutRect,
    /// 光标相对还原后窗口左上角的抓握偏移（dp）。
    pub grab_offset: Point2D,
}

/// 计算最大化窗口在多窗拖动时的自动还原矩形与抓握偏移（#587, Q7）。
///
/// 当指针自 `press_cursor` 移动欧氏距离达到 [`MAXIMIZED_DRAG_RESTORE_THRESHOLD_DP`]（`4dp`）时，
/// 自动还原为 `normal_bounds` 尺寸并保持点击点在最大化标题栏中的水平比例锚定到 `current_cursor`。
#[must_use]
pub fn compute_maximized_drag_restore(
    maximized_bounds: LayoutRect,
    normal_bounds: LayoutRect,
    press_cursor: Point2D,
    current_cursor: Point2D,
) -> Option<MaximizedDragRestoreBounds> {
    let dx = current_cursor.x - press_cursor.x;
    let dy = current_cursor.y - press_cursor.y;
    if (dx * dx + dy * dy).sqrt() < MAXIMIZED_DRAG_RESTORE_THRESHOLD_DP {
        return None;
    }
    let ratio_x = if maximized_bounds.width > 0.0 {
        ((press_cursor.x - maximized_bounds.x) / maximized_bounds.width).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let restored_w = normal_bounds.width.max(1.0);
    let restored_h = normal_bounds.height.max(1.0);
    let grab_x = restored_w * ratio_x;
    let grab_y = (press_cursor.y - maximized_bounds.y).clamp(0.0, restored_h);
    let restored_bounds = LayoutRect::new(
        current_cursor.x - grab_x,
        current_cursor.y - grab_y,
        restored_w,
        restored_h,
    );
    Some(MaximizedDragRestoreBounds {
        restored_bounds,
        grab_offset: Point2D::new(grab_x, grab_y),
    })
}

/// 跨窗整窗停靠提交后待宿主交接给目标窗口执行的请求（#587, Q3）。
#[derive(Clone, Debug, PartialEq)]
pub struct WholeWindowDockRequest {
    /// 被停靠并待关闭的源窗口标识。
    pub source_window: WorkspaceWindowId,
    /// 接收整窗合入的目标窗口标识。
    pub target_window: WorkspaceWindowId,
    /// 最终停靠候选位置。
    pub candidate: DockCandidate,
    /// 已打包的整窗内容载荷。
    pub packaging: SecondaryDockPackaging,
}

/// 工作区窗口外壳配置。
#[derive(Clone, Debug, PartialEq)]
pub struct WorkspaceShellConfig {
    /// 是否允许单窗格模式下启用标题栏与标签栏壳层融合（同时受 `WorkspacePolicy::shell_fusion` 约束）。
    pub enable_shell_fusion: bool,
    /// 是否允许单窗格沉浸顶栏自动折叠（默认 `false`；开启后执行 700ms 停顿 + 500ms 淡出）。
    pub allow_chrome_collapse: bool,
    /// 沉浸顶栏折叠状态机时序配置。
    pub chrome_collapse: ChromeCollapseConfig,
    /// 单窗格壳层融合标题栏高度（默认 `48.0dp`）。
    pub fused_title_bar_height: f32,
    /// 分屏/非融合态标准标题栏高度（默认 `32.0dp`）。
    pub split_title_bar_height: f32,
    /// 分屏或嵌套窗格内嵌标签栏高度（默认 `36.0dp`）。
    pub embedded_tab_bar_height: f32,
    /// 右上角系统窗口控制按钮组配置。
    pub caption_buttons: WindowCaptionButtons,
    /// 标签栏单标签最小宽度钳制（默认 `100.0dp`）。
    pub min_tab_width: f32,
    /// 标签栏单标签最大宽度钳制（默认 `240.0dp`）。
    pub max_tab_width: f32,
    /// 是否在标签栏末尾显示 `+` 新建标签按钮。
    pub allow_add_tab: bool,
    /// 壳层内部派生节点键的根前缀。
    pub base_key: u64,
    /// 触发 Tab 起拖所需的最小指针位移阈值（默认 `5.0dp`）。
    pub tab_drag_threshold_dp: f32,
}

impl Default for WorkspaceShellConfig {
    fn default() -> Self {
        Self {
            enable_shell_fusion: true,
            allow_chrome_collapse: false,
            chrome_collapse: ChromeCollapseConfig::default(),
            fused_title_bar_height: TITLE_BAR_FUSED_HEIGHT,
            split_title_bar_height: TITLE_BAR_HEIGHT,
            embedded_tab_bar_height: 36.0,
            caption_buttons: WindowCaptionButtons::new(),
            min_tab_width: WORKSPACE_TAB_MIN_WIDTH,
            max_tab_width: WORKSPACE_TAB_MAX_WIDTH,
            allow_add_tab: true,
            base_key: WORKSPACE_SHELL_BASE_KEY,
            tab_drag_threshold_dp: 5.0,
        }
    }
}

/// 标签起拖追踪会话（由真实指针坐标流驱动，受 `×` 关闭钮与遮挡层严格门控）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShellTabDragSession {
    /// 来源标签组标识。
    pub group_id: WorkspaceNodeId,
    /// 被拖拽标签槽位标识。
    pub slot_id: SlotId,
    /// 按下起点逻辑坐标。
    pub press_pos: Vec2,
    /// 当前指针逻辑坐标。
    pub current_pos: Vec2,
    /// 是否已跨过起拖位移阈值并正式进入拖拽态。
    pub dragging: bool,
}

/// 单次事件经 [`WorkspaceWindowShell::handle_event`] 处理后的结构化回执。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkspaceShellEventOutcome {
    /// 本次事件是否已被外壳消费。
    pub handled: bool,
    /// 需要通知运行时刷新的脏标记。
    pub dirty: DirtyFlags,
    /// 若触发了尾标签关闭整窗策略（`LastTabPolicy::CloseWindow`），标记请求帧尾关窗。
    pub close_window_requested: bool,
    /// 若按 `Esc` 触发了四级取消链，返回实际执行的取消步骤。
    pub esc_step: Option<EscCancelStep>,
}

impl WorkspaceShellEventOutcome {
    /// 转换为 [`EventOutcome`]：若外壳已消费该事件则停止继续向标题栏冒泡。
    #[must_use]
    pub const fn into_event_outcome(self) -> EventOutcome {
        if self.handled {
            EventOutcome::stopping(self.dirty)
        } else {
            EventOutcome::new(self.dirty)
        }
    }
}

/// 缓存的分屏提交记录（供 `SplitPane` 回调在下一轮 `handle_event` 或 `render` 同步至 `Workspace`）。
#[derive(Clone, Copy, Debug)]
struct PendingSplitCommit {
    split_id: WorkspaceNodeId,
    divider_index: usize,
    new_first_ratio: f64,
}

/// N 路分屏（`N >= 3`）相邻分隔条拖动状态。
#[derive(Clone, Debug)]
struct MultiSplitGutterDrag {
    split_id: WorkspaceNodeId,
    divider_index: usize,
    horizontal: bool,
    last_axis_pos: f32,
    total_extent: f32,
    baseline_weights: Vec<f64>,
}

/// 顶层 `DragFeedbackHud` 胶囊渲染包装控件（真实穿透调用 `emit_drag_feedback_hud_with_text`）。
#[derive(Clone, Debug)]
struct DragFeedbackHudOverlayWidget {
    spec: DragFeedbackHudSpec,
    z: u16,
}

impl UiWidget for DragFeedbackHudOverlayWidget {
    type State = ();

    fn intrinsic_size(&self, _text_ctx: &mut TextCtx<'_>) -> Vec2 {
        build_drag_hud_layout(&self.spec).preferred_size
    }

    fn emit_laid_out(
        &self,
        _node: u64,
        rect: Rect,
        _control: ControlState,
        _state: &Self::State,
        text_ctx: &mut TextCtx<'_>,
    ) -> WidgetOutput {
        emit_drag_feedback_hud_with_text(
            &self.spec,
            rect,
            DragHudTokens::standard(),
            &[],
            &[],
            Some(text_ctx),
            self.z,
        )
    }
}

/// `L2 DockingOverlay` 实时布局预览目标落点高亮边框控件（严格非交互穿透）。
#[derive(Clone, Debug)]
struct LivePreviewBorderWidget {
    border_token: Token,
    border_width: f32,
    alpha: f32,
    z: u16,
}

impl UiWidget for LivePreviewBorderWidget {
    type State = ();

    fn intrinsic_size(&self, _text_ctx: &mut TextCtx<'_>) -> Vec2 {
        Vec2::new(1.0, 1.0)
    }

    fn emit_laid_out(
        &self,
        _node: u64,
        rect: Rect,
        _control: ControlState,
        _state: &Self::State,
        _text_ctx: &mut TextCtx<'_>,
    ) -> WidgetOutput {
        let mut out = WidgetOutput::default();
        if rect.size.x <= 1.0 || rect.size.y <= 1.0 {
            return out;
        }
        let mut tint = surface(rect, 4.0, self.border_token, self.z);
        tint.z_and_opacity =
            GpuPrimitiveInstance::pack_z_opacity(self.z, (self.alpha * 0.25).clamp(0.04, 0.25));
        out.primitives.push(tint);

        let mut border = instance(
            rect,
            [4.0; 4],
            Token::NONE,
            self.border_token,
            self.border_width.max(1.0),
            0.0,
            PrimType::Stroke,
            SubElement::FocusRing,
            self.z.saturating_add(1),
        );
        border.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(
            self.z.saturating_add(1),
            self.alpha.clamp(0.15, 1.0),
        );
        out.primitives.push(border);
        out
    }
}

/// N 路分屏（`N >= 3`）相邻子窗格之间的可拖拽分隔条热区控件。
#[derive(Clone, Debug)]
struct MultiSplitGutterWidget {
    horizontal: bool,
    active: bool,
    interaction_blocked: bool,
}

impl UiWidget for MultiSplitGutterWidget {
    type State = ();

    fn intrinsic_size(&self, _text_ctx: &mut TextCtx<'_>) -> Vec2 {
        if self.horizontal {
            Vec2::new(MULTI_SPLIT_GUTTER_SIZE, 16.0)
        } else {
            Vec2::new(16.0, MULTI_SPLIT_GUTTER_SIZE)
        }
    }

    fn emit_laid_out(
        &self,
        node: u64,
        rect: Rect,
        control: ControlState,
        _state: &Self::State,
        _text_ctx: &mut TextCtx<'_>,
    ) -> WidgetOutput {
        let mut out = WidgetOutput::default();
        if rect.size.x <= 0.0 || rect.size.y <= 0.0 {
            return out;
        }
        let highlighted = self.active
            || matches!(
                control.phase,
                unbound_widgets::PointerPhase::Hovered | unbound_widgets::PointerPhase::Pressed
            );
        let thickness = if highlighted { 2.0 } else { 1.0 };
        let line_rect = if self.horizontal {
            Rect::new(
                rect.origin.x + (rect.size.x - thickness) * 0.5,
                rect.origin.y,
                thickness,
                rect.size.y,
            )
        } else {
            Rect::new(
                rect.origin.x,
                rect.origin.y + (rect.size.y - thickness) * 0.5,
                rect.size.x,
                thickness,
            )
        };
        let color = if highlighted {
            Token::PRIMARY
        } else {
            Token::OUTLINE
        };
        let base_z = WorkspaceZLayer::WorkspacePane.z_base();
        out.primitives
            .push(surface(line_rect, 0.5, color, base_z.saturating_add(2)));
        if !self.interaction_blocked {
            let cursor = if self.horizontal {
                CursorKind::ResizeEastWest
            } else {
                CursorKind::ResizeNorthSouth
            };
            out.hit = Some(
                HitRegion::new(node, 0, u32::from(base_z.saturating_add(3)), rect)
                    .with_cursor(cursor),
            );
        }
        out
    }
}

/// 内置工作区窗口外壳。
pub struct WorkspaceWindowShell {
    workspace: Workspace,
    config: WorkspaceShellConfig,
    chrome_collapse: ChromeCollapseState,
    window_content_overlay_active: bool,
    modal_active: bool,
    docking_overlay_active: bool,
    hover_preview_suppressed_override: bool,
    live_preview_mode: Option<LivePreviewRenderMode>,
    overflow_menu_group: Option<WorkspaceNodeId>,
    tab_scroll_offsets: FxHashMap<WorkspaceNodeId, f32>,
    last_pointer_pos: Option<Vec2>,
    last_clock_secs: Option<f64>,
    last_viewport: Rect,
    clock_ms: u64,
    fallback_content_seed: u64,
    current_modifiers: WorkspaceDragModifiers,
    hovered_close_slot: Option<(WorkspaceNodeId, SlotId)>,
    tab_drag: Option<ShellTabDragSession>,
    /// 内置或跨窗共享的工作区拖拽协调器。
    drag_coordinator: Arc<Mutex<WorkspaceDragCoordinator>>,
    /// 内置关闭标签与嵌套工作台历史栈（支持 `Ctrl+Shift+T` 还原）。
    closed_history: ClosedTabHistory,
    /// 当前活跃拖拽反馈胶囊规格（在顶层叠加层渲染）。
    active_hud_spec: Option<DragFeedbackHudSpec>,
    /// 当前活跃拖拽反馈胶囊逻辑矩形。
    active_hud_rect: Option<Rect>,
    /// 拖拽松手产生的待交接跨窗/撕出请求队列。
    pending_transfers: Vec<SlotTransferRequest>,
    /// `UpgradeToWindowMove` 松手产生的待执行整窗移动指令队列。
    pending_window_moves: Vec<(WorkspaceWindowId, Point2D)>,
    /// `SecondaryWindowDock` 面向其他目标窗口时的待交接整窗停靠请求队列。
    pending_window_docks: Vec<WholeWindowDockRequest>,
    /// N 路分屏（`N >= 3`）当前正在拖动的分隔条会话。
    multi_split_gutter_drag: Option<MultiSplitGutterDrag>,
    /// 本帧已渲染 N 路分屏（`N >= 3`）容器外框与轴向快照。
    multi_split_bounds: FxHashMap<WorkspaceNodeId, (Rect, bool)>,
    /// 本帧已渲染标签条的逻辑矩形快照（供滚轮与溢出清单定位使用）。
    strip_rects: FxHashMap<WorkspaceNodeId, Rect>,
    /// 本帧已渲染融合标题栏的互补热区快照（供查询与测试断言使用）。
    last_fused_layout: Option<FusedTitleBarLayout>,
    /// 本帧级联传递给每个标签组/嵌套工作台的 `top_inset` 快照。
    rendered_top_insets: FxHashMap<WorkspaceNodeId, f32>,
    /// 本帧记录的每个嵌套深度使用的主题表面与边框令牌快照。
    rendered_depth_tokens: FxHashMap<WorkspaceNodeId, NestedFrameMetrics>,
    /// 受控 `SplitPane` 松手提交队列（线程安全轻量槽，在 `handle_event` / `render` 同步提交事务）。
    pending_split_commits: Arc<Mutex<Vec<PendingSplitCommit>>>,
    /// 垂直标签栏折叠态鼠标悬停临时展开浮层激活标志。
    vertical_hover_flyout: bool,
    /// 垂直标签栏右边缘调宽拖拽状态 `(start_x, start_width_dp)`。
    vertical_resize_drag: Option<(f32, f32)>,
    /// 垂直标签栏内拖拽重排/吸回时显示的水平 `2px` 插入线 Y 坐标。
    vertical_insert_indicator_y: Option<f32>,
    /// 本帧已渲染的垂直标签栏布局快照。
    last_vertical_strip_layout: Option<VerticalTabStripLayout>,
}

impl WorkspaceWindowShell {
    /// 使用指定工作区与外壳配置创建 [`WorkspaceWindowShell`]。
    #[must_use]
    pub fn new(workspace: Workspace, config: WorkspaceShellConfig) -> Self {
        let chrome_collapse = ChromeCollapseState::new(config.chrome_collapse);
        Self {
            workspace,
            config,
            chrome_collapse,
            window_content_overlay_active: false,
            modal_active: false,
            docking_overlay_active: false,
            hover_preview_suppressed_override: false,
            live_preview_mode: None,
            overflow_menu_group: None,
            tab_scroll_offsets: FxHashMap::default(),
            last_pointer_pos: None,
            last_clock_secs: None,
            last_viewport: Rect::new(0.0, 0.0, 1280.0, 800.0),
            clock_ms: 0,
            fallback_content_seed: 0x1000_0000,
            current_modifiers: WorkspaceDragModifiers::default(),
            hovered_close_slot: None,
            tab_drag: None,
            drag_coordinator: Arc::new(Mutex::new(WorkspaceDragCoordinator::new())),
            closed_history: ClosedTabHistory::default(),
            active_hud_spec: None,
            active_hud_rect: None,
            pending_transfers: Vec::new(),
            pending_window_moves: Vec::new(),
            pending_window_docks: Vec::new(),
            multi_split_gutter_drag: None,
            multi_split_bounds: FxHashMap::default(),
            strip_rects: FxHashMap::default(),
            last_fused_layout: None,
            rendered_top_insets: FxHashMap::default(),
            rendered_depth_tokens: FxHashMap::default(),
            pending_split_commits: Arc::new(Mutex::new(Vec::new())),
            vertical_hover_flyout: false,
            vertical_resize_drag: None,
            vertical_insert_indicator_y: None,
            last_vertical_strip_layout: None,
        }
    }

    /// 链式绑定外部共享的 [`WorkspaceDragCoordinator`]（用于多窗口协同拖拽）。
    #[must_use]
    pub fn with_shared_drag_coordinator(
        mut self,
        coordinator: Arc<Mutex<WorkspaceDragCoordinator>>,
    ) -> Self {
        self.drag_coordinator = coordinator;
        self
    }

    /// 替换当前外壳绑定的 [`WorkspaceDragCoordinator`]。
    pub fn set_shared_drag_coordinator(
        &mut self,
        coordinator: Arc<Mutex<WorkspaceDragCoordinator>>,
    ) {
        self.drag_coordinator = coordinator;
    }

    /// 获取当前外壳绑定的 [`WorkspaceDragCoordinator`] 共享句柄。
    #[must_use]
    pub fn drag_coordinator(&self) -> &Arc<Mutex<WorkspaceDragCoordinator>> {
        &self.drag_coordinator
    }

    /// 获取内置关闭历史栈只读引用。
    #[must_use]
    pub const fn closed_history(&self) -> &ClosedTabHistory {
        &self.closed_history
    }

    /// 获取内置关闭历史栈可变引用。
    pub fn closed_history_mut(&mut self) -> &mut ClosedTabHistory {
        &mut self.closed_history
    }

    /// 查询当前顶层渲染中的拖拽反馈胶囊规格（若有）。
    #[must_use]
    pub fn active_drag_hud(&self) -> Option<&DragFeedbackHudSpec> {
        self.active_hud_spec.as_ref()
    }

    /// 显式同步外部拖拽反馈胶囊规格与目标矩形（传 `None` 清除）。
    pub fn set_active_drag_hud(&mut self, spec: Option<DragFeedbackHudSpec>, rect: Option<Rect>) {
        self.active_hud_spec = spec;
        self.active_hud_rect = rect;
    }

    /// 取出本窗口拖拽松手后产生的待交接 `SlotTransferRequest` 队列（含跨窗迁移与自由空间撕出新副窗）。
    pub fn drain_pending_transfers(&mut self) -> Vec<SlotTransferRequest> {
        core::mem::take(&mut self.pending_transfers)
    }

    /// 取出因 `UpgradeToWindowMove` 升级触发的待执行整窗移动指令队列。
    pub fn drain_pending_window_moves(&mut self) -> Vec<(WorkspaceWindowId, Point2D)> {
        core::mem::take(&mut self.pending_window_moves)
    }

    /// 取出本窗口整窗停靠松手后待交接给目标窗口的整窗合入请求队列。
    pub fn drain_pending_window_docks(&mut self) -> Vec<WholeWindowDockRequest> {
        core::mem::take(&mut self.pending_window_docks)
    }

    /// 派生 N 路分屏（`N >= 3`）第 `divider_index` 根分隔条热区的确定性节点键。
    #[must_use]
    pub fn multi_split_gutter_node_key(
        &self,
        split_id: WorkspaceNodeId,
        divider_index: usize,
    ) -> u64 {
        mix_key(
            self.split_node_key(split_id) ^ 0x4755_5454,
            divider_index as u64,
        )
    }

    /// 从内置 [`ClosedTabHistory`] 弹出最新关闭条目并还原到当前工作区（对应 `Ctrl+Shift+T`）。
    pub fn reopen_last_closed<D: WorkspaceDelegate>(&mut self, delegate: &mut D) -> bool {
        let Some(entry) = self.closed_history.pop_latest() else {
            return false;
        };
        let monitors = [WorkAreaRect::new(
            0,
            0,
            self.last_viewport.width().round().max(640.0) as i32,
            self.last_viewport.height().round().max(480.0) as i32,
        )];
        let plan = {
            let live_windows = [&self.workspace];
            let ctx = RestoreContext {
                live_windows: &live_windows,
                focused_window_id: Some(self.workspace.window_id()),
                monitors: &monitors,
            };
            resolve_restore_plan(&entry, &ctx, |cid| {
                if !delegate.is_singleton(cid) {
                    return None;
                }
                for gid in self.workspace.root().collect_group_ids() {
                    if let Some(group) = self.workspace.root().find_group(gid) {
                        for slot in &group.slots {
                            if matches!(slot.kind, TabSlotKind::Page(existing) if existing == cid) {
                                return Some(unbound_workspace::ExistingTabLocation {
                                    window_id: self.workspace.window_id(),
                                    group_id: gid,
                                    slot_id: slot.id,
                                });
                            }
                        }
                    }
                }
                None
            })
        };

        match plan {
            RestorePlan::ActivateExistingSingleton {
                group_id, slot_id, ..
            } => self.workspace.activate_tab(group_id, slot_id).is_ok(),
            RestorePlan::RestoreSingleTab { payload, target } => {
                let cid = delegate
                    .restore_from_snapshot(&payload)
                    .unwrap_or(payload.content_id);
                self.workspace
                    .add_tab(target.group_id, cid, payload.pinned)
                    .is_ok()
            }
            RestorePlan::RestoreBatchTabs { items, .. } => {
                let mut restored_any = false;
                for item in items {
                    if let BatchRestoreItemPlan::RestoreTab { payload, target } = item {
                        let cid = delegate
                            .restore_from_snapshot(&payload)
                            .unwrap_or(payload.content_id);
                        if self
                            .workspace
                            .add_tab(target.group_id, cid, payload.pinned)
                            .is_ok()
                        {
                            restored_any = true;
                        }
                    }
                }
                restored_any
            }
            RestorePlan::RestoreNestedWorkbench {
                title,
                body_tree,
                target,
                ..
            } => self
                .workspace
                .add_nested_tab(target.group_id, body_tree, title)
                .is_ok(),
            RestorePlan::RecreateWindow { payloads, .. } => {
                let target_group = self.workspace.focused_group_id();
                let mut restored_any = false;
                for payload in payloads {
                    let cid = delegate
                        .restore_from_snapshot(&payload)
                        .unwrap_or(payload.content_id);
                    if self
                        .workspace
                        .add_tab(target_group, cid, payload.pinned)
                        .is_ok()
                    {
                        restored_any = true;
                    }
                }
                restored_any
            }
            RestorePlan::NoAvailableTarget => false,
        }
    }

    /// 获取底层工作区只读引用。
    #[must_use]
    pub const fn workspace(&self) -> &Workspace {
        &self.workspace
    }

    /// 获取底层工作区可变引用。
    pub fn workspace_mut(&mut self) -> &mut Workspace {
        &mut self.workspace
    }

    /// 获取外壳配置只读引用。
    #[must_use]
    pub const fn config(&self) -> &WorkspaceShellConfig {
        &self.config
    }

    /// 获取外壳配置可变引用。
    pub fn config_mut(&mut self) -> &mut WorkspaceShellConfig {
        &mut self.config
    }

    /// 基于 `ContentId` 生成同窗内恒定不变的稳定挂载键，保证跨组/分屏迁移时零重建。
    #[must_use]
    pub const fn stable_content_mount_key(content_id: ContentId) -> u64 {
        0x5753_434D_0000_0000u64 ^ content_id.raw().wrapping_mul(0x9E37_79B9_7F4A_7C15u64)
    }

    /// 派生指定标签组在壳层中的确定性组键。
    #[must_use]
    pub fn group_node_key(&self, group_id: WorkspaceNodeId) -> u64 {
        mix_key(self.config.base_key ^ 0x4752_5000, group_id.raw())
    }

    /// 派生指定分屏节点在壳层中的确定性容器键。
    #[must_use]
    pub fn split_node_key(&self, split_id: WorkspaceNodeId) -> u64 {
        mix_key(self.config.base_key ^ 0x5350_4C00, split_id.raw())
    }

    /// 派生指定标签组内标签栏控件的确定性节点键。
    #[must_use]
    pub fn tab_strip_node_key(&self, group_id: WorkspaceNodeId) -> u64 {
        mix_key(self.group_node_key(group_id), 0x5441_4253)
    }

    /// 派生指定标签组溢出下拉清单浮层的确定性节点键。
    #[must_use]
    pub fn overflow_popup_node_key(&self, group_id: WorkspaceNodeId) -> u64 {
        mix_key(self.group_node_key(group_id), 0x4F56_464C)
    }

    /// 判断当前工作区是否处于多窗格分屏状态。
    #[must_use]
    pub fn is_split(&self) -> bool {
        matches!(self.workspace.root(), LayoutNode::Split(_))
    }

    /// 判断当前是否处于单窗格壳层融合模式。
    ///
    /// 当且仅当配置与策略均开启 `shell_fusion` 且工作区顶层为单个 `TabGroup` 时返回 `true`；
    /// 一旦分屏，自动退回标准标题栏 + 各窗格内嵌标签栏。
    #[must_use]
    pub fn is_shell_fused(&self) -> bool {
        self.config.enable_shell_fusion && self.workspace.policy().shell_fusion && !self.is_split()
    }

    /// 获取沉浸式单窗格顶栏折叠状态机只读引用。
    #[must_use]
    pub const fn chrome_collapse_state(&self) -> &ChromeCollapseState {
        &self.chrome_collapse
    }

    /// 查询 `L3 WindowContentOverlay` 当前是否处于激活态。
    #[must_use]
    pub const fn is_window_content_overlay_active(&self) -> bool {
        self.window_content_overlay_active
    }

    /// 打开或关闭 `L3 WindowContentOverlay`；激活时立即取消进行中的底层 Tab 拖拽。
    pub fn set_window_content_overlay_active(&mut self, active: bool) {
        self.window_content_overlay_active = active;
        if active {
            self.tab_drag = None;
            self.overflow_menu_group = None;
        }
    }

    /// 查询外部模态框遮挡开关状态。
    #[must_use]
    pub const fn is_modal_active(&self) -> bool {
        self.modal_active
    }

    /// 同步外部模态框激活态；激活时立即屏蔽底层分屏与标签拖拽。
    pub fn set_modal_active(&mut self, active: bool) {
        self.modal_active = active;
        if active {
            self.tab_drag = None;
            self.overflow_menu_group = None;
        }
    }

    /// 查询 `L2 DockingOverlay` 当前是否处于激活态。
    #[must_use]
    pub const fn is_docking_overlay_active(&self) -> bool {
        self.docking_overlay_active
    }

    /// 设置 `L2 DockingOverlay` 激活态；拖拽停靠期自动强制展开沉浸顶栏。
    pub fn set_docking_overlay_active(&mut self, active: bool) {
        self.docking_overlay_active = active;
        if active {
            self.chrome_collapse.force_expand();
        }
    }

    /// 当前是否存在上层内容覆盖层或模态框正在屏蔽底层工作区（分屏分隔条与标签页）交互。
    #[must_use]
    pub fn is_underlying_interaction_blocked(&self) -> bool {
        self.window_content_overlay_active || self.modal_active
    }

    /// 拖拽期间对外暴露的降噪状态：为 `true` 时自动暂停悬停预览与试听。
    #[must_use]
    pub fn is_hover_preview_suppressed(&self) -> bool {
        self.hover_preview_suppressed_override
            || self.docking_overlay_active
            || self.tab_drag.is_some_and(|session| session.dragging)
    }

    /// 同步外部拖拽协调器的降噪抑制状态。
    pub fn set_hover_preview_suppressed(&mut self, suppressed: bool) {
        self.hover_preview_suppressed_override = suppressed;
    }

    /// 根据主/副窗身份返回空白标题区按压拖动的兼容分流策略。
    #[must_use]
    pub const fn title_bar_drag_action(&self) -> TitleBarDragAction {
        if self.workspace.is_main_window() {
            TitleBarDragAction::OsNativeMove
        } else {
            TitleBarDragAction::SecondaryTranslucentFollow {
                opacity: DEFAULT_SECONDARY_DRAG_OPACITY,
            }
        }
    }

    /// 按当前存活工作区窗口总数返回多窗标题栏智能分流模式（#587, Q2）：
    /// - `<= 1` 窗：[`MultiWindowTitleBarDragMode::OsNativeMove`]（`software_drag = false`）
    /// - `>= 2` 窗：[`MultiWindowTitleBarDragMode::WholeWindowDockDrag`]（`software_drag = true`）
    #[must_use]
    pub const fn title_bar_drag_mode_for_window_count(
        &self,
        live_window_count: usize,
    ) -> MultiWindowTitleBarDragMode {
        resolve_title_bar_drag_mode(live_window_count)
    }

    /// 将整窗停靠提交（`SecondaryWindowDock`）按 Q3 打包规则应用到当前工作区：
    /// - 单 Tab 扁平拆包（`UnwrappedSingleTab`）：直接作为单槽位插入/分屏/合并；
    /// - 单组多 Tab（`WrappedNestedWorkbench` 内含单 `TabGroup`）：在非 `Nest` 落点展平合入；
    /// - 分屏子树（`WrappedNestedWorkbench` 内含 `Split`）或 `Nest` 落点：作为嵌套工作台合入。
    pub fn apply_whole_window_dock<D: WorkspaceDelegate>(
        &mut self,
        candidate: &DockCandidate,
        packaging: SecondaryDockPackaging,
        delegate: &mut D,
    ) -> bool {
        let slots: Vec<TabSlot> = match packaging {
            SecondaryDockPackaging::UnwrappedSingleTab(slot) => vec![slot],
            SecondaryDockPackaging::WrappedNestedWorkbench(slot) => {
                if matches!(candidate, DockCandidate::Nest { .. }) {
                    vec![slot]
                } else {
                    match slot.kind {
                        TabSlotKind::Nested(sub_root) => match *sub_root {
                            LayoutNode::TabGroup(group) if !group.slots.is_empty() => group.slots,
                            other => vec![TabSlot {
                                id: slot.id,
                                kind: TabSlotKind::Nested(Box::new(other)),
                                pinned: slot.pinned,
                                custom_title: slot.custom_title,
                                color_group_id: None,
                            }],
                        },
                        other => vec![TabSlot {
                            id: slot.id,
                            kind: other,
                            pinned: slot.pinned,
                            custom_title: slot.custom_title,
                            color_group_id: None,
                        }],
                    }
                }
            }
        };
        if slots.is_empty() {
            return false;
        }

        let allocate_unique_slot_id = |ws: &Workspace, slot: &mut TabSlot| -> SlotId {
            if !ws.root().contains_slot(slot.id) {
                return slot.id;
            }
            let mut next = slot.id.raw().saturating_add(1).max(1);
            while ws.root().contains_slot(SlotId::new(next)) {
                next = next.saturating_add(1);
            }
            slot.id = SlotId::new(next);
            slot.id
        };

        match candidate {
            DockCandidate::TabBarInsert {
                target_group_id,
                insert_index,
                ..
            } => {
                let mut applied = false;
                for (offset, mut slot) in slots.into_iter().enumerate() {
                    allocate_unique_slot_id(&self.workspace, &mut slot);
                    if let Ok(events) = self.workspace.attach_tab_from_transfer(
                        slot,
                        *target_group_id,
                        Some(insert_index.saturating_add(offset)),
                    ) {
                        for ev in &events {
                            delegate.on_lifecycle_event(ev);
                        }
                        applied = true;
                    }
                }
                applied
            }
            DockCandidate::CenterMerge {
                target_group_id, ..
            } => {
                let mut applied = false;
                for mut slot in slots {
                    allocate_unique_slot_id(&self.workspace, &mut slot);
                    if let Ok(events) =
                        self.workspace
                            .attach_tab_from_transfer(slot, *target_group_id, None)
                    {
                        for ev in &events {
                            delegate.on_lifecycle_event(ev);
                        }
                        applied = true;
                    }
                }
                applied
            }
            DockCandidate::EdgeSplit {
                target_group_id,
                edge,
                ..
            } => {
                let mut iter = slots.into_iter();
                let Some(mut first) = iter.next() else {
                    return false;
                };
                let first_slot_id = allocate_unique_slot_id(&self.workspace, &mut first);
                let Ok(attach_events) =
                    self.workspace
                        .attach_tab_from_transfer(first, *target_group_id, None)
                else {
                    return false;
                };
                for ev in &attach_events {
                    delegate.on_lifecycle_event(ev);
                }
                let Ok((new_group_id, split_events)) = self.workspace.dock_tab_as_split(
                    first_slot_id,
                    *target_group_id,
                    edge.to_split_direction(),
                ) else {
                    return true;
                };
                for ev in &split_events {
                    delegate.on_lifecycle_event(ev);
                }
                for mut extra in iter {
                    allocate_unique_slot_id(&self.workspace, &mut extra);
                    if let Ok(events) =
                        self.workspace
                            .attach_tab_from_transfer(extra, new_group_id, None)
                    {
                        for ev in &events {
                            delegate.on_lifecycle_event(ev);
                        }
                    }
                }
                true
            }
            DockCandidate::RootEdge { edge, .. } => {
                let mut iter = slots.into_iter();
                let Some(mut first) = iter.next() else {
                    return false;
                };
                let anchor_group = self.workspace.focused_group_id();
                let first_slot_id = allocate_unique_slot_id(&self.workspace, &mut first);
                let Ok(attach_events) =
                    self.workspace
                        .attach_tab_from_transfer(first, anchor_group, None)
                else {
                    return false;
                };
                for ev in &attach_events {
                    delegate.on_lifecycle_event(ev);
                }
                let Ok((new_group_id, split_events)) =
                    self.workspace.dock_root_edge(first_slot_id, *edge)
                else {
                    return true;
                };
                for ev in &split_events {
                    delegate.on_lifecycle_event(ev);
                }
                for mut extra in iter {
                    allocate_unique_slot_id(&self.workspace, &mut extra);
                    if let Ok(events) =
                        self.workspace
                            .attach_tab_from_transfer(extra, new_group_id, None)
                    {
                        for ev in &events {
                            delegate.on_lifecycle_event(ev);
                        }
                    }
                }
                true
            }
            DockCandidate::Nest {
                target_group_id,
                target_slot_id,
                ..
            } => {
                let Some(mut slot) = slots.into_iter().next() else {
                    return false;
                };
                let slot_id = allocate_unique_slot_id(&self.workspace, &mut slot);
                let Ok(attach_events) =
                    self.workspace
                        .attach_tab_from_transfer(slot, *target_group_id, None)
                else {
                    return false;
                };
                for ev in &attach_events {
                    delegate.on_lifecycle_event(ev);
                }
                if let Ok((_, nest_events)) =
                    self.workspace
                        .dock_nest(slot_id, *target_group_id, *target_slot_id, None)
                {
                    for ev in &nest_events {
                        delegate.on_lifecycle_event(ev);
                    }
                }
                true
            }
            DockCandidate::NoOp
            | DockCandidate::TearOut
            | DockCandidate::UpgradeToWindowMove { .. } => false,
        }
    }

    /// 导出当前窗口的冻结快照描述，供 [`crate::WorkspaceDragCoordinator`] 统一仲裁多窗停靠。
    #[must_use]
    pub fn window_snapshot_descriptor(&self, bounds: LayoutRect) -> WorkspaceWindowDescriptor {
        let fused = self.is_shell_fused();
        let tab_bar_height_dp = if fused {
            f64::from(self.config.fused_title_bar_height)
        } else {
            f64::from(self.config.embedded_tab_bar_height)
        };
        let top_chrome_offset_dp = if fused {
            0.0
        } else {
            self.config.split_title_bar_height
        };
        let right_controls_reserve_dp = if fused {
            self.config.caption_buttons.total_width()
        } else {
            0.0
        };
        WorkspaceWindowDescriptor::new(
            self.workspace.window_id(),
            self.workspace.is_main_window(),
            bounds,
            self.workspace.clone(),
            SnapshotLayoutMetrics {
                tab_bar_height_dp,
                nested_inset_dp: 0.0,
                top_chrome_offset_dp,
                nested_tab_bar_height_dp: self.config.embedded_tab_bar_height,
                right_controls_reserve_dp,
                tab_min_width_dp: self.config.min_tab_width,
                tab_max_width_dp: self.config.max_tab_width,
                vertical_strip_width_dp: self.workspace.policy().effective_vertical_strip_width_dp(),
            },
        )
    }

    /// 设置当前窗口的阶段 2 实时停靠预览渲染模式（同步维护 `docking_overlay_active`）。
    pub fn set_live_preview_mode(&mut self, mode: Option<LivePreviewRenderMode>) {
        self.docking_overlay_active = mode.is_some();
        if self.docking_overlay_active {
            self.chrome_collapse.force_expand();
        }
        self.live_preview_mode = mode;
    }

    /// 获取当前窗口的阶段 2 实时停靠预览渲染模式只读引用。
    #[must_use]
    pub fn live_preview_mode(&self) -> Option<&LivePreviewRenderMode> {
        self.live_preview_mode.as_ref()
    }

    /// 获取当前正在进行的 Tab 拖拽会话（仅用于状态查询与测试验证）。
    #[must_use]
    pub const fn active_tab_drag(&self) -> Option<ShellTabDragSession> {
        self.tab_drag
    }

    /// 获取当前悬停在 `×` 关闭按钮上的 `(group_id, slot_id)`。
    #[must_use]
    pub const fn hovered_close_slot(&self) -> Option<(WorkspaceNodeId, SlotId)> {
        self.hovered_close_slot
    }

    /// 获取当前打开溢出下拉清单的标签组标识。
    #[must_use]
    pub const fn open_overflow_menu_group(&self) -> Option<WorkspaceNodeId> {
        self.overflow_menu_group
    }

    /// 获取指定标签组当前的横向滚动偏移（dp）。
    #[must_use]
    pub fn tab_scroll_offset(&self, group_id: WorkspaceNodeId) -> f32 {
        self.tab_scroll_offsets
            .get(&group_id)
            .copied()
            .unwrap_or(0.0)
    }

    /// 获取上一帧融合标题栏的互补热区布局快照。
    #[must_use]
    pub fn last_fused_layout(&self) -> Option<&FusedTitleBarLayout> {
        self.last_fused_layout.as_ref()
    }

    /// 获取最近一帧窗口级垂直标签栏布局快照。
    #[must_use]
    pub fn last_vertical_strip_layout(&self) -> Option<&VerticalTabStripLayout> {
        self.last_vertical_strip_layout.as_ref()
    }

    /// 当前是否处于折叠垂直栏悬停浮层展开态。
    #[must_use]
    pub const fn is_vertical_hover_flyout_open(&self) -> bool {
        self.vertical_hover_flyout
    }

    /// 一键切换垂直/水平标签栏布局。
    pub fn toggle_vertical_tabs(&mut self) -> bool {
        self.vertical_hover_flyout = false;
        self.vertical_resize_drag = None;
        self.workspace.toggle_vertical_tabs()
    }

    /// 切换垂直标签栏固定展开/折叠窄条状态。
    pub fn toggle_vertical_strip_pinned(&mut self) -> bool {
        self.vertical_hover_flyout = false;
        self.workspace.toggle_vertical_strip_pinned()
    }

    /// 分发并执行标准 [`WorkspaceCommand`]（当前优先覆盖垂直标签栏与固定态切换）。
    pub fn execute_command<D: WorkspaceDelegate>(
        &mut self,
        command: &WorkspaceCommand,
        delegate: &mut D,
    ) -> bool {
        match command {
            WorkspaceCommand::ToggleVerticalTabs => {
                self.toggle_vertical_tabs();
                true
            }
            WorkspaceCommand::ToggleVerticalStripPinned => {
                self.toggle_vertical_strip_pinned();
                true
            }
            WorkspaceCommand::RestoreLastClosed => self.reopen_last_closed(delegate),
            _ => false,
        }
    }

    /// 查询上一帧级联传递给指定标签组的 `top_inset`（dp）。
    #[must_use]
    pub fn rendered_top_inset(&self, group_id: WorkspaceNodeId) -> Option<f32> {
        self.rendered_top_insets.get(&group_id).copied()
    }

    /// 查询上一帧为指定标签组解析的嵌套视觉度量（含深度与递进主题 Token）。
    #[must_use]
    pub fn rendered_depth_metrics(&self, group_id: WorkspaceNodeId) -> Option<NestedFrameMetrics> {
        self.rendered_depth_tokens.get(&group_id).copied()
    }

    /// 将队列中待提交的受控分屏权重回写到 `Workspace`（单次原子事务）。
    pub fn flush_pending_split_commits(&mut self) -> bool {
        let commits: Vec<PendingSplitCommit> = {
            let mut guard = self
                .pending_split_commits
                .lock()
                .expect("split commit lock");
            core::mem::take(&mut *guard)
        };
        if commits.is_empty() {
            return false;
        }
        let mut changed = false;
        for item in commits {
            if let Some(split) = self.workspace.root().find_split(item.split_id) {
                if item.divider_index + 1 < split.weights.len() {
                    let pair_sum =
                        split.weights[item.divider_index] + split.weights[item.divider_index + 1];
                    let target_first = pair_sum * item.new_first_ratio;
                    let delta = target_first - split.weights[item.divider_index];
                    if delta.abs() > 1e-6
                        && self
                            .workspace
                            .commit_split_weights(item.split_id, item.divider_index, delta)
                            .is_ok()
                    {
                        changed = true;
                    }
                }
            }
        }
        changed
    }

    /// 处理应用事件，驱动沉浸顶栏状态机、热区互补交互、滚轮滚动、溢出菜单、`Esc` 取消链与遮挡屏蔽。
    pub fn handle_event<D: WorkspaceDelegate>(
        &mut self,
        event: &AppEvent,
        ctx: &mut AppContext,
        delegate: &mut D,
    ) -> WorkspaceShellEventOutcome {
        let mut outcome = WorkspaceShellEventOutcome::default();
        if self.flush_pending_split_commits() {
            outcome.dirty |= DirtyFlags::LAYOUT;
        }

        // 每次事件前同步检查分屏自动展开不变量。
        if self.is_split() && self.chrome_collapse.phase() != ChromeCollapsePhase::Expanded {
            self.chrome_collapse.force_expand();
            outcome.dirty |= DirtyFlags::LAYOUT;
        }

        let clock_advanced = self.sync_chrome_collapse_clock(ctx.time);
        if clock_advanced {
            outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
        }

        self.clock_ms = (ctx.time.max(0.0) * 1000.0).round() as u64;

        match event {
            AppEvent::Tick { dt } => {
                if !clock_advanced && self.step_chrome_collapse(*dt * 1000.0) {
                    outcome.handled = true;
                    outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                }
                if self.tab_drag.is_some_and(|s| s.dragging) {
                    let moving = {
                        let mut coord = self
                            .drag_coordinator
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        let moving = coord.step_preview_animation(*dt);
                        if moving {
                            self.live_preview_mode = coord.live_preview().cloned();
                        }
                        moving
                    };
                    if moving {
                        outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                    }
                }
            }
            AppEvent::WindowFocused(false) | AppEvent::PointerCancel { .. } => {
                if self.tab_drag.is_some()
                    || self.docking_overlay_active
                    || self.multi_split_gutter_drag.is_some()
                {
                    let reason = if self.multi_split_gutter_drag.is_some() {
                        DragCancelReason::SplitResizeFocusLost
                    } else {
                        DragCancelReason::CaptureLost
                    };
                    self.cancel_shell_drag(reason);
                    outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                }
            }
            AppEvent::DragStart { pos, .. } | AppEvent::Drag { pos, .. } => {
                self.last_pointer_pos = Some(*pos);
                if self.handle_multi_split_gutter_move(*pos) {
                    outcome.handled = true;
                    outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                } else if !self.is_underlying_interaction_blocked() {
                    if self.advance_shell_tab_drag(*pos, 0.0, delegate) {
                        outcome.handled = true;
                        outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                    }
                } else if self.tab_drag.is_some() {
                    self.cancel_shell_drag(DragCancelReason::CaptureLost);
                    outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                }
                if self.step_chrome_collapse(0.0) {
                    outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                }
            }
            AppEvent::DragEnd {
                button: PointerButton::Left,
                ..
            } => {
                if self.finish_multi_split_gutter_drag() || self.commit_shell_tab_drag(delegate) {
                    outcome.handled = true;
                    outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                }
            }
            AppEvent::PointerMove { pos, hovered } => {
                self.last_pointer_pos = Some(*pos);
                self.hovered_close_slot = hovered.and_then(|node| self.resolve_close_node(node));

                if let Some((start_x, start_w)) = self.vertical_resize_drag {
                    let delta_x = pos.x - start_x;
                    self.workspace
                        .set_vertical_strip_width_dp(start_w + delta_x);
                    outcome.handled = true;
                    outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                    return outcome;
                }
                if self.workspace.policy().vertical_tabs
                    && !self.workspace.policy().vertical_strip_pinned
                {
                    let collapsed_w = VERTICAL_STRIP_COLLAPSED_WIDTH;
                    let flyout_w = self.workspace.policy().clamped_vertical_strip_width_dp();
                    let top_y = if self.is_shell_fused() {
                        0.0
                    } else {
                        self.config.split_title_bar_height
                    };
                    let hit_w = if self.vertical_hover_flyout {
                        flyout_w
                    } else {
                        collapsed_w
                    };
                    let in_zone = pos.x >= 0.0
                        && pos.x <= hit_w
                        && pos.y >= top_y
                        && pos.y <= self.last_viewport.height();
                    if in_zone != self.vertical_hover_flyout {
                        self.vertical_hover_flyout = in_zone;
                        outcome.dirty |= DirtyFlags::PAINT;
                    }
                } else if self.vertical_hover_flyout {
                    self.vertical_hover_flyout = false;
                    outcome.dirty |= DirtyFlags::PAINT;
                }

                if self.handle_multi_split_gutter_move(*pos) {
                    outcome.handled = true;
                    outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                } else if !self.is_underlying_interaction_blocked() {
                    if self.advance_shell_tab_drag(*pos, 0.0, delegate) {
                        outcome.handled = true;
                        outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                    }
                } else if self.tab_drag.is_some() {
                    self.cancel_shell_drag(DragCancelReason::CaptureLost);
                    outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                }

                if self.step_chrome_collapse(0.0) {
                    outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                }
            }
            AppEvent::PointerDown {
                button: PointerButton::Right,
                ..
            } => {
                if self.tab_drag.is_some()
                    || self.docking_overlay_active
                    || self.multi_split_gutter_drag.is_some()
                {
                    self.cancel_shell_drag(DragCancelReason::RightButtonCancel);
                    outcome.handled = true;
                    outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                    return outcome;
                }
            }
            AppEvent::PointerDown {
                pos,
                target,
                button: PointerButton::Left,
                ..
            } => {
                self.last_pointer_pos = Some(*pos);
                let Some(hit_node) = *target else {
                    return outcome;
                };

                // L3 内容覆盖层或 L5 模态框激活时，强制阻断底层工作区 Tab 起拖与切换。
                if self.is_underlying_interaction_blocked() {
                    self.cancel_shell_drag(DragCancelReason::CaptureLost);
                    if hit_node == WORKSPACE_CONTENT_OVERLAY_NODE_KEY {
                        outcome.handled = true;
                    }
                    return outcome;
                }

                // 命中 N 路分屏（`N >= 3`）相邻分隔条热区：启动可拖拽分隔条调整。
                if let Some((split_id, divider_index)) =
                    self.resolve_multi_split_gutter_node(hit_node)
                {
                    if let Some((bounds, horizontal)) =
                        self.multi_split_bounds.get(&split_id).copied()
                    {
                        if let Some(split) = self.workspace.root().find_split(split_id) {
                            let baseline_weights = split.weights.clone();
                            let total_extent = if horizontal {
                                bounds.width().max(1.0)
                            } else {
                                bounds.height().max(1.0)
                            };
                            let axis_pos = if horizontal { pos.x } else { pos.y };
                            if let Ok(mut coord) = self.drag_coordinator.lock() {
                                let _ = coord.begin_split_resize(
                                    self.workspace.window_id(),
                                    split_id,
                                    divider_index,
                                    baseline_weights.clone(),
                                    self.clock_ms,
                                    1.0,
                                );
                            }
                            self.multi_split_gutter_drag = Some(MultiSplitGutterDrag {
                                split_id,
                                divider_index,
                                horizontal,
                                last_axis_pos: axis_pos,
                                total_extent,
                                baseline_weights,
                            });
                            outcome.handled = true;
                            outcome.dirty |= DirtyFlags::PAINT;
                            return outcome;
                        }
                    }
                }

                // 命中垂直标签栏右边缘调宽手柄（160..=360dp）。
                if self.workspace.policy().vertical_tabs
                    && self.workspace.policy().vertical_strip_pinned
                {
                    let v_group_key = self.group_node_key(self.workspace.focused_group_id());
                    if hit_node == vertical_tab_resize_edge_node(v_group_key) {
                        self.vertical_resize_drag = Some((
                            pos.x,
                            self.workspace.policy().clamped_vertical_strip_width_dp(),
                        ));
                        outcome.handled = true;
                        return outcome;
                    }
                }

                // 命中 `×` 关闭钮：明确禁止 Tab 起拖，等待 Click 触发关闭。
                if let Some((group_id, slot_id)) = self.resolve_close_node(hit_node) {
                    self.hovered_close_slot = Some((group_id, slot_id));
                    self.tab_drag = None;
                    outcome.handled = true;
                    return outcome;
                }

                // 命中 Tab 卡片主体：仅记录潜在起拖起点，延迟至无拖拽单击（Click）时再切换激活，
                // 避免起拖未激活标签时瞬间切走当前展开的嵌套工作台导致无法向其拖入。
                if let Some((group_id, slot_id)) = self.resolve_tab_card_node(hit_node) {
                    self.tab_drag = Some(ShellTabDragSession {
                        group_id,
                        slot_id,
                        press_pos: *pos,
                        current_pos: *pos,
                        dragging: false,
                    });
                    outcome.handled = true;
                    return outcome;
                }
            }
            AppEvent::PointerUp {
                button: PointerButton::Left,
                ..
            } => {
                let resize_done = self.vertical_resize_drag.take().is_some();
                if resize_done
                    || self.finish_multi_split_gutter_drag()
                    || self.commit_shell_tab_drag(delegate)
                {
                    outcome.handled = true;
                    outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                }
            }
            AppEvent::Click { node, .. } => {
                // 优先处理 L5 溢出下拉清单条目点击。
                if let Some((group_id, slot_id)) = self.resolve_overflow_item_node(*node) {
                    if self.workspace.activate_tab(group_id, slot_id).is_ok() {
                        self.scroll_tab_into_view(group_id, slot_id);
                    }
                    self.overflow_menu_group = None;
                    outcome.handled = true;
                    outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                    return outcome;
                }

                // L3/L5 激活时忽略底层标签栏点击。
                if self.is_underlying_interaction_blocked() {
                    return outcome;
                }

                // 点击垂直标签栏固定/折叠切换钮。
                if self.workspace.policy().vertical_tabs {
                    let v_group_key = self.group_node_key(self.workspace.focused_group_id());
                    if *node == vertical_tab_pin_toggle_node(v_group_key) {
                        self.toggle_vertical_strip_pinned();
                        outcome.handled = true;
                        outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                        return outcome;
                    }
                }

                // 点击右侧溢出下拉清单触发钮：展开/收起清单。
                if let Some(group_id) = self.resolve_overflow_button_node(*node) {
                    self.overflow_menu_group = if self.overflow_menu_group == Some(group_id) {
                        None
                    } else {
                        Some(group_id)
                    };
                    outcome.handled = true;
                    outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                    return outcome;
                }

                // 点击标签色彩组胶囊头：切换组折叠态（允许折叠包含激活标签的组）。
                if let Some((group_id, cg_id)) = self.resolve_color_group_header_node(*node) {
                    if self
                        .workspace
                        .toggle_color_group_collapsed(group_id, cg_id)
                        .is_ok()
                    {
                        outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                    }
                    outcome.handled = true;
                    return outcome;
                }

                // 点击 `+` 新建标签按钮：调用 delegate.create_default_content()。
                if let Some(group_id) = self.resolve_add_button_node(*node) {
                    if let Some(new_cid) = delegate.create_default_content() {
                        if self.workspace.add_tab(group_id, new_cid, false).is_ok() {
                            outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                        }
                    }
                    outcome.handled = true;
                    return outcome;
                }

                // 点击 `×` 关闭钮：经 `before_close` -> `close_tab` -> `ClosedTabHistory` -> `on_lifecycle_event` 闭环。
                if let Some((group_id, slot_id)) = self.resolve_close_node(*node) {
                    let will_replace = self
                        .workspace
                        .policy()
                        .last_tab_policy(self.workspace.is_main_window())
                        == LastTabPolicy::ReplaceWithDefault
                        && self.workspace.total_leaf_tab_count() <= 1;
                    let mut precreated_default = if will_replace {
                        delegate.create_default_content()
                    } else {
                        None
                    };
                    let mut fallback_seed = self.fallback_content_seed;
                    let close_result = {
                        let mut hook = DelegateCloseHook::new(delegate);
                        self.workspace.close_tab(group_id, slot_id, &mut hook, || {
                            if let Some(cid) = precreated_default.take() {
                                cid
                            } else {
                                fallback_seed = fallback_seed.saturating_add(1);
                                ContentId::new(fallback_seed)
                            }
                        })
                    };
                    self.fallback_content_seed = fallback_seed;
                    if let Ok(close_outcome) = close_result {
                        match close_outcome {
                            CloseTabOutcome::Closed { events, .. }
                            | CloseTabOutcome::ReplacedWithDefault { events, .. } => {
                                self.record_closed_events_to_history(&events, delegate);
                                for ev in &events {
                                    delegate.on_lifecycle_event(ev);
                                }
                                outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                            }
                            CloseTabOutcome::CloseWindowRequested { events, .. } => {
                                self.record_closed_events_to_history(&events, delegate);
                                for ev in &events {
                                    delegate.on_lifecycle_event(ev);
                                }
                                outcome.close_window_requested = true;
                                outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                            }
                            CloseTabOutcome::Cancelled { .. }
                            | CloseTabOutcome::PreventedLastTab { .. } => {}
                        }
                    }
                    outcome.handled = true;
                    return outcome;
                }

                // 点击 Tab 卡片主体：切换激活标签并聚焦窗格。
                if let Some((group_id, slot_id)) = self.resolve_tab_card_node(*node) {
                    if self.workspace.activate_tab(group_id, slot_id).is_ok() {
                        outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                    }
                    outcome.handled = true;
                    return outcome;
                }
            }
            AppEvent::Wheel { pos, delta, .. } => {
                if self.is_underlying_interaction_blocked() {
                    return outcome;
                }
                // 活跃 Tab 拖拽中滚动鼠标滚轮：实时切换嵌套层级。
                if self.tab_drag.is_some_and(|s| s.dragging) {
                    let step = if delta.y > 0.0 {
                        LevelStep::WheelUp
                    } else {
                        LevelStep::WheelDown
                    };
                    let update = {
                        let mut coord = self
                            .drag_coordinator
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        coord.step_level(step, 0.0)
                    };
                    if let Some(upd) = update {
                        self.apply_coordinator_update(&upd, delegate);
                        outcome.handled = true;
                        outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                    }
                    return outcome;
                }
                if let Some((group_id, rect)) = self.find_strip_containing(*pos) {
                    if let Some(group) = self.workspace.root().find_group(group_id) {
                        let items = self.build_tab_items(group, delegate);
                        let current = self.tab_scroll_offset(group_id);
                        let fused = self.is_shell_fused() && self.workspace.root().id() == group_id;
                        let layout = if fused {
                            compute_fused_title_bar_layout(
                                rect,
                                &items,
                                current,
                                self.config.min_tab_width,
                                self.config.max_tab_width,
                                self.config.allow_add_tab,
                                0.0,
                                self.config.caption_buttons.total_width(),
                            )
                            .tab_strip
                        } else {
                            WorkspaceTabStripLayout::compute(
                                rect,
                                &items,
                                current,
                                self.config.min_tab_width,
                                self.config.max_tab_width,
                                self.config.allow_add_tab,
                                false,
                            )
                        };
                        let next_scroll = layout.apply_wheel_scroll(*delta);
                        if (next_scroll - current).abs() > 1e-4 {
                            self.tab_scroll_offsets.insert(group_id, next_scroll);
                            outcome.handled = true;
                            outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                        }
                    }
                }
            }
            AppEvent::Key {
                key,
                pressed,
                modifiers,
            } => {
                let next_mods = WorkspaceDragModifiers {
                    ctrl: modifiers.ctrl,
                    alt: modifiers.alt,
                    shift: modifiers.shift,
                };
                let mods_changed = next_mods != self.current_modifiers;
                self.current_modifiers = next_mods;

                if *pressed && matches!(key, AppKey::Escape) {
                    let esc_ctx = EscCancelContext {
                        has_active_drag: self.tab_drag.is_some()
                            || self.docking_overlay_active
                            || self.multi_split_gutter_drag.is_some(),
                        has_open_popup: self.overflow_menu_group.is_some() || self.modal_active,
                        has_window_overlay: self.window_content_overlay_active,
                        has_pane_zoom: self.workspace.zoomed_group_id().is_some(),
                    };
                    if let Some(step) = EscCancelStep::resolve(&esc_ctx) {
                        match step {
                            EscCancelStep::CancelActiveDrag => {
                                self.cancel_shell_drag(DragCancelReason::EscapeKey);
                            }
                            EscCancelStep::CloseTopPopup => {
                                self.overflow_menu_group = None;
                                self.modal_active = false;
                            }
                            EscCancelStep::DismissWindowOverlay => {
                                self.window_content_overlay_active = false;
                            }
                            EscCancelStep::ExitPaneZoom => {
                                let _ = self.workspace.exit_zoom();
                            }
                        }
                        outcome.handled = true;
                        outcome.esc_step = Some(step);
                        outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                        return outcome;
                    }
                }

                // Ctrl+Shift+T：从内置 ClosedTabHistory 还原最新关闭的标签或嵌套工作台。
                if *pressed
                    && modifiers.ctrl
                    && modifiers.shift
                    && matches!(key, AppKey::Character('t' | 'T'))
                    && !self.is_underlying_interaction_blocked()
                    && self.reopen_last_closed(delegate)
                {
                    outcome.handled = true;
                    outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                    return outcome;
                }

                // 活跃 Tab 拖拽中的方向键层级导航与修饰键实时刷新。
                if self.tab_drag.is_some_and(|s| s.dragging) {
                    if *pressed {
                        let step = match key {
                            AppKey::Up | AppKey::Left => Some(LevelStep::ArrowUp),
                            AppKey::Down | AppKey::Right => Some(LevelStep::ArrowDown),
                            _ => None,
                        };
                        if let Some(step) = step {
                            let update = {
                                let mut coord = self
                                    .drag_coordinator
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner());
                                coord.step_level(step, 0.0)
                            };
                            if let Some(upd) = update {
                                self.apply_coordinator_update(&upd, delegate);
                                outcome.handled = true;
                                outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                                return outcome;
                            }
                        }
                    }
                    if mods_changed {
                        if let Some(session) = self.tab_drag {
                            let cursor = Point2D::new(
                                f64::from(session.current_pos.x),
                                f64::from(session.current_pos.y),
                            );
                            let update = {
                                let mut coord = self
                                    .drag_coordinator
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner());
                                coord.update_tab_drag(cursor, self.current_modifiers, 0.0)
                            };
                            if let Some(upd) = update {
                                self.apply_coordinator_update(&upd, delegate);
                                outcome.handled = true;
                                outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                            }
                        }
                    }
                }
            }
            AppEvent::OverlayDismissed { node } => {
                if let Some(group_id) = self.overflow_menu_group {
                    if self.overflow_popup_node_key(group_id) == *node {
                        self.overflow_menu_group = None;
                        outcome.handled = true;
                        outcome.dirty |= DirtyFlags::PAINT;
                    }
                }
            }
            _ => {}
        }

        // 静默读取一次 ctx 以保持签名一致并便于后续扩展窗口命令协同。
        let _ = ctx.window_focused;
        outcome
    }

    /// 渲染完整工作区窗口外壳（无自定义 `WindowContentOverlay` 内容时的便捷入口）。
    pub fn render<D: WorkspaceDelegate>(&mut self, ui: &mut ViewBuilder<'_>, delegate: &mut D) {
        self.render_with_overlay(ui, delegate, |_| {});
    }

    /// 渲染完整工作区窗口外壳，并在 `L3 WindowContentOverlay` 激活时通过 `render_overlay` 绘制全窗覆盖内容。
    ///
    /// 严格按照 6 级标准 Z 序插槽发射：
    /// `L0 WorkspacePane < L1 FusedTabStrip < L2 DockingOverlay < L3 WindowContentOverlay < L4 TitleBarControls < L5 ModalPopup`。
    pub fn render_with_overlay<D: WorkspaceDelegate>(
        &mut self,
        ui: &mut ViewBuilder<'_>,
        delegate: &mut D,
        render_overlay: impl FnOnce(&mut ViewBuilder<'_>),
    ) {
        self.flush_pending_split_commits();
        let _ = self.sync_chrome_collapse_clock(ui.ctx.elapsed_secs);
        self.strip_rects.clear();
        self.multi_split_bounds.clear();
        self.rendered_top_insets.clear();
        self.rendered_depth_tokens.clear();
        self.last_fused_layout = None;
        self.last_vertical_strip_layout = None;

        // 同步强制展开不变量（分屏 / 拖拽停靠期）。
        if self.is_split()
            || self.docking_overlay_active
            || self.tab_drag.is_some_and(|s| s.dragging)
        {
            self.chrome_collapse.force_expand();
        }

        let viewport = ui.viewport_rect();
        if viewport.width() > 1.0 && viewport.height() > 1.0 {
            self.last_viewport = viewport;
        }
        let fused = self.is_shell_fused();
        let blocked = self.is_underlying_interaction_blocked();
        let focused_window = ui.window_focused();
        let caption = self.config.caption_buttons.focused(focused_window);

        let full_bar_h = if fused {
            self.config.fused_title_bar_height
        } else {
            self.config.split_title_bar_height
        };
        let effective_bar_h = if fused && self.config.allow_chrome_collapse {
            self.chrome_collapse.visible_height(full_bar_h)
        } else {
            full_bar_h
        };
        let bar_opacity = if fused && self.config.allow_chrome_collapse {
            self.chrome_collapse.opacity()
        } else {
            1.0
        };

        // 根外壳容器：强制 `min_size = 0 + CLIP`。
        let mut shell_desc = RawNodeDesc::container()
            .column()
            .width(Dim::percent(100.0))
            .height(Dim::percent(100.0))
            .flags(NodeFlags::CLIP);
        shell_desc.min_width = Dim::px(0.0);
        shell_desc.min_height = Dim::px(0.0);

        let shell_root_key = self.config.base_key;
        // 若存在活跃阶段 2 实时停靠预览预测树，本帧直接渲染预测树以呈现真实让位与落点效果。
        let preview_overlay_spec = self.live_preview_mode.as_ref().map(|mode| match mode {
            LivePreviewRenderMode::SameWindowLiveContent {
                predicted_layout,
                animated_panes,
                preview_border_token,
                preview_border_alpha,
                preview_border_width_dp,
                ..
            } => (
                predicted_layout.clone(),
                animated_panes.clone(),
                *preview_border_token,
                *preview_border_alpha,
                *preview_border_width_dp,
            ),
            LivePreviewRenderMode::CrossWindowStructuralPreview {
                predicted_layout,
                animated_panes,
                preview_border_token,
                ..
            } => (
                predicted_layout.clone(),
                animated_panes.clone(),
                *preview_border_token,
                DEFAULT_PREVIEW_BORDER_ALPHA,
                DEFAULT_PREVIEW_BORDER_WIDTH_DP,
            ),
        });
        let root_tree = preview_overlay_spec
            .as_ref()
            .map(|(predicted, ..)| predicted.clone())
            .unwrap_or_else(|| self.workspace.root().clone());
        let zoomed_group = if preview_overlay_spec.is_some() {
            None
        } else {
            self.workspace.zoomed_group_id()
        };

        let vertical_tabs = self.workspace.policy().vertical_tabs;
        let v_strip_w = if vertical_tabs {
            self.workspace.policy().effective_vertical_strip_width_dp()
        } else {
            0.0
        };
        let v_pinned = self.workspace.policy().vertical_strip_pinned;
        let v_focused_group_id = self.workspace.focused_group_id();

        ui.container(shell_root_key, shell_desc, |root_ui| {
            if vertical_tabs {
                if fused {
                    // 单窗格垂直栏融合态：左侧全高垂直栏（左上角预留菜单/工作空间槽位），右侧顶部为拖动区 + 窗口控制钮。
                    let mut split_row_desc = RawNodeDesc::container()
                        .row()
                        .width(Dim::percent(100.0))
                        .height(Dim::percent(100.0))
                        .flags(NodeFlags::CLIP);
                    split_row_desc.min_width = Dim::px(0.0);
                    split_row_desc.min_height = Dim::px(0.0);

                    root_ui.container(mix_key(shell_root_key, 0x5652_4F57), split_row_desc, |row_ui| {
                        if let Some(v_group) = root_tree.find_group(v_focused_group_id) {
                            let group_key = self.group_node_key(v_group.id);
                            let strip_key = self.tab_strip_node_key(v_group.id);
                            let items = self.build_tab_items(v_group, delegate);
                            let scroll_y = self.tab_scroll_offset(v_group.id);
                            let v_rect = Rect::new(0.0, 0.0, v_strip_w, viewport.height().max(1.0));
                            self.strip_rects.insert(v_group.id, v_rect);
                            self.last_vertical_strip_layout = Some(VerticalTabStripLayout::compute(
                                v_rect,
                                &items,
                                scroll_y,
                                self.config.allow_add_tab,
                                !v_pinned,
                                true,
                                true,
                            ));
                            let mut v_widget = VerticalTabStripWidget::new(group_key, items);
                            v_widget.scroll_y = scroll_y;
                            v_widget.collapsed = !v_pinned;
                            v_widget.is_pinned = v_pinned;
                            v_widget.hover_flyout_open = !v_pinned && self.vertical_hover_flyout;
                            v_widget.flyout_width = self.workspace.policy().clamped_vertical_strip_width_dp();
                            v_widget.allow_add = self.config.allow_add_tab;
                            v_widget.show_top_slot = true;
                            v_widget.show_pin_toggle = true;
                            v_widget.insert_indicator_y = self.vertical_insert_indicator_y;
                            v_widget.interaction_blocked = blocked;
                            let mut v_desc = RawNodeDesc::container()
                                .width(Dim::px(v_strip_w))
                                .height(Dim::percent(100.0))
                                .flags(NodeFlags::CLIP);
                            v_desc.flex_shrink = 0.0;
                            v_desc.min_width = Dim::px(0.0);
                            v_desc.min_height = Dim::px(0.0);
                            row_ui.add_with_layout(strip_key, v_desc, v_widget);
                        }

                        let mut right_col_desc = RawNodeDesc::container()
                            .column()
                            .flex_grow(1.0)
                            .height(Dim::percent(100.0))
                            .flags(NodeFlags::CLIP);
                        right_col_desc.min_width = Dim::px(0.0);
                        right_col_desc.min_height = Dim::px(0.0);
                        row_ui.container(mix_key(shell_root_key, 0x5652_434F), right_col_desc, |right_ui| {
                            let right_w = (viewport.width() - v_strip_w).max(1.0);
                            right_ui.register_title_bar_binding(
                                TITLE_BAR_DRAG_ID,
                                caption.minimize_id,
                                caption.maximize_id,
                                caption.close_id,
                                false,
                            );
                            let mut bar_desc = RawNodeDesc::container()
                                .row()
                                .width(Dim::percent(100.0))
                                .height(Dim::px(effective_bar_h))
                                .flags(NodeFlags::CLIP);
                            bar_desc.flex_shrink = 0.0;
                            bar_desc.min_width = Dim::px(0.0);
                            bar_desc.min_height = Dim::px(0.0);
                            right_ui.container(TITLE_BAR_DRAG_ID, bar_desc, |bar| {
                                if effective_bar_h > 1.0 {
                                    let caption_w = caption.total_width();
                                    let caption_desc = RawNodeDesc::container().row().absolute().bounds(
                                        (right_w - caption_w).max(0.0),
                                        0.0,
                                        caption_w,
                                        effective_bar_h,
                                    );
                                    let caption_aligned = caption.height(effective_bar_h.max(24.0));
                                    bar.container(
                                        mix_key(TITLE_BAR_DRAG_ID, 0x4341_5054),
                                        caption_desc,
                                        |cap| {
                                            cap.window_caption_buttons(
                                                mix_key(TITLE_BAR_DRAG_ID, 0x4342_544E),
                                                caption_aligned,
                                            );
                                        },
                                    );
                                }
                            });

                            let mut body_desc = RawNodeDesc::container()
                                .column()
                                .width(Dim::percent(100.0))
                                .flex_grow(1.0)
                                .flags(NodeFlags::CLIP);
                            body_desc.min_width = Dim::px(0.0);
                            body_desc.min_height = Dim::px(0.0);
                            let body_rect = Rect::new(
                                v_strip_w,
                                effective_bar_h,
                                right_w,
                                (viewport.height() - effective_bar_h).max(1.0),
                            );
                            right_ui.container(mix_key(shell_root_key, 0x424F_4459), body_desc, |body_ui| {
                                self.render_layout_node(
                                    body_ui,
                                    &root_tree,
                                    body_rect,
                                    0,
                                    effective_bar_h,
                                    true,
                                    blocked,
                                    delegate,
                                );
                            });
                        });
                    });
                } else {
                    // 多窗格 N 路分屏垂直栏态：顶部标准标题栏，下方左侧垂直栏展示聚焦/主窗格，其余窗格保持紧凑水平条。
                    let active_cid = self.active_focused_content_id();
                    let title = delegate.window_title(active_cid);
                    let mut tb_desc = TitleBarDesc::new(title);
                    tb_desc.height = self.config.split_title_bar_height;
                    tb_desc.show_minimize = caption.show_minimize;
                    tb_desc.show_maximize = caption.show_maximize;
                    tb_desc.show_close = caption.show_close;
                    tb_desc.minimize_id = caption.minimize_id;
                    tb_desc.maximize_id = caption.maximize_id;
                    tb_desc.close_id = caption.close_id;
                    root_ui.title_bar_with(tb_desc);

                    let mut split_row_desc = RawNodeDesc::container()
                        .row()
                        .width(Dim::percent(100.0))
                        .flex_grow(1.0)
                        .flags(NodeFlags::CLIP);
                    split_row_desc.min_width = Dim::px(0.0);
                    split_row_desc.min_height = Dim::px(0.0);
                    let content_h = (viewport.height() - effective_bar_h).max(1.0);
                    let right_w = (viewport.width() - v_strip_w).max(1.0);

                    root_ui.container(mix_key(shell_root_key, 0x5652_4F57), split_row_desc, |row_ui| {
                        if let Some(v_group) = root_tree.find_group(v_focused_group_id) {
                            let group_key = self.group_node_key(v_group.id);
                            let strip_key = self.tab_strip_node_key(v_group.id);
                            let items = self.build_tab_items(v_group, delegate);
                            let scroll_y = self.tab_scroll_offset(v_group.id);
                            let v_rect = Rect::new(0.0, effective_bar_h, v_strip_w, content_h);
                            self.strip_rects.insert(v_group.id, v_rect);
                            self.last_vertical_strip_layout = Some(VerticalTabStripLayout::compute(
                                v_rect,
                                &items,
                                scroll_y,
                                self.config.allow_add_tab,
                                !v_pinned,
                                false,
                                true,
                            ));
                            let mut v_widget = VerticalTabStripWidget::new(group_key, items);
                            v_widget.scroll_y = scroll_y;
                            v_widget.collapsed = !v_pinned;
                            v_widget.is_pinned = v_pinned;
                            v_widget.hover_flyout_open = !v_pinned && self.vertical_hover_flyout;
                            v_widget.flyout_width = self.workspace.policy().clamped_vertical_strip_width_dp();
                            v_widget.allow_add = self.config.allow_add_tab;
                            v_widget.show_top_slot = false;
                            v_widget.show_pin_toggle = true;
                            v_widget.insert_indicator_y = self.vertical_insert_indicator_y;
                            v_widget.interaction_blocked = blocked;
                            let mut v_desc = RawNodeDesc::container()
                                .width(Dim::px(v_strip_w))
                                .height(Dim::percent(100.0))
                                .flags(NodeFlags::CLIP);
                            v_desc.flex_shrink = 0.0;
                            v_desc.min_width = Dim::px(0.0);
                            v_desc.min_height = Dim::px(0.0);
                            row_ui.add_with_layout(strip_key, v_desc, v_widget);
                        }

                        let mut body_desc = RawNodeDesc::container()
                            .column()
                            .flex_grow(1.0)
                            .height(Dim::percent(100.0))
                            .flags(NodeFlags::CLIP);
                        body_desc.min_width = Dim::px(0.0);
                        body_desc.min_height = Dim::px(0.0);
                        let body_rect = Rect::new(v_strip_w, effective_bar_h, right_w, content_h);
                        row_ui.container(mix_key(shell_root_key, 0x424F_4459), body_desc, |body_ui| {
                            if let Some(zoom_id) = zoomed_group {
                                if let Some(group) = root_tree.find_group(zoom_id) {
                                    let depth = root_tree.group_nesting_depth(zoom_id).unwrap_or(0);
                                    self.render_tab_group(
                                        body_ui,
                                        group,
                                        body_rect,
                                        depth,
                                        effective_bar_h,
                                        depth == 0 && group.id == v_focused_group_id,
                                        blocked,
                                        delegate,
                                    );
                                    return;
                                }
                            }
                            self.render_layout_node(
                                body_ui,
                                &root_tree,
                                body_rect,
                                0,
                                effective_bar_h,
                                false,
                                blocked,
                                delegate,
                            );
                        });
                    });
                }
            } else {
            // ----------------------------------------------------------------
            // L1 + L4：顶栏（单窗格壳层融合 或 分屏标准标题栏）
            // ----------------------------------------------------------------
            if fused {
                if let LayoutNode::TabGroup(root_group) = &root_tree {
                    let group_key = self.group_node_key(root_group.id);
                    let strip_key = self.tab_strip_node_key(root_group.id);
                    let items = self.build_tab_items(root_group, delegate);
                    let scroll_x = self.tab_scroll_offset(root_group.id);
                    let bar_rect = Rect::new(0.0, 0.0, viewport.width().max(1.0), effective_bar_h);
                    let fused_layout = compute_fused_title_bar_layout(
                        bar_rect,
                        &items,
                        scroll_x,
                        self.config.min_tab_width,
                        self.config.max_tab_width,
                        self.config.allow_add_tab,
                        0.0,
                        caption.total_width(),
                    );
                    self.last_fused_layout = Some(fused_layout);
                    self.strip_rects.insert(root_group.id, bar_rect);

                    // 注册标题栏冒泡兜底：双击空白拖动带触发 `ToggleMaximize`，按压拖动触发 `StartDrag`。
                    root_ui.register_title_bar_binding(
                        TITLE_BAR_DRAG_ID,
                        caption.minimize_id,
                        caption.maximize_id,
                        caption.close_id,
                        false,
                    );

                    let mut fused_bar_desc = RawNodeDesc::container()
                        .row()
                        .width(Dim::percent(100.0))
                        .height(Dim::px(effective_bar_h))
                        .flags(NodeFlags::CLIP);
                    fused_bar_desc.min_width = Dim::px(0.0);
                    fused_bar_desc.min_height = Dim::px(0.0);
                    fused_bar_desc.flex_shrink = 0.0;

                    root_ui.container(TITLE_BAR_DRAG_ID, fused_bar_desc, |bar| {
                        // L1 融合标签条 + 严格互补的空白拖动区。
                        let mut strip_widget = WorkspaceTabStripWidget::fused(
                            group_key,
                            items,
                            caption.total_width(),
                            TITLE_BAR_DRAG_ID,
                        );
                        strip_widget.scroll_x = scroll_x;
                        strip_widget.min_tab_width = self.config.min_tab_width;
                        strip_widget.max_tab_width = self.config.max_tab_width;
                        strip_widget.allow_add = self.config.allow_add_tab;
                        strip_widget.opacity = bar_opacity;
                        strip_widget.interaction_blocked = blocked;

                        let strip_layout_desc = RawNodeDesc::container()
                            .absolute()
                            .inset(Edges::all(0.0))
                            .width(Dim::percent(100.0))
                            .height(Dim::px(effective_bar_h));
                        bar.add_with_layout(strip_key, strip_layout_desc, strip_widget);

                        // L4 系统窗口控制按钮组（贴齐右上角，始终位于 L3 内容覆盖层之上）。
                        if effective_bar_h > 1.0 {
                            let caption_w = caption.total_width();
                            let caption_desc = RawNodeDesc::container().row().absolute().bounds(
                                (viewport.width() - caption_w).max(0.0),
                                0.0,
                                caption_w,
                                effective_bar_h,
                            );
                            let caption_aligned = caption.height(effective_bar_h.max(24.0));
                            bar.container(
                                mix_key(TITLE_BAR_DRAG_ID, 0x4341_5054),
                                caption_desc,
                                |cap| {
                                    cap.window_caption_buttons(
                                        mix_key(TITLE_BAR_DRAG_ID, 0x4342_544E),
                                        caption_aligned,
                                    );
                                },
                            );
                        }
                    });
                }
            } else {
                // 非融合态（多窗格分屏或配置关闭融合）：退回标准标题栏，各窗格自带内嵌标签栏。
                let active_cid = self.active_focused_content_id();
                let title = delegate.window_title(active_cid);
                let mut tb_desc = TitleBarDesc::new(title);
                tb_desc.height = self.config.split_title_bar_height;
                tb_desc.show_minimize = caption.show_minimize;
                tb_desc.show_maximize = caption.show_maximize;
                tb_desc.show_close = caption.show_close;
                tb_desc.minimize_id = caption.minimize_id;
                tb_desc.maximize_id = caption.maximize_id;
                tb_desc.close_id = caption.close_id;
                root_ui.title_bar_with(tb_desc);
            }

            // ----------------------------------------------------------------
            // L0：工作区内容主体（递归渲染 LayoutNode，强制 min_size = 0 + CLIP）
            // ----------------------------------------------------------------
            let mut body_desc = RawNodeDesc::container()
                .column()
                .width(Dim::percent(100.0))
                .flex_grow(1.0)
                .flags(NodeFlags::CLIP);
            body_desc.min_width = Dim::px(0.0);
            body_desc.min_height = Dim::px(0.0);
            body_desc.flex_shrink = 1.0;

            let body_rect = Rect::new(
                0.0,
                effective_bar_h,
                viewport.width().max(1.0),
                (viewport.height() - effective_bar_h).max(1.0),
            );

            root_ui.container(mix_key(shell_root_key, 0x424F_4459), body_desc, |body_ui| {
                // 若存在 Pane Zoom 放大态，仅全幅渲染该目标标签组。
                if let Some(zoom_id) = zoomed_group {
                    if let Some(group) = root_tree.find_group(zoom_id) {
                        let depth = root_tree.group_nesting_depth(zoom_id).unwrap_or(0);
                        self.render_tab_group(
                            body_ui,
                            group,
                            body_rect,
                            depth,
                            effective_bar_h,
                            fused && depth == 0 && root_tree.id() == group.id,
                            blocked,
                            delegate,
                        );
                        return;
                    }
                }
                self.render_layout_node(
                    body_ui,
                    &root_tree,
                    body_rect,
                    0,
                    effective_bar_h,
                    fused,
                    blocked,
                    delegate,
                );
            });

            }

            // ----------------------------------------------------------------
            // L2：DockingOverlay 实时预览落点高亮边框（淡强调色 / Alt 嵌套紫色）
            // ----------------------------------------------------------------
            if let Some((_, animated_panes, border_token, border_alpha, border_width)) =
                &preview_overlay_spec
            {
                let z_dock = WorkspaceZLayer::DockingOverlay.z_base();
                for (idx, pane) in animated_panes
                    .iter()
                    .filter(|p| p.is_preview_target)
                    .enumerate()
                {
                    let r = pane.current_rect;
                    let border_desc = RawNodeDesc::container()
                        .absolute()
                        .bounds(
                            r.x as f32,
                            r.y as f32,
                            (r.width as f32).max(1.0),
                            (r.height as f32).max(1.0),
                        )
                        .z_index(i32::from(z_dock));
                    root_ui.add_with_layout(
                        mix_key(
                            shell_root_key ^ 0x4C50_5256,
                            idx as u64 ^ pane.group_id.raw(),
                        ),
                        border_desc,
                        LivePreviewBorderWidget {
                            border_token: *border_token,
                            border_width: *border_width,
                            alpha: *border_alpha,
                            z: z_dock,
                        },
                    );
                }
            }

            // ----------------------------------------------------------------
            // L3：WindowContentOverlay（位于 L0/L1/L2 之上、L4 窗口控制钮之下）
            // ----------------------------------------------------------------
            if self.window_content_overlay_active {
                let overlay_rect = Rect::new(
                    0.0,
                    0.0,
                    viewport.width().max(1.0),
                    viewport.height().max(1.0),
                );
                let overlay_container = RawNodeDesc::container()
                    .column()
                    .absolute()
                    .bounds(
                        overlay_rect.origin.x,
                        overlay_rect.origin.y,
                        overlay_rect.width(),
                        overlay_rect.height(),
                    )
                    .z_index(i32::from(WorkspaceZLayer::WindowContentOverlay.z_base()))
                    .flags(NodeFlags::CLIP);

                root_ui.container(
                    mix_key(shell_root_key, 0x4F56_4C59),
                    overlay_container,
                    |ov| {
                        let scrim_desc = RawNodeDesc::container()
                            .absolute()
                            .inset(Edges::all(0.0))
                            .width(Dim::percent(100.0))
                            .height(Dim::percent(100.0));
                        ov.add_with_layout(
                            WORKSPACE_CONTENT_OVERLAY_NODE_KEY,
                            scrim_desc,
                            WorkspaceContentOverlayScrim::default(),
                        );
                        render_overlay(ov);
                    },
                );
            }

            // ----------------------------------------------------------------
            // L5：窄分屏标签溢出下拉清单浮层（挂载于 OverlayManager 顶层）
            // ----------------------------------------------------------------
            if let Some(ov_group_id) = self.overflow_menu_group {
                if let Some(group) = root_tree.find_group(ov_group_id) {
                    let group_key = self.group_node_key(ov_group_id);
                    let popup_key = self.overflow_popup_node_key(ov_group_id);
                    let anchor_key = workspace_tab_overflow_node(group_key);
                    let items = self.build_tab_items(group, delegate);
                    let row_h = 30.0;
                    let popup_w = 220.0;
                    let popup_h = (items.len() as f32 * row_h + 12.0).clamp(44.0, 320.0);
                    let strip_r = self
                        .strip_rects
                        .get(&ov_group_id)
                        .copied()
                        .unwrap_or_else(|| Rect::new(0.0, effective_bar_h, 300.0, 36.0));
                    let popup_x = (strip_r.max().x - popup_w)
                        .clamp(4.0, (viewport.width() - popup_w - 4.0).max(4.0));
                    let popup_y =
                        (strip_r.max().y + 4.0).min((viewport.height() - popup_h - 4.0).max(4.0));
                    let popup_bounds = Rect::new(popup_x, popup_y, popup_w, popup_h);
                    let entry = OverlayEntry::menu(popup_key, anchor_key, popup_bounds);

                    root_ui.overlay_layer(popup_key, entry, |menu_ui| {
                        let mut list_desc = RawNodeDesc::container()
                            .column()
                            .width(Dim::percent(100.0))
                            .height(Dim::percent(100.0))
                            .padding(Edges::all(6.0))
                            .gap(2.0)
                            .flags(NodeFlags::CLIP);
                        list_desc.min_width = Dim::px(0.0);
                        list_desc.min_height = Dim::px(0.0);
                        menu_ui.container(mix_key(popup_key, 1), list_desc, |list| {
                            for item in &items {
                                let item_key =
                                    workspace_overflow_item_node(group_key, item.slot_id);
                                let btn = ButtonDesc::list_item(item.title.clone(), item.active);
                                list.button(item_key, btn);
                            }
                        });
                    });
                }
            }

            // ----------------------------------------------------------------
            // L5：顶层拖拽反馈胶囊（DragFeedbackHud，严格非交互穿透）
            // ----------------------------------------------------------------
            if let Some(hud_spec) = self.active_hud_spec.clone() {
                let hud_layout = build_drag_hud_layout(&hud_spec);
                let hud_rect = self.active_hud_rect.unwrap_or_else(|| {
                    let cursor = self
                        .last_pointer_pos
                        .unwrap_or(Vec2::new(viewport.width() * 0.5, viewport.height() * 0.5));
                    position_drag_hud_rect(
                        cursor,
                        hud_layout.preferred_size,
                        &[viewport],
                        DRAG_HUD_CURSOR_OFFSET,
                    )
                });
                let hud_z = WorkspaceZLayer::ModalPopup.z_base();
                let hud_desc = RawNodeDesc::container()
                    .absolute()
                    .bounds(
                        hud_rect.origin.x,
                        hud_rect.origin.y,
                        hud_rect.width().max(1.0),
                        hud_rect.height().max(1.0),
                    )
                    .z_index(i32::from(hud_z));
                root_ui.add_with_layout(
                    mix_key(shell_root_key, 0x4448_5544),
                    hud_desc,
                    DragFeedbackHudOverlayWidget {
                        spec: hud_spec,
                        z: hud_z,
                    },
                );
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn render_layout_node<D: WorkspaceDelegate>(
        &mut self,
        ui: &mut ViewBuilder<'_>,
        node: &LayoutNode,
        bounds: Rect,
        depth: usize,
        inherited_top_inset: f32,
        is_root_fused: bool,
        interaction_blocked: bool,
        delegate: &mut D,
    ) {
        match node {
            LayoutNode::TabGroup(group) => {
                self.render_tab_group(
                    ui,
                    group,
                    bounds,
                    depth,
                    inherited_top_inset,
                    is_root_fused,
                    interaction_blocked,
                    delegate,
                );
            }
            LayoutNode::Split(split) => {
                self.render_split_node(
                    ui,
                    split,
                    bounds,
                    depth,
                    inherited_top_inset,
                    interaction_blocked,
                    delegate,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_split_node<D: WorkspaceDelegate>(
        &mut self,
        ui: &mut ViewBuilder<'_>,
        split: &SplitNode,
        bounds: Rect,
        depth: usize,
        inherited_top_inset: f32,
        interaction_blocked: bool,
        delegate: &mut D,
    ) {
        let is_horizontal = split.orientation == SplitOrientation::Horizontal;
        let split_key = self.split_node_key(split.id);
        let min_ratio = self.workspace.policy().min_split_ratio as f32;
        let max_ratio = self.workspace.policy().max_split_ratio as f32;
        let min_extent = self.workspace.policy().min_pane_extent as f32;

        // 2 路分屏直接使用受控 `SplitPane`；3 路及以上展平分屏递归等权/按权重排布并强制 `min_size = 0 + CLIP`。
        if split.children.len() == 2 {
            let ratio = split.weights.first().copied().unwrap_or(0.5) as f32;
            let mut pane = if is_horizontal {
                SplitPane::horizontal()
            } else {
                SplitPane::vertical()
            };
            pane = pane
                .with_ratio(ratio)
                .with_min_ratio(min_ratio)
                .with_max_ratio(max_ratio)
                .with_minimums(min_extent, min_extent);

            if !interaction_blocked {
                let commits = Arc::clone(&self.pending_split_commits);
                let split_id = split.id;
                pane = pane.on_ratio_commit(move |committed| {
                    commits
                        .lock()
                        .expect("split commit lock")
                        .push(PendingSplitCommit {
                            split_id,
                            divider_index: 0,
                            new_first_ratio: f64::from(committed),
                        });
                });
            }

            let (first_rect, second_rect) = if is_horizontal {
                let first_w = (bounds.width() * ratio).max(1.0);
                let second_w = (bounds.width() - first_w).max(1.0);
                (
                    Rect::new(bounds.origin.x, bounds.origin.y, first_w, bounds.height()),
                    Rect::new(
                        bounds.origin.x + first_w,
                        bounds.origin.y,
                        second_w,
                        bounds.height(),
                    ),
                )
            } else {
                let first_h = (bounds.height() * ratio).max(1.0);
                let second_h = (bounds.height() - first_h).max(1.0);
                (
                    Rect::new(bounds.origin.x, bounds.origin.y, bounds.width(), first_h),
                    Rect::new(
                        bounds.origin.x,
                        bounds.origin.y + first_h,
                        bounds.width(),
                        second_h,
                    ),
                )
            };

            let first_child = &split.children[0];
            let second_child = &split.children[1];
            let shared = std::cell::RefCell::new((self, delegate));
            ui.split_pane_with(
                split_key,
                pane,
                |first_ui| {
                    let (shell, del) = &mut *shared.borrow_mut();
                    shell.render_layout_node(
                        first_ui,
                        first_child,
                        first_rect,
                        depth,
                        inherited_top_inset,
                        false,
                        interaction_blocked,
                        *del,
                    );
                },
                |second_ui| {
                    let (shell, del) = &mut *shared.borrow_mut();
                    shell.render_layout_node(
                        second_ui,
                        second_child,
                        second_rect,
                        depth,
                        inherited_top_inset,
                        false,
                        interaction_blocked,
                        *del,
                    );
                },
            );
            return;
        }

        // N 路展平分屏（N >= 3）：在每对相邻子窗格 `(i, i + 1)` 之间真实发射可拖拽分隔条热区，并回写 `commit_split_weights`。
        self.multi_split_bounds
            .insert(split.id, (bounds, is_horizontal));
        let mut container_desc = if is_horizontal {
            RawNodeDesc::container().row()
        } else {
            RawNodeDesc::container().column()
        };
        container_desc = container_desc
            .width(Dim::percent(100.0))
            .height(Dim::percent(100.0))
            .flags(NodeFlags::CLIP);
        container_desc.min_width = Dim::px(0.0);
        container_desc.min_height = Dim::px(0.0);

        let child_count = split.children.len();
        let gutter_count = child_count.saturating_sub(1);
        let gutter_total = gutter_count as f32 * MULTI_SPLIT_GUTTER_SIZE;
        let usable_extent = if is_horizontal {
            (bounds.width() - gutter_total).max(1.0)
        } else {
            (bounds.height() - gutter_total).max(1.0)
        };

        ui.container(split_key, container_desc, |split_ui| {
            let mut cursor = 0.0_f32;
            for (idx, (child, &weight)) in
                split.children.iter().zip(split.weights.iter()).enumerate()
            {
                let w_f32 = weight as f32;
                let child_rect = if is_horizontal {
                    let cw = (usable_extent * w_f32).max(1.0);
                    let r = Rect::new(
                        bounds.origin.x + cursor,
                        bounds.origin.y,
                        cw,
                        bounds.height(),
                    );
                    cursor += cw;
                    r
                } else {
                    let ch = (usable_extent * w_f32).max(1.0);
                    let r = Rect::new(
                        bounds.origin.x,
                        bounds.origin.y + cursor,
                        bounds.width(),
                        ch,
                    );
                    cursor += ch;
                    r
                };

                let mut slot_desc = RawNodeDesc::container().column().flags(NodeFlags::CLIP);
                slot_desc.min_width = Dim::px(0.0);
                slot_desc.min_height = Dim::px(0.0);
                slot_desc.flex_grow = w_f32.max(0.0);
                slot_desc.flex_shrink = 1.0;
                slot_desc.flex_basis = Dim::px(0.0);

                split_ui.container(mix_key(split_key, idx as u64 + 1), slot_desc, |child_ui| {
                    self.render_layout_node(
                        child_ui,
                        child,
                        child_rect,
                        depth,
                        inherited_top_inset,
                        false,
                        interaction_blocked,
                        delegate,
                    );
                });

                // 在相邻子窗格 `(idx, idx + 1)` 之间插入真实可拖拽分隔条热区。
                if idx + 1 < child_count {
                    cursor += MULTI_SPLIT_GUTTER_SIZE;
                    let gutter_key = self.multi_split_gutter_node_key(split.id, idx);
                    let is_active = self
                        .multi_split_gutter_drag
                        .as_ref()
                        .is_some_and(|d| d.split_id == split.id && d.divider_index == idx);
                    let mut gutter_desc = if is_horizontal {
                        RawNodeDesc::container()
                            .width(Dim::px(MULTI_SPLIT_GUTTER_SIZE))
                            .height(Dim::percent(100.0))
                    } else {
                        RawNodeDesc::container()
                            .width(Dim::percent(100.0))
                            .height(Dim::px(MULTI_SPLIT_GUTTER_SIZE))
                    };
                    gutter_desc.flex_shrink = 0.0;
                    split_ui.add_with_layout(
                        gutter_key,
                        gutter_desc,
                        MultiSplitGutterWidget {
                            horizontal: is_horizontal,
                            active: is_active,
                            interaction_blocked,
                        },
                    );
                }
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn render_tab_group<D: WorkspaceDelegate>(
        &mut self,
        ui: &mut ViewBuilder<'_>,
        group: &TabGroupNode,
        bounds: Rect,
        depth: usize,
        inherited_top_inset: f32,
        fused_in_title_bar: bool,
        interaction_blocked: bool,
        delegate: &mut D,
    ) {
        let group_key = self.group_node_key(group.id);
        let is_focused = self.workspace.focused_group_id() == group.id;
        let hosted_in_vertical_strip = self.workspace.policy().vertical_tabs
            && depth == 0
            && self.workspace.focused_group_id() == group.id;
        let omit_horizontal_strip = fused_in_title_bar || hosted_in_vertical_strip;
        let own_header_h = if omit_horizontal_strip {
            0.0
        } else {
            self.config.embedded_tab_bar_height
        };
        let metrics = NestedFrameMetrics::resolve(depth, inherited_top_inset, own_header_h);
        self.rendered_top_insets
            .insert(group.id, metrics.child_top_inset);
        self.rendered_depth_tokens.insert(group.id, metrics);

        let mut pane_desc = RawNodeDesc::container()
            .column()
            .width(Dim::percent(100.0))
            .height(Dim::percent(100.0))
            .flags(NodeFlags::CLIP);
        pane_desc.min_width = Dim::px(0.0);
        pane_desc.min_height = Dim::px(0.0);

        ui.container(group_key, pane_desc, |pane_ui| {
            // 窗格背景与聚焦轻量高亮边框（按嵌套深度递进主题 Token）。
            let frame_desc = RawNodeDesc::container()
                .absolute()
                .inset(Edges::all(0.0))
                .width(Dim::percent(100.0))
                .height(Dim::percent(100.0));
            pane_ui.add_with_layout(
                mix_key(group_key, 0x4652_414D),
                frame_desc,
                WorkspacePaneFrameWidget::new(depth, is_focused),
            );

            // 非融合态：发射窗格内嵌标签栏（支持 100..=240dp 钳制、横向滚动与右侧溢出清单）。
            if !omit_horizontal_strip {
                let items = self.build_tab_items(group, delegate);
                let scroll_x = self.tab_scroll_offset(group.id);
                let strip_rect = Rect::new(
                    bounds.origin.x,
                    bounds.origin.y,
                    bounds.width().max(1.0),
                    own_header_h,
                );
                self.strip_rects.insert(group.id, strip_rect);

                let mut strip_widget = WorkspaceTabStripWidget::embedded(group_key, items);
                strip_widget.scroll_x = scroll_x;
                strip_widget.min_tab_width = self.config.min_tab_width;
                strip_widget.max_tab_width = self.config.max_tab_width;
                strip_widget.allow_add = self.config.allow_add_tab;
                strip_widget.interaction_blocked = interaction_blocked;

                let mut strip_desc = RawNodeDesc::container()
                    .width(Dim::percent(100.0))
                    .height(Dim::px(own_header_h))
                    .flags(NodeFlags::CLIP);
                strip_desc.min_width = Dim::px(0.0);
                strip_desc.min_height = Dim::px(0.0);
                strip_desc.flex_shrink = 0.0;
                pane_ui.add_with_layout(
                    self.tab_strip_node_key(group.id),
                    strip_desc,
                    strip_widget,
                );
            }

            // 窗格内容区：严格 `min_size = 0 + CLIP`。
            let mut content_desc = RawNodeDesc::container()
                .column()
                .width(Dim::percent(100.0))
                .flex_grow(1.0)
                .flags(NodeFlags::CLIP);
            content_desc.min_width = Dim::px(0.0);
            content_desc.min_height = Dim::px(0.0);
            content_desc.flex_shrink = 1.0;

            let content_bounds = Rect::new(
                bounds.origin.x,
                bounds.origin.y + own_header_h,
                bounds.width().max(1.0),
                (bounds.height() - own_header_h).max(1.0),
            );

            let active_slot = group
                .active_slot
                .and_then(|sid| group.find_slot(sid))
                .or_else(|| group.slots.first());

            if let Some(slot) = active_slot {
                match &slot.kind {
                    TabSlotKind::Page(content_id) => {
                        let mount_key = Self::stable_content_mount_key(*content_id);
                        let render_ctx = WorkspaceContentRenderContext {
                            window_id: self.workspace.window_id(),
                            group_id: group.id,
                            slot_id: slot.id,
                            content_id: *content_id,
                            is_focused_pane: is_focused,
                            nesting_depth: depth,
                            top_inset: metrics.child_top_inset,
                            mount_key,
                        };
                        // 关键不变量：脱离父级容器作用域，直接以 `ContentId` 派生稳定根作用域挂载，
                        // 保证同窗内跨组/分屏迁移时 `WidgetStateStore` 局部状态 100% 零重建。
                        pane_ui.container(
                            mix_key(group_key, 0x434F_4E54),
                            content_desc,
                            |content_ui| {
                                content_ui.unscoped(|unscoped_ui| {
                                    unscoped_ui.scope(mount_key, |scoped_ui| {
                                        delegate.render_content(
                                            *content_id,
                                            &render_ctx,
                                            scoped_ui,
                                        );
                                    });
                                });
                            },
                        );
                    }
                    TabSlotKind::Nested(sub_tree) => {
                        // 嵌套工作台：自动递增深度并级联传递累计 `top_inset` 避让外层标题栏。
                        pane_ui.container(
                            mix_key(group_key, 0x4E45_5354),
                            content_desc,
                            |nested_ui| {
                                self.render_layout_node(
                                    nested_ui,
                                    sub_tree,
                                    content_bounds,
                                    depth + 1,
                                    metrics.child_top_inset,
                                    false,
                                    interaction_blocked,
                                    delegate,
                                );
                            },
                        );
                    }
                }
            }
        });
    }

    fn build_tab_items<D: WorkspaceDelegate>(
        &self,
        group: &TabGroupNode,
        delegate: &D,
    ) -> Vec<WorkspaceTabVisualItem> {
        group
            .slots
            .iter()
            .map(|slot| {
                let active = group.active_slot == Some(slot.id);
                let color_group = slot
                    .color_group_id
                    .and_then(|cg_id| group.find_color_group(cg_id))
                    .map(|cg| WorkspaceTabColorGroupTag {
                        color_group_id: cg.id.raw(),
                        title: cg.title.clone(),
                        rgba: cg.color.rgba(false),
                        collapsed: cg.collapsed,
                    });
                match &slot.kind {
                    TabSlotKind::Page(cid) => {
                        let meta = delegate.tab_meta(*cid);
                        WorkspaceTabVisualItem {
                            slot_id: slot.id.raw(),
                            title: slot.custom_title.clone().unwrap_or(meta.title),
                            active,
                            pinned: slot.pinned,
                            closable: meta.closable && !slot.pinned,
                            is_nested: false,
                            dirty: meta.dirty,
                            badge: meta.badge,
                            color_group,
                        }
                    }
                    TabSlotKind::Nested(sub_tree) => {
                        let title = slot.custom_title.clone().unwrap_or_else(|| {
                            let first_title = sub_tree
                                .collect_content_ids()
                                .into_iter()
                                .next()
                                .map(|cid| delegate.tab_meta(cid).title);
                            format_unnamed_nested_title(
                                first_title.as_deref(),
                                sub_tree.total_leaf_tab_count(),
                            )
                        });
                        WorkspaceTabVisualItem {
                            slot_id: slot.id.raw(),
                            title,
                            active,
                            pinned: slot.pinned,
                            closable: !slot.pinned,
                            is_nested: true,
                            dirty: false,
                            badge: None,
                            color_group,
                        }
                    }
                }
            })
            .collect()
    }

    fn sync_chrome_collapse_clock(&mut self, now_secs: f64) -> bool {
        let Some(prev) = self.last_clock_secs else {
            self.last_clock_secs = Some(now_secs);
            return false;
        };
        let dt_secs = (now_secs - prev).max(0.0);
        self.last_clock_secs = Some(now_secs);
        if dt_secs > 0.0 {
            self.step_chrome_collapse((dt_secs * 1000.0) as f32)
        } else {
            false
        }
    }

    fn step_chrome_collapse(&mut self, dt_ms: f32) -> bool {
        let full_bar_h = if self.is_shell_fused() {
            self.config.fused_title_bar_height
        } else {
            self.config.split_title_bar_height
        };
        let input = ChromeCollapseInput {
            allow_chrome_collapse: self.config.allow_chrome_collapse
                && self.workspace.policy().allow_chrome_collapse,
            is_split: self.is_split(),
            drag_docking_active: self.docking_overlay_active
                || self.tab_drag.is_some_and(|s| s.dragging),
            popup_open: self.overflow_menu_group.is_some(),
            pointer_pos: self.last_pointer_pos,
            full_bar_height: full_bar_h,
        };
        self.chrome_collapse.advance(dt_ms, input)
    }

    fn active_focused_content_id(&self) -> Option<ContentId> {
        let group = self
            .workspace
            .root()
            .find_group(self.workspace.focused_group_id())?;
        let active_id = group.active_slot?;
        let slot = group.find_slot(active_id)?;
        match &slot.kind {
            TabSlotKind::Page(cid) => Some(*cid),
            TabSlotKind::Nested(sub) => sub.collect_content_ids().into_iter().next(),
        }
    }

    fn resolve_tab_card_node(&self, node: u64) -> Option<(WorkspaceNodeId, SlotId)> {
        for group_id in self.workspace.root().collect_group_ids() {
            let group_key = self.group_node_key(group_id);
            if let Some(group) = self.workspace.root().find_group(group_id) {
                for slot in &group.slots {
                    if workspace_tab_card_node(group_key, slot.id.raw()) == node {
                        return Some((group_id, slot.id));
                    }
                }
            }
        }
        None
    }

    fn resolve_close_node(&self, node: u64) -> Option<(WorkspaceNodeId, SlotId)> {
        for group_id in self.workspace.root().collect_group_ids() {
            let group_key = self.group_node_key(group_id);
            if let Some(group) = self.workspace.root().find_group(group_id) {
                for slot in &group.slots {
                    if workspace_tab_close_node(group_key, slot.id.raw()) == node {
                        return Some((group_id, slot.id));
                    }
                }
            }
        }
        None
    }

    fn resolve_overflow_button_node(&self, node: u64) -> Option<WorkspaceNodeId> {
        for group_id in self.workspace.root().collect_group_ids() {
            let group_key = self.group_node_key(group_id);
            if workspace_tab_overflow_node(group_key) == node {
                return Some(group_id);
            }
        }
        None
    }

    fn resolve_color_group_header_node(&self, node: u64) -> Option<(WorkspaceNodeId, ColorGroupId)> {
        for group_id in self.workspace.root().collect_group_ids() {
            let group_key = self.group_node_key(group_id);
            if let Some(group) = self.workspace.root().find_group(group_id) {
                for cg in &group.color_groups {
                    if workspace_color_group_header_node(group_key, cg.id.raw()) == node {
                        return Some((group_id, cg.id));
                    }
                }
            }
        }
        None
    }

    fn resolve_add_button_node(&self, node: u64) -> Option<WorkspaceNodeId> {
        for group_id in self.workspace.root().collect_group_ids() {
            let group_key = self.group_node_key(group_id);
            if workspace_tab_add_node(group_key) == node {
                return Some(group_id);
            }
        }
        None
    }

    fn resolve_overflow_item_node(&self, node: u64) -> Option<(WorkspaceNodeId, SlotId)> {
        for group_id in self.workspace.root().collect_group_ids() {
            let group_key = self.group_node_key(group_id);
            if let Some(group) = self.workspace.root().find_group(group_id) {
                for slot in &group.slots {
                    if workspace_overflow_item_node(group_key, slot.id.raw()) == node {
                        return Some((group_id, slot.id));
                    }
                }
            }
        }
        None
    }

    fn find_strip_containing(&self, pos: Vec2) -> Option<(WorkspaceNodeId, Rect)> {
        self.strip_rects
            .iter()
            .find(|(_, rect)| rect.contains_point(pos))
            .map(|(gid, rect)| (*gid, *rect))
    }

    fn scroll_tab_into_view(&mut self, group_id: WorkspaceNodeId, slot_id: SlotId) {
        let Some(group) = self.workspace.root().find_group(group_id) else {
            return;
        };
        let Some(index) = group.slot_index(slot_id) else {
            return;
        };
        let Some(rect) = self.strip_rects.get(&group_id).copied() else {
            return;
        };
        let tab_w = self.config.min_tab_width.max(48.0);
        let tab_left = index as f32 * tab_w;
        let tab_right = tab_left + tab_w;
        let current = self.tab_scroll_offset(group_id);
        let viewport_w = (rect.width() - 64.0).max(tab_w);
        let next = if tab_left < current {
            tab_left
        } else if tab_right > current + viewport_w {
            (tab_right - viewport_w).max(0.0)
        } else {
            current
        };
        self.tab_scroll_offsets.insert(group_id, next);
    }

    fn advance_shell_tab_drag<D: WorkspaceDelegate>(
        &mut self,
        pos: Vec2,
        dt_secs: f32,
        delegate: &mut D,
    ) -> bool {
        let Some(mut session) = self.tab_drag else {
            return false;
        };
        session.current_pos = pos;
        let dx = pos.x - session.press_pos.x;
        let dy = pos.y - session.press_pos.y;
        let just_started =
            !session.dragging && (dx * dx + dy * dy).sqrt() >= self.config.tab_drag_threshold_dp;
        if just_started {
            session.dragging = true;
            self.chrome_collapse.force_expand();
        }
        self.tab_drag = Some(session);

        if just_started {
            let bounds = LayoutRect::new(
                0.0,
                0.0,
                f64::from(self.last_viewport.width().max(640.0)),
                f64::from(self.last_viewport.height().max(480.0)),
            );
            let win_desc = self.window_snapshot_descriptor(bounds);
            let (tab_title, is_singleton, all_singletons, pinned) = self
                .workspace
                .root()
                .find_group(session.group_id)
                .and_then(|g| g.find_slot(session.slot_id))
                .map(|slot| {
                    let all_s = slot.is_all_singletons(|cid| {
                        delegate.is_singleton(cid) || !delegate.can_clone(cid)
                    });
                    let title = match &slot.kind {
                        TabSlotKind::Page(cid) => slot
                            .custom_title
                            .clone()
                            .unwrap_or_else(|| delegate.tab_meta(*cid).title),
                        TabSlotKind::Nested(sub) => {
                            slot.custom_title.clone().unwrap_or_else(|| {
                                let first_title = sub
                                    .collect_content_ids()
                                    .into_iter()
                                    .next()
                                    .map(|cid| delegate.tab_meta(cid).title);
                                format_unnamed_nested_title(
                                    first_title.as_deref(),
                                    sub.total_leaf_tab_count(),
                                )
                            })
                        }
                    };
                    (title, all_s, all_s, slot.pinned)
                })
                .unwrap_or_else(|| ("Tab".to_owned(), false, false, false));

            let params = TabDragStartParams {
                source_window: self.workspace.window_id(),
                slot_id: session.slot_id,
                tab_title,
                is_singleton,
                all_singletons,
                pinned,
                press_cursor: Point2D::new(
                    f64::from(session.press_pos.x),
                    f64::from(session.press_pos.y),
                ),
                current_cursor: Point2D::new(f64::from(pos.x), f64::from(pos.y)),
                modifiers: self.current_modifiers,
                tear_out_size: None,
                now_ms: self.clock_ms,
                dpi_scale: 1.0,
            };
            let started = {
                let mut coord = self
                    .drag_coordinator
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                coord.begin_tab_drag(params, vec![win_desc]).ok()
            };
            if let Some(upd) = started {
                self.apply_coordinator_update(&upd, delegate);
            }
            return true;
        }

        if session.dragging {
            let cursor = Point2D::new(f64::from(pos.x), f64::from(pos.y));
            let updated = {
                let mut coord = self
                    .drag_coordinator
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                coord.update_tab_drag(cursor, self.current_modifiers, dt_secs)
            };
            if let Some(upd) = updated {
                self.apply_coordinator_update(&upd, delegate);
            }
            return true;
        }

        false
    }

    fn apply_coordinator_update<D: WorkspaceDelegate>(
        &mut self,
        update: &DragCoordinatorUpdate,
        delegate: &D,
    ) {
        self.set_live_preview_mode(update.live_preview.clone());
        if let Some(directive) = &update.ghost_directive {
            if let Some(raw_spec) = &directive.hud_spec {
                let (slot_id, content_id) = self
                    .tab_drag
                    .map(|s| {
                        let cid = self
                            .workspace
                            .root()
                            .find_group(s.group_id)
                            .and_then(|g| g.find_slot(s.slot_id))
                            .and_then(|slot| match slot.kind {
                                TabSlotKind::Page(cid) => Some(cid),
                                TabSlotKind::Nested(_) => None,
                            });
                        (Some(s.slot_id), cid)
                    })
                    .unwrap_or((None, None));
                let custom = delegate.customize_drag_hud(
                    &DragHudCustomizeContext {
                        active_drag: update.active_drag,
                        slot_id,
                        content_id,
                    },
                    raw_spec.clone(),
                );
                let hud_rect = Rect::new(
                    directive.rect.x as f32,
                    directive.rect.y as f32,
                    directive.rect.width as f32,
                    directive.rect.height as f32,
                );
                self.active_hud_spec = Some(custom);
                self.active_hud_rect =
                    if directive.purpose == unbound_platform::GhostPurpose::DragProxy {
                        Some(hud_rect)
                    } else {
                        None
                    };
            } else {
                self.active_hud_spec = None;
                self.active_hud_rect = None;
            }
        } else {
            self.active_hud_spec = None;
            self.active_hud_rect = None;
        }
    }

    fn commit_shell_tab_drag<D: WorkspaceDelegate>(&mut self, delegate: &mut D) -> bool {
        let Some(session) = self.tab_drag.take() else {
            return false;
        };
        self.set_live_preview_mode(None);
        self.active_hud_spec = None;
        self.active_hud_rect = None;

        if !session.dragging {
            let _ = self
                .workspace
                .activate_tab(session.group_id, session.slot_id);
            return true;
        }

        let commit = {
            let mut coord = self
                .drag_coordinator
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            coord.commit_tab_drag()
        };

        match commit {
            WorkspaceDragCommit::SameGroupReorder {
                group_id,
                slot_id,
                insert_index,
                ..
            } => {
                let _ = self.workspace.reorder_tab(group_id, slot_id, insert_index);
            }
            WorkspaceDragCommit::SameWindowDock {
                source_group,
                slot_id,
                candidate,
                duplicate,
                ..
            } => {
                let effective_slot_id = if duplicate {
                    let fallback_seed = self.fallback_content_seed;
                    let clone_res = {
                        let mut provider = DelegateCloneProvider::new(delegate, fallback_seed);
                        self.workspace
                            .clone_tab(source_group, slot_id, None, &mut provider)
                    };
                    self.fallback_content_seed = self.fallback_content_seed.saturating_add(16);
                    match clone_res {
                        Ok((CloneOutcome::Cloned { new_slot_id, .. }, events)) => {
                            for ev in &events {
                                delegate.on_lifecycle_event(ev);
                            }
                            Some(new_slot_id)
                        }
                        Ok((CloneOutcome::FallbackToMoveSingleton { .. }, events)) => {
                            for ev in &events {
                                delegate.on_lifecycle_event(ev);
                            }
                            Some(slot_id)
                        }
                        Ok((CloneOutcome::RejectedAllSingletons { .. }, _)) | Err(_) => None,
                    }
                } else {
                    Some(slot_id)
                };

                if let Some(target_slot) = effective_slot_id {
                    if let Ok(source) = DragSource::from_workspace(&self.workspace, target_slot) {
                        if let Ok(events) = self.workspace.apply_dock_candidate(&source, &candidate)
                        {
                            for ev in &events {
                                delegate.on_lifecycle_event(ev);
                            }
                        }
                    }
                }
            }
            WorkspaceDragCommit::TearOutNewWindow(req)
            | WorkspaceDragCommit::CrossWindowTransfer(req) => {
                self.pending_transfers.push(req);
            }
            WorkspaceDragCommit::WindowMove {
                window_id,
                target_origin,
            } => {
                self.pending_window_moves.push((window_id, target_origin));
            }
            WorkspaceDragCommit::SecondaryWindowDock {
                source_window,
                target_window,
                candidate,
                packaging,
            } => {
                if target_window == self.workspace.window_id() {
                    self.apply_whole_window_dock(&candidate, packaging, delegate);
                } else {
                    self.pending_window_docks.push(WholeWindowDockRequest {
                        source_window,
                        target_window,
                        candidate,
                        packaging,
                    });
                }
            }
            WorkspaceDragCommit::SecondaryWindowReposition {
                source_window,
                new_origin,
            } => {
                self.pending_window_moves.push((source_window, new_origin));
            }
            WorkspaceDragCommit::NoOp => {}
        }
        true
    }

    fn cancel_shell_drag(&mut self, reason: DragCancelReason) {
        self.tab_drag = None;
        self.set_live_preview_mode(None);
        self.active_hud_spec = None;
        self.active_hud_rect = None;
        if let Some(gutter) = self.multi_split_gutter_drag.take() {
            // 失焦/取消时立即回滚 N 路分屏权重。
            if let Some(split) = self.workspace.root().find_split(gutter.split_id) {
                if gutter.divider_index + 1 < split.weights.len()
                    && gutter.divider_index < gutter.baseline_weights.len()
                {
                    let delta = gutter.baseline_weights[gutter.divider_index]
                        - split.weights[gutter.divider_index];
                    if delta.abs() > 1e-6 {
                        let _ = self.workspace.commit_split_weights(
                            gutter.split_id,
                            gutter.divider_index,
                            delta,
                        );
                    }
                }
            }
        }
        if let Ok(mut coord) = self.drag_coordinator.lock() {
            if coord.active_drag_kind().is_active() {
                let _ = coord.cancel_active_drag(reason);
            }
        }
    }

    fn handle_multi_split_gutter_move(&mut self, pos: Vec2) -> bool {
        let Some(drag) = self.multi_split_gutter_drag.as_mut() else {
            return false;
        };
        let axis_pos = if drag.horizontal { pos.x } else { pos.y };
        let delta_px = axis_pos - drag.last_axis_pos;
        if delta_px.abs() < 0.5 {
            return true;
        }
        let delta_weight = f64::from(delta_px / drag.total_extent.max(1.0));
        let split_id = drag.split_id;
        let divider_index = drag.divider_index;
        drag.last_axis_pos = axis_pos;
        if self
            .workspace
            .commit_split_weights(split_id, divider_index, delta_weight)
            .is_ok()
        {
            if let Some(split) = self.workspace.root().find_split(split_id) {
                if let Ok(mut coord) = self.drag_coordinator.lock() {
                    coord.update_split_resize(split.weights.clone());
                }
            }
        }
        true
    }

    fn finish_multi_split_gutter_drag(&mut self) -> bool {
        if self.multi_split_gutter_drag.take().is_some() {
            if let Ok(mut coord) = self.drag_coordinator.lock() {
                let _ = coord.commit_split_resize();
            }
            true
        } else {
            false
        }
    }

    fn resolve_multi_split_gutter_node(&self, node: u64) -> Option<(WorkspaceNodeId, usize)> {
        for &split_id in self.multi_split_bounds.keys() {
            if let Some(split) = self.workspace.root().find_split(split_id) {
                for idx in 0..split.children.len().saturating_sub(1) {
                    if self.multi_split_gutter_node_key(split_id, idx) == node {
                        return Some((split_id, idx));
                    }
                }
            }
        }
        None
    }

    fn record_closed_events_to_history<D: WorkspaceDelegate>(
        &mut self,
        events: &[WorkspaceLifecycleEvent],
        delegate: &D,
    ) {
        let window_id = self.workspace.window_id();
        let now_ms = self.clock_ms;
        for ev in events {
            if let WorkspaceLifecycleEvent::Closed {
                from_group,
                tab_index,
                closed_slot: Some(slot),
                ..
            } = ev
            {
                let anchor = RestoreAnchor {
                    window_id,
                    group_id: *from_group,
                    tab_index: *tab_index,
                };
                let mut policy = ClosedTabCapturePolicy::normal();
                if let TabSlotKind::Page(cid) = slot.kind {
                    if let Some(snap) = delegate.snapshot_state(cid) {
                        policy = snap.capture_policy;
                    }
                }
                let _ = self
                    .closed_history
                    .push_closed_slot(slot, anchor, policy, now_ms, |cid| {
                        let meta = delegate.tab_meta(cid);
                        let snap = delegate.snapshot_state(cid).unwrap_or_default();
                        ClosedTabPayload {
                            content_id: cid,
                            title: meta.title,
                            icon_key: snap.icon_key,
                            pinned: slot.pinned,
                            opaque_state: snap.opaque_state,
                            persistable: snap.capture_policy.persistable,
                        }
                    });
            }
        }
    }
}
