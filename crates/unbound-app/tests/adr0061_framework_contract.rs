//! ADR-0061 应用框架层外部行为契约集成测试（工单 #515 / #516 / #517）。
//!
//! 基于 `AppRuntime` 无头运行时验证端到端外部契约与边界行为：
//! - #515：`ViewBuilder::canvas_draw_list` 单节点发射 1000+ `SolidRectRgba` 与 `ExternalImage`，
//!   断言 `UiWorld` / Taffy 节点数零增长、外部纹理句柄绑定与未注册句柄安全跳过；
//! - #516：`ViewBuilder::scroll_view_with_visibility` 隐藏策略、自定义 `14px / 4px -> 10px` 滚动条
//!   悬停/几何钩子、`intercept_track_click = true` 拦截空白滑道左键翻页但保留滑块拖拽、以及右键路由到指针事件；
//! - #517：2 级与 3 级 `ContextMenu` 子菜单悬停展开、右侧贴边左翻转、叶子项点击触发
//!   `AppEvent::ContextMenuAction` 与 `take_context_menu_activated_path` 并收起整链、同级切换关闭旧分支、
//!   按 `Escape` 与点击外部关闭全部层级。

use unbound_abi::RawNodeDesc;
use unbound_app::{
    AppContext, AppEvent, AppKey, AppRuntime, Application, DirtyFlags, EventOutcome,
    ExternalTextureHandle, Modifiers, ViewBuilder,
};
use unbound_gpu::data::{GpuPrimitiveInstance, PrimFlags, PrimType};
use unbound_input::PointerButton;
use unbound_math::{Rect, Vec2};
use unbound_widgets::context_menu::{ContextClose, ContextMenuState};
use unbound_widgets::menu::{MenuDesc, MenuItem, CONTEXT_MENU_ITEM_HEIGHT, MENU_PANEL_PADDING};
use unbound_widgets::scroll::{
    scrollbar_thumb_node, scrollbar_track_node, ScrollBarStyle, ScrollBarVisibility, ScrollbarAxis,
};
use unbound_widgets::Draw2dCommand;

// ============================================================================
// #515：ViewBuilder::canvas_draw_list 批绘制与外部纹理句柄绑定
// ============================================================================

const CANVAS_KEY: u64 = 0x5150_0001;
const UNREGISTERED_TEXTURE_HANDLE: u64 = 999_999;

struct CanvasBatchState {
    solid_count: usize,
    ready_handle: Option<ExternalTextureHandle>,
    emit_external_images: bool,
}

struct CanvasBatchApp;

impl Application for CanvasBatchApp {
    type State = CanvasBatchState;

    fn init(&mut self, _ctx: &mut AppContext) -> Self::State {
        CanvasBatchState {
            solid_count: 1,
            ready_handle: None,
            emit_external_images: false,
        }
    }

    fn reduce(
        &mut self,
        _state: &mut Self::State,
        _event: AppEvent,
        _ctx: &mut AppContext,
    ) -> EventOutcome {
        EventOutcome::new(DirtyFlags::NONE)
    }

    fn view(&mut self, state: &Self::State, ui: &mut ViewBuilder<'_>) {
        let mut commands = Vec::with_capacity(state.solid_count + 2);
        for idx in 0..state.solid_count {
            let col = (idx % 40) as f32;
            let row = (idx / 40) as f32;
            commands.push(Draw2dCommand::solid_rect_rgba(
                Rect::new(col * 16.0, row * 12.0, 12.0, 8.0),
                [(idx % 256) as u8, 120, 220, 255],
                2.0,
            ));
        }
        if state.emit_external_images {
            if let Some(handle) = state.ready_handle {
                commands.push(Draw2dCommand::external_image(
                    Rect::new(10.0, 10.0, 64.0, 64.0),
                    handle.0,
                    [0.0, 0.0, 1.0, 1.0],
                    4.0,
                    1.0,
                ));
            }
            // 未注册的外部纹理句柄必须被安全跳过，不得崩溃或绑定伪造槽位。
            commands.push(Draw2dCommand::external_image(
                Rect::new(90.0, 10.0, 64.0, 64.0),
                UNREGISTERED_TEXTURE_HANDLE,
                [0.0, 0.0, 1.0, 1.0],
                4.0,
                1.0,
            ));
        }

        ui.canvas_draw_list(CANVAS_KEY, Some(Vec2::new(720.0, 480.0)), commands);
    }
}

