//! L2 统一交互驱动与 L3 [`OffscreenTestHarness`] 端到端集成测试。

use unbound_app::testing::{HeadlessTestHarness, InteractionDriver};
use unbound_app::{AppContext, AppEvent, Application, DirtyFlags, EventOutcome, ViewBuilder};
use unbound_math::{Rect, Vec2};
use unbound_widgets::button::emit_button;
use unbound_widgets::{ButtonDesc, ButtonVariant};

const BTN_KEY: u64 = 101;
const DRAG_KEY: u64 = 102;

#[derive(Default)]
struct CounterToggleApp;

struct CounterToggleState {
    clicks: u32,
    drags: u32,
    hook_runs: u32,
    scroll_y: f32,
}

impl Application for CounterToggleApp {
    type State = CounterToggleState;

    fn init(&mut self, _ctx: &mut AppContext) -> Self::State {
        CounterToggleState {
            clicks: 0,
            drags: 0,
            hook_runs: 0,
            scroll_y: 0.0,
        }
    }

    fn reduce(
        &mut self,
        state: &mut Self::State,
        event: AppEvent,
        _ctx: &mut AppContext,
    ) -> EventOutcome {
        let dirty = match event {
            AppEvent::Click { node, .. } if node == BTN_KEY => {
                state.clicks += 1;
                DirtyFlags::PAINT | DirtyFlags::A11Y
            }
            AppEvent::DragEnd { node, .. } if node == DRAG_KEY => {
                state.drags += 1;
                DirtyFlags::PAINT
            }
            AppEvent::Wheel { delta, .. } => {
                state.scroll_y += delta.y;
                DirtyFlags::PAINT
            }
            _ => DirtyFlags::NONE,
        };
        EventOutcome::new(dirty)
    }

    fn view(&mut self, state: &Self::State, view: &mut ViewBuilder<'_>) {
        let mut btn = ButtonDesc::new(Rect::new(40.0, 40.0, 180.0, 48.0), "Toggle");
        btn.variant = if state.clicks % 2 == 0 {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Secondary
        };
        let control = view.ctx.control_state(BTN_KEY, false, false);
        let output = emit_button(BTN_KEY, &btn, control, &mut []);
        view.push(BTN_KEY, output);

        let drag_box = ButtonDesc::new(Rect::new(40.0, 120.0, 180.0, 48.0), "Drag");
        let drag_ctrl = view.ctx.control_state(DRAG_KEY, false, false);
        let drag_out = emit_button(DRAG_KEY, &drag_box, drag_ctrl, &mut []);
        view.push(DRAG_KEY, drag_out);
    }
}

#[test]
fn l2_headless_harness_unified_interaction_primitives_work() {
    let mut harness =
        HeadlessTestHarness::new(CounterToggleApp, 640, 480).with_on_before_render(|rt| {
            rt.state_mut().hook_runs += 1;
        });

    harness.step_frames(1, 1.0 / 60.0);
    assert_eq!(harness.runtime().state().hook_runs, 1);

    harness.click(Vec2::new(130.0, 64.0));
    harness.step_frames(1, 1.0 / 60.0);
    assert_eq!(harness.runtime().state().clicks, 1);

    harness.drag(Vec2::new(100.0, 144.0), Vec2::new(220.0, 144.0), 4);
    harness.step_frames(1, 1.0 / 60.0);
    assert_eq!(harness.runtime().state().drags, 1);

    harness.key_tap(
        unbound_app::AppKey::Enter,
        unbound_app::Modifiers::default(),
    );
    harness.wheel(Vec2::new(100.0, 100.0), Vec2::new(0.0, 24.0));
    assert_eq!(harness.runtime().state().scroll_y, 24.0);

    harness.resize(Vec2::new(800.0, 600.0));
    assert_eq!(
        harness.runtime().context().viewport,
        Vec2::new(800.0, 600.0)
    );
}

#[cfg(feature = "offscreen-test")]
mod l3_offscreen {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;
    use unbound_app::testing::{OffscreenInitError, OffscreenTestHarness};
    use unbound_app::ExternalTextureHandle;
    use unbound_gpu::{
        CustomViewportPass, ViewportId, ViewportPassContext, ViewportRenderPassDesc,
    };

    #[derive(Default)]
    struct ExternalTextureApp {
        handle: Option<ExternalTextureHandle>,
    }

    struct ExternalTextureState {
        uploaded: bool,
    }

    impl Application for ExternalTextureApp {
        type State = ExternalTextureState;

