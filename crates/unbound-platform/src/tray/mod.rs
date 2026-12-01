//! 跨平台托管系统托盘抽象、多实例句柄与任务栏进度条集成。
//!
//! 本模块按 ADR-0059 拆分为：
//! - [`model`]：核心领域模型、RGBA/ARGB32 图标转换、激活策略降级与无锁心跳状态机；
//! - [`menu`]：声明式菜单树模型、结构 diff 与单调递增 `revision` 跟踪器；
//! - [`mock`]：并发安全、零全局静态状态的内存测试双替 [`MockTrayBackend`]；
//! - 平台原生后端骨架（`win32` / `linux`）以及空实现 [`NoopTrayBackend`]。

#[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
pub mod linux;
pub mod menu;
pub mod mock;
pub mod model;
#[cfg(windows)]
pub mod win32;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
pub use linux::LinuxTrayBackend;
pub use menu::{
    select_active_menu, TrayMenuDiff, TrayMenuIcon, TrayMenuModel, TrayMenuNode, TrayMenuTracker,
};
pub use mock::{MockTrayBackend, MockTrayNotification, MockTraySnapshot};
pub use model::{
    resolve_activation_event, rgba_to_argb32_be, select_best_frame, RescueCallback,
    TrayActivationPolicy, TrayConfig, TrayEvent, TrayHeartbeatState, TrayIconSource, TrayId,
    TrayMenuId, TrayRgbaFrame, TrayStatus, TrayThemeMode, TrayWaker, DEFAULT_HEARTBEAT_TIMEOUT_MS,
};
#[cfg(windows)]
pub use win32::Win32TrayBackend;

/// 任务栏进度指示器的状态。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TaskbarProgressState {
    /// 不显示进度。
    NoProgress,
    /// 不确定跑马灯进度（旋转/滚动条）。
    Indeterminate,
    /// 正常绿色进度条。
    Normal,
    /// 错误红色进度条。
    Error,
    /// 暂停黄色进度条。
    Paused,
}

/// 系统托盘气泡/桌面通知的严重级别。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TrayNotificationSeverity {
    /// 普通提示信息。
    Info,
    /// 警告信息。
    Warning,
    /// 错误告警信息。
    Error,
}

/// 为指定窗口设置任务栏进度指示器状态与进度值。
pub fn set_taskbar_progress(hwnd: isize, completed: u64, total: u64, state: TaskbarProgressState) {
    #[cfg(windows)]
    {
        win32::update_taskbar_progress(hwnd, completed, total, state);
    }
    #[cfg(not(windows))]
    {
        let _ = (hwnd, completed, total, state);
    }
}

/// 将 [`TrayNotificationSeverity`] 映射为 `org.freedesktop.Notifications` 紧急度字节（0=Low, 1=Normal, 2=Critical）。
#[must_use]
pub const fn notification_urgency(severity: TrayNotificationSeverity) -> u8 {
    match severity {
        TrayNotificationSeverity::Info => 0,
        TrayNotificationSeverity::Warning => 1,
        TrayNotificationSeverity::Error => 2,
    }
}

/// 跨平台托管系统托盘后端接缝。
///
/// 所有多实例状态均封装在后端实例内部，严禁依赖进程级全局单例。
pub trait TrayBackend: Send + Sync {
    /// 返回当前托盘后端名称标识（如 `"win32"`、`"linux-sni"`、`"mock"`、`"noop"`）。
    fn name(&self) -> &'static str;

    /// 安装或清除托盘事件到达时用于唤醒主事件循环的跨线程回调。
    fn set_waker(&self, waker: Option<TrayWaker>);

    /// 按初始配置创建一个新的托管托盘实例并返回其唯一 [`TrayId`]。
    fn create(&self, config: TrayConfig) -> Result<TrayId, String>;

    /// 注销并销毁指定托盘实例，释放全部关联平台资源与急救回调。
    fn destroy(&self, id: TrayId) -> bool;

