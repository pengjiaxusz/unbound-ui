//! 工作区结构化错误定义。

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::id::{ColorGroupId, ContentId, NodeId, SlotId};

/// 工作区布局校验、事务提交与操作执行的结构化错误。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WorkspaceError {
    /// 根节点为空（归一化后所有标签组均已清空）。
    EmptyRoot,
    /// 布局树中出现重复的 `NodeId`。
    DuplicateNodeId(NodeId),
    /// 布局树中出现重复的 `SlotId`。
    DuplicateSlotId(SlotId),
    /// 布局树中出现重复的 `ContentId`。
    DuplicateContentId(ContentId),
    /// `SplitNode` 的子节点数量少于 2。
    InvalidSplitChildrenCount {
        /// 出错的分屏节点标识。
        split_id: NodeId,
        /// 实际子节点数量。
        count: usize,
    },
    /// `SplitNode` 的权重数量与子节点数量不一致。
    WeightsLengthMismatch {
        /// 出错的分屏节点标识。
        split_id: NodeId,
        /// 子节点数量。
        children: usize,
        /// 权重数量。
        weights: usize,
    },
    /// `SplitNode` 包含非法权重（非有限值、非正数或大于 1.0）。
    InvalidWeight {
        /// 出错的分屏节点标识。
        split_id: NodeId,
        /// 非法权重所在索引。
        index: usize,
        /// 非法权重值。
        weight: f64,
    },
    /// `SplitNode` 权重总和偏离 1.0 超过容差。
    InvalidWeightSum {
        /// 出错的分屏节点标识。
        split_id: NodeId,
        /// 实际权重总和。
        sum: f64,
    },
    /// `TabGroupNode` 的激活槽位缺失或指向不存在的槽位。
    InvalidActiveSlot {
        /// 出错的标签组标识。
        group_id: NodeId,
        /// 非法或缺失的激活槽位。
        active_slot: Option<SlotId>,
    },
    /// `TabGroupNode` 破坏了固定标签分区不变量（普通标签出现在固定标签之前）。
    InvalidPinnedOrder {
        /// 出错的标签组标识。
        group_id: NodeId,
        /// 违例的固定标签标识。
        slot_id: SlotId,
    },
    /// 目标标签组不存在。
    GroupNotFound(NodeId),
    /// 目标标签槽位不存在。
    SlotNotFound(SlotId),
    /// 目标分屏节点不存在。
    SplitNotFound(NodeId),
    /// 索引越界。
    IndexOutOfBounds {
        /// 请求的索引。
        index: usize,
        /// 集合长度。
        len: usize,
    },
    /// 试图将普通标签排到固定区之前，或将固定标签移入普通区。
    PinnedPartitionViolation {
        /// 被移动的标签槽位标识。
        slot_id: SlotId,
        /// 目标索引。
        target_index: usize,
    },
    /// 策略禁止嵌套工作台。
    NestedWorkbenchDisabled,
    /// 超出允许的最大嵌套层级。
    MaxNestingDepthExceeded {
        /// 策略允许的最大层级。
        max_depth: usize,
        /// 本次操作导致的实际层级。
        attempted_depth: usize,
    },
    /// 检测到循环自嵌套（将槽位或其祖先嵌入自身子树）。
    CyclicNesting {
        /// 触发循环检测的槽位标识。
        slot_id: SlotId,
    },
    /// 非法的比例或偏移数值（如 NaN 或无穷大）。
    InvalidRatio {
        /// 非法比例值。
        ratio: f64,
    },
    /// 拓扑撤销栈为空，无法继续撤销。
    NothingToUndo,
    /// 拓扑重做栈为空，无法继续重做。
    NothingToRedo,
    /// 布局树中出现重复的 `ColorGroupId`。
    DuplicateColorGroupId(ColorGroupId),
    /// 目标标签色彩组不存在。
    ColorGroupNotFound(ColorGroupId),
    /// 固定标签不允许归属标签色彩组。
    PinnedSlotInColorGroup {
        /// 所属标签组标识。
        group_id: NodeId,
        /// 违例的固定标签槽位标识。
        slot_id: SlotId,
        /// 被错误关联的标签色彩组标识。
        color_group_id: ColorGroupId,
    },
    /// 标签色彩组内的槽位未保持连续块排布。
    NonContiguousColorGroup {
        /// 所属标签组标识。
        group_id: NodeId,
        /// 不连续的标签色彩组标识。
        color_group_id: ColorGroupId,
    },
    /// 创建标签色彩组时未提供任何合法的非固定目标槽位。
    EmptyColorGroupSelection,
}

