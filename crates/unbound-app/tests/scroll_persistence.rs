//! `ScrollableArea` 持久化导出、延迟滚动恢复票据与用户中断优先无头集成测试（ADR-0062）。

use unbound_app::prelude::*;
use unbound_app::{
    AppContext, AppEvent, AppRuntime, Application, PersistedScrollEntry, PersistedUiStateSnapshot,
    ViewBuilder,
};
use unbound_input::PointerEvent;
use unbound_math::{Rect, Vec2};
use unbound_widgets::{PersistKey, ScrollPersistence, ScrollableArea};

const LIST_AREA_ID: u64 = 0xA062_0001;
const EPHEMERAL_AREA_ID: u64 = 0xA062_0002;
const VIEWPORT: Rect = Rect::new(0.0, 0.0, 400.0, 200.0);

struct AsyncListApp {
    content_height: f32,
    last_observed_offset: Vec2,
    pending_scroll_to: Option<Vec2>,
}

impl AsyncListApp {
    fn new(content_height: f32) -> Self {
        Self {
            content_height,
            last_observed_offset: Vec2::ZERO,
            pending_scroll_to: None,
        }
    }
}

impl Application for AsyncListApp {
    type State = ();

    fn init(&mut self, _ctx: &mut AppContext) -> Self::State {}

    fn reduce(&mut self, _state: &mut Self::State, event: AppEvent, ctx: &mut AppContext) -> bool {
        if let Some(target) = self.pending_scroll_to.take() {
            ctx.scroll_to(LIST_AREA_ID, target);
            return true;
        }
        matches!(event, AppEvent::ScrollChanged { .. })
    }

    fn view(&mut self, _state: &Self::State, view: &mut ViewBuilder<'_>) {
        self.last_observed_offset = view.scroll_offset(LIST_AREA_ID);
        view.register_scroll_area(ScrollableArea::vertical(
            LIST_AREA_ID,
            VIEWPORT,
            self.content_height,
            ScrollPersistence::persist("tab:1/main"),
        ));
        view.register_scroll_area(ScrollableArea::vertical(
            EPHEMERAL_AREA_ID,
            Rect::new(420.0, 0.0, 200.0, 200.0),
            1200.0,
            ScrollPersistence::Ephemeral,
        ));
    }
}

fn make_runtime(content_height: f32) -> AppRuntime<AsyncListApp> {
    let mut rt = AppRuntime::new(AsyncListApp::new(content_height), Vec2::new(800.0, 600.0));
    rt.use_virtual_clock();
    rt
}

#[test]
fn sync_export_and_hydrate_roundtrip_excludes_ephemeral() {
    let mut rt1 = make_runtime(2000.0);
    let _ = rt1.frame();
    rt1.app_mut().pending_scroll_to = Some(Vec2::new(0.0, 540.0));
    let _ = rt1.tick(0.016);
    let _ = rt1.frame();
    let _ = rt1.frame();

    let snap = rt1.export_persisted_ui_state();
    assert_eq!(snap.scroll_offsets.len(), 1);
    let entry = snap
        .scroll_offsets
        .get(&PersistKey::new("tab:1/main"))
        .expect("persisted key must exist");
    assert!((entry.y - 540.0).abs() < 1.0);

    // 冷重启到新运行时并水合
    let mut rt2 = make_runtime(2000.0);
    rt2.hydrate_persisted_ui_state(snap);
    let _ = rt2.frame();
    let _ = rt2.frame();

    assert!(!rt2.has_pending_scroll_restore(&PersistKey::new("tab:1/main")));
    assert!((rt2.app().last_observed_offset.y - 540.0).abs() < 1.0);
}

