//! 托管系统托盘 L2 无头集成测试：
//! 验证 `MockTrayBackend` + `CountingWaker` 注入、声明式菜单提交、事件唤醒与
//! `AppEvent::Tray` 派发、主题同步、心跳上报、同步急救回调以及卸载/Drop 自动注销全链路。

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use unbound_app::prelude::{
    AppContext, AppEvent, AppRuntime, AppWaker, Application, DirtyFlags, MockTrayBackend,
    ThemeKind, TrayActivationPolicy, TrayConfig, TrayEvent, TrayIconSource, TrayId, TrayMenuId,
    TrayMenuModel, TrayMenuNode, TrayNotificationSeverity, TrayStatus, TrayThemeMode, Vec2,
    ViewBuilder, ViewContext,
};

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
    ) -> DirtyFlags {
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
                DirtyFlags::PAINT
            }
            _ => DirtyFlags::NONE,
        }
    }

    fn view(&self, _state: &Self::State, _ctx: &ViewContext, _ui: &mut ViewBuilder) {}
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
