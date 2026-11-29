//! 工作区窗口外壳基础组件：6 级标准 Z 序、壳层融合热区互补布局、沉浸顶栏折叠状态机、
//! 窄分屏标签溢出与级联 `top_inset` 渲染辅助。
//!
//! 本模块保持零平台与零 GPU 依赖，作为 `unbound-widgets` 基础设施模块（位于
//! `ALLOWED_BARE_MODS`），供 `unbound-app::WorkspaceWindowShell` 及无头集成测试直接复用。

use accesskit::Role;
use unbound_a11y::A11yNode;
use unbound_gpu::data::{GpuPrimitiveInstance, PrimType, SubElement};
use unbound_input::{CursorKind, HitRegion};
use unbound_math::{Rect, Vec2};
use unbound_theme::Token;

use crate::button::BUTTON_LAYER;
use crate::primitive::{glyphs, instance, outlined, surface};
use crate::tabs::{TAB_CLOSE_HIT_SIZE, TAB_MAX_WIDTH, TAB_MIN_WIDTH, TAB_SHELL_CORNER_RADIUS};
use crate::title_bar::{
    TITLE_BAR_CAPTION_Z, TITLE_BAR_FUSED_HEIGHT, TITLE_BAR_HEIGHT, TITLE_BAR_MIN_DRAG_WIDTH,
};
use crate::{AlignX, AlignY, ControlState, TextCtx, UiWidget, WidgetInputEvent, WidgetOutput};

// ============================================================================
// 1. 6 级窗口标准 Z 序插槽契约
// ============================================================================

/// L0：工作区窗格主体、分屏分隔条与内嵌标签栏的基准 Z 值。
pub const WORKSPACE_Z_PANE: u16 = 200;

/// L1：单窗格壳层融合标题栏标签条的基准 Z 值。
pub const WORKSPACE_Z_FUSED_TAB_STRIP: u16 = 520;

/// L2：停靠预览叠加层（`DockingOverlay`）的基准 Z 值。
pub const WORKSPACE_Z_DOCKING_OVERLAY: u16 = 620;

/// L3：窗口级全幅内容覆盖层（`WindowContentOverlay`）的基准 Z 值。
///
/// 严格位于 `L0`/`L1`/`L2` 之上、`L4` 窗口控制钮（`704`）之下：
/// 激活时自动屏蔽底层分屏分隔条与标签页拖拽，同时保证右上角 L1 窗口控制按钮始终可点。
pub const WORKSPACE_Z_WINDOW_CONTENT_OVERLAY: u16 = 660;

/// L4：标题栏 L1 系统控制按钮（最小化 / 最大化 / 关闭）的基准 Z 值（与 `TITLE_BAR_CAPTION_Z` 对齐）。
pub const WORKSPACE_Z_TITLE_BAR_CONTROLS: u16 = TITLE_BAR_CAPTION_Z;

/// L5：模态弹窗、右键菜单、溢出下拉清单与工具提示的基准 Z 值（与 `PORTAL_Z_BASE` 对齐）。
pub const WORKSPACE_Z_MODAL_POPUP: u16 = 8000;

/// 窄分屏下标签栏单标签最小宽度钳制值（100dp）。
pub const WORKSPACE_TAB_MIN_WIDTH: f32 = TAB_MIN_WIDTH;

/// 标签栏单标签最大宽度钳制值（240dp）。
pub const WORKSPACE_TAB_MAX_WIDTH: f32 = TAB_MAX_WIDTH;

/// 溢出下拉清单触发按钮宽度（逻辑像素）。
pub const WORKSPACE_OVERFLOW_BUTTON_WIDTH: f32 = 28.0;

/// 溢出下拉清单触发按钮高度（逻辑像素）。
pub const WORKSPACE_OVERFLOW_BUTTON_HEIGHT: f32 = 28.0;

/// 融合态“+”新建标签按钮宽度（逻辑像素）。
pub const WORKSPACE_ADD_BUTTON_WIDTH: f32 = 28.0;

/// 标签条内按钮间距（逻辑像素）。
pub const WORKSPACE_STRIP_BUTTON_GAP: f32 = 4.0;

/// 沉浸式单窗格顶栏默认悬停顶边唤出厚度（逻辑像素）。
pub const DEFAULT_CHROME_EDGE_TRIGGER_DP: f32 = 6.0;

/// 沉浸式单窗格顶栏指针离开后的停顿时长（700ms）。
pub const DEFAULT_CHROME_COLLAPSE_DWELL_MS: u64 = 700;

/// 沉浸式单窗格顶栏停顿结束后的平滑淡出时长（500ms）。
pub const DEFAULT_CHROME_COLLAPSE_FADE_MS: u64 = 500;

/// 沉浸式单窗格顶栏悬停顶边滑出展开时长（160ms）。
pub const DEFAULT_CHROME_SLIDE_IN_MS: u64 = 160;

/// 窗口标准 6 级 Z 序插槽枚举。
///
/// 严格固化以下递增顺序：
/// `WorkspacePane < FusedTabStrip < DockingOverlay < WindowContentOverlay < TitleBarControls < ModalPopup`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WorkspaceZLayer {
    /// L0：工作区窗格、分屏分隔条与内嵌标签栏。
    WorkspacePane = 0,
    /// L1：单窗格壳层融合标题栏标签条。
    FusedTabStrip = 1,
    /// L2：停靠预览叠加层（`DockingOverlay`）。
    DockingOverlay = 2,
    /// L3：窗口级内容覆盖层（`WindowContentOverlay`）。
    WindowContentOverlay = 3,
    /// L4：标题栏 L1 系统控制钮（最小化 / 最大化 / 关闭）。
    TitleBarControls = 4,
    /// L5：模态弹窗、上下文菜单、溢出清单与 Tooltip。
    ModalPopup = 5,
}

impl WorkspaceZLayer {
    /// 全部 6 个标准 Z 序插槽（按从底到顶严格递增排列）。
    pub const ALL: [Self; 6] = [
        Self::WorkspacePane,
        Self::FusedTabStrip,
        Self::DockingOverlay,
        Self::WindowContentOverlay,
        Self::TitleBarControls,
        Self::ModalPopup,
    ];

    /// 返回该插槽对应的图元基准深度值。
    #[must_use]
    pub const fn z_base(self) -> u16 {
        match self {
            Self::WorkspacePane => WORKSPACE_Z_PANE,
            Self::FusedTabStrip => WORKSPACE_Z_FUSED_TAB_STRIP,
            Self::DockingOverlay => WORKSPACE_Z_DOCKING_OVERLAY,
            Self::WindowContentOverlay => WORKSPACE_Z_WINDOW_CONTENT_OVERLAY,
            Self::TitleBarControls => WORKSPACE_Z_TITLE_BAR_CONTROLS,
            Self::ModalPopup => WORKSPACE_Z_MODAL_POPUP,
        }
    }

