//! 工作区命令集（`WorkspaceCommand`）与 `Esc` 四级取消优先级链（`EscCancelStep`）。

use serde::{Deserialize, Serialize};

use crate::id::{NodeId, SlotId};
use crate::tree::SplitDirection;

/// 批量关闭标签的作用范围（所有范围均严格跳过固定标签）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BatchCloseScope {
    /// 关闭锚点标签左侧的全部普通标签。
    ToLeft,
    /// 关闭锚点标签右侧的全部普通标签。
    ToRight,
    /// 关闭除锚点标签外的全部普通标签。
    Others,
}

/// 工作区标准命令枚举，统一驱动快捷键、菜单与控制面调度。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WorkspaceCommand {
    /// 按空间方向将焦点切换到相邻窗格。
    FocusDirection(SplitDirection),
    /// 将指定标签组（缺省为当前聚焦组）沿四方向之一分屏。
    SplitGroup {
        /// 目标标签组；为 `None` 时默认作用于当前聚焦组。
        group_id: Option<NodeId>,
        /// 分屏方向。
        direction: SplitDirection,
    },
    /// 将当前聚焦组的激活标签移动到指定方向的相邻窗格（若不存在则按该方向新建分屏）。
    MoveActiveTabToAdjacent {
        /// 移动方向。
        direction: SplitDirection,
    },
    /// 微调指定分屏节点中第 `divider_index` 根分隔条两侧的权重比例。
    AdjustSplitWeight {
        /// 分屏节点标识。
        split_id: NodeId,
        /// 分隔条索引（作用于 `divider_index` 与 `divider_index + 1` 两个相邻子项）。
        divider_index: usize,
        /// 权重增量（正值扩大左侧/上侧，负值扩大右侧/下侧）。
        delta: f64,
    },
    /// 切换指定标签组（缺省为当前聚焦组）的 Pane Zoom 视图态。
    ToggleZoom(Option<NodeId>),
    /// 关闭当前聚焦组的激活标签。
    CloseActiveTab,
    /// 关闭指定标签组中的指定槽位。
    CloseTab {
        /// 所属标签组标识。
        group_id: NodeId,
        /// 待关闭槽位标识。
        slot_id: SlotId,
    },
    /// 批量关闭左侧、右侧或其他普通标签（严格跳过固定标签）。
    BatchCloseTabs {
        /// 所属标签组标识。
        group_id: NodeId,
        /// 参照锚点槽位标识。
        anchor_slot_id: SlotId,
        /// 批量关闭范围。
        scope: BatchCloseScope,
    },
    /// 恢复最近关闭的标签页或工作台条目。
    RestoreLastClosed,
    /// 撤销最近一次单窗拓扑变更。
    UndoTopology,
    /// 重做最近一次被撤销的单窗拓扑变更。
    RedoTopology,
    /// 一键切换当前窗口的垂直/水平标签栏布局（`Ctrl+Shift+,`）。
    ToggleVerticalTabs,
    /// 切换垂直标签栏固定展开与折叠窄图标条态。
    ToggleVerticalStripPinned,
}

/// `Esc` 键四级取消优先级链：
/// `CancelActiveDrag > CloseTopPopup > DismissWindowOverlay > ExitPaneZoom`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EscCancelStep {
    /// 第一优先级：取消当前进行中的拖拽停靠会话。
    CancelActiveDrag,
    /// 第二优先级：关闭最顶层弹出菜单或浮层 Popup。
    CloseTopPopup,
    /// 第三优先级：关闭窗口级遮罩覆盖层（`WindowContentOverlay`）。
    DismissWindowOverlay,
    /// 第四优先级：退出当前窗格的 Pane Zoom 放大态。
    ExitPaneZoom,
}

/// 用于求值 `Esc` 取消链的窗口瞬时状态上下文。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EscCancelContext {
    /// 是否存在进行中的拖拽会话。
    pub has_active_drag: bool,
    /// 是否存在打开的顶层 Popup。
    pub has_open_popup: bool,
    /// 是否存在激活的窗口级覆盖层。
    pub has_window_overlay: bool,
    /// 是否处于 Pane Zoom 放大态。
    pub has_pane_zoom: bool,
}

impl EscCancelStep {
    /// 按固定四级优先级返回本次按下 `Esc` 应执行的唯一取消动作。
    pub const fn resolve(ctx: &EscCancelContext) -> Option<Self> {
        if ctx.has_active_drag {
            Some(Self::CancelActiveDrag)
        } else if ctx.has_open_popup {
            Some(Self::CloseTopPopup)
        } else if ctx.has_window_overlay {
            Some(Self::DismissWindowOverlay)
        } else if ctx.has_pane_zoom {
            Some(Self::ExitPaneZoom)
        } else {
            None
        }
    }
}