        fn init(&mut self, _ctx: &mut AppContext) -> Self::State {
            ExternalTextureState { uploaded: false }
        }

        fn reduce(
            &mut self,
            _state: &mut Self::State,
            _event: AppEvent,
            _ctx: &mut AppContext,
        ) -> EventOutcome {
            EventOutcome::new(DirtyFlags::NONE)
        }

        fn view(&mut self, _state: &Self::State, view: &mut ViewBuilder<'_>) {
            if let Some(handle) = self.handle {
                view.image_external(
                    201,
                    handle,
                    Vec2::new(128.0, 128.0),
                    unbound_widgets::ObjectFit::Fill,
                );
            }
        }
    }

    #[derive(Debug)]
    struct SolidClearViewportPass {
        id: ViewportId,
        calls: Arc<AtomicU32>,
    }

    impl CustomViewportPass for SolidClearViewportPass {
        fn viewport_id(&self) -> ViewportId {
            self.id
        }

        fn render_pass_desc(&self) -> ViewportRenderPassDesc {
            let mut desc = ViewportRenderPassDesc::new(self.id);
            desc.clear_color = [0.1, 0.75, 0.25, 1.0];
            desc
        }

        fn record_pass(&mut self, _ctx: &ViewportPassContext<'_>) {
            self.calls.fetch_add(1, Ordering::Relaxed);
        }
    }

    #[derive(Default)]
    struct Viewport3dApp;

    impl Application for Viewport3dApp {
        type State = ();

        fn init(&mut self, _ctx: &mut AppContext) -> Self::State {}

        fn reduce(
            &mut self,
            _state: &mut Self::State,
            _event: AppEvent,
            _ctx: &mut AppContext,
        ) -> EventOutcome {
            EventOutcome::new(DirtyFlags::NONE)
        }

        fn view(&mut self, _state: &Self::State, view: &mut ViewBuilder<'_>) {
            let desc = unbound_widgets::Viewport3DDesc::new(ViewportId::new(1))
                .with_size(Vec2::new(160.0, 120.0));
            view.viewport_3d(301, desc);
        }
    }

    #[test]
    fn l3_offscreen_renders_click_diff_and_before_render_hook() {
        let mut harness = match OffscreenTestHarness::try_new(CounterToggleApp, 400, 300) {
            Ok(h) => h.with_on_before_render(|rt| {
                rt.state_mut().hook_runs += 1;
            }),
            Err(OffscreenInitError::NoVulkanDevice(reason)) => {
                eprintln!("skipping L3 offscreen test: {reason}");
                return;
            }
            Err(err) => panic!("unexpected L3 init error: {err}"),
        };

        let first = harness.render_frame(1.0 / 60.0).expect("first frame");
        assert_eq!(first.width, 400);
        assert_eq!(first.height, 300);
        assert_eq!(harness.runtime().state().hook_runs, 1);

        let btn_rect = Rect::new(40.0, 40.0, 180.0, 48.0);
        harness.assert_region_not_uniform(btn_rect, "initial_button");

        harness.click(Vec2::new(130.0, 64.0));
        let second = harness.render_frame(1.0 / 60.0).expect("second frame");
        assert_eq!(harness.runtime().state().clicks, 1);
        assert_eq!(harness.runtime().state().hook_runs, 2);
        harness.assert_region_changed(&first, btn_rect, 0.1, "button_variant_toggled");
        assert_eq!(second.width, 400);

        harness.resize_target(512, 384).expect("resize target");
        let resized = harness.render_frame(1.0 / 60.0).expect("resized frame");
        assert_eq!(resized.width, 512);
        assert_eq!(resized.height, 384);
    }

