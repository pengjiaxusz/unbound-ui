//! `menus_and_toolbars` 分类组件的真实交互示例、专属旋钮与 API 代码片段。
//! lang-allow: bilingual showcase labels and widget API snippets

use unbound_input::{CommandRegistry, KeyDisplayDialect, KeymapOverrides};
use unbound_math::{Rect, Vec2};
use unbound_widgets::app_bar::{
    emit_app_bar_button, emit_app_bar_separator, emit_app_bar_toggle_button, AppBarButtonDesc,
    AppBarSeparatorDesc, AppBarToggleButtonDesc, APP_BAR_ITEM_SIZE,
};
use unbound_widgets::app_bar_element_container::{
    emit_app_bar_element_container_with_shaper, AppBarElementContainerDesc,
};
use unbound_widgets::command_bar_flyout::{emit_command_bar_flyout, CommandBarFlyoutDesc};
use unbound_widgets::command_palette::{
    emit_command_palette, emit_command_row_with_text_ctx, Command, CommandPaletteDesc,
    CommandPaletteState, CommandPaletteTokens,
};
use unbound_widgets::context_menu::ContextMenuState;
use unbound_widgets::kbd::{KbdSize, KbdVariant};
use unbound_widgets::menu::{
    emit_menu_with_text_ctx, menu_item_node, MenuDesc, MenuItem, MenuState,
};
use unbound_widgets::menubar::{
    emit_menubar, emit_menubar_item, MenuBarDesc, MenuBarItem, MenuBarState, MenuBarTokens,
    MENUBAR_HEIGHT,
};
use unbound_widgets::shortcut_bar::{
    emit_shortcut_bar_with_state, ShortcutBarDesc, ShortcutBarState, ShortcutEntry,
};
use unbound_widgets::shortcut_hint::{emit_shortcut_hint, ShortcutHintDesc};
use unbound_widgets::shortcut_manager::{emit_shortcut_manager, DeviceFilter, ShortcutManagerDesc};
use unbound_widgets::split_menu_flyout_item::{
    emit_split_menu_flyout_item_with_shaper, SplitMenuFlyoutItemDesc,
};
use unbound_widgets::tabbed_command_bar::{
    emit_tabbed_command_bar_with_shaper, TabbedCommandBarDesc, TabbedCommandBarTab,
};
use unbound_widgets::toolbar::{
    emit_status_bar, emit_status_segment, emit_toolbar, emit_toolbar_item, emit_toolbar_overflow,
    emit_toolbar_overflow_menu, StatusBarDesc, StatusSegment, ToolbarDesc, ToolbarItem,
    ToolbarState, ToolbarTokens, TOOLBAR_HEIGHT,
};
use unbound_widgets::{ControlState, PointerPhase, ShellIcon, WidgetCatalogId, WidgetIcon};

use crate::canvas::{AlignX, AlignY};
use crate::pages::{DemoCtx, KnobSpec};

const KNOBS_MENU_BAR: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::segmented("Open Menu", &["None", "File", "Edit", "View"], 1),
    KnobSpec::slider("Item Padding", 6.0, 20.0, 2.0, 10.0, "px"),
];

const KNOBS_MENU_FLYOUT: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::segmented("Highlight", &["Open", "Save", "Delete"], 0),
    KnobSpec::toggle("Show Icons", true),
];

const KNOBS_CONTEXT_MENU: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::segmented("Density", &["Standard", "Win11 Acrylic"], 1),
    KnobSpec::segmented("Anchor", &["TopLeft", "BottomRight"], 0),
];

const KNOBS_COMMAND_BAR: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::toggle("Overflow Open", false),
    KnobSpec::slider("Bar Width", 140.0, 360.0, 20.0, 280.0, "px"),
];

const KNOBS_COMMAND_BAR_FLYOUT: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::slider("Items", 1.0, 5.0, 1.0, 4.0, ""),
    KnobSpec::toggle("Show More", true),
];

const KNOBS_APP_BAR_BUTTON: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::segmented("Glyph", &["+", "*", "E"], 0),
    KnobSpec::slider("Corner Radius", 0.0, 8.0, 2.0, 4.0, "px"),
];

const KNOBS_APP_BAR_TOGGLE: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::toggle("Checked", true),
    KnobSpec::slider("Corner Radius", 0.0, 8.0, 2.0, 4.0, "px"),
];

const KNOBS_APP_BAR_SEPARATOR: &[KnobSpec] = &[
    KnobSpec::slider("Height", 16.0, 48.0, 4.0, 32.0, "px"),
    KnobSpec::slider("Slot Width", 5.0, 21.0, 4.0, 9.0, "px"),
];

const KNOBS_COMMAND_PALETTE: &[KnobSpec] = &[
    KnobSpec::toggle("Open", true),
    KnobSpec::segmented("Query Filter", &["All", "File", "Build", "View"], 0),
    KnobSpec::slider("Max Rows", 2.0, 5.0, 1.0, 4.0, ""),
];

const KNOBS_STATUS_BAR: &[KnobSpec] = &[
    KnobSpec::slider("Padding", 4.0, 20.0, 2.0, 10.0, "px"),
    KnobSpec::toggle("Show Right Info", true),
    KnobSpec::toggle("Show Middle Info", true),
];

const KNOBS_SHORTCUT_BAR: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::segmented("Dialect", &["Windows", "macOS"], 0),
    KnobSpec::slider("Bar Width", 140.0, 420.0, 20.0, 340.0, "px"),
    KnobSpec::toggle("Overflow Drawer", false),
];

const KNOBS_SHORTCUT_HINT: &[KnobSpec] = &[
    KnobSpec::segmented("Dialect", &["Windows", "macOS"], 0),
    KnobSpec::segmented("Size", &["Xs", "Sm", "Md"], 1),
    KnobSpec::segmented("Variant", &["Subtle", "Outline", "Solid"], 0),
    KnobSpec::slider("Avail Width", 40.0, 240.0, 10.0, 200.0, "px"),
];

