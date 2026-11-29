//! 操作系统真实顶层可见窗口 Z 序探测（防穿透第三方遮挡窗口）。
//!
//! 拖拽会话跨窗口移动时，仅凭本应用内部维护的窗口矩形表无法得知指针上方是否被第三方
//! 窗口遮挡。本模块提供：
//! - **平台无关纯逻辑层**：[`TopLevelWindowEntry`]、[`ZOrderProbeFilter`]、[`ZOrderHitTarget`]
//!   与 [`resolve_topmost_window_at_point`]，完整可在无头环境与 Linux 单测中验证过滤与不穿透规则；
//! - **Windows 原生采集层**：基于 `GetTopWindow(None)` + `GetWindow(GW_HWNDNEXT)` 按 OS 真实
//!   Z 序从顶到底扫描，自动跳过本应用 `Ghost` 窗、移动中源副窗、不可见/最小化/`DWMWA_CLOAKED`/
//!   透明穿透窗，一旦命中第三方实体窗即刻短路返回，绝不穿透误触发后方本应用窗口。

use crate::window::ScreenRect;

/// 单次 Win32 Z 序遍历的最大窗口扫描步数上限，防止异常窗口链表导致死循环。
pub const MAX_Z_ORDER_SCAN: usize = 512;

/// OS 顶层窗口在 Z 序快照中的单个条目描述。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TopLevelWindowEntry {
    /// 原生窗口句柄（Windows 下为 `HWND` 整数值）。
    pub hwnd: isize,
    /// 窗口所属进程 ID。
    pub process_id: u32,
    /// 窗口外框在屏幕物理坐标系中的矩形。
    pub rect: ScreenRect,
    /// 窗口是否可见（对应 Win32 `IsWindowVisible`）。
    pub visible: bool,
    /// 窗口是否已最小化（对应 Win32 `IsIconic`）。
    pub minimized: bool,
    /// 窗口是否被 DWM 隐藏（对应 `DWMWA_CLOAKED != 0`，如其他虚拟桌面或挂起 UWP 窗）。
    pub cloaked: bool,
    /// 窗口是否具有鼠标穿透扩展样式（对应 `WS_EX_TRANSPARENT`）。
    pub click_through: bool,
    /// 窗口是否为全透明分层窗（`WS_EX_LAYERED` 且 `LWA_ALPHA == 0`）。
    pub zero_alpha_layered: bool,
}

impl TopLevelWindowEntry {
    /// 判断该条目是否具备参与真实顶层命中测试的实体资格。
    #[must_use]
    pub const fn is_hittable(&self) -> bool {
        self.hwnd != 0
            && self.visible
            && !self.minimized
            && !self.cloaked
            && !self.click_through
            && !self.zero_alpha_layered
            && !self.rect.is_empty()
    }

    /// 判断屏幕物理坐标 `(x, y)` 是否落入该窗口外框矩形内（左闭右开 `[x, x + width)`）。
    #[must_use]
    pub const fn contains_screen_point(&self, x: i32, y: i32) -> bool {
        if self.rect.is_empty() {
            return false;
        }
        let px = x as i64;
        let py = y as i64;
        let left = self.rect.x as i64;
        let top = self.rect.y as i64;
        let right = left + self.rect.width as i64;
        let bottom = top + self.rect.height as i64;
        px >= left && px < right && py >= top && py < bottom
    }
}

/// 顶层窗口 Z 序探测过滤器。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ZOrderProbeFilter {
    /// 当前应用进程 ID（用于区分本应用窗口与第三方外部窗口）。
    pub current_process_id: u32,
    /// 需要跳过的本应用窗口句柄列表（例如所有 `Ghost` 幽灵窗与正在移动中的源副窗）。
    pub excluded_hwnds: Vec<isize>,
    /// 本应用显式登记的可接收目标窗口句柄集合；为空时按 `process_id == current_process_id` 判定。
    pub app_target_hwnds: Vec<isize>,
}