    /// 更新指定托盘实例的悬停提示文案。
    fn set_tooltip(&self, id: TrayId, tooltip: String) -> bool;

    /// 更新指定托盘实例的图标来源。
    fn set_icon(&self, id: TrayId, icon: TrayIconSource) -> bool;

    /// 更新指定托盘实例的运行状态。
    fn set_status(&self, id: TrayId, status: TrayStatus) -> bool;

    /// 更新指定托盘实例的可见性。
    fn set_visible(&self, id: TrayId, visible: bool) -> bool;

    /// 整树提交声明式常规菜单模型并返回结构 diff 与最新修订号。
    fn set_menu(&self, id: TrayId, menu: TrayMenuModel) -> Option<TrayMenuDiff>;

    /// 整树提交声明式心跳急救菜单模型并返回结构 diff 与最新修订号。
    fn set_rescue_menu(&self, id: TrayId, menu: TrayMenuModel) -> Option<TrayMenuDiff>;

    /// 更新指定托盘实例的左键点击触发策略。
    fn set_activation_policy(&self, id: TrayId, policy: TrayActivationPolicy) -> bool;

    /// 更新指定托盘实例的外观主题模式。
    fn set_theme(&self, id: TrayId, theme: TrayThemeMode) -> bool;

    /// 为指定托盘实例的菜单命令注册无需经过 GUI 主线程的同步急救回调。
    fn register_rescue_callback(
        &self,
        id: TrayId,
        menu_id: TrayMenuId,
        callback: RescueCallback,
    ) -> bool;

    /// 注销指定托盘实例与菜单命令对应的同步急救回调。
    fn unregister_rescue_callback(&self, id: TrayId, menu_id: TrayMenuId) -> bool;

    /// 为指定托盘实例上报主线程活跃心跳。
    fn report_heartbeat(&self, id: TrayId) -> bool;

    /// 更新指定托盘实例的心跳停滞判定阈值（毫秒）。
    fn set_heartbeat_timeout_ms(&self, id: TrayId, timeout_ms: u64) -> bool;

    /// 设置或清除指定托盘实例的心跳停滞判定覆写。
    fn set_heartbeat_stalled_override(&self, id: TrayId, stalled: Option<bool>) -> bool;

    /// 查询指定托盘实例当前是否处于心跳停滞状态。
    fn is_heartbeat_stalled(&self, id: TrayId) -> bool;

    /// 经由指定托盘实例发出轻量桌面/气泡通知。
    fn show_notification(
        &self,
        id: TrayId,
        title: &str,
        body: &str,
        severity: TrayNotificationSeverity,
    ) -> bool;

    /// 排空自上次消费以来积累的全部托盘事件。
    fn drain_events(&self) -> Vec<TrayEvent>;

    /// 返回当前托盘宿主环境是否支持独立的左键激活事件。
    fn supports_separate_activate(&self) -> bool {
        true
    }
}

/// 具备 RAII 自动注销语义的托管系统托盘句柄。
///
/// 句柄被销毁（`Drop`）时自动调用 `backend.destroy(self.id)`。
pub struct TrayHandle {
    id: TrayId,
    backend: Arc<dyn TrayBackend>,
}

impl core::fmt::Debug for TrayHandle {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("TrayHandle")
            .field("id", &self.id)
            .field("backend", &self.backend.name())
            .finish()
    }
}

impl TrayHandle {
    /// 在给定后端上创建托盘实例并包装为 RAII 句柄。
    pub fn create(backend: Arc<dyn TrayBackend>, config: TrayConfig) -> Result<Self, String> {
        let id = backend.create(config)?;
        Ok(Self { id, backend })
    }

    /// 返回托管托盘实例唯一标识。
    #[must_use]
    pub const fn id(&self) -> TrayId {
        self.id
    }

    /// 返回底层托盘后端引用。
    #[must_use]
    pub fn backend(&self) -> &Arc<dyn TrayBackend> {
        &self.backend
    }