    /// 返回该插槽对应的命中测试层（`HitRegion::layer`）。
    ///
    /// `L0..=L4` 共享 `BUTTON_LAYER (1)` 并依靠严格递增的 `z_base` 仲裁，
    /// 使 `L3 WindowContentOverlay (660)` 自然压住 `L0/L1` 且低于 `L4 TitleBarControls (704)`；
    /// `L5 ModalPopup` 位于更高的 `layer = 2`，压住包括标题栏控制钮在内的全部下层。
    #[must_use]
    pub const fn hit_layer(self) -> u8 {
        match self {
            Self::ModalPopup => BUTTON_LAYER + 1,
            _ => BUTTON_LAYER,
        }
    }

    /// 判断本层级激活时是否应当屏蔽底层工作区（分屏分隔条与标签页）交互。
    #[must_use]
    pub const fn blocks_workspace_interaction(self) -> bool {
        matches!(self, Self::WindowContentOverlay | Self::ModalPopup)
    }
}

// ============================================================================
// 2. 沉浸式单窗格顶栏折叠状态机（700ms 停顿 + 500ms 淡出）
// ============================================================================

/// 沉浸式单窗格顶栏折叠配置。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChromeCollapseConfig {
    /// 折叠态下指针悬停窗口顶边触发滑出的热区高度（dp，默认 `6.0`）。
    pub edge_trigger_height: f32,
    /// 指针离开顶栏后的停顿保持时长（毫秒，默认 `700`）。
    pub dwell_ms: u64,
    /// 停顿结束后淡出至完全折叠的过渡时长（毫秒，默认 `500`）。
    pub fade_out_ms: u64,
    /// 从折叠态悬停顶边滑出的展开时长（毫秒，默认 `160`）。
    pub slide_in_ms: u64,
}

impl Default for ChromeCollapseConfig {
    fn default() -> Self {
        Self {
            edge_trigger_height: DEFAULT_CHROME_EDGE_TRIGGER_DP,
            dwell_ms: DEFAULT_CHROME_COLLAPSE_DWELL_MS,
            fade_out_ms: DEFAULT_CHROME_COLLAPSE_FADE_MS,
            slide_in_ms: DEFAULT_CHROME_SLIDE_IN_MS,
        }
    }
}

/// 沉浸式单窗格顶栏所处的生命周期阶段。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ChromeCollapsePhase {
    /// 完全展开并可见（默认状态）。
    #[default]
    Expanded,
    /// 指针已离开顶栏，正在执行 `700ms` 停顿倒计时。
    Holding,
    /// 停顿结束，正在执行 `500ms` 淡出隐藏过渡。
    FadingOut,
    /// 已完全折叠收起，仅保留顶边 `edge_trigger_height` 悬停唤出热区。
    Collapsed,
}

/// 沉浸式单窗格顶栏折叠状态机驱动上下文。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChromeCollapseInput {
    /// 当前是否允许单窗格顶栏折叠（来自策略或外壳配置）。
    pub allow_chrome_collapse: bool,
    /// 工作区当前是否处于多窗格分屏状态（分屏时强制自动展开）。
    pub is_split: bool,
    /// 当前是否处于拖拽或停靠预览期间（拖拽停靠期强制展开）。
    pub drag_docking_active: bool,
    /// 当前是否有顶栏关联菜单/溢出清单打开（打开时保持展开）。
    pub popup_open: bool,
    /// 当前指针逻辑坐标（未知时为 `None`）。
    pub pointer_pos: Option<Vec2>,
    /// 顶栏完全展开时的高度（dp）。
    pub full_bar_height: f32,
}

/// 沉浸式单窗格顶栏折叠状态机。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChromeCollapseState {
    config: ChromeCollapseConfig,
    phase: ChromeCollapsePhase,
    phase_elapsed_ms: f32,
    opacity: f32,
    slide_progress: f32,
}

impl Default for ChromeCollapseState {
    fn default() -> Self {
        Self::new(ChromeCollapseConfig::default())
    }
}

impl ChromeCollapseState {
    /// 使用指定配置构造默认处于展开态的状态机。
    #[must_use]
    pub const fn new(config: ChromeCollapseConfig) -> Self {
        Self {
            config,
            phase: ChromeCollapsePhase::Expanded,
            phase_elapsed_ms: 0.0,
            opacity: 1.0,
            slide_progress: 1.0,
        }
    }

    /// 获取当前配置。
    #[must_use]
    pub const fn config(&self) -> ChromeCollapseConfig {
        self.config
    }

    /// 更新折叠配置。
    pub fn set_config(&mut self, config: ChromeCollapseConfig) {
        self.config = config;
    }

    /// 返回当前所处阶段。
    #[must_use]
    pub const fn phase(&self) -> ChromeCollapsePhase {
        self.phase
    }

    /// 返回当前阶段已累计毫秒数。
    #[must_use]
    pub const fn phase_elapsed_ms(&self) -> f32 {
        self.phase_elapsed_ms
    }

    /// 返回当前顶栏视觉不透明度（`0.0..=1.0`）。
    #[must_use]
    pub const fn opacity(&self) -> f32 {
        self.opacity
    }

    /// 返回当前顶栏滑出进度（`0.0` 为完全收起，`1.0` 为完全展开）。
    #[must_use]
    pub const fn slide_progress(&self) -> f32 {
        self.slide_progress
    }

    /// 当前是否处于完全折叠态。
    #[must_use]
    pub const fn is_collapsed(&self) -> bool {
        matches!(self.phase, ChromeCollapsePhase::Collapsed)
    }

    /// 计算当前应占用的可见高度（dp）。
    #[must_use]
    pub fn visible_height(&self, full_height: f32) -> f32 {
        full_height.max(0.0) * self.slide_progress.clamp(0.0, 1.0)
    }

    /// 强制立即展开并重置计时器（用于分屏切换、拖拽停靠或用户唤出）。
    pub fn force_expand(&mut self) {
        self.phase = ChromeCollapsePhase::Expanded;
        self.phase_elapsed_ms = 0.0;
        self.opacity = 1.0;
        self.slide_progress = 1.0;
    }