impl ZOrderProbeFilter {
    /// 以当前进程 ID 创建默认过滤器。
    #[must_use]
    pub fn for_current_process() -> Self {
        Self {
            current_process_id: std::process::id(),
            excluded_hwnds: Vec::new(),
            app_target_hwnds: Vec::new(),
        }
    }

    /// 追加一个需要跳过的窗口句柄（如幽灵窗或移动中源副窗）。
    #[must_use]
    pub fn with_excluded_hwnd(mut self, hwnd: isize) -> Self {
        if hwnd != 0 && !self.excluded_hwnds.contains(&hwnd) {
            self.excluded_hwnds.push(hwnd);
        }
        self
    }

    /// 批量设置需要跳过的窗口句柄列表。
    #[must_use]
    pub fn with_excluded_hwnds(mut self, hwnds: impl IntoIterator<Item = isize>) -> Self {
        for hwnd in hwnds {
            if hwnd != 0 && !self.excluded_hwnds.contains(&hwnd) {
                self.excluded_hwnds.push(hwnd);
            }
        }
        self
    }

    /// 批量设置本应用允许命中的目标窗口句柄列表。
    #[must_use]
    pub fn with_app_target_hwnds(mut self, hwnds: impl IntoIterator<Item = isize>) -> Self {
        for hwnd in hwnds {
            if hwnd != 0 && !self.app_target_hwnds.contains(&hwnd) {
                self.app_target_hwnds.push(hwnd);
            }
        }
        self
    }

    /// 判断给定句柄是否在排除名单内。
    #[must_use]
    pub fn is_excluded(&self, hwnd: isize) -> bool {
        self.excluded_hwnds.contains(&hwnd)
    }

    /// 判断窗口条目是否归属于本应用可接收目标窗。
    #[must_use]
    pub fn is_app_window(&self, entry: &TopLevelWindowEntry) -> bool {
        if !self.app_target_hwnds.is_empty() {
            return self.app_target_hwnds.contains(&entry.hwnd);
        }
        self.current_process_id != 0 && entry.process_id == self.current_process_id
    }
}

/// 按真实 OS Z 序探测屏幕坐标点后得到的顶层命中结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ZOrderHitTarget {
    /// 指针命中的最顶层有效实体窗为本应用目标窗口。
    AppWindow { hwnd: isize, rect: ScreenRect },
    /// 指针命中的最顶层有效实体窗为第三方外部窗口（位于本应用窗口上方，绝不穿透）。
    ExternalWindow {
        hwnd: isize,
        process_id: u32,
        rect: ScreenRect,
    },
    /// 指针下方不存在任何可见实体窗口（如桌面空白区）。
    None,
}

impl ZOrderHitTarget {
    /// 若命中了未被遮挡的本应用窗口，返回其原生句柄。
    #[must_use]
    pub const fn app_hwnd(&self) -> Option<isize> {
        match self {
            Self::AppWindow { hwnd, .. } => Some(*hwnd),
            Self::ExternalWindow { .. } | Self::None => None,
        }
    }

    /// 若命中了外部第三方窗口，返回其 `(hwnd, process_id)`。
    #[must_use]
    pub const fn external_window(&self) -> Option<(isize, u32)> {
        match self {
            Self::ExternalWindow {
                hwnd, process_id, ..
            } => Some((*hwnd, *process_id)),
            Self::AppWindow { .. } | Self::None => None,
        }
    }
}

