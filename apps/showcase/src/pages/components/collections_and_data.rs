//! `collections_and_data` 分类组件的真实交互示例、专属旋钮与 API 代码片段。
//! lang-allow: bilingual showcase labels and widget API snippets

use unbound_input::HitRegion;
use unbound_math::{Rect, Vec2};
use unbound_theme::Token;
use unbound_widgets::adaptive_grid_view::{
    emit_adaptive_grid_view_with_shaper, AdaptiveGridViewDesc,
};
use unbound_widgets::carousel::{emit_carousel, CarouselDesc};
use unbound_widgets::chart::{emit_chart, ChartDesc, ChartSeries, ChartState};
use unbound_widgets::chart_wasdk::{emit_chart_wasdk_with_shaper, ChartWasdkDesc};
use unbound_widgets::data_grid::{emit_data_grid, DataGridDesc};
use unbound_widgets::data_table_panel::{
    emit_data_table_panel_with_shaper, DataTableColumn, DataTablePanelDesc,
};
use unbound_widgets::excel_column_filter_table::{
    emit_excel_column_filter_table_with_shaper, ExcelColumnFilterTableDesc, ExcelFilterColumn,
};
use unbound_widgets::generic_data_table::{
    emit_generic_data_table, DataColumnSpec, GenericDataTableDesc, GenericDataTableState,
    SortDirection,
};
use unbound_widgets::grid_view::{emit_grid_view, GridViewDesc};
use unbound_widgets::headered_items_control::{
    emit_headered_items_control_with_shaper, HeaderedItemsControlDesc,
};
use unbound_widgets::headered_tree_view::{
    emit_headered_tree_view_with_shaper, HeaderedTreeItem, HeaderedTreeViewDesc,
};
use unbound_widgets::items_control::{emit_items_control_with_shaper, ItemsControlDesc};
use unbound_widgets::items_repeater::{emit_items_repeater_with_shaper, ItemsRepeaterDesc};
use unbound_widgets::items_view::{emit_items_view, ItemsViewDesc};
use unbound_widgets::list_box::{emit_list_box, ListBoxDesc};
use unbound_widgets::livecharts_suite::{
    emit_livecharts_suite_with_shaper, LiveChartKind, LiveChartsSuiteDesc,
};
use unbound_widgets::masonry::{emit_masonry, layout_masonry, MasonryDesc, MasonryItem};
use unbound_widgets::orbit_view::{emit_orbit_view, OrbitViewDesc};
use unbound_widgets::pipeline_view::{emit_pipeline_view, PipelineStageItem, PipelineViewDesc};
use unbound_widgets::primitive::glyphs as push_glyphs;
use unbound_widgets::semantic_zoom::{
    emit_semantic_zoom_with_shaper, SemanticZoomDesc, SemanticZoomView,
};
use unbound_widgets::shell::ShellIcon;
use unbound_widgets::staggered_layout::{
    emit_staggered_layout_with_shaper, StaggeredLayoutDesc, StaggeredLayoutItem,
};
use unbound_widgets::table::{emit_table, ColumnSpec, SortDir, TableDesc, TableRow, TableState};
use unbound_widgets::table_view_wasdk::{emit_table_view_wasdk_with_shaper, TableViewWasdkDesc};
use unbound_widgets::timeline::{emit_timeline, TimelineDesc, TimelineItem};
use unbound_widgets::tree_table::{
    emit_tree_table_with_glyphs, TreeTableDesc, TreeTableRow, TreeTableState,
};
use unbound_widgets::tree_view::{
    emit_tree_background, emit_tree_row_divider, emit_tree_row_with_icon,
    emit_tree_row_with_options, emit_tree_scrollbar, TreeRowIcon, TreeRowOptions, TreeViewDensity,
    TreeViewDesc, TreeViewRow, TreeViewState, TreeViewTokens,
};
use unbound_widgets::virtual_masonry::{
    emit_virtual_masonry, VirtualMasonryDesc, VirtualMasonryState,
};
use unbound_widgets::virtual_views::{emit_virtual_row, VirtualRowTokens};
use unbound_widgets::{PointerPhase, Severity, WidgetCatalogId, WidgetOutput};
use unbound_world::virtualize::TreeRow;

use crate::canvas::{AlignX, AlignY};
use crate::pages::{DemoCtx, KnobSpec};

// ----------------------------------------------------------------------------
// 专属属性旋钮定义（每个旋钮均在 `render` 中 100% 驱动真实 `Desc` / `State`）
// ----------------------------------------------------------------------------

const KNOBS_LIST_VIEW: &[KnobSpec] = &[
    KnobSpec::segmented("Density", &["Comfort", "Normal", "Dense"], 1),
    KnobSpec::slider("Items", 3.0, 6.0, 1.0, 4.0, ""),
    KnobSpec::toggle("Highlight Selected", true),
];

