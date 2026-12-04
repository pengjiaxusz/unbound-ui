//! 进程级四态标签关闭历史栈（`ClosedTabHistory`）与恢复目标求解器。
//!
//! 统一记录单标签、批量标签、嵌套工作台与整窗关闭四类轻量纯数据快照，
//! 不持有任何 GPU 资源或平台句柄；支持可配置容量 FIFO 淘汰、批量单点展开、
//! `RestoreAnchor` 降级链与全局单例去重，以及隐私条目持久化过滤。

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::id::{ContentId, NodeId, SlotId, WindowId};
use crate::persistence::{
    WindowGeometrySnapshot, WorkAreaRect, clamp_window_to_work_areas, prune_layout_slots,
};
use crate::tree::{LayoutNode, TabSlot, TabSlotKind};
use crate::workspace::Workspace;

/// 进程级关闭历史栈默认最大条目数。
pub const DEFAULT_CLOSED_HISTORY_LIMIT: usize = 50;

/// 已关闭标签页的纯数据轻量快照（零 GPU、零平台句柄持有）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClosedTabPayload {
    /// 业务内容唯一标识。
    pub content_id: ContentId,
    /// 标签显示标题。
    pub title: String,
    /// 可选图标逻辑键。
    pub icon_key: Option<String>,
    /// 关闭前是否处于固定区。
    pub pinned: bool,
    /// 可选的不透明业务状态序列化字符串。
    pub opaque_state: Option<String>,
    /// 是否允许随会话持久化落盘（`false` 表示隐私或敏感页，仅保留在内存历史中）。
    pub persistable: bool,
}

/// 关闭标签时的历史捕获与隐私持久化策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ClosedTabCapturePolicy {
    /// 为 `true` 时完全跳过历史记录入栈（如隐私/无痕页）。
    pub skip_history: bool,
    /// 为 `false` 时仅保留在内存历史中，持久化导出时自动剔除。
    pub persistable: bool,
}

impl Default for ClosedTabCapturePolicy {
    fn default() -> Self {
        Self::normal()
    }
}

impl ClosedTabCapturePolicy {
    /// 常规策略：正常入栈且允许持久化落盘。
    pub const fn normal() -> Self {
        Self {
            skip_history: false,
            persistable: true,
        }
    }

    /// 内存临时策略：允许进程内撤销恢复，但禁止落盘持久化。
    pub const fn ephemeral() -> Self {
        Self {
            skip_history: false,
            persistable: false,
        }
    }

    /// 无痕策略：完全不进入关闭历史栈且不落盘。
    pub const fn incognito() -> Self {
        Self {
            skip_history: true,
            persistable: false,
        }
    }
}

/// 标签关闭前的原始拓扑位置锚点。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RestoreAnchor {
    /// 关闭前所属顶层窗口标识。
    pub window_id: WindowId,
    /// 关闭前所属标签组标识。
    pub group_id: NodeId,
    /// 关闭前在标签组内的原始索引。
    pub tab_index: usize,
}

/// 批量关闭条目中的单个标签记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClosedTabItem {
    /// 标签纯数据快照。
    pub payload: ClosedTabPayload,
    /// 该标签关闭前的原始锚点。
    pub anchor: RestoreAnchor,
}

/// 四态复合关闭历史条目。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ClosedEntry {
    /// 单个标签页关闭记录。
    SingleTab {
        /// 全局单调递增的历史条目编号。
        entry_id: u64,
        /// 关闭时的 Unix 毫秒时间戳。
        closed_at_epoch_ms: u64,
        /// 被关闭标签的轻快照。
        payload: ClosedTabPayload,
        /// 关闭前位置锚点。
        anchor: RestoreAnchor,
    },
    /// 批量关闭标签记录（支持整批恢复或按子索引单点恢复并摘除）。
    BatchTabs {
        /// 全局单调递增的历史条目编号。
        entry_id: u64,
        /// 关闭时的 Unix 毫秒时间戳。
        closed_at_epoch_ms: u64,
        /// 批量关闭包含的各标签子项。
        entries: Vec<ClosedTabItem>,
        /// 触发批量关闭的原因标识。
        reason: String,
    },
    /// 嵌套工作台关闭记录。
    NestedWorkbench {
        /// 全局单调递增的历史条目编号。
        entry_id: u64,
        /// 关闭时的 Unix 毫秒时间戳。
        closed_at_epoch_ms: u64,
        /// 嵌套工作台可选自定义标题。
        title: Option<String>,
        /// 嵌套工作台关闭前是否固定。
        pinned: bool,
        /// 嵌套工作台内部布局子树。
        body_tree: LayoutNode,
        /// 嵌套工作台内全部页面的轻快照列表。
        payloads: Vec<ClosedTabPayload>,
        /// 关闭前所在外层标签组的锚点。
        anchor: RestoreAnchor,
    },
    /// 顶层整窗关闭记录。
    ClosedWindow {
        /// 全局单调递增的历史条目编号。
        entry_id: u64,
        /// 关闭时的 Unix 毫秒时间戳。
        closed_at_epoch_ms: u64,
        /// 关闭前的窗口几何快照。
        window_geometry: WindowGeometrySnapshot,
        /// 关闭前的完整窗口布局树。
        root_tree: LayoutNode,
        /// 窗口内全部页面的轻快照列表。
        payloads: Vec<ClosedTabPayload>,
    },
}

impl ClosedEntry {
    /// 获取条目的唯一 `entry_id`。
    pub const fn entry_id(&self) -> u64 {
        match self {
            Self::SingleTab { entry_id, .. }
            | Self::BatchTabs { entry_id, .. }
            | Self::NestedWorkbench { entry_id, .. }
            | Self::ClosedWindow { entry_id, .. } => *entry_id,
        }
    }

