//! N 路工作区布局树模型、自底向上归一化（Normalize）与全局不变量校验（Validate）。

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::error::WorkspaceError;
use crate::id::{ContentId, NodeId, SlotId};
use crate::policy::WorkspacePolicy;

/// 权重归一化总和校验容差。
pub const WEIGHT_SUM_EPSILON: f64 = 1e-6;

/// 分屏方向（主轴排布方向）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SplitOrientation {
    /// 水平排布（子节点从左到右排列）。
    Horizontal,
    /// 垂直排布（子节点从上到下排列）。
    Vertical,
}

/// 四方向枚举（用于焦点切换、四方向分屏与移至相邻窗格）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SplitDirection {
    /// 向左。
    Left,
    /// 向右。
    Right,
    /// 向上。
    Up,
    /// 向下。
    Down,
}

impl SplitDirection {
    /// 获取该方向对应的分屏主轴方向。
    pub const fn orientation(self) -> SplitOrientation {
        match self {
            Self::Left | Self::Right => SplitOrientation::Horizontal,
            Self::Up | Self::Down => SplitOrientation::Vertical,
        }
    }

    /// 判断新子节点是否应插入到目标节点之前（左或上）。
    pub const fn inserts_before(self) -> bool {
        matches!(self, Self::Left | Self::Up)
    }
}

/// 归一化后的二维矩形（坐标系为 `[0.0, 1.0] x [0.0, 1.0]`），用于空间焦点导航计算。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NormalizedRect {
    /// 左上角 X 坐标。
    pub x: f64,
    /// 左上角 Y 坐标。
    pub y: f64,
    /// 宽度。
    pub w: f64,
    /// 高度。
    pub h: f64,
}

impl NormalizedRect {
    /// 返回矩形中心 X 坐标。
    pub fn center_x(self) -> f64 {
        self.x + self.w * 0.5
    }

    /// 返回矩形中心 Y 坐标。
    pub fn center_y(self) -> f64 {
        self.y + self.h * 0.5
    }
}

/// 标签槽位承载的内容形态。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TabSlotKind {
    /// 普通业务页面（以 `ContentId` 保持同窗零重建）。
    Page(ContentId),
    /// 嵌套工作台子树（可包含独立的多标签与分屏拓扑）。
    Nested(Box<LayoutNode>),
}

/// 单个标签槽位。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TabSlot {
    /// 槽位唯一标识。
    pub id: SlotId,
    /// 是否固定在标签栏最左侧固定区。
    pub pinned: bool,
    /// 用户自定义标题（存在时阻止嵌套工作台自动拆包）。
    pub custom_title: Option<String>,
    /// 槽位承载的实际内容或嵌套子树。
    pub kind: TabSlotKind,
}

impl TabSlot {
    /// 构造一个未固定、无自定义标题的普通页面槽位。
    pub const fn page(id: SlotId, content_id: ContentId) -> Self {
        Self {
            id,
            pinned: false,
            custom_title: None,
            kind: TabSlotKind::Page(content_id),
        }
    }

    /// 构造一个已固定的普通页面槽位。
    pub const fn pinned_page(id: SlotId, content_id: ContentId) -> Self {
        Self {
            id,
            pinned: true,
            custom_title: None,
            kind: TabSlotKind::Page(content_id),
        }
    }

    /// 构造一个嵌套工作台槽位。
    pub fn nested(id: SlotId, root: LayoutNode, custom_title: Option<String>) -> Self {
        Self {
            id,
            pinned: false,
            custom_title,
            kind: TabSlotKind::Nested(Box::new(root)),
        }
    }

    /// 递归收集该槽位内部包含的全部 `ContentId`。
    pub fn collect_content_ids(&self, out: &mut Vec<ContentId>) {
        match &self.kind {
            TabSlotKind::Page(cid) => out.push(*cid),
            TabSlotKind::Nested(sub) => sub.collect_content_ids_into(out),
        }
    }

    /// 判断该槽位内部包含的全部叶子页面是否均为全局单例。
    ///
    /// - 普通 `Page` 槽位直接以 `is_singleton(cid)` 判定；
    /// - `Nested` 嵌套工作台递归展开全部叶子 `ContentId`，非空且全部为单例时返回 `true`。
    pub fn is_all_singletons(&self, is_singleton: impl Fn(ContentId) -> bool) -> bool {
        let mut content_ids = Vec::new();
        self.collect_content_ids(&mut content_ids);
        !content_ids.is_empty() && content_ids.into_iter().all(is_singleton)
    }
}