    /// 更新悬停提示文案。
    pub fn set_tooltip(&self, tooltip: impl Into<String>) -> bool {
        self.backend.set_tooltip(self.id, tooltip.into())
    }

    /// 更新图标来源。
    pub fn set_icon(&self, icon: TrayIconSource) -> bool {
        self.backend.set_icon(self.id, icon)
    }

    /// 更新运行状态。
    pub fn set_status(&self, status: TrayStatus) -> bool {
        self.backend.set_status(self.id, status)
    }

    /// 更新可见性。
    pub fn set_visible(&self, visible: bool) -> bool {
        self.backend.set_visible(self.id, visible)
    }

    /// 整树提交声明式常规菜单模型。
    pub fn set_menu(&self, menu: TrayMenuModel) -> Option<TrayMenuDiff> {
        self.backend.set_menu(self.id, menu)
    }

    /// 整树提交声明式急救菜单模型。
    pub fn set_rescue_menu(&self, menu: TrayMenuModel) -> Option<TrayMenuDiff> {
        self.backend.set_rescue_menu(self.id, menu)
    }

    /// 更新左键点击触发策略。
    pub fn set_activation_policy(&self, policy: TrayActivationPolicy) -> bool {
        self.backend.set_activation_policy(self.id, policy)
    }

    /// 更新外观主题模式。
    pub fn set_theme(&self, theme: TrayThemeMode) -> bool {
        self.backend.set_theme(self.id, theme)
    }

    /// 注册同步急救回调。
    pub fn register_rescue_callback(
        &self,
        menu_id: TrayMenuId,
        callback: impl Fn() + Send + Sync + 'static,
    ) -> bool {
        self.backend
            .register_rescue_callback(self.id, menu_id, Arc::new(callback))
    }

    /// 注销同步急救回调。
    pub fn unregister_rescue_callback(&self, menu_id: TrayMenuId) -> bool {
        self.backend.unregister_rescue_callback(self.id, menu_id)
    }

    /// 上报主线程活跃心跳。
    pub fn report_heartbeat(&self) -> bool {
        self.backend.report_heartbeat(self.id)
    }

    /// 更新心跳停滞判定阈值（毫秒）。
    pub fn set_heartbeat_timeout_ms(&self, timeout_ms: u64) -> bool {
        self.backend.set_heartbeat_timeout_ms(self.id, timeout_ms)
    }

    /// 设置或清除心跳停滞判定覆写。
    pub fn set_heartbeat_stalled_override(&self, stalled: Option<bool>) -> bool {
        self.backend
            .set_heartbeat_stalled_override(self.id, stalled)
    }

    /// 查询当前是否处于心跳停滞状态。
    #[must_use]
    pub fn is_heartbeat_stalled(&self) -> bool {
        self.backend.is_heartbeat_stalled(self.id)
    }

    /// 发出轻量托盘通知。
    pub fn show_notification(
        &self,
        title: &str,
        body: &str,
        severity: TrayNotificationSeverity,
    ) -> bool {
        self.backend
            .show_notification(self.id, title, body, severity)
    }
}

impl Drop for TrayHandle {
    fn drop(&mut self) {
        let _ = self.backend.destroy(self.id);
    }
}

/// 空操作托盘后端实现（用于无系统托盘环境或尚未实现原生后端的目标平台）。
#[derive(Debug)]
pub struct NoopTrayBackend {
    next_id: AtomicU64,
}

impl Default for NoopTrayBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl NoopTrayBackend {
    /// 创建空操作托盘后端实例。
    #[must_use]
    pub const fn new() -> Self {
        Self {
            next_id: AtomicU64::new(1),
        }
    }
}

