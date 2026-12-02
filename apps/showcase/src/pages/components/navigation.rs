//! `navigation` 分类组件的真实交互示例、专属旋钮与 API 代码片段。
//! lang-allow: bilingual showcase labels and widget API snippets

use unbound_math::Rect;
use unbound_widgets::address_bar::{
    compute_layout, emit_address_bar, AddressBarChromeStyle, AddressBarDesc, AddressBarState,
    ADDRESS_BAR_HEIGHT,
};
use unbound_widgets::breadcrumb::{
    emit_crumb, emit_crumb_ellipsis, emit_crumb_separator, BreadcrumbDesc, BreadcrumbState,
    BreadcrumbTokens, Crumb,
};
use unbound_widgets::frame::{emit_frame_with_shaper, FrameDesc};
use unbound_widgets::navigation_view::{
    emit_navigation_view, navigation_view_row_node, NavigationViewBackButtonVisible,
    NavigationViewDesc, NavigationViewItem, NavigationViewMenuItem, NavigationViewPaneDisplayMode,
    NavigationViewState, NAVIGATION_VIEW_OPEN_PANE_LENGTH, NAVIGATION_VIEW_PANE_TOGGLE_ID,
};
use unbound_widgets::pagination::{emit_pagination, PaginationDesc, PaginationStyle};
use unbound_widgets::pivot::{emit_pivot_item, PivotDesc, PIVOT_HEIGHT};
use unbound_widgets::segmented::{
    emit_segmented_frame, emit_segmented_segment, SegmentedDesc, SegmentedTokens,
};
use unbound_widgets::step_bar_wizard::{emit_step_bar_wizard_with_shaper, StepBarWizardDesc};
use unbound_widgets::tabs::{
    emit_tabs_with_control_states, tab_add_node, tab_close_node, tab_item_node, TabViewStyle,
    TabWidthMode, TabsDesc, TabsState,
};
use unbound_widgets::title_bar_widget::{emit_title_bar_widget_with_shaper, TitleBarWidgetDesc};
use unbound_widgets::{ControlState, PointerPhase, ShellIcon, WidgetCatalogId, WidgetOutput};

use crate::canvas::{AlignX, AlignY};
use crate::pages::{DemoCtx, KnobSpec};

const KNOBS_NAVIGATION_VIEW: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::segmented("PaneMode", &["Left", "Top", "Compact", "Minimal"], 0),
    KnobSpec::toggle("Settings", true),
    KnobSpec::toggle("Search", false),
    KnobSpec::toggle("BackButton", false),
];

const KNOBS_TAB_VIEW: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::segmented("Style", &["Standard", "ShellChrome"], 0),
    KnobSpec::segmented("WidthMode", &["Fixed", "Adaptive"], 0),
    KnobSpec::toggle("Closable", true),
    KnobSpec::toggle("Addable", true),
];

const KNOBS_PIVOT: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::slider("Gap", 0.0, 24.0, 4.0, 12.0, "px"),
    KnobSpec::slider("Indicator", 1.0, 5.0, 1.0, 2.0, "px"),
];

const KNOBS_BREADCRUMB_BAR: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::slider("Gap", 2.0, 16.0, 2.0, 6.0, "px"),
    KnobSpec::toggle("CompactWidth", false),
];

const KNOBS_SELECTOR_BAR: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::toggle("DisableLast", false),
    KnobSpec::toggle("Compact", false),
];

const KNOBS_PIPS_PAGER: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::segmented("Style", &["Numbers", "Dots"], 0),
    KnobSpec::segmented("TotalPages", &["5", "12", "24"], 1),
];

const KNOBS_ADDRESS_BAR: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::segmented("Chrome", &["Pill", "Outlined"], 0),
    KnobSpec::toggle("NavButtons", true),
    KnobSpec::toggle("Refresh", true),
    KnobSpec::toggle("Search", false),
];

const KNOBS_FRAME: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::toggle("CanGoBack", true),
    KnobSpec::segmented("Page", &["Home", "Details", "Settings"], 0),
];

const KNOBS_TITLE_BAR: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::toggle("ShowSubtitle", true),
    KnobSpec::segmented("TitlePreset", &["Unbound App", "Document 1", "Settings"], 0),
];