const KNOBS_GRID_VIEW: &[KnobSpec] = &[
    KnobSpec::slider("Columns", 2.0, 4.0, 1.0, 3.0, ""),
    KnobSpec::slider("Gap", 4.0, 16.0, 2.0, 8.0, "px"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_LIST_BOX: &[KnobSpec] = &[
    KnobSpec::segmented("Density", &["Comfort", "Normal", "Dense"], 1),
    KnobSpec::slider("Hovered Row", 0.0, 3.0, 1.0, 1.0, ""),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_ITEMS_VIEW: &[KnobSpec] = &[
    KnobSpec::segmented("Mode", &["List", "Grid"], 1),
    KnobSpec::slider("Columns", 2.0, 4.0, 1.0, 3.0, ""),
    KnobSpec::slider("Items", 4.0, 9.0, 1.0, 6.0, ""),
];

const KNOBS_TREE_VIEW: &[KnobSpec] = &[
    KnobSpec::segmented("Density", &["Compact", "Standard", "Comfortable"], 1),
    KnobSpec::toggle("Indent Guides", true),
    KnobSpec::toggle("Nav Pane Style", false),
];

const KNOBS_TREE_TABLE: &[KnobSpec] = &[
    KnobSpec::toggle("Expand Children", true),
    KnobSpec::segmented("Sort", &["None", "Asc", "Desc"], 0),
    KnobSpec::slider("Corner radius", 0.0, 12.0, 2.0, 4.0, "px"),
];

const KNOBS_TABLE: &[KnobSpec] = &[
    KnobSpec::toggle("Striped", true),
    KnobSpec::toggle("Bordered", false),
    KnobSpec::slider("Row Height", 24.0, 44.0, 4.0, 32.0, "px"),
];

const KNOBS_DATA_GRID: &[KnobSpec] = &[
    KnobSpec::toggle("Editing", false),
    KnobSpec::slider("Active Row", 0.0, 2.0, 1.0, 1.0, ""),
    KnobSpec::slider("Active Col", 0.0, 2.0, 1.0, 1.0, ""),
];

const KNOBS_GENERIC_DATA_TABLE: &[KnobSpec] = &[
    KnobSpec::toggle("Summary Footer", true),
    KnobSpec::segmented("Sort", &["None", "Asc", "Desc"], 0),
    KnobSpec::slider("Row Height", 26.0, 40.0, 2.0, 32.0, "px"),
];

const KNOBS_MASONRY: &[KnobSpec] = &[
    KnobSpec::slider("Columns", 2.0, 4.0, 1.0, 3.0, ""),
    KnobSpec::slider("Gap", 4.0, 16.0, 2.0, 6.0, "px"),
    KnobSpec::toggle("Show Frame", true),
];

const KNOBS_VIRTUAL_MASONRY: &[KnobSpec] = &[
    KnobSpec::slider("Columns", 2.0, 5.0, 1.0, 3.0, ""),
    KnobSpec::slider("Gap", 6.0, 20.0, 2.0, 12.0, "px"),
    KnobSpec::slider("Items", 12.0, 48.0, 6.0, 24.0, ""),
];

const KNOBS_FLIP_VIEW: &[KnobSpec] = &[
    KnobSpec::slider("Slides", 2.0, 5.0, 1.0, 4.0, ""),
    KnobSpec::slider("Active Slide", 0.0, 4.0, 1.0, 0.0, ""),
];

const KNOBS_CHART: &[KnobSpec] = &[
    KnobSpec::segmented("Series", &["Line", "Area", "Bar"], 0),
    KnobSpec::toggle("Grid", true),
    KnobSpec::slider("Divisions", 2.0, 8.0, 1.0, 4.0, ""),
];

const KNOBS_TIMELINE: &[KnobSpec] = &[
    KnobSpec::slider("Events", 2.0, 4.0, 1.0, 3.0, ""),
    KnobSpec::toggle("Include Warning", false),
];

const KNOBS_ORBIT_VIEW: &[KnobSpec] = &[
    KnobSpec::slider("Nodes", 3.0, 10.0, 1.0, 6.0, ""),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_PIPELINE_VIEW: &[KnobSpec] = &[
    KnobSpec::slider("Pass Load", 0.2, 2.0, 0.2, 0.8, "ms"),
    KnobSpec::toggle("Error State", false),
    KnobSpec::toggle("Logs Expanded", false),
];

const KNOBS_ITEMS_CONTROL: &[KnobSpec] = &[KnobSpec::slider("Items", 2.0, 5.0, 1.0, 3.0, "")];

const KNOBS_ITEMS_REPEATER: &[KnobSpec] = &[
    KnobSpec::slider("Items", 2.0, 5.0, 1.0, 3.0, ""),
    KnobSpec::slider("Spacing", 0.0, 16.0, 2.0, 4.0, "px"),
];

const KNOBS_SEMANTIC_ZOOM: &[KnobSpec] = &[
    KnobSpec::segmented("View", &["ZoomedIn", "ZoomedOut"], 0),
    KnobSpec::slider("Items", 2.0, 5.0, 1.0, 3.0, ""),
];

const KNOBS_TABLE_VIEW_WASDK: &[KnobSpec] =
    &[KnobSpec::slider("Selected Row", 0.0, 2.0, 1.0, 0.0, "")];

const KNOBS_CHART_WASDK: &[KnobSpec] = &[KnobSpec::slider("Peak Scale", 0.3, 1.0, 0.1, 0.9, "")];

const KNOBS_HEADERED_ITEMS_CONTROL: &[KnobSpec] = &[
    KnobSpec::toggle("Chrome", false),
    KnobSpec::slider("Items", 2.0, 5.0, 1.0, 3.0, ""),
];

const KNOBS_HEADERED_TREE_VIEW: &[KnobSpec] = &[
    KnobSpec::toggle("Chrome", false),
    KnobSpec::toggle("Expanded", true),
];

const KNOBS_STAGGERED_LAYOUT: &[KnobSpec] = &[
    KnobSpec::slider("Column Width", 60.0, 140.0, 10.0, 90.0, "px"),
    KnobSpec::slider("Gap", 2.0, 16.0, 2.0, 6.0, "px"),
];

const KNOBS_DATA_TABLE_PANEL: &[KnobSpec] =
    &[KnobSpec::slider("Col 1 Weight", 0.5, 2.5, 0.5, 1.0, "x")];

const KNOBS_ADAPTIVE_GRID_VIEW: &[KnobSpec] = &[
    KnobSpec::slider("Desired Width", 48.0, 120.0, 8.0, 64.0, "px"),
    KnobSpec::slider("Item Height", 28.0, 64.0, 4.0, 40.0, "px"),
    KnobSpec::slider("Spacing", 2.0, 14.0, 2.0, 6.0, "px"),
];

const KNOBS_EXCEL_COLUMN_FILTER_TABLE: &[KnobSpec] = &[
    KnobSpec::segmented("Sort", &["None", "Asc", "Desc"], 1),
    KnobSpec::toggle("Filtered", true),
];

const KNOBS_LIVE_CHARTS_SUITE: &[KnobSpec] = &[
    KnobSpec::segmented("Chart Kind", &["Cartesian", "Polar", "Pie"], 0),
    KnobSpec::slider("Peak Scale", 0.4, 1.0, 0.1, 0.85, ""),
];

/// 返回该分类下各组件的专属属性旋钮；未覆盖时返回 `None` 走默认回退。
#[must_use]
pub const fn knobs_for(id: WidgetCatalogId) -> Option<&'static [KnobSpec]> {
    match id {
        WidgetCatalogId::ListView => Some(KNOBS_LIST_VIEW),
        WidgetCatalogId::GridView => Some(KNOBS_GRID_VIEW),
        WidgetCatalogId::ListBox => Some(KNOBS_LIST_BOX),
        WidgetCatalogId::ItemsView => Some(KNOBS_ITEMS_VIEW),
        WidgetCatalogId::TreeView => Some(KNOBS_TREE_VIEW),
        WidgetCatalogId::TreeTable => Some(KNOBS_TREE_TABLE),
        WidgetCatalogId::Table => Some(KNOBS_TABLE),
        WidgetCatalogId::DataGrid => Some(KNOBS_DATA_GRID),
        WidgetCatalogId::GenericDataTable => Some(KNOBS_GENERIC_DATA_TABLE),
        WidgetCatalogId::Masonry => Some(KNOBS_MASONRY),
        WidgetCatalogId::VirtualMasonry => Some(KNOBS_VIRTUAL_MASONRY),
        WidgetCatalogId::FlipView => Some(KNOBS_FLIP_VIEW),
        WidgetCatalogId::Chart => Some(KNOBS_CHART),
        WidgetCatalogId::Timeline => Some(KNOBS_TIMELINE),
        WidgetCatalogId::OrbitView => Some(KNOBS_ORBIT_VIEW),
        WidgetCatalogId::PipelineView => Some(KNOBS_PIPELINE_VIEW),
        WidgetCatalogId::ItemsControl => Some(KNOBS_ITEMS_CONTROL),
        WidgetCatalogId::ItemsRepeater => Some(KNOBS_ITEMS_REPEATER),
        WidgetCatalogId::SemanticZoom => Some(KNOBS_SEMANTIC_ZOOM),
        WidgetCatalogId::TableViewWasdk => Some(KNOBS_TABLE_VIEW_WASDK),
        WidgetCatalogId::ChartWasdk => Some(KNOBS_CHART_WASDK),
        WidgetCatalogId::HeaderedItemsControl => Some(KNOBS_HEADERED_ITEMS_CONTROL),
        WidgetCatalogId::HeaderedTreeView => Some(KNOBS_HEADERED_TREE_VIEW),
        WidgetCatalogId::StaggeredLayout => Some(KNOBS_STAGGERED_LAYOUT),
        WidgetCatalogId::DataTablePanel => Some(KNOBS_DATA_TABLE_PANEL),
        WidgetCatalogId::AdaptiveGridView => Some(KNOBS_ADAPTIVE_GRID_VIEW),
        WidgetCatalogId::ExcelColumnFilterTable => Some(KNOBS_EXCEL_COLUMN_FILTER_TABLE),
        WidgetCatalogId::LiveChartsSuite => Some(KNOBS_LIVE_CHARTS_SUITE),
        _ => None,
    }
}

/// 返回该分类下各组件的真实 API 示例代码；未覆盖时返回 `None` 走默认回退。
#[must_use]
pub const fn code_for(id: WidgetCatalogId) -> Option<&'static str> {
    match id {
        WidgetCatalogId::ListView => Some(
            "let out = emit_virtual_row(\n    row_rect,\n    &glyphs,\n    selected,\n    hovered,\n    VirtualRowTokens::standard(),\n    100,\n);",
        ),
        WidgetCatalogId::GridView => Some(
            "let mut desc = GridViewDesc::new(rect, 3, 2).selected(0).disabled(false);\ndesc.gap = 8.0;\nlet out = emit_grid_view(node, &desc, state, &mut cell_glyphs);",
        ),
        WidgetCatalogId::ListBox => Some(
            "let desc = ListBoxDesc::new(rect, [\"Backlog\", \"In Progress\", \"In Review\", \"Shipped\"])\n    .with_row_height(32.0)\n    .selected(0)\n    .hovered(1);\nlet out = emit_list_box(node, &desc, state, &mut glyphs);",
        ),
        WidgetCatalogId::ItemsView => Some(
            "let desc = ItemsViewDesc::new(rect, 6).grid(3).selected(0);\nlet out = emit_items_view(node, &desc, state, &mut item_glyphs);",
        ),
        WidgetCatalogId::TreeView => Some(
            "let desc = TreeViewDesc::new(rect)\n    .with_density(TreeViewDensity::Standard)\n    .with_indent_guides(true);\nlet out = emit_tree_row_with_icon(&desc, &row, TreeRowIcon::Vector(ShellIcon::FolderOpen), selected, state, &glyphs, TreeViewTokens::standard());",
        ),
        WidgetCatalogId::TreeTable => Some(
            "let desc = TreeTableDesc::new(rect, cols).with_rows(rows);\nlet mut s = TreeTableState::new();\ns.toggle_expand(0);\nlet out = emit_tree_table_with_glyphs(node, &desc, &s, state, &glyphs);",
        ),
        WidgetCatalogId::Table => Some(
            "let mut desc = TableDesc::new(rect, vec![ColumnSpec::new(\"Name\", 180.0), ColumnSpec::new(\"Size\", 100.0).right_aligned()]);\ndesc.striped = true;\ndesc.show_border = true;\nlet out = emit_table(node, &desc, &table_state, &rows, &header_glyphs, state);",
        ),
        WidgetCatalogId::DataGrid => Some(
            "let desc = DataGridDesc::new(rect, (1, 1), false);\nlet out = emit_data_grid(node, &desc, state, &glyphs);",
        ),
        WidgetCatalogId::GenericDataTable => Some(
            "let desc = GenericDataTableDesc::new(rect, cols, 3)\n    .with_rows(rows)\n    .with_summary(\"3 items\")\n    .with_footer(true);\nlet out = emit_generic_data_table(node, &desc, &dt_state, state, &glyphs);",
        ),
        WidgetCatalogId::Masonry => Some(
            "let desc = MasonryDesc::new(rect, 3, items);\nlet out = emit_masonry(node, &desc, state);",
        ),
        WidgetCatalogId::VirtualMasonry => Some(
            "let desc = VirtualMasonryDesc::new(rect, 3).gap(12.0).item_count(24);\nlet out = emit_virtual_masonry(node, &desc, &vm_state, state);",
        ),
        WidgetCatalogId::FlipView => Some(
            "let desc = CarouselDesc::new(rect, 4, active);\nlet out = emit_carousel(node, &desc, state, &label_glyphs);",
        ),
        WidgetCatalogId::Chart => Some(
            "let mut desc = ChartDesc::new(rect).with_series(vec![ChartSeries::line(points, Token::PRIMARY)]);\ndesc.show_grid = true;\ndesc.divisions = 4;\nlet out = emit_chart(node, &desc, &ChartState::new(), &glyphs, state).output;",
        ),
        WidgetCatalogId::Timeline => Some(
            "let desc = TimelineDesc::new(rect, items);\nlet out = emit_timeline(node, &desc, state, &label_glyphs);",
        ),
        WidgetCatalogId::OrbitView => Some(
            "let desc = OrbitViewDesc::new(rect).with_nodes(6).selected(0);\nlet out = emit_orbit_view(node, &desc, state, &mut label_glyphs);",
        ),
        WidgetCatalogId::PipelineView => Some(
            "let desc = PipelineViewDesc::new(rect, stages).with_selected_stage(Some(1));\nlet out = emit_pipeline_view(node, &desc, state, &glyphs);",
        ),
        WidgetCatalogId::ItemsControl => Some(
            "let desc = ItemsControlDesc::new(rect, vec![\"Item 1\".into(), \"Item 2\".into(), \"Item 3\".into()]);\nlet out = emit_items_control_with_shaper(node, &desc, state, shaper);",
        ),
        WidgetCatalogId::ItemsRepeater => Some(
            "let desc = ItemsRepeaterDesc::new(rect, items).with_spacing(4.0);\nlet out = emit_items_repeater_with_shaper(node, &desc, state, shaper);",
        ),
        WidgetCatalogId::SemanticZoom => Some(
            "let desc = SemanticZoomDesc::new(rect, \"Group A\", items).with_view(SemanticZoomView::ZoomedIn);\nlet out = emit_semantic_zoom_with_shaper(node, &desc, state, shaper);",
        ),
        WidgetCatalogId::TableViewWasdk => Some(
            "let desc = TableViewWasdkDesc::default_parity(rect).with_selected_row(0);\nlet out = emit_table_view_wasdk_with_shaper(node, &desc, state, shaper);",
        ),
        WidgetCatalogId::ChartWasdk => Some(
            "let desc = ChartWasdkDesc::new(rect, \"Cartesian Chart\", vec![0.4, 0.75, 0.55, 0.9]);\nlet out = emit_chart_wasdk_with_shaper(node, &desc, state, shaper);",
        ),
        WidgetCatalogId::HeaderedItemsControl => Some(
            "let desc = HeaderedItemsControlDesc::new(rect, \"Section\", items).with_chrome(true);\nlet out = emit_headered_items_control_with_shaper(node, &desc, state, shaper);",
        ),
        WidgetCatalogId::HeaderedTreeView => Some(
            "let desc = HeaderedTreeViewDesc::new(rect, \"Explorer\", items).with_chrome(true);\nlet out = emit_headered_tree_view_with_shaper(node, &desc, state, shaper);",
        ),
        WidgetCatalogId::StaggeredLayout => Some(
            "let desc = StaggeredLayoutDesc::default_parity(rect)\n    .with_desired_column_width(90.0)\n    .with_spacing(6.0, 6.0);\nlet out = emit_staggered_layout_with_shaper(node, &desc, state, shaper);",
        ),
        WidgetCatalogId::DataTablePanel => Some(
            "let desc = DataTablePanelDesc::new(rect, cols, rows);\nlet out = emit_data_table_panel_with_shaper(node, &desc, state, shaper);",
        ),
        WidgetCatalogId::AdaptiveGridView => Some(
            "let desc = AdaptiveGridViewDesc::default_parity(rect)\n    .with_desired_width(64.0)\n    .with_item_height(40.0)\n    .with_spacing(6.0);\nlet out = emit_adaptive_grid_view_with_shaper(node, &desc, state, shaper);",
        ),
        WidgetCatalogId::ExcelColumnFilterTable => Some(
            "let desc = ExcelColumnFilterTableDesc::new(rect)\n    .with_columns(vec![ExcelFilterColumn::new(\"Name\").with_sort_order(1), ExcelFilterColumn::new(\"Status\").with_filtered(true)])\n    .with_rows(rows);\nlet out = emit_excel_column_filter_table_with_shaper(node, &desc, state, shaper);",
        ),
        WidgetCatalogId::LiveChartsSuite => Some(
            "let desc = LiveChartsSuiteDesc::new(rect, LiveChartKind::Cartesian)\n    .with_values(vec![0.35, 0.62, 0.48, 0.85, 0.72])\n    .with_crosshair_label(\"Peak 85%\");\nlet out = emit_livecharts_suite_with_shaper(node, &desc, state, shaper);",
        ),
        _ => None,
    }
}

/// 渲染该分类下组件的真实交互舞台；已处理返回 `true`，否则返回 `false` 走默认回退。
pub fn render(ctx: &mut DemoCtx<'_, '_>, id: WidgetCatalogId) -> bool {
    if knobs_for(id).is_none() {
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

    let stage = Rect::new(
        rect.origin.x + 24.0,
        rect.origin.y + 42.0,
        (rect.size.x - 48.0).max(40.0),
        (rect.size.y - 66.0).max(40.0),
    );
    ctx.state.sandbox.set_stage_rect(id, stage);

    let node = ctx.part(1);
    let checked = ctx.state.sandbox.get_toggle(id);
    let selected_idx = ctx.state.sandbox.get_selected(id);
    let mut state = ctx
        .canvas
        .control_state(node, false, checked || selected_idx > 0);
    let o = stage.origin;

    let mut out = match id {
        WidgetCatalogId::ListView => {
            let density = ctx.knob(0).round().clamp(0.0, 2.0) as usize;
            let row_h = match density {
                0 => 42.0,
                1 => 34.0,
                _ => 26.0,
            };
            let count = (ctx.knob(1).round() as usize).clamp(3, 6);
            let highlight_selected = ctx.knob_on(2);
            let list_h = (row_h * count as f32).min(stage.size.y);
            let list_rect = Rect::new(o.x, o.y, stage.size.x.min(360.0), list_h);
            let mut combined = WidgetOutput::default();
            let labels = [
                "Shader Pipeline",
                "Glyph Atlas",
                "Hit Tree Cache",
                "Virtual Fenwick",
                "Input Router",
                "Scene Collector",
            ];
            for (idx, label) in labels.iter().take(count).enumerate() {
                let row_r = Rect::new(
                    list_rect.origin.x,
                    list_rect.origin.y + idx as f32 * row_h,
                    list_rect.size.x,
                    row_h,
                );
                let row_node = ctx.part(10 + idx as u16);
                let is_selected = highlight_selected && (selected_idx % count == idx);
                let is_hovered = ctx.canvas.hovered(row_node)
                    || (state.phase == PointerPhase::Hovered && idx == 0);
                let (g, _) = ctx.canvas.layout_text(
                    label,
                    Rect::new(
                        row_r.origin.x + 14.0,
                        row_r.origin.y,
                        row_r.size.x - 20.0,
                        row_h,
                    ),
                    13.0,
                    AlignX::Start,
                    AlignY::Center,
                );
                let mut row_out = emit_virtual_row(
                    row_r,
                    &g,
                    is_selected,
                    is_hovered,
                    VirtualRowTokens::standard(),
                    100 + idx as u16,
                );
                row_out.hit = Some(HitRegion::new(row_node, 0, 0, row_r));
                combined
                    .sub_hits
                    .push(HitRegion::new(row_node, 0, 0, row_r));
                combined.append_child_primitives(row_out);
            }
            combined.hit = Some(HitRegion::new(node, 0, 0, list_rect));
            combined
        }
        WidgetCatalogId::GridView => {
            let cols = (ctx.knob(0).round() as usize).clamp(2, 4);
            let gap = ctx.knob(1).clamp(4.0, 16.0);
            let disabled = ctx.knob_on(2);
            state.disabled = disabled;
            let gv_r = Rect::new(o.x, o.y, stage.size.x.min(380.0), stage.size.y.min(168.0));
            let rows = 2usize;
            let total = cols * rows;
            let mut desc = GridViewDesc::new(gv_r, cols, rows)
                .selected(selected_idx % total)
                .hovered((selected_idx + 1) % total)
                .disabled(disabled);
            desc.gap = gap;
            let mut glyphs = Vec::new();
            for index in 0..desc.cell_count() {
                if let Some(cell) = desc.cell_rect(index) {
                    let label = format!("Item {}", index + 1);
                    let (q, _) =
                        ctx.canvas
                            .layout_text(&label, cell, 13.0, AlignX::Center, AlignY::Center);
                    glyphs.extend(q);
                }
            }
            emit_grid_view(node, &desc, state, &mut glyphs)
        }
        WidgetCatalogId::ListBox => {
            let density = ctx.knob(0).round().clamp(0.0, 2.0) as usize;
            let row_h = match density {
                0 => 40.0,
                1 => 32.0,
                _ => 24.0,
            };
            let hovered_row = (ctx.knob(1).round() as usize).min(3);
            let disabled = ctx.knob_on(2);
            state.disabled = disabled;
            let items = ["Backlog", "In Progress", "In Review", "Shipped"];
            let lb_r = Rect::new(
                o.x,
                o.y,
                stage.size.x.min(260.0),
                (row_h * items.len() as f32).min(stage.size.y),
            );
            let desc = ListBoxDesc::new(lb_r, items)
                .with_row_height(row_h)
                .selected(selected_idx % items.len())
                .hovered(hovered_row)
                .disabled(disabled);
            let mut glyphs = Vec::new();
            for (index, item) in desc.items.iter().enumerate() {
                if let Some(row) = desc.row_rect(index) {
                    let text_r = Rect::new(
                        row.origin.x + 14.0,
                        row.origin.y,
                        (row.size.x - 24.0).max(1.0),
                        row.size.y,
                    );
                    let (q, _) =
                        ctx.canvas
                            .layout_text(item, text_r, 13.0, AlignX::Start, AlignY::Center);
                    glyphs.extend(q);
                }
            }
            emit_list_box(node, &desc, state, &mut glyphs)
        }
        WidgetCatalogId::ItemsView => {
            let is_grid = ctx.knob(0).round() as usize == 1;
            let cols = (ctx.knob(1).round() as usize).clamp(2, 4);
            let count = (ctx.knob(2).round() as usize).clamp(4, 9);
            let iv_r = Rect::new(o.x, o.y, stage.size.x.min(340.0), stage.size.y.min(180.0));
            let base = ItemsViewDesc::new(iv_r, count).selected(selected_idx % count);
            let desc = if is_grid { base.grid(cols) } else { base };
            let mut glyphs = Vec::new();
            for index in 0..desc.items {
                if let Some(item) = desc.item_rect(index) {
                    let lbl = format!("Item {}", index + 1);
                    let (q, _) =
                        ctx.canvas
                            .layout_text(&lbl, item, 11.5, AlignX::Center, AlignY::Center);
                    glyphs.extend(q);
                }
            }
            emit_items_view(node, &desc, state, &mut glyphs)
        }
        WidgetCatalogId::TreeView => {
            let density = match ctx.knob(0).round().clamp(0.0, 2.0) as usize {
                0 => TreeViewDensity::Compact,
                1 => TreeViewDensity::Standard,
                _ => TreeViewDensity::Standard,
            };
            let guides = ctx.knob_on(1);
            let nav_pane = ctx.knob_on(2);
            let tv_r = Rect::new(o.x, o.y, stage.size.x.min(320.0), stage.size.y.min(168.0));
            let desc = TreeViewDesc::new(tv_r)
                .with_density(density)
                .with_navigation_pane(nav_pane)
                .with_indent_guides(guides);
            let tokens = if nav_pane {
                TreeViewTokens::navigation_pane()
            } else {
                TreeViewTokens::standard()
            };
            let rh = desc.row_height;
            let rows = [
                (
                    TreeViewRow {
                        row: TreeRow::new(1, 0, true).with_expanded(true),
                        item: 0,
                        rect: Rect::new(tv_r.origin.x, tv_r.origin.y, tv_r.size.x, rh),
                    },
                    "src/",
                    TreeRowIcon::Vector(ShellIcon::FolderOpen),
                ),
                (
                    TreeViewRow {
                        row: TreeRow::new(2, 1, false),
                        item: 1,
                        rect: Rect::new(tv_r.origin.x, tv_r.origin.y + rh, tv_r.size.x, rh),
                    },
                    "main.rs",
                    TreeRowIcon::Vector(ShellIcon::Documents),
                ),
                (
                    TreeViewRow {
                        row: TreeRow::new(3, 1, false),
                        item: 2,
                        rect: Rect::new(tv_r.origin.x, tv_r.origin.y + rh * 2.0, tv_r.size.x, rh),
                    },
                    "lib.rs",
                    TreeRowIcon::Vector(ShellIcon::Documents),
                ),
            ];
            let mut tree_out = emit_tree_background(&desc, tokens);
            for (idx, (row, label, icon)) in rows.iter().enumerate() {
                let text_y = row.rect.origin.y + (rh - 13.0) * 0.5;
                let text_x = row.rect.origin.x + 32.0 + row.row.depth as f32 * desc.indent;
                let g = ctx.canvas.shape(label, Vec2::new(text_x, text_y), 13.0);
                let is_sel = selected_idx % rows.len() == idx;
                let row_out = if idx == 1 {
                    emit_tree_row_with_options(
                        &desc,
                        row,
                        *icon,
                        TreeRowOptions::new().with_trailing_icon(Some(ShellIcon::Pin)),
                        is_sel,
                        state,
                        &g,
                        tokens,
                    )
                } else {
                    emit_tree_row_with_icon(&desc, row, *icon, is_sel, state, &g, tokens)
                };
                tree_out.append_child_primitives(row_out);
            }
            tree_out.append_child_primitives(emit_tree_row_divider(&desc, &rows[1].0, tokens));
            let tree_state = TreeViewState::new(rh);
            let sb = emit_tree_scrollbar(node, &desc, &tree_state, state).output;
            tree_out.append_child_primitives(sb);
            tree_out.hit = Some(HitRegion::new(node, 0, 0, tv_r));
            tree_out
        }
        WidgetCatalogId::TreeTable => {
            let expand_children = ctx.knob_on(0);
            let sort_mode = ctx.knob(1).round().clamp(0.0, 2.0) as usize;
            let radius = ctx.knob(2).clamp(0.0, 12.0);
            let tt_r = Rect::new(o.x, o.y, stage.size.x.min(400.0), stage.size.y.min(168.0));
            let col0_w = (tt_r.size.x * 0.62).max(120.0);
            let col1_w = (tt_r.size.x - col0_w).max(80.0);
            let mut desc = TreeTableDesc::new(
                tt_r,
                vec![
                    ColumnSpec::new("Name", col0_w),
                    ColumnSpec::new("Size", col1_w),
                ],
            )
            .with_rows(vec![
                TreeTableRow {
                    id: 0,
                    depth: 0,
                    has_children: true,
                    cells: vec!["src/".to_owned(), "42 KB".to_owned()],
                },
                TreeTableRow {
                    id: 1,
                    depth: 1,
                    has_children: false,
                    cells: vec!["main.rs".to_owned(), "12 KB".to_owned()],
                },
                TreeTableRow {
                    id: 2,
                    depth: 1,
                    has_children: false,
                    cells: vec!["lib.rs".to_owned(), "30 KB".to_owned()],
                },
            ]);
            desc.radius = radius;
            let mut s = TreeTableState::new();
            if expand_children {
                s.toggle_expand(0);
            }
            s.sort_column = match sort_mode {
                1 => Some((0, SortDir::Ascending)),
                2 => Some((0, SortDir::Descending)),
                _ => None,
            };
            s.selected = Some((selected_idx % 3) as u64);
            let mut glyphs = ctx.canvas.shape(
                "Name",
                Vec2::new(tt_r.origin.x + 14.0, tt_r.origin.y + 9.0),
                12.5,
            );
            glyphs.extend(ctx.canvas.shape(
                "Size",
                Vec2::new(tt_r.origin.x + col0_w + 12.0, tt_r.origin.y + 9.0),
                12.5,
            ));
            glyphs.extend(ctx.canvas.shape(
                "src/",
                Vec2::new(tt_r.origin.x + 24.0, tt_r.origin.y + 39.0),
                12.5,
            ));
            glyphs.extend(ctx.canvas.shape(
                "42 KB",
                Vec2::new(tt_r.origin.x + col0_w + 12.0, tt_r.origin.y + 39.0),
                12.5,
            ));
            if expand_children {
                glyphs.extend(ctx.canvas.shape(
                    "main.rs",
                    Vec2::new(tt_r.origin.x + 38.0, tt_r.origin.y + 67.0),
                    12.5,
                ));
                glyphs.extend(ctx.canvas.shape(
                    "12 KB",
                    Vec2::new(tt_r.origin.x + col0_w + 12.0, tt_r.origin.y + 67.0),
                    12.5,
                ));
                glyphs.extend(ctx.canvas.shape(
                    "lib.rs",
                    Vec2::new(tt_r.origin.x + 38.0, tt_r.origin.y + 95.0),
                    12.5,
                ));
                glyphs.extend(ctx.canvas.shape(
                    "30 KB",
                    Vec2::new(tt_r.origin.x + col0_w + 12.0, tt_r.origin.y + 95.0),
                    12.5,
                ));
            }
            emit_tree_table_with_glyphs(node, &desc, &s, state, &glyphs)
        }
        WidgetCatalogId::Table => {
            let striped = ctx.knob_on(0);
            let bordered = ctx.knob_on(1);
            let row_h = ctx.knob(2).clamp(24.0, 44.0);
            let tbl_r = Rect::new(
                o.x,
                o.y,
                stage.size.x.min(380.0),
                (32.0 + row_h * 3.0).min(stage.size.y),
            );
            let col0_w = (tbl_r.size.x * 0.6).max(120.0);
            let col1_w = (tbl_r.size.x - col0_w).max(80.0);
            let mut desc = TableDesc::new(
                tbl_r,
                vec![
                    ColumnSpec::new("Name", col0_w),
                    ColumnSpec::new("Size", col1_w).right_aligned(),
                ],
            )
            .with_label("Files");
            desc.striped = striped;
            desc.show_border = bordered;
            desc.row_height = row_h;
            let mut table_state = TableState::new();
            table_state.select_row(selected_idx % 3);
            let row_data = [
                ("main.rs", "14.2 KB"),
                ("lib.rs", "8.6 KB"),
                ("Cargo.toml", "1.4 KB"),
            ];
            let mut row_glyphs = Vec::with_capacity(3);
            for (idx, (name, size)) in row_data.iter().enumerate() {
                let ry =
                    tbl_r.origin.y + desc.header_height + idx as f32 * row_h + (row_h - 13.0) * 0.5;
                let mut g = ctx
                    .canvas
                    .shape(name, Vec2::new(tbl_r.origin.x + 12.0, ry), 12.5);
                g.extend(ctx.canvas.shape(
                    size,
                    Vec2::new(tbl_r.origin.x + col0_w + 16.0, ry),
                    12.0,
                ));
                row_glyphs.push(g);
            }
            let rows = [
                TableRow {
                    index: 0,
                    glyphs: &row_glyphs[0],
                },
                TableRow {
                    index: 1,
                    glyphs: &row_glyphs[1],
                },
                TableRow {
                    index: 2,
                    glyphs: &row_glyphs[2],
                },
            ];
            let hdr_g = ctx.canvas.shape(
                "Name",
                Vec2::new(tbl_r.origin.x + 12.0, tbl_r.origin.y + 10.0),
                12.5,
            );
            let mut tbl_out = emit_table(node, &desc, &table_state, &rows, &hdr_g, state);
            let hdr2_g = ctx.canvas.shape(
                "Size",
                Vec2::new(tbl_r.origin.x + col0_w + 16.0, tbl_r.origin.y + 10.0),
                12.5,
            );
            push_glyphs(
                &hdr2_g,
                Token::TEXT_SECONDARY,
                desc.z + 2,
                &mut tbl_out.primitives,
                &mut tbl_out.payloads,
            );
            tbl_out
        }
        WidgetCatalogId::DataGrid => {
            let editing = ctx.knob_on(0);
            let active_row = (ctx.knob(1).round() as usize).min(2);
            let active_col = (ctx.knob(2).round() as usize).min(2);
            let dg_r = Rect::new(o.x, o.y, stage.size.x.min(380.0), stage.size.y.min(132.0));
            let desc = DataGridDesc::new(dg_r, (active_row, active_col), editing);
            let mut glyphs = Vec::new();
            for r in 0..3 {
                for c in 0..3 {
                    let cell = desc.cell_rect(r, c);
                    let txt = if r == 0 {
                        format!("Col {}", (b'A' + c as u8) as char)
                    } else {
                        format!("R{}C{}", r, c + 1)
                    };
                    let (q, _) =
                        ctx.canvas
                            .layout_text(&txt, cell, 12.0, AlignX::Center, AlignY::Center);
                    glyphs.extend(q);
                }
            }
            emit_data_grid(node, &desc, state, &glyphs)
        }
        WidgetCatalogId::GenericDataTable => {
            let show_footer = ctx.knob_on(0);
            let sort_mode = ctx.knob(1).round().clamp(0.0, 2.0) as usize;
            let row_h = ctx.knob(2).clamp(26.0, 40.0);
            let dt_r = Rect::new(o.x, o.y, stage.size.x.min(460.0), stage.size.y.min(168.0));
            let cols = vec![
                DataColumnSpec::new("asset", "Asset Name", (dt_r.size.x * 0.45).max(96.0)),
                DataColumnSpec::new("format", "Format", (dt_r.size.x * 0.25).max(60.0)),
                DataColumnSpec::new("size", "VRAM", (dt_r.size.x * 0.28).max(64.0)),
            ];
            let mut desc = GenericDataTableDesc::new(dt_r, cols, 3)
                .with_summary("3 items · Pinyin & Xiaohe Shuangpin Ready")
                .with_footer(show_footer);
            desc.row_height = row_h;
            let mut dt_state = GenericDataTableState::new();
            dt_state.selected_rows = vec![selected_idx % 3];
            dt_state.sort_column = match sort_mode {
                1 => Some((0, SortDirection::Ascending)),
                2 => Some((0, SortDirection::Descending)),
                _ => None,
            };
            let mut glyphs = Vec::new();
            let mut hx = dt_r.origin.x + 10.0;
            for col in &desc.columns {
                let hr = Rect::new(hx, dt_r.origin.y + 2.0, (col.width - 12.0).max(1.0), 28.0);
                let (q, _) =
                    ctx.canvas
                        .layout_text(&col.title, hr, 12.0, AlignX::Start, AlignY::Center);
                glyphs.extend(q);
                hx += col.width;
            }
            let sample_rows = [
                ["shader_uber.spv", "SPIR-V", "128 KB"],
                ["material_pbr.mat", "Material", "64 KB"],
                ["environment_lightmap.ktx2", "BC6H", "4.2 MB"],
            ];
            for (r_idx, row) in sample_rows.iter().enumerate() {
                let ry = dt_r.origin.y + 33.0 + r_idx as f32 * desc.row_height;
                let mut cx = dt_r.origin.x + 10.0;
                for (c_idx, cell_txt) in row.iter().enumerate() {
                    let cw = desc.columns[c_idx].width;
                    let cr = Rect::new(cx, ry, (cw - 12.0).max(1.0), desc.row_height);
                    let (q, _) =
                        ctx.canvas
                            .layout_text(cell_txt, cr, 11.5, AlignX::Start, AlignY::Center);
                    glyphs.extend(q);
                    cx += cw;
                }
            }
            if show_footer {
                let footer_r = Rect::new(
                    dt_r.origin.x + 10.0,
                    dt_r.max().y - 26.0,
                    (dt_r.size.x - 20.0).max(1.0),
                    24.0,
                );
                let (q, _) = ctx.canvas.layout_text(
                    &desc.summary_text,
                    footer_r,
                    11.0,
                    AlignX::Start,
                    AlignY::Center,
                );
                glyphs.extend(q);
            }
            emit_generic_data_table(node, &desc, &dt_state, state, &glyphs)
        }
        WidgetCatalogId::Masonry => {
            let cols = (ctx.knob(0).round() as usize).clamp(2, 4);
            let gap = ctx.knob(1).clamp(4.0, 16.0);
            let show_frame = ctx.knob_on(2);
            let msn_r = Rect::new(o.x, o.y, stage.size.x.min(360.0), stage.size.y.min(148.0));
            let mut desc = MasonryDesc::new(
                msn_r,
                cols,
                vec![
                    MasonryItem { height: 44.0 },
                    MasonryItem { height: 30.0 },
                    MasonryItem { height: 38.0 },
                    MasonryItem { height: 28.0 },
                    MasonryItem { height: 42.0 },
                ],
            );
            desc.gap = gap;
            desc.show_frame = show_frame;
            let mut msn_out = emit_masonry(node, &desc, state);
            for (idx, tile_r) in layout_masonry(&desc).into_iter().enumerate() {
                let lbl = format!("Card #{}", idx + 1);
                let (g, _) =
                    ctx.canvas
                        .layout_text(&lbl, tile_r, 11.5, AlignX::Center, AlignY::Center);
                push_glyphs(
                    &g,
                    Token::TEXT_PRIMARY,
                    desc.z + 2,
                    &mut msn_out.primitives,
                    &mut msn_out.payloads,
                );
            }
            msn_out
        }
        WidgetCatalogId::VirtualMasonry => {
            let cols = (ctx.knob(0).round() as usize).clamp(2, 5);
            let gap = ctx.knob(1).clamp(6.0, 20.0);
            let count = (ctx.knob(2).round() as usize).clamp(12, 48);
            let vm_r = Rect::new(o.x, o.y, stage.size.x.min(380.0), stage.size.y.min(168.0));
            let desc = VirtualMasonryDesc::new(vm_r, cols)
                .gap(gap)
                .item_count(count);
            let s = VirtualMasonryState::new();
            let mut vm_out = emit_virtual_masonry(node, &desc, &s, state);
            let col_w = ((vm_r.width() - gap * (cols + 1) as f32) / cols as f32).max(20.0);
            for c in 0..cols {
                let cx = vm_r.origin.x + gap + c as f32 * (col_w + gap);
                let cell_r = Rect::new(cx, vm_r.origin.y + gap, col_w, 28.0);
                let lbl = format!("Tile #{}", c + 1);
                let (g, _) =
                    ctx.canvas
                        .layout_text(&lbl, cell_r, 11.5, AlignX::Center, AlignY::Center);
                push_glyphs(
                    &g,
                    Token::TEXT_PRIMARY,
                    704,
                    &mut vm_out.primitives,
                    &mut vm_out.payloads,
                );
            }
            vm_out
        }
        WidgetCatalogId::FlipView => {
            let slides = (ctx.knob(0).round() as usize).clamp(2, 5);
            let knob_active = ctx.knob(1).round().max(0.0) as usize;
            let active = (selected_idx + knob_active) % slides;
            let car_r = Rect::new(o.x, o.y, stage.size.x.min(300.0), stage.size.y.min(140.0));
            let desc = CarouselDesc::new(car_r, slides, active);
            let title = format!("Slide {} / {}", active + 1, slides);
            let (glyphs, _) =
                ctx.canvas
                    .layout_text(&title, car_r, 14.0, AlignX::Center, AlignY::Center);
            emit_carousel(node, &desc, state, &glyphs)
        }
        WidgetCatalogId::Chart => {
            let series_kind = ctx.knob(0).round().clamp(0.0, 2.0) as usize;
            let show_grid = ctx.knob_on(1);
            let divisions = (ctx.knob(2).round() as u32).clamp(2, 8);
            let ch_r = Rect::new(o.x, o.y, stage.size.x.min(380.0), stage.size.y.min(168.0));
            let points = vec![
                Vec2::new(0.0, 1.2),
                Vec2::new(1.0, 4.8),
                Vec2::new(2.0, 2.4),
                Vec2::new(3.0, 5.1),
                Vec2::new(4.0, 3.6),
            ];
            let series = match series_kind {
                1 => ChartSeries::area(points, Token::PRIMARY),
                2 => ChartSeries::bars(points, Token::PRIMARY),
                _ => ChartSeries::line(points, Token::PRIMARY),
            };
            let mut desc = ChartDesc::new(ch_r).with_series(vec![series]);
            desc.show_grid = show_grid;
            desc.divisions = divisions;
            let glyphs = ctx.canvas.shape(
                "Frame Time (120 FPS)",
                Vec2::new(ch_r.origin.x + 12.0, ch_r.origin.y + 8.0),
                12.0,
            );
            emit_chart(node, &desc, &ChartState::new(), &glyphs, state).output
        }
        WidgetCatalogId::Timeline => {
            let count = (ctx.knob(0).round() as usize).clamp(2, 4);
            let include_warning = ctx.knob_on(1);
            let tl_r = Rect::new(o.x, o.y, stage.size.x.min(360.0), stage.size.y.min(148.0));
            let all_items = [
                TimelineItem {
                    title: "Init".to_owned(),
                    timestamp: "10:00".to_owned(),
                    severity: Severity::Success,
                },
                TimelineItem {
                    title: "Compile".to_owned(),
                    timestamp: "10:02".to_owned(),
                    severity: Severity::Info,
                },
                TimelineItem {
                    title: "Verify".to_owned(),
                    timestamp: "10:05".to_owned(),
                    severity: if include_warning {
                        Severity::Warning
                    } else {
                        Severity::Info
                    },
                },
                TimelineItem {
                    title: "Present".to_owned(),
                    timestamp: "10:08".to_owned(),
                    severity: Severity::Success,
                },
            ];
            let items: Vec<TimelineItem> = all_items.into_iter().take(count).collect();
            let mut glyphs = Vec::new();
            for (idx, item) in items.iter().enumerate() {
                let txt = format!("{}  ·  {}", item.title, item.timestamp);
                glyphs.extend(ctx.canvas.shape(
                    &txt,
                    Vec2::new(
                        tl_r.origin.x + 36.0,
                        tl_r.origin.y + 10.0 + idx as f32 * 22.0,
                    ),
                    12.0,
                ));
            }
            let desc = TimelineDesc::new(tl_r, items);
            emit_timeline(node, &desc, state, &glyphs)
        }
        WidgetCatalogId::OrbitView => {
            let nodes = (ctx.knob(0).round() as usize).clamp(3, 10);
            let disabled = ctx.knob_on(1);
            state.disabled = disabled;
            let side = stage.size.x.min(stage.size.y).min(200.0);
            let ov_r = Rect::new(o.x, o.y, side, side);
            let desc = OrbitViewDesc::new(ov_r)
                .with_nodes(nodes)
                .selected(selected_idx % nodes)
                .disabled(disabled);
            let (mut glyphs, _) = ctx.canvas.layout_text(
                "Orbit",
                Rect::new(ov_r.center().x - 44.0, ov_r.center().y - 9.0, 88.0, 18.0),
                11.5,
                AlignX::Center,
                AlignY::Center,
            );
            for i in 0..nodes {
                let lbl = format!("{}", i + 1);
                let (q, _) = ctx.canvas.layout_text(
                    &lbl,
                    desc.node_rect(i),
                    10.0,
                    AlignX::Center,
                    AlignY::Center,
                );
                glyphs.extend(q);
            }
            emit_orbit_view(node, &desc, state, &mut glyphs)
        }
        WidgetCatalogId::PipelineView => {
            let pass_load = ctx.knob(0).clamp(0.2, 2.0);
            let has_error = ctx.knob_on(1);
            let logs_expanded = ctx.knob_on(2);
            let pv_r = Rect::new(o.x, o.y, stage.size.x.min(420.0), 86.0);
            let active_idx = selected_idx % 3;
            let mut stage1 = PipelineStageItem::new("Uber Pass", pass_load, active_idx == 1);
            stage1.has_error = has_error;
            let stages = vec![
                PipelineStageItem::new("Cull", 0.14, active_idx == 0),
                stage1,
                PipelineStageItem::new("Present", 0.12, active_idx == 2),
            ];
            let mut desc =
                PipelineViewDesc::new(pv_r, stages).with_selected_stage(Some(active_idx));
            desc.logs_expanded = logs_expanded;
            let mut glyphs = Vec::new();
            for (idx, stg) in desc.stages.iter().enumerate() {
                if let Some(sr) = desc.stage_rect(idx) {
                    let label_r = Rect::new(
                        sr.origin.x + 8.0,
                        sr.origin.y + 4.0,
                        (sr.size.x - 16.0).max(1.0),
                        20.0,
                    );
                    let txt = format!("{} ({:.2}ms)", stg.name, stg.duration_ms);
                    let (q, _) =
                        ctx.canvas
                            .layout_text(&txt, label_r, 11.5, AlignX::Start, AlignY::Center);
                    glyphs.extend(q);
                }
            }
            emit_pipeline_view(node, &desc, state, &glyphs)
        }
        WidgetCatalogId::ItemsControl => {
            let count = (ctx.knob(0).round() as usize).clamp(2, 5);
            let items: Vec<String> = (1..=count).map(|i| format!("Item {i}")).collect();
            let ic_r = Rect::new(
                o.x,
                o.y,
                stage.size.x.min(280.0),
                (count as f32 * 30.0).min(stage.size.y),
            );
            let desc = ItemsControlDesc::new(ic_r, items);
            emit_items_control_with_shaper(node, &desc, state, |t, origin, size| {
                ctx.canvas.shape(t, origin, size)
            })
        }
        WidgetCatalogId::ItemsRepeater => {
            let count = (ctx.knob(0).round() as usize).clamp(2, 5);
            let spacing = ctx.knob(1).clamp(0.0, 16.0);
            let items: Vec<String> = (1..=count).map(|i| format!("Repeater {i}")).collect();
            let ir_r = Rect::new(
                o.x,
                o.y,
                stage.size.x.min(280.0),
                (count as f32 * 30.0 + (count.saturating_sub(1)) as f32 * spacing)
                    .min(stage.size.y),
            );
            let desc = ItemsRepeaterDesc::new(ir_r, items).with_spacing(spacing);
            emit_items_repeater_with_shaper(node, &desc, state, |t, origin, size| {
                ctx.canvas.shape(t, origin, size)
            })
        }
        WidgetCatalogId::SemanticZoom => {
            let zoomed_out = ctx.knob(0).round() as usize == 1;
            let count = (ctx.knob(1).round() as usize).clamp(2, 5);
            let items: Vec<String> = ["Alpha", "Beta", "Gamma", "Delta", "Epsilon"]
                .into_iter()
                .take(count)
                .map(str::to_owned)
                .collect();
            let view = if zoomed_out {
                SemanticZoomView::ZoomedOut
            } else {
                SemanticZoomView::ZoomedIn
            };
            let sz_r = Rect::new(o.x, o.y, stage.size.x.min(300.0), stage.size.y.min(168.0));
            let desc = SemanticZoomDesc::new(sz_r, "Group A", items).with_view(view);
            emit_semantic_zoom_with_shaper(node, &desc, state, |t, origin, size| {
                ctx.canvas.shape(t, origin, size)
            })
        }
        WidgetCatalogId::TableViewWasdk => {
            let row = (ctx.knob(0).round() as usize).min(2);
            let tvw_r = Rect::new(o.x, o.y, stage.size.x.min(360.0), stage.size.y.min(132.0));
            let desc = TableViewWasdkDesc::default_parity(tvw_r).with_selected_row(row);
            emit_table_view_wasdk_with_shaper(node, &desc, state, |t, origin, size| {
                ctx.canvas.shape(t, origin, size)
            })
        }
        WidgetCatalogId::ChartWasdk => {
            let scale = ctx.knob(0).clamp(0.3, 1.0);
            let chw_r = Rect::new(o.x, o.y, stage.size.x.min(340.0), stage.size.y.min(156.0));
            let values = vec![0.4 * scale, 0.75 * scale, 0.55 * scale, 0.9 * scale];
            let desc = ChartWasdkDesc::new(chw_r, "Cartesian Chart", values);
            emit_chart_wasdk_with_shaper(node, &desc, state, |t, origin, size| {
                ctx.canvas.shape(t, origin, size)
            })
        }
        WidgetCatalogId::HeaderedItemsControl => {
            let chrome = ctx.knob_on(0);
            let count = (ctx.knob(1).round() as usize).clamp(2, 5);
            let items: Vec<String> = (1..=count).map(|i| format!("Item {i}")).collect();
            let hic_r = Rect::new(o.x, o.y, stage.size.x.min(280.0), stage.size.y.min(156.0));
            let desc = HeaderedItemsControlDesc::new(hic_r, "Section", items).with_chrome(chrome);
            emit_headered_items_control_with_shaper(node, &desc, state, |t, origin, size| {
                ctx.canvas.shape(t, origin, size)
            })
        }
        WidgetCatalogId::HeaderedTreeView => {
            let chrome = ctx.knob_on(0);
            let expanded = ctx.knob_on(1);
            let mut items = vec![HeaderedTreeItem::new("Root", 0, true, expanded)];
            if expanded {
                items.push(HeaderedTreeItem::new("Child A", 1, false, false));
                items.push(HeaderedTreeItem::new("Child B", 1, false, false));
            }
            let htv_r = Rect::new(o.x, o.y, stage.size.x.min(280.0), stage.size.y.min(148.0));
            let desc = HeaderedTreeViewDesc::new(htv_r, "Explorer", items).with_chrome(chrome);
            emit_headered_tree_view_with_shaper(node, &desc, state, |t, origin, size| {
                ctx.canvas.shape(t, origin, size)
            })
        }
        WidgetCatalogId::StaggeredLayout => {
            let col_w = ctx.knob(0).clamp(60.0, 140.0);
            let gap = ctx.knob(1).clamp(2.0, 16.0);
            let sl_r = Rect::new(o.x, o.y, stage.size.x.min(340.0), stage.size.y.min(148.0));
            let desc = StaggeredLayoutDesc::new(
                sl_r,
                vec![
                    StaggeredLayoutItem::new("Card 1", 40.0),
                    StaggeredLayoutItem::new("Card 2", 52.0),
                    StaggeredLayoutItem::new("Card 3", 44.0),
                    StaggeredLayoutItem::new("Card 4", 36.0),
                ],
            )
            .with_desired_column_width(col_w)
            .with_spacing(gap, gap);
            emit_staggered_layout_with_shaper(node, &desc, state, |t, origin, size| {
                ctx.canvas.shape(t, origin, size)
            })
        }
        WidgetCatalogId::DataTablePanel => {
            let col1_w = ctx.knob(0).clamp(0.5, 2.5);
            let dtp_r = Rect::new(o.x, o.y, stage.size.x.min(340.0), stage.size.y.min(132.0));
            let desc = DataTablePanelDesc::new(
                dtp_r,
                vec![
                    DataTableColumn::new("Name", col1_w),
                    DataTableColumn::new("Role", 1.0),
                ],
                vec![
                    vec!["Alice".to_owned(), "Admin".to_owned()],
                    vec!["Bob".to_owned(), "Editor".to_owned()],
                ],
            );
            emit_data_table_panel_with_shaper(node, &desc, state, |t, origin, size| {
                ctx.canvas.shape(t, origin, size)
            })
        }
        WidgetCatalogId::AdaptiveGridView => {
            let desired_w = ctx.knob(0).clamp(48.0, 120.0);
            let item_h = ctx.knob(1).clamp(28.0, 64.0);
            let spacing = ctx.knob(2).clamp(2.0, 14.0);
            let agv_r = Rect::new(o.x, o.y, stage.size.x.min(340.0), stage.size.y.min(148.0));
            let desc = AdaptiveGridViewDesc::default_parity(agv_r)
                .with_desired_width(desired_w)
                .with_item_height(item_h)
                .with_spacing(spacing);
            emit_adaptive_grid_view_with_shaper(node, &desc, state, |t, origin, size| {
                ctx.canvas.shape(t, origin, size)
            })
        }
        WidgetCatalogId::ExcelColumnFilterTable => {
            let sort_order = match ctx.knob(0).round().clamp(0.0, 2.0) as usize {
                1 => 1_i8,
                2 => -1_i8,
                _ => 0_i8,
            };
            let filtered = ctx.knob_on(1);
            let ecft_r = Rect::new(o.x, o.y, stage.size.x.min(340.0), stage.size.y.min(132.0));
            let desc = ExcelColumnFilterTableDesc::new(ecft_r)
                .with_columns(vec![
                    ExcelFilterColumn::new("Name").with_sort_order(sort_order),
                    ExcelFilterColumn::new("Status").with_filtered(filtered),
                ])
                .with_rows(vec![
                    vec!["Alpha".to_owned(), "Active".to_owned()],
                    vec!["Beta".to_owned(), "Paused".to_owned()],
                ]);
            emit_excel_column_filter_table_with_shaper(node, &desc, state, |t, origin, size| {
                ctx.canvas.shape(t, origin, size)
            })
        }
        WidgetCatalogId::LiveChartsSuite => {
            let kind = match ctx.knob(0).round().clamp(0.0, 2.0) as usize {
                1 => LiveChartKind::Polar,
                2 => LiveChartKind::Pie,
                _ => LiveChartKind::Cartesian,
            };
            let scale = ctx.knob(1).clamp(0.4, 1.0);
            let lch_r = Rect::new(o.x, o.y, stage.size.x.min(340.0), stage.size.y.min(156.0));
            let vals = vec![
                0.35 * scale,
                0.62 * scale,
                0.48 * scale,
                0.85 * scale,
                0.72 * scale,
            ];
            let peak_pct = (0.85 * scale * 100.0).round() as u32;
            let desc = LiveChartsSuiteDesc::new(lch_r, kind)
                .with_values(vals)
                .with_crosshair_label(format!("Peak {peak_pct}%"));
            emit_livecharts_suite_with_shaper(node, &desc, state, |t, origin, size| {
                ctx.canvas.shape(t, origin, size)
            })
        }
        _ => return false,
    };

    if out.hit.is_none() {
        out.hit = Some(HitRegion::new(node, 0, 0, stage));
    }
    ctx.canvas.widget_output(id, node, &out);
    true
}