    /// 按帧步进状态机（`dt_ms` 为本帧经过的毫秒数）。
    ///
    /// 返回状态或视觉参数是否发生变化，供外层决定是否触发重绘。
    pub fn advance(&mut self, dt_ms: f32, input: ChromeCollapseInput) -> bool {
        let prev = *self;
        let dt = dt_ms.max(0.0);

        // 策略关闭、进入分屏、拖拽停靠期或弹出菜单激活时，强制立即展开。
        if !input.allow_chrome_collapse
            || input.is_split
            || input.drag_docking_active
            || input.popup_open
        {
            self.force_expand();
            return *self != prev;
        }

        let bar_h = input.full_bar_height.max(TITLE_BAR_HEIGHT);
        let edge_h = self.config.edge_trigger_height.max(1.0);
        let pointer_in_edge = input
            .pointer_pos
            .is_some_and(|p| p.y >= 0.0 && p.y <= edge_h);
        let pointer_in_bar = input
            .pointer_pos
            .is_some_and(|p| p.y >= 0.0 && p.y <= bar_h);

        match self.phase {
            ChromeCollapsePhase::Collapsed => {
                if pointer_in_edge {
                    self.phase = ChromeCollapsePhase::Expanded;
                    self.phase_elapsed_ms = 0.0;
                    if self.config.slide_in_ms == 0 {
                        self.slide_progress = 1.0;
                        self.opacity = 1.0;
                    } else {
                        let step = (dt / self.config.slide_in_ms as f32).clamp(0.0, 1.0);
                        self.slide_progress = (self.slide_progress + step).clamp(0.0, 1.0);
                        self.opacity = self.slide_progress;
                    }
                } else {
                    self.opacity = 0.0;
                    self.slide_progress = 0.0;
                }
            }
            ChromeCollapsePhase::Expanded => {
                // 若仍在滑出过渡中，先推进到 1.0。
                if self.slide_progress < 1.0 {
                    if self.config.slide_in_ms == 0 {
                        self.slide_progress = 1.0;
                        self.opacity = 1.0;
                    } else {
                        let step = (dt / self.config.slide_in_ms as f32).clamp(0.0, 1.0);
                        self.slide_progress = (self.slide_progress + step).min(1.0);
                        self.opacity = self.slide_progress;
                    }
                } else {
                    self.opacity = 1.0;
                }

                // 指针离开顶栏区域后，进入 700ms 停顿计时阶段。
                if !pointer_in_bar {
                    self.phase = ChromeCollapsePhase::Holding;
                    self.phase_elapsed_ms = 0.0;
                }
            }
            ChromeCollapsePhase::Holding => {
                if pointer_in_bar {
                    self.force_expand();
                } else {
                    self.phase_elapsed_ms += dt;
                    let dwell = self.config.dwell_ms as f32;
                    if self.phase_elapsed_ms >= dwell {
                        let overflow = self.phase_elapsed_ms - dwell;
                        self.phase = ChromeCollapsePhase::FadingOut;
                        self.phase_elapsed_ms = overflow;
                        self.apply_fade_progress();
                    } else {
                        self.opacity = 1.0;
                        self.slide_progress = 1.0;
                    }
                }
            }
            ChromeCollapsePhase::FadingOut => {
                if pointer_in_bar {
                    self.force_expand();
                } else {
                    self.phase_elapsed_ms += dt;
                    self.apply_fade_progress();
                }
            }
        }

        *self != prev
    }

    fn apply_fade_progress(&mut self) {
        let fade = self.config.fade_out_ms as f32;
        if fade <= 0.0 || self.phase_elapsed_ms >= fade {
            self.phase = ChromeCollapsePhase::Collapsed;
            self.phase_elapsed_ms = 0.0;
            self.opacity = 0.0;
            self.slide_progress = 0.0;
        } else {
            let t = (self.phase_elapsed_ms / fade).clamp(0.0, 1.0);
            self.opacity = 1.0 - t;
            self.slide_progress = 1.0 - t;
        }
    }
}

// ============================================================================
// 3. 壳层融合热区互补布局与窄分屏标签溢出几何
// ============================================================================

/// 单个工作区标签在标签条内的展示项描述。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceTabVisualItem {
    /// 对应 `unbound_workspace::SlotId` 的原始数值键。
    pub slot_id: u64,
    /// 标签显示标题。
    pub title: String,
    /// 是否处于激活选中态。
    pub active: bool,
    /// 是否处于固定区（固定标签不展示 `×` 关闭钮）。
    pub pinned: bool,
    /// 是否允许关闭（展示 `×` 关闭钮）。
    pub closable: bool,
    /// 是否为嵌套工作台标签。
    pub is_nested: bool,
    /// 是否标记有未保存修改圆点。
    pub dirty: bool,
}

/// 单个工作区标签的确定性子热区键派生函数（标签卡片主体）。
#[must_use]
pub const fn workspace_tab_card_node(group_key: u64, slot_id: u64) -> u64 {
    group_key ^ 0x5753_5443_0000_0000u64 ^ slot_id.wrapping_mul(0x9E37_79B9_7F4A_7C15u64) ^ 0x11
}

/// 单个工作区标签关闭按钮（`×`）的确定性子热区键派生函数。
#[must_use]
pub const fn workspace_tab_close_node(group_key: u64, slot_id: u64) -> u64 {
    group_key ^ 0x5753_5458_0000_0000u64 ^ slot_id.wrapping_mul(0x9E37_79B9_7F4A_7C15u64) ^ 0x22
}

/// 工作区标签栏右侧溢出下拉清单触发按钮的确定性节点键。
#[must_use]
pub const fn workspace_tab_overflow_node(group_key: u64) -> u64 {
    group_key ^ 0x5753_4F56_0000_0033u64
}

/// 工作区标签栏末尾 `+` 新建标签按钮的确定性节点键。
#[must_use]
pub const fn workspace_tab_add_node(group_key: u64) -> u64 {
    group_key ^ 0x5753_4144_0000_0044u64
}

/// 溢出下拉清单单个菜单项的确定性节点键。
#[must_use]
pub const fn workspace_overflow_item_node(group_key: u64, slot_id: u64) -> u64 {
    group_key ^ 0x5753_4F49_0000_0000u64 ^ slot_id.wrapping_mul(0x517C_C1B7_2722_0A95u64) ^ 0x55
}

/// 标签条几何布局计算结果（融合态与分屏内嵌态共用）。
#[derive(Clone, Debug, PartialEq)]
pub struct WorkspaceTabStripLayout {
    /// 标签条整体可用边界。
    pub bounds: Rect,
    /// 标签卡片实际裁剪视口（扣除右侧溢出按钮与 `+` 按钮）。
    pub viewport_rect: Rect,
    /// 当前生效的单标签宽度（严格钳制在 `min_tab_width..=max_tab_width`，默认 `100..=240dp`）。
    pub effective_tab_width: f32,
    /// 所有标签卡片排布后的总宽度。
    pub total_content_width: f32,
    /// 最大可横向滚动偏移。
    pub max_scroll_x: f32,
    /// 当前是否发生窄分屏横向溢出。
    pub is_overflowing: bool,
    /// 钳制后的实际横向滚动偏移。
    pub scroll_x: f32,
    /// 每个标签的可见裁剪卡片矩形（不可见时宽为 0）。
    pub tab_rects: Vec<Rect>,
    /// 每个标签的独立 `×` 关闭钮矩形（无关闭钮或空间不足时为 `None`）。
    pub close_rects: Vec<Option<Rect>>,
    /// 右侧溢出下拉清单触发钮矩形（仅在 `is_overflowing` 为真时存在）。
    pub overflow_button_rect: Option<Rect>,
    /// 末尾 `+` 新建标签按钮矩形（仅在允许新建时存在）。
    pub add_button_rect: Option<Rect>,
    /// 标签条实际消耗的右边界 X 坐标（用于壳层融合态紧接其右侧排布标题栏空白拖动带）。
    pub occupied_right_x: f32,
}