/// 标签组叶子节点。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TabGroupNode {
    /// 标签组节点标识。
    pub id: NodeId,
    /// 槽位列表（不变量：全部 `pinned == true` 的槽位严格位于最左侧）。
    pub slots: Vec<TabSlot>,
    /// 当前激活槽位（非空组必须指向组内某个有效槽位）。
    pub active_slot: Option<SlotId>,
}

impl TabGroupNode {
    /// 创建标签组，自动维护固定标签分区并默认激活首项。
    pub fn new(id: NodeId, mut slots: Vec<TabSlot>) -> Self {
        partition_pinned_slots(&mut slots);
        let active_slot = slots.first().map(|s| s.id);
        Self {
            id,
            slots,
            active_slot,
        }
    }

    /// 返回当前组内固定标签数量（即普通区的起始索引）。
    pub fn pinned_count(&self) -> usize {
        self.slots.iter().take_while(|s| s.pinned).count()
    }

    /// 查找指定槽位在组内的索引。
    pub fn slot_index(&self, slot_id: SlotId) -> Option<usize> {
        self.slots.iter().position(|s| s.id == slot_id)
    }

    /// 返回当前激活槽位在组内的索引。
    pub fn active_index(&self) -> Option<usize> {
        let active = self.active_slot?;
        self.slot_index(active)
    }

    /// 按 `SlotId` 获取不可变引用。
    pub fn find_slot(&self, slot_id: SlotId) -> Option<&TabSlot> {
        self.slots.iter().find(|s| s.id == slot_id)
    }

    /// 按 `SlotId` 获取可变引用。
    pub fn find_slot_mut(&mut self, slot_id: SlotId) -> Option<&mut TabSlot> {
        self.slots.iter_mut().find(|s| s.id == slot_id)
    }

    /// 判断标签组是否为空。
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// 稳定重排槽位，使所有固定标签保持相对顺序并严格置于普通标签左侧。
    pub fn enforce_pinned_partition(&mut self) {
        partition_pinned_slots(&mut self.slots);
    }
}

/// 稳定分区：将所有 `pinned == true` 的槽位移至最左侧，保持各自原有相对顺序。
fn partition_pinned_slots(slots: &mut Vec<TabSlot>) {
    let mut pinned = Vec::new();
    let mut regular = Vec::new();
    for slot in slots.drain(..) {
        if slot.pinned {
            pinned.push(slot);
        } else {
            regular.push(slot);
        }
    }
    slots.extend(pinned);
    slots.extend(regular);
}

/// N 路分屏容器节点。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SplitNode {
    /// 分屏节点标识。
    pub id: NodeId,
    /// 子节点排布方向。
    pub orientation: SplitOrientation,
    /// 子节点列表（归一化后长度必然 `>= 2`）。
    pub children: Vec<LayoutNode>,
    /// 各子节点所占权重（与 `children` 等长，各项为正且总和为 `1.0`）。
    pub weights: Vec<f64>,
}

impl SplitNode {
    /// 使用等分权重构造分屏节点。
    pub fn new_equal(id: NodeId, orientation: SplitOrientation, children: Vec<LayoutNode>) -> Self {
        let count = children.len();
        let weights = if count == 0 {
            Vec::new()
        } else {
            vec![1.0 / (count as f64); count]
        };
        Self {
            id,
            orientation,
            children,
            weights,
        }
    }

    /// 将 `weights` 归一化为长度等于 `children.len()` 且总和为 `1.0` 的正数向量。
    pub fn normalize_weights(&mut self) {
        normalize_weight_vec(&mut self.weights, self.children.len());
    }
}

/// 将权重向量归一化为指定长度且总和为 `1.0`。
pub(crate) fn normalize_weight_vec(weights: &mut Vec<f64>, expected_len: usize) {
    if expected_len == 0 {
        weights.clear();
        return;
    }
    let valid_shape =
        weights.len() == expected_len && weights.iter().all(|w| w.is_finite() && *w > 0.0);
    if !valid_shape {
        *weights = vec![1.0 / (expected_len as f64); expected_len];
        return;
    }
    let sum: f64 = weights.iter().sum();
    if !sum.is_finite() || sum <= 0.0 {
        *weights = vec![1.0 / (expected_len as f64); expected_len];
        return;
    }
    for w in weights.iter_mut() {
        *w /= sum;
    }
}