    /// 获取条目记录时的关闭时间戳（Unix 毫秒）。
    pub const fn closed_at_epoch_ms(&self) -> u64 {
        match self {
            Self::SingleTab {
                closed_at_epoch_ms, ..
            }
            | Self::BatchTabs {
                closed_at_epoch_ms, ..
            }
            | Self::NestedWorkbench {
                closed_at_epoch_ms, ..
            }
            | Self::ClosedWindow {
                closed_at_epoch_ms, ..
            } => *closed_at_epoch_ms,
        }
    }
}

/// 经过隐私过滤的可持久化关闭历史快照。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PersistedClosedHistory {
    /// 按时间倒序排列的可持久化条目列表（索引 `0` 为最新记录）。
    pub entries: Vec<ClosedEntry>,
}

/// 进程级统一四态关闭历史栈。
///
/// 内部按时间倒序存储（`entries[0]` 为最新关闭记录），超出容量上限时
/// 按 FIFO 规则淘汰末尾最老记录。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClosedTabHistory {
    entries: Vec<ClosedEntry>,
    max_entries: usize,
    next_entry_id: u64,
}

impl Default for ClosedTabHistory {
    fn default() -> Self {
        Self::new(DEFAULT_CLOSED_HISTORY_LIMIT)
    }
}

impl ClosedTabHistory {
    /// 创建指定最大容量的进程级关闭历史栈。
    pub const fn new(max_entries: usize) -> Self {
        Self {
            entries: Vec::new(),
            max_entries,
            next_entry_id: 1,
        }
    }

    /// 返回当前配置的最大保留条目数。
    pub const fn max_entries(&self) -> usize {
        self.max_entries
    }

    /// 调整最大保留条目数；若小于当前长度则立即淘汰最老记录。
    pub fn set_max_entries(&mut self, max_entries: usize) {
        self.max_entries = max_entries;
        self.enforce_capacity();
    }

    /// 返回当前按时间倒序排列的只读历史条目切片（索引 `0` 为最新）。
    pub fn entries(&self) -> &[ClosedEntry] {
        &self.entries
    }

    /// 返回当前历史栈条目总数。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 判断历史栈是否为空。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 清空全部内存关闭历史记录。
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// 压入单标签关闭记录；若 `policy.skip_history == true` 或容量为 0 则跳过并返回 `None`。
    pub fn push_single_tab(
        &mut self,
        mut payload: ClosedTabPayload,
        anchor: RestoreAnchor,
        policy: ClosedTabCapturePolicy,
        closed_at_epoch_ms: u64,
    ) -> Option<u64> {
        if policy.skip_history || self.max_entries == 0 {
            return None;
        }
        payload.persistable = payload.persistable && policy.persistable;
        let entry_id = self.allocate_entry_id();
        self.insert_latest(ClosedEntry::SingleTab {
            entry_id,
            closed_at_epoch_ms,
            payload,
            anchor,
        });
        Some(entry_id)
    }

    /// 压入批量关闭标签记录；自动跳过 `skip_history == true` 的子项，若全部被跳过则返回 `None`。
    pub fn push_batch_tabs(
        &mut self,
        items: Vec<(ClosedTabItem, ClosedTabCapturePolicy)>,
        reason: impl Into<String>,
        closed_at_epoch_ms: u64,
    ) -> Option<u64> {
        if self.max_entries == 0 {
            return None;
        }
        let filtered: Vec<ClosedTabItem> = items
            .into_iter()
            .filter_map(|(mut item, policy)| {
                if policy.skip_history {
                    return None;
                }
                item.payload.persistable = item.payload.persistable && policy.persistable;
                Some(item)
            })
            .collect();
        if filtered.is_empty() {
            return None;
        }
        let entry_id = self.allocate_entry_id();
        self.insert_latest(ClosedEntry::BatchTabs {
            entry_id,
            closed_at_epoch_ms,
            entries: filtered,
            reason: reason.into(),
        });
        Some(entry_id)
    }

    /// 压入嵌套工作台关闭记录；若 `policy.skip_history == true` 或容量为 0 则跳过并返回 `None`。
    #[allow(clippy::too_many_arguments)]
    pub fn push_nested_workbench(
        &mut self,
        title: Option<String>,
        pinned: bool,
        body_tree: LayoutNode,
        mut payloads: Vec<ClosedTabPayload>,
        anchor: RestoreAnchor,
        policy: ClosedTabCapturePolicy,
        closed_at_epoch_ms: u64,
    ) -> Option<u64> {
        if policy.skip_history || self.max_entries == 0 {
            return None;
        }
        if !policy.persistable {
            for payload in &mut payloads {
                payload.persistable = false;
            }
        }
        let entry_id = self.allocate_entry_id();
        self.insert_latest(ClosedEntry::NestedWorkbench {
            entry_id,
            closed_at_epoch_ms,
            title,
            pinned,
            body_tree,
            payloads,
            anchor,
        });
        Some(entry_id)
    }

    /// 压入整窗关闭记录；若 `policy.skip_history == true` 或容量为 0 则跳过并返回 `None`。
    pub fn push_closed_window(
        &mut self,
        window_geometry: WindowGeometrySnapshot,
        root_tree: LayoutNode,
        mut payloads: Vec<ClosedTabPayload>,
        policy: ClosedTabCapturePolicy,
        closed_at_epoch_ms: u64,
    ) -> Option<u64> {
        if policy.skip_history || self.max_entries == 0 {
            return None;
        }
        if !policy.persistable {
            for payload in &mut payloads {
                payload.persistable = false;
            }
        }
        let entry_id = self.allocate_entry_id();
        self.insert_latest(ClosedEntry::ClosedWindow {
            entry_id,
            closed_at_epoch_ms,
            window_geometry,
            root_tree,
            payloads,
        });
        Some(entry_id)
    }