#[test]
fn canvas_draw_list_1000_plus_items_zero_taffy_growth_and_external_texture_binding() {
    let mut rt = AppRuntime::new(CanvasBatchApp, Vec2::new(800.0, 600.0));
    rt.frame(1.0 / 60.0);
    let baseline_world_nodes = rt.world().len();

    // 注册并提交一张就绪外部纹理至 Bindless 槽位 77。
    let ready_handle = rt
        .asset_hub_mut()
        .upload_external_rgba8(8, 8, true, vec![255u8; 8 * 8 * 4]);
    rt.asset_hub_mut()
        .commit_external_texture_slot(ready_handle, Ok(77));

    // 将单节点命令规模扩展到 1200 个实心矩形 + 2 个外部纹理（1 个就绪 + 1 个未注册）。
    {
        let st = rt.state_mut();
        st.solid_count = 1200;
        st.ready_handle = Some(ready_handle);
        st.emit_external_images = true;
    }
    rt.invalidate();
    rt.frame(1.0 / 60.0);

    // 1. Taffy / UiWorld 节点数必须零增长。
    assert_eq!(
        rt.world().len(),
        baseline_world_nodes,
        "expanding canvas_draw_list from 1 to 1202 commands must not allocate extra layout nodes"
    );

    // 2. 场景中必须发射至少 1200 个直接 RGBA8 矩形图元。
    let scene = rt.scene();
    let direct_rgba_count = scene
        .primitives
        .iter()
        .filter(|prim| {
            let (ty, _, flags) = GpuPrimitiveInstance::unpack_type(prim.prim_type_and_flags);
            ty == PrimType::RoundedRect && (flags & PrimFlags::DIRECT_RGBA_FILL.bits()) != 0
        })
        .count();
    assert_eq!(
        direct_rgba_count, 1200,
        "all 1200 SolidRectRgba commands must be emitted into the scene"
    );

    // 3. 仅已就绪的外部纹理发射 PrimType::Image 且槽位绑定为 77，未注册句柄被安全跳过。
    let image_prims: Vec<&GpuPrimitiveInstance> = scene
        .primitives
        .iter()
        .filter(|prim| prim.prim_type() == PrimType::Image)
        .collect();
    assert_eq!(
        image_prims.len(),
        1,
        "only the registered ready external texture must emit an Image primitive"
    );
    assert_eq!(image_prims[0].border_token_or_tex, 77);
}

// ============================================================================
// #516：scroll_view_with_visibility 显隐、人机厚度、宿主钩子与右键路由
// ============================================================================

const SCROLL_KEY: u64 = 0x5160_0010;

struct ScrollContractState {
    visibility: ScrollBarVisibility,
    style: ScrollBarStyle,
    right_downs: Vec<(Vec2, Option<u64>)>,
    right_ups: Vec<(Vec2, Option<u64>)>,
    ctx_hovered_snapshot: bool,
    ctx_track_snapshot: Option<Rect>,
    ctx_thumb_snapshot: Option<Rect>,
}

struct ScrollContractApp {
    initial_visibility: ScrollBarVisibility,
    initial_style: ScrollBarStyle,
}

impl Application for ScrollContractApp {
    type State = ScrollContractState;

    fn init(&mut self, _ctx: &mut AppContext) -> Self::State {
        ScrollContractState {
            visibility: self.initial_visibility,
            style: self.initial_style,
            right_downs: Vec::new(),
            right_ups: Vec::new(),
            ctx_hovered_snapshot: false,
            ctx_track_snapshot: None,
            ctx_thumb_snapshot: None,
        }
    }

    fn reduce(
        &mut self,
        state: &mut Self::State,
        event: AppEvent,
        ctx: &mut AppContext,
    ) -> EventOutcome {
        state.ctx_hovered_snapshot = ctx.is_scrollbar_hovered(SCROLL_KEY);
        state.ctx_track_snapshot = ctx.scrollbar_track_rect(SCROLL_KEY, ScrollbarAxis::Vertical);
        state.ctx_thumb_snapshot = ctx.scrollbar_thumb_rect(SCROLL_KEY, ScrollbarAxis::Vertical);
        match event {
            AppEvent::PointerDown {
                pos,
                target,
                button: PointerButton::Right,
                ..
            } => {
                state.right_downs.push((pos, target));
                EventOutcome::new(DirtyFlags::NONE)
            }
            AppEvent::PointerUp {
                pos,
                target,
                button: PointerButton::Right,
            } => {
                state.right_ups.push((pos, target));
                EventOutcome::new(DirtyFlags::NONE)
            }
            _ => EventOutcome::new(DirtyFlags::NONE),
        }
    }

