//! 平台层。
//!
//! 所有与 Windows 帧呈现相关的平台逻辑均集中于此：
//!
//! * **实时缩放。** 拖拽窗口边缘会产生大量尺寸消息。交换链**立即**跟随
//!   窗口尺寸：每次上报的新尺寸都会被立即提交，从而按新分辨率绘制帧，
//!   合成器无需拉伸上一帧。对于偏好减少重建次数的宿主，仍保留了延迟模式。
//!   参见 [`resize::ResizeTracker`]。
//! * **无撕裂、最低延迟呈现。** `VK_EXT_swapchain_maintenance1` 提供
//!   `FIFO_LATEST_READY`，而 `VK_KHR_present_wait` 允许 CPU 阻塞直至图像
//!   真正扫描输出，从而将输入到光子延迟控制在单帧之内。
//!   参见 [`pacing::PresentWaitPolicy`]。
//! * **实测延迟。** [`latency::LatencyTracker`] 对输入与呈现打时间戳，
//!   以实测验证 8.3 ms 红线而非凭空假设。
//!
//! 本 crate 拆分为**策略层**（纯逻辑，完整单元测试）与**原生 Win32 后端层**，
//! 从而使核心行为可在无显示器的机器上完成测试。

#![forbid(unsafe_op_in_unsafe_fn)]

pub mod a11y_bridge;
pub mod a11y_linux;
pub mod a11y_platform;
pub mod a11y_win32;
pub mod backend;
pub mod clipboard;
pub mod custom_cursor;
pub mod dialogs;
pub mod drag_bridge;
pub mod floating;
pub mod global_input;
pub mod latency;
pub mod linux_backend;
#[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
pub mod linux_dbus;
pub mod linux_dnd;
pub mod native_window;
pub mod ole_drag;
pub mod overlay_host;
pub mod pacing;
pub mod popup_host;
pub mod portal_logic;
pub mod reduced_motion;
pub mod resize;
pub mod screen_capture;
pub mod system_accent;
pub mod telemetry;
pub mod tray;
#[cfg(windows)]
pub mod uia_win32;
pub mod virtual_dnd;
#[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
pub mod wayland_backend;
pub mod wayland_logic;
pub mod win32_frame;
pub mod win32_window;
pub mod window;
pub mod windows;
pub mod windows_build;
#[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
pub mod x11_backend;
pub mod z_order;