const KNOBS_SHORTCUT_MANAGER: &[KnobSpec] = &[
    KnobSpec::segmented("Device Filter", &["All", "Keyboard", "Mouse", "Wheel"], 0),
    KnobSpec::segmented("Dialect", &["Windows", "macOS"], 0),
    KnobSpec::slider("Max Rows", 3.0, 8.0, 1.0, 5.0, ""),
];

const KNOBS_APP_BAR_CONTAINER: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::toggle("Selected", false),
    KnobSpec::segmented(
        "Content",
        &["Status: Ready", "Zoom: 100%", "Branch: main"],
        0,
    ),
];

const KNOBS_SPLIT_MENU_ITEM: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::toggle("Selected", false),
    KnobSpec::toggle("Show Shortcut", true),
];

const KNOBS_TABBED_COMMAND_BAR: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::segmented("Active Tab", &["Home", "Insert", "View"], 0),
    KnobSpec::toggle("Selected Border", false),
];

/// 返回该分类下各组件的专属属性旋钮；未覆盖时返回 `None` 走默认回退。
#[must_use]
pub const fn knobs_for(id: WidgetCatalogId) -> Option<&'static [KnobSpec]> {
    match id {
        WidgetCatalogId::MenuBar => Some(KNOBS_MENU_BAR),
        WidgetCatalogId::MenuFlyout => Some(KNOBS_MENU_FLYOUT),
        WidgetCatalogId::ContextMenu => Some(KNOBS_CONTEXT_MENU),
        WidgetCatalogId::CommandBar => Some(KNOBS_COMMAND_BAR),
        WidgetCatalogId::CommandBarFlyout => Some(KNOBS_COMMAND_BAR_FLYOUT),
        WidgetCatalogId::AppBarButton => Some(KNOBS_APP_BAR_BUTTON),
        WidgetCatalogId::AppBarToggleButton => Some(KNOBS_APP_BAR_TOGGLE),
        WidgetCatalogId::AppBarSeparator => Some(KNOBS_APP_BAR_SEPARATOR),
        WidgetCatalogId::CommandPalette => Some(KNOBS_COMMAND_PALETTE),
        WidgetCatalogId::StatusBar => Some(KNOBS_STATUS_BAR),
        WidgetCatalogId::ShortcutBar => Some(KNOBS_SHORTCUT_BAR),
        WidgetCatalogId::ShortcutHint => Some(KNOBS_SHORTCUT_HINT),
        WidgetCatalogId::ShortcutManager => Some(KNOBS_SHORTCUT_MANAGER),
        WidgetCatalogId::AppBarElementContainer => Some(KNOBS_APP_BAR_CONTAINER),
        WidgetCatalogId::SplitMenuFlyoutItem => Some(KNOBS_SPLIT_MENU_ITEM),
        WidgetCatalogId::TabbedCommandBar => Some(KNOBS_TABBED_COMMAND_BAR),
        _ => None,
    }
}