/// 工作区递归布局树节点。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LayoutNode {
    /// 叶子标签组。
    TabGroup(TabGroupNode),
    /// N 路分屏容器。
    Split(SplitNode),
}

impl LayoutNode {
    /// 获取当前节点的 `NodeId`。
    pub const fn id(&self) -> NodeId {
        match self {
            Self::TabGroup(group) => group.id,
            Self::Split(split) => split.id,
        }
    }

    /// 递归查找指定 `NodeId` 对应的标签组（包含嵌套工作台内部）。
    pub fn find_group(&self, group_id: NodeId) -> Option<&TabGroupNode> {
        match self {
            Self::TabGroup(group) => {
                if group.id == group_id {
                    return Some(group);
                }
                for slot in &group.slots {
                    if let TabSlotKind::Nested(sub) = &slot.kind {
                        if let Some(found) = sub.find_group(group_id) {
                            return Some(found);
                        }
                    }
                }
                None
            }
            Self::Split(split) => {
                for child in &split.children {
                    if let Some(found) = child.find_group(group_id) {
                        return Some(found);
                    }
                }
                None
            }
        }
    }

    /// 递归查找指定 `NodeId` 对应的可变标签组引用（包含嵌套工作台内部）。
    pub fn find_group_mut(&mut self, group_id: NodeId) -> Option<&mut TabGroupNode> {
        match self {
            Self::TabGroup(group) => {
                if group.id == group_id {
                    return Some(group);
                }
                for slot in &mut group.slots {
                    if let TabSlotKind::Nested(sub) = &mut slot.kind {
                        if let Some(found) = sub.find_group_mut(group_id) {
                            return Some(found);
                        }
                    }
                }
                None
            }
            Self::Split(split) => {
                for child in &mut split.children {
                    if let Some(found) = child.find_group_mut(group_id) {
                        return Some(found);
                    }
                }
                None
            }
        }
    }

    /// 递归查找指定 `NodeId` 对应的分屏节点。
    pub fn find_split(&self, split_id: NodeId) -> Option<&SplitNode> {
        match self {
            Self::TabGroup(group) => {
                for slot in &group.slots {
                    if let TabSlotKind::Nested(sub) = &slot.kind {
                        if let Some(found) = sub.find_split(split_id) {
                            return Some(found);
                        }
                    }
                }
                None
            }
            Self::Split(split) => {
                if split.id == split_id {
                    return Some(split);
                }
                for child in &split.children {
                    if let Some(found) = child.find_split(split_id) {
                        return Some(found);
                    }
                }
                None
            }
        }
    }

    /// 递归查找指定 `NodeId` 对应的可变分屏节点引用。
    pub fn find_split_mut(&mut self, split_id: NodeId) -> Option<&mut SplitNode> {
        match self {
            Self::TabGroup(group) => {
                for slot in &mut group.slots {
                    if let TabSlotKind::Nested(sub) = &mut slot.kind {
                        if let Some(found) = sub.find_split_mut(split_id) {
                            return Some(found);
                        }
                    }
                }
                None
            }
            Self::Split(split) => {
                if split.id == split_id {
                    return Some(split);
                }
                for child in &mut split.children {
                    if let Some(found) = child.find_split_mut(split_id) {
                        return Some(found);
                    }
                }
                None
            }
        }
    }

    /// 查找指定槽位所属的标签组 `NodeId`。
    pub fn find_slot_group(&self, slot_id: SlotId) -> Option<NodeId> {
        match self {
            Self::TabGroup(group) => {
                for slot in &group.slots {
                    if slot.id == slot_id {
                        return Some(group.id);
                    }
                    if let TabSlotKind::Nested(sub) = &slot.kind {
                        if let Some(found) = sub.find_slot_group(slot_id) {
                            return Some(found);
                        }
                    }
                }
                None
            }
            Self::Split(split) => {
                for child in &split.children {
                    if let Some(found) = child.find_slot_group(slot_id) {
                        return Some(found);
                    }
                }
                None
            }
        }
    }

    /// 返回按深度优先顺序找到的第一个顶层标签组 `NodeId`。
    pub fn first_group_id(&self) -> Option<NodeId> {
        match self {
            Self::TabGroup(group) => Some(group.id),
            Self::Split(split) => split.children.iter().find_map(Self::first_group_id),
        }
    }