    fn view(&mut self, state: &Self::State, ui: &mut ViewBuilder<'_>) {
        let scroll_desc = RawNodeDesc::container().size(320.0, 220.0);
        ui.scroll_view_with_visibility(
            SCROLL_KEY,
            scroll_desc,
            true,
            state.visibility,
            state.style,
            |inner| {
                // 填充远超视口高度的子内容，确保稳定溢出。
                for idx in 0..24u64 {
                    inner.container(
                        0x5160_1000 + idx,
                        RawNodeDesc::container().size(280.0, 48.0),
                        |_| {},
                    );
                }
            },
        );
    }
}

/// 在场景图元中定位与给定滑块命中矩形重叠且高度相近的可见滑块图元宽度。
fn find_visible_thumb_width(primitives: &[GpuPrimitiveInstance], thumb_hit: Rect) -> Option<f32> {
    primitives
        .iter()
        .filter(|prim| {
            prim.prim_type() == PrimType::RoundedRect
                && prim.opacity() > 0.0
                && prim.size[0] > 0.0
                && (prim.size[1] - thumb_hit.height()).abs() < 4.0
                && prim.local_pos[0] >= thumb_hit.origin.x - 1.0
                && prim.local_pos[0] + prim.size[0] <= thumb_hit.max().x + 1.0
                && (prim.local_pos[1] - thumb_hit.origin.y).abs() < 4.0
        })
        .map(|prim| prim.size[0])
        .min_by(f32::total_cmp)
}

#[test]
fn scroll_view_hidden_visibility_emits_no_scrollbar() {
    let custom_style = ScrollBarStyle::new()
        .with_hit_width(14.0)
        .with_idle_thumb_thickness(4.0)
        .with_expanded_thumb_thickness(10.0)
        .with_intercept_track_click(true);

    let mut rt = AppRuntime::new(
        ScrollContractApp {
            initial_visibility: ScrollBarVisibility::Hidden,
            initial_style: custom_style,
        },
        Vec2::new(640.0, 480.0),
    );
    rt.frame(1.0 / 60.0);

    assert!(rt
        .scrollbar_track_rect(SCROLL_KEY, ScrollbarAxis::Vertical)
        .is_none());
    assert!(rt
        .scrollbar_thumb_rect(SCROLL_KEY, ScrollbarAxis::Vertical)
        .is_none());
    assert!(!rt.is_scrollbar_hovered(SCROLL_KEY));

    let track_node = scrollbar_track_node(SCROLL_KEY, ScrollbarAxis::Vertical);
    let thumb_node = scrollbar_thumb_node(SCROLL_KEY, ScrollbarAxis::Vertical);
    assert!(
        !rt.scene()
            .regions
            .iter()
            .any(|hit| hit.node == track_node || hit.node == thumb_node),
        "Hidden scrollbar visibility must not register track or thumb hit regions"
    );
}