pub use a11y_bridge::{action_request, A11yBridge, A11yRequest, A11yTransport};
pub use a11y_linux::{A11yWindowBounds, LinuxA11y};
pub use a11y_platform::PlatformA11y;
pub use a11y_win32::Win32A11y;
pub use backend::{
    apply_floating_live_sync, should_suppress_mouse_leave, should_swallow_sys_command,
    should_swallow_sys_key_up, Flow, PlatformApp, PlatformWindow,
};
pub use clipboard::{
    decode_gnome_copied_files, encode_gnome_copied_files, is_headless_clipboard_loopback_enabled,
    set_headless_clipboard_loopback, ClipboardError, ClipboardFileDropEffect, ClipboardProvider,
    MemoryClipboard, SystemClipboard, GNOME_COPIED_FILES_MIME, MAX_CLIPBOARD_BYTES,
};
pub use custom_cursor::{
    is_custom_cursor_pinned, lookup_custom_cursor_bitmap, pin_custom_cursor,
    rasterize_rotated_cursor_bitmap, register_custom_cursor, register_pinned_custom_cursor,
    unpin_custom_cursor, unregister_custom_cursor, CustomCursorBitmap, CustomCursorRegistry,
    QuantizedRotatedCursorCache, DEFAULT_ROTATED_CURSOR_LOGICAL_SIZE, MAX_CUSTOM_CURSORS,
    MAX_CUSTOM_CURSOR_SIZE, ROTATED_CURSOR_ANGLE_BUCKETS,
};
pub use dialogs::{
    open_file, open_file_async, open_files, open_files_async, pick_folder, pick_folder_async,
    pick_folders, pick_folders_async, save_file, save_file_async, set_mock_dialog_path,
    set_mock_dialog_paths, show_native_crash_dialog, FileDialogConfig,
};
pub use drag_bridge::{
    classify_external_drag_feedback, current_process_elevation, current_process_integrity,
    decode_cf_unicodetext, decode_uniform_resource_locator_w, encode_cf_unicodetext,
    encode_uniform_resource_locator_w, evaluate_drag_interrupt, extract_url_with_text_fallback,
    looks_like_url, probe_external_drag_feedback, sample_elevated_drag_hover,
    select_inbound_drop_strategy, ElevatedDropHoverPoller, ElevatedHoverPollGate,
    ElevatedHoverSample, ElevatedHoverTransition, ExternalDragFeedback, ExternalDropRejectReason,
    InProcessDragDropResult, InProcessDragRoute, InProcessFileDragSession, InboundDropStrategy,
    NativePlatformDragProbe, PlatformDragCategory, PlatformDragInterrupt,
    PlatformDragInterruptAction, PlatformDragPayload, PlatformDragProbe, PlatformImagePayload,
    PlatformVirtualFileDescriptor, ProcessElevationLevel, ProcessIntegrityLevel,
    VirtualExternalDropEvent, VirtualExternalTarget, VirtualPlatformDnD,
    CFSTR_FILECONTENTS_FORMAT_NAME, CFSTR_FILEDESCRIPTORW_FORMAT_NAME, CF_DIBV5_FORMAT,
    CF_HDROP_FORMAT, CF_UNICODETEXT_FORMAT, ELEVATED_HOVER_POLL_INTERVAL,
    EXTERNAL_DRAG_PROBE_INTERVAL, PNG_CLIPBOARD_FORMAT_NAME,
    UNIFORM_RESOURCE_LOCATOR_W_FORMAT_NAME, VIRTUAL_EXTERNAL_OCCLUDER_HWND,
    VIRTUAL_EXTERNAL_OCCLUDER_PID, WM_COPYGLOBALDATA,
};
pub use floating::{
    all_monitors, clamp_rect_to_work_area, enumerate_monitors, monitor_for_logical_point,
    monitor_for_logical_point_in, monitor_for_physical_point, monitor_for_physical_point_in,
    place_anchor_rect_avoid, place_cursor_monitor_avoid, resolve_floating_placement,
    restore_from_relative_anchor, solve_edge_snap, win32_click_through_ex_style,
    work_area_for_point, EdgeSnapResult, FloatingLiveSync, FloatingPlacementStrategy,
    FloatingWindowCapabilities, FloatingWindowPolicy, FullscreenStateMachine, MonitorBounds,
    MonitorWorkArea, RelativeMonitorAnchor, SnapEdge, Win32FullscreenRestore,
    Win32FullscreenSnapshot, Win32FullscreenTransition, WindowRole, WIN32_WS_EX_LAYERED,
    WIN32_WS_EX_NOACTIVATE, WIN32_WS_EX_TOOLWINDOW, WIN32_WS_EX_TOPMOST, WIN32_WS_EX_TRANSPARENT,
};
pub use global_input::{
    is_key_physical_down, logical_to_physical_cursor_pos, monitor_local_logical_to_physical,
    set_cursor_pos_logical, set_cursor_pos_physical, GlobalPointerTracker, KeyHoldWatchdog,
    KeyHoldWatchdogHandle, KeyReleaseReason, PhysicalKey, PointerDelta, PointerWrapFilter,
    RawPointerSample, DEFAULT_KEY_HOLD_WATCHDOG_INTERVAL, DEFAULT_MAX_STALE_PACKETS,
    DEFAULT_WRAP_TOLERANCE_PX, WIN32_LLMHF_INJECTED,
};
pub use latency::{LatencyTracker, BUDGET as LATENCY_BUDGET};
pub use linux_backend::{
    active_linux_backend, parse_linux_backend_env, place_x11_popup_in_work_area,
    select_linux_backend_order, set_active_linux_backend, LinuxBackendKind, LinuxBackendPreference,
    LinuxDisplayEnv,
};
pub use linux_dnd::{
    decode_uri_list, dispatch_linux_outbound_file_drag, encode_uri_list,
    register_linux_outbound_drag, LinuxOutboundDragBackend, TabTearDragState, TabTearDropOutcome,
    TabTearPayload, UNBOUND_TAB_TEAR_MIME, URI_LIST_MIME,
};
pub use native_window::NativeWindow;
pub use ole_drag::{
    begin_outbound_drag, begin_outbound_file_drag, build_cf_hdrop_payload,
    evaluate_ole_continue_drag, init_com_low_mandatory_security, parse_cf_hdrop_payload,
    ComSecurityInitStatus, OleContinueAction, OutboundDragRequest, OutboundFileDragOutcome,
    OutboundFileDragRequest, COM_LOW_MANDATORY_LABEL_SDDL,
};
pub use pacing::{
    renderer_present_config, FramePacer, PresentSync, PresentWaitPolicy, RenderThrottlePolicy,
    RenderThrottleState, IDLE_FPS_LIMIT, MIN_FPS_LIMIT,
};
pub use popup_host::{
    clamp_popup_to_work_area, PopupHostEntry, PopupHostRegistry, PopupSyncAction, PopupWindowConfig,
};
pub use portal_logic::{
    convert_dialog_filters, decode_file_uri, parse_portal_accent_color, parse_portal_color_scheme,
    percent_decode_bytes, LinuxAppearanceSnapshot, PortalColorScheme, PortalFileFilter,
};
pub use reduced_motion::{
    parse_gnome_enable_animations, parse_reduced_motion_env, prefers_reduced_motion,
};
pub use resize::{Extent, ResizeAction, ResizeTracker};
pub use screen_capture::{
    capture_screen_region, clamp_to_screen, normalize_x11_bgrx_to_bgra, screen_rect_uv,
    CaptureError, CapturedScreen,
};
pub use system_accent::{
    decode_abgr_accent, decode_argb_colorization, read_system_accent_color, system_accent_color,
    DEFAULT_SYSTEM_ACCENT_SRGB,
};
pub use telemetry::{
    parse_proc_meminfo, parse_proc_status_vm_rss, query_host_memory_telemetry, HostMemoryTelemetry,
};
pub use tray::{
    decide_menu_dispatch, default_tray_backend, notification_urgency, resolve_activation_event,
    resolve_menu_presentation_policy, rgba_to_argb32_be, select_active_menu, select_best_frame,
    set_taskbar_progress, MockTrayBackend, MockTrayNotification, MockTraySnapshot, NoopTrayBackend,
    RescueCallback, TaskbarProgressState, TrayActivationPolicy, TrayBackend, TrayConfig,
    TrayCustomMenuRequest, TrayEvent, TrayHandle, TrayHeartbeatState, TrayIconSource, TrayId,
    TrayMenuAnchor, TrayMenuClaimState, TrayMenuClaimTracker, TrayMenuDiff, TrayMenuDispatchKind,
    TrayMenuIcon, TrayMenuId, TrayMenuModel, TrayMenuNode, TrayMenuPresentationPolicy,
    TrayMenuRequestId, TrayMenuTracker, TrayNotificationSeverity, TrayRgbaFrame, TrayStatus,
    TrayThemeMode, TrayWaker, DEFAULT_CUSTOM_MENU_TIMEOUT_MS, DEFAULT_HEARTBEAT_TIMEOUT_MS,
};
pub use unbound_input::{
    quantize_cursor_angle_5deg, quantize_cursor_dpr, CustomCursorId, RotatedCursorKind,
};
pub use wayland_logic::{
    compute_wayland_ime_cursor_rect, compute_wayland_popup_placement, csd_resize_direction_at,
    cursor_for_resize_direction, primary_output_metrics, set_primary_output_metrics,
    translate_evdev_key, wayland_cursor_name, KeyRepeatState, PrimaryOutputMetrics,
    WaylandFrameThrottle, WaylandImeCursorRect, WaylandImeProtocolAction, WaylandImeState,
    WaylandPopupPlacement,
};
pub use win32_frame::{
    accent_policy_export_available, apply_borderless_dwm, apply_borderless_dwm_with_config,
    backdrop_dwm_frame_margins, backdrop_dwm_frame_margins_with_shadow, clear_window_accent_tint,
    evaluate_frame_nchittest, install_custom_frame, probe_immersive_backdrop,
    resolve_borderless_dwm_margins, set_window_accent_tint, set_window_backdrop,
    set_window_corner_preference, set_window_dark_mode, set_window_icon, system_prefers_dark_mode,
    BorderlessDwmConfig, FrameHitMetrics, FrameHitResult, WindowBackdropMaterial,
};
pub use win32_window::{
    CursorIcon, PhysicalPosition, PhysicalSize, ResizeDirection, Window, WindowId as NativeWindowId,
};
pub use window::{
    apply, enumerate_monitor_work_areas, resolve_window_placement, ButtonState, DisplayWorkArea,
    GhostPurpose, ImeEvent, ImeState, Modifiers, MouseButton, PlatformError, PlatformEvent,
    PlatformKey, PlatformState, ScreenRect, SurfaceAlpha, WindowConfig, WindowCornerPreference,
    WindowIcon, WindowIconFrame, WindowLaunchToken, WindowPlacement, WindowPosition,
};
pub use windows::{WindowId, WindowRegistry, WindowSlot};
pub use windows_build::windows_build;
pub use z_order::{
    enumerate_top_level_windows_z_order, probe_topmost_window_at_point,
    resolve_topmost_window_at_point, TopLevelWindowEntry, ZOrderHitTarget, ZOrderProbeFilter,
    MAX_Z_ORDER_SCAN,
};

pub use overlay_host::{
    is_rect_fully_covered, place_popup_in_work_area, probe_hwnd_occluded, rects_cover,
    should_use_popup_host, FileDragDropBridge, FileDragEffect, HitTestPassThroughPolicy,
    MultiWindowHostPool, OcclusionMonitor, OverlayHitDisposition, OverlayWindowSpec,
    ScreenSleepInhibitor, TargetWindowFollower, DEFAULT_OCCLUSION_POLL_INTERVAL,
    MAX_OCCLUSION_Z_ORDER_LAYERS,
};
