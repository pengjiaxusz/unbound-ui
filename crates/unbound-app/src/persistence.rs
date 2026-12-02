//! 运行时 UI 控件状态持久化快照与延迟滚动恢复票据（ADR-0062）。
//!
//! 严格保持零磁盘 I/O（存储后端无关）：
//! - `PersistedUiStateSnapshot` 统一承载所有标记为 `ScrollPersistence::Persist` 的滚动偏移与扩展槽；
//! - `ScrollRestoreTicket` 在异步内容尺寸尚未就绪时挂起目标偏移，避免首帧越界钳制归零；
//! - 任何用户主动滚动交互立即触发 `User-Interrupt-Wins` 作废待恢复票据。

use std::collections::BTreeMap;

use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use unbound_math::Vec2;
use unbound_widgets::{
    PersistKey, ScrollAxis, ScrollPersistence, ScrollState, ScrollViewDesc, ScrollableArea,
};

/// 当前 UI 控件持久化快照协议版本号。
pub const PERSISTED_UI_STATE_SCHEMA_VERSION: u32 = 1;

/// 延迟滚动恢复票据默认超时上限（毫秒）。
pub const DEFAULT_SCROLL_RESTORE_TIMEOUT_MS: u64 = 3_000;

/// 单条持久化滚动偏移记录。
#[derive(Copy, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PersistedScrollEntry {
    /// 水平滚动偏移（逻辑像素）。
    pub x: f32,
    /// 垂直滚动偏移（逻辑像素）。
    pub y: f32,
}

impl PersistedScrollEntry {
    /// 从二维偏移向量构造持久化条目。
    #[must_use]
    pub const fn from_vec2(offset: Vec2) -> Self {
        Self {
            x: offset.x,
            y: offset.y,
        }
    }

    /// 转换为二维偏移向量（过滤非有限值并钳制为非负）。
    #[must_use]
    pub fn to_vec2(self) -> Vec2 {
        let x = if self.x.is_finite() {
            self.x.max(0.0)
        } else {
            0.0
        };
        let y = if self.y.is_finite() {
            self.y.max(0.0)
        } else {
            0.0
        };
        Vec2::new(x, y)
    }
}

/// 纯数据 UI 控件持久化快照（由宿主负责序列化与落盘，框架不碰磁盘 I/O）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistedUiStateSnapshot {
    /// 快照协议版本号。
    pub schema_version: u32,
    /// 按稳定语义键索引的滚动偏移表。
    pub scroll_offsets: BTreeMap<PersistKey, PersistedScrollEntry>,
    /// 预留扩展槽（供后续 `SplitPane`、`TreeView` 展开态等复用，零破坏演进）。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: BTreeMap<String, serde_json::Value>,
}

impl Default for PersistedUiStateSnapshot {
    fn default() -> Self {
        Self {
            schema_version: PERSISTED_UI_STATE_SCHEMA_VERSION,
            scroll_offsets: BTreeMap::new(),
            extensions: BTreeMap::new(),
        }
    }
}

/// 延迟滚动恢复票据：挂起异步内容的待落位滚动目标，直至内容就绪、超时或用户主动中断。
#[derive(Clone, Debug, PartialEq)]
pub struct ScrollRestoreTicket {
    /// 目标持久化语义键。
    pub key: PersistKey,
    /// 目标滚动偏移（逻辑像素）。
    pub target_offset: Vec2,
    /// 票据创建时刻（单调毫秒）。
    pub created_at_ms: u64,
    /// 超时兜底时长（毫秒，默认 `3000`）。
    pub timeout_ms: u64,
    /// 宿主是否已显式通知该滚动区内容加载完毕。
    pub content_ready: bool,
}

impl ScrollRestoreTicket {
    /// 构造一张新的延迟滚动恢复票据。
    #[must_use]
    pub const fn new(key: PersistKey, target_offset: Vec2, created_at_ms: u64) -> Self {
        Self {
            key,
            target_offset,
            created_at_ms,
            timeout_ms: DEFAULT_SCROLL_RESTORE_TIMEOUT_MS,
            content_ready: false,
        }
    }

