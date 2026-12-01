//! 托管系统托盘与零窗后台常驻 L2 无头集成测试：
//! 验证 `MockTrayBackend` + `CountingWaker` 注入、声明式菜单提交、事件唤醒与
//! `AppEvent::Tray` 派发、主题同步、心跳上报、`WindowClosePolicy`（`HideToTray` /
//! `Custom` / `ExitOnLastWindow`）零窗 0 FPS 休眠与唤醒恢复、无托盘防僵尸退出、
//! 以及主线程停滞下的零锁急救回调全链路。

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

use unbound_app::prelude::{
    decide_window_close, should_exit_windowless, AppContext, AppEvent, AppRuntime, AppWaker,
    Application, CloseAction, DirtyFlags, EventOutcome, MockTrayBackend, MultiWindowCoordinator,
    RenderThrottleState, ThemeKind, TrayActivationPolicy, TrayConfig, TrayEvent, TrayIconSource,
    TrayId, TrayMenuId, TrayMenuModel, TrayMenuNode, TrayNotificationSeverity, TrayStatus,
    TrayThemeMode, Vec2, ViewBuilder, WindowClosePolicy, WindowConfig, WindowId, WindowedRunner,
};
use unbound_platform::{Extent, PlatformState, PresentWaitPolicy};

#[derive(Debug)]
struct CountingWaker(Arc<AtomicUsize>);

