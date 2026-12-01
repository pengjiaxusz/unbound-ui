//! 无头并发安全的内存托盘测试双替（零全局静态状态）。

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::menu::{select_active_menu, TrayMenuDiff, TrayMenuModel, TrayMenuTracker};
use super::model::{
    resolve_activation_event, RescueCallback, TrayActivationPolicy, TrayConfig, TrayEvent,
    TrayHeartbeatState, TrayIconSource, TrayId, TrayMenuId, TrayStatus, TrayThemeMode, TrayWaker,
};
use super::{TrayBackend, TrayNotificationSeverity};

/// 内存测试双替记录的一条气泡/桌面通知。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MockTrayNotification {
    /// 发出通知的托盘实例标识。
    pub tray_id: TrayId,
    /// 通知标题。
    pub title: String,
    /// 通知正文。
    pub body: String,
    /// 通知严重级别。
    pub severity: TrayNotificationSeverity,
}

/// 单个托盘实例的可观测只读快照。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MockTraySnapshot {
    /// 托盘实例标识。
    pub id: TrayId,
    /// 当前悬停提示文案。
    pub tooltip: String,
    /// 当前图标来源。
    pub icon: TrayIconSource,
    /// 当前运行状态。
    pub status: TrayStatus,
    /// 当前可见性。
    pub visible: bool,
    /// 当前常规菜单树。
    pub menu: TrayMenuModel,
    /// 当前常规菜单修订号。
    pub menu_revision: u32,
    /// 当前急救菜单树。
    pub rescue_menu: TrayMenuModel,
    /// 当前急救菜单修订号。
    pub rescue_menu_revision: u32,
    /// 当前左键点击触发策略。
    pub activation_policy: TrayActivationPolicy,
    /// 当前托盘主题模式。
    pub theme: TrayThemeMode,
    /// 当前心跳超时阈值（毫秒）。
    pub heartbeat_timeout_ms: u64,
    /// 当前心跳是否处于停滞态。
    pub heartbeat_stalled: bool,
    /// 累计收到主线程心跳上报次数。
    pub heartbeat_count: u64,
}

struct MockTrayInstance {
    tooltip: String,
    icon: TrayIconSource,
    status: TrayStatus,
    visible: bool,
    menu_tracker: TrayMenuTracker,
    rescue_menu_tracker: TrayMenuTracker,
    activation_policy: TrayActivationPolicy,
    theme: TrayThemeMode,
    heartbeat: TrayHeartbeatState,
    heartbeat_count: u64,
}

#[derive(Default)]
struct MockTrayState {
    instances: BTreeMap<TrayId, MockTrayInstance>,
    events: VecDeque<TrayEvent>,
    notifications: Vec<MockTrayNotification>,
    now_ms: u64,
}

struct MockTrayInner {
    next_id: AtomicU64,
    supports_separate_activate: AtomicBool,
    wake_count: AtomicUsize,
    state: Mutex<MockTrayState>,
    waker: Mutex<Option<TrayWaker>>,
    /// 独立分锁存储急救回调，保证触发急救回调时不占用主状态锁。
    rescue_callbacks: Mutex<HashMap<(TrayId, TrayMenuId), RescueCallback>>,
}

/// 可克隆、并发安全、零全局静态状态的内存托盘后端实现。
#[derive(Clone)]
pub struct MockTrayBackend {
    inner: Arc<MockTrayInner>,
}

impl Default for MockTrayBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl core::fmt::Debug for MockTrayBackend {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("MockTrayBackend")
            .field("live_ids", &self.live_ids())
            .field("wake_count", &self.wake_count())
            .finish_non_exhaustive()
    }
}