    #[test]
    fn l3_offscreen_uploads_external_texture_via_before_render_and_renders_3d_pass() {
        let mut tex_harness =
            match OffscreenTestHarness::try_new(ExternalTextureApp::default(), 256, 256) {
                Ok(h) => h.with_on_before_render(|rt| {
                    if !rt.state().uploaded {
                        let mut rgba = Vec::with_capacity(64 * 64 * 4);
                        for y in 0..64u32 {
                            for x in 0..64u32 {
                                let r = ((x * 4) & 0xff) as u8;
                                let g = ((y * 4) & 0xff) as u8;
                                rgba.extend_from_slice(&[r, g, 200, 255]);
                            }
                        }
                        let handle = rt.asset_hub_mut().upload_external_rgba8(64, 64, true, rgba);
                        rt.application_mut().handle = Some(handle);
                        rt.state_mut().uploaded = true;
                        rt.invalidate();
                    }
                }),
                Err(OffscreenInitError::NoVulkanDevice(reason)) => {
                    eprintln!("skipping L3 external texture test: {reason}");
                    return;
                }
                Err(err) => panic!("unexpected L3 init error: {err}"),
            };

        let _ = tex_harness
            .render_frame(1.0 / 60.0)
            .expect("render external tex");
        tex_harness.assert_region_not_uniform(
            Rect::new(0.0, 0.0, 128.0, 128.0),
            "external_texture_visible",
        );

        let calls = Arc::new(AtomicU32::new(0));
        let mut vp_harness = OffscreenTestHarness::try_new(Viewport3dApp, 320, 240)
            .expect("shared GPU already initialized")
            .with_viewport_pass(Box::new(SolidClearViewportPass {
                id: ViewportId::new(1),
                calls: Arc::clone(&calls),
            }))
            .expect("register custom 3d pass");
        vp_harness.step_frames(2, 1.0 / 60.0);
        assert!(
            vp_harness
                .last_report()
                .is_some_and(|r| r.active_viewports_3d >= 1),
            "3D viewport must be active in FrameReport"
        );
        assert!(
            calls.load(Ordering::Relaxed) >= 1,
            "CustomViewportPass::record_pass must be invoked"
        );
        let frame = vp_harness.last_frame().expect("3d frame");
        let px = frame.pixel(80, 60);
        assert!(
            px[1] > px[0] && px[1] > 100,
            "expected green 3D viewport clear pixel, got {px:?}"
        );
    }

    #[test]
    fn l3_offscreen_supports_parallel_threads_without_device_conflict() {
        let handles: Vec<_> = (0..3)
            .map(|_| {
                std::thread::spawn(|| {
                    let mut harness =
                        match OffscreenTestHarness::try_new(CounterToggleApp, 240, 180) {
                            Ok(h) => h,
                            Err(OffscreenInitError::NoVulkanDevice(_)) => return,
                            Err(err) => panic!("unexpected init error: {err}"),
                        };
                    harness.step_frames(2, 1.0 / 60.0);
                    harness.click(Vec2::new(100.0, 60.0));
                    let _ = harness.render_frame(1.0 / 60.0).expect("render");
                    assert_eq!(harness.runtime().state().clicks, 1);
                })
            })
            .collect();
        for h in handles {
            h.join().expect("thread join");
        }
    }

    #[derive(Default)]
    struct Win11ExplorerTopShellApp;

    impl Application for Win11ExplorerTopShellApp {
        type State = ();

        fn init(&mut self, _ctx: &mut AppContext) -> Self::State {}

        fn reduce(
            &mut self,
            _state: &mut Self::State,
            _event: AppEvent,
            _ctx: &mut AppContext,
        ) -> EventOutcome {
            EventOutcome::new(DirtyFlags::NONE)
        }