    /// 按深度优先顺序收集全部标签组 `NodeId`（含嵌套工作台内部）。
    pub fn collect_group_ids(&self) -> Vec<NodeId> {
        let mut out = Vec::new();
        self.collect_group_ids_into(&mut out, true);
        out
    }

    /// 仅收集当前层级的标签组 `NodeId`（不穿透进入 `Nested` 子树）。
    pub fn collect_top_level_group_ids(&self) -> Vec<NodeId> {
        let mut out = Vec::new();
        self.collect_group_ids_into(&mut out, false);
        out
    }

    fn collect_group_ids_into(&self, out: &mut Vec<NodeId>, include_nested: bool) {
        match self {
            Self::TabGroup(group) => {
                out.push(group.id);
                if include_nested {
                    for slot in &group.slots {
                        if let TabSlotKind::Nested(sub) = &slot.kind {
                            sub.collect_group_ids_into(out, true);
                        }
                    }
                }
            }
            Self::Split(split) => {
                for child in &split.children {
                    child.collect_group_ids_into(out, include_nested);
                }
            }
        }
    }

    /// 递归收集整棵树中包含的全部 `ContentId`。
    pub fn collect_content_ids(&self) -> Vec<ContentId> {
        let mut out = Vec::new();
        self.collect_content_ids_into(&mut out);
        out
    }

    pub(crate) fn collect_content_ids_into(&self, out: &mut Vec<ContentId>) {
        match self {
            Self::TabGroup(group) => {
                for slot in &group.slots {
                    slot.collect_content_ids(out);
                }
            }
            Self::Split(split) => {
                for child in &split.children {
                    child.collect_content_ids_into(out);
                }
            }
        }
    }

    /// 统计当前顶层工作区包含的槽位总数（不穿透进入 `Nested` 子树）。
    pub fn top_level_slot_count(&self) -> usize {
        match self {
            Self::TabGroup(group) => group.slots.len(),
            Self::Split(split) => split.children.iter().map(Self::top_level_slot_count).sum(),
        }
    }

    /// 递归统计整棵布局树（含全部 `Nested` 子树）内的 `Page` 叶子标签总数。
    pub fn total_leaf_tab_count(&self) -> usize {
        match self {
            Self::TabGroup(group) => group
                .slots
                .iter()
                .map(|slot| match &slot.kind {
                    TabSlotKind::Page(_) => 1,
                    TabSlotKind::Nested(sub) => sub.total_leaf_tab_count(),
                })
                .sum(),
            Self::Split(split) => split.children.iter().map(Self::total_leaf_tab_count).sum(),
        }
    }

    /// 检查树中是否包含指定 `NodeId`（含嵌套子树）。
    pub fn contains_node(&self, target: NodeId) -> bool {
        if self.id() == target {
            return true;
        }
        match self {
            Self::TabGroup(group) => group.slots.iter().any(|slot| match &slot.kind {
                TabSlotKind::Page(_) => false,
                TabSlotKind::Nested(sub) => sub.contains_node(target),
            }),
            Self::Split(split) => split.children.iter().any(|c| c.contains_node(target)),
        }
    }

    /// 检查树中是否包含指定 `SlotId`（含嵌套子树）。
    pub fn contains_slot(&self, target: SlotId) -> bool {
        match self {
            Self::TabGroup(group) => group.slots.iter().any(|slot| {
                slot.id == target
                    || match &slot.kind {
                        TabSlotKind::Page(_) => false,
                        TabSlotKind::Nested(sub) => sub.contains_slot(target),
                    }
            }),
            Self::Split(split) => split.children.iter().any(|c| c.contains_slot(target)),
        }
    }

    /// 查询指定标签组所处的嵌套深度（顶层为 `0`，第一层 `Nested` 内为 `1`，依此类推）。
    pub fn group_nesting_depth(&self, target_group_id: NodeId) -> Option<usize> {
        self.group_nesting_depth_inner(target_group_id, 0)
    }

    fn group_nesting_depth_inner(&self, target_group_id: NodeId, depth: usize) -> Option<usize> {
        match self {
            Self::TabGroup(group) => {
                if group.id == target_group_id {
                    return Some(depth);
                }
                for slot in &group.slots {
                    if let TabSlotKind::Nested(sub) = &slot.kind {
                        if let Some(d) = sub.group_nesting_depth_inner(target_group_id, depth + 1) {
                            return Some(d);
                        }
                    }
                }
                None
            }
            Self::Split(split) => {
                for child in &split.children {
                    if let Some(d) = child.group_nesting_depth_inner(target_group_id, depth) {
                        return Some(d);
                    }
                }
                None
            }
        }
    }

