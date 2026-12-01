//! 工作区与拖拽停靠的开箱即用策略配置。

use serde::{Deserialize, Serialize};

/// 关闭窗口内最后一个标签页时的行为策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LastTabPolicy {
    /// 阻止关闭，保留最后一个标签页（主窗口默认）。
    PreventClose,
    /// 关闭后立即以默认页替换。
    ReplaceWithDefault,
    /// 请求关闭当前窗口（副窗口默认）。
    CloseWindow,
}

/// 关闭当前激活标签页后的焦点激活顺序策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum CloseActivationOrder {
    /// 优先激活前一个兄弟标签（`index - 1`）；仅当关闭第 0 项时激活新的第 0 项（默认）。
    #[default]
    PreviousSibling,
    /// 优先激活后一个兄弟标签（原 `index` 位置的新项）；若关闭的是末尾项则回落至新的末尾项。
    NextSibling,
}

/// 拖拽与实时停靠交互策略配置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DragPolicy {
    /// 启动拖拽所需的最小指针位移阈值（单位：dp，默认 `5.0`）。
    pub drag_start_threshold: f64,
    /// 将标签页撕离标签栏成为独立窗口的位移阈值（单位：dp，默认 `36.0`）。
    pub tab_tear_out_threshold: f64,
    /// 独立真窗拖回任意可见标签栏触发即时吸回的上下磁吸容差（单位：dp，默认 `8.0`）。
    #[serde(default = "default_tab_reattach_margin")]
    pub tab_reattach_margin: f64,
    /// 是否启用浏览器式实时拆窗与标签栏即时吸回（默认 `true`，ADR-0054）。
    #[serde(default = "default_true")]
    pub browser_live_tab_drag: bool,
    /// 边缘停靠热区占窗格对应维度的比例（默认 `0.25`）。
    pub edge_zone_ratio: f64,
    /// 边缘停靠热区最小宽度/高度（单位：dp，默认 `48.0`）。
    pub edge_zone_min_dp: f64,
    /// 边缘停靠热区最大宽度/高度（单位：dp，默认 `120.0`）。
    pub edge_zone_max_dp: f64,
    /// 副窗停靠悬停驻留确认时长（单位：毫秒，默认 `500`）。
    pub secondary_dock_dwell_ms: u64,
    /// 副窗停靠驻留期间允许的指针抖动半径（单位：dp，默认 `12.0`）。
    pub secondary_dock_jitter_dp: f64,
    /// 外部文件拖拽悬停在标签上自动激活该标签的等待时长（单位：毫秒，默认 `500`）。
    pub file_hover_activate_tab_ms: u64,
    /// 是否启用冻结基准树驱动的实时停靠布局预览（默认 `true`）。
    pub enable_live_layout_preview: bool,
    /// 指针移动超过该距离后自动复位嵌套层级选择（单位：dp，默认 `72.0`）。
    pub level_reset_distance_dp: f64,
}

impl Default for DragPolicy {
    fn default() -> Self {
        Self {
            drag_start_threshold: 5.0,
            tab_tear_out_threshold: 36.0,
            tab_reattach_margin: 8.0,
            browser_live_tab_drag: true,
            edge_zone_ratio: 0.25,
            edge_zone_min_dp: 48.0,
            edge_zone_max_dp: 120.0,
            secondary_dock_dwell_ms: 500,
            secondary_dock_jitter_dp: 12.0,
            file_hover_activate_tab_ms: 500,
            enable_live_layout_preview: true,
            level_reset_distance_dp: 72.0,
        }
    }
}

/// 工作区核心拓扑与行为策略配置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspacePolicy {
    /// 相邻分屏拖动时的最小比例下限（默认 `0.20`）。
    pub min_split_ratio: f64,
    /// 相邻分屏拖动时的最大比例上限（默认 `0.80`）。
    pub max_split_ratio: f64,
    /// 单个窗格的最小逻辑尺寸（单位：dp，默认 `180.0`）。
    pub min_pane_extent: f64,
    /// 嵌套工作台允许的最大深度（默认 `3`）。
    pub max_nesting_depth: usize,
    /// 嵌套工作台未固定且未命名、且仅剩 1 个普通 `Page` 时是否自动拆包坍缩（默认 `true`）。
    pub auto_unwrap_single_nested: bool,
    /// 单窗格模式下是否启用标题栏与标签栏壳层融合（默认 `true`）。
    pub shell_fusion: bool,
    /// 是否允许创建与停靠嵌套工作台（默认 `true`）。
    pub allow_nested_workbench: bool,
    /// 是否允许在适当场景下折叠窗格 Chrome 装饰（默认 `true`）。
    pub allow_chrome_collapse: bool,
    /// 进程级关闭标签历史记录条数上限（默认 `50`）。
    pub closed_history_limit: usize,
    /// 主窗口关闭最后一个标签页时的默认策略（默认 `LastTabPolicy::PreventClose`）。
    pub main_window_last_tab_policy: LastTabPolicy,
    /// 副窗口关闭最后一个标签页时的默认策略（默认 `LastTabPolicy::CloseWindow`）。
    pub secondary_window_last_tab_policy: LastTabPolicy,
    /// 关闭当前激活标签后的焦点激活顺序（默认 `CloseActivationOrder::PreviousSibling`）。
    pub close_activation_order: CloseActivationOrder,
    /// 拖拽与停靠相关阈值策略。
    pub drag: DragPolicy,
}

impl Default for WorkspacePolicy {
    fn default() -> Self {
        Self {
            min_split_ratio: 0.20,
            max_split_ratio: 0.80,
            min_pane_extent: 180.0,
            max_nesting_depth: 3,
            auto_unwrap_single_nested: true,
            shell_fusion: true,
            allow_nested_workbench: true,
            allow_chrome_collapse: true,
            closed_history_limit: 50,
            main_window_last_tab_policy: LastTabPolicy::PreventClose,
            secondary_window_last_tab_policy: LastTabPolicy::CloseWindow,
            close_activation_order: CloseActivationOrder::PreviousSibling,
            drag: DragPolicy::default(),
        }
    }
}

impl WorkspacePolicy {
    /// 根据当前窗口是否为主窗口返回生效的尾标签关闭策略。
    pub const fn last_tab_policy(&self, is_main_window: bool) -> LastTabPolicy {
        if is_main_window {
            self.main_window_last_tab_policy
        } else {
            self.secondary_window_last_tab_policy
        }
    }
}

const fn default_tab_reattach_margin() -> f64 {
    8.0
}

const fn default_true() -> bool {
    true
}
