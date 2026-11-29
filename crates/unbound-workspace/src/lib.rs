//! `unbound-workspace`：零 GPU、零平台、零渲染依赖的纯逻辑工作区内核。
//!
//! 提供强类型身份标识、N 路同向展平工作区布局树、五步原子布局事务（`Clone → Mutate → Normalize → Validate → Commit`）、
//! 焦点窗格与 Pane Zoom 视图态、固定标签分区隔离、尾标签与关闭激活策略、标签克隆原语、
//! 精准生命周期事件、关闭前拦截钩子、单窗拓扑撤销栈、命令集、四级 `Esc` 取消链及开箱即用策略配置。

pub mod command;
pub mod error;
pub mod events;
pub mod id;
pub mod policy;
pub mod transaction;
pub mod tree;
pub mod undo;
pub mod workspace;

pub use command::{BatchCloseScope, EscCancelContext, EscCancelStep, WorkspaceCommand};
pub use error::WorkspaceError;
pub use events::{
    AllowAllCloseHook, BeforeCloseContext, BeforeCloseHook, CloneOutcome, CloneProvider,
    CloseDecision, CloseReason, CloseTabOutcome, WorkspaceLifecycleEvent,
};
pub use id::{ContentId, IdGenerator, NodeId, SlotId, WindowId};
pub use policy::{CloseActivationOrder, DragPolicy, LastTabPolicy, WorkspacePolicy};
pub use transaction::{TransactionCommit, WorkspaceTransaction};
pub use tree::{
    find_nearest_surviving_group, normalize_tree, validate_tree, LayoutNode, NormalizedRect,
    SplitDirection, SplitNode, SplitOrientation, TabGroupNode, TabSlot, TabSlotKind,
    WEIGHT_SUM_EPSILON,
};
pub use undo::{
    TopologyChangeKind, TopologySnapshot, TopologyUndoStack, DEFAULT_TOPOLOGY_UNDO_LIMIT,
};
pub use workspace::Workspace;

#[cfg(test)]
mod tests;