const KNOBS_STEP_BAR_WIZARD: &[KnobSpec] = &[
    KnobSpec::toggle("Disabled", false),
    KnobSpec::segmented("ActiveStep", &["Step 1", "Step 2", "Step 3"], 1),
    KnobSpec::segmented("Steps", &["3 Steps", "4 Steps"], 0),
];

/// 返回该分类下各组件的专属属性旋钮；未覆盖时返回 `None` 走默认回退。
#[must_use]
pub const fn knobs_for(id: WidgetCatalogId) -> Option<&'static [KnobSpec]> {
    match id {
        WidgetCatalogId::NavigationView => Some(KNOBS_NAVIGATION_VIEW),
        WidgetCatalogId::TabView => Some(KNOBS_TAB_VIEW),
        WidgetCatalogId::Pivot => Some(KNOBS_PIVOT),
        WidgetCatalogId::BreadcrumbBar => Some(KNOBS_BREADCRUMB_BAR),
        WidgetCatalogId::SelectorBar => Some(KNOBS_SELECTOR_BAR),
        WidgetCatalogId::PipsPager => Some(KNOBS_PIPS_PAGER),
        WidgetCatalogId::AddressBar => Some(KNOBS_ADDRESS_BAR),
        WidgetCatalogId::Frame => Some(KNOBS_FRAME),
        WidgetCatalogId::TitleBar => Some(KNOBS_TITLE_BAR),
        WidgetCatalogId::StepBarWizard => Some(KNOBS_STEP_BAR_WIZARD),
        _ => None,
    }
}

/// 返回该分类下各组件的真实 API 示例代码；未覆盖时返回 `None` 走默认回退。
#[must_use]
pub const fn code_for(id: WidgetCatalogId) -> Option<&'static str> {
    match id {
        WidgetCatalogId::NavigationView => Some(
            "view.add(ui_key!(\"nav\"), NavigationViewDesc::new(rect, menu_items).pane_display_mode(NavigationViewPaneDisplayMode::Left));",
        ),
        WidgetCatalogId::TabView => Some(
            "view.add(ui_key!(\"tb\"), TabsDesc::new(rect, &[\"One\", \"Two\", \"Three\"]).with_addable(true));",
        ),
        WidgetCatalogId::Pivot => Some(
            "view.add(ui_key!(\"pivot\"), PivotDesc::new(rect, &[\"Overview\", \"Activity\", \"Settings\"]).with_selected(0));",
        ),
        WidgetCatalogId::BreadcrumbBar => Some(
            "view.add(ui_key!(\"bc\"), BreadcrumbDesc::new(rect, vec![Crumb::new(1, \"Root\"), Crumb::new(2, \"src\")]));",
        ),
        WidgetCatalogId::SelectorBar => Some(
            "view.add(ui_key!(\"seg\"), SegmentedDesc::new(rect, &[\"One\", \"Two\", \"Three\"]).with_selected(0));",
        ),
        WidgetCatalogId::PipsPager => {
            Some("view.add(ui_key!(\"pg\"), PaginationDesc::new(rect, 12, 1).dots());")
        }
        WidgetCatalogId::AddressBar => Some(
            "view.add(ui_key!(\"addr\"), AddressBarDesc::new(rect, vec![\"Workspace\".into(), \"Assets\".into()]));",
        ),
        WidgetCatalogId::Frame => Some(
            "view.add(ui_key!(\"fr\"), FrameDesc::new(rect, \"Home Page\", \"Navigation Frame Content\").with_can_go_back(true));",
        ),
        WidgetCatalogId::TitleBar => Some(
            "view.add(ui_key!(\"title\"), TitleBarWidgetDesc::new(rect, \"Unbound App\", \"Preview\"));",
        ),
        WidgetCatalogId::StepBarWizard => Some(
            "view.add(ui_key!(\"stepw\"), StepBarWizardDesc::new(rect, vec![\"Info\".into(), \"Config\".into(), \"Done\".into()], 1));",
        ),
        _ => None,
    }
}

/// 绘制组件卡片标题并返回舞台矩形、主节点 ID 与基础控件状态。
fn begin_stage(ctx: &mut DemoCtx<'_, '_>, id: WidgetCatalogId) -> (Rect, u64, ControlState) {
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
        id.module_name().to_string()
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

    let pad_x = 24.0_f32;
    let stage = Rect::new(
        rect.origin.x + pad_x,
        rect.origin.y + 42.0,
        (rect.size.x - pad_x * 2.0).max(40.0),
        (rect.size.y - 66.0).max(40.0),
    );
    ctx.state.sandbox.set_stage_rect(id, stage);

    let node = ctx.part(1);
    let checked = ctx.state.sandbox.get_toggle(id);
    let selected_idx = ctx.state.sandbox.get_selected(id);
    let selected = checked || selected_idx > 0;
    let mut state = ctx.canvas.control_state(node, false, selected);
    if ctx.knob_on(0) {
        state.disabled = true;
        state.phase = PointerPhase::Idle;
    }
    (stage, node, state)
}