    /// 判断当前帧是否已超时。
    #[must_use]
    pub const fn is_expired(&self, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.created_at_ms) >= self.timeout_ms
    }
}

/// 运行时滚动持久化与延迟水合协调器（纯内存、无 I/O）。
#[derive(Clone, Debug, Default)]
pub struct ScrollPersistenceManager {
    /// 最近观测到（或已水合待恢复）的全部持久化键滚动偏移。
    last_known_offsets: BTreeMap<PersistKey, PersistedScrollEntry>,
    /// 尚未落位的延迟恢复票据表。
    pending_tickets: BTreeMap<PersistKey, ScrollRestoreTicket>,
    /// 当前帧活跃 `ScrollableArea.id` 到 `PersistKey` 的反向索引（用于用户交互中断定位）。
    area_id_to_key: FxHashMap<u64, PersistKey>,
    /// 水合快照中携带的扩展槽（透传保留，避免导出时丢失）。
    extensions: BTreeMap<String, serde_json::Value>,
    /// 票据超时配置（毫秒）。
    timeout_ms: u64,
}

impl ScrollPersistenceManager {
    /// 创建默认滚动持久化协调器。
    #[must_use]
    pub fn new() -> Self {
        Self {
            last_known_offsets: BTreeMap::new(),
            pending_tickets: BTreeMap::new(),
            area_id_to_key: FxHashMap::default(),
            extensions: BTreeMap::new(),
            timeout_ms: DEFAULT_SCROLL_RESTORE_TIMEOUT_MS,
        }
    }

    /// 配置延迟恢复票据的默认超时时长（毫秒）。
    pub fn set_timeout_ms(&mut self, timeout_ms: u64) {
        self.timeout_ms = timeout_ms;
    }

    /// 注入持久化快照并为每条记录挂起延迟恢复票据。
    pub fn hydrate(&mut self, snapshot: PersistedUiStateSnapshot, now_ms: u64) {
        self.pending_tickets.clear();
        self.last_known_offsets = snapshot.scroll_offsets.clone();
        self.extensions = snapshot.extensions;
        let timeout_ms = if self.timeout_ms == 0 {
            DEFAULT_SCROLL_RESTORE_TIMEOUT_MS
        } else {
            self.timeout_ms
        };
        for (key, entry) in snapshot.scroll_offsets {
            let target = entry.to_vec2();
            let mut ticket = ScrollRestoreTicket::new(key.clone(), target, now_ms);
            ticket.timeout_ms = timeout_ms;
            self.pending_tickets.insert(key, ticket);
        }
    }

    /// 导出当前全部持久化滚动偏移快照（未消费的待恢复票据保留其目标偏移，绝不回写为 0）。
    #[must_use]
    pub fn export(&self) -> PersistedUiStateSnapshot {
        let mut offsets = self.last_known_offsets.clone();
        for (key, ticket) in &self.pending_tickets {
            offsets.insert(
                key.clone(),
                PersistedScrollEntry::from_vec2(ticket.target_offset),
            );
        }
        PersistedUiStateSnapshot {
            schema_version: PERSISTED_UI_STATE_SCHEMA_VERSION,
            scroll_offsets: offsets,
            extensions: self.extensions.clone(),
        }
    }

    /// 查询指定持久化键是否存在尚未消费的延迟恢复票据。
    #[must_use]
    pub fn has_pending_ticket(&self, key: &PersistKey) -> bool {
        self.pending_tickets.contains_key(key)
    }

    /// 宿主显式通知指定持久化键的异步内容已加载完成，允许在下一帧立即落位并消费票据。
    pub fn mark_content_ready(&mut self, key: &PersistKey) {
        if let Some(ticket) = self.pending_tickets.get_mut(key) {
            ticket.content_ready = true;
        }
    }