impl MockTrayBackend {
    /// 创建全新的隔离内存托盘后端实例。
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Arc::new(MockTrayInner {
                next_id: AtomicU64::new(1),
                supports_separate_activate: AtomicBool::new(true),
                wake_count: AtomicUsize::new(0),
                state: Mutex::new(MockTrayState::default()),
                waker: Mutex::new(None),
                rescue_callbacks: Mutex::new(HashMap::new()),
            }),
        }
    }

    /// 配置该模拟宿主是否支持独立左键激活（用于验证受限宿主的诚实降级）。
    #[must_use]
    pub fn with_separate_activate(self, supported: bool) -> Self {
        self.inner
            .supports_separate_activate
            .store(supported, Ordering::Release);
        self
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, MockTrayState> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn notify_waker(&self) {
        let waker = self
            .inner
            .waker
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        if let Some(cb) = waker {
            self.inner.wake_count.fetch_add(1, Ordering::SeqCst);
            cb();
        }
    }

    /// 直接向事件队列注入一条托盘事件，并在安装了 waker 时立即唤醒主循环。
    pub fn inject_event(&self, event: TrayEvent) {
        {
            let mut state = self.lock_state();
            state.events.push_back(event);
        }
        self.notify_waker();
    }

    /// 模拟用户主点击指定托盘实例，按实例触发策略与宿主能力解析并推入事件。
    pub fn simulate_activate(&self, id: TrayId) -> Option<TrayEvent> {
        let policy = {
            let state = self.lock_state();
            state.instances.get(&id)?.activation_policy
        };
        let event = resolve_activation_event(
            id,
            policy,
            self.inner
                .supports_separate_activate
                .load(Ordering::Acquire),
        );
        self.inject_event(event);
        Some(event)
    }

    /// 模拟用户选中托盘菜单命令：
    /// 若命中该实例注册的同步急救回调，则在释放锁后同步执行并返回 `true`；
    /// 否则推入 [`TrayEvent::MenuCommand`] 并触发 waker，返回 `false`。
    pub fn simulate_menu_command(&self, id: TrayId, menu_id: TrayMenuId) -> bool {
        let callback = {
            let map = self
                .inner
                .rescue_callbacks
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            map.get(&(id, menu_id)).cloned()
        };
        if let Some(cb) = callback {
            cb();
            return true;
        }
        self.inject_event(TrayEvent::MenuCommand { id, menu_id });
        false
    }

    /// 模拟桌面面板或任务栏重启：对所有存活且可见的托盘实例派发 [`TrayEvent::Reattached`]。
    pub fn simulate_reattach_all(&self) -> Vec<TrayId> {
        let reattached: Vec<TrayId> = {
            let mut state = self.lock_state();
            let ids: Vec<TrayId> = state
                .instances
                .iter()
                .filter_map(|(id, inst)| inst.visible.then_some(*id))
                .collect();
            for &id in &ids {
                state.events.push_back(TrayEvent::Reattached { id });
            }
            ids
        };
        if !reattached.is_empty() {
            self.notify_waker();
        }
        reattached
    }

    /// 推进模拟后端的虚拟心跳时钟（毫秒），返回推进后的当前时间戳。
    pub fn advance_heartbeat_ms(&self, delta_ms: u64) -> u64 {
        let mut state = self.lock_state();
        state.now_ms = state.now_ms.saturating_add(delta_ms);
        state.now_ms
    }

    /// 返回指定托盘实例当前应当展示的菜单树（停滞时自动切换急救菜单）。
    #[must_use]
    pub fn active_menu(&self, id: TrayId) -> Option<TrayMenuModel> {
        let state = self.lock_state();
        let inst = state.instances.get(&id)?;
        let stalled = inst.heartbeat.is_stalled(state.now_ms);
        Some(
            select_active_menu(
                stalled,
                inst.menu_tracker.current(),
                inst.rescue_menu_tracker.current(),
            )
            .clone(),
        )
    }

    /// 返回当前所有存活托盘实例的有序标识列表。
    #[must_use]
    pub fn live_ids(&self) -> Vec<TrayId> {
        let state = self.lock_state();
        state.instances.keys().copied().collect()
    }

    /// 返回指定托盘实例的完整状态快照。
    #[must_use]
    pub fn snapshot(&self, id: TrayId) -> Option<MockTraySnapshot> {
        let state = self.lock_state();
        let inst = state.instances.get(&id)?;
        Some(MockTraySnapshot {
            id,
            tooltip: inst.tooltip.clone(),
            icon: inst.icon.clone(),
            status: inst.status,
            visible: inst.visible,
            menu: inst.menu_tracker.current().clone(),
            menu_revision: inst.menu_tracker.revision(),
            rescue_menu: inst.rescue_menu_tracker.current().clone(),
            rescue_menu_revision: inst.rescue_menu_tracker.revision(),
            activation_policy: inst.activation_policy,
            theme: inst.theme,
            heartbeat_timeout_ms: inst.heartbeat.timeout_ms(),
            heartbeat_stalled: inst.heartbeat.is_stalled(state.now_ms),
            heartbeat_count: inst.heartbeat_count,
        })
    }

    /// 返回自创建以来记录的全部托盘通知副本。
    #[must_use]
    pub fn notifications(&self) -> Vec<MockTrayNotification> {
        let state = self.lock_state();
        state.notifications.clone()
    }

    /// 返回已触发 waker 唤醒回调的总次数。
    #[must_use]
    pub fn wake_count(&self) -> usize {
        self.inner.wake_count.load(Ordering::SeqCst)
    }
}