    /// 按完整已关闭槽位自动路由入栈，确保嵌套工作台保留完整子树结构与原始锚点而不再拆散为单页。
    ///
    /// - `TabSlotKind::Page(cid)` 记为 `ClosedEntry::SingleTab`（并同步 `slot.pinned`）；
    /// - `TabSlotKind::Nested(body)` 记为 `ClosedEntry::NestedWorkbench`，完整保留 `custom_title`、`pinned`、`body_tree` 与 `anchor`。
    pub fn push_closed_slot<F>(
        &mut self,
        slot: &TabSlot,
        anchor: RestoreAnchor,
        policy: ClosedTabCapturePolicy,
        closed_at_epoch_ms: u64,
        mut build_payload: F,
    ) -> Option<u64>
    where
        F: FnMut(ContentId) -> ClosedTabPayload,
    {
        match &slot.kind {
            TabSlotKind::Page(cid) => {
                let mut payload = build_payload(*cid);
                payload.pinned = slot.pinned;
                self.push_single_tab(payload, anchor, policy, closed_at_epoch_ms)
            }
            TabSlotKind::Nested(body) => {
                let payloads = body
                    .collect_content_ids()
                    .into_iter()
                    .map(build_payload)
                    .collect();
                self.push_nested_workbench(
                    slot.custom_title.clone(),
                    slot.pinned,
                    (**body).clone(),
                    payloads,
                    anchor,
                    policy,
                    closed_at_epoch_ms,
                )
            }
        }
    }

    /// 弹出最新一条关闭历史记录（对应快捷键 `Ctrl+Shift+T`）。
    pub fn pop_latest(&mut self) -> Option<ClosedEntry> {
        if self.entries.is_empty() {
            return None;
        }
        Some(self.entries.remove(0))
    }

    /// 按 `entry_id` 精确摘除并返回对应的关闭历史记录。
    pub fn take_by_id(&mut self, entry_id: u64) -> Option<ClosedEntry> {
        let idx = self
            .entries
            .iter()
            .position(|entry| entry.entry_id() == entry_id)?;
        Some(self.entries.remove(idx))
    }

    /// 从指定 `BatchTabs` 条目中按子索引单点摘除一项；若摘除后该批量条目为空，则自动移除整条记录。
    pub fn take_batch_item(&mut self, entry_id: u64, item_index: usize) -> Option<ClosedTabItem> {
        let entry_pos = self
            .entries
            .iter()
            .position(|entry| entry.entry_id() == entry_id)?;

        let (removed_item, should_remove_entry) = match &mut self.entries[entry_pos] {
            ClosedEntry::BatchTabs { entries, .. } => {
                if item_index >= entries.len() {
                    return None;
                }
                let item = entries.remove(item_index);
                (item, entries.is_empty())
            }
            _ => return None,
        };

        if should_remove_entry {
            self.entries.remove(entry_pos);
        }

        Some(removed_item)
    }

    /// 导出可持久化快照：自动过滤 `persistable == false` 的隐私条目。
    ///
    /// - 单标签条目若不可持久化则整条省略；
    /// - 批量条目仅过滤不可持久化子项，若过滤后为空则省略整条；
    /// - 嵌套工作台与整窗条目若过滤掉不可持久化页后无剩余有效页（或子树为空）则省略整条。
    pub fn to_persisted_snapshot(&self) -> PersistedClosedHistory {
        let entries = self
            .entries
            .iter()
            .filter_map(filter_entry_for_persistence)
            .collect();
        PersistedClosedHistory { entries }
    }

    /// 从持久化快照反序列化重建历史栈，自动推进 `next_entry_id` 水位线并按 `max_entries` 裁剪。
    pub fn from_persisted_snapshot(snapshot: &PersistedClosedHistory, max_entries: usize) -> Self {
        let entries: Vec<ClosedEntry> = snapshot
            .entries
            .iter()
            .filter_map(filter_entry_for_persistence)
            .take(max_entries)
            .collect();
        let max_id = entries.iter().map(ClosedEntry::entry_id).max().unwrap_or(0);
        Self {
            entries,
            max_entries,
            next_entry_id: max_id.saturating_add(1),
        }
    }

    fn allocate_entry_id(&mut self) -> u64 {
        let id = self.next_entry_id;
        self.next_entry_id = self.next_entry_id.saturating_add(1);
        id
    }

    fn insert_latest(&mut self, entry: ClosedEntry) {
        self.entries.insert(0, entry);
        self.enforce_capacity();
    }

    fn enforce_capacity(&mut self) {
        if self.entries.len() > self.max_entries {
            self.entries.truncate(self.max_entries);
        }
    }
}