/// 标签条热区命中测试结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WorkspaceTabStripHit {
    /// 命中第 `index` 个标签的 `×` 关闭按钮（严格禁止触发 Tab 起拖）。
    CloseButton { index: usize, slot_id: u64 },
    /// 命中第 `index` 个标签卡片主体（允许点击切换或起拖）。
    TabCard { index: usize, slot_id: u64 },
    /// 命中右侧溢出下拉清单触发钮。
    OverflowButton,
    /// 命中 `+` 新建标签按钮。
    AddButton,
}

impl WorkspaceTabStripLayout {
    /// 计算给定标签条矩形、条目与滚动偏移下的精确布局。
    #[must_use]
    pub fn compute(
        bounds: Rect,
        items: &[WorkspaceTabVisualItem],
        scroll_x: f32,
        min_tab_width: f32,
        max_tab_width: f32,
        allow_add: bool,
        fused_style: bool,
    ) -> Self {
        let min_w = min_tab_width.max(48.0);
        let max_w = max_tab_width.max(min_w);
        let add_reserve = if allow_add {
            WORKSPACE_ADD_BUTTON_WIDTH + WORKSPACE_STRIP_BUTTON_GAP
        } else {
            0.0
        };
        let avail_without_overflow = (bounds.size.x - add_reserve).max(0.0);
        let count = items.len();

        // 先判断是否在最小宽度钳制下发生溢出。
        let min_total = count as f32 * min_w;
        let is_overflowing = count > 0 && min_total > avail_without_overflow + 0.5;
        let overflow_reserve = if is_overflowing {
            WORKSPACE_OVERFLOW_BUTTON_WIDTH + WORKSPACE_STRIP_BUTTON_GAP
        } else {
            0.0
        };

        let viewport_w = (bounds.size.x - add_reserve - overflow_reserve).max(0.0);
        let effective_tab_width = if count == 0 {
            max_w
        } else {
            (viewport_w / count as f32).clamp(min_w, max_w)
        };
        let total_content_width = count as f32 * effective_tab_width;
        let max_scroll_x = (total_content_width - viewport_w).max(0.0);
        let clamped_scroll = scroll_x.clamp(0.0, max_scroll_x);

        let top_inset = if fused_style {
            (bounds.size.y - 38.0).clamp(0.0, 10.0)
        } else {
            2.0_f32.min(bounds.size.y * 0.1)
        };
        let card_y = bounds.origin.y + top_inset;
        let card_h = (bounds.size.y - top_inset).max(0.0);

        let viewport_rect = Rect::new(bounds.origin.x, card_y, viewport_w, card_h);
        let mut tab_rects = Vec::with_capacity(count);
        let mut close_rects = Vec::with_capacity(count);

        for (index, item) in items.iter().enumerate() {
            let raw = Rect::new(
                bounds.origin.x + index as f32 * effective_tab_width - clamped_scroll,
                card_y,
                effective_tab_width,
                card_h,
            );
            let visible = raw.intersect(&viewport_rect);
            let close =
                if item.closable && !item.pinned && visible.size.x >= TAB_CLOSE_HIT_SIZE + 16.0 {
                    let hit_size = TAB_CLOSE_HIT_SIZE.min(visible.size.y.max(1.0));
                    Some(Rect::new(
                        visible.max().x - hit_size - 4.0,
                        visible.origin.y + (visible.size.y - hit_size) * 0.5,
                        hit_size,
                        hit_size,
                    ))
                } else {
                    None
                };
            tab_rects.push(visible);
            close_rects.push(close);
        }

        // 非溢出时，右侧辅助按钮紧跟最后一张标签卡片，腾出右侧大片空白给标题栏拖动带；
        // 溢出时，溢出下拉按钮与 `+` 按钮停靠于标签条可视区右沿。
        let mut cursor_x = if is_overflowing {
            viewport_rect.max().x
        } else {
            bounds.origin.x + total_content_width.min(viewport_w)
        };

        let btn_h = WORKSPACE_OVERFLOW_BUTTON_HEIGHT.min(card_h.max(1.0));
        let btn_y = card_y + (card_h - btn_h) * 0.5;

        let overflow_button_rect = if is_overflowing {
            cursor_x += WORKSPACE_STRIP_BUTTON_GAP;
            let r = Rect::new(cursor_x, btn_y, WORKSPACE_OVERFLOW_BUTTON_WIDTH, btn_h);
            cursor_x += WORKSPACE_OVERFLOW_BUTTON_WIDTH;
            Some(r)
        } else {
            None
        };

        let add_button_rect = if allow_add {
            cursor_x += WORKSPACE_STRIP_BUTTON_GAP;
            let r = Rect::new(cursor_x, btn_y, WORKSPACE_ADD_BUTTON_WIDTH, btn_h);
            cursor_x += WORKSPACE_ADD_BUTTON_WIDTH;
            Some(r)
        } else {
            None
        };

        let occupied_right_x = cursor_x.min(bounds.max().x);

        Self {
            bounds,
            viewport_rect,
            effective_tab_width,
            total_content_width,
            max_scroll_x,
            is_overflowing,
            scroll_x: clamped_scroll,
            tab_rects,
            close_rects,
            overflow_button_rect,
            add_button_rect,
            occupied_right_x,
        }
    }

    /// 命中测试：关闭按钮 `×` 严格优先于 Tab 卡片主体，保证悬停/按下 `×` 绝不误触发 Tab 起拖。
    #[must_use]
    pub fn hit_test(
        &self,
        items: &[WorkspaceTabVisualItem],
        pos: Vec2,
    ) -> Option<WorkspaceTabStripHit> {
        if let Some(ov) = self.overflow_button_rect {
            if ov.contains_point(pos) {
                return Some(WorkspaceTabStripHit::OverflowButton);
            }
        }
        if let Some(add) = self.add_button_rect {
            if add.contains_point(pos) {
                return Some(WorkspaceTabStripHit::AddButton);
            }
        }
        for (index, item) in items.iter().enumerate() {
            if let Some(Some(close)) = self.close_rects.get(index) {
                if close.contains_point(pos) {
                    return Some(WorkspaceTabStripHit::CloseButton {
                        index,
                        slot_id: item.slot_id,
                    });
                }
            }
            if let Some(rect) = self.tab_rects.get(index) {
                if rect.size.x > 0.0 && rect.size.y > 0.0 && rect.contains_point(pos) {
                    return Some(WorkspaceTabStripHit::TabCard {
                        index,
                        slot_id: item.slot_id,
                    });
                }
            }
        }
        None
    }

    /// 将滚轮增量转换为新的合法水平滚动偏移（纵向滚轮自动折算为横向滚动）。
    #[must_use]
    pub fn apply_wheel_scroll(&self, wheel_delta: Vec2) -> f32 {
        if self.max_scroll_x <= 0.0 {
            return 0.0;
        }
        let primary = if wheel_delta.x.abs() > 0.01 {
            wheel_delta.x
        } else {
            -wheel_delta.y
        };
        (self.scroll_x + primary * 40.0).clamp(0.0, self.max_scroll_x)
    }
}