/// 返回该分类下各组件的真实 API 示例代码；未覆盖时返回 `None` 走默认回退。
#[must_use]
pub const fn code_for(id: WidgetCatalogId) -> Option<&'static str> {
    match id {
        WidgetCatalogId::MenuBar => Some(
            "let desc = MenuBarDesc::new(rect, vec![MenuBarItem::new(1, \"File\"), MenuBarItem::new(2, \"Edit\")]);\n\
             let bg = emit_menubar(&desc, MenuBarTokens::standard());\n\
             let item = emit_menubar_item(&desc, &state, 0, item_rect, ctrl, &quads, MenuBarTokens::standard());",
        ),
        WidgetCatalogId::MenuFlyout => Some(
            "let desc = MenuDesc::new(rect, vec![MenuItem::action(\"Open\").with_shortcut(\"Ctrl+O\"), MenuItem::separator(), MenuItem::action(\"Delete\").danger(true)]);\n\
             let (out, _overlay) = emit_menu_with_text_ctx(node, node, &desc, &menu_state, ctrl, &row_phases, 13.0, &mut text_ctx);",
        ),
        WidgetCatalogId::ContextMenu => Some(
            "let mut ctx_menu = ContextMenuState::new();\n\
             ctx_menu.open_at(anchor, target_node, None);\n\
             let placed = ctx_menu.desc_at_auto_width(MenuDesc::context_menu(rect, items), 180.0, 240.0, viewport);\n\
             let (out, _overlay) = emit_menu_with_text_ctx(node, node, &placed, &ctx_menu.menu, ctrl, &row_phases, 13.0, &mut text_ctx);",
        ),
        WidgetCatalogId::CommandBar => Some(
            "let desc = ToolbarDesc::new(rect, vec![ToolbarItem::button(1, \"Bold\"), ToolbarItem::toggle(2, \"Italic\"), ToolbarItem::separator()]);\n\
             let layout = desc.layout();\n\
             let bar = emit_toolbar(&desc, ToolbarTokens::standard());\n\
             let item = emit_toolbar_item(&desc, &tb_state, 0, item_rect, ctrl, &quads, ToolbarTokens::standard());",
        ),
        WidgetCatalogId::CommandBarFlyout => Some(
            "let desc = CommandBarFlyoutDesc::new(rect).with_items(4);\n\
             let out = emit_command_bar_flyout(node, &desc, ctrl, &mut icon_glyphs);",
        ),
        WidgetCatalogId::AppBarButton => Some(
            "let desc = AppBarButtonDesc::new(rect, \"Add\");\n\
             let out = emit_app_bar_button(node, &desc, ctrl, &mut label_glyphs);",
        ),
        WidgetCatalogId::AppBarToggleButton => Some(
            "let desc = AppBarToggleButtonDesc::new(rect, \"Bold\", true);\n\
             let out = emit_app_bar_toggle_button(node, &desc, ctrl, &mut label_glyphs);",
        ),
        WidgetCatalogId::AppBarSeparator => Some(
            "let desc = AppBarSeparatorDesc::vertical(rect);\n\
             let out = emit_app_bar_separator(&desc);",
        ),
        WidgetCatalogId::CommandPalette => Some(
            "let desc = CommandPaletteDesc::new(rect);\n\
             let shell = emit_command_palette(&desc, &palette, CommandPaletteTokens::standard());\n\
             let row = emit_command_row_with_text_ctx(&desc, &palette, 0, ctrl, 13.0, CommandPaletteTokens::standard(), &mut text_ctx);",
        ),
        WidgetCatalogId::StatusBar => Some(
            "let desc = StatusBarDesc::new(rect, vec![StatusSegment::left(1, \"Ready\"), StatusSegment::right(2, \"Vulkan 1.3\")]);\n\
             let bar = emit_status_bar(&desc, ToolbarTokens::standard());\n\
             let seg = emit_status_segment(&desc, seg_rect, &desc.segments[0], &quads, ToolbarTokens::standard());",
        ),
        WidgetCatalogId::ShortcutBar => Some(
            "let desc = ShortcutBarDesc::new(rect, entries).with_dialect(KeyDisplayDialect::Windows).with_viewport(viewport);\n\
             let out = emit_shortcut_bar_with_state(node, &desc, ctrl, &sb_state, Some(&mut text_ctx));",
        ),
        WidgetCatalogId::ShortcutHint => Some(
            "let desc = ShortcutHintDesc::parse(rect, \"Ctrl+Shift+P / Cmd+K\")?\n\
                 .with_dialect(KeyDisplayDialect::Windows).with_size(KbdSize::Sm);\n\
             let out = emit_shortcut_hint(node, &desc, ctrl, Some(&mut text_ctx));",
        ),
        WidgetCatalogId::ShortcutManager => Some(
            "let desc = ShortcutManagerDesc::new(rect).with_dialect(KeyDisplayDialect::Windows);\n\
             let out = emit_shortcut_manager(node, &desc, &mgr_state, &registry, &overrides, ctrl, &mut text_ctx);",
        ),
        WidgetCatalogId::AppBarElementContainer => Some(
            "let desc = AppBarElementContainerDesc::new(rect, \"Status: Ready\");\n\
             let out = emit_app_bar_element_container_with_shaper(node, &desc, ctrl, shape_fn);",
        ),
        WidgetCatalogId::SplitMenuFlyoutItem => Some(
            "let desc = SplitMenuFlyoutItemDesc::new(rect, \"Export\").with_shortcut_str(\"Ctrl+Shift+E\");\n\
             let out = emit_split_menu_flyout_item_with_shaper(node, &desc, ctrl, shape_fn);",
        ),
        WidgetCatalogId::TabbedCommandBar => Some(
            "let desc = TabbedCommandBarDesc::new(rect, tabs).with_selected_index(0);\n\
             let out = emit_tabbed_command_bar_with_shaper(node, &desc, ctrl, shape_fn);",
        ),
        _ => None,
    }
}

/// 渲染该分类下组件的真实交互舞台；已处理返回 `true`，否则返回 `false` 走默认回退。
pub fn render(ctx: &mut DemoCtx<'_, '_>, id: WidgetCatalogId) -> bool {
    if !matches!(
        id,
        WidgetCatalogId::MenuBar
            | WidgetCatalogId::MenuFlyout
            | WidgetCatalogId::ContextMenu
            | WidgetCatalogId::CommandBar
            | WidgetCatalogId::CommandBarFlyout
            | WidgetCatalogId::AppBarButton
            | WidgetCatalogId::AppBarToggleButton
            | WidgetCatalogId::AppBarSeparator
            | WidgetCatalogId::CommandPalette
            | WidgetCatalogId::StatusBar
            | WidgetCatalogId::ShortcutBar
            | WidgetCatalogId::ShortcutHint
            | WidgetCatalogId::ShortcutManager
            | WidgetCatalogId::AppBarElementContainer
            | WidgetCatalogId::SplitMenuFlyoutItem
            | WidgetCatalogId::TabbedCommandBar
    ) {
        return false;
    }

    let rect = ctx.rect;
    let palette = *ctx.canvas.palette;
    let clicks = ctx.state.sandbox.get_clicks(id);
    let title_text = if clicks > 0 {
        format!(
            "{} • {} {}",
            id.module_name(),
            clicks,
            ctx.state.locale.pick("clicks", "次点击")
        )
    } else {
        id.module_name().to_owned()
    };

    ctx.canvas.text(
        &title_text,
        Rect::new(
            rect.origin.x + 16.0,
            rect.origin.y + 12.0,
            rect.size.x - 32.0,
            18.0,
        ),
        11.0,
        palette.text_muted,
        AlignX::Start,
        AlignY::Top,
    );

    let stage = Rect::new(
        rect.origin.x + 20.0,
        rect.origin.y + 42.0,
        (rect.size.x - 40.0).max(40.0),
        (rect.size.y - 66.0).max(40.0),
    );
    ctx.state.sandbox.set_stage_rect(id, stage);

    let node = ctx.part(1);
    let checked = ctx.state.sandbox.get_toggle(id);
    let selected_idx = ctx.state.sandbox.get_selected(id);
    let base_state = ctx
        .canvas
        .control_state(node, false, checked || selected_idx > 0);

    match id {
        WidgetCatalogId::MenuBar => {
            render_menu_bar(ctx, id, node, stage, base_state, selected_idx);
        }
        WidgetCatalogId::MenuFlyout => {
            render_menu_flyout(ctx, id, node, stage, base_state);
        }
        WidgetCatalogId::ContextMenu => {
            render_context_menu(ctx, id, node, stage, base_state, selected_idx);
        }
        WidgetCatalogId::CommandBar => {
            render_command_bar(ctx, id, node, stage, base_state, checked);
        }
        WidgetCatalogId::CommandBarFlyout => {
            render_command_bar_flyout(ctx, id, node, stage, base_state);
        }
        WidgetCatalogId::AppBarButton => {
            render_app_bar_button(ctx, id, node, stage, base_state);
        }
        WidgetCatalogId::AppBarToggleButton => {
            render_app_bar_toggle_button(ctx, id, node, stage, base_state, checked);
        }
        WidgetCatalogId::AppBarSeparator => {
            render_app_bar_separator(ctx, id, node, stage);
        }
        WidgetCatalogId::CommandPalette => {
            render_command_palette(ctx, id, node, stage, base_state, selected_idx);
        }
        WidgetCatalogId::StatusBar => {
            render_status_bar(ctx, id, node, stage);
        }
        WidgetCatalogId::ShortcutBar => {
            render_shortcut_bar(ctx, id, node, stage, base_state);
        }
        WidgetCatalogId::ShortcutHint => {
            render_shortcut_hint(ctx, id, node, stage, base_state);
        }
        WidgetCatalogId::ShortcutManager => {
            render_shortcut_manager(ctx, id, node, stage, base_state);
        }
        WidgetCatalogId::AppBarElementContainer => {
            render_app_bar_element_container(ctx, id, node, stage, base_state);
        }
        WidgetCatalogId::SplitMenuFlyoutItem => {
            render_split_menu_flyout_item(ctx, id, node, stage, base_state);
        }
        WidgetCatalogId::TabbedCommandBar => {
            render_tabbed_command_bar(ctx, id, node, stage, base_state);
        }
        _ => return false,
    }

    true
}

