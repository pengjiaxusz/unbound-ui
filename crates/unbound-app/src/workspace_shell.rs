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
use unbound_input::PointerButton;
use unbound_math::{Rect, Vec2};
use unbound_widgets::overlay::OverlayEntry;
use unbound_widgets::{
    compute_fused_title_bar_layout, workspace_overflow_item_node, workspace_tab_add_node,
    workspace_tab_card_node, workspace_tab_close_node, workspace_tab_overflow_node, ButtonDesc,
    ChromeCollapseConfig, ChromeCollapseInput, ChromeCollapsePhase, ChromeCollapseState,
    FusedTitleBarLayout, NestedFrameMetrics, SplitPane, TitleBarDesc, WindowCaptionButtons,
    WorkspaceContentOverlayScrim, WorkspacePaneFrameWidget, WorkspaceTabStripLayout,
    WorkspaceTabStripWidget, WorkspaceTabVisualItem, WorkspaceZLayer, TITLE_BAR_DRAG_ID,
    TITLE_BAR_FUSED_HEIGHT, TITLE_BAR_HEIGHT, WORKSPACE_TAB_MAX_WIDTH, WORKSPACE_TAB_MIN_WIDTH,
};
use unbound_workspace::{
    CloseTabOutcome, ContentId, EscCancelContext, EscCancelStep, LayoutNode, LayoutRect,
    NodeId as WorkspaceNodeId, SlotId, SnapshotLayoutMetrics, SplitNode, SplitOrientation,
    TabGroupNode, TabSlotKind, Workspace,
};

use crate::workspace_delegate::{
    DelegateCloseHook, WorkspaceContentRenderContext, WorkspaceDelegate,
};
use crate::workspace_drag::{
    LivePreviewRenderMode, TitleBarDragAction, WorkspaceWindowDescriptor,
    DEFAULT_SECONDARY_DRAG_OPACITY,
};
use crate::{mix_key, AppContext, AppEvent, AppKey, DirtyFlags, EventOutcome, ViewBuilder};

/// 工作区窗口外壳默认基础节点键（避开 `ROOT` 与标题栏保留键段）。
pub const WORKSPACE_SHELL_BASE_KEY: u64 = 0x5753_5348_0000_0000;