    /// 宿主基于业务锚点重新计算目标偏移并覆写待恢复票据（同步更新导出水位）。
    pub fn override_target(&mut self, key: &PersistKey, target_offset: Vec2) {
        let sanitized = PersistedScrollEntry::from_vec2(target_offset).to_vec2();
        if let Some(ticket) = self.pending_tickets.get_mut(key) {
            ticket.target_offset = sanitized;
            ticket.content_ready = true;
        }
        self.last_known_offsets
            .insert(key.clone(), PersistedScrollEntry::from_vec2(sanitized));
    }

    /// 用户主动触发滚动交互时立即作废对应区域的待恢复票据（User-Interrupt-Wins）。
    pub fn cancel_on_user_interrupt(&mut self, area_id: u64) -> bool {
        if let Some(key) = self.area_id_to_key.get(&area_id).cloned() {
            return self.pending_tickets.remove(&key).is_some();
        }
        false
    }

    /// 按语义键显式作废待恢复票据。
    pub fn cancel_key(&mut self, key: &PersistKey) -> bool {
        self.pending_tickets.remove(key).is_some()
    }

    /// 当某 `ScrollableArea` 的滚动偏移被更新后同步记录到内存快照（若无挂起票据）。
    pub fn record_live_offset(&mut self, area_id: u64, offset: Vec2) {
        if let Some(key) = self.area_id_to_key.get(&area_id).cloned() {
            if !self.pending_tickets.contains_key(&key) {
                self.last_known_offsets
                    .insert(key, PersistedScrollEntry::from_vec2(offset));
            }
        }
    }