fn render_menu_bar(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    node: u64,
    stage: Rect,
    base_state: ControlState,
    selected_idx: usize,
) {
    let disabled = ctx.knob_on(0);
    let open_knob = knob_usize(ctx, 1);
    let item_padding = ctx.knob(2).clamp(6.0, 20.0);

    let labels = ["File", "Edit", "View"];
    let mut desc = MenuBarDesc::new(
        Rect::new(stage.origin.x, stage.origin.y, stage.size.x, MENUBAR_HEIGHT),
        vec![
            MenuBarItem::new(1, "File"),
            MenuBarItem::new(2, "Edit"),
            MenuBarItem::new(3, "View"),
        ],
    );
    desc.item_padding = item_padding;

    let mut mb_state = MenuBarState::new();
    let open_target = if open_knob > 0 {
        Some((open_knob - 1).min(labels.len() - 1))
    } else if selected_idx > 0 {
        Some(selected_idx % labels.len())
    } else {
        None
    };
    if let Some(idx) = open_target {
        mb_state.open(idx);
    }

    let widths: Vec<f32> = labels
        .iter()
        .enumerate()
        .map(|(i, _)| desc.item_width(i, None))
        .collect();
    let rects = desc.layout(&widths);
    let tokens = MenuBarTokens::standard();
    let mut out = emit_menubar(&desc, tokens);

    for (idx, (item_r, _)) in rects.iter().enumerate() {
        let item_node = ctx.part(10 + idx as u16);
        let item_state = ctx.canvas.control_state(
            item_node,
            disabled || base_state.disabled,
            open_target == Some(idx),
        );
        let (quads, _) =
            ctx.canvas
                .layout_text(labels[idx], *item_r, 13.0, AlignX::Center, AlignY::Center);
        let item_out =
            emit_menubar_item(&desc, &mb_state, idx, *item_r, item_state, &quads, tokens);
        if let Some(mut hit) = item_out.hit.clone() {
            hit.node = item_node;
            out.sub_hits.push(hit);
        }
        if let Some(a11y) = item_out.a11y.clone() {
            out.sub_a11y.push((item_node, a11y));
        }
        out.append_child_primitives(item_out);
    }

    ctx.canvas.widget_output(id, node, &out);
}

fn render_menu_flyout(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    node: u64,
    stage: Rect,
    base_state: ControlState,
) {
    let disabled = ctx.knob_on(0);
    let highlight_choice = knob_usize(ctx, 1);
    let show_icons = ctx.knob_on(2);

    let mut open_item = MenuItem::action("Open").with_shortcut("Ctrl+O");
    let mut save_item = MenuItem::action("Save").with_shortcut("Ctrl+S");
    let mut delete_item = MenuItem::action("Delete").danger(true);
    if show_icons {
        open_item = open_item.with_widget_icon(WidgetIcon::Vector(ShellIcon::Layers));
        save_item = save_item.checked(true);
        delete_item = delete_item.with_widget_icon(WidgetIcon::Vector(ShellIcon::Close));
    }

    let items = vec![open_item, MenuItem::separator(), save_item, delete_item];
    let menu_w = stage.size.x.min(240.0);
    let mut desc = MenuDesc::new(
        Rect::new(stage.origin.x, stage.origin.y, menu_w, stage.size.y),
        items,
    );
    desc.rect.size.y = desc.content_height().min(stage.size.y);

    let mut menu_state = MenuState::new();
    menu_state.highlighted = Some(match highlight_choice {
        0 => 0,
        1 => 2,
        _ => 3,
    });

    let control = ControlState {
        disabled: disabled || base_state.disabled,
        ..base_state
    };
    let row_phases: Vec<PointerPhase> = (0..desc.items.len())
        .map(|idx| row_pointer_phase(ctx, menu_item_node(node, idx), control.disabled))
        .collect();

    let mut text_ctx = ctx.canvas.text_ctx(1);
    let (mut out, _) = emit_menu_with_text_ctx(
        node,
        node,
        &desc,
        &menu_state,
        control,
        &row_phases,
        13.0,
        &mut text_ctx,
    );
    out.flatten_overlays_for_preview();
    ctx.canvas.widget_output(id, node, &out);
}