/// 将分段旋钮的浮点索引安全转换为 `usize`。
fn knob_index(ctx: &DemoCtx<'_, '_>, index: usize) -> usize {
    ctx.knob(index).round().max(0.0) as usize
}

/// 渲染该分类下组件的真实交互舞台；已处理返回 `true`，否则返回 `false` 走默认回退。
pub fn render(ctx: &mut DemoCtx<'_, '_>, id: WidgetCatalogId) -> bool {
    match id {
        WidgetCatalogId::NavigationView => {
            let (stage, node, state) = begin_stage(ctx, id);
            render_navigation_view(ctx, id, stage, node, state);
            true
        }
        WidgetCatalogId::TabView => {
            let (stage, node, state) = begin_stage(ctx, id);
            render_tab_view(ctx, id, stage, node, state);
            true
        }
        WidgetCatalogId::Pivot => {
            let (stage, node, state) = begin_stage(ctx, id);
            render_pivot(ctx, id, stage, node, state);
            true
        }
        WidgetCatalogId::BreadcrumbBar => {
            let (stage, node, state) = begin_stage(ctx, id);
            render_breadcrumb_bar(ctx, id, stage, node, state);
            true
        }
        WidgetCatalogId::SelectorBar => {
            let (stage, node, state) = begin_stage(ctx, id);
            render_selector_bar(ctx, id, stage, node, state);
            true
        }
        WidgetCatalogId::PipsPager => {
            let (stage, node, state) = begin_stage(ctx, id);
            render_pips_pager(ctx, id, stage, node, state);
            true
        }
        WidgetCatalogId::AddressBar => {
            let (stage, node, state) = begin_stage(ctx, id);
            render_address_bar(ctx, id, stage, node, state);
            true
        }
        WidgetCatalogId::Frame => {
            let (stage, node, state) = begin_stage(ctx, id);
            render_frame(ctx, id, stage, node, state);
            true
        }
        WidgetCatalogId::TitleBar => {
            let (stage, node, state) = begin_stage(ctx, id);
            render_title_bar(ctx, id, stage, node, state);
            true
        }
        WidgetCatalogId::StepBarWizard => {
            let (stage, node, state) = begin_stage(ctx, id);
            render_step_bar_wizard(ctx, id, stage, node, state);
            true
        }
        _ => false,
    }
}