#[test]
fn scroll_view_custom_style_hooks_intercept_track_click_thumb_drag_and_right_click() {
    let custom_style = ScrollBarStyle::new()
        .with_hit_width(14.0)
        .with_idle_thumb_thickness(4.0)
        .with_expanded_thumb_thickness(10.0)
        .with_intercept_track_click(true);

    let mut rt = AppRuntime::new(
        ScrollContractApp {
            initial_visibility: ScrollBarVisibility::Auto,
            initial_style: custom_style,
        },
        Vec2::new(640.0, 480.0),
    );
    rt.frame(1.0 / 60.0);

    // 1. 静止态几何钩子校验：热区 14px，未悬停，可见滑块厚度约 4px。
    let track = rt
        .scrollbar_track_rect(SCROLL_KEY, ScrollbarAxis::Vertical)
        .expect("overflowing Auto scroll view must expose vertical track rect");
    let thumb = rt
        .scrollbar_thumb_rect(SCROLL_KEY, ScrollbarAxis::Vertical)
        .expect("overflowing Auto scroll view must expose vertical thumb rect");
    assert!((track.width() - 14.0).abs() < 0.5);
    assert!((thumb.width() - 14.0).abs() < 0.5);
    assert!(track.contains_rect(&thumb));
    assert!(!rt.is_scrollbar_hovered(SCROLL_KEY));

    let idle_thumb_w = find_visible_thumb_width(&rt.scene().primitives, thumb)
        .expect("idle scrollbar must emit a visible thumb primitive");
    assert!(
        (idle_thumb_w - 4.0).abs() < 0.5,
        "expected idle thumb width ~4.0, got {idle_thumb_w}"
    );

    // 2. 指针悬停到滚动条：is_scrollbar_hovered 变 true（含 AppContext 快照），滑块展开至 ~10px。
    let thumb_center = Vec2::new(
        thumb.origin.x + thumb.width() * 0.5,
        thumb.origin.y + thumb.height() * 0.5,
    );
    rt.pointer_move(thumb_center);
    rt.frame(1.0 / 60.0);

    assert!(rt.is_scrollbar_hovered(SCROLL_KEY));
    assert!(rt.state().ctx_hovered_snapshot);
    assert_eq!(rt.state().ctx_track_snapshot, Some(track));
    assert_eq!(rt.state().ctx_thumb_snapshot, Some(thumb));

    let expanded_thumb_w = find_visible_thumb_width(&rt.scene().primitives, thumb)
        .expect("hovered scrollbar must emit an expanded visible thumb primitive");
    assert!(
        (expanded_thumb_w - 10.0).abs() < 0.5,
        "expected expanded thumb width ~10.0, got {expanded_thumb_w}"
    );
    assert!(expanded_thumb_w > idle_thumb_w);

    // 3. intercept_track_click = true：左键点击滑块下方空白滑道不触发内部翻页。
    let blank_track_pos = Vec2::new(
        track.origin.x + track.width() * 0.5,
        (thumb.max().y + track.max().y) * 0.5,
    );
    assert!(track.contains_point(blank_track_pos));
    assert!(!thumb.contains_point(blank_track_pos));

    rt.pointer_move(blank_track_pos);
    rt.pointer_down(blank_track_pos, PointerButton::Left);
    rt.pointer_up(blank_track_pos, PointerButton::Left);
    rt.frame(0.5);
    assert!(
        rt.context().scroll_offset(SCROLL_KEY).y.abs() < 1e-3,
        "blank track left-click must not scroll when intercept_track_click is true"
    );

    // 4. 右键点击空白滑道与滑块：均应正常路由到 AppEvent::PointerDown / PointerUp（Right）。
    rt.pointer_move(blank_track_pos);
    rt.pointer_down(blank_track_pos, PointerButton::Right);
    rt.pointer_up(blank_track_pos, PointerButton::Right);

    rt.pointer_move(thumb_center);
    rt.pointer_down(thumb_center, PointerButton::Right);
    rt.pointer_up(thumb_center, PointerButton::Right);
    rt.frame(1.0 / 60.0);

    let track_node = scrollbar_track_node(SCROLL_KEY, ScrollbarAxis::Vertical);
    let thumb_node = scrollbar_thumb_node(SCROLL_KEY, ScrollbarAxis::Vertical);
    assert!(
        rt.state()
            .right_downs
            .iter()
            .any(|(_, t)| *t == Some(track_node)),
        "right-click down on scrollbar track must route to AppEvent::PointerDown: {:?}",
        rt.state().right_downs
    );
    assert!(
        rt.state()
            .right_downs
            .iter()
            .any(|(_, t)| *t == Some(thumb_node)),
        "right-click down on scrollbar thumb must route to AppEvent::PointerDown: {:?}",
        rt.state().right_downs
    );
    assert!(
        rt.state()
            .right_ups
            .iter()
            .any(|(_, t)| *t == Some(track_node)),
        "right-click up on scrollbar track must route to AppEvent::PointerUp: {:?}",
        rt.state().right_ups
    );
    assert!(
        rt.state()
            .right_ups
            .iter()
            .any(|(_, t)| *t == Some(thumb_node)),
        "right-click up on scrollbar thumb must route to AppEvent::PointerUp: {:?}",
        rt.state().right_ups
    );

    // 5. 滑块左键拖拽在 intercept_track_click = true 下依然生效。
    rt.pointer_move(thumb_center);
    rt.pointer_down(thumb_center, PointerButton::Left);
    rt.pointer_move(Vec2::new(thumb_center.x, thumb_center.y + 60.0));
    rt.frame(1.0 / 60.0);
    rt.pointer_up(
        Vec2::new(thumb_center.x, thumb_center.y + 60.0),
        PointerButton::Left,
    );
    rt.frame(1.0 / 60.0);

    assert!(
        rt.context().scroll_offset(SCROLL_KEY).y > 10.0,
        "native thumb drag must still advance scroll offset when intercept_track_click is true"
    );
}