    /// 每帧合入 `ScrollableArea` 几何后协调延迟恢复票据与实时偏移记录。
    ///
    /// 返回 `true` 表示本帧已将一张待恢复票据实际落位到 `state`（需要触发重绘）。
    pub fn resolve_frame_area(
        &mut self,
        area: &ScrollableArea,
        desc: &ScrollViewDesc,
        state: &mut ScrollState,
        now_ms: u64,
    ) -> bool {
        let ScrollPersistence::Persist(ref key) = area.persistence else {
            self.area_id_to_key.remove(&area.id);
            return false;
        };

        self.area_id_to_key.insert(area.id, key.clone());

        if let Some(ticket) = self.pending_tickets.get(key) {
            let max_off = desc.max_offset();
            let target = ticket.target_offset;
            let zero_target = target.x <= 0.5 && target.y <= 0.5;
            let axis_satisfied = match area.axis {
                ScrollAxis::Vertical => max_off.y + 0.5 >= target.y && desc.content_size.y > 0.0,
                ScrollAxis::Horizontal => max_off.x + 0.5 >= target.x && desc.content_size.x > 0.0,
                ScrollAxis::Both => {
                    max_off.x + 0.5 >= target.x
                        && max_off.y + 0.5 >= target.y
                        && (desc.content_size.x > 0.0 || desc.content_size.y > 0.0)
                }
            };
            let ready_to_apply =
                zero_target || axis_satisfied || ticket.content_ready || ticket.is_expired(now_ms);
            if ready_to_apply {
                let clamped = desc.clamp_offset(target);
                state.jump_to(desc, clamped);
                self.pending_tickets.remove(key);
                self.last_known_offsets
                    .insert(key.clone(), PersistedScrollEntry::from_vec2(clamped));
                return true;
            }
            // 内容尚未就绪且未超时：保持票据，不将持久化目标覆写为 0。
            return false;
        }

        self.last_known_offsets
            .insert(key.clone(), PersistedScrollEntry::from_vec2(state.offset()));
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unbound_math::Rect;
    use unbound_workspace::{
        restore_session_tolerant, ClosedTabHistory, ContentId, LayoutNode, PrimaryClosePolicy,
        TabSlot, TabSlotKind, WindowGeometrySnapshot, WindowId, WindowSessionSnapshot,
        WorkAreaRect, Workspace, WorkspaceSessionSnapshot,
    };

    #[test]
    fn persisted_ui_state_roundtrip_and_ephemeral_excluded() {
        let mut mgr = ScrollPersistenceManager::new();
        let vp = Rect::new(0.0, 0.0, 300.0, 200.0);
        let persist_area =
            ScrollableArea::vertical(1, vp, 1200.0, ScrollPersistence::persist("panel/list"));
        let ephemeral_area = ScrollableArea::vertical(2, vp, 1200.0, ScrollPersistence::Ephemeral);

        let mut st1 = ScrollState::new();
        let desc1 = persist_area.to_scroll_view_desc();
        st1.jump_to(&desc1, Vec2::new(0.0, 420.0));
        mgr.resolve_frame_area(&persist_area, &desc1, &mut st1, 100);

        let mut st2 = ScrollState::new();
        let desc2 = ephemeral_area.to_scroll_view_desc();
        st2.jump_to(&desc2, Vec2::new(0.0, 310.0));
        mgr.resolve_frame_area(&ephemeral_area, &desc2, &mut st2, 100);

        let exported = mgr.export();
        let json = serde_json::to_string(&exported).expect("serialize snapshot");
        let decoded: PersistedUiStateSnapshot =
            serde_json::from_str(&json).expect("deserialize snapshot");

        assert_eq!(decoded.scroll_offsets.len(), 1);
        let entry = decoded
            .scroll_offsets
            .get(&PersistKey::new("panel/list"))
            .expect("persisted key must exist");
        assert!((entry.y - 420.0).abs() < 1e-3);
    }

    #[test]
    fn combined_workspace_and_ui_state_snapshot_roundtrip() {
        let mut ui_snapshot = PersistedUiStateSnapshot::default();
        ui_snapshot.scroll_offsets.insert(
            PersistKey::new("tab:1/main"),
            PersistedScrollEntry::from_vec2(Vec2::new(0.0, 640.0)),
        );
        let ui_json = serde_json::to_string(&ui_snapshot).expect("serialize ui snapshot");

        let slot = TabSlot::new(
            ContentId::new(1),
            TabSlotKind::Page {
                page_type: "list".to_owned(),
            },
            "Main".to_owned(),
        );
        let root = LayoutNode::tab_group(unbound_workspace::NodeId::new(1), vec![slot], 0);
        let ws = Workspace::from_layout(WindowId::new(1), root, unbound_workspace::NodeId::new(1))
            .expect("valid workspace");
        let geom = WindowGeometrySnapshot {
            normal_bounds: WorkAreaRect::new(0, 0, 1280, 800),
            is_maximized: false,
            is_pinned: false,
            monitor_id: None,
        };
        let win_snap = WindowSessionSnapshot::from_workspace(&ws, geom);
        let mut payloads = BTreeMap::new();
        payloads.insert(ContentId::new(1), ui_json);

        let session = WorkspaceSessionSnapshot::new(
            PrimaryClosePolicy::ExitOrTrayAllWindows,
            win_snap,
            Vec::new(),
            &ClosedTabHistory::new(),
            payloads,
        );
        let serialized = serde_json::to_string(&session).expect("serialize session");
        let parsed: WorkspaceSessionSnapshot =
            serde_json::from_str(&serialized).expect("deserialize session");
        let restored = restore_session_tolerant(
            &parsed,
            &[WorkAreaRect::new(0, 0, 1920, 1080)],
            |_cid, raw| {
                serde_json::from_str::<PersistedUiStateSnapshot>(raw)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            },
        )
        .expect("tolerant restore");

        let raw_payload = restored
            .primary_window
            .payloads
            .get(&ContentId::new(1))
            .expect("payload preserved");
        let restored_ui: PersistedUiStateSnapshot =
            serde_json::from_str(raw_payload).expect("decode ui payload");
        assert_eq!(restored_ui, ui_snapshot);
    }
}