fn render_navigation_view(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    stage: Rect,
    node: u64,
    state: ControlState,
) {
    let selected_idx = ctx.state.sandbox.get_selected(id);
    let demo_ids = [1u64, 2, 3, 9];
    let selected_item_id = demo_ids[selected_idx % demo_ids.len()];
    let toggle_part = ctx.part(200);
    let hovered_item = if ctx.canvas.hovered(toggle_part) {
        Some(NAVIGATION_VIEW_PANE_TOGGLE_ID)
    } else {
        demo_ids
            .iter()
            .enumerate()
            .find(|(idx, _)| ctx.canvas.hovered(ctx.part(10 + *idx as u16)))
            .map(|(_, &item_id)| item_id)
    };

    let pane_mode = match knob_index(ctx, 1) {
        1 => NavigationViewPaneDisplayMode::Top,
        2 => NavigationViewPaneDisplayMode::LeftCompact,
        3 => NavigationViewPaneDisplayMode::LeftMinimal,
        _ => NavigationViewPaneDisplayMode::Left,
    };
    let settings_visible = ctx.knob_on(2);
    let show_search = ctx.knob_on(3);
    let show_back = ctx.knob_on(4);

    let mut desc = NavigationViewDesc::new(
        stage,
        vec![
            NavigationViewMenuItem::header("Workspace"),
            NavigationViewMenuItem::item(
                NavigationViewItem::new(1, "Home").with_icon(ShellIcon::Grid),
            ),
            NavigationViewMenuItem::item(
                NavigationViewItem::new(2, "Sessions")
                    .with_icon(ShellIcon::Bolt)
                    .with_info_badge("3"),
            ),
            NavigationViewMenuItem::separator(),
            NavigationViewMenuItem::item(
                NavigationViewItem::new(3, "Analytics").with_icon(ShellIcon::Chart),
            ),
        ],
    )
    .pane_display_mode(pane_mode)
    .open_pane_length(stage.size.x.clamp(180.0, NAVIGATION_VIEW_OPEN_PANE_LENGTH))
    .is_settings_visible(settings_visible)
    .is_back_button_visible(if show_back {
        NavigationViewBackButtonVisible::Visible
    } else {
        NavigationViewBackButtonVisible::Collapsed
    })
    .is_back_enabled(show_back)
    .selected_item(Some(selected_item_id))
    .hovered_item(hovered_item)
    .footer_menu_items(vec![NavigationViewMenuItem::item(
        NavigationViewItem::new(9, "Account").with_icon(ShellIcon::Sliders),
    )])
    .label("Component gallery NavigationView");

    if show_search {
        desc = desc.with_auto_suggest_box("Search menu...");
    }

    let mut nav_state = NavigationViewState::from_desc(&desc);
    nav_state.is_pane_open = ctx.state.sandbox.nav_demo_pane_open;
    nav_state.set_animations_enabled(false, &desc);
    let mut text_ctx = ctx.canvas.text_ctx(1);
    let mut nav_out = emit_navigation_view(node, &desc, state, &nav_state, &mut text_ctx);
    let toggle_raw = navigation_view_row_node(node, NAVIGATION_VIEW_PANE_TOGGLE_ID);
    for hit in &mut nav_out.output.sub_hits {
        if hit.node == toggle_raw {
            hit.node = toggle_part;
            continue;
        }
        for (idx, &item_id) in demo_ids.iter().enumerate() {
            if hit.node == navigation_view_row_node(node, item_id) {
                hit.node = ctx.part(10 + idx as u16);
                break;
            }
        }
    }
    ctx.canvas.widget_output(id, node, &nav_out.output);
}

fn render_tab_view(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    stage: Rect,
    node: u64,
    state: ControlState,
) {
    let selected_idx = ctx.state.sandbox.get_selected(id);
    let titles: Vec<&str> = ctx
        .state
        .sandbox
        .tab_view_tabs
        .iter()
        .map(String::as_str)
        .collect();
    let count = titles.len().max(1);
    let active = selected_idx.min(count - 1);

    let style = match knob_index(ctx, 1) {
        1 => TabViewStyle::ShellChrome,
        _ => TabViewStyle::Standard,
    };
    let width_mode = match knob_index(ctx, 2) {
        1 => TabWidthMode::adaptive_default(),
        _ => TabWidthMode::Fixed,
    };
    let closable = ctx.knob_on(3);
    let addable = ctx.knob_on(4);

    let mut desc = TabsDesc::new(
        Rect::new(
            stage.origin.x,
            stage.origin.y,
            stage.size.x,
            stage.size.y.min(36.0),
        ),
        &titles,
    )
    .with_style(style)
    .with_width_mode(width_mode)
    .with_addable(addable);
    desc.closable = closable;

    let tabs_state = TabsState::new(active);
    let tab_states: Vec<_> = (0..desc.count())
        .map(|idx| {
            ctx.canvas
                .control_state(ctx.part(10 + idx as u16), state.disabled, idx == active)
        })
        .collect();
    let close_states: Vec<_> = (0..desc.count())
        .map(|idx| {
            ctx.canvas
                .control_state(ctx.part(100 + idx as u16), state.disabled, false)
        })
        .collect();
    let add_state = ctx
        .canvas
        .control_state(ctx.part(200), state.disabled, false);

    let mut text_ctx = ctx.canvas.text_ctx(1);
    let mut out = emit_tabs_with_control_states(
        node,
        &desc,
        &tabs_state,
        &mut text_ctx,
        |idx| tab_states[idx],
        |idx| close_states[idx],
        add_state,
    );

    // 将内部子节点键映射为稳定的 `Target::Demo` 部件号，供 hover 与点击路由。
    let add_raw = tab_add_node(node);
    let add_part = ctx.part(200);
    for hit in &mut out.sub_hits {
        if hit.node == add_raw {
            hit.node = add_part;
            continue;
        }
        for idx in 0..desc.count() {
            if hit.node == tab_item_node(node, idx) {
                hit.node = ctx.part(10 + idx as u16);
                break;
            }
            if hit.node == tab_close_node(node, idx) {
                hit.node = ctx.part(100 + idx as u16);
                break;
            }
        }
    }
    ctx.canvas.widget_output(id, node, &out);
}