    /// 计算该子树内部的最大嵌套层级（无嵌套工作台时返回 `0`）。
    pub fn max_nesting_depth(&self) -> usize {
        match self {
            Self::TabGroup(group) => group
                .slots
                .iter()
                .map(|slot| match &slot.kind {
                    TabSlotKind::Page(_) => 0,
                    TabSlotKind::Nested(sub) => 1 + sub.max_nesting_depth(),
                })
                .max()
                .unwrap_or(0),
            Self::Split(split) => split
                .children
                .iter()
                .map(Self::max_nesting_depth)
                .max()
                .unwrap_or(0),
        }
    }

    /// 计算顶层所有标签组在 `[0.0, 1.0] x [0.0, 1.0]` 空间中的归一化几何边界。
    pub fn top_level_group_bounds(&self) -> Vec<(NodeId, NormalizedRect)> {
        let mut out = Vec::new();
        let full = NormalizedRect {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        };
        self.collect_bounds_into(full, &mut out);
        out
    }

    fn collect_bounds_into(&self, rect: NormalizedRect, out: &mut Vec<(NodeId, NormalizedRect)>) {
        match self {
            Self::TabGroup(group) => {
                out.push((group.id, rect));
            }
            Self::Split(split) => {
                let mut offset = 0.0;
                for (child, &weight) in split.children.iter().zip(split.weights.iter()) {
                    let child_rect = match split.orientation {
                        SplitOrientation::Horizontal => NormalizedRect {
                            x: rect.x + rect.w * offset,
                            y: rect.y,
                            w: rect.w * weight,
                            h: rect.h,
                        },
                        SplitOrientation::Vertical => NormalizedRect {
                            x: rect.x,
                            y: rect.y + rect.h * offset,
                            w: rect.w,
                            h: rect.h * weight,
                        },
                    };
                    child.collect_bounds_into(child_rect, out);
                    offset += weight;
                }
            }
        }
    }
}

/// 自底向上归一化布局树：
/// 1. 递归归一化嵌套子树并清理空 `TabGroup`；
/// 2. 当策略开启 `auto_unwrap_single_nested` 且嵌套槽位未固定、未命名、仅剩 1 个普通 `Page` 时自动拆包；
/// 3. 坍缩单子 `Split`；
/// 4. 自动展平同向子 `Split` 并按比例重新分配权重；
/// 5. 重归一化所有 `SplitNode` 权重使总和精确为 `1.0`。
pub fn normalize_tree(root: LayoutNode, policy: &WorkspacePolicy) -> Option<LayoutNode> {
    match root {
        LayoutNode::TabGroup(mut group) => {
            let mut normalized_slots = Vec::with_capacity(group.slots.len());
            for slot in group.slots.drain(..) {
                match slot.kind {
                    TabSlotKind::Page(_) => normalized_slots.push(slot),
                    TabSlotKind::Nested(sub) => {
                        let Some(norm_sub) = normalize_tree(*sub, policy) else {
                            // 嵌套子树已清空，剔除该空槽位。
                            continue;
                        };
                        let should_unwrap = policy.auto_unwrap_single_nested
                            && !slot.pinned
                            && slot.custom_title.is_none();
                        if should_unwrap {
                            if let Some(unwrapped) = try_unwrap_single_page_nested(&norm_sub) {
                                // 若外层嵌套槽位原本处于激活状态，拆包后将激活指向迁移至内层页槽位。
                                if group.active_slot == Some(slot.id) {
                                    group.active_slot = Some(unwrapped.id);
                                }
                                normalized_slots.push(unwrapped);
                                continue;
                            }
                        }
                        normalized_slots.push(TabSlot {
                            id: slot.id,
                            pinned: slot.pinned,
                            custom_title: slot.custom_title,
                            kind: TabSlotKind::Nested(Box::new(norm_sub)),
                        });
                    }
                }
            }

            partition_pinned_slots(&mut normalized_slots);
            if normalized_slots.is_empty() {
                return None;
            }
            group.slots = normalized_slots;
            let active_valid = group
                .active_slot
                .is_some_and(|sid| group.slots.iter().any(|s| s.id == sid));
            if !active_valid {
                group.active_slot = group.slots.first().map(|s| s.id);
            }
            Some(LayoutNode::TabGroup(group))
        }
        LayoutNode::Split(mut split) => {
            // 先确保原始权重与子节点长度对齐，避免外部构造异常导致配对丢失。
            normalize_weight_vec(&mut split.weights, split.children.len());

            let mut flattened_children = Vec::new();
            let mut flattened_weights = Vec::new();

            for (child, parent_weight) in split.children.into_iter().zip(split.weights) {
                let Some(norm_child) = normalize_tree(child, policy) else {
                    continue;
                };
                match norm_child {
                    LayoutNode::Split(mut child_split)
                        if child_split.orientation == split.orientation =>
                    {
                        // 同向子分屏自动展平，子权重按父权重比例缩放。
                        child_split.normalize_weights();
                        for (grandchild, gw) in
                            child_split.children.into_iter().zip(child_split.weights)
                        {
                            flattened_children.push(grandchild);
                            flattened_weights.push(parent_weight * gw);
                        }
                    }
                    other => {
                        flattened_children.push(other);
                        flattened_weights.push(parent_weight);
                    }
                }
            }

            if flattened_children.is_empty() {
                return None;
            }
            if flattened_children.len() == 1 {
                // 单子分屏直接坍缩为唯一子节点。
                return flattened_children.into_iter().next();
            }

            normalize_weight_vec(&mut flattened_weights, flattened_children.len());
            Some(LayoutNode::Split(SplitNode {
                id: split.id,
                orientation: split.orientation,
                children: flattened_children,
                weights: flattened_weights,
            }))
        }
    }
}