fn render_context_menu(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    node: u64,
    stage: Rect,
    base_state: ControlState,
    selected_idx: usize,
) {
    let disabled = ctx.knob_on(0);
    let density = knob_usize(ctx, 1);
    let anchor_corner = knob_usize(ctx, 2);

    let items = vec![
        MenuItem::action("Cut").with_shortcut("Ctrl+X"),
        MenuItem::action("Copy").with_shortcut("Ctrl+C"),
        MenuItem::separator(),
        MenuItem::action("Paste").with_shortcut("Ctrl+V"),
    ];
    let base_rect = Rect::new(stage.origin.x, stage.origin.y, 210.0, 0.0);
    let raw_desc = if density == 0 {
        MenuDesc::new(base_rect, items)
    } else {
        MenuDesc::context_menu(base_rect, items)
    };

    let anchor = if anchor_corner == 0 {
        Vec2::new(stage.origin.x + 8.0, stage.origin.y + 8.0)
    } else {
        Vec2::new(stage.max().x - 8.0, stage.max().y - 8.0)
    };

    let mut context = ContextMenuState::new();
    context.open_at(anchor, node, None);
    let selectable_rows = [0usize, 1, 3];
    context.menu.highlighted = Some(selectable_rows[selected_idx % selectable_rows.len()]);

    let placed = context.desc_at_auto_width(raw_desc, 180.0, 240.0, stage);
    let control = ControlState {
        disabled: disabled || base_state.disabled,
        ..base_state
    };
    let row_phases: Vec<PointerPhase> = (0..placed.items.len())
        .map(|idx| row_pointer_phase(ctx, menu_item_node(node, idx), control.disabled))
        .collect();

    let mut text_ctx = ctx.canvas.text_ctx(1);
    let (mut out, _) = emit_menu_with_text_ctx(
        node,
        node,
        &placed,
        &context.menu,
        control,
        &row_phases,
        13.0,
        &mut text_ctx,
    );
    out.flatten_overlays_for_preview();
    ctx.canvas.widget_output(id, node, &out);
}

fn render_command_bar(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    node: u64,
    stage: Rect,
    base_state: ControlState,
    checked: bool,
) {
    let disabled = ctx.knob_on(0);
    let overflow_open = ctx.knob_on(1);
    let bar_w = ctx.knob(2).clamp(140.0, 360.0).min(stage.size.x);

    let bar_r = Rect::new(stage.origin.x, stage.origin.y, bar_w, TOOLBAR_HEIGHT);
    let desc = ToolbarDesc::new(
        bar_r,
        vec![
            ToolbarItem::button(1, "Bold"),
            ToolbarItem::toggle(2, "Italic"),
            ToolbarItem::separator(),
            ToolbarItem::button(3, "Link"),
            ToolbarItem::button(4, "Share"),
            ToolbarItem::button(5, "Pin"),
        ],
    );
    let mut tb_state = ToolbarState::new();
    if checked {
        tb_state.toggle(2);
    }
    tb_state.overflow_open = overflow_open;

    let layout = desc.layout();
    let tokens = ToolbarTokens::standard();
    let mut out = emit_toolbar(&desc, tokens);
    let short_marks = ["B", "I", "", "L", "S", "P"];

    for (idx, rect_opt) in layout.rects.iter().enumerate() {
        let Some(item_r) = rect_opt else {
            continue;
        };
        let item_node = ctx.part(10 + idx as u16);
        let is_on = desc
            .items
            .get(idx)
            .is_some_and(|item| tb_state.is_on(item.id));
        let item_state =
            ctx.canvas
                .control_state(item_node, disabled || base_state.disabled, is_on);
        let mark = short_marks.get(idx).copied().unwrap_or("");
        let (quads, _) = if mark.is_empty() {
            (Vec::new(), Rect::ZERO)
        } else {
            ctx.canvas
                .layout_text(mark, *item_r, 13.0, AlignX::Center, AlignY::Center)
        };
        let item_out =
            emit_toolbar_item(&desc, &tb_state, idx, *item_r, item_state, &quads, tokens);
        if let Some(mut hit) = item_out.hit.clone() {
            hit.node = item_node;
            out.sub_hits.push(hit);
        }
        if let Some(a11y) = item_out.a11y.clone() {
            out.sub_a11y.push((item_node, a11y));
        }
        out.append_child_primitives(item_out);
    }

    if let Some(overflow_r) = layout.overflow {
        let ov_node = ctx.part(50);
        let ov_state =
            ctx.canvas
                .control_state(ov_node, disabled || base_state.disabled, overflow_open);
        let ov_out = emit_toolbar_overflow(ov_node, overflow_r, ov_state, tokens, desc.z);
        if let Some(mut hit) = ov_out.hit.clone() {
            hit.node = ov_node;
            out.sub_hits.push(hit);
        }
        if let Some(a11y) = ov_out.a11y.clone() {
            out.sub_a11y.push((ov_node, a11y));
        }
        out.append_child_primitives(ov_out);
    }

    if tb_state.overflow_open {
        let menu_out = emit_toolbar_overflow_menu(&desc, &layout, &tb_state, tokens);
        out.overlays.extend(menu_out.overlays);
    }
    out.flatten_overlays_for_preview();
    ctx.canvas.widget_output(id, node, &out);
}