// ============================================================================
// #517：级联右键子菜单（2 级与 3 级）无头端到端契约
// ============================================================================

const MENU_OWNER_KEY: u64 = 0x5170_0010;
const MENU_TARGET_KEY: u64 = 0x5170_0011;

struct ContextMenuContractState {
    menu_state: ContextMenuState,
    activated_events: Vec<(u64, Vec<usize>)>,
    polled_paths: Vec<Option<Vec<usize>>>,
    second_poll_was_none: bool,
}

struct ContextMenuContractApp;

impl ContextMenuContractApp {
    fn build_items() -> Vec<MenuItem> {
        vec![
            // [0] 顶层叶子项
            MenuItem::action("Cut"),
            // [1] 2 级 + 3 级嵌套分支
            MenuItem::action("Transform").with_submenu(vec![
                MenuItem::action("Rotate 90"),
                MenuItem::action("Align")
                    .with_submenu(vec![MenuItem::action("Left"), MenuItem::action("Center")]),
            ]),
            // [2] 同级 2 级分支
            MenuItem::action("Export").with_submenu(vec![MenuItem::action("PNG")]),
        ]
    }
}

impl Application for ContextMenuContractApp {
    type State = ContextMenuContractState;

    fn init(&mut self, _ctx: &mut AppContext) -> Self::State {
        ContextMenuContractState {
            menu_state: ContextMenuState::new(),
            activated_events: Vec::new(),
            polled_paths: Vec::new(),
            second_poll_was_none: false,
        }
    }

    fn reduce(
        &mut self,
        state: &mut Self::State,
        event: AppEvent,
        ctx: &mut AppContext,
    ) -> EventOutcome {
        match event {
            AppEvent::ContextMenuAction { menu, path } => {
                state.activated_events.push((menu, path));
                let first_poll = ctx.take_context_menu_activated_path(menu);
                let second_poll = ctx.take_context_menu_activated_path(menu);
                state.polled_paths.push(first_poll);
                state.second_poll_was_none = second_poll.is_none();
                state.menu_state.close(ContextClose::Selection);
                EventOutcome::new(DirtyFlags::LAYOUT | DirtyFlags::PAINT)
            }
            AppEvent::OverlayDismissed { node } if node == MENU_OWNER_KEY => {
                state.menu_state.close(ContextClose::Escape);
                EventOutcome::new(DirtyFlags::LAYOUT | DirtyFlags::PAINT)
            }
            _ => EventOutcome::new(DirtyFlags::NONE),
        }
    }

    fn view(&mut self, state: &Self::State, ui: &mut ViewBuilder<'_>) {
        // 挂载右键菜单的宿主锚点容器，防止 OverlayManager 按未见锚点裁剪孤儿浮层。
        ui.container(
            MENU_TARGET_KEY,
            RawNodeDesc::container().size(800.0, 600.0),
            |_| {},
        );
        let items = Self::build_items();
        let desc = MenuDesc::context_menu(Rect::new(0.0, 0.0, 180.0, 140.0), items);
        ui.context_menu(MENU_OWNER_KEY, desc, &state.menu_state);
    }
}

/// 计算上下文菜单面板内第 `row_index` 行的中心点坐标。
fn menu_row_center(panel_rect: Rect, row_index: usize) -> Vec2 {
    Vec2::new(
        panel_rect.origin.x + panel_rect.width() * 0.5,
        panel_rect.origin.y
            + MENU_PANEL_PADDING
            + (row_index as f32 + 0.5) * CONTEXT_MENU_ITEM_HEIGHT,
    )
}