/// 纯逻辑 Z 序命中解析：按从顶到底顺序遍历 `z_ordered_windows`，返回首个覆盖 `point` 的有效实体窗。
///
/// 规则：
/// 1. 跳过 `filter.excluded_hwnds` 中的本应用 `Ghost` 窗或移动中源副窗；
/// 2. 跳过不可见、最小化、`cloaked`、点击穿透或全透明分层窗；
/// 3. 首个命中的实体窗若属于第三方进程，立即返回 [`ZOrderHitTarget::ExternalWindow`]，绝不穿透继续向下探测。
#[must_use]
pub fn resolve_topmost_window_at_point(
    point: (i32, i32),
    z_ordered_windows: &[TopLevelWindowEntry],
    filter: &ZOrderProbeFilter,
) -> ZOrderHitTarget {
    for entry in z_ordered_windows {
        if filter.is_excluded(entry.hwnd) || !entry.is_hittable() {
            continue;
        }
        if !entry.contains_screen_point(point.0, point.1) {
            continue;
        }
        if filter.is_app_window(entry) {
            return ZOrderHitTarget::AppWindow {
                hwnd: entry.hwnd,
                rect: entry.rect,
            };
        }
        return ZOrderHitTarget::ExternalWindow {
            hwnd: entry.hwnd,
            process_id: entry.process_id,
            rect: entry.rect,
        };
    }
    ZOrderHitTarget::None
}

/// 按操作系统真实顶层可见窗口 Z 序探测屏幕坐标 `(screen_x, screen_y)` 处的最顶层实体窗。
///
/// - **Windows**：从 `GetTopWindow(None)` 起沿 `GetWindow(GW_HWNDNEXT)` 从顶到底扫描，
///   跳过 `filter.excluded_hwnds`、不可见/最小化/`DWMWA_CLOAKED`/透明穿透窗，命中首个实体窗即短路返回。
/// - **非 Windows**：安全降级返回 [`ZOrderHitTarget::None`]。
#[must_use]
pub fn probe_topmost_window_at_point(
    screen_x: i32,
    screen_y: i32,
    filter: &ZOrderProbeFilter,
) -> ZOrderHitTarget {
    #[cfg(windows)]
    {
        win32::probe_topmost_window_at_point(screen_x, screen_y, filter)
    }
    #[cfg(not(windows))]
    {
        let _ = (screen_x, screen_y, filter);
        ZOrderHitTarget::None
    }
}

