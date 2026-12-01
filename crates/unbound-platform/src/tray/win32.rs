//! Windows 托管系统托盘后端骨架与任务栏进度条集成。
//!
//! 完整的多实例 `Shell_NotifyIconW`、`uxtheme.dll` 暗色原生菜单、`TaskbarCreated`
//! 自动重挂与独立消息线程急救回调将在后续 Windows 实现中填充。

use core::ffi::c_void;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use ::windows::Win32::Foundation::HWND;
use ::windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use ::windows::Win32::UI::Shell::{
    ITaskbarList3, TaskbarList, TBPF_ERROR, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL,
    TBPF_PAUSED,
};

use super::menu::{TrayMenuDiff, TrayMenuModel, TrayMenuTracker};
use super::model::{
    RescueCallback, TrayActivationPolicy, TrayConfig, TrayEvent, TrayHeartbeatState,
    TrayIconSource, TrayId, TrayMenuId, TrayStatus, TrayThemeMode, TrayWaker,
};
use super::{TaskbarProgressState, TrayBackend, TrayNotificationSeverity};

#[inline]
fn hwnd_from_isize(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

/// 更新指定 Win32 窗口的任务栏进度条状态与进度值。
pub(super) fn update_taskbar_progress(
    hwnd: isize,
    completed: u64,
    total: u64,
    state: TaskbarProgressState,
) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Ok(taskbar): Result<ITaskbarList3, _> =
            CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)
        else {
            return;
        };
        let _ = taskbar.HrInit();

        let hwnd_ptr = hwnd_from_isize(hwnd);
        let flag = match state {
            TaskbarProgressState::NoProgress => TBPF_NOPROGRESS,
            TaskbarProgressState::Indeterminate => TBPF_INDETERMINATE,
            TaskbarProgressState::Normal => TBPF_NORMAL,
            TaskbarProgressState::Error => TBPF_ERROR,
            TaskbarProgressState::Paused => TBPF_PAUSED,
        };

        let _ = taskbar.SetProgressState(hwnd_ptr, flag);
        if state != TaskbarProgressState::NoProgress && state != TaskbarProgressState::Indeterminate
        {
            let _ = taskbar.SetProgressValue(hwnd_ptr, completed, total.max(1));
        }
    }
}

struct Win32TrayInstance {
    tooltip: String,
    icon: TrayIconSource,
    status: TrayStatus,
    visible: bool,
    menu_tracker: TrayMenuTracker,
    rescue_menu_tracker: TrayMenuTracker,
    activation_policy: TrayActivationPolicy,
    theme: TrayThemeMode,
    heartbeat: TrayHeartbeatState,
}

struct Win32TrayState {
    epoch: Instant,
    instances: BTreeMap<TrayId, Win32TrayInstance>,
    events: VecDeque<TrayEvent>,
}

impl Default for Win32TrayState {
    fn default() -> Self {
        Self {
            epoch: Instant::now(),
            instances: BTreeMap::new(),
            events: VecDeque::new(),
        }
    }
}

impl Win32TrayState {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.epoch.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

/// Windows 平台托管系统托盘后端骨架（无全局静态单例）。
pub struct Win32TrayBackend {
    next_id: AtomicU64,
    state: Mutex<Win32TrayState>,
    waker: Mutex<Option<TrayWaker>>,
    rescue_callbacks: Mutex<HashMap<(TrayId, TrayMenuId), RescueCallback>>,
}

impl Default for Win32TrayBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl Win32TrayBackend {
    /// 创建 Windows 托盘后端实例。
    #[must_use]
    pub fn new() -> Self {
        Self {
            next_id: AtomicU64::new(1),
            state: Mutex::new(Win32TrayState::default()),
            waker: Mutex::new(None),
            rescue_callbacks: Mutex::new(HashMap::new()),
        }
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, Win32TrayState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl TrayBackend for Win32TrayBackend {
    fn name(&self) -> &'static str {
        "win32"
    }

    fn set_waker(&self, waker: Option<TrayWaker>) {
        let mut guard = self
            .waker
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = waker;
    }

    fn create(&self, config: TrayConfig) -> Result<TrayId, String> {
        if !config.icon.is_valid() {
            return Err("invalid tray icon source".to_owned());
        }
        let id = TrayId(self.next_id.fetch_add(1, Ordering::Relaxed));
        let mut state = self.lock_state();
        state.instances.insert(
            id,
            Win32TrayInstance {
                tooltip: config.tooltip,
                icon: config.icon,
                status: config.status,
                visible: config.visible,
                menu_tracker: TrayMenuTracker::with_initial(config.menu),
                rescue_menu_tracker: TrayMenuTracker::with_initial(config.rescue_menu),
                activation_policy: config.activation_policy,
                theme: config.theme,
                heartbeat: TrayHeartbeatState::new(config.heartbeat_timeout_ms),
            },
        );
        Ok(id)
    }

    fn destroy(&self, id: TrayId) -> bool {
        let removed = self.lock_state().instances.remove(&id).is_some();
        if removed {
            let mut callbacks = self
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
        if !self.lock_state().instances.contains_key(&id) {
            return false;
        }
        let mut callbacks = self
            .rescue_callbacks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        callbacks.insert((id, menu_id), callback);
        true
    }

    fn unregister_rescue_callback(&self, id: TrayId, menu_id: TrayMenuId) -> bool {
        let mut callbacks = self
            .rescue_callbacks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        callbacks.remove(&(id, menu_id)).is_some()
    }

    fn report_heartbeat(&self, id: TrayId) -> bool {
        let mut state = self.lock_state();
        let now_ms = state.now_ms();
        let Some(inst) = state.instances.get_mut(&id) else {
            return false;
        };
        inst.heartbeat.record_heartbeat(now_ms);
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
        inst.heartbeat.is_stalled(state.now_ms())
    }

    fn show_notification(
        &self,
        id: TrayId,
        title: &str,
        body: &str,
        severity: TrayNotificationSeverity,
    ) -> bool {
        let _ = (title, body, severity);
        self.lock_state().instances.contains_key(&id)
    }

    fn drain_events(&self) -> Vec<TrayEvent> {
        let mut state = self.lock_state();
        state.events.drain(..).collect()
    }
}
