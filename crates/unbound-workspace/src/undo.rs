//! 单窗拓扑撤销栈（`TopologyUndoStack`）。
//!
//! 仅记录分屏、合并、同窗停靠与松手提交的分割比例等拓扑变更；
//! 明确不记录切换激活标签、切换聚焦窗格、拖动预览偏移，且跨窗迁移不做跨窗反向拉回。

use serde::{Deserialize, Serialize};

use crate::id::NodeId;
use crate::tree::LayoutNode;

/// 拓扑撤销栈默认最大深度。
pub const DEFAULT_TOPOLOGY_UNDO_LIMIT: usize = 64;

/// 触发拓扑撤销记录的变更类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TopologyChangeKind {
    /// 分屏新增窗格。
    Split,
    /// 合并或关闭窗格导致拓扑坍缩。
    Merge,
    /// 同窗内标签停靠迁移。
    DockWithinWindow,
    /// 分隔条拖动松手后的权重提交。
    ResizeCommit,
}

/// 单窗拓扑快照。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TopologySnapshot {
    /// 变更前的完整布局树。
    pub root: LayoutNode,
    /// 变更前的聚焦标签组标识。
    pub focused_group_id: NodeId,
    /// 本条快照对应的拓扑变更类型。
    pub kind: TopologyChangeKind,
}

/// 单窗拓扑撤销/重做栈。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TopologyUndoStack {
    undo_entries: Vec<TopologySnapshot>,
    redo_entries: Vec<TopologySnapshot>,
    max_depth: usize,
}

impl Default for TopologyUndoStack {
    fn default() -> Self {
        Self::new(DEFAULT_TOPOLOGY_UNDO_LIMIT)
    }
}

impl TopologyUndoStack {
    /// 创建指定最大容量的拓扑撤销栈。
    pub fn new(max_depth: usize) -> Self {
        Self {
            undo_entries: Vec::new(),
            redo_entries: Vec::new(),
            max_depth: max_depth.max(1),
        }
    }

    /// 压入一条新的拓扑变更快照，并清空已失效的重做分支。
    pub fn push(&mut self, snapshot: TopologySnapshot) {
        self.redo_entries.clear();
        if self.undo_entries.len() >= self.max_depth {
            let overflow = self.undo_entries.len() + 1 - self.max_depth;
            self.undo_entries.drain(0..overflow);
        }
        self.undo_entries.push(snapshot);
    }

    /// 执行一次撤销：弹出最近快照并将当前状态压入重做栈。
    pub fn undo(
        &mut self,
        current_root: LayoutNode,
        current_focused: NodeId,
    ) -> Option<TopologySnapshot> {
        let prev = self.undo_entries.pop()?;
        self.redo_entries.push(TopologySnapshot {
            root: current_root,
            focused_group_id: current_focused,
            kind: prev.kind,
        });
        Some(prev)
    }

    /// 执行一次重做：弹出重做快照并将当前状态压回撤销栈。
    pub fn redo(
        &mut self,
        current_root: LayoutNode,
        current_focused: NodeId,
    ) -> Option<TopologySnapshot> {
        let next = self.redo_entries.pop()?;
        self.undo_entries.push(TopologySnapshot {
            root: current_root,
            focused_group_id: current_focused,
            kind: next.kind,
        });
        Some(next)
    }

    /// 判断当前是否存在可撤销记录。
    pub fn can_undo(&self) -> bool {
        !self.undo_entries.is_empty()
    }

    /// 判断当前是否存在可重做记录。
    pub fn can_redo(&self) -> bool {
        !self.redo_entries.is_empty()
    }

    /// 返回撤销栈当前条目数。
    pub fn undo_len(&self) -> usize {
        self.undo_entries.len()
    }

    /// 返回重做栈当前条目数。
    pub fn redo_len(&self) -> usize {
        self.redo_entries.len()
    }

    /// 清空全部撤销与重做历史。
    pub fn clear(&mut self) {
        self.undo_entries.clear();
        self.redo_entries.clear();
    }
}