/// 单窗格壳层融合标题栏的严格互补热区布局结果。
///
/// 不变量：
/// - `tab_strip`（含每张 Tab 卡片、关闭钮、溢出钮、`+` 钮）、`drag_strip` 与 `caption_buttons`
///   三者两两面积交集恒为 `0`（严格互补无重叠）；
/// - `drag_strip` 仅占据「标签条占用右沿」至「窗口控制钮左沿」之间的空白带，
///   在窗口足够宽时至少保留 [`TITLE_BAR_MIN_DRAG_WIDTH`]（48dp）。
#[derive(Clone, Debug, PartialEq)]
pub struct FusedTitleBarLayout {
    /// 整条融合标题栏包围盒。
    pub bar_rect: Rect,
    /// 标签条布局详情。
    pub tab_strip: WorkspaceTabStripLayout,
    /// 标题栏空白拖动区矩形（双击最大化/还原、单击拖动窗口）。
    pub drag_strip_rect: Rect,
    /// 右侧系统窗口控制按钮组矩形。
    pub caption_buttons_rect: Rect,
}

/// 计算单窗格壳层融合标题栏的严格互补几何布局。
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn compute_fused_title_bar_layout(
    bar_rect: Rect,
    items: &[WorkspaceTabVisualItem],
    scroll_x: f32,
    min_tab_width: f32,
    max_tab_width: f32,
    allow_add: bool,
    left_reserved_width: f32,
    caption_buttons_width: f32,
) -> FusedTitleBarLayout {
    let total_w = bar_rect.size.x.max(0.0);
    let caption_w = caption_buttons_width.max(0.0).min(total_w);
    let caption_buttons_rect = Rect::new(
        bar_rect.max().x - caption_w,
        bar_rect.origin.y,
        caption_w,
        bar_rect.size.y,
    );

    let left_pad = left_reserved_width
        .max(0.0)
        .min((total_w - caption_w).max(0.0));
    let remaining_after_caption = (total_w - caption_w - left_pad).max(0.0);
    let min_drag = TITLE_BAR_MIN_DRAG_WIDTH.min(remaining_after_caption);
    let max_tab_strip_w = (remaining_after_caption - min_drag).max(0.0);

    let tab_strip_bounds = Rect::new(
        bar_rect.origin.x + left_pad,
        bar_rect.origin.y,
        max_tab_strip_w,
        bar_rect.size.y,
    );
    let tab_strip = WorkspaceTabStripLayout::compute(
        tab_strip_bounds,
        items,
        scroll_x,
        min_tab_width,
        max_tab_width,
        allow_add,
        true,
    );

    // 空白拖动带严格从标签条实际占用右沿起始，止于窗口控制钮左沿。
    let drag_x = tab_strip
        .occupied_right_x
        .min(caption_buttons_rect.origin.x);
    let drag_w = (caption_buttons_rect.origin.x - drag_x).max(0.0);
    let drag_strip_rect = Rect::new(drag_x, bar_rect.origin.y, drag_w, bar_rect.size.y);

    FusedTitleBarLayout {
        bar_rect,
        tab_strip,
        drag_strip_rect,
        caption_buttons_rect,
    }
}

// ============================================================================
// 4. 嵌套工作台渲染度量与级联 `top_inset`
// ============================================================================

/// 嵌套工作台单层级的视觉令牌与级联 `top_inset` 度量。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NestedFrameMetrics {
    /// 当前嵌套深度（顶层为 `0`，第一层 `Nested` 为 `1`，上限受 `max_nesting_depth` 约束）。
    pub depth: usize,
    /// 从外层壳层与祖先标签栏累计传入的顶部避让高度（dp）。
    pub inherited_top_inset: f32,
    /// 当前层级自身标签条占用的高度（dp）。
    pub own_header_height: f32,
    /// 向下传递给子内容或更深层嵌套工作台的累计 `top_inset`（dp）。
    pub child_top_inset: f32,
    /// 按深度递进的背景表面令牌。
    pub surface_token: Token,
    /// 按深度递进的边框令牌。
    pub border_token: Token,
    /// 当前聚焦窗格轻量视觉高亮边框令牌。
    pub focus_border_token: Token,
}

impl NestedFrameMetrics {
    /// 根据当前嵌套深度、外层传入的 `inherited_top_inset` 与本层头部高度推导级联度量。
    #[must_use]
    pub fn resolve(depth: usize, inherited_top_inset: f32, own_header_height: f32) -> Self {
        let inherited = inherited_top_inset.max(0.0);
        let own = own_header_height.max(0.0);
        Self {
            depth,
            inherited_top_inset: inherited,
            own_header_height: own,
            child_top_inset: inherited + own,
            surface_token: Token::workspace_nested_bg(depth),
            border_token: Token::workspace_nested_border(depth),
            focus_border_token: Token::WORKSPACE_PANE_FOCUS_BORDER,
        }
    }
}

// ============================================================================
// 5. 工作区外壳可挂载 `UiWidget` 实现（供 `WorkspaceWindowShell` 真实发射）
// ============================================================================

/// 工作区标签栏控件（支持融合态与内嵌态，发射严格互补的 Tab 卡片、`×` 关闭钮、
/// 溢出触发钮、`+` 新建钮与融合态空白拖动区热区）。
#[derive(Clone, Debug, PartialEq)]
pub struct WorkspaceTabStripWidget {
    /// 所属标签组键（用于派生确定性子热区键）。
    pub group_key: u64,
    /// 标签条目列表。
    pub items: Vec<WorkspaceTabVisualItem>,
    /// 当前横向滚动偏移。
    pub scroll_x: f32,
    /// 最小单标签宽度（默认 `100.0`）。
    pub min_tab_width: f32,
    /// 最大单标签宽度（默认 `240.0`）。
    pub max_tab_width: f32,
    /// 是否显示 `+` 新建标签按钮。
    pub allow_add: bool,
    /// 是否处于单窗格壳层融合模式。
    pub fused_style: bool,
    /// 融合态左侧预留宽度。
    pub left_reserved_width: f32,
    /// 融合态右侧窗口控制钮预留宽度（仅融合态生效）。
    pub caption_reserved_width: f32,
    /// 融合态空白拖动区归属的节点键（通常为 `TITLE_BAR_DRAG_ID`）。
    pub drag_hit_id: Option<u64>,
    /// 所在 Z 序插槽（融合态为 `FusedTabStrip`，分屏内嵌态为 `WorkspacePane`）。
    pub z_layer: WorkspaceZLayer,
    /// 整体视觉不透明度（由沉浸顶栏折叠状态机驱动）。
    pub opacity: f32,
    /// 当前是否被上层 `WindowContentOverlay` 或模态框屏蔽底层交互。
    pub interaction_blocked: bool,
}