fn render_pivot(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    stage: Rect,
    node: u64,
    state: ControlState,
) {
    let labels = ["Overview", "Activity", "Settings"];
    let selected = ctx.state.sandbox.get_selected(id) % labels.len();
    let gap = ctx.knob(1).clamp(0.0, 24.0);
    let indicator_h = ctx.knob(2).clamp(1.0, 5.0);

    let mut desc = PivotDesc::new(
        Rect::new(
            stage.origin.x,
            stage.origin.y,
            stage.size.x.min(360.0),
            PIVOT_HEIGHT,
        ),
        &labels,
    )
    .with_item_widths(&[104.0, 96.0, 88.0])
    .with_gap(gap)
    .with_selected(selected);
    desc.indicator_height = indicator_h;

    let mut out = WidgetOutput::default();
    for (idx, label) in labels.iter().enumerate() {
        let item_node = ctx.part(10 + idx as u16);
        let item_state = ctx
            .canvas
            .control_state(item_node, state.disabled, idx == selected);
        let item_rect = desc.item_rect(idx);
        let (quads, _) =
            ctx.canvas
                .layout_text(label, item_rect, 14.0, AlignX::Center, AlignY::Center);
        let item = emit_pivot_item(item_node, &desc, idx, item_state, &quads);
        if let Some(mut hit) = item.hit.clone() {
            hit.node = item_node;
            out.sub_hits.push(hit);
        }
        if let Some(a11y) = item.a11y.clone() {
            out.sub_a11y.push((item_node, a11y));
        }
        out.append_child_primitives(item);
    }
    ctx.canvas.widget_output(id, node, &out);
}

fn render_breadcrumb_bar(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    stage: Rect,
    node: u64,
    state: ControlState,
) {
    let crumbs = vec![
        Crumb::new(1, "Root"),
        Crumb::new(2, "src"),
        Crumb::new(3, "main.rs"),
    ];
    let selected = ctx.state.sandbox.get_selected(id) % crumbs.len();
    let gap = ctx.knob(1).clamp(2.0, 16.0);
    let compact_width = ctx.knob_on(2);
    let bc_width = if compact_width {
        stage.size.x.min(150.0)
    } else {
        stage.size.x
    };

    let mut desc = BreadcrumbDesc::new(
        Rect::new(stage.origin.x, stage.origin.y, bc_width, 28.0),
        crumbs,
    );
    desc.gap = gap;

    let slots = desc.layout(&[44.0, 36.0, 68.0]);
    let tokens = BreadcrumbTokens::standard();
    let bc_state = BreadcrumbState::new();
    let mut out = WidgetOutput::default();
    for slot in &slots {
        if let Some(idx) = slot.crumb {
            let crumb_node = ctx.part(10 + idx as u16);
            let control = ctx
                .canvas
                .control_state(crumb_node, state.disabled, idx == selected);
            let label_text = desc.crumbs.get(idx).map_or("", |c| c.label.as_str());
            let (quads, _) =
                ctx.canvas
                    .layout_text(label_text, slot.rect, 13.0, AlignX::Center, AlignY::Center);
            let crumb = emit_crumb(&desc, slot, control, &quads, tokens);
            if let Some(mut hit) = crumb.hit.clone() {
                hit.node = crumb_node;
                out.sub_hits.push(hit);
            }
            if let Some(a11y) = crumb.a11y.clone() {
                out.sub_a11y.push((crumb_node, a11y));
            }
            out.append_child_primitives(crumb);
        } else {
            let ellipsis_node = ctx.part(200);
            let control = ctx
                .canvas
                .control_state(ellipsis_node, state.disabled, false);
            let ellipsis =
                emit_crumb_ellipsis(ellipsis_node, &desc, slot, &bc_state, control, tokens);
            out.append_child_primitives(ellipsis);
        }
        let sep = emit_crumb_separator(&desc, slot, tokens);
        out.append_child_primitives(sep);
    }
    ctx.canvas.widget_output(id, node, &out);
}

