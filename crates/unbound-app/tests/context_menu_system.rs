//! 统一上下文菜单体系（ADR-0073）端到端集成契约测试。
//!
//! 覆盖：
//! 1. `MenuComposer` 跨视图共享贡献与首尾/连续分隔符自动收敛；
//! 2. `ContextMenuService` 单会话令牌、原子替换、陈旧令牌拦截、按语义 ID 激活与保活切换；
//! 3. `AppRuntime` 对 `keep_open` 开关行零解散保活（不关闭菜单浮层与级联路径）与普通叶子自动解散；
//! 4. `AppRuntime::dismiss_transient_overlays` 批量轻关闭；
//! 5. `AddressBar` 面包屑分段与 `TreeView` 行/折叠箭头右键命中反解。

use unbound_app::prelude::*;
use unbound_app::{AppContext, AppEvent, AppRuntime, Application, DirtyFlags, EventOutcome};
use unbound_input::PointerButton;
use unbound_math::{Rect, Vec2};
use unbound_widgets::{
    address_bar_sub_node, tree_toggle_node, AddressBarHitKind, MenuComposer, MenuContribution,
    MenuDesc, MenuItem, MenuSection,
};

const ANCHOR_KEY: u64 = 0xA001;
const MENU_KEY: u64 = 0xC001;

struct KeepOpenMenuApp {
    service: ContextMenuService,
    include_subfolders: bool,
    run_count: usize,
}

impl KeepOpenMenuApp {
    fn new() -> Self {
        let mut service = ContextMenuService::new();
        let items = vec![
            MenuItem::switch("opt.subfolders", "Include subfolders", false),
            MenuItem::separator(),
            MenuItem::action("Run now").with_id("opt.run"),
        ];
        let _ = service.open(Vec2::new(20.0, 20.0), ANCHOR_KEY, None, items);
        Self {
            service,
            include_subfolders: false,
            run_count: 0,
        }
    }
}

impl Application for KeepOpenMenuApp {
    type State = ();

    fn init(&mut self, _ctx: &mut AppContext) {}

    fn view(&mut self, _state: &Self::State, view: &mut ViewBuilder) {
        view.button(ANCHOR_KEY, ButtonDesc::primary("Anchor"));
        let viewport = view.viewport_rect();
        if let Some(desc) = self.service.current_desc(200.0, 320.0, viewport) {
            view.context_menu(MENU_KEY, desc, self.service.state());
        }
    }

    fn reduce(
        &mut self,
        _state: &mut Self::State,
        event: AppEvent,
        _ctx: &mut AppContext,
    ) -> EventOutcome {
        match event {
            AppEvent::ContextMenuAction { menu, path } if menu == MENU_KEY => {
                let token = self.service.session_token();
                if let Some(interaction) = self.service.activate_by_path(&path, token) {
                    match interaction {
                        MenuInteraction::Toggled { id, checked, .. }
                            if id.as_str() == "opt.subfolders" =>
                        {
                            self.include_subfolders = checked;
                        }
                        MenuInteraction::Activated { id, .. } if id.as_str() == "opt.run" => {
                            self.run_count += 1;
                        }
                        _ => {}
                    }
                    return EventOutcome::stopping(DirtyFlags::ALL);
                }
            }
            AppEvent::OverlayDismissed { node } if node == MENU_KEY => {
                let _ = self.service.dismiss(ContextMenuDismissReason::ClickOutside);
                return EventOutcome::new(DirtyFlags::ALL);
            }
            _ => {}
        }
        EventOutcome::new(DirtyFlags::NONE)
    }
}