impl WorkspaceTabStripWidget {
    /// 创建默认配置的内嵌标签栏控件。
    #[must_use]
    pub fn embedded(group_key: u64, items: Vec<WorkspaceTabVisualItem>) -> Self {
        Self {
            group_key,
            items,
            scroll_x: 0.0,
            min_tab_width: WORKSPACE_TAB_MIN_WIDTH,
            max_tab_width: WORKSPACE_TAB_MAX_WIDTH,
            allow_add: true,
            fused_style: false,
            left_reserved_width: 0.0,
            caption_reserved_width: 0.0,
            drag_hit_id: None,
            z_layer: WorkspaceZLayer::WorkspacePane,
            opacity: 1.0,
            interaction_blocked: false,
        }
    }

    /// 创建单窗格壳层融合标题栏标签条控件。
    #[must_use]
    pub fn fused(
        group_key: u64,
        items: Vec<WorkspaceTabVisualItem>,
        caption_reserved_width: f32,
        drag_hit_id: u64,
    ) -> Self {
        Self {
            group_key,
            items,
            scroll_x: 0.0,
            min_tab_width: WORKSPACE_TAB_MIN_WIDTH,
            max_tab_width: WORKSPACE_TAB_MAX_WIDTH,
            allow_add: true,
            fused_style: true,
            left_reserved_width: 0.0,
            caption_reserved_width,
            drag_hit_id: Some(drag_hit_id),
            z_layer: WorkspaceZLayer::FusedTabStrip,
            opacity: 1.0,
            interaction_blocked: false,
        }
    }
}

impl UiWidget for WorkspaceTabStripWidget {
    type State = ();

    fn intrinsic_size(&self, _text_ctx: &mut TextCtx<'_>) -> Vec2 {
        let h = if self.fused_style {
            TITLE_BAR_FUSED_HEIGHT
        } else {
            36.0
        };
        Vec2::new(320.0, h)
    }

    fn reduce(&self, _state: &mut Self::State, _rect: Rect, event: &WidgetInputEvent) -> bool {
        if self.interaction_blocked {
            return false;
        }
        // 在标签条内命中关闭钮、溢出钮或 `+` 钮时消费 PointerDown，避免冒泡到标题栏拖动区。
        matches!(event, WidgetInputEvent::PointerDown { .. })
    }

    fn emit_laid_out(
        &self,
        node: u64,
        rect: Rect,
        _control: ControlState,
        _state: &Self::State,
        text_ctx: &mut TextCtx<'_>,
    ) -> WidgetOutput {
        let mut out = WidgetOutput::default();
        if rect.size.x <= 0.0 || rect.size.y <= 0.0 || self.opacity <= 0.001 {
            return out;
        }

        let base_z = self.z_layer.z_base();
        let hit_layer = self.z_layer.hit_layer();
        let opacity = self.opacity.clamp(0.0, 1.0);

        // 背景表面。
        let mut bg = surface(
            rect,
            0.0,
            if self.fused_style {
                Token::HEADER_BG
            } else {
                Token::SURFACE_SUNKEN
            },
            base_z,
        );
        bg.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(base_z, opacity);
        out.primitives.push(bg);

        let (strip_layout, drag_strip_opt) = if self.fused_style {
            let fused = compute_fused_title_bar_layout(
                rect,
                &self.items,
                self.scroll_x,
                self.min_tab_width,
                self.max_tab_width,
                self.allow_add,
                self.left_reserved_width,
                self.caption_reserved_width,
            );
            (fused.tab_strip, Some(fused.drag_strip_rect))
        } else {
            (
                WorkspaceTabStripLayout::compute(
                    rect,
                    &self.items,
                    self.scroll_x,
                    self.min_tab_width,
                    self.max_tab_width,
                    self.allow_add,
                    false,
                ),
                None,
            )
        };

        // 融合态空白拖动区：仅占标签条右侧至窗口控制钮左侧的空白带，layer = 0 最低优先级。
        if let Some(drag_rect) = drag_strip_opt {
            if drag_rect.size.x > 0.0 && drag_rect.size.y > 0.0 && !self.interaction_blocked {
                let drag_id = self.drag_hit_id.unwrap_or(node);
                out.hit = Some(HitRegion::new(drag_id, 0, 0, drag_rect));
            }
        } else if !self.interaction_blocked {
            out.hit = Some(HitRegion::new(node, 0, 0, rect));
        }

        let card_z = base_z.saturating_add(20);
        let text_z = base_z.saturating_add(30);
        let close_z = base_z.saturating_add(40);

        // 逐项发射 Tab 卡片与独立 `×` 关闭钮热区。
        for (index, item) in self.items.iter().enumerate() {
            let card_rect = strip_layout.tab_rects[index];
            if card_rect.size.x <= 0.5 || card_rect.size.y <= 0.5 {
                continue;
            }
            let card_key = workspace_tab_card_node(self.group_key, item.slot_id);
            let card_bg = if item.active {
                Token::WORKSPACE_SURFACE
            } else {
                Token::SURFACE_RAISED
            };
            let radii = if self.fused_style {
                [TAB_SHELL_CORNER_RADIUS, TAB_SHELL_CORNER_RADIUS, 0.0, 0.0]
            } else {
                [4.0, 4.0, 0.0, 0.0]
            };
            let mut card_prim = instance(
                card_rect,
                radii,
                card_bg,
                if item.active {
                    Token::DIVIDER
                } else {
                    Token::NONE
                },
                if item.active { 1.0 } else { 0.0 },
                0.0,
                PrimType::RoundedRect,
                SubElement::Background,
                card_z,
            );
            card_prim.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(card_z, opacity);
            out.primitives.push(card_prim);

            // 标签标题文本。
            let label_right = strip_layout.close_rects[index]
                .map_or(card_rect.max().x - 8.0, |c| c.origin.x - 4.0);
            let label_rect = Rect::new(
                card_rect.origin.x + 10.0,
                card_rect.origin.y,
                (label_right - (card_rect.origin.x + 10.0)).max(0.0),
                card_rect.size.y,
            );
            if label_rect.size.x > 4.0 {
                let text_token = if item.active {
                    Token::TEXT_PRIMARY
                } else {
                    Token::TEXT_SECONDARY
                };
                let shaped = text_ctx.shape_line_ellipsized(
                    &item.title,
                    label_rect,
                    12.0,
                    500,
                    AlignX::Left,
                    AlignY::Middle,
                );
                glyphs(
                    &shaped,
                    text_token,
                    text_z,
                    &mut out.primitives,
                    &mut out.payloads,
                );
            }

            // Tab 卡片独占自身热区（位于空白拖动带之上）。
            if !self.interaction_blocked {
                out.sub_hits.push(
                    HitRegion::new(card_key, hit_layer, u32::from(card_z), card_rect)
                        .with_cursor(CursorKind::Pointer),
                );
            }

            // 独立 `×` 关闭钮：热区 Z 值高于 Tab 卡片主体，保证悬停/按下 `×` 严格屏蔽 Tab 起拖。
            if let Some(close_rect) = strip_layout.close_rects[index] {
                let close_key = workspace_tab_close_node(self.group_key, item.slot_id);
                let mut close_prim = outlined(
                    close_rect,
                    4.0,
                    Token::NONE,
                    Token::TEXT_SECONDARY,
                    1.0,
                    0.0,
                    close_z,
                );
                close_prim.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(close_z, opacity);
                out.primitives.push(close_prim);

                if !self.interaction_blocked {
                    out.sub_hits.push(
                        HitRegion::new(close_key, hit_layer, u32::from(close_z), close_rect)
                            .with_cursor(CursorKind::Pointer),
                    );
                }
            }
        }

        // 右侧溢出下拉清单触发钮（仅在窄分屏溢出时发射）。
        if let Some(ov_rect) = strip_layout.overflow_button_rect {
            let ov_key = workspace_tab_overflow_node(self.group_key);
            let ov_z = base_z.saturating_add(35);
            let mut ov_prim = outlined(
                ov_rect,
                4.0,
                Token::CONTROL_FILL,
                Token::CONTROL_STROKE,
                1.0,
                0.0,
                ov_z,
            );
            ov_prim.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(ov_z, opacity);
            out.primitives.push(ov_prim);
            let shaped =
                text_ctx.shape_line("v", ov_rect, 11.0, 500, AlignX::Center, AlignY::Middle);
            glyphs(
                &shaped,
                Token::TEXT_PRIMARY,
                ov_z.saturating_add(2),
                &mut out.primitives,
                &mut out.payloads,
            );
            if !self.interaction_blocked {
                out.sub_hits.push(
                    HitRegion::new(ov_key, hit_layer, u32::from(ov_z), ov_rect)
                        .with_cursor(CursorKind::Pointer),
                );
            }
        }

        // 末尾 `+` 新建标签按钮。
        if let Some(add_rect) = strip_layout.add_button_rect {
            let add_key = workspace_tab_add_node(self.group_key);
            let add_z = base_z.saturating_add(30);
            let mut add_prim = outlined(
                add_rect,
                4.0,
                Token::CONTROL_FILL,
                Token::CONTROL_STROKE,
                1.0,
                0.0,
                add_z,
            );
            add_prim.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(add_z, opacity);
            out.primitives.push(add_prim);
            let shaped =
                text_ctx.shape_line("+", add_rect, 13.0, 500, AlignX::Center, AlignY::Middle);
            glyphs(
                &shaped,
                Token::TEXT_PRIMARY,
                add_z.saturating_add(2),
                &mut out.primitives,
                &mut out.payloads,
            );
            if !self.interaction_blocked {
                out.sub_hits.push(
                    HitRegion::new(add_key, hit_layer, u32::from(add_z), add_rect)
                        .with_cursor(CursorKind::Pointer),
                );
            }
        }

        out.a11y = Some(A11yNode::new(
            Role::TabList,
            "Workspace Tabs".to_owned(),
            rect,
        ));
        out
    }
}