#[test]
fn context_menu_3_level_hover_expand_activate_leaf_and_collapse_chain() {
    let mut rt = AppRuntime::new(ContextMenuContractApp, Vec2::new(800.0, 600.0));
    rt.state_mut()
        .menu_state
        .open_at(Vec2::new(100.0, 100.0), MENU_TARGET_KEY, None);
    rt.invalidate();
    rt.frame(1.0 / 60.0);

    let levels_root = rt.context_menu_level_rects(MENU_OWNER_KEY);
    assert_eq!(
        levels_root.len(),
        1,
        "initially only root menu level is open"
    );

    // 悬停顶层 [1] "Transform" -> 展开第 2 级子菜单。
    let row_transform = menu_row_center(levels_root[0], 1);
    rt.pointer_move(row_transform);
    rt.frame(1.0 / 60.0);

    assert_eq!(
        rt.context_menu_open_submenu_path(MENU_OWNER_KEY),
        Some([1usize].as_slice())
    );
    let levels_2 = rt.context_menu_level_rects(MENU_OWNER_KEY);
    assert_eq!(levels_2.len(), 2);
    assert!(
        levels_2[1].origin.x >= levels_2[0].max().x - 1.0,
        "level 1 submenu must expand to the right when space allows: {levels_2:?}"
    );

    // 悬停第 2 级 [1, 1] "Align" -> 展开第 3 级子菜单。
    let row_align = menu_row_center(levels_2[1], 1);
    rt.pointer_move(row_align);
    rt.frame(1.0 / 60.0);

    assert_eq!(
        rt.context_menu_open_submenu_path(MENU_OWNER_KEY),
        Some([1usize, 1].as_slice())
    );
    let levels_3 = rt.context_menu_level_rects(MENU_OWNER_KEY);
    assert_eq!(levels_3.len(), 3);

    // 点击第 3 级叶子项 [1, 1, 1] "Center" -> 触发 ContextMenuAction 并收起整条菜单链。
    let leaf_center = menu_row_center(levels_3[2], 1);
    rt.pointer_move(leaf_center);
    rt.pointer_down(leaf_center, PointerButton::Left);
    rt.pointer_up(leaf_center, PointerButton::Left);
    rt.frame(1.0 / 60.0);

    assert_eq!(
        rt.state().activated_events,
        vec![(MENU_OWNER_KEY, vec![1, 1, 1])],
        "clicking level-3 leaf must emit ContextMenuAction with full path [1, 1, 1]"
    );
    assert_eq!(
        rt.state().polled_paths,
        vec![Some(vec![1, 1, 1])],
        "take_context_menu_activated_path must return the activated path"
    );
    assert!(
        rt.state().second_poll_was_none,
        "take_context_menu_activated_path must consume the stored path on first read"
    );
    assert!(!rt.state().menu_state.is_open());
    assert!(rt.context_menu_level_rects(MENU_OWNER_KEY).is_empty());
    assert!(rt.context_menu_open_submenu_path(MENU_OWNER_KEY).is_none());
}

#[test]
fn context_menu_submenu_flips_left_near_right_viewport_edge() {
    let viewport = Rect::new(0.0, 0.0, 800.0, 600.0);
    let mut rt = AppRuntime::new(ContextMenuContractApp, viewport.size);
    rt.state_mut()
        .menu_state
        .open_at(Vec2::new(740.0, 100.0), MENU_TARGET_KEY, None);
    rt.invalidate();
    rt.frame(1.0 / 60.0);

    let levels_root = rt.context_menu_level_rects(MENU_OWNER_KEY);
    assert_eq!(levels_root.len(), 1);

    // 悬停 [1] "Transform"，因右侧空间不足应自动向左翻转并留在视口内。
    rt.pointer_move(menu_row_center(levels_root[0], 1));
    rt.frame(1.0 / 60.0);

    let levels_2 = rt.context_menu_level_rects(MENU_OWNER_KEY);
    assert_eq!(levels_2.len(), 2);
    assert!(
        levels_2[1].max().x <= levels_2[0].origin.x + 1.0,
        "submenu near right edge must flip to the left of root panel: {levels_2:?}"
    );
    assert!(viewport.contains_rect(&levels_2[0]));
    assert!(viewport.contains_rect(&levels_2[1]));
}