fn render_selector_bar(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    stage: Rect,
    node: u64,
    state: ControlState,
) {
    let labels = ["One", "Two", "Three"];
    let selected = ctx.state.sandbox.get_selected(id) % labels.len();
    let disable_last = ctx.knob_on(1);
    let compact = ctx.knob_on(2);
    let max_w = if compact { 220.0 } else { 320.0 };

    let ctrl_rect = Rect::new(
        stage.origin.x,
        stage.origin.y,
        stage.size.x.min(max_w),
        stage.size.y.min(36.0),
    );
    let desc = SegmentedDesc::new(ctrl_rect, &labels)
        .with_selected(selected)
        .with_disabled(2, disable_last);
    let tokens = SegmentedTokens::standard();
    let mut out = emit_segmented_frame(&desc, tokens);
    for (idx, label) in labels.iter().enumerate() {
        let seg_node = ctx.part(10 + idx as u16);
        let seg_disabled = state.disabled || desc.is_disabled(idx);
        let seg_state = ctx
            .canvas
            .control_state(seg_node, seg_disabled, idx == selected);
        let seg_r = desc.segment_rect(idx);
        let (quads, _) = ctx
            .canvas
            .layout_text(label, seg_r, 12.5, AlignX::Center, AlignY::Center);
        let seg = emit_segmented_segment(seg_node, &desc, idx, seg_state, &quads, tokens);
        if let Some(mut hit) = seg.hit.clone() {
            hit.node = seg_node;
            out.sub_hits.push(hit);
        }
        if let Some(a11y) = seg.a11y.clone() {
            out.sub_a11y.push((seg_node, a11y));
        }
        out.append_child_primitives(seg);
    }
    ctx.canvas.widget_output(id, node, &out);
}

fn render_pips_pager(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    stage: Rect,
    node: u64,
    state: ControlState,
) {
    let pg_r = Rect::new(
        stage.origin.x,
        stage.origin.y,
        stage.size.x.min(380.0),
        stage.size.y.min(36.0),
    );
    let style = match knob_index(ctx, 1) {
        1 => PaginationStyle::Dots,
        _ => PaginationStyle::Numbers,
    };
    let total_pages = match knob_index(ctx, 2) {
        0 => 5,
        2 => 24,
        _ => 12,
    };
    let current_page = ctx.state.sandbox.pips_page.clamp(1, total_pages);
    let desc = PaginationDesc::new(pg_r, total_pages, current_page).with_style(style);

    let mut glyphs = Vec::new();
    if style == PaginationStyle::Numbers {
        let slots = desc.visible_slots();
        let total_slots = 9usize;
        let gap = 5.0_f32;
        let pad = 4.0_f32;
        let slot_w = ((pg_r.width() - pad * 2.0 - gap * (total_slots - 1) as f32)
            / total_slots as f32)
            .max(18.0);
        let slot_h = (pg_r.height() - pad * 2.0).max(18.0);
        for idx in 0..total_slots {
            let r = Rect::new(
                pg_r.origin.x + pad + idx as f32 * (slot_w + gap),
                pg_r.origin.y + pad,
                slot_w,
                slot_h,
            );
            let txt = if idx == 0 {
                "<".to_owned()
            } else if idx == total_slots - 1 {
                ">".to_owned()
            } else if let Some(p) = slots[idx - 1] {
                p.to_string()
            } else {
                "...".to_owned()
            };
            let (q, _) = ctx
                .canvas
                .layout_text(&txt, r, 12.0, AlignX::Center, AlignY::Center);
            glyphs.extend(q);
        }
    }
    let out = emit_pagination(node, &desc, state, &glyphs);
    ctx.canvas.widget_output(id, node, &out);
}