/// 枚举操作系统当前从顶到底的顶层窗口 Z 序快照（最多扫描 [`MAX_Z_ORDER_SCAN`] 层）。
///
/// 非 Windows 平台返回空列表。
#[must_use]
pub fn enumerate_top_level_windows_z_order() -> Vec<TopLevelWindowEntry> {
    #[cfg(windows)]
    {
        win32::enumerate_top_level_windows_z_order()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(windows)]
mod win32 {
    use core::ffi::c_void;

    use ::windows::Win32::Foundation::{HWND, RECT};
    use ::windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use ::windows::Win32::UI::WindowsAndMessaging::{
        GetLayeredWindowAttributes, GetTopWindow, GetWindow, GetWindowLongW, GetWindowRect,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, GWL_EXSTYLE, GW_HWNDNEXT,
        LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA, WS_EX_LAYERED, WS_EX_TRANSPARENT,
    };

    use super::{
        TopLevelWindowEntry, ZOrderHitTarget, ZOrderProbeFilter, MAX_Z_ORDER_SCAN,
    };
    use crate::window::ScreenRect;

    /// 将 Win32 `HWND` 采集为 [`TopLevelWindowEntry`]。
    fn inspect_hwnd(hwnd: HWND) -> Option<TopLevelWindowEntry> {
        let raw = hwnd.0 as isize;
        if raw == 0 {
            return None;
        }
        // SAFETY: 仅查询只读 Win32 窗口属性，不修改目标窗口状态。
        unsafe {
            let visible = IsWindowVisible(hwnd).as_bool();
            let minimized = IsIconic(hwnd).as_bool();
            let mut cloaked_val: u32 = 0;
            let cloaked = DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&raw mut cloaked_val).cast::<c_void>(),
                core::mem::size_of::<u32>() as u32,
            )
            .is_ok()
                && cloaked_val != 0;

            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            let click_through = (ex_style & WS_EX_TRANSPARENT.0) != 0;
            let mut zero_alpha_layered = false;
            if (ex_style & WS_EX_LAYERED.0) != 0 {
                let mut alpha: u8 = 255;
                let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
                if GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), Some(&mut flags))
                    .is_ok()
                    && (flags.0 & LWA_ALPHA.0) != 0
                    && alpha == 0
                {
                    zero_alpha_layered = true;
                }
            }

            let mut rc = RECT::default();
            let rect = if GetWindowRect(hwnd, &mut rc).is_ok() {
                ScreenRect::new(
                    rc.left,
                    rc.top,
                    (rc.right - rc.left).max(0) as u32,
                    (rc.bottom - rc.top).max(0) as u32,
                )
            } else {
                ScreenRect::default()
            };

            let mut process_id: u32 = 0;
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut process_id));

            Some(TopLevelWindowEntry {
                hwnd: raw,
                process_id,
                rect,
                visible,
                minimized,
                cloaked,
                click_through,
                zero_alpha_layered,
            })
        }
    }

    pub(super) fn probe_topmost_window_at_point(
        screen_x: i32,
        screen_y: i32,
        filter: &ZOrderProbeFilter,
    ) -> ZOrderHitTarget {
        // SAFETY: 从桌面 Z 序最顶层窗口起步沿 `GW_HWNDNEXT` 向下遍历，并受最大步数上限保护。
        let Ok(mut current) = (unsafe { GetTopWindow(None) }) else {
            return ZOrderHitTarget::None;
        };

        for _ in 0..MAX_Z_ORDER_SCAN {
            if current.0.is_null() {
                break;
            }
            let raw = current.0 as isize;
            if !filter.is_excluded(raw) {
                if let Some(entry) = inspect_hwnd(current) {
                    if entry.is_hittable() && entry.contains_screen_point(screen_x, screen_y) {
                        if filter.is_app_window(&entry) {
                            return ZOrderHitTarget::AppWindow {
                                hwnd: entry.hwnd,
                                rect: entry.rect,
                            };
                        }
                        return ZOrderHitTarget::ExternalWindow {
                            hwnd: entry.hwnd,
                            process_id: entry.process_id,
                            rect: entry.rect,
                        };
                    }
                }
            }
            let Ok(next) = (unsafe { GetWindow(current, GW_HWNDNEXT) }) else {
                break;
            };
            if next == current {
                break;
            }
            current = next;
        }
        ZOrderHitTarget::None
    }

    pub(super) fn enumerate_top_level_windows_z_order() -> Vec<TopLevelWindowEntry> {
        let mut entries = Vec::new();
        // SAFETY: 从 Z 序顶部沿 `GW_HWNDNEXT` 向下只读枚举顶层窗口。
        let Ok(mut current) = (unsafe { GetTopWindow(None) }) else {
            return entries;
        };
        for _ in 0..MAX_Z_ORDER_SCAN {
            if current.0.is_null() {
                break;
            }
            if let Some(entry) = inspect_hwnd(current) {
                entries.push(entry);
            }
            let Ok(next) = (unsafe { GetWindow(current, GW_HWNDNEXT) }) else {
                break;
            };
            if next == current {
                break;
            }
            current = next;
        }
        entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_entry(hwnd: isize, pid: u32, rect: ScreenRect) -> TopLevelWindowEntry {
        TopLevelWindowEntry {
            hwnd,
            process_id: pid,
            rect,
            visible: true,
            minimized: false,
            cloaked: false,
            click_through: false,
            zero_alpha_layered: false,
        }
    }

    #[test]
    fn third_party_occluding_window_blocks_app_window_below() {
        let filter = ZOrderProbeFilter {
            current_process_id: 1000,
            excluded_hwnds: vec![10],
            app_target_hwnds: vec![20],
        };
        let z_order = vec![
            // 本应用 Ghost 窗在最顶层：应被跳过
            make_entry(10, 1000, ScreenRect::new(0, 0, 1920, 1080)),
            // 第三方遮挡窗位于本应用主窗上方：必须阻断穿透
            make_entry(99, 2000, ScreenRect::new(200, 200, 500, 400)),
            // 本应用主窗位于下方
            make_entry(20, 1000, ScreenRect::new(100, 100, 900, 700)),
        ];

        // 指针落在第三方遮挡窗区域内 -> 绝不穿透到下方 hwnd=20
        let hit_blocked = resolve_topmost_window_at_point((300, 300), &z_order, &filter);
        assert_eq!(
            hit_blocked,
            ZOrderHitTarget::ExternalWindow {
                hwnd: 99,
                process_id: 2000,
                rect: ScreenRect::new(200, 200, 500, 400),
            }
        );
        assert_eq!(hit_blocked.app_hwnd(), None);

        // 指针落在第三方遮挡窗之外、本应用主窗之内 -> 正常命中 hwnd=20
        let hit_exposed = resolve_topmost_window_at_point((150, 150), &z_order, &filter);
        assert_eq!(
            hit_exposed,
            ZOrderHitTarget::AppWindow {
                hwnd: 20,
                rect: ScreenRect::new(100, 100, 900, 700),
            }
        );
        assert_eq!(hit_exposed.app_hwnd(), Some(20));
    }

    #[test]
    fn skips_invisible_minimized_cloaked_transparent_and_excluded_windows() {
        let filter = ZOrderProbeFilter {
            current_process_id: 1000,
            excluded_hwnds: vec![101, 102],
            app_target_hwnds: Vec::new(),
        };

        let mut hidden = make_entry(1, 2000, ScreenRect::new(0, 0, 1000, 1000));
        hidden.visible = false;

        let mut minimized = make_entry(2, 2000, ScreenRect::new(0, 0, 1000, 1000));
        minimized.minimized = true;

        let mut cloaked = make_entry(3, 2000, ScreenRect::new(0, 0, 1000, 1000));
        cloaked.cloaked = true;

        let mut click_through = make_entry(4, 2000, ScreenRect::new(0, 0, 1000, 1000));
        click_through.click_through = true;

        let mut zero_alpha = make_entry(5, 2000, ScreenRect::new(0, 0, 1000, 1000));
        zero_alpha.zero_alpha_layered = true;

        let ghost = make_entry(101, 1000, ScreenRect::new(0, 0, 1000, 1000));
        let dragging_aux = make_entry(102, 1000, ScreenRect::new(0, 0, 1000, 1000));
        let real_app = make_entry(200, 1000, ScreenRect::new(50, 50, 800, 600));

        let z_order = vec![
            hidden,
            minimized,
            cloaked,
            click_through,
            zero_alpha,
            ghost,
            dragging_aux,
            real_app,
        ];

        let hit = resolve_topmost_window_at_point((120, 120), &z_order, &filter);
        assert_eq!(
            hit,
            ZOrderHitTarget::AppWindow {
                hwnd: 200,
                rect: ScreenRect::new(50, 50, 800, 600),
            }
        );
    }

    #[test]
    fn negative_monitor_coordinates_and_half_open_bounds_are_exact() {
        let filter = ZOrderProbeFilter {
            current_process_id: 42,
            excluded_hwnds: Vec::new(),
            app_target_hwnds: Vec::new(),
        };
        let z_order = vec![make_entry(7, 42, ScreenRect::new(-1920, -200, 800, 600))];

        // 左上角闭合边界命中
        assert_eq!(
            resolve_topmost_window_at_point((-1920, -200), &z_order, &filter).app_hwnd(),
            Some(7)
        );
        // 右下角开区间边界不命中
        assert_eq!(
            resolve_topmost_window_at_point((-1120, -200), &z_order, &filter),
            ZOrderHitTarget::None
        );
        assert_eq!(
            resolve_topmost_window_at_point((-1920, 400), &z_order, &filter),
            ZOrderHitTarget::None
        );
        // 内部点命中
        assert_eq!(
            resolve_topmost_window_at_point((-1121, 399), &z_order, &filter).app_hwnd(),
            Some(7)
        );
    }
}