fn render_command_bar_flyout(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    node: u64,
    stage: Rect,
    base_state: ControlState,
) {
    let disabled = ctx.knob_on(0);
    let item_count = knob_usize(ctx, 1).clamp(1, 5);
    let show_more = ctx.knob_on(2);

    let cb_w = stage.size.x.min(260.0);
    let cb_r = Rect::new(stage.origin.x, stage.origin.y, cb_w, 44.0);
    let mut desc = CommandBarFlyoutDesc::new(cb_r)
        .with_items(item_count)
        .disabled(disabled || base_state.disabled);
    if !show_more {
        desc = desc.without_more();
    }

    let marks = ["B", "I", "U", "S", "K"];
    let mut glyphs = Vec::new();
    for (index, mark) in marks.iter().take(item_count).enumerate() {
        let item_r = desc.item_rect(index);
        if item_r.width() > 0.0 {
            let (q, _) = ctx
                .canvas
                .layout_text(mark, item_r, 11.0, AlignX::Center, AlignY::Center);
            glyphs.extend(q);
        }
    }
    if show_more {
        let (q, _) = ctx.canvas.layout_text(
            "...",
            desc.more_rect(),
            11.0,
            AlignX::Center,
            AlignY::Center,
        );
        glyphs.extend(q);
    }

    let control = ControlState {
        disabled: disabled || base_state.disabled,
        ..base_state
    };
    let out = emit_command_bar_flyout(node, &desc, control, &mut glyphs);
    ctx.canvas.widget_output(id, node, &out);
}

fn render_app_bar_button(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    node: u64,
    stage: Rect,
    base_state: ControlState,
) {
    let disabled = ctx.knob_on(0);
    let glyph_idx = knob_usize(ctx, 1);
    let radius = ctx.knob(2).clamp(0.0, 8.0);

    let (glyph_text, label) = match glyph_idx {
        1 => ("*", "Favorite"),
        2 => ("E", "Edit"),
        _ => ("+", "Add"),
    };

    let ab_r = Rect::new(
        stage.origin.x + 8.0,
        stage.origin.y + 8.0,
        APP_BAR_ITEM_SIZE,
        APP_BAR_ITEM_SIZE,
    );
    let mut desc = AppBarButtonDesc::new(ab_r, label).disabled(disabled || base_state.disabled);
    desc.radius = radius;

    let (mut glyphs, _) =
        ctx.canvas
            .layout_text(glyph_text, ab_r, 14.0, AlignX::Center, AlignY::Center);
    let control = ControlState {
        disabled: disabled || base_state.disabled,
        ..base_state
    };
    let out = emit_app_bar_button(node, &desc, control, &mut glyphs);
    ctx.canvas.widget_output(id, node, &out);
}

fn render_app_bar_toggle_button(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    node: u64,
    stage: Rect,
    base_state: ControlState,
    sandbox_toggled: bool,
) {
    let disabled = ctx.knob_on(0);
    let is_checked = ctx.knob_on(1) != sandbox_toggled;
    let radius = ctx.knob(2).clamp(0.0, 8.0);

    let at_r = Rect::new(
        stage.origin.x + 8.0,
        stage.origin.y + 8.0,
        APP_BAR_ITEM_SIZE,
        APP_BAR_ITEM_SIZE,
    );
    let mut desc = AppBarToggleButtonDesc::new(at_r, "Bold", is_checked)
        .disabled(disabled || base_state.disabled);
    desc.radius = radius;

    let (mut glyphs, _) = ctx
        .canvas
        .layout_text("B", at_r, 13.0, AlignX::Center, AlignY::Center);
    let control = ControlState {
        disabled: disabled || base_state.disabled,
        selected: is_checked,
        ..base_state
    };
    let out = emit_app_bar_toggle_button(node, &desc, control, &mut glyphs);
    ctx.canvas.widget_output(id, node, &out);
}

fn render_app_bar_separator(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    node: u64,
    stage: Rect,
) {
    let height = ctx.knob(0).clamp(16.0, 48.0).min(stage.size.y);
    let slot_w = ctx.knob(1).clamp(5.0, 21.0);
    let sep_r = Rect::new(stage.origin.x + 24.0, stage.origin.y + 8.0, slot_w, height);
    let desc = AppBarSeparatorDesc::vertical(sep_r);
    let out = emit_app_bar_separator(&desc);
    ctx.canvas.widget_output(id, node, &out);
}

fn render_command_palette(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    node: u64,
    stage: Rect,
    base_state: ControlState,
    selected_idx: usize,
) {
    let is_open = ctx.knob_on(0);
    let filter_idx = knob_usize(ctx, 1);
    let max_rows = knob_usize(ctx, 2).clamp(2, 5);

    let mut desc = CommandPaletteDesc::new(stage);
    desc.max_rows = max_rows;

    let mut palette = CommandPaletteState::new(vec![
        Command::new(1, "Open File", "File").with_shortcut("Ctrl+O"),
        Command::new(2, "Save Workspace", "File").with_shortcut("Ctrl+S"),
        Command::new(3, "Rebuild Workspace", "Build").with_shortcut("Ctrl+B"),
        Command::new(4, "Toggle Sidebar", "View").with_shortcut("Ctrl+\\"),
        Command::new(5, "View Logs", "View").with_shortcut("Ctrl+L"),
    ]);
    if is_open {
        palette.open();
    }
    let query = match filter_idx {
        1 => "File",
        2 => "Build",
        3 => "View",
        _ => "",
    };
    if !query.is_empty() {
        palette.set_query(query);
    }

    let visible = palette.visible_results(&desc);
    if !visible.is_empty() {
        palette.selected = selected_idx % visible.len();
    }

    let tokens = CommandPaletteTokens::standard();
    let mut out = emit_command_palette(&desc, &palette, tokens);

    let input_r = desc.input_rect();
    let input_text = if palette.query.is_empty() {
        desc.placeholder.as_str()
    } else {
        palette.query.as_str()
    };
    let input_text_rect = Rect::new(
        input_r.origin.x + 12.0,
        input_r.origin.y,
        (input_r.size.x - 24.0).max(0.0),
        input_r.size.y,
    );
    let (input_quads, _) = ctx.canvas.layout_text(
        input_text,
        input_text_rect,
        13.0,
        AlignX::Start,
        AlignY::Center,
    );
    let input_color = if palette.query.is_empty() {
        tokens.hint
    } else {
        tokens.text
    };
    unbound_widgets::primitive::glyphs(
        &input_quads,
        input_color,
        desc.z + 1,
        &mut out.primitives,
        &mut out.payloads,
    );

    if is_open {
        let row_ctrls: Vec<_> = (0..visible.len())
            .map(|vis_idx| {
                let row_node = ctx.part(10 + vis_idx as u16);
                let ctrl = ctx.canvas.control_state(
                    row_node,
                    base_state.disabled,
                    vis_idx == palette.selected,
                );
                (row_node, ctrl)
            })
            .collect();
        let mut text_ctx = ctx.canvas.text_ctx(1);
        for (vis_idx, &(row_node, row_ctrl)) in row_ctrls.iter().enumerate() {
            let row_out = emit_command_row_with_text_ctx(
                &desc,
                &palette,
                vis_idx,
                row_ctrl,
                13.0,
                tokens,
                &mut text_ctx,
            );
            if let Some(mut hit) = row_out.hit.clone() {
                hit.node = row_node;
                out.sub_hits.push(hit);
            }
            if let Some(a11y) = row_out.a11y.clone() {
                out.sub_a11y.push((row_node, a11y));
            }
            out.append_child_primitives(row_out);
        }
    }

    ctx.canvas.widget_output(id, node, &out);
}