impl TrayBackend for MockTrayBackend {
    fn name(&self) -> &'static str {
        "mock"
    }

    fn set_waker(&self, waker: Option<TrayWaker>) {
        let mut guard = self
            .inner
            .waker
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = waker;
    }

    fn create(&self, config: TrayConfig) -> Result<TrayId, String> {
        if !config.icon.is_valid() {
            return Err("invalid tray icon source".to_owned());
        }
        let id = TrayId(self.inner.next_id.fetch_add(1, Ordering::Relaxed));
        let mut state = self.lock_state();
        state.instances.insert(
            id,
            MockTrayInstance {
                tooltip: config.tooltip,
                icon: config.icon,
                status: config.status,
                visible: config.visible,
                menu_tracker: TrayMenuTracker::with_initial(config.menu),
                rescue_menu_tracker: TrayMenuTracker::with_initial(config.rescue_menu),
                activation_policy: config.activation_policy,
                theme: config.theme,
                heartbeat: TrayHeartbeatState::new(config.heartbeat_timeout_ms),
                heartbeat_count: 0,
            },
        );
        Ok(id)
    }

    fn destroy(&self, id: TrayId) -> bool {
        let removed = {
            let mut state = self.lock_state();
            state.instances.remove(&id).is_some()
        };
        if removed {
            let mut callbacks = self
                .inner
                .rescue_callbacks
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            callbacks.retain(|(tray_id, _), _| *tray_id != id);
        }
        removed
    }

    fn set_tooltip(&self, id: TrayId, tooltip: String) -> bool {
        let mut state = self.lock_state();
        let Some(inst) = state.instances.get_mut(&id) else {
            return false;
        };
        inst.tooltip = tooltip;
        true
    }

    fn set_icon(&self, id: TrayId, icon: TrayIconSource) -> bool {
        if !icon.is_valid() {
            return false;
        }
        let mut state = self.lock_state();
        let Some(inst) = state.instances.get_mut(&id) else {
            return false;
        };
        inst.icon = icon;
        true
    }

    fn set_status(&self, id: TrayId, status: TrayStatus) -> bool {
        let mut state = self.lock_state();
        let Some(inst) = state.instances.get_mut(&id) else {
            return false;
        };
        inst.status = status;
        true
    }

    fn set_visible(&self, id: TrayId, visible: bool) -> bool {
        let mut state = self.lock_state();
        let Some(inst) = state.instances.get_mut(&id) else {
            return false;
        };
        inst.visible = visible;
        true
    }

    fn set_menu(&self, id: TrayId, menu: TrayMenuModel) -> Option<TrayMenuDiff> {
        let mut state = self.lock_state();
        let inst = state.instances.get_mut(&id)?;
        Some(inst.menu_tracker.submit(menu))
    }

    fn set_rescue_menu(&self, id: TrayId, menu: TrayMenuModel) -> Option<TrayMenuDiff> {
        let mut state = self.lock_state();
        let inst = state.instances.get_mut(&id)?;
        Some(inst.rescue_menu_tracker.submit(menu))
    }

    fn set_activation_policy(&self, id: TrayId, policy: TrayActivationPolicy) -> bool {
        let mut state = self.lock_state();
        let Some(inst) = state.instances.get_mut(&id) else {
            return false;
        };
        inst.activation_policy = policy;
        true
    }

    fn set_theme(&self, id: TrayId, theme: TrayThemeMode) -> bool {
        let mut state = self.lock_state();
        let Some(inst) = state.instances.get_mut(&id) else {
            return false;
        };
        inst.theme = theme;
        true
    }

    fn register_rescue_callback(
        &self,
        id: TrayId,
        menu_id: TrayMenuId,
        callback: RescueCallback,
    ) -> bool {
        let exists = self.lock_state().instances.contains_key(&id);
        if !exists {
            return false;
        }
        let mut callbacks = self
            .inner
            .rescue_callbacks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        callbacks.insert((id, menu_id), callback);
        true
    }

    fn unregister_rescue_callback(&self, id: TrayId, menu_id: TrayMenuId) -> bool {
        let mut callbacks = self
            .inner
            .rescue_callbacks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        callbacks.remove(&(id, menu_id)).is_some()
    }

    fn report_heartbeat(&self, id: TrayId) -> bool {
        let mut state = self.lock_state();
        let now_ms = state.now_ms;
        let Some(inst) = state.instances.get_mut(&id) else {
            return false;
        };
        inst.heartbeat.record_heartbeat(now_ms);
        inst.heartbeat_count = inst.heartbeat_count.saturating_add(1);
        true
    }

    fn set_heartbeat_timeout_ms(&self, id: TrayId, timeout_ms: u64) -> bool {
        let mut state = self.lock_state();
        let Some(inst) = state.instances.get_mut(&id) else {
            return false;
        };
        inst.heartbeat.set_timeout_ms(timeout_ms);
        true
    }

    fn set_heartbeat_stalled_override(&self, id: TrayId, stalled: Option<bool>) -> bool {
        let mut state = self.lock_state();
        let Some(inst) = state.instances.get_mut(&id) else {
            return false;
        };
        inst.heartbeat.set_forced_stalled(stalled);
        true
    }

    fn is_heartbeat_stalled(&self, id: TrayId) -> bool {
        let state = self.lock_state();
        let Some(inst) = state.instances.get(&id) else {
            return false;
        };
        inst.heartbeat.is_stalled(state.now_ms)
    }

    fn show_notification(
        &self,
        id: TrayId,
        title: &str,
        body: &str,
        severity: TrayNotificationSeverity,
    ) -> bool {
        let mut state = self.lock_state();
        if !state.instances.contains_key(&id) {
            return false;
        }
        state.notifications.push(MockTrayNotification {
            tray_id: id,
            title: title.to_owned(),
            body: body.to_owned(),
            severity,
        });
        true
    }

    fn drain_events(&self) -> Vec<TrayEvent> {
        let mut state = self.lock_state();
        state.events.drain(..).collect()
    }

    fn supports_separate_activate(&self) -> bool {
        self.inner
            .supports_separate_activate
            .load(Ordering::Acquire)
    }
}