        fn view(&mut self, _state: &Self::State, view: &mut ViewBuilder<'_>) {
            use unbound_widgets::address_bar::{
                compute_layout as compute_address_bar_layout, emit_address_bar, AddressBarDesc,
                AddressBarState, PathSegment, ADDRESS_BAR_HEIGHT,
            };
            use unbound_widgets::tabs::{
                emit_tab, emit_tabs_strip, TabItem, TabViewStyle, TabsDesc, TabsState, TabsTokens,
            };
            use unbound_widgets::toolbar::{
                emit_toolbar, emit_toolbar_item, emit_toolbar_overflow, ToolbarDesc, ToolbarItem,
                ToolbarState, ToolbarTokens, TOOLBAR_HEIGHT,
            };
            use unbound_widgets::{ControlState, ShellIcon};

            // 1. 融合标签栏（TabView ShellChrome）
            let tabs_desc = TabsDesc::new(
                Rect::new(0.0, 0.0, 800.0, 40.0),
                vec![TabItem::new(1001, "Home"), TabItem::new(1002, "Workspace")],
            )
            .with_style(TabViewStyle::ShellChrome);
            let tabs_state = TabsState::new();
            let tabs_tokens = TabsTokens::standard();
            view.push(1000, emit_tabs_strip(&tabs_desc, &tabs_state, tabs_tokens));
            for idx in 0..tabs_desc.count() {
                let tab_r = tabs_desc.tab_rect(idx, tabs_state.scroll_x);
                view.push(
                    1010 + idx as u64,
                    emit_tab(
                        &tabs_desc,
                        &tabs_state,
                        idx,
                        tab_r,
                        ControlState::default(),
                        &[],
                        tabs_tokens,
                    ),
                );
            }

            // 2. AddressBar（960px 窄窗布局）
            let addr_desc = AddressBarDesc::with_path_segments(
                Rect::new(12.0, 48.0, 936.0, ADDRESS_BAR_HEIGHT),
                "C:/Workspace/Assets/Shaders",
                vec![
                    PathSegment::new("C:", "C:").with_icon(ShellIcon::Folder),
                    PathSegment::new("Workspace", "C:/Workspace"),
                    PathSegment::new("Assets", "C:/Workspace/Assets"),
                    PathSegment::new("Shaders", "C:/Workspace/Assets/Shaders")
                        .with_subfolders(false),
                ],
            )
            .with_nav_buttons(true)
            .with_refresh(true)
            .with_history_paths(vec!["C:/Users/Alice".to_owned()])
            .with_search("Search Shaders");
            let addr_state = AddressBarState::new();
            let _addr_layout = compute_address_bar_layout(&addr_desc);
            view.push(
                2000,
                emit_address_bar(2000, &addr_desc, &addr_state, ControlState::default(), &[]),
            );

            // 3. CommandBar（48px 行高 + 中间可溢出项 + 右侧固定主操作区）
            let items = vec![
                ToolbarItem::button(3001, "New").with_width(88.0),
                ToolbarItem::separator(),
                ToolbarItem::button(3002, "Cut").with_width(80.0),
                ToolbarItem::button(3003, "Copy").with_width(80.0),
                ToolbarItem::button(3004, "Paste").with_width(84.0),
                ToolbarItem::button(3005, "Rename").with_width(92.0),
                ToolbarItem::button(3006, "Share").with_width(84.0),
                ToolbarItem::button(3007, "Delete").with_width(88.0),
                ToolbarItem::separator(),
                ToolbarItem::button(3008, "Sort").with_width(88.0),
                ToolbarItem::button(3009, "View").with_width(88.0),
                ToolbarItem::button(3010, "Filter").with_width(88.0),
                ToolbarItem::spacer(),
                ToolbarItem::toggle(3100, "Details")
                    .with_width(96.0)
                    .pinned_right(),
                ToolbarItem::toggle(3101, "Preview")
                    .with_width(96.0)
                    .pinned_right(),
            ];
            let tb_desc = ToolbarDesc::new(Rect::new(0.0, 92.0, 960.0, TOOLBAR_HEIGHT), items);
            let mut tb_state = ToolbarState::new();
            tb_state.toggle(3100);
            let tb_layout = tb_desc.layout();
            let tb_tokens = ToolbarTokens::standard();
            view.push(3000, emit_toolbar(&tb_desc, tb_tokens));
            for (idx, rect_opt) in tb_layout.rects.iter().enumerate() {
                if let Some(r) = rect_opt {
                    view.push(
                        3200 + idx as u64,
                        emit_toolbar_item(
                            &tb_desc,
                            &tb_state,
                            idx,
                            *r,
                            ControlState::default(),
                            &[],
                            tb_tokens,
                        ),
                    );
                }
            }
            if let Some(ov_r) = tb_layout.overflow {
                view.push(
                    3999,
                    emit_toolbar_overflow(
                        3999,
                        ov_r,
                        ControlState::default(),
                        tb_tokens,
                        tb_desc.z,
                    ),
                );
            }
        }
    }