/// 工作区窗格装饰外框控件：按嵌套深度应用递进背景与边框令牌，并在聚焦态提供轻量视觉高亮。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkspacePaneFrameWidget {
    /// 嵌套深度（`0` 为顶层，`1..=3` 为递进嵌套深度）。
    pub nesting_depth: usize,
    /// 当前窗格是否处于聚焦态。
    pub focused: bool,
    /// 图元基准深度。
    pub z: u16,
}

impl WorkspacePaneFrameWidget {
    /// 构造工作区窗格装饰外框控件。
    #[must_use]
    pub const fn new(nesting_depth: usize, focused: bool) -> Self {
        Self {
            nesting_depth,
            focused,
            z: WORKSPACE_Z_PANE,
        }
    }
}

impl UiWidget for WorkspacePaneFrameWidget {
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
        if rect.size.x <= 0.0 || rect.size.y <= 0.0 {
            return out;
        }
        let metrics = NestedFrameMetrics::resolve(self.nesting_depth, 0.0, 0.0);
        let border_token = if self.focused {
            metrics.focus_border_token
        } else {
            metrics.border_token
        };
        let border_width = if self.focused { 1.5 } else { 1.0 };
        out.primitives.push(outlined(
            rect,
            0.0,
            metrics.surface_token,
            border_token,
            border_width,
            0.0,
            self.z,
        ));
        out
    }
}

/// `L3 WindowContentOverlay` 全幅覆盖拦截控件。
///
/// 位于 `L2 DockingOverlay (620)` 之上、`L4 TitleBarControls (704)` 之下：
/// 发射全幅拦截命中区（`layer = BUTTON_LAYER, z = WORKSPACE_Z_WINDOW_CONTENT_OVERLAY`），
/// 在不遮挡右上角系统窗口控制按钮的前提下，自动阻断底层分屏分隔条与标签页拖拽。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkspaceContentOverlayScrim {
    /// 遮罩背景不透明度（`0.0..=1.0`，默认 `0.55`）。
    pub scrim_opacity: f32,
}

impl Default for WorkspaceContentOverlayScrim {
    fn default() -> Self {
        Self {
            scrim_opacity: 0.55,
        }
    }
}

impl UiWidget for WorkspaceContentOverlayScrim {
    type State = ();

    fn intrinsic_size(&self, _text_ctx: &mut TextCtx<'_>) -> Vec2 {
        Vec2::new(1.0, 1.0)
    }

    fn reduce(&self, _state: &mut Self::State, _rect: Rect, event: &WidgetInputEvent) -> bool {
        // 消费指针按压，阻断事件穿透至底层分屏分隔条与标签条。
        matches!(event, WidgetInputEvent::PointerDown { .. })
    }