impl fmt::Display for WorkspaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyRoot => write!(f, "workspace root cannot be empty"),
            Self::DuplicateNodeId(id) => write!(f, "duplicate node id: {id}"),
            Self::DuplicateSlotId(id) => write!(f, "duplicate slot id: {id}"),
            Self::DuplicateContentId(id) => write!(f, "duplicate content id: {id}"),
            Self::InvalidSplitChildrenCount { split_id, count } => {
                write!(
                    f,
                    "split {split_id} must have at least 2 children, found {count}"
                )
            }
            Self::WeightsLengthMismatch {
                split_id,
                children,
                weights,
            } => {
                write!(
                    f,
                    "split {split_id} has {children} children but {weights} weights"
                )
            }
            Self::InvalidWeight {
                split_id,
                index,
                weight,
            } => {
                write!(
                    f,
                    "split {split_id} has invalid weight {weight} at index {index}"
                )
            }
            Self::InvalidWeightSum { split_id, sum } => {
                write!(f, "split {split_id} weights sum to {sum}, expected 1.0")
            }
            Self::InvalidActiveSlot {
                group_id,
                active_slot,
            } => {
                write!(
                    f,
                    "group {group_id} has invalid active slot: {active_slot:?}"
                )
            }
            Self::InvalidPinnedOrder { group_id, slot_id } => {
                write!(
                    f,
                    "group {group_id} violates pinned partition order at slot {slot_id}"
                )
            }
            Self::GroupNotFound(id) => write!(f, "tab group not found: {id}"),
            Self::SlotNotFound(id) => write!(f, "tab slot not found: {id}"),
            Self::SplitNotFound(id) => write!(f, "split node not found: {id}"),
            Self::IndexOutOfBounds { index, len } => {
                write!(f, "index {index} out of bounds for length {len}")
            }
            Self::PinnedPartitionViolation {
                slot_id,
                target_index,
            } => {
                write!(
                    f,
                    "moving slot {slot_id} to index {target_index} violates pinned partition boundary"
                )
            }
            Self::NestedWorkbenchDisabled => write!(f, "nested workbench is disabled by policy"),
            Self::MaxNestingDepthExceeded {
                max_depth,
                attempted_depth,
            } => {
                write!(
                    f,
                    "nesting depth {attempted_depth} exceeds policy max_nesting_depth {max_depth}"
                )
            }
            Self::CyclicNesting { slot_id } => {
                write!(f, "cyclic nesting detected for slot {slot_id}")
            }
            Self::InvalidRatio { ratio } => write!(f, "invalid split ratio or delta: {ratio}"),
            Self::NothingToUndo => write!(f, "topology undo stack is empty"),
            Self::NothingToRedo => write!(f, "topology redo stack is empty"),
            Self::DuplicateColorGroupId(id) => write!(f, "duplicate color group id: {id}"),
            Self::ColorGroupNotFound(id) => write!(f, "tab color group not found: {id}"),
            Self::PinnedSlotInColorGroup {
                group_id,
                slot_id,
                color_group_id,
            } => {
                write!(
                    f,
                    "pinned slot {slot_id} in group {group_id} cannot belong to color group {color_group_id}"
                )
            }
            Self::NonContiguousColorGroup {
                group_id,
                color_group_id,
            } => {
                write!(
                    f,
                    "color group {color_group_id} in group {group_id} must form a contiguous block"
                )
            }
            Self::EmptyColorGroupSelection => {
                write!(f, "cannot create a color group without unpinned slots")
            }
        }
    }
}

impl std::error::Error for WorkspaceError {}