/// 对单条关闭记录执行持久化隐私过滤。
fn filter_entry_for_persistence(entry: &ClosedEntry) -> Option<ClosedEntry> {
    match entry {
        ClosedEntry::SingleTab {
            entry_id,
            closed_at_epoch_ms,
            payload,
            anchor,
        } => {
            if !payload.persistable {
                return None;
            }
            Some(ClosedEntry::SingleTab {
                entry_id: *entry_id,
                closed_at_epoch_ms: *closed_at_epoch_ms,
                payload: payload.clone(),
                anchor: *anchor,
            })
        }
        ClosedEntry::BatchTabs {
            entry_id,
            closed_at_epoch_ms,
            entries,
            reason,
        } => {
            let kept: Vec<ClosedTabItem> = entries
                .iter()
                .filter(|item| item.payload.persistable)
                .cloned()
                .collect();
            if kept.is_empty() {
                return None;
            }
            Some(ClosedEntry::BatchTabs {
                entry_id: *entry_id,
                closed_at_epoch_ms: *closed_at_epoch_ms,
                entries: kept,
                reason: reason.clone(),
            })
        }
        ClosedEntry::NestedWorkbench {
            entry_id,
            closed_at_epoch_ms,
            title,
            pinned,
            body_tree,
            payloads,
            anchor,
        } => {
            let (pruned_tree, kept_payloads) =
                filter_tree_and_payloads_for_persistence(body_tree, payloads)?;
            Some(ClosedEntry::NestedWorkbench {
                entry_id: *entry_id,
                closed_at_epoch_ms: *closed_at_epoch_ms,
                title: title.clone(),
                pinned: *pinned,
                body_tree: pruned_tree,
                payloads: kept_payloads,
                anchor: *anchor,
            })
        }
        ClosedEntry::ClosedWindow {
            entry_id,
            closed_at_epoch_ms,
            window_geometry,
            root_tree,
            payloads,
        } => {
            let (pruned_tree, kept_payloads) =
                filter_tree_and_payloads_for_persistence(root_tree, payloads)?;
            Some(ClosedEntry::ClosedWindow {
                entry_id: *entry_id,
                closed_at_epoch_ms: *closed_at_epoch_ms,
                window_geometry: window_geometry.clone(),
                root_tree: pruned_tree,
                payloads: kept_payloads,
            })
        }
    }
}

/// 过滤布局树与页面快照中的不可持久化隐私页；若过滤后无有效内容则返回 `None`。
fn filter_tree_and_payloads_for_persistence(
    tree: &LayoutNode,
    payloads: &[ClosedTabPayload],
) -> Option<(LayoutNode, Vec<ClosedTabPayload>)> {
    let blocked_ids: HashSet<ContentId> = payloads
        .iter()
        .filter(|payload| !payload.persistable)
        .map(|payload| payload.content_id)
        .collect();

    if blocked_ids.is_empty() {
        return Some((tree.clone(), payloads.to_vec()));
    }

    let kept_payloads: Vec<ClosedTabPayload> = payloads
        .iter()
        .filter(|payload| payload.persistable)
        .cloned()
        .collect();
    if kept_payloads.is_empty() {
        return None;
    }

    let pruned_tree = prune_layout_slots(tree.clone(), &mut |cid| blocked_ids.contains(&cid))?;
    Some((pruned_tree, kept_payloads))
}

/// 已存活全局单例标签页在当前进程中的精确位置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ExistingTabLocation {
    /// 所在窗口标识。
    pub window_id: WindowId,
    /// 所在标签组标识。
    pub group_id: NodeId,
    /// 已有标签槽位标识。
    pub slot_id: SlotId,
}

/// 恢复目标位置求解结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RestoreTarget {
    /// 目标窗口标识。
    pub window_id: WindowId,
    /// 目标标签组标识。
    pub group_id: NodeId,
    /// 目标插入索引（已钳制至当前组长度范围内）。
    pub insert_index: usize,
    /// 插入后是否激活该标签页。
    pub activate: bool,
    /// 是否触发了降级回落（原组已坍缩或原窗已关闭）。
    pub used_fallback: bool,
}

/// 批量恢复中单个子项的求解计划。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BatchRestoreItemPlan {
    /// 命中已存在的全局单例，直接激活跳转。
    ActivateExistingSingleton {
        /// 命中的内容标识。
        content_id: ContentId,
        /// 已有单例所在窗口。
        window_id: WindowId,
        /// 已有单例所在标签组。
        group_id: NodeId,
        /// 已有单例槽位标识。
        slot_id: SlotId,
    },
    /// 在目标窗格重建并插入该标签页。
    RestoreTab {
        /// 待恢复的标签轻快照。
        payload: ClosedTabPayload,
        /// 求解出的落点目标。
        target: RestoreTarget,
    },
}

/// 关闭历史条目的最终恢复执行计划。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RestorePlan {
    /// 全局单例已存在于某个存活窗格，直接跳转激活而不重复建页。
    ActivateExistingSingleton {
        /// 已有单例所在窗口。
        window_id: WindowId,
        /// 已有单例所在标签组。
        group_id: NodeId,
        /// 已有单例槽位标识。
        slot_id: SlotId,
    },
    /// 恢复单个标签页至目标窗格。
    RestoreSingleTab {
        /// 待恢复标签轻快照。
        payload: ClosedTabPayload,
        /// 求解出的目标落点。
        target: RestoreTarget,
    },
    /// 批量恢复多个标签页（各子项独立完成降级定位与单例去重）。
    RestoreBatchTabs {
        /// 逐项求解后的恢复计划列表。
        items: Vec<BatchRestoreItemPlan>,
        /// 原批量关闭原因。
        reason: String,
    },
    /// 恢复嵌套工作台至目标窗格。
    RestoreNestedWorkbench {
        /// 嵌套工作台可选标题。
        title: Option<String>,
        /// 是否保持固定状态。
        pinned: bool,
        /// 嵌套工作台内部布局子树。
        body_tree: LayoutNode,
        /// 内部全部页面的轻快照。
        payloads: Vec<ClosedTabPayload>,
        /// 求解出的目标落点。
        target: RestoreTarget,
    },
    /// 重建已关闭的整窗，并对几何边界执行多屏防失踪钳制。
    RecreateWindow {
        /// 钳制后的安全窗口几何快照。
        clamped_geometry: WindowGeometrySnapshot,
        /// 待重建的窗口布局树。
        root_tree: LayoutNode,
        /// 窗口内全部页面的轻快照。
        payloads: Vec<ClosedTabPayload>,
    },
    /// 进程内不存在任何存活的目标窗格，无法承载非整窗恢复项。
    NoAvailableTarget,
}