impl TrayBackend for NoopTrayBackend {
    fn name(&self) -> &'static str {
        "noop"
    }

    fn set_waker(&self, _waker: Option<TrayWaker>) {}

    fn create(&self, config: TrayConfig) -> Result<TrayId, String> {
        if !config.icon.is_valid() {
            return Err("invalid tray icon source".to_owned());
        }
        Ok(TrayId(self.next_id.fetch_add(1, Ordering::Relaxed)))
    }

    fn destroy(&self, _id: TrayId) -> bool {
        true
    }

    fn set_tooltip(&self, _id: TrayId, _tooltip: String) -> bool {
        false
    }

    fn set_icon(&self, _id: TrayId, _icon: TrayIconSource) -> bool {
        false
    }

    fn set_status(&self, _id: TrayId, _status: TrayStatus) -> bool {
        false
    }

    fn set_visible(&self, _id: TrayId, _visible: bool) -> bool {
        false
    }

    fn set_menu(&self, _id: TrayId, _menu: TrayMenuModel) -> Option<TrayMenuDiff> {
        None
    }

    fn set_rescue_menu(&self, _id: TrayId, _menu: TrayMenuModel) -> Option<TrayMenuDiff> {
        None
    }

    fn set_activation_policy(&self, _id: TrayId, _policy: TrayActivationPolicy) -> bool {
        false
    }

    fn set_theme(&self, _id: TrayId, _theme: TrayThemeMode) -> bool {
        false
    }

    fn register_rescue_callback(
        &self,
        _id: TrayId,
        _menu_id: TrayMenuId,
        _callback: RescueCallback,
    ) -> bool {
        false
    }

    fn unregister_rescue_callback(&self, _id: TrayId, _menu_id: TrayMenuId) -> bool {
        false
    }

    fn report_heartbeat(&self, _id: TrayId) -> bool {
        false
    }

    fn set_heartbeat_timeout_ms(&self, _id: TrayId, _timeout_ms: u64) -> bool {
        false
    }

    fn set_heartbeat_stalled_override(&self, _id: TrayId, _stalled: Option<bool>) -> bool {
        false
    }

    fn is_heartbeat_stalled(&self, _id: TrayId) -> bool {
        false
    }

    fn show_notification(
        &self,
        _id: TrayId,
        _title: &str,
        _body: &str,
        _severity: TrayNotificationSeverity,
    ) -> bool {
        false
    }

    fn drain_events(&self) -> Vec<TrayEvent> {
        Vec::new()
    }
}