#[test]
fn context_menu_hovering_sibling_closes_old_submenu_and_switches_branch() {
    let mut rt = AppRuntime::new(ContextMenuContractApp, Vec2::new(800.0, 600.0));
    rt.state_mut()
        .menu_state
        .open_at(Vec2::new(100.0, 100.0), MENU_TARGET_KEY, None);
    rt.invalidate();
    rt.frame(1.0 / 60.0);

    // 先展开到 3 级：[1] -> [1, 1]。
    let root_rect = rt.context_menu_level_rects(MENU_OWNER_KEY)[0];
    rt.pointer_move(menu_row_center(root_rect, 1));
    rt.frame(1.0 / 60.0);
    let level1_rect = rt.context_menu_level_rects(MENU_OWNER_KEY)[1];
    rt.pointer_move(menu_row_center(level1_rect, 1));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.context_menu_level_rects(MENU_OWNER_KEY).len(), 3);

    // 移回顶层同级子菜单项 [2] "Export"：关闭旧 3 级分支并展开新 2 级分支。
    rt.pointer_move(menu_row_center(root_rect, 2));
    rt.frame(1.0 / 60.0);
    assert_eq!(
        rt.context_menu_open_submenu_path(MENU_OWNER_KEY),
        Some([2usize].as_slice())
    );
    assert_eq!(rt.context_menu_level_rects(MENU_OWNER_KEY).len(), 2);

    // 移回顶层叶子项 [0] "Cut"：关闭所有已展开子菜单，仅保留根菜单。
    rt.pointer_move(menu_row_center(root_rect, 0));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.context_menu_level_rects(MENU_OWNER_KEY).len(), 1);
    assert!(
        rt.context_menu_open_submenu_path(MENU_OWNER_KEY)
            .is_none_or(<[usize]>::is_empty),
        "hovering a root leaf must close any open submenu"
    );
}

#[test]
fn context_menu_escape_and_click_outside_dismiss_all_levels() {
    let mut rt = AppRuntime::new(ContextMenuContractApp, Vec2::new(800.0, 600.0));

    // 场景 1：展开 3 级子菜单后按 Escape 关闭全部层级。
    rt.state_mut()
        .menu_state
        .open_at(Vec2::new(120.0, 120.0), MENU_TARGET_KEY, None);
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    let root_rect = rt.context_menu_level_rects(MENU_OWNER_KEY)[0];
    rt.pointer_move(menu_row_center(root_rect, 1));
    rt.frame(1.0 / 60.0);
    let level1_rect = rt.context_menu_level_rects(MENU_OWNER_KEY)[1];
    rt.pointer_move(menu_row_center(level1_rect, 1));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.context_menu_level_rects(MENU_OWNER_KEY).len(), 3);

    rt.key(AppKey::Escape, true, Modifiers::default());
    rt.frame(1.0 / 60.0);
    assert!(!rt.state().menu_state.is_open());
    assert!(rt.context_menu_level_rects(MENU_OWNER_KEY).is_empty());
    assert!(rt.context_menu_open_submenu_path(MENU_OWNER_KEY).is_none());

    // 场景 2：重新展开 3 级子菜单后左键点击所有面板外部区域，关闭全部层级。
    rt.state_mut()
        .menu_state
        .open_at(Vec2::new(120.0, 120.0), MENU_TARGET_KEY, None);
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    let root_rect = rt.context_menu_level_rects(MENU_OWNER_KEY)[0];
    rt.pointer_move(menu_row_center(root_rect, 1));
    rt.frame(1.0 / 60.0);
    let level1_rect = rt.context_menu_level_rects(MENU_OWNER_KEY)[1];
    rt.pointer_move(menu_row_center(level1_rect, 1));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.context_menu_level_rects(MENU_OWNER_KEY).len(), 3);

    let outside = Vec2::new(12.0, 12.0);
    rt.pointer_move(outside);
    rt.pointer_down(outside, PointerButton::Left);
    rt.pointer_up(outside, PointerButton::Left);
    rt.frame(1.0 / 60.0);

    assert!(!rt.state().menu_state.is_open());
    assert!(rt.context_menu_level_rects(MENU_OWNER_KEY).is_empty());
    assert!(rt.context_menu_open_submenu_path(MENU_OWNER_KEY).is_none());
}