/// 恢复目标求解器所需的进程级只读上下文。
#[derive(Debug, Clone, Copy)]
pub struct RestoreContext<'a> {
    /// 当前进程内全部存活窗口的工作区状态机。
    pub live_windows: &'a [&'a Workspace],
    /// 当前用户聚焦的顶层窗口标识（若缺失则默认回落至首个存活窗口）。
    pub focused_window_id: Option<WindowId>,
    /// 当前系统全部可见显示器的工作区列表（用于 `ClosedWindow` 防失踪钳制）。
    pub monitors: &'a [WorkAreaRect],
}

/// 按 `RestoreAnchor` 降级链、单例去重与多屏钳制规则求解关闭条目的恢复计划。
///
/// 降级链规则：
/// 1. 若全局单例检测回调返回 `Some(location)`，返回 `RestorePlan::ActivateExistingSingleton`；
/// 2. 原窗与原标签组仍在存活拓扑中 → 原位插回，且 `tab_index` 钳制至当前组长度；
/// 3. 原组已坍缩或原窗已关闭 → 回落至当前聚焦窗口的聚焦窗格末尾并激活；
/// 4. `ClosedWindow` → 返回 `RestorePlan::RecreateWindow`，几何边界自动经 `clamp_window_to_work_areas` 钳制。
pub fn resolve_restore_plan<F>(
    entry: &ClosedEntry,
    ctx: &RestoreContext<'_>,
    mut find_existing_singleton: F,
) -> RestorePlan
where
    F: FnMut(ContentId) -> Option<ExistingTabLocation>,
{
    match entry {
        ClosedEntry::SingleTab {
            payload, anchor, ..
        } => {
            if let Some(existing) = find_existing_singleton(payload.content_id) {
                return RestorePlan::ActivateExistingSingleton {
                    window_id: existing.window_id,
                    group_id: existing.group_id,
                    slot_id: existing.slot_id,
                };
            }
            match resolve_anchor_target(*anchor, ctx) {
                Some(target) => RestorePlan::RestoreSingleTab {
                    payload: payload.clone(),
                    target,
                },
                None => RestorePlan::NoAvailableTarget,
            }
        }
        ClosedEntry::BatchTabs {
            entries, reason, ..
        } => {
            let mut item_plans = Vec::with_capacity(entries.len());
            for item in entries {
                if let Some(existing) = find_existing_singleton(item.payload.content_id) {
                    item_plans.push(BatchRestoreItemPlan::ActivateExistingSingleton {
                        content_id: item.payload.content_id,
                        window_id: existing.window_id,
                        group_id: existing.group_id,
                        slot_id: existing.slot_id,
                    });
                    continue;
                }
                let Some(target) = resolve_anchor_target(item.anchor, ctx) else {
                    return RestorePlan::NoAvailableTarget;
                };
                item_plans.push(BatchRestoreItemPlan::RestoreTab {
                    payload: item.payload.clone(),
                    target,
                });
            }
            RestorePlan::RestoreBatchTabs {
                items: item_plans,
                reason: reason.clone(),
            }
        }
        ClosedEntry::NestedWorkbench {
            title,
            pinned,
            body_tree,
            payloads,
            anchor,
            ..
        } => match resolve_anchor_target(*anchor, ctx) {
            Some(target) => RestorePlan::RestoreNestedWorkbench {
                title: title.clone(),
                pinned: *pinned,
                body_tree: body_tree.clone(),
                payloads: payloads.clone(),
                target,
            },
            None => RestorePlan::NoAvailableTarget,
        },
        ClosedEntry::ClosedWindow {
            window_geometry,
            root_tree,
            payloads,
            ..
        } => {
            let clamped_geometry = clamp_window_to_work_areas(window_geometry, ctx.monitors);
            RestorePlan::RecreateWindow {
                clamped_geometry,
                root_tree: root_tree.clone(),
                payloads: payloads.clone(),
            }
        }
    }
}

/// 求解从 `BatchTabs` 摘出的单个 `ClosedTabItem` 的恢复计划。
pub fn resolve_single_item_restore_plan<F>(
    item: &ClosedTabItem,
    ctx: &RestoreContext<'_>,
    mut find_existing_singleton: F,
) -> RestorePlan
where
    F: FnMut(ContentId) -> Option<ExistingTabLocation>,
{
    if let Some(existing) = find_existing_singleton(item.payload.content_id) {
        return RestorePlan::ActivateExistingSingleton {
            window_id: existing.window_id,
            group_id: existing.group_id,
            slot_id: existing.slot_id,
        };
    }
    match resolve_anchor_target(item.anchor, ctx) {
        Some(target) => RestorePlan::RestoreSingleTab {
            payload: item.payload.clone(),
            target,
        },
        None => RestorePlan::NoAvailableTarget,
    }
}