/// 创建当前目标平台的默认托盘后端实例。
#[must_use]
pub fn default_tray_backend() -> Arc<dyn TrayBackend> {
    #[cfg(windows)]
    {
        Arc::new(win32::Win32TrayBackend::new())
    }
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    {
        Arc::new(linux::LinuxTrayBackend::new())
    }
    #[cfg(not(any(
        windows,
        all(unix, not(target_os = "macos"), not(target_os = "android"))
    )))]
    {
        Arc::new(NoopTrayBackend::new())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use super::{
        notification_urgency, resolve_activation_event, rgba_to_argb32_be, select_active_menu,
        select_best_frame, MockTrayBackend, TrayActivationPolicy, TrayBackend, TrayConfig,
        TrayEvent, TrayHandle, TrayHeartbeatState, TrayIconSource, TrayId, TrayMenuId,
        TrayMenuModel, TrayMenuNode, TrayMenuTracker, TrayNotificationSeverity, TrayRgbaFrame,
        TrayStatus, TrayThemeMode, DEFAULT_HEARTBEAT_TIMEOUT_MS,
    };

    #[test]
    fn notification_urgency_maps_all_severities() {
        assert_eq!(notification_urgency(TrayNotificationSeverity::Info), 0);
        assert_eq!(notification_urgency(TrayNotificationSeverity::Warning), 1);
        assert_eq!(notification_urgency(TrayNotificationSeverity::Error), 2);
    }

    #[test]
    fn multi_instance_handles_isolate_state_and_drop_unregisters() {
        let backend = MockTrayBackend::new();
        let dyn_backend: Arc<dyn TrayBackend> = Arc::new(backend.clone());

        let first = TrayHandle::create(
            Arc::clone(&dyn_backend),
            TrayConfig::new("Primary Tray").with_status(TrayStatus::Active),
        )
        .expect("primary tray should be created");
        let second = TrayHandle::create(
            Arc::clone(&dyn_backend),
            TrayConfig::new("Background Sync")
                .with_status(TrayStatus::Passive)
                .with_theme(TrayThemeMode::Dark),
        )
        .expect("secondary tray should be created");

        assert_ne!(first.id(), second.id());
        assert_eq!(backend.live_ids(), vec![first.id(), second.id()]);

        assert!(first.set_tooltip("Primary Updated"));
        assert!(second.set_status(TrayStatus::NeedsAttention));

        let snap_a = backend.snapshot(first.id()).expect("first snapshot");
        let snap_b = backend.snapshot(second.id()).expect("second snapshot");
        assert_eq!(snap_a.tooltip, "Primary Updated");
        assert_eq!(snap_a.status, TrayStatus::Active);
        assert_eq!(snap_b.tooltip, "Background Sync");
        assert_eq!(snap_b.status, TrayStatus::NeedsAttention);
        assert_eq!(snap_b.theme, TrayThemeMode::Dark);

        let dropped_id = first.id();
        drop(first);
        assert_eq!(backend.live_ids(), vec![second.id()]);
        assert!(backend.snapshot(dropped_id).is_none());

        drop(second);
        assert!(backend.live_ids().is_empty());
    }

    #[test]
    fn menu_tracker_diffs_declaratively_and_increments_revision_monotonically() {
        let mut tracker = TrayMenuTracker::new();
        assert_eq!(tracker.revision(), 0);

        let v1 = TrayMenuModel::new(vec![
            TrayMenuNode::action(1, "Show Window").with_shortcut_hint("Ctrl+Shift+U"),
            TrayMenuNode::check_item(2, "Auto Sync", true),
            TrayMenuNode::separator(),
            TrayMenuNode::submenu(
                10,
                "Theme",
                vec![
                    TrayMenuNode::radio_item(11, "Light", "theme", false),
                    TrayMenuNode::radio_item(12, "Dark", "theme", true),
                ],
            ),
            TrayMenuNode::action(99, "Quit"),
        ]);

        let diff1 = tracker.submit(v1.clone());
        assert!(diff1.changed);
        assert_eq!(diff1.revision, 1);
        assert!(diff1.structural_change);
        assert_eq!(
            diff1.updated_ids,
            vec![
                TrayMenuId(1),
                TrayMenuId(2),
                TrayMenuId(10),
                TrayMenuId(11),
                TrayMenuId(12),
                TrayMenuId(99),
            ]
        );
        assert!(diff1.removed_ids.is_empty());

        // 相同菜单树再次提交不应触发变更或递增 revision。
        let diff_noop = tracker.submit(v1.clone());
        assert!(!diff_noop.changed);
        assert_eq!(diff_noop.revision, 1);
        assert!(!diff_noop.structural_change);
        assert!(diff_noop.updated_ids.is_empty());
        assert!(diff_noop.removed_ids.is_empty());

        // 仅修改勾选态与单选选中态：应递增 revision 但不构成结构变化。
        let v2 = TrayMenuModel::new(vec![
            TrayMenuNode::action(1, "Show Window").with_shortcut_hint("Ctrl+Shift+U"),
            TrayMenuNode::check_item(2, "Auto Sync", false),
            TrayMenuNode::separator(),
            TrayMenuNode::submenu(
                10,
                "Theme",
                vec![
                    TrayMenuNode::radio_item(11, "Light", "theme", true),
                    TrayMenuNode::radio_item(12, "Dark", "theme", false),
                ],
            ),
            TrayMenuNode::action(99, "Quit"),
        ]);
        let diff2 = tracker.submit(v2);
        assert!(diff2.changed);
        assert_eq!(diff2.revision, 2);
        assert!(!diff2.structural_change);
        assert_eq!(
            diff2.updated_ids,
            vec![TrayMenuId(2), TrayMenuId(11), TrayMenuId(12)]
        );
        assert!(diff2.removed_ids.is_empty());

        // 移除分隔线与 Quit 并新增条目：应标记结构变化并列出移除/新增 ID。
        let v3 = TrayMenuModel::new(vec![
            TrayMenuNode::action(1, "Show Window").with_shortcut_hint("Ctrl+Shift+U"),
            TrayMenuNode::check_item(2, "Auto Sync", false),
            TrayMenuNode::submenu(
                10,
                "Theme",
                vec![
                    TrayMenuNode::radio_item(11, "Light", "theme", true),
                    TrayMenuNode::radio_item(12, "Dark", "theme", false),
                ],
            ),
            TrayMenuNode::action(100, "Restart"),
        ]);
        let diff3 = tracker.submit(v3);
        assert!(diff3.changed);
        assert_eq!(diff3.revision, 3);
        assert!(diff3.structural_change);
        assert_eq!(diff3.updated_ids, vec![TrayMenuId(100)]);
        assert_eq!(diff3.removed_ids, vec![TrayMenuId(99)]);
    }

    #[test]
    fn icon_validation_argb32_conversion_and_multidpi_frame_selection() {
        let valid_16 = TrayRgbaFrame::new(16, 16, vec![255; 16 * 16 * 4]);
        let valid_32 = TrayRgbaFrame::new(32, 32, vec![128; 32 * 32 * 4]);
        let invalid_size = TrayRgbaFrame::new(16, 16, vec![0; 10]);
        let zero_dim = TrayRgbaFrame::new(0, 16, Vec::new());

        assert!(valid_16.is_valid());
        assert!(valid_32.is_valid());
        assert!(!invalid_size.is_valid());
        assert!(!zero_dim.is_valid());

        assert!(TrayIconSource::app_default().is_valid());
        assert!(TrayIconSource::theme_name("unbound-tray")
            .with_template(true)
            .is_template());
        assert!(!TrayIconSource::theme_name("   ").is_valid());
        assert!(!TrayIconSource::rgba(Vec::new()).is_valid());
        assert!(!TrayIconSource::rgba(vec![invalid_size.clone()]).is_valid());
        assert!(TrayIconSource::rgba(vec![valid_16.clone(), valid_32.clone()]).is_valid());

        // RGBA -> ARGB32 大端序逐像素转换校验。
        let rgba = [0x11, 0x22, 0x33, 0xFF, 0xAA, 0xBB, 0xCC, 0x80];
        let argb = rgba_to_argb32_be(&rgba);
        assert_eq!(argb, vec![0xFF, 0x11, 0x22, 0x33, 0x80, 0xAA, 0xBB, 0xCC]);

        // 多 DPI 帧选择：优先不小于目标尺寸的最小帧，否则取最大帧。
        let frames = vec![invalid_size, valid_16.clone(), valid_32.clone()];
        assert_eq!(select_best_frame(&frames, 16), Some(&valid_16));
        assert_eq!(select_best_frame(&frames, 24), Some(&valid_32));
        assert_eq!(select_best_frame(&frames, 64), Some(&valid_32));
        assert_eq!(select_best_frame(&[zero_dim], 16), None);
    }

    #[test]
    fn heartbeat_stall_rescue_menu_and_honest_activation_downgrade() {
        let mut hb = TrayHeartbeatState::new(3_000);
        assert!(!hb.is_stalled(10_000));
        hb.record_heartbeat(1_000);
        assert!(!hb.is_stalled(3_999));
        assert!(hb.is_stalled(4_000));
        hb.set_forced_stalled(Some(false));
        assert!(!hb.is_stalled(99_999));
        hb.set_forced_stalled(Some(true));
        assert!(hb.is_stalled(1_000));
        hb.set_forced_stalled(None);
        assert!(!hb.is_stalled(2_500));

        let normal = TrayMenuModel::new(vec![TrayMenuNode::action(1, "Open")]);
        let rescue = TrayMenuModel::new(vec![TrayMenuNode::action(99, "Force Exit")]);
        let empty = TrayMenuModel::default();
        assert_eq!(select_active_menu(false, &normal, &rescue), &normal);
        assert_eq!(select_active_menu(true, &normal, &rescue), &rescue);
        assert_eq!(select_active_menu(true, &normal, &empty), &normal);

        // 受限宿主不支持独立左键激活时诚实降级为 ContextMenuRequested。
        let id = TrayId(7);
        assert_eq!(
            resolve_activation_event(id, TrayActivationPolicy::LeftActivateRightMenu, true),
            TrayEvent::Activated { id }
        );
        assert_eq!(
            resolve_activation_event(id, TrayActivationPolicy::LeftActivateRightMenu, false),
            TrayEvent::ContextMenuRequested { id }
        );
        assert_eq!(
            resolve_activation_event(id, TrayActivationPolicy::MenuOnly, true),
            TrayEvent::ContextMenuRequested { id }
        );
    }

    #[test]
    fn mock_backend_rescue_callback_and_waker_semantics() {
        let backend = MockTrayBackend::new().with_separate_activate(false);
        let wakes = Arc::new(AtomicUsize::new(0));
        let wakes_clone = Arc::clone(&wakes);
        backend.set_waker(Some(Arc::new(move || {
            wakes_clone.fetch_add(1, Ordering::SeqCst);
        })));

        let handle = TrayHandle::create(
            Arc::new(backend.clone()),
            TrayConfig::new("Demo")
                .with_menu(TrayMenuModel::new(vec![TrayMenuNode::action(1, "Show")]))
                .with_rescue_menu(TrayMenuModel::new(vec![TrayMenuNode::action(
                    99,
                    "Force Quit",
                )])),
        )
        .expect("tray created");

        let rescue_hits = Arc::new(AtomicUsize::new(0));
        let rescue_hits_clone = Arc::clone(&rescue_hits);
        assert!(handle.register_rescue_callback(TrayMenuId(99), move || {
            rescue_hits_clone.fetch_add(1, Ordering::SeqCst);
        }));

        // 命中急救回调：同步执行且不推送常规事件，不递增 waker。
        assert!(backend.simulate_menu_command(handle.id(), TrayMenuId(99)));
        assert_eq!(rescue_hits.load(Ordering::SeqCst), 1);
        assert!(backend.drain_events().is_empty());
        assert_eq!(backend.wake_count(), 0);

        // 受限宿主下模拟激活：诚实降级为 ContextMenuRequested 并唤醒 waker。
        let activated = backend.simulate_activate(handle.id());
        assert_eq!(
            activated,
            Some(TrayEvent::ContextMenuRequested { id: handle.id() })
        );
        assert!(!backend.simulate_menu_command(handle.id(), TrayMenuId(1)));
        assert_eq!(backend.wake_count(), 2);
        assert_eq!(wakes.load(Ordering::SeqCst), 2);
        assert_eq!(
            backend.drain_events(),
            vec![
                TrayEvent::ContextMenuRequested { id: handle.id() },
                TrayEvent::MenuCommand {
                    id: handle.id(),
                    menu_id: TrayMenuId(1),
                },
            ]
        );

        // 虚拟心跳推进至超时后切换为急救菜单。
        assert!(handle.report_heartbeat());
        backend.advance_heartbeat_ms(DEFAULT_HEARTBEAT_TIMEOUT_MS);
        assert!(handle.is_heartbeat_stalled());
        assert_eq!(
            backend.active_menu(handle.id()),
            Some(TrayMenuModel::new(vec![TrayMenuNode::action(
                99,
                "Force Quit"
            )]))
        );
    }
}