impl AppWaker for CountingWaker {
    fn wake(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[derive(Default)]
struct TrayTestState {
    tray_id: Option<TrayId>,
    received_events: Vec<TrayEvent>,
    auto_sync_enabled: bool,
}

struct TrayTestApp;

impl Application for TrayTestApp {
    type State = TrayTestState;

    fn init(&mut self, ctx: &mut AppContext) -> Self::State {
        let initial_menu = TrayMenuModel::new(vec![
            TrayMenuNode::action(1, "Show Window").with_shortcut_hint("Ctrl+Shift+S"),
            TrayMenuNode::check_item(2, "Auto Sync", true),
            TrayMenuNode::separator(),
            TrayMenuNode::action(99, "Quit"),
        ]);
        let rescue_menu = TrayMenuModel::new(vec![TrayMenuNode::action(900, "Force Quit")]);
        let config = TrayConfig::new("Unbound Headless Tray")
            .with_icon(TrayIconSource::app_default())
            .with_status(TrayStatus::Active)
            .with_activation_policy(TrayActivationPolicy::LeftActivateRightMenu)
            .with_menu(initial_menu)
            .with_rescue_menu(rescue_menu);
        let tray_id = ctx.mount_tray(config).ok();
        TrayTestState {
            tray_id,
            received_events: Vec::new(),
            auto_sync_enabled: true,
        }
    }

    fn reduce(
        &mut self,
        state: &mut Self::State,
        event: AppEvent,
        ctx: &mut AppContext,
    ) -> EventOutcome {
        match event {
            AppEvent::Tray(tray_event) => {
                state.received_events.push(tray_event);
                if let TrayEvent::MenuCommand { id, menu_id } = tray_event {
                    if menu_id == TrayMenuId(2) {
                        state.auto_sync_enabled = !state.auto_sync_enabled;
                        let updated_menu = TrayMenuModel::new(vec![
                            TrayMenuNode::action(1, "Show Window")
                                .with_shortcut_hint("Ctrl+Shift+S"),
                            TrayMenuNode::check_item(2, "Auto Sync", state.auto_sync_enabled),
                            TrayMenuNode::separator(),
                            TrayMenuNode::action(99, "Quit"),
                        ]);
                        let _ = ctx.tray_set_menu(id, updated_menu);
                    }
                }
                EventOutcome::new(DirtyFlags::PAINT)
            }
            _ => EventOutcome::new(DirtyFlags::NONE),
        }
    }

    fn view(&mut self, _state: &Self::State, _ui: &mut ViewBuilder<'_>) {}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CustomCloseMode {
    Cancel,
    HideToTray,
    ExplicitExit,
}

struct ResidencyTestState {
    tray_id: Option<TrayId>,
    close_requests: usize,
    received_tray_events: Vec<TrayEvent>,
    custom_mode: CustomCloseMode,
}

struct ResidencyTestApp {
    policy: WindowClosePolicy,
    mount_in_init: bool,
    custom_mode: CustomCloseMode,
}

impl ResidencyTestApp {
    fn new(policy: WindowClosePolicy, mount_in_init: bool, custom_mode: CustomCloseMode) -> Self {
        Self {
            policy,
            mount_in_init,
            custom_mode,
        }
    }
}

impl Application for ResidencyTestApp {
    type State = ResidencyTestState;

    fn init(&mut self, ctx: &mut AppContext) -> Self::State {
        ctx.set_window_close_policy(self.policy);
        let tray_id = if self.mount_in_init {
            let menu = TrayMenuModel::new(vec![
                TrayMenuNode::action(1, "Show Window"),
                TrayMenuNode::action(99, "Quit"),
            ]);
            let rescue_menu = TrayMenuModel::new(vec![TrayMenuNode::action(900, "Force Quit")]);
            let config = TrayConfig::new("Unbound Residency Tray")
                .with_icon(TrayIconSource::app_default())
                .with_status(TrayStatus::Active)
                .with_menu(menu)
                .with_rescue_menu(rescue_menu);
            ctx.mount_tray(config).ok()
        } else {
            None
        };
        ResidencyTestState {
            tray_id,
            close_requests: 0,
            received_tray_events: Vec::new(),
            custom_mode: self.custom_mode,
        }
    }

    fn reduce(
        &mut self,
        state: &mut Self::State,
        event: AppEvent,
        ctx: &mut AppContext,
    ) -> EventOutcome {
        match event {
            AppEvent::CloseRequested => {
                state.close_requests += 1;
                match state.custom_mode {
                    CustomCloseMode::Cancel => {}
                    CustomCloseMode::HideToTray => {
                        ctx.set_window_visible(false);
                    }
                    CustomCloseMode::ExplicitExit => {
                        ctx.close_window(ctx.window_id());
                    }
                }
                EventOutcome::new(DirtyFlags::PAINT)
            }
            AppEvent::Tray(tray_event) => {
                state.received_tray_events.push(tray_event);
                if let TrayEvent::MenuCommand { menu_id, .. } = tray_event {
                    if menu_id == TrayMenuId(1) {
                        ctx.set_window_visible(true);
                        ctx.activate_window_foreground();
                    } else if menu_id == TrayMenuId(99) {
                        ctx.close_window(ctx.window_id());
                    }
                }
                EventOutcome::new(DirtyFlags::PAINT)
            }
            AppEvent::Custom { id: 10, .. } => {
                state.custom_mode = CustomCloseMode::Cancel;
                EventOutcome::new(DirtyFlags::NONE)
            }
            AppEvent::Custom { id: 11, .. } => {
                state.custom_mode = CustomCloseMode::HideToTray;
                EventOutcome::new(DirtyFlags::NONE)
            }
            AppEvent::Custom { id: 12, .. } => {
                state.custom_mode = CustomCloseMode::ExplicitExit;
                EventOutcome::new(DirtyFlags::NONE)
            }
            _ => EventOutcome::new(DirtyFlags::NONE),
        }
    }

    fn view(&mut self, _state: &Self::State, _ui: &mut ViewBuilder<'_>) {}
}

#[test]
fn managed_tray_end_to_end_waker_events_theme_and_raii_drop() {
    let backend = MockTrayBackend::new();
    let wakes = Arc::new(AtomicUsize::new(0));

    let mut runtime = AppRuntime::with_tray_backend(
        TrayTestApp,
        Vec2::new(640.0, 480.0),
        Arc::new(backend.clone()),
    );
    runtime.set_waker(Arc::new(CountingWaker(Arc::clone(&wakes))));

    let tray_id = runtime.state().tray_id.expect("tray mounted in init");
    assert!(runtime.has_live_tray());
    assert_eq!(backend.live_ids(), vec![tray_id]);

    let initial_snap = backend.snapshot(tray_id).expect("initial snapshot");
    assert_eq!(initial_snap.tooltip, "Unbound Headless Tray");
    assert_eq!(initial_snap.menu_revision, 1);

    // 注册同步急救回调：命中时在后台直接执行，不唤醒主循环也不产生 AppEvent::Tray。
    let rescue_hits = Arc::new(AtomicUsize::new(0));
    let rescue_hits_clone = Arc::clone(&rescue_hits);
    assert!(runtime
        .context()
        .tray_register_rescue_callback(tray_id, TrayMenuId(900), move || {
            rescue_hits_clone.fetch_add(1, Ordering::SeqCst);
        }));
    assert!(backend.simulate_menu_command(tray_id, TrayMenuId(900)));
    assert_eq!(rescue_hits.load(Ordering::SeqCst), 1);
    assert_eq!(wakes.load(Ordering::SeqCst), 0);

    // 模拟左键激活与勾选菜单项点击：触发 waker 唤醒并通过 drain_tray_events 派发 AppEvent::Tray。
    let activated = backend.simulate_activate(tray_id);
    assert_eq!(activated, Some(TrayEvent::Activated { id: tray_id }));
    assert!(!backend.simulate_menu_command(tray_id, TrayMenuId(2)));
    assert_eq!(wakes.load(Ordering::SeqCst), 2);
    assert_eq!(backend.wake_count(), 2);

    let dirty = runtime.drain_tray_events();
    assert_ne!(dirty, DirtyFlags::NONE);
    assert_eq!(
        runtime.state().received_events,
        vec![
            TrayEvent::Activated { id: tray_id },
            TrayEvent::MenuCommand {
                id: tray_id,
                menu_id: TrayMenuId(2),
            },
        ]
    );
    assert!(!runtime.state().auto_sync_enabled);
    let after_menu_snap = backend.snapshot(tray_id).expect("after menu update");
    assert_eq!(after_menu_snap.menu_revision, 2);

    // 主题切换自动同步至存活托盘实例。
    let _ = runtime.set_theme(ThemeKind::Light);
    assert_eq!(
        backend.snapshot(tray_id).expect("light snap").theme,
        TrayThemeMode::Light
    );
    let _ = runtime.set_theme(ThemeKind::Dark);
    assert_eq!(
        backend.snapshot(tray_id).expect("dark snap").theme,
        TrayThemeMode::Dark
    );

    // 帧推进自动上报心跳并支持发送托盘通知。
    let _ = runtime.frame(0.016);
    assert!(backend.snapshot(tray_id).expect("hb snap").heartbeat_count >= 1);
    assert!(runtime.context().tray_show_notification(
        tray_id,
        "Sync Ready",
        "All items synced",
        TrayNotificationSeverity::Info,
    ));
    assert_eq!(backend.notifications().len(), 1);

    // 面板重启重挂事件同样经由 waker 唤醒并派发。
    assert_eq!(backend.simulate_reattach_all(), vec![tray_id]);
    assert_eq!(wakes.load(Ordering::SeqCst), 3);
    let _ = runtime.drain_tray_events();
    assert_eq!(
        runtime.state().received_events.last(),
        Some(&TrayEvent::Reattached { id: tray_id })
    );

    // 运行时销毁时通过 RAII Drop 自动注销全部存活托盘实例。
    drop(runtime);
    assert!(backend.live_ids().is_empty());
    assert!(backend.snapshot(tray_id).is_none());
}

#[test]
fn set_tray_backend_preserves_waker_and_unmount_cleans_up_instance() {
    let backend = MockTrayBackend::new();
    let wakes = Arc::new(AtomicUsize::new(0));

    let mut runtime = AppRuntime::new(TrayTestApp, Vec2::new(320.0, 240.0));
    runtime.set_waker(Arc::new(CountingWaker(Arc::clone(&wakes))));
    runtime.set_tray_backend(Arc::new(backend.clone()));

    let tray_id = runtime
        .context_mut()
        .mount_tray(TrayConfig::new("Swapped Backend"))
        .expect("mounted on swapped backend");
    assert!(runtime.has_live_tray());
    assert_eq!(backend.live_ids(), vec![tray_id]);

    backend.inject_event(TrayEvent::SecondaryActivated { id: tray_id });
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
    let _ = runtime.drain_tray_events();
    assert_eq!(
        runtime.state().received_events,
        vec![TrayEvent::SecondaryActivated { id: tray_id }]
    );

    assert!(runtime.context_mut().unmount_tray(tray_id));
    assert!(!runtime.has_live_tray());
    assert!(backend.live_ids().is_empty());
}

#[test]
fn hide_to_tray_enters_zero_fps_sleep_and_wakes_on_tray_activate() {
    let backend = MockTrayBackend::new();
    let wakes = Arc::new(AtomicUsize::new(0));
    let config = WindowConfig::default().with_title("HideToTray Runner");

    let mut runner = WindowedRunner::with_tray_backend(
        ResidencyTestApp::new(WindowClosePolicy::HideToTray, true, CustomCloseMode::Cancel),
        &config,
        Arc::new(backend.clone()),
    );
    runner
        .runtime_mut()
        .set_waker(Arc::new(CountingWaker(Arc::clone(&wakes))));
    let mut state = PlatformState::new(
        &config,
        Extent::new(800, 600),
        PresentWaitPolicy::from_extensions(&[]),
    );

    let tray_id = runner
        .runtime()
        .state()
        .tray_id
        .expect("tray mounted in init");
    assert_eq!(
        runner.runtime().window_close_policy(),
        WindowClosePolicy::HideToTray
    );
    assert!(runner.residency().is_visible());
    assert!(!state.pacer.is_suspended());
    assert!(!runner.should_skip_frame_for_throttle(&state));

    // 点击关闭按钮：存在存活托盘时自动隐藏进入 0 FPS 休眠，不退出进程。
    assert!(!runner.handle_close_requested_headless(&mut state));
    assert!(!runner.residency().is_visible());
    assert!(runner.residency().is_hidden_to_tray());
    assert!(state.pacer.is_suspended());
    assert_eq!(
        state.pacer.throttle_state(Instant::now()),
        RenderThrottleState::Suspended
    );
    assert!(runner.should_skip_frame_for_throttle(&state));

    // 注入托盘 Activated 事件：先触发 waker 唤醒休眠事件循环，再恢复可见并解除 0 FPS 休眠。
    assert_eq!(
        backend.simulate_activate(tray_id),
        Some(TrayEvent::Activated { id: tray_id })
    );
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
    assert!(!runner.step_tray_residency_headless(&mut state));
    assert!(runner.residency().is_visible());
    assert!(!runner.residency().is_hidden_to_tray());
    assert!(!state.pacer.is_suspended());
    assert!(!runner.should_skip_frame_for_throttle(&state));
    assert_eq!(
        runner.runtime().state().received_tray_events,
        vec![TrayEvent::Activated { id: tray_id }]
    );

    // 若无任何存活托盘，`HideToTray` 关闭请求应直接安全退出，避免僵尸进程。
    assert!(runner.runtime_mut().context_mut().unmount_tray(tray_id));
    assert!(!runner.runtime().has_live_tray());
    assert!(runner.handle_close_requested_headless(&mut state));
}

#[test]
fn custom_close_policy_dispatches_to_app_for_cancel_hide_or_exit() {
    let backend = MockTrayBackend::new();
    let wakes = Arc::new(AtomicUsize::new(0));
    let config = WindowConfig::default().with_title("Custom Close Runner");

    let mut runner = WindowedRunner::with_tray_backend(
        ResidencyTestApp::new(WindowClosePolicy::Custom, true, CustomCloseMode::Cancel),
        &config,
        Arc::new(backend.clone()),
    );
    runner
        .runtime_mut()
        .set_waker(Arc::new(CountingWaker(Arc::clone(&wakes))));
    let mut state = PlatformState::new(
        &config,
        Extent::new(800, 600),
        PresentWaitPolicy::from_extensions(&[]),
    );
    let tray_id = runner
        .runtime()
        .state()
        .tray_id
        .expect("tray mounted in init");

    // 1. 取消关闭：派发 AppEvent::CloseRequested，宿主保持窗口可见且不休眠。
    assert!(!runner.handle_close_requested_headless(&mut state));
    assert_eq!(runner.runtime().state().close_requests, 1);
    assert!(runner.residency().is_visible());
    assert!(!state.pacer.is_suspended());

    // 2. 宿主决定隐藏到托盘：下发 SetVisible(false) 进入 0 FPS 休眠。
    let _ = runner.runtime_mut().dispatch(AppEvent::Custom {
        id: 11,
        payload: String::new(),
    });
    assert!(!runner.handle_close_requested_headless(&mut state));
    assert_eq!(runner.runtime().state().close_requests, 2);
    assert!(!runner.residency().is_visible());
    assert!(state.pacer.is_suspended());

    // 宿主通过托盘菜单项 "Show Window"（id = 1）显式恢复显示。
    assert!(!backend.simulate_menu_command(tray_id, TrayMenuId(1)));
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
    assert!(!runner.step_tray_residency_headless(&mut state));
    assert!(runner.residency().is_visible());
    assert!(!state.pacer.is_suspended());

    // 3. 宿主决定显式退出：下发 CloseWindow 命令后运行器返回退出。
    let _ = runner.runtime_mut().dispatch(AppEvent::Custom {
        id: 12,
        payload: String::new(),
    });
    assert!(runner.handle_close_requested_headless(&mut state));
    assert_eq!(runner.runtime().state().close_requests, 3);
}

#[test]
fn windowless_exits_cleanly_when_all_trays_unmounted_single_and_multi_window() {
    // 校验纯逻辑决策函数与僵尸防线契约。
    assert_eq!(
        decide_window_close(WindowClosePolicy::ExitOnLastWindow, 1, true),
        CloseAction::DispatchToApp
    );
    assert_eq!(
        decide_window_close(WindowClosePolicy::HideToTray, 2, true),
        CloseAction::DispatchToApp
    );
    assert_eq!(
        decide_window_close(WindowClosePolicy::HideToTray, 1, true),
        CloseAction::HideToTray
    );
    assert_eq!(
        decide_window_close(WindowClosePolicy::HideToTray, 1, false),
        CloseAction::Exit
    );
    assert!(should_exit_windowless(0, false));
    assert!(!should_exit_windowless(0, true));
    assert!(!should_exit_windowless(1, false));

    // 单窗场景：隐藏到托盘期间存活，销毁最后一个托盘后干净退出。
    let single_backend = MockTrayBackend::new();
    let config = WindowConfig::default().with_title("Single Zombie Guard");
    let mut runner = WindowedRunner::with_tray_backend(
        ResidencyTestApp::new(WindowClosePolicy::HideToTray, true, CustomCloseMode::Cancel),
        &config,
        Arc::new(single_backend),
    );
    let mut state = PlatformState::new(
        &config,
        Extent::new(640, 480),
        PresentWaitPolicy::from_extensions(&[]),
    );
    let tray_id = runner
        .runtime()
        .state()
        .tray_id
        .expect("single tray mounted");

    assert!(!runner.handle_close_requested_headless(&mut state));
    assert!(!runner.residency().is_visible());
    assert!(state.pacer.is_suspended());
    assert!(!runner.step_tray_residency_headless(&mut state));

    assert!(runner.runtime_mut().context_mut().unmount_tray(tray_id));
    assert!(runner.step_tray_residency_headless(&mut state));

    // 多窗场景：关闭最后一个可见主窗隐藏休眠；托盘唤醒恢复；再次隐藏后销毁全部托盘干净退出。
    let multi_backend = MockTrayBackend::new();
    let main_cfg = WindowConfig::default().with_title("Multi Main");
    let aux_cfg = WindowConfig::default().with_title("Multi Aux");
    let mut coord =
        MultiWindowCoordinator::new(main_cfg.clone(), |_: WindowId, _: &WindowConfig| {
            ResidencyTestApp::new(
                WindowClosePolicy::HideToTray,
                false,
                CustomCloseMode::ExplicitExit,
            )
        });
    let main_id = WindowId(1);
    let aux_id = WindowId(2);
    coord.register_headless_window(main_id, main_cfg);
    coord.register_headless_window(aux_id, aux_cfg);

    let main_tray_id = {
        let main_ctx = coord.registry_mut().get_mut(main_id).expect("main window");
        main_ctx
            .runtime
            .set_tray_backend(Arc::new(multi_backend.clone()));
        main_ctx
            .runtime
            .context_mut()
            .mount_tray(TrayConfig::new("Multi Residency Tray"))
            .expect("mount multi tray")
    };
    assert_eq!(coord.visible_window_count(), 2);
    assert!(coord.has_live_tray());

    // 仍有 2 个可见窗口时，关闭辅助窗走应用派发路径正常关闭。
    assert!(coord.dispatch_close_requested(aux_id));
    assert_eq!(coord.visible_window_count(), 1);

    // 关闭最后一个可见窗口时进入 HideToTray 零窗休眠。
    assert!(!coord.dispatch_close_requested(main_id));
    assert_eq!(coord.visible_window_count(), 0);
    assert!(coord
        .registry()
        .get(main_id)
        .expect("main alive")
        .pacer
        .is_suspended());
    assert!(!coord.step_tray_residency_headless(main_id));

    // 托盘 Activated 唤醒恢复主窗。
    assert_eq!(
        multi_backend.simulate_activate(main_tray_id),
        Some(TrayEvent::Activated { id: main_tray_id })
    );
    assert!(!coord.step_tray_residency_headless(main_id));
    assert_eq!(coord.visible_window_count(), 1);
    assert!(!coord
        .registry()
        .get(main_id)
        .expect("main restored")
        .pacer
        .is_suspended());

    // 再次隐藏后卸载最后一个托盘：协调器判定零窗无托盘，干净退出。
    assert!(!coord.dispatch_close_requested(main_id));
    assert_eq!(coord.visible_window_count(), 0);
    assert!(coord
        .registry_mut()
        .get_mut(main_id)
        .expect("main hidden")
        .runtime
        .context_mut()
        .unmount_tray(main_tray_id));
    assert!(!coord.has_live_tray());
    assert!(coord.step_tray_residency_headless(main_id));
}

#[test]
fn stalled_main_thread_triggers_lock_free_rescue_callback_without_main_loop() {
    let backend = MockTrayBackend::new();
    let wakes = Arc::new(AtomicUsize::new(0));
    let mut runtime = AppRuntime::with_tray_backend(
        TrayTestApp,
        Vec2::new(640.0, 480.0),
        Arc::new(backend.clone()),
    );
    runtime.set_waker(Arc::new(CountingWaker(Arc::clone(&wakes))));

    let tray_id = runtime.state().tray_id.expect("tray mounted in init");
    let rescue_hits = Arc::new(AtomicUsize::new(0));
    let rescue_hits_clone = Arc::clone(&rescue_hits);
    assert!(runtime
        .context()
        .tray_register_rescue_callback(tray_id, TrayMenuId(900), move || {
            rescue_hits_clone.fetch_add(1, Ordering::SeqCst);
        }));

    // 模拟主线程心跳停滞：完全不调用 `drain_tray_events` 或 `frame`，验证急救回调可零阻塞直达。
    assert!(runtime
        .context()
        .tray_set_heartbeat_stalled_override(tray_id, Some(true)));
    assert!(runtime.context().tray_is_heartbeat_stalled(tray_id));

    assert!(backend.simulate_menu_command(tray_id, TrayMenuId(900)));
    assert_eq!(rescue_hits.load(Ordering::SeqCst), 1);
    assert_eq!(wakes.load(Ordering::SeqCst), 0);
    assert!(runtime.state().received_events.is_empty());
}
