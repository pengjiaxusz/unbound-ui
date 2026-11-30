//! 事务生命周期事件、关闭前拦截钩子契约与标签克隆结果定义。

use serde::{Deserialize, Serialize};

use crate::id::{ContentId, NodeId, SlotId, WindowId};
use crate::tree::TabSlot;

/// 事务提交后精准产出的内容生命周期事件，取代宿主全树孤儿扫描。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WorkspaceLifecycleEvent {
    /// 标签在同窗口内从一个标签组移动到另一个标签组（同窗 `ContentId` 零重建）。
    MovedWithinWindow {
        /// 被移动的槽位标识。
        slot_id: SlotId,
        /// 随槽位迁移的全部内容标识。
        content_ids: Vec<ContentId>,
        /// 来源标签组。
        from_group: NodeId,
        /// 目标标签组。
        to_group: NodeId,
    },
    /// 标签从当前窗口摘离以执行跨窗口迁移。
    DetachedForTransfer {
        /// 被摘离的槽位标识。
        slot_id: SlotId,
        /// 随槽位迁出的全部内容标识。
        content_ids: Vec<ContentId>,
        /// 来源窗口标识。
        from_window: WindowId,
        /// 来源标签组。
        from_group: NodeId,
    },
    /// 跨窗口迁移来的标签已挂载到当前窗口。
    AttachedFromTransfer {
        /// 被挂载的槽位标识。
        slot_id: SlotId,
        /// 随槽位迁入的全部内容标识。
        content_ids: Vec<ContentId>,
        /// 目标窗口标识。
        to_window: WindowId,
        /// 目标标签组。
        to_group: NodeId,
    },
    /// 标签已关闭，宿主可释放对应页面状态；同时携带关闭前原始索引与完整槽位快照（保留嵌套子树）。
    Closed {
        /// 已关闭的槽位标识。
        slot_id: SlotId,
        /// 已关闭槽位包含的全部内容标识。
        content_ids: Vec<ContentId>,
        /// 关闭前所属标签组。
        from_group: NodeId,
        /// 关闭前在标签组内的原始索引。
        #[serde(default)]
        tab_index: usize,
        /// 关闭前的完整槽位快照（普通页为 `TabSlotKind::Page`，嵌套工作台保留完整 `TabSlotKind::Nested` 子树）。
        #[serde(default)]
        closed_slot: Option<TabSlot>,
    },
    /// 固定标签在跨组、分屏或跨窗拖拽越界时被自动解除固定。
    UnpinnedByDrag {
        /// 被自动解除固定的槽位标识。
        slot_id: SlotId,
        /// 随槽位迁移的全部内容标识。
        content_ids: Vec<ContentId>,
        /// 目标窗口标识。
        window_id: WindowId,
        /// 目标标签组标识。
        group_id: NodeId,
    },
    /// 归一化或自定义事务裁剪后检测到未显式关闭/迁出的孤儿内容。
    PrunedOrphans {
        /// 被清理的孤儿内容标识列表。
        content_ids: Vec<ContentId>,
    },
}

impl WorkspaceLifecycleEvent {
    /// 判断该事件是否为拖拽越界触发的自动解除固定事件。
    pub const fn is_unpinned_by_drag(&self) -> bool {
        matches!(self, Self::UnpinnedByDrag { .. })
    }
}

/// 关闭前拦截钩子的决策结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CloseDecision {
    /// 允许继续关闭。
    Allow,
    /// 拦截并取消本次关闭（无副作用）。
    Cancel,
}

/// 触发关闭检查的操作来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CloseReason {
    /// 单个标签关闭。
    SingleTab,
    /// 批量关闭左侧标签。
    BatchLeft,
    /// 批量关闭右侧标签。
    BatchRight,
    /// 批量关闭其他标签。
    BatchOthers,
    /// 关闭整个标签组。
    CloseGroup,
}