/// 当嵌套子树仅包含单个标签组且组内仅剩 1 个普通 `Page` 时，拆包返回该页面槽位。
fn try_unwrap_single_page_nested(node: &LayoutNode) -> Option<TabSlot> {
    if let LayoutNode::TabGroup(inner_group) = node {
        if inner_group.slots.len() == 1 {
            let only = &inner_group.slots[0];
            if matches!(only.kind, TabSlotKind::Page(_)) {
                return Some(only.clone());
            }
        }
    }
    None
}

/// 校验整棵布局树的全部结构不变量：
/// - 根与所有 `TabGroup` 非空，所有 `Split` 至少 2 个子节点；
/// - `NodeId`、`SlotId`、`ContentId` 全局唯一；
/// - 权重长度与子节点数匹配、逐项有限且为正、求和等于 `1.0`；
/// - 固定标签分区严格位于最左侧，激活槽位有效；
/// - 嵌套深度不超过 `policy.max_nesting_depth`。
pub fn validate_tree(root: &LayoutNode, policy: &WorkspacePolicy) -> Result<(), WorkspaceError> {
    let mut node_ids = HashSet::new();
    let mut slot_ids = HashSet::new();
    let mut content_ids = HashSet::new();
    validate_node(
        root,
        0,
        policy,
        &mut node_ids,
        &mut slot_ids,
        &mut content_ids,
    )
}