fn render_status_bar(ctx: &mut DemoCtx<'_, '_>, id: WidgetCatalogId, node: u64, stage: Rect) {
    let padding = ctx.knob(0).clamp(4.0, 20.0);
    let show_right = ctx.knob_on(1);
    let show_middle = ctx.knob_on(2);

    let mut segments = vec![StatusSegment::left(1, "Ready")];
    if show_middle {
        segments.push(StatusSegment::left(2, "Ln 42, Col 8"));
    }
    if show_right {
        segments.push(StatusSegment::right(3, "Vulkan 1.3"));
    }

    let bar_r = Rect::new(stage.origin.x, stage.origin.y + 12.0, stage.size.x, 28.0);
    let mut desc = StatusBarDesc::new(bar_r, segments);
    desc.padding = padding;

    let tokens = ToolbarTokens::standard();
    let mut out = emit_status_bar(&desc, tokens);
    let widths = desc.widths();
    let rects = desc.layout(&widths);

    for (idx, seg_r_opt) in rects.into_iter().enumerate() {
        let Some(seg_r) = seg_r_opt else {
            continue;
        };
        let Some(segment) = desc.segments.get(idx) else {
            continue;
        };
        let text_r = Rect::new(
            seg_r.origin.x + desc.padding,
            seg_r.origin.y,
            (seg_r.size.x - desc.padding * 2.0).max(0.0),
            seg_r.size.y,
        );
        let (quads, _) =
            ctx.canvas
                .layout_text(&segment.label, text_r, 11.5, AlignX::Start, AlignY::Center);
        let seg_out = emit_status_segment(&desc, seg_r, segment, &quads, tokens);
        if let Some(a11y) = seg_out.a11y.clone() {
            out.sub_a11y.push((ctx.part(10 + idx as u16), a11y));
        }
        out.append_child_primitives(seg_out);
    }

    ctx.canvas.widget_output(id, node, &out);
}

fn render_shortcut_bar(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    node: u64,
    stage: Rect,
    base_state: ControlState,
) {
    let disabled = ctx.knob_on(0);
    let dialect = if knob_usize(ctx, 1) == 1 {
        KeyDisplayDialect::MacOs
    } else {
        KeyDisplayDialect::Windows
    };
    let bar_w = ctx.knob(2).clamp(140.0, 420.0).min(stage.size.x);
    let overflow_open = ctx.knob_on(3);

    let sb_r = Rect::new(stage.origin.x, stage.origin.y, bar_w, 34.0);
    let entries = vec![
        ShortcutEntry::new("search", "Search", "Ctrl+K").with_short_label("Find"),
        ShortcutEntry::new("capture", "Capture", "F11"),
        ShortcutEntry::new("inspect", "Inspector", "F12"),
        ShortcutEntry::new("palette", "Commands", "Ctrl+Shift+P"),
    ];
    let desc = ShortcutBarDesc::new(sb_r, entries)
        .with_dialect(dialect)
        .with_viewport(stage);
    let sb_state = ShortcutBarState {
        overflow_open,
        ..ShortcutBarState::default()
    };
    let control = ControlState {
        disabled: disabled || base_state.disabled,
        ..base_state
    };

    let mut text_ctx = ctx.canvas.text_ctx(1);
    let mut out =
        emit_shortcut_bar_with_state(node, &desc, control, &sb_state, Some(&mut text_ctx));
    out.flatten_overlays_for_preview();
    ctx.canvas.widget_output(id, node, &out);
}

fn render_shortcut_hint(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    node: u64,
    stage: Rect,
    base_state: ControlState,
) {
    let dialect = if knob_usize(ctx, 0) == 1 {
        KeyDisplayDialect::MacOs
    } else {
        KeyDisplayDialect::Windows
    };
    let size = match knob_usize(ctx, 1) {
        0 => KbdSize::Xs,
        2 => KbdSize::Md,
        _ => KbdSize::Sm,
    };
    let variant = match knob_usize(ctx, 2) {
        1 => KbdVariant::Outline,
        2 => KbdVariant::Solid,
        _ => KbdVariant::Subtle,
    };
    let avail_w = ctx.knob(3).clamp(40.0, 240.0).min(stage.size.x);

    let hint_r = Rect::new(
        stage.origin.x + 8.0,
        stage.origin.y + 12.0,
        avail_w,
        size.height(),
    );
    let desc = ShortcutHintDesc::parse(hint_r, "Ctrl+Shift+P / Alt+Enter")
        .unwrap_or_else(|_| ShortcutHintDesc::default_parity(hint_r))
        .with_dialect(dialect)
        .with_size(size)
        .with_variant(variant)
        .with_available_width(Some(avail_w));

    let mut text_ctx = ctx.canvas.text_ctx(1);
    let out = emit_shortcut_hint(node, &desc, base_state, Some(&mut text_ctx));
    ctx.canvas.widget_output(id, node, &out);
}