    fn emit_laid_out(
        &self,
        node: u64,
        rect: Rect,
        _control: ControlState,
        _state: &Self::State,
        _text_ctx: &mut TextCtx<'_>,
    ) -> WidgetOutput {
        let mut out = WidgetOutput::default();
        if rect.size.x <= 0.0 || rect.size.y <= 0.0 {
            return out;
        }
        let z = WorkspaceZLayer::WindowContentOverlay.z_base();
        let mut bg = surface(rect, 0.0, Token::SCRIM, z);
        bg.z_and_opacity =
            GpuPrimitiveInstance::pack_z_opacity(z, self.scrim_opacity.clamp(0.0, 1.0));
        out.primitives.push(bg);
        out.hit = Some(HitRegion::new(
            node,
            WorkspaceZLayer::WindowContentOverlay.hit_layer(),
            u32::from(z),
            rect,
        ));
        out.a11y = Some(A11yNode::new(
            Role::Dialog,
            "Window Content Overlay".to_owned(),
            rect,
        ));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z_layers_are_strictly_monotonic() {
        for pair in WorkspaceZLayer::ALL.windows(2) {
            assert!(
                pair[0].z_base() < pair[1].z_base(),
                "{:?} ({}) must be below {:?} ({})",
                pair[0],
                pair[0].z_base(),
                pair[1],
                pair[1].z_base()
            );
        }
        assert!(WorkspaceZLayer::WindowContentOverlay.blocks_workspace_interaction());
        assert!(WorkspaceZLayer::ModalPopup.blocks_workspace_interaction());
        assert!(!WorkspaceZLayer::WorkspacePane.blocks_workspace_interaction());
        assert!(!WorkspaceZLayer::TitleBarControls.blocks_workspace_interaction());
    }

    #[test]
    fn fused_title_bar_hotzones_are_strictly_complementary() {
        let items = vec![
            WorkspaceTabVisualItem {
                slot_id: 1,
                title: "Alpha".to_owned(),
                active: true,
                pinned: false,
                closable: true,
                is_nested: false,
                dirty: false,
            },
            WorkspaceTabVisualItem {
                slot_id: 2,
                title: "Beta".to_owned(),
                active: false,
                pinned: false,
                closable: true,
                is_nested: false,
                dirty: false,
            },
        ];
        let layout = compute_fused_title_bar_layout(
            Rect::new(0.0, 0.0, 1000.0, TITLE_BAR_FUSED_HEIGHT),
            &items,
            0.0,
            WORKSPACE_TAB_MIN_WIDTH,
            WORKSPACE_TAB_MAX_WIDTH,
            true,
            0.0,
            138.0,
        );

        // 标签条占用区、空白拖动带与窗口控制钮三者严格互补且无重叠。
        assert!(layout.tab_strip.occupied_right_x <= layout.drag_strip_rect.origin.x + 1e-4);
        assert!(layout.drag_strip_rect.max().x <= layout.caption_buttons_rect.origin.x + 1e-4);
        assert!(layout.drag_strip_rect.width() >= TITLE_BAR_MIN_DRAG_WIDTH);
        for card in &layout.tab_strip.tab_rects {
            assert!(card.intersect(&layout.drag_strip_rect).is_empty());
            assert!(card.intersect(&layout.caption_buttons_rect).is_empty());
        }

        // 悬停/命中 `×` 关闭钮返回 CloseButton，而非 TabCard。
        let close_rect = layout.tab_strip.close_rects[0].expect("close rect");
        assert_eq!(
            layout.tab_strip.hit_test(&items, close_rect.center()),
            Some(WorkspaceTabStripHit::CloseButton {
                index: 0,
                slot_id: 1
            })
        );
    }

    #[test]
    fn chrome_collapse_follows_700ms_dwell_500ms_fade_and_forced_expand_rules() {
        let mut state = ChromeCollapseState::default();
        let base_input = ChromeCollapseInput {
            allow_chrome_collapse: true,
            is_split: false,
            drag_docking_active: false,
            popup_open: false,
            pointer_pos: Some(Vec2::new(300.0, 200.0)),
            full_bar_height: TITLE_BAR_FUSED_HEIGHT,
        };

        // 指针离开顶栏 -> 进入 Holding。
        state.advance(16.0, base_input);
        assert_eq!(state.phase(), ChromeCollapsePhase::Holding);
        assert!((state.opacity() - 1.0).abs() < 1e-5);

        // 停顿 600ms 仍保持展开。
        state.advance(600.0, base_input);
        assert_eq!(state.phase(), ChromeCollapsePhase::Holding);
        assert!((state.opacity() - 1.0).abs() < 1e-5);

        // 再过 350ms（超出 700ms 停顿 250ms）-> 进入 FadingOut 中点（不透明度 0.5）。
        state.advance(350.0, base_input);
        assert_eq!(state.phase(), ChromeCollapsePhase::FadingOut);
        assert!((state.opacity() - 0.5).abs() < 0.02);

        // 再过 250ms（满 500ms 淡出）-> 完全折叠。
        state.advance(250.0, base_input);
        assert_eq!(state.phase(), ChromeCollapsePhase::Collapsed);
        assert!((state.opacity() - 0.0).abs() < 1e-5);

        // 悬停顶边（y <= 6dp）滑出展开。
        let edge_hover = ChromeCollapseInput {
            pointer_pos: Some(Vec2::new(300.0, 3.0)),
            ..base_input
        };
        state.advance(160.0, edge_hover);
        assert_eq!(state.phase(), ChromeCollapsePhase::Expanded);
        assert!((state.opacity() - 1.0).abs() < 1e-5);

        // 再次折叠后，拖拽停靠期或分屏均强制立即展开。
        state.advance(16.0, base_input);
        state.advance(1300.0, base_input);
        assert!(state.is_collapsed());

        state.advance(
            16.0,
            ChromeCollapseInput {
                drag_docking_active: true,
                ..base_input
            },
        );
        assert_eq!(state.phase(), ChromeCollapsePhase::Expanded);

        state.advance(16.0, base_input);
        state.advance(1300.0, base_input);
        assert!(state.is_collapsed());

        state.advance(
            16.0,
            ChromeCollapseInput {
                is_split: true,
                ..base_input
            },
        );
        assert_eq!(state.phase(), ChromeCollapsePhase::Expanded);
    }

    #[test]
    fn narrow_strip_clamps_tab_width_and_enables_overflow_scroll() {
        let items: Vec<WorkspaceTabVisualItem> = (1..=6)
            .map(|id| WorkspaceTabVisualItem {
                slot_id: id,
                title: format!("Tab {id}"),
                active: id == 1,
                pinned: false,
                closable: true,
                is_nested: false,
                dirty: false,
            })
            .collect();
        let layout = WorkspaceTabStripLayout::compute(
            Rect::new(0.0, 0.0, 320.0, 36.0),
            &items,
            0.0,
            WORKSPACE_TAB_MIN_WIDTH,
            WORKSPACE_TAB_MAX_WIDTH,
            true,
            false,
        );
        assert!((layout.effective_tab_width - WORKSPACE_TAB_MIN_WIDTH).abs() < 1e-4);
        assert!(layout.is_overflowing);
        assert!(layout.overflow_button_rect.is_some());
        assert!(layout.max_scroll_x > 0.0);
        let scrolled = layout.apply_wheel_scroll(Vec2::new(0.0, -3.0));
        assert!(scrolled > 0.0 && scrolled <= layout.max_scroll_x);
    }

    #[test]
    fn nested_frame_metrics_cascade_top_inset_and_depth_tokens() {
        let d0 = NestedFrameMetrics::resolve(0, 0.0, TITLE_BAR_FUSED_HEIGHT);
        let d1 = NestedFrameMetrics::resolve(1, d0.child_top_inset, 36.0);
        let d2 = NestedFrameMetrics::resolve(2, d1.child_top_inset, 36.0);
        assert!((d0.child_top_inset - 48.0).abs() < 1e-4);
        assert!((d1.inherited_top_inset - 48.0).abs() < 1e-4);
        assert!((d1.child_top_inset - 84.0).abs() < 1e-4);
        assert!((d2.inherited_top_inset - 84.0).abs() < 1e-4);
        assert_ne!(d0.surface_token, d1.surface_token);
        assert_ne!(d1.surface_token, d2.surface_token);
        assert_ne!(d1.border_token, d2.border_token);
    }
}