    #[test]
    fn l3_offscreen_win11_explorer_metrics_zero_clipping_and_low_saturation_topbar() {
        use unbound_theme::{ThemeMode, ThemeSet};
        use unbound_widgets::address_bar::{
            compute_layout as compute_address_bar_layout, AddressBarDesc, PathSegment,
            ADDRESS_BAR_HEIGHT,
        };
        use unbound_widgets::toolbar::{ToolbarDesc, ToolbarItem, TOOLBAR_HEIGHT};
        use unbound_widgets::ShellIcon;

        let mut harness = match OffscreenTestHarness::try_new(Win11ExplorerTopShellApp, 960, 200) {
            Ok(h) => h.with_on_before_render(|rt| {
                rt.set_theme_set(ThemeSet::win11(), ThemeMode::Dark);
            }),
            Err(OffscreenInitError::NoVulkanDevice(reason)) => {
                eprintln!("skipping L3 win11 explorer metrics test: {reason}");
                return;
            }
            Err(err) => panic!("unexpected L3 init error: {err}"),
        };

        let frame = harness
            .render_frame(1.0 / 60.0)
            .expect("render win11 shell");
        assert_eq!(frame.width, 960);
        assert_eq!(frame.height, 200);

        if let Some(dir) = std::env::var_os("UNBOUND_L3_SHOT_DIR") {
            let shot_path = std::path::PathBuf::from(dir).join("win11_explorer_960_dark.png");
            frame.save_png(&shot_path).expect("save l3 screenshot");
        }

        // 1. 断言 AddressBar 导航按钮中心距、呼吸间距与无常驻下拉箭头，且离屏像素非空
        let addr_desc = AddressBarDesc::with_path_segments(
            Rect::new(12.0, 48.0, 936.0, ADDRESS_BAR_HEIGHT),
            "C:/Workspace/Assets/Shaders",
            vec![
                PathSegment::new("C:", "C:").with_icon(ShellIcon::Folder),
                PathSegment::new("Workspace", "C:/Workspace"),
                PathSegment::new("Assets", "C:/Workspace/Assets"),
                PathSegment::new("Shaders", "C:/Workspace/Assets/Shaders").with_subfolders(false),
            ],
        )
        .with_nav_buttons(true)
        .with_refresh(true)
        .with_history_paths(vec!["C:/Users/Alice".to_owned()])
        .with_search("Search Shaders");
        let addr_layout = compute_address_bar_layout(&addr_desc);
        assert!(addr_layout.history_dropdown_rect.is_none());
        let back_r = addr_layout.back_rect.expect("back_rect");
        let fwd_r = addr_layout.forward_rect.expect("forward_rect");
        let ref_r = addr_layout.refresh_rect.expect("refresh_rect");
        assert!(fwd_r.center().x - back_r.center().x >= 38.0);
        assert!(addr_layout.address_rect.origin.x - ref_r.max().x >= 8.0);
        harness.assert_region_not_uniform(back_r, "address_bar_nav_back_rendered");
        harness.assert_region_not_uniform(addr_layout.address_rect, "address_bar_box_rendered");
        harness.assert_region_not_uniform(
            addr_layout.search_rect.expect("search_rect"),
            "address_bar_search_rendered",
        );

        // 2. 断言 CommandBar 在 960px 宽度下自动溢出且右侧固定区零裁切
        let items = vec![
            ToolbarItem::button(3001, "New").with_width(88.0),
            ToolbarItem::separator(),
            ToolbarItem::button(3002, "Cut").with_width(80.0),
            ToolbarItem::button(3003, "Copy").with_width(80.0),
            ToolbarItem::button(3004, "Paste").with_width(84.0),
            ToolbarItem::button(3005, "Rename").with_width(92.0),
            ToolbarItem::button(3006, "Share").with_width(84.0),
            ToolbarItem::button(3007, "Delete").with_width(88.0),
            ToolbarItem::separator(),
            ToolbarItem::button(3008, "Sort").with_width(88.0),
            ToolbarItem::button(3009, "View").with_width(88.0),
            ToolbarItem::button(3010, "Filter").with_width(88.0),
            ToolbarItem::spacer(),
            ToolbarItem::toggle(3100, "Details")
                .with_width(96.0)
                .pinned_right(),
            ToolbarItem::toggle(3101, "Preview")
                .with_width(96.0)
                .pinned_right(),
        ];
        let tb_desc = ToolbarDesc::new(Rect::new(0.0, 92.0, 960.0, TOOLBAR_HEIGHT), items);
        let tb_layout = tb_desc.layout();
        let ov_r = tb_layout.overflow.expect("overflow button at 960");
        assert!(!tb_layout.hidden.is_empty());
        let p_last = tb_layout.rects[14].expect("last pinned_right item");
        assert!(p_last.max().x <= 960.0 + 1e-3);
        harness.assert_region_not_uniform(ov_r, "command_bar_overflow_dots_rendered");
        harness.assert_region_not_uniform(
            tb_layout.rects[13].expect("active pinned toggle"),
            "command_bar_pinned_toggle_rendered",
        );

        // 3. 断言深色顶栏空余区域像素呈低饱和中性灰基调
        for y in 6..34u32 {
            for x in [620u32, 700, 860, 920] {
                let px = frame.pixel(x, y);
                let max_c = px[0].max(px[1]).max(px[2]);
                let min_c = px[0].min(px[1]).min(px[2]);
                assert!(
                    max_c - min_c <= 8,
                    "dark topbar pixel ({x},{y})={px:?} must remain low-saturation neutral gray"
                );
                assert!(
                    max_c <= 64,
                    "dark topbar pixel ({x},{y})={px:?} must remain dark"
                );
            }
        }
    }
}