fn render_address_bar(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    stage: Rect,
    node: u64,
    state: ControlState,
) {
    let ab_r = Rect::new(
        stage.origin.x,
        stage.origin.y,
        stage.size.x.min(560.0),
        ADDRESS_BAR_HEIGHT,
    );
    let all_segments = ["Workspace", "Assets", "Shaders"];
    let depth = ctx
        .state
        .sandbox
        .address_bar_depth
        .clamp(1, all_segments.len());
    let segments: Vec<String> = all_segments[..depth]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();

    let chrome_style = match knob_index(ctx, 1) {
        1 => AddressBarChromeStyle::Outlined,
        _ => AddressBarChromeStyle::BorderlessPill,
    };
    let show_nav = ctx.knob_on(2);
    let show_refresh = ctx.knob_on(3);
    let show_search = ctx.knob_on(4);

    let mut desc = AddressBarDesc::new(ab_r, segments)
        .with_chrome_style(chrome_style)
        .with_nav_buttons(show_nav)
        .with_refresh(show_refresh);
    desc = if show_search {
        desc.with_search("Search workspace")
    } else {
        desc.without_search()
    };

    let mut ab_state = AddressBarState::new();
    ab_state.editing = ctx.state.sandbox.get_toggle(id);

    // 严格复用组件真实 `compute_layout`，避免硬编码坐标压住刷新键与溢出符号。
    let layout = compute_layout(&desc);
    let mut glyphs = Vec::new();
    if ab_state.editing {
        let edit_r = layout.edit_text_rect(false);
        if edit_r.width() > 4.0 {
            let full = desc.full_path();
            let (q, _) = ctx
                .canvas
                .layout_text(&full, edit_r, 12.0, AlignX::Start, AlignY::Center);
            glyphs.extend(q);
        }
    } else {
        for seg_layout in &layout.segments {
            if let Some(seg) = desc.segments.get(seg_layout.index) {
                let (q, _) = ctx.canvas.layout_text(
                    &seg.label,
                    seg_layout.label_rect,
                    12.0,
                    AlignX::Center,
                    AlignY::Center,
                );
                glyphs.extend(q);
            }
        }
    }
    if show_search {
        if let Some(search_r) = layout.search_text_rect(false) {
            if search_r.width() > 4.0 {
                let (q, _) = ctx.canvas.layout_text(
                    &desc.search_placeholder,
                    search_r,
                    12.0,
                    AlignX::Start,
                    AlignY::Center,
                );
                glyphs.extend(q);
            }
        }
    }
    let out = emit_address_bar(node, &desc, &ab_state, state, &glyphs);
    ctx.canvas.widget_output(id, node, &out);
}

fn render_frame(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    stage: Rect,
    node: u64,
    state: ControlState,
) {
    let can_go_back = ctx.knob_on(1);
    let (title, body) = match knob_index(ctx, 2) {
        1 => ("Details View", "Inspect item properties and history"),
        2 => ("Settings Page", "Adjust workspace preferences"),
        _ => ("Home Page", "Navigation Frame Content"),
    };
    let desc = FrameDesc::new(stage, title, body).with_can_go_back(can_go_back);
    let out = emit_frame_with_shaper(node, &desc, state, |text, origin, size| {
        ctx.canvas.shape(text, origin, size)
    });
    ctx.canvas.widget_output(id, node, &out);
}

fn render_title_bar(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    stage: Rect,
    node: u64,
    state: ControlState,
) {
    let bar_rect = Rect::new(
        stage.origin.x,
        stage.origin.y,
        stage.size.x,
        stage.size.y.min(40.0),
    );
    let show_subtitle = ctx.knob_on(1);
    let title = match knob_index(ctx, 2) {
        1 => "Document 1",
        2 => "Settings",
        _ => "Unbound App",
    };
    let subtitle = if show_subtitle { "Preview" } else { "" };
    let desc = TitleBarWidgetDesc::new(bar_rect, title, subtitle);
    let out = emit_title_bar_widget_with_shaper(node, &desc, state, |text, origin, size| {
        ctx.canvas.shape(text, origin, size)
    });
    ctx.canvas.widget_output(id, node, &out);
}

fn render_step_bar_wizard(
    ctx: &mut DemoCtx<'_, '_>,
    id: WidgetCatalogId,
    stage: Rect,
    node: u64,
    state: ControlState,
) {
    let active_step = knob_index(ctx, 1).min(2);
    let steps = if knob_index(ctx, 2) == 1 {
        vec![
            "Info".to_owned(),
            "Config".to_owned(),
            "Review".to_owned(),
            "Done".to_owned(),
        ]
    } else {
        vec!["Info".to_owned(), "Config".to_owned(), "Done".to_owned()]
    };
    let content_text = match active_step {
        0 => "Enter basic project metadata",
        1 => "Configure step options",
        _ => "Review and finish setup",
    };
    let desc = StepBarWizardDesc::new(stage, steps, active_step).with_content_text(content_text);
    let out = emit_step_bar_wizard_with_shaper(node, &desc, state, |text, origin, size| {
        ctx.canvas.shape(text, origin, size)
    });
    ctx.canvas.widget_output(id, node, &out);
}