/// `L3 WindowContentOverlay` 拦截层默认节点键。
pub const WORKSPACE_CONTENT_OVERLAY_NODE_KEY: u64 =
    WORKSPACE_SHELL_BASE_KEY ^ 0x0000_0000_0000_00A1;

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
    hovered_close_slot: Option<(WorkspaceNodeId, SlotId)>,
    tab_drag: Option<ShellTabDragSession>,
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
            hovered_close_slot: None,
            tab_drag: None,
            strip_rects: FxHashMap::default(),
            last_fused_layout: None,
            rendered_top_insets: FxHashMap::default(),
            rendered_depth_tokens: FxHashMap::default(),
            pending_split_commits: Arc::new(Mutex::new(Vec::new())),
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

    /// 根据主/副窗身份返回空白标题区按压拖动的分流策略。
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

    /// 导出当前窗口的冻结快照描述，供 [`crate::WorkspaceDragCoordinator`] 统一仲裁多窗停靠。
    #[must_use]
    pub fn window_snapshot_descriptor(&self, bounds: LayoutRect) -> WorkspaceWindowDescriptor {
        let tab_bar_height_dp = if self.is_shell_fused() {
            f64::from(self.config.fused_title_bar_height)
        } else {
            f64::from(self.config.embedded_tab_bar_height)
        };
        WorkspaceWindowDescriptor::new(
            self.workspace.window_id(),
            self.workspace.is_main_window(),
            bounds,
            self.workspace.clone(),
            SnapshotLayoutMetrics {
                tab_bar_height_dp,
                nested_inset_dp: 0.0,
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

        match event {
            AppEvent::Tick { dt } => {
                if !clock_advanced && self.step_chrome_collapse(*dt * 1000.0) {
                    outcome.handled = true;
                    outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                }
            }
            AppEvent::DragStart { node, pos } | AppEvent::Drag { node, pos, .. } => {
                self.last_pointer_pos = Some(*pos);
                if !self.is_underlying_interaction_blocked() {
                    let resolved = self.resolve_tab_card_node(*node);
                    if let Some(session) = self.tab_drag.as_mut() {
                        if resolved == Some((session.group_id, session.slot_id)) {
                            session.current_pos = *pos;
                            let dx = pos.x - session.press_pos.x;
                            let dy = pos.y - session.press_pos.y;
                            if !session.dragging
                                && (dx * dx + dy * dy).sqrt() >= self.config.tab_drag_threshold_dp
                            {
                                session.dragging = true;
                                self.chrome_collapse.force_expand();
                            }
                            if session.dragging {
                                outcome.handled = true;
                                outcome.dirty |= DirtyFlags::PAINT;
                            }
                        }
                    }
                } else if self.tab_drag.take().is_some() {
                    outcome.dirty |= DirtyFlags::PAINT;
                }
                if self.step_chrome_collapse(0.0) {
                    outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                }
            }
            AppEvent::DragEnd {
                button: PointerButton::Left,
                ..
            } => {
                if self.tab_drag.take().is_some() {
                    outcome.handled = true;
                    outcome.dirty |= DirtyFlags::PAINT;
                }
            }
            AppEvent::PointerMove { pos, hovered } => {
                self.last_pointer_pos = Some(*pos);
                self.hovered_close_slot = hovered.and_then(|node| self.resolve_close_node(node));

                // 若在底层未被屏蔽且存在待激活的 Tab 按下会话，检查是否跨过起拖位移阈值。
                if !self.is_underlying_interaction_blocked() {
                    if let Some(session) = self.tab_drag.as_mut() {
                        session.current_pos = *pos;
                        if !session.dragging {
                            let dx = pos.x - session.press_pos.x;
                            let dy = pos.y - session.press_pos.y;
                            if (dx * dx + dy * dy).sqrt() >= self.config.tab_drag_threshold_dp {
                                session.dragging = true;
                                self.chrome_collapse.force_expand();
                                outcome.handled = true;
                                outcome.dirty |= DirtyFlags::PAINT;
                            }
                        }
                    }
                } else if self.tab_drag.take().is_some() {
                    outcome.dirty |= DirtyFlags::PAINT;
                }

                if self.step_chrome_collapse(0.0) {
                    outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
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
                    self.tab_drag = None;
                    if hit_node == WORKSPACE_CONTENT_OVERLAY_NODE_KEY {
                        outcome.handled = true;
                    }
                    return outcome;
                }

                // 命中 `×` 关闭钮：明确禁止 Tab 起拖，等待 Click 触发关闭。
                if let Some((group_id, slot_id)) = self.resolve_close_node(hit_node) {
                    self.hovered_close_slot = Some((group_id, slot_id));
                    self.tab_drag = None;
                    outcome.handled = true;
                    return outcome;
                }

                // 命中 Tab 卡片主体：立即切换激活并记录潜在起拖起点（非关闭钮区）。
                if let Some((group_id, slot_id)) = self.resolve_tab_card_node(hit_node) {
                    if self.workspace.activate_tab(group_id, slot_id).is_ok() {
                        outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                    }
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
                if self.tab_drag.take().is_some() {
                    outcome.handled = true;
                    outcome.dirty |= DirtyFlags::PAINT;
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

                // 点击 `×` 关闭钮：经 `before_close` -> `close_tab` -> `on_lifecycle_event` 闭环。
                if let Some((group_id, slot_id)) = self.resolve_close_node(*node) {
                    let close_result = {
                        let mut fallback_seed = 0x1000_0000u64;
                        let mut hook = DelegateCloseHook::new(delegate);
                        self.workspace.close_tab(group_id, slot_id, &mut hook, || {
                            fallback_seed += 1;
                            ContentId::new(fallback_seed)
                        })
                    };
                    if let Ok(close_outcome) = close_result {
                        match close_outcome {
                            CloseTabOutcome::Closed { events, .. }
                            | CloseTabOutcome::ReplacedWithDefault { events, .. } => {
                                for ev in &events {
                                    delegate.on_lifecycle_event(ev);
                                }
                                outcome.dirty |= DirtyFlags::LAYOUT | DirtyFlags::PAINT;
                            }
                            CloseTabOutcome::CloseWindowRequested { events, .. } => {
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
                key: AppKey::Escape,
                pressed: true,
                ..
            } => {
                let esc_ctx = EscCancelContext {
                    has_active_drag: self.tab_drag.is_some() || self.docking_overlay_active,
                    has_open_popup: self.overflow_menu_group.is_some() || self.modal_active,
                    has_window_overlay: self.window_content_overlay_active,
                    has_pane_zoom: self.workspace.zoomed_group_id().is_some(),
                };
                if let Some(step) = EscCancelStep::resolve(&esc_ctx) {
                    match step {
                        EscCancelStep::CancelActiveDrag => {
                            self.tab_drag = None;
                            self.docking_overlay_active = false;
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
        self.rendered_top_insets.clear();
        self.rendered_depth_tokens.clear();
        self.last_fused_layout = None;

        // 同步强制展开不变量（分屏 / 拖拽停靠期）。
        if self.is_split()
            || self.docking_overlay_active
            || self.tab_drag.is_some_and(|s| s.dragging)
        {
            self.chrome_collapse.force_expand();
        }

        let viewport = ui.viewport_rect();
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
        let root_tree = self.workspace.root().clone();
        let zoomed_group = self.workspace.zoomed_group_id();

        ui.container(shell_root_key, shell_desc, |root_ui| {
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

        // N 路展平分屏（N >= 3）：按归一化权重排布，所有子槽严格 `min_size = 0 + CLIP`。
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

        ui.container(split_key, container_desc, |split_ui| {
            let mut cursor = 0.0_f32;
            for (idx, (child, &weight)) in
                split.children.iter().zip(split.weights.iter()).enumerate()
            {
                let w_f32 = weight as f32;
                let child_rect = if is_horizontal {
                    let cw = (bounds.width() * w_f32).max(1.0);
                    let r = Rect::new(
                        bounds.origin.x + cursor,
                        bounds.origin.y,
                        cw,
                        bounds.height(),
                    );
                    cursor += cw;
                    r
                } else {
                    let ch = (bounds.height() * w_f32).max(1.0);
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
        let own_header_h = if fused_in_title_bar {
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
            if !fused_in_title_bar {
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
                        }
                    }
                    TabSlotKind::Nested(_) => WorkspaceTabVisualItem {
                        slot_id: slot.id.raw(),
                        title: slot
                            .custom_title
                            .clone()
                            .unwrap_or_else(|| "Nested Workbench".to_owned()),
                        active,
                        pinned: slot.pinned,
                        closable: !slot.pinned,
                        is_nested: true,
                        dirty: false,
                    },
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
}