fn render_shortcut_manager(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    node: u64,
    stage: Rect,
    base_state: ControlState,
) {
    let device_filter = match knob_usize(ctx, 0) {
        1 => DeviceFilter::Keyboard,
        2 => DeviceFilter::Mouse,
        3 => DeviceFilter::Wheel,
        _ => DeviceFilter::All,
    };
    let dialect = if knob_usize(ctx, 1) == 1 {
        KeyDisplayDialect::MacOs
    } else {
        KeyDisplayDialect::Windows
    };
    let max_rows = knob_usize(ctx, 2).clamp(3, 8);

    let mut desc = ShortcutManagerDesc::new(stage).with_dialect(dialect);
    desc.max_visible_rows = max_rows;

    let mgr_state = unbound_widgets::ShortcutManagerState {
        device_filter,
        ..Default::default()
    };

    let reg = CommandRegistry::with_builtin_defaults();
    let ov = KeymapOverrides::new();
    let mut text_ctx = ctx.canvas.text_ctx(1);
    let out = emit_shortcut_manager(
        node,
        &desc,
        &mgr_state,
        &reg,
        &ov,
        base_state,
        &mut text_ctx,
    );
    ctx.canvas.widget_output(id, node, &out);
}

fn render_app_bar_element_container(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    node: u64,
    stage: Rect,
    base_state: ControlState,
) {
    let disabled = ctx.knob_on(0);
    let selected = ctx.knob_on(1);
    let label = match knob_usize(ctx, 2) {
        1 => "Zoom: 100%",
        2 => "Branch: main",
        _ => "Status: Ready",
    };

    let slot_r = Rect::new(
        stage.origin.x + 8.0,
        stage.origin.y + 8.0,
        stage.size.x.min(180.0),
        36.0,
    );
    let desc = AppBarElementContainerDesc::new(slot_r, label);
    let control = ControlState {
        disabled: disabled || base_state.disabled,
        selected: selected || base_state.selected,
        ..base_state
    };
    let out =
        emit_app_bar_element_container_with_shaper(node, &desc, control, |text, origin, size| {
            ctx.canvas.shape(text, origin, size)
        });
    ctx.canvas.widget_output(id, node, &out);
}

fn render_split_menu_flyout_item(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    node: u64,
    stage: Rect,
    base_state: ControlState,
) {
    let disabled = ctx.knob_on(0);
    let selected = ctx.knob_on(1);
    let show_shortcut = ctx.knob_on(2);

    let item_r = Rect::new(
        stage.origin.x + 8.0,
        stage.origin.y + 8.0,
        stage.size.x.min(260.0),
        36.0,
    );
    let mut desc = SplitMenuFlyoutItemDesc::new(item_r, "Export");
    if show_shortcut {
        desc = desc.with_shortcut_str("Ctrl+Shift+E");
    }

    let control = ControlState {
        disabled: disabled || base_state.disabled,
        selected: selected || base_state.selected,
        ..base_state
    };
    let out =
        emit_split_menu_flyout_item_with_shaper(node, &desc, control, |text, origin, size| {
            ctx.canvas.shape(text, origin, size)
        });
    ctx.canvas.widget_output(id, node, &out);
}

fn render_tabbed_command_bar(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    node: u64,
    stage: Rect,
    base_state: ControlState,
) {
    let disabled = ctx.knob_on(0);
    let active_tab = knob_usize(ctx, 1).min(2);
    let selected_border = ctx.knob_on(2);

    let tcb_r = Rect::new(
        stage.origin.x,
        stage.origin.y + 4.0,
        stage.size.x.min(340.0),
        stage.size.y.min(76.0),
    );
    let desc = TabbedCommandBarDesc::new(
        tcb_r,
        vec![
            TabbedCommandBarTab::new("Home", vec!["Copy".to_owned(), "Paste".to_owned()]),
            TabbedCommandBarTab::new("Insert", vec!["Table".to_owned(), "Image".to_owned()]),
            TabbedCommandBarTab::new("View", vec!["Zoom".to_owned(), "Grid".to_owned()]),
        ],
    )
    .with_selected_index(active_tab);

    let control = ControlState {
        disabled: disabled || base_state.disabled,
        selected: selected_border || base_state.selected,
        ..base_state
    };
    let out = emit_tabbed_command_bar_with_shaper(node, &desc, control, |text, origin, size| {
        ctx.canvas.shape(text, origin, size)
    });
    ctx.canvas.widget_output(id, node, &out);
}

/// 将滑块或分段旋钮的浮点值安全转换为非负整数索引。
fn knob_usize(ctx: &DemoCtx<'_, '_>, index: usize) -> usize {
    let val = ctx.knob(index).round();
    if val <= 0.0 || !val.is_finite() {
        0
    } else {
        val as usize
    }
}

/// 解析多行菜单项对应的指针交互阶段。
fn row_pointer_phase(ctx: &DemoCtx<'_, '_>, item_node: u64, disabled: bool) -> PointerPhase {
    if disabled {
        PointerPhase::Idle
    } else if ctx.canvas.pressed(item_node) {
        PointerPhase::Pressed
    } else if ctx.canvas.hovered(item_node) {
        PointerPhase::Hovered
    } else {
        PointerPhase::Idle
    }
}