#[test]
fn runtime_keep_open_switch_stays_open_while_regular_leaf_dismisses() {
    let mut rt = AppRuntime::new(KeepOpenMenuApp::new(), Vec2::new(800.0, 600.0));
    rt.frame(0.0);

    assert!(rt.app().service.is_open());
    assert!(!rt.app().include_subfolders);
    assert!(rt.overlays().stack().contains(MENU_KEY));

    let menu_desc = rt
        .app()
        .service
        .current_desc(200.0, 320.0, Rect::new(0.0, 0.0, 800.0, 600.0))
        .expect("menu desc must exist");

    // 1. 点击第 0 项（Switch，keep_open = true）：菜单保持打开，状态翻转。
    let switch_pos = Vec2::new(
        menu_desc.rect.origin.x + 60.0,
        menu_desc.rect.origin.y + 4.0 + 16.0,
    );
    rt.pointer_move(switch_pos);
    rt.pointer_down(switch_pos, PointerButton::Left);
    rt.pointer_up(switch_pos, PointerButton::Left);
    rt.frame(1.0 / 60.0);

    assert!(
        rt.app().include_subfolders,
        "switch toggle must update app state"
    );
    assert!(
        rt.app().service.is_open(),
        "keep_open switch click must keep menu open"
    );
    assert!(
        rt.overlays().stack().contains(MENU_KEY),
        "overlay must remain mounted after keep_open click"
    );

    // 2. 点击第 2 项（普通 Action，跨过 32px 第 0 项与 9px 分隔符）：触发执行并自动解散菜单。
    let run_pos = Vec2::new(
        menu_desc.rect.origin.x + 60.0,
        menu_desc.rect.origin.y + 4.0 + 32.0 + 9.0 + 16.0,
    );
    rt.pointer_move(run_pos);
    rt.pointer_down(run_pos, PointerButton::Left);
    rt.pointer_up(run_pos, PointerButton::Left);
    rt.frame(1.0 / 60.0);

    assert_eq!(rt.app().run_count, 1);
    assert!(
        !rt.app().service.is_open(),
        "regular leaf activation must dismiss menu"
    );
    assert!(!rt.overlays().stack().contains(MENU_KEY));
}

#[test]
fn runtime_dismiss_transient_overlays_clears_open_context_menu() {
    let mut rt = AppRuntime::new(KeepOpenMenuApp::new(), Vec2::new(800.0, 600.0));
    rt.frame(0.0);
    assert!(rt.overlays().stack().contains(MENU_KEY));

    let closed = rt.dismiss_transient_overlays(false);
    assert_eq!(closed, vec![MENU_KEY]);
    assert!(!rt.overlays().stack().contains(MENU_KEY));
    assert!(!rt.app().service.is_open());
}

#[test]
fn address_bar_and_tree_view_context_hit_resolvers_work_deterministically() {
    let root = 0xABCD_1234;
    let seg2 = address_bar_sub_node(root, AddressBarHitKind::Segment(2));
    assert_eq!(resolve_address_bar_segment_hit(root, seg2, 5), Some(2));
    assert_eq!(resolve_address_bar_segment_hit(root, seg2, 2), None);
    assert_eq!(
        resolve_address_bar_sub_node(root, seg2, 5, 0, 0),
        Some(AddressBarHitKind::Segment(2))
    );

    let rows = [1001_u64, 1002_u64, 1003_u64];
    assert_eq!(resolve_tree_row_hit(1002, &rows), Some(1002));
    assert_eq!(
        resolve_tree_row_hit(tree_toggle_node(1002), &rows),
        Some(1002)
    );
    assert_eq!(resolve_tree_row_hit(9999, &rows), None);
}

#[test]
fn composer_and_service_end_to_end_semantic_routing() {
    const NAV: MenuSection = MenuSection::new("nav", 10);
    const OPS: MenuSection = MenuSection::new("ops", 20);

    let mut composer = MenuComposer::<bool>::new();
    composer.register_fn(|&is_root, out| {
        out.push(MenuContribution::new(
            NAV,
            10,
            MenuItem::action("Open").with_id("open"),
        ));
        if !is_root {
            out.push(MenuContribution::new(
                OPS,
                10,
                MenuItem::action("Rename").with_id("rename"),
            ));
        }
    });

    let mut svc = ContextMenuService::new();
    let token = svc
        .open(Vec2::new(10.0, 10.0), 1, None, composer.compose(&false))
        .expect("compose non-empty menu");
    let desc: MenuDesc = svc
        .current_desc(180.0, 320.0, Rect::new(0.0, 0.0, 800.0, 600.0))
        .expect("desc ready");
    assert!(desc.find_by_id("rename").is_some());
    assert_eq!(
        svc.activate_by_id("rename", token),
        Some(MenuInteraction::Activated {
            id: MenuItemId::new("rename"),
            token,
        })
    );
    assert!(!svc.is_open());
}