#[test]
fn deferred_ticket_survives_zero_content_frames_and_applies_when_loaded() {
    let key = PersistKey::new("tab:1/main");
    let mut snap = PersistedUiStateSnapshot::default();
    snap.scroll_offsets.insert(
        key.clone(),
        PersistedScrollEntry::from_vec2(Vec2::new(0.0, 780.0)),
    );

    // 冷启动首 3 帧异步目录尚未加载完成（content_height = 0）
    let mut rt = make_runtime(0.0);
    rt.hydrate_persisted_ui_state(snap);
    for _ in 0..3 {
        let _ = rt.tick(0.016);
        let _ = rt.frame();
    }
    assert!(
        rt.has_pending_scroll_restore(&key),
        "ticket must remain pending while content_height is 0"
    );
    // 未消费时导出快照必须保留原目标，不能回写为 0
    let mid_export = rt.export_persisted_ui_state();
    assert!((mid_export.scroll_offsets[&key].y - 780.0).abs() < 1.0);

    // 第 4 帧异步内容加载完成
    rt.app_mut().content_height = 2400.0;
    rt.mark_dirty();
    let _ = rt.frame();
    let _ = rt.frame();

    assert!(!rt.has_pending_scroll_restore(&key));
    assert!((rt.app().last_observed_offset.y - 780.0).abs() < 1.0);
}

#[test]
fn host_anchor_override_replaces_pending_scroll_target() {
    let key = PersistKey::new("tab:1/main");
    let mut snap = PersistedUiStateSnapshot::default();
    snap.scroll_offsets.insert(
        key.clone(),
        PersistedScrollEntry::from_vec2(Vec2::new(0.0, 600.0)),
    );

    let mut rt = make_runtime(0.0);
    rt.hydrate_persisted_ui_state(snap);
    let _ = rt.frame();
    assert!(rt.has_pending_scroll_restore(&key));

    // 内容加载后，宿主根据首可见条目锚点算出新偏移 912.0 并覆写票据
    rt.app_mut().content_height = 3000.0;
    rt.override_pending_scroll_target(&key, Vec2::new(0.0, 912.0));
    rt.mark_dirty();
    let _ = rt.frame();
    let _ = rt.frame();

    assert!(!rt.has_pending_scroll_restore(&key));
    assert!((rt.app().last_observed_offset.y - 912.0).abs() < 1.0);
}

#[test]
fn user_wheel_interrupts_and_cancels_pending_ticket() {
    let key = PersistKey::new("tab:1/main");
    let mut snap = PersistedUiStateSnapshot::default();
    snap.scroll_offsets.insert(
        key.clone(),
        PersistedScrollEntry::from_vec2(Vec2::new(0.0, 820.0)),
    );

    // 初始高度不足，票据处于等待状态
    let mut rt = make_runtime(300.0);
    rt.hydrate_persisted_ui_state(snap);
    let _ = rt.frame();
    assert!(rt.has_pending_scroll_restore(&key));

    // 用户在恢复完成前主动滚轮交互
    let _ = rt.on_pointer(PointerEvent::Wheel {
        pos: Vec2::new(100.0, 100.0),
        delta: Vec2::new(0.0, -1.0),
    });
    assert!(
        !rt.has_pending_scroll_restore(&key),
        "user wheel must immediately cancel pending scroll restore ticket"
    );

    // 后续内容完全加载，绝不得跳回旧目标 820.0
    rt.app_mut().content_height = 2400.0;
    rt.mark_dirty();
    let _ = rt.frame();
    let _ = rt.frame();

    assert!(
        rt.app().last_observed_offset.y < 150.0,
        "must not jump back to canceled target 820.0, got {}",
        rt.app().last_observed_offset.y
    );
}

#[test]
fn timeout_and_content_ready_safely_clamp_and_consume_ticket() {
    let key = PersistKey::new("tab:1/main");
    let mut snap = PersistedUiStateSnapshot::default();
    snap.scroll_offsets.insert(
        key.clone(),
        PersistedScrollEntry::from_vec2(Vec2::new(0.0, 1500.0)),
    );

    // 最终内容总高度只有 500.0（最大合法偏移 300.0），小于保存的 1500.0
    let mut rt = make_runtime(500.0);
    rt.set_scroll_restore_timeout_ms(500);
    rt.hydrate_persisted_ui_state(snap);
    let _ = rt.frame();
    assert!(rt.has_pending_scroll_restore(&key));

    // 推进虚拟时钟超过 500ms 超时阈值
    let _ = rt.tick(0.6);
    rt.mark_dirty();
    let _ = rt.frame();
    let _ = rt.frame();

    assert!(!rt.has_pending_scroll_restore(&key));
    assert!((rt.app().last_observed_offset.y - 300.0).abs() < 1.0);
}