/// 按 `RestoreAnchor` 降级链解析目标窗格与插入位置。
fn resolve_anchor_target(anchor: RestoreAnchor, ctx: &RestoreContext<'_>) -> Option<RestoreTarget> {
    // 1. 优先尝试原窗原组原位插回（索引钳制至当前组长度）。
    if let Some(orig_window) = ctx
        .live_windows
        .iter()
        .copied()
        .find(|ws| ws.window_id() == anchor.window_id)
    {
        if let Some(orig_group) = orig_window.root().find_group(anchor.group_id) {
            return Some(RestoreTarget {
                window_id: anchor.window_id,
                group_id: anchor.group_id,
                insert_index: anchor.tab_index.min(orig_group.slots.len()),
                activate: true,
                used_fallback: false,
            });
        }
    }

    // 2. 原组已坍缩或原窗已关，回落至当前聚焦窗口的聚焦窗格末尾并激活。
    let fallback_window = ctx
        .focused_window_id
        .and_then(|fid| {
            ctx.live_windows
                .iter()
                .copied()
                .find(|ws| ws.window_id() == fid)
        })
        .or_else(|| ctx.live_windows.first().copied())?;

    let fallback_group_id = if fallback_window
        .root()
        .find_group(fallback_window.focused_group_id())
        .is_some()
    {
        fallback_window.focused_group_id()
    } else {
        fallback_window.root().first_group_id()?
    };

    let fallback_group = fallback_window.root().find_group(fallback_group_id)?;

    Some(RestoreTarget {
        window_id: fallback_window.window_id(),
        group_id: fallback_group_id,
        insert_index: fallback_group.slots.len(),
        activate: true,
        used_fallback: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::WorkspacePolicy;
    use crate::tree::{TabGroupNode, TabSlot};

    fn make_payload(id: u64, title: &str, persistable: bool) -> ClosedTabPayload {
        ClosedTabPayload {
            content_id: ContentId::new(id),
            title: title.to_owned(),
            icon_key: Some("file".to_owned()),
            pinned: false,
            opaque_state: Some(format!("state-{id}")),
            persistable,
        }
    }

    fn make_anchor(win: u64, group: u64, tab_index: usize) -> RestoreAnchor {
        RestoreAnchor {
            window_id: WindowId::new(win),
            group_id: NodeId::new(group),
            tab_index,
        }
    }

    fn make_simple_workspace(win_id: u64, initial_content: u64) -> Workspace {
        Workspace::new(
            WindowId::new(win_id),
            win_id == 1,
            ContentId::new(initial_content),
            WorkspacePolicy::default(),
        )
    }

    #[test]
    fn four_entry_kinds_push_and_resolve_restore_plans() {
        let mut ws = make_simple_workspace(1, 10);
        let group_id = ws.focused_group_id();
        ws.add_tab(group_id, ContentId::new(11), false)
            .expect("add tab");

        let monitor = WorkAreaRect::new(0, 0, 1920, 1080);
        let live = [&ws];
        let ctx = RestoreContext {
            live_windows: &live,
            focused_window_id: Some(WindowId::new(1)),
            monitors: &[monitor],
        };

        let mut history = ClosedTabHistory::default();

        // 1. SingleTab：原位插回且超长索引应钳制至当前组长度（2）。
        let single_id = history
            .push_single_tab(
                make_payload(201, "Alpha", true),
                RestoreAnchor {
                    window_id: WindowId::new(1),
                    group_id,
                    tab_index: 99,
                },
                ClosedTabCapturePolicy::normal(),
                1000,
            )
            .expect("push single");

        // 2. BatchTabs
        let batch_id = history
            .push_batch_tabs(
                vec![
                    (
                        ClosedTabItem {
                            payload: make_payload(202, "Beta", true),
                            anchor: RestoreAnchor {
                                window_id: WindowId::new(1),
                                group_id,
                                tab_index: 1,
                            },
                        },
                        ClosedTabCapturePolicy::normal(),
                    ),
                    (
                        ClosedTabItem {
                            payload: make_payload(203, "Gamma", true),
                            anchor: RestoreAnchor {
                                window_id: WindowId::new(1),
                                group_id,
                                tab_index: 2,
                            },
                        },
                        ClosedTabCapturePolicy::normal(),
                    ),
                ],
                "close_right",
                2000,
            )
            .expect("push batch");

        // 3. NestedWorkbench
        let nested_tree = LayoutNode::TabGroup(TabGroupNode::new(
            NodeId::new(50),
            vec![TabSlot::page(SlotId::new(50), ContentId::new(204))],
        ));
        let nested_id = history
            .push_nested_workbench(
                Some("Workbench".to_owned()),
                false,
                nested_tree.clone(),
                vec![make_payload(204, "Delta", true)],
                RestoreAnchor {
                    window_id: WindowId::new(1),
                    group_id,
                    tab_index: 0,
                },
                ClosedTabCapturePolicy::normal(),
                3000,
            )
            .expect("push nested");

        // 4. ClosedWindow（原位于已拔出的外接屏，恢复时应钳制拉回主屏）。
        let win_tree = LayoutNode::TabGroup(TabGroupNode::new(
            NodeId::new(60),
            vec![TabSlot::page(SlotId::new(60), ContentId::new(205))],
        ));
        let win_id = history
            .push_closed_window(
                WindowGeometrySnapshot {
                    normal_bounds: WorkAreaRect::new(2400, 120, 1200, 800),
                    is_maximized: false,
                    is_pinned: true,
                    monitor_id: Some("ext-display".to_owned()),
                },
                win_tree,
                vec![make_payload(205, "Epsilon", true)],
                ClosedTabCapturePolicy::normal(),
                4000,
            )
            .expect("push closed window");

        // 验证时间倒序：最新为 win_id，最老为 single_id。
        let ordered_ids: Vec<u64> = history
            .entries()
            .iter()
            .map(ClosedEntry::entry_id)
            .collect();
        assert_eq!(ordered_ids, vec![win_id, nested_id, batch_id, single_id]);

        // 弹出并求解 4 种恢复计划。
        let win_entry = history.pop_latest().expect("pop closed window");
        match resolve_restore_plan(&win_entry, &ctx, |_| None) {
            RestorePlan::RecreateWindow {
                clamped_geometry,
                payloads,
                ..
            } => {
                assert_eq!(
                    clamped_geometry.normal_bounds,
                    WorkAreaRect::new(720, 120, 1200, 800)
                );
                assert_eq!(payloads.len(), 1);
            }
            other => panic!("expected RecreateWindow, got {other:?}"),
        }

        let nested_entry = history.take_by_id(nested_id).expect("take nested");
        match resolve_restore_plan(&nested_entry, &ctx, |_| None) {
            RestorePlan::RestoreNestedWorkbench {
                title,
                body_tree,
                target,
                ..
            } => {
                assert_eq!(title.as_deref(), Some("Workbench"));
                assert_eq!(body_tree, nested_tree);
                assert_eq!(target.window_id, WindowId::new(1));
                assert_eq!(target.group_id, group_id);
                assert_eq!(target.insert_index, 0);
                assert!(!target.used_fallback);
            }
            other => panic!("expected RestoreNestedWorkbench, got {other:?}"),
        }

        let batch_entry = history.take_by_id(batch_id).expect("take batch");
        match resolve_restore_plan(&batch_entry, &ctx, |_| None) {
            RestorePlan::RestoreBatchTabs { items, reason } => {
                assert_eq!(reason, "close_right");
                assert_eq!(items.len(), 2);
            }
            other => panic!("expected RestoreBatchTabs, got {other:?}"),
        }

        let single_entry = history.take_by_id(single_id).expect("take single");
        match resolve_restore_plan(&single_entry, &ctx, |_| None) {
            RestorePlan::RestoreSingleTab { payload, target } => {
                assert_eq!(payload.content_id, ContentId::new(201));
                assert_eq!(target.insert_index, 2);
                assert!(!target.used_fallback);
            }
            other => panic!("expected RestoreSingleTab, got {other:?}"),
        }
    }

    #[test]
    fn batch_item_single_take_prunes_empty_batch_entry() {
        let mut history = ClosedTabHistory::default();
        let batch_id = history
            .push_batch_tabs(
                vec![
                    (
                        ClosedTabItem {
                            payload: make_payload(1, "One", true),
                            anchor: make_anchor(1, 1, 0),
                        },
                        ClosedTabCapturePolicy::normal(),
                    ),
                    (
                        ClosedTabItem {
                            payload: make_payload(2, "Two", true),
                            anchor: make_anchor(1, 1, 1),
                        },
                        ClosedTabCapturePolicy::normal(),
                    ),
                ],
                "close_others",
                100,
            )
            .expect("push batch");

        let first = history
            .take_batch_item(batch_id, 0)
            .expect("take first item");
        assert_eq!(first.payload.content_id, ContentId::new(1));
        assert_eq!(history.len(), 1);

        let second = history
            .take_batch_item(batch_id, 0)
            .expect("take remaining item");
        assert_eq!(second.payload.content_id, ContentId::new(2));
        // 批量条目全部摘空后应自动从历史栈中移除。
        assert!(history.is_empty());
    }

    #[test]
    fn collapsed_group_and_closed_window_fallback_to_focused_pane_end() {
        let mut ws = make_simple_workspace(2, 50);
        let focused_group = ws.focused_group_id();
        ws.add_tab(focused_group, ContentId::new(51), false)
            .expect("add tab");

        let live = [&ws];
        let ctx = RestoreContext {
            live_windows: &live,
            focused_window_id: Some(WindowId::new(2)),
            monitors: &[],
        };

        // 原窗口 99 与原组 88 均已不存在，应回落至当前聚焦窗口 2 的聚焦窗格末尾（索引 2）。
        let entry = ClosedEntry::SingleTab {
            entry_id: 1,
            closed_at_epoch_ms: 500,
            payload: make_payload(300, "Orphan", true),
            anchor: make_anchor(99, 88, 0),
        };

        match resolve_restore_plan(&entry, &ctx, |_| None) {
            RestorePlan::RestoreSingleTab { target, .. } => {
                assert_eq!(target.window_id, WindowId::new(2));
                assert_eq!(target.group_id, focused_group);
                assert_eq!(target.insert_index, 2);
                assert!(target.activate);
                assert!(target.used_fallback);
            }
            other => panic!("expected fallback RestoreSingleTab, got {other:?}"),
        }
    }

    #[test]
    fn singleton_callback_activates_existing_tab_without_duplicating() {
        let ws = make_simple_workspace(1, 10);
        let live = [&ws];
        let ctx = RestoreContext {
            live_windows: &live,
            focused_window_id: Some(WindowId::new(1)),
            monitors: &[],
        };

        let existing_loc = ExistingTabLocation {
            window_id: WindowId::new(1),
            group_id: ws.focused_group_id(),
            slot_id: SlotId::new(1),
        };

        let entry = ClosedEntry::SingleTab {
            entry_id: 1,
            closed_at_epoch_ms: 600,
            payload: make_payload(10, "Settings", true),
            anchor: make_anchor(1, 1, 0),
        };

        let plan = resolve_restore_plan(&entry, &ctx, |cid| {
            if cid == ContentId::new(10) {
                Some(existing_loc)
            } else {
                None
            }
        });

        assert_eq!(
            plan,
            RestorePlan::ActivateExistingSingleton {
                window_id: existing_loc.window_id,
                group_id: existing_loc.group_id,
                slot_id: existing_loc.slot_id,
            }
        );
    }

    #[test]
    fn privacy_policies_skip_history_and_filter_persisted_snapshot() {
        let mut history = ClosedTabHistory::default();

        // skip_history == true：完全不入栈。
        let skipped = history.push_single_tab(
            make_payload(1, "Incognito", true),
            make_anchor(1, 1, 0),
            ClosedTabCapturePolicy::incognito(),
            100,
        );
        assert!(skipped.is_none());
        assert!(history.is_empty());

        // persistable == false：进入内存历史，但持久化导出时自动剔除。
        history
            .push_single_tab(
                make_payload(2, "Private", false),
                make_anchor(1, 1, 0),
                ClosedTabCapturePolicy::normal(),
                200,
            )
            .expect("push ephemeral single");

        // 混合批量：1 条公开 + 1 条隐私 -> 导出仅保留公开子项。
        history
            .push_batch_tabs(
                vec![
                    (
                        ClosedTabItem {
                            payload: make_payload(3, "PublicA", true),
                            anchor: make_anchor(1, 1, 0),
                        },
                        ClosedTabCapturePolicy::normal(),
                    ),
                    (
                        ClosedTabItem {
                            payload: make_payload(4, "PrivateB", true),
                            anchor: make_anchor(1, 1, 1),
                        },
                        ClosedTabCapturePolicy::ephemeral(),
                    ),
                ],
                "mixed_batch",
                300,
            )
            .expect("push mixed batch");

        // 全隐私批量：导出时整条省略。
        history
            .push_batch_tabs(
                vec![(
                    ClosedTabItem {
                        payload: make_payload(5, "PrivateC", false),
                        anchor: make_anchor(1, 1, 0),
                    },
                    ClosedTabCapturePolicy::ephemeral(),
                )],
                "all_private_batch",
                400,
            )
            .expect("push all private batch");

        assert_eq!(history.len(), 3);

        let persisted = history.to_persisted_snapshot();
        assert_eq!(persisted.entries.len(), 1);
        match &persisted.entries[0] {
            ClosedEntry::BatchTabs { entries, .. } => {
                assert_eq!(entries.len(), 1);
                assert_eq!(entries[0].payload.content_id, ContentId::new(3));
            }
            other => panic!("expected filtered BatchTabs, got {other:?}"),
        }

        // JSON 往返反序列化恢复后水位线正确推进。
        let json = serde_json::to_string(&persisted).expect("serialize history");
        let decoded: PersistedClosedHistory =
            serde_json::from_str(&json).expect("deserialize history");
        let mut restored =
            ClosedTabHistory::from_persisted_snapshot(&decoded, DEFAULT_CLOSED_HISTORY_LIMIT);
        assert_eq!(restored.len(), 1);
        let next_id = restored
            .push_single_tab(
                make_payload(6, "NewTab", true),
                make_anchor(1, 1, 0),
                ClosedTabCapturePolicy::normal(),
                500,
            )
            .expect("push after restore");
        assert!(next_id > decoded.entries[0].entry_id());
    }

    #[test]
    fn default_capacity_50_evicts_oldest_entries_fifo() {
        let mut history = ClosedTabHistory::default();
        assert_eq!(history.max_entries(), 50);

        for i in 1..=65_u64 {
            history.push_single_tab(
                make_payload(i, &format!("Tab-{i}"), true),
                make_anchor(1, 1, 0),
                ClosedTabCapturePolicy::normal(),
                i * 10,
            );
        }

        assert_eq!(history.len(), 50);
        // 最新条目应为 65，最老保留条目应为 16（1..=15 已被 FIFO 淘汰）。
        match &history.entries()[0] {
            ClosedEntry::SingleTab { payload, .. } => {
                assert_eq!(payload.content_id, ContentId::new(65));
            }
            other => panic!("unexpected entry: {other:?}"),
        }
        match &history.entries()[49] {
            ClosedEntry::SingleTab { payload, .. } => {
                assert_eq!(payload.content_id, ContentId::new(16));
            }
            other => panic!("unexpected entry: {other:?}"),
        }
    }

    #[test]
    fn push_closed_slot_preserves_nested_workbench_tree_and_tab_index() {
        let nested_tree = LayoutNode::TabGroup(TabGroupNode::new(
            NodeId::new(70),
            vec![
                TabSlot::page(SlotId::new(71), ContentId::new(701)),
                TabSlot::page(SlotId::new(72), ContentId::new(702)),
            ],
        ));
        let nested_slot = TabSlot::nested(
            SlotId::new(70),
            nested_tree.clone(),
            Some("Nested Desk".to_owned()),
        );
        let anchor = make_anchor(1, 2, 3);

        let mut history = ClosedTabHistory::default();
        let entry_id = history
            .push_closed_slot(
                &nested_slot,
                anchor,
                ClosedTabCapturePolicy::normal(),
                9000,
                |cid| make_payload(cid.0, &format!("Page-{}", cid.0), true),
            )
            .expect("push nested slot");

        assert_eq!(history.len(), 1);
        match history.take_by_id(entry_id).expect("entry") {
            ClosedEntry::NestedWorkbench {
                title,
                pinned,
                body_tree,
                payloads,
                anchor: saved_anchor,
                ..
            } => {
                assert_eq!(title.as_deref(), Some("Nested Desk"));
                assert!(!pinned);
                assert_eq!(body_tree, nested_tree);
                assert_eq!(payloads.len(), 2);
                assert_eq!(saved_anchor, anchor);
            }
            other => panic!("expected NestedWorkbench, got {other:?}"),
        }
    }
}