fn validate_node(
    node: &LayoutNode,
    depth: usize,
    policy: &WorkspacePolicy,
    node_ids: &mut HashSet<NodeId>,
    slot_ids: &mut HashSet<SlotId>,
    content_ids: &mut HashSet<ContentId>,
) -> Result<(), WorkspaceError> {
    if depth > policy.max_nesting_depth {
        return Err(WorkspaceError::MaxNestingDepthExceeded {
            max_depth: policy.max_nesting_depth,
            attempted_depth: depth,
        });
    }

    if !node_ids.insert(node.id()) {
        return Err(WorkspaceError::DuplicateNodeId(node.id()));
    }

    match node {
        LayoutNode::TabGroup(group) => {
            if group.slots.is_empty() {
                return Err(WorkspaceError::EmptyRoot);
            }
            let mut seen_unpinned = false;
            let mut active_found = false;

            for slot in &group.slots {
                if !slot_ids.insert(slot.id) {
                    return Err(WorkspaceError::DuplicateSlotId(slot.id));
                }
                if group.active_slot == Some(slot.id) {
                    active_found = true;
                }
                if slot.pinned {
                    if seen_unpinned {
                        return Err(WorkspaceError::InvalidPinnedOrder {
                            group_id: group.id,
                            slot_id: slot.id,
                        });
                    }
                } else {
                    seen_unpinned = true;
                }

                match &slot.kind {
                    TabSlotKind::Page(cid) => {
                        if !content_ids.insert(*cid) {
                            return Err(WorkspaceError::DuplicateContentId(*cid));
                        }
                    }
                    TabSlotKind::Nested(sub) => {
                        if !policy.allow_nested_workbench {
                            return Err(WorkspaceError::NestedWorkbenchDisabled);
                        }
                        validate_node(sub, depth + 1, policy, node_ids, slot_ids, content_ids)?;
                    }
                }
            }

            if !active_found {
                return Err(WorkspaceError::InvalidActiveSlot {
                    group_id: group.id,
                    active_slot: group.active_slot,
                });
            }
            Ok(())
        }
        LayoutNode::Split(split) => {
            if split.children.len() < 2 {
                return Err(WorkspaceError::InvalidSplitChildrenCount {
                    split_id: split.id,
                    count: split.children.len(),
                });
            }
            if split.weights.len() != split.children.len() {
                return Err(WorkspaceError::WeightsLengthMismatch {
                    split_id: split.id,
                    children: split.children.len(),
                    weights: split.weights.len(),
                });
            }

            let mut sum = 0.0;
            for (index, &weight) in split.weights.iter().enumerate() {
                if !weight.is_finite() || weight <= 0.0 || weight > 1.0 {
                    return Err(WorkspaceError::InvalidWeight {
                        split_id: split.id,
                        index,
                        weight,
                    });
                }
                sum += weight;
            }
            if (sum - 1.0).abs() > WEIGHT_SUM_EPSILON {
                return Err(WorkspaceError::InvalidWeightSum {
                    split_id: split.id,
                    sum,
                });
            }

            for child in &split.children {
                validate_node(child, depth, policy, node_ids, slot_ids, content_ids)?;
            }
            Ok(())
        }
    }
}

/// 当旧聚焦组被关闭或坍缩时，依据变更前的拓扑位置查找距离最近的存活兄弟标签组。
pub fn find_nearest_surviving_group(
    old_root: &LayoutNode,
    dead_group_id: NodeId,
    new_root: &LayoutNode,
) -> Option<NodeId> {
    if new_root.find_group(dead_group_id).is_some() {
        return Some(dead_group_id);
    }

    let mut split_path = Vec::new();
    if find_split_path(old_root, dead_group_id, &mut split_path) {
        // 从最近一层父分屏向外层回溯，优先检查同级前兄弟再检查后兄弟。
        for &(split_id, child_idx) in split_path.iter().rev() {
            if let Some(split) = old_root.find_split(split_id) {
                let len = split.children.len();
                for dist in 1..len {
                    if let Some(prev_idx) = child_idx.checked_sub(dist) {
                        if let Some(gid) =
                            first_surviving_in_subtree(&split.children[prev_idx], new_root)
                        {
                            return Some(gid);
                        }
                    }
                    let next_idx = child_idx + dist;
                    if next_idx < len {
                        if let Some(gid) =
                            first_surviving_in_subtree(&split.children[next_idx], new_root)
                        {
                            return Some(gid);
                        }
                    }
                }
            }
        }
    }

    new_root.first_group_id()
}

/// 记录从根到目标 `TabGroup` 经过的 `(SplitNodeId, child_index)` 路径。
fn find_split_path(
    node: &LayoutNode,
    target_group_id: NodeId,
    path: &mut Vec<(NodeId, usize)>,
) -> bool {
    match node {
        LayoutNode::TabGroup(group) => {
            if group.id == target_group_id {
                return true;
            }
            for slot in &group.slots {
                if let TabSlotKind::Nested(sub) = &slot.kind {
                    if find_split_path(sub, target_group_id, path) {
                        return true;
                    }
                }
            }
            false
        }
        LayoutNode::Split(split) => {
            for (idx, child) in split.children.iter().enumerate() {
                path.push((split.id, idx));
                if find_split_path(child, target_group_id, path) {
                    return true;
                }
                path.pop();
            }
            false
        }
    }
}

/// 在给定旧子树中返回第一个在新树中仍然存活的标签组。
fn first_surviving_in_subtree(old_subtree: &LayoutNode, new_root: &LayoutNode) -> Option<NodeId> {
    old_subtree
        .collect_group_ids()
        .into_iter()
        .find(|&gid| new_root.find_group(gid).is_some())
}