/// 传递给 `before_close` 拦截钩子的上下文信息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BeforeCloseContext {
    /// 当前窗口标识。
    pub window_id: WindowId,
    /// 所属标签组标识。
    pub group_id: NodeId,
    /// 待关闭槽位标识。
    pub slot_id: SlotId,
    /// 该槽位关联的全部 `ContentId`（嵌套工作台会展开内部全部页面）。
    pub content_ids: Vec<ContentId>,
    /// 关闭来源类型。
    pub reason: CloseReason,
}

/// 关闭前拦截钩子契约（用于未保存修改确认、关键任务防误关等场景）。
pub trait BeforeCloseHook {
    /// 在执行关闭前由宿主决策放行或取消。
    fn before_close(&mut self, ctx: &BeforeCloseContext) -> CloseDecision;
}

impl<F> BeforeCloseHook for F
where
    F: FnMut(&BeforeCloseContext) -> CloseDecision,
{
    fn before_close(&mut self, ctx: &BeforeCloseContext) -> CloseDecision {
        self(ctx)
    }
}

/// 默认全部放行的关闭钩子实现。
#[derive(Debug, Default, Clone, Copy)]
pub struct AllowAllCloseHook;

impl BeforeCloseHook for AllowAllCloseHook {
    fn before_close(&mut self, _ctx: &BeforeCloseContext) -> CloseDecision {
        CloseDecision::Allow
    }
}

/// 单个标签关闭操作的最终结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CloseTabOutcome {
    /// 标签已正常关闭。
    Closed {
        /// 已关闭的槽位标识。
        closed_slot_id: SlotId,
        /// 本次事务产出的生命周期事件。
        events: Vec<WorkspaceLifecycleEvent>,
    },
    /// 触发 `LastTabPolicy::ReplaceWithDefault`，原标签已关闭并替换为默认页。
    ReplacedWithDefault {
        /// 原关闭槽位标识。
        closed_slot_id: SlotId,
        /// 新生成的默认页槽位标识。
        replacement_slot_id: SlotId,
        /// 本次事务产出的生命周期事件。
        events: Vec<WorkspaceLifecycleEvent>,
    },
    /// 触发 `LastTabPolicy::CloseWindow`，提示宿主在帧尾关闭当前窗口。
    CloseWindowRequested {
        /// 被关闭的最后一个槽位标识。
        closed_slot_id: SlotId,
        /// 本次关闭产出的生命周期事件。
        events: Vec<WorkspaceLifecycleEvent>,
    },
    /// 被 `before_close` 钩子取消，状态保持不变。
    Cancelled {
        /// 被取消关闭的槽位标识。
        slot_id: SlotId,
    },
    /// 触发 `LastTabPolicy::PreventClose`，阻止关闭最后一个标签页。
    PreventedLastTab {
        /// 被阻止关闭的槽位标识。
        slot_id: SlotId,
    },
}

/// 标签克隆原语所需的宿主回调契约。
pub trait CloneProvider {
    /// 判断指定内容是否为全局单例（单例严格禁止复制）。
    fn is_singleton(&self, content_id: ContentId) -> bool;

    /// 为非单例内容克隆生成新的 `ContentId`。
    fn clone_content(&mut self, content_id: ContentId) -> ContentId;
}

/// `clone_tab` 原语的执行结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CloneOutcome {
    /// 克隆成功，已插入新的槽位及克隆生成的内容。
    Cloned {
        /// 新创建的槽位标识。
        new_slot_id: SlotId,
        /// 本次克隆生成的全部新 `ContentId`。
        new_content_ids: Vec<ContentId>,
    },
    /// 目标为全局单例页面，禁止复制并退化为移动语义。
    FallbackToMoveSingleton {
        /// 原单例槽位标识。
        slot_id: SlotId,
        /// 单例内容标识。
        content_id: ContentId,
    },
    /// 目标为嵌套工作台，但其内部全部页面均为单例，过滤后无可克隆内容，拒绝克隆。
    RejectedAllSingletons {
        /// 被拒绝克隆的嵌套槽位标识。
        slot_id: SlotId,
    },
}
