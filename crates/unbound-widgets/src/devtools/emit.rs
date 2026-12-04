//! Chrome 风格可视化 UI 调试工具（DevTools）Direct-Rect 面板与画布高亮发射器。
//!
//! 本模块采用与 [`crate::performance_monitor`] 一致的纯函数 Direct-Rect 发射架构：
//! * 不依赖 `UiWorld` 或 Taffy 布局节点，帧末可直接将产出的图元与热区合入 `SceneCollector`；
//! * 严格遵守零私有图集不变式，所有文本塑形均通过外部传入的 `shaper` 回调完成；
//! * 面板所有热区强制落入 [`DEBUG_LAYER`]（`255`）与 [`super::DEVTOOLS_KEY_BASE`] 命名空间，
//!   树区与详情区热区同时通过 [`HitRegion::with_clip`] 裁剪，并通过
//!   [`DevToolsPanelOutput::tree_primitive_range`] 与
//!   [`DevToolsPanelOutput::detail_primitive_range`] 暴露图元范围供宿主绑定 `GpuClipNode`；
//! * 画布高亮覆盖层绘制深度严格位于 `65_000..=65_199`，且零热区、零闪烁动画（ADR-0071）。

use core::ops::Range;

use unbound_gpu::data::{
    BlendMode, GpuPrimitiveInstance, PrimFlags, PrimType, SubElement, pack_rgba8,
};
use unbound_input::{ClipRect, CursorKind, DEBUG_LAYER, HitRegion};
use unbound_math::{Rect, Vec2};
use unbound_text::GlyphQuad;
use unbound_theme::Token;

use crate::WidgetOutput;
use crate::ergonomics::{AlignX, AlignY};
use crate::primitive::{glyphs as emit_glyphs, instance, outlined, surface};

use super::{
    BoxModelMetrics, DEVTOOLS_MAX_SPLIT_RATIO, DEVTOOLS_MIN_SPLIT_RATIO, DevToolsContextMenuState,
    DevToolsDockSide, DevToolsNodeItem, DevToolsSelectableSpan, DevToolsSelectedDetail,
    DevToolsSnapshot, DevToolsSpanSection, DevToolsState, DevToolsStrings, DevToolsTab,
    DevToolsTextSelection, ancestor_chain_indices, devtools_breadcrumb_node_key,
    devtools_close_button_key, devtools_context_menu_item_key, devtools_context_menu_key,
    devtools_copy_source_key, devtools_copy_summary_key, devtools_detail_scroll_key,
    devtools_dock_toggle_key, devtools_panel_key, devtools_pick_button_key,
    devtools_resize_handle_key, devtools_search_box_key, devtools_selectable_span_key,
    devtools_splitter_handle_key, devtools_tab_key, devtools_toggle_box_model_key,
    devtools_toggle_violations_key, devtools_tree_row_key, devtools_tree_scroll_key,
    devtools_tree_toggle_key, devtools_violation_row_key,
};

/// 画布高亮覆盖层基准深度（位于 `ZBand::TopMost` 最大值 `64_999` 之上，区间 `65_000..=65_199`）。
pub const DEVTOOLS_HIGHLIGHT_Z_BASE: u16 = 65_000;
/// 画布高亮覆盖层最大深度。
pub const DEVTOOLS_HIGHLIGHT_Z_MAX: u16 = 65_199;
/// DevTools 交互面板基准深度（位于高亮覆盖层之上，区间 `65_200..=65_535`）。
pub const DEVTOOLS_PANEL_Z_BASE: u16 = 65_200;
/// DevTools 交互面板最大深度。
pub const DEVTOOLS_PANEL_Z_MAX: u16 = 65_535;

/// 抽屉边缘拖拽缩放手柄厚度（逻辑像素）。
const RESIZE_HANDLE_THICKNESS: f32 = 6.0;
/// 顶部工具栏高度（逻辑像素）。
const TOOLBAR_HEIGHT: f32 = 32.0;
/// 内联过滤搜索栏高度（逻辑像素）。
const SEARCH_BAR_HEIGHT: f32 = 28.0;
/// 树区与详情区之间的分隔拖拽条厚度（逻辑像素）。
const SPLITTER_THICKNESS: f32 = 6.0;
/// 详情区标签栏高度（逻辑像素）。
const TAB_BAR_HEIGHT: f32 = 28.0;
const BREADCRUMB_BAR_HEIGHT: f32 = 24.0;
/// Elements 树单行高度（逻辑像素）。
const TREE_ROW_HEIGHT: f32 = 24.0;
/// Elements 树区上下内边距（逻辑像素）。
const TREE_PADDING_Y: f32 = 4.0;
/// Elements 树每层缩进宽度（逻辑像素）。
const TREE_INDENT_STEP: f32 = 14.0;
/// 详情区通用内边距（逻辑像素）。
const DETAIL_PADDING: f32 = 8.0;
/// 详情区盒模型示意图高度（逻辑像素）。
const BOX_MODEL_DIAGRAM_HEIGHT: f32 = 132.0;
/// 详情区源码位置行高度（逻辑像素）。
const SOURCE_ROW_HEIGHT: f32 = 26.0;
/// 详情区属性分组标题行高度（逻辑像素）。
const SECTION_HEADER_HEIGHT: f32 = 22.0;
/// 详情区单条键值行高度（逻辑像素）。
const DETAIL_ROW_HEIGHT: f32 = 22.0;
/// 违规条目卡片高度（逻辑像素）。
const VIOLATION_ROW_HEIGHT: f32 = 38.0;
/// 事件冒泡轨迹条目高度（逻辑像素）。
const EVENT_TRACE_ROW_HEIGHT: f32 = 34.0;

// Chrome DevTools 风格四层盒模型与静态违规红框 RGBA8 色板。
const MARGIN_FILL_RGBA: [u8; 4] = [246, 178, 107, 92];
const MARGIN_BORDER_RGBA: [u8; 4] = [246, 178, 107, 224];
const BORDER_FILL_RGBA: [u8; 4] = [255, 229, 153, 96];
const BORDER_BORDER_RGBA: [u8; 4] = [255, 229, 153, 228];
const PADDING_FILL_RGBA: [u8; 4] = [147, 196, 125, 96];
const PADDING_BORDER_RGBA: [u8; 4] = [147, 196, 125, 228];
const CONTENT_FILL_RGBA: [u8; 4] = [111, 168, 220, 108];
const CONTENT_BORDER_RGBA: [u8; 4] = [111, 168, 220, 236];

const VIOLATION_HALO_FILL_RGBA: [u8; 4] = [239, 68, 68, 36];
const VIOLATION_HALO_BORDER_RGBA: [u8; 4] = [239, 68, 68, 118];
const VIOLATION_SOLID_BORDER_RGBA: [u8; 4] = [239, 68, 68, 245];
/// 文本选区半透明蓝高亮背景（`rgba(56, 132, 255, 0.35)`）。
const SELECTION_HIGHLIGHT_RGBA: [u8; 4] = [56, 132, 255, 89];
/// Chrome DevTools 风格深色上下文菜单色板与几何常量。
const CONTEXT_MENU_BG_RGBA: [u8; 4] = [32, 33, 36, 248];
const CONTEXT_MENU_BORDER_RGBA: [u8; 4] = [72, 75, 82, 255];
const CONTEXT_MENU_HOVER_RGBA: [u8; 4] = [56, 132, 255, 72];
const CONTEXT_MENU_SEP_RGBA: [u8; 4] = [66, 69, 76, 200];
const CONTEXT_MENU_PAD_Y: f32 = 4.0;
const CONTEXT_MENU_ITEM_H: f32 = 24.0;
const CONTEXT_MENU_SEP_H: f32 = 7.0;

/// DevTools 面板确定性区域切分结果。
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct DevToolsPanelLayout {
    /// 整个面板抽屉外边界矩形。
    pub panel_rect: Rect,
    /// 抽屉边缘尺寸拖拽手柄矩形。
    pub resize_handle_rect: Rect,
    /// 顶部工具栏矩形。
    pub toolbar_rect: Rect,
    /// 内联节点搜索框矩形。
    pub search_rect: Rect,
    /// Elements 节点树可视区矩形。
    pub tree_rect: Rect,
    /// 树区与详情区分隔拖拽条矩形。
    pub splitter_rect: Rect,
    /// 详情区标签栏矩形。
    pub tab_bar_rect: Rect,
    /// 详情区可滚动内容视口矩形。
    pub detail_rect: Rect,
    /// 底栏祖先面包屑路径条矩形。
    pub breadcrumb_rect: Rect,
}

/// DevTools 面板发射结果（附带显式裁剪矩形、图元切片范围与滚动内容高度）。
#[derive(Clone, Debug)]
pub struct DevToolsPanelOutput {
    /// 面板产出的 GPU 图元、载荷与 `DEBUG_LAYER` 交互热区。
    pub output: WidgetOutput,
    /// 面板各子区域确定性布局矩形。
    pub layout: DevToolsPanelLayout,
    /// Elements 树区裁剪矩形（供宿主压入 `GpuClipNode`）。
    pub tree_clip_rect: Rect,
    /// 详情区裁剪矩形（供宿主压入 `GpuClipNode`）。
    pub detail_clip_rect: Rect,
    /// `output.primitives` 中归属树区滚动内容的半开索引区间。
    pub tree_primitive_range: Range<usize>,
    /// `output.primitives` 中归属详情区滚动内容的半开索引区间。
    pub detail_primitive_range: Range<usize>,
    /// Elements 树区总内容高度（用于 `tree_scroll` 滚动范围钳制）。
    pub tree_content_height: f32,
    /// 详情区总内容高度（用于 `detail_scroll` 滚动范围钳制）。
    pub detail_content_height: f32,
    /// 本帧注册的全部可选中文本跨度列表。
    pub selectable_spans: Vec<DevToolsSelectableSpan>,
    /// 本帧渲染的独立右键菜单外框矩形（未打开时为 `Rect::ZERO`）。
    pub context_menu_rect: Rect,
    /// 本帧渲染的独立右键菜单各条目矩形列表。
    pub context_menu_item_rects: Vec<Rect>,
}

/// 计算 DevTools 面板的确定性区域切分。
///
/// * `Right` 模式：顶部工具栏 + 搜索栏，下方按 `split_ratio` 上下切分为树区与详情区；
/// * `Bottom` 模式：顶部工具栏，下方按 `split_ratio` 左右切分为（搜索栏 + 树区）与（标签栏 + 详情区）。
#[must_use]
pub fn compute_panel_layout(state: &DevToolsState, viewport: Vec2) -> DevToolsPanelLayout {
    let panel_rect = state.panel_rect(viewport);
    if panel_rect.size.x <= 1.0 || panel_rect.size.y <= 1.0 {
        return DevToolsPanelLayout {
            panel_rect,
            ..DevToolsPanelLayout::default()
        };
    }

    let split_ratio = if state.split_ratio.is_finite() {
        state
            .split_ratio
            .clamp(DEVTOOLS_MIN_SPLIT_RATIO, DEVTOOLS_MAX_SPLIT_RATIO)
    } else {
        0.52
    };

    match state.dock {
        DevToolsDockSide::Right => {
            let handle_w = RESIZE_HANDLE_THICKNESS.min(panel_rect.size.x);
            let resize_handle_rect = Rect::new(
                panel_rect.origin.x,
                panel_rect.origin.y,
                handle_w,
                panel_rect.size.y,
            );
            let inner_x = panel_rect.origin.x + handle_w;
            let inner_w = (panel_rect.size.x - handle_w).max(0.0);
            let mut cursor_y = panel_rect.origin.y;
            let bottom_y = panel_rect.max().y;

            let toolbar_h = TOOLBAR_HEIGHT.min((bottom_y - cursor_y).max(0.0));
            let toolbar_rect = Rect::new(inner_x, cursor_y, inner_w, toolbar_h);
            cursor_y += toolbar_h;

            let search_h = SEARCH_BAR_HEIGHT.min((bottom_y - cursor_y).max(0.0));
            let search_rect = Rect::new(inner_x, cursor_y, inner_w, search_h);
            cursor_y += search_h;

            let avail_after_search = (bottom_y - cursor_y).max(0.0);
            let breadcrumb_h = BREADCRUMB_BAR_HEIGHT.min(avail_after_search);
            let breadcrumb_rect =
                Rect::new(inner_x, bottom_y - breadcrumb_h, inner_w, breadcrumb_h);
            let body_h = (avail_after_search - breadcrumb_h).max(0.0);
            let splitter_h = SPLITTER_THICKNESS.min(body_h);
            let split_avail_h = (body_h - splitter_h).max(0.0);
            let tree_h = (split_avail_h * split_ratio)
                .round()
                .clamp(0.0, split_avail_h);
            let lower_h = (split_avail_h - tree_h).max(0.0);

            let tree_rect = Rect::new(inner_x, cursor_y, inner_w, tree_h);
            let splitter_rect = Rect::new(inner_x, cursor_y + tree_h, inner_w, splitter_h);

            let lower_y = splitter_rect.max().y;
            let tab_h = TAB_BAR_HEIGHT.min(lower_h);
            let tab_bar_rect = Rect::new(inner_x, lower_y, inner_w, tab_h);
            let detail_rect = Rect::new(
                inner_x,
                lower_y + tab_h,
                inner_w,
                (lower_h - tab_h).max(0.0),
            );

            DevToolsPanelLayout {
                panel_rect,
                resize_handle_rect,
                toolbar_rect,
                search_rect,
                tree_rect,
                splitter_rect,
                tab_bar_rect,
                detail_rect,
                breadcrumb_rect,
            }
        }
        DevToolsDockSide::Bottom => {
            let handle_h = RESIZE_HANDLE_THICKNESS.min(panel_rect.size.y);
            let resize_handle_rect = Rect::new(
                panel_rect.origin.x,
                panel_rect.origin.y,
                panel_rect.size.x,
                handle_h,
            );
            let mut cursor_y = panel_rect.origin.y + handle_h;
            let bottom_y = panel_rect.max().y;

            let toolbar_h = TOOLBAR_HEIGHT.min((bottom_y - cursor_y).max(0.0));
            let toolbar_rect =
                Rect::new(panel_rect.origin.x, cursor_y, panel_rect.size.x, toolbar_h);
            cursor_y += toolbar_h;

            let avail_after_toolbar = (bottom_y - cursor_y).max(0.0);
            let breadcrumb_h = BREADCRUMB_BAR_HEIGHT.min(avail_after_toolbar);
            let breadcrumb_rect = Rect::new(
                panel_rect.origin.x,
                bottom_y - breadcrumb_h,
                panel_rect.size.x,
                breadcrumb_h,
            );
            let body_h = (avail_after_toolbar - breadcrumb_h).max(0.0);
            let splitter_w = SPLITTER_THICKNESS.min(panel_rect.size.x);
            let split_avail_w = (panel_rect.size.x - splitter_w).max(0.0);
            let left_w = (split_avail_w * split_ratio)
                .round()
                .clamp(0.0, split_avail_w);
            let right_w = (split_avail_w - left_w).max(0.0);

            let left_x = panel_rect.origin.x;
            let search_h = SEARCH_BAR_HEIGHT.min(body_h);
            let search_rect = Rect::new(left_x, cursor_y, left_w, search_h);
            let tree_rect = Rect::new(
                left_x,
                cursor_y + search_h,
                left_w,
                (body_h - search_h).max(0.0),
            );

            let splitter_rect = Rect::new(left_x + left_w, cursor_y, splitter_w, body_h);

            let right_x = splitter_rect.max().x;
            let tab_h = TAB_BAR_HEIGHT.min(body_h);
            let tab_bar_rect = Rect::new(right_x, cursor_y, right_w, tab_h);
            let detail_rect = Rect::new(
                right_x,
                cursor_y + tab_h,
                right_w,
                (body_h - tab_h).max(0.0),
            );

            DevToolsPanelLayout {
                panel_rect,
                resize_handle_rect,
                toolbar_rect,
                search_rect,
                tree_rect,
                splitter_rect,
                tab_bar_rect,
                detail_rect,
                breadcrumb_rect,
            }
        }
    }
}

/// 计算 Elements 树区在给定可见行数下的总内容高度（逻辑像素）。
#[must_use]
pub fn compute_tree_content_height(visible_row_count: usize) -> f32 {
    TREE_PADDING_Y * 2.0 + (visible_row_count as f32) * TREE_ROW_HEIGHT
}

/// 计算当前活动详情标签页的总内容高度（逻辑像素），用于详情区滚动范围钳制。
#[must_use]
pub fn compute_detail_content_height(snapshot: &DevToolsSnapshot, state: &DevToolsState) -> f32 {
    match state.active_tab {
        DevToolsTab::StylesAndLayout => {
            let Some(detail) = snapshot.selected.as_ref() else {
                return DETAIL_PADDING * 2.0 + DETAIL_ROW_HEIGHT;
            };
            let mut h = DETAIL_PADDING * 2.0
                + BOX_MODEL_DIAGRAM_HEIGHT
                + 8.0
                + SOURCE_ROW_HEIGHT
                + 8.0
                + SECTION_HEADER_HEIGHT
                + 4.0
                + 4.0 * DETAIL_ROW_HEIGHT
                + 6.0;
            for group in &detail.style_groups {
                h += SECTION_HEADER_HEIGHT + 4.0;
                h += (group.properties.len() as f32) * DETAIL_ROW_HEIGHT;
                h += 6.0;
            }
            h
        }
        DevToolsTab::A11y => {
            let has_a11y = snapshot
                .selected
                .as_ref()
                .and_then(|s| s.a11y.as_ref())
                .is_some();
            if !has_a11y {
                return DETAIL_PADDING * 2.0 + DETAIL_ROW_HEIGHT;
            }
            // Role / Label / Value / Description / Bounds / States / Actions / Path 共 8 行。
            DETAIL_PADDING * 2.0 + SECTION_HEADER_HEIGHT + 8.0 * DETAIL_ROW_HEIGHT + 8.0
        }
        DevToolsTab::EventsAndHealth => {
            let mut h = DETAIL_PADDING * 2.0 + SECTION_HEADER_HEIGHT + 4.0;
            if snapshot.event_trace.is_empty() {
                h += DETAIL_ROW_HEIGHT;
            } else {
                h += (snapshot.event_trace.len() as f32) * (EVENT_TRACE_ROW_HEIGHT + 4.0);
            }
            h += 10.0 + SECTION_HEADER_HEIGHT + 4.0;
            if snapshot.violations.is_empty() {
                h += DETAIL_ROW_HEIGHT;
            } else {
                h += (snapshot.violations.len() as f32) * (VIOLATION_ROW_HEIGHT + 4.0);
            }
            h
        }
        DevToolsTab::Perf => {
            // 标题 + 5 项核心指标行（FPS / Frame / Layout / Nodes / Primitives）。
            DETAIL_PADDING * 2.0 + SECTION_HEADER_HEIGHT + 5.0 * (DETAIL_ROW_HEIGHT + 4.0) + 8.0
        }
    }
}

/// 无头测试入口：使用空文本塑形器发射 DevTools 交互面板。
#[must_use]
pub fn emit_devtools_panel(
    snapshot: &DevToolsSnapshot,
    state: &DevToolsState,
) -> DevToolsPanelOutput {
    emit_devtools_panel_with_shaper(snapshot, state, |_, _, _, _, _, _| Vec::new())
}

/// 完整发射 DevTools 可交互面板（含工具栏、搜索框、虚拟化 Elements 树区与 4 个详情标签页）。
///
/// 所有热区均强制落入 [`DEBUG_LAYER`]（`255`）与 [`super::DEVTOOLS_KEY_BASE`] 命名空间，
/// 所有图元绘制深度严格位于 `65_200..=65_535`。
pub fn emit_devtools_panel_with_shaper<F>(
    snapshot: &DevToolsSnapshot,
    state: &DevToolsState,
    mut shaper: F,
) -> DevToolsPanelOutput
where
    F: FnMut(&str, Rect, f32, u16, AlignX, AlignY) -> Vec<GlyphQuad>,
{
    let layout = compute_panel_layout(state, snapshot.viewport);
    let visible_indices = state.visible_tree_row_indices(&snapshot.nodes);
    let tree_content_height = compute_tree_content_height(visible_indices.len());
    let detail_content_height = compute_detail_content_height(snapshot, state);

    let mut out = WidgetOutput::default();
    if layout.panel_rect.size.x <= 1.0 || layout.panel_rect.size.y <= 1.0 {
        return DevToolsPanelOutput {
            output: out,
            layout,
            tree_clip_rect: layout.tree_rect,
            detail_clip_rect: layout.detail_rect,
            tree_primitive_range: 0..0,
            detail_primitive_range: 0..0,
            tree_content_height,
            detail_content_height,
            selectable_spans: Vec::new(),
            context_menu_rect: Rect::ZERO,
            context_menu_item_rects: Vec::new(),
        };
    }

    let z_bg = DEVTOOLS_PANEL_Z_BASE;
    let z_chrome = DEVTOOLS_PANEL_Z_BASE + 8;
    let z_chrome_text = DEVTOOLS_PANEL_Z_BASE + 12;
    let z_content = DEVTOOLS_PANEL_Z_BASE + 20;
    let z_content_text = DEVTOOLS_PANEL_Z_BASE + 24;
    let z_handle = DEVTOOLS_PANEL_Z_BASE + 36;

    // 1. 面板主背景卡片与外框，外加兜底容器热区拦截穿透点击。
    out.primitives.push(outlined(
        layout.panel_rect,
        0.0,
        Token::SURFACE,
        Token::CARD_BORDER,
        1.0,
        10.0,
        z_bg,
    ));
    out.hit = Some(
        HitRegion::new(
            devtools_panel_key(),
            DEBUG_LAYER,
            u32::from(z_bg),
            layout.panel_rect,
        )
        .with_cursor(CursorKind::Default),
    );

    // 注册显式瞬态滚动容器元数据（ADR-0062），树区与详情区使用独立静态子键。
    out.scroll_areas.push(state.tree_scrollable_area(
        devtools_tree_scroll_key(),
        layout.tree_rect,
        tree_content_height,
    ));
    out.scroll_areas.push(state.detail_scrollable_area(
        devtools_detail_scroll_key(),
        layout.detail_rect,
        detail_content_height,
    ));

    let mut emitter = SpanTextEmitter {
        spans: Vec::new(),
        selection: state.text_selection,
        shaper: &mut shaper,
    };

    // 2. 边缘拖拽调宽/调高手柄。
    emit_resize_handle(&layout, state, z_handle, &mut out);

    // 3. 顶部工具栏（Pick / Right-Bottom / Box / Health / 复制反馈胶囊 / Close）。
    emit_toolbar(
        &layout.toolbar_rect,
        snapshot,
        state,
        z_chrome,
        z_chrome_text,
        &mut out,
        &mut emitter,
    );

    // 4. 内联节点过滤搜索框。
    emit_search_bar(
        &layout.search_rect,
        state,
        z_chrome,
        z_chrome_text,
        &mut out,
        &mut emitter,
    );

    // 5. 树区背景底板（非滚动区本身）。
    if layout.tree_rect.size.x > 0.0 && layout.tree_rect.size.y > 0.0 {
        out.primitives.push(surface(
            layout.tree_rect,
            0.0,
            Token::SURFACE_SUNKEN,
            z_bg + 2,
        ));
    }

    // 6. Elements 树区虚拟化切片（记录 tree_primitive_range 供宿主压入 GpuClipNode）。
    let tree_start = out.primitives.len();
    emit_tree_pane(
        &layout.tree_rect,
        &visible_indices,
        snapshot,
        state,
        tree_content_height,
        z_content,
        z_content_text,
        &mut out,
        &mut emitter,
    );
    let tree_end = out.primitives.len();

    // 7. 树区与详情区分隔拖拽手柄。
    emit_splitter(&layout, state, z_handle, &mut out);

    // 8. 详情区 4 个 Tab 按钮。
    emit_tab_bar(
        &layout.tab_bar_rect,
        state,
        z_chrome,
        z_chrome_text,
        &mut out,
        &mut emitter,
    );

    // 9. 详情区背景底板。
    if layout.detail_rect.size.x > 0.0 && layout.detail_rect.size.y > 0.0 {
        out.primitives
            .push(surface(layout.detail_rect, 0.0, Token::SURFACE, z_bg + 2));
    }

    // 10. 详情区可滚动内容（记录 detail_primitive_range 供宿主压入 GpuClipNode）。
    let detail_start = out.primitives.len();
    emit_detail_pane(
        &layout.detail_rect,
        snapshot,
        state,
        detail_content_height,
        z_content,
        z_content_text,
        &mut out,
        &mut emitter,
    );
    let detail_end = out.primitives.len();

    // 11. 底栏祖先面包屑路径条（支持点击任意祖先节点快速切换选中，并注册可选中文本跨度）。
    emit_breadcrumb_bar(
        &layout.breadcrumb_rect,
        snapshot,
        state,
        z_chrome,
        z_chrome_text,
        &mut out,
        &mut emitter,
    );

    // 12. DevTools 独立右键菜单（位于 DEBUG_LAYER 顶层 z_handle + 20，自动做视口边界夹紧）。
    let (context_menu_rect, context_menu_item_rects) =
        if state.context_menu.open && !state.context_menu.items.is_empty() {
            emit_context_menu(
                &state.context_menu,
                snapshot.viewport,
                z_handle + 20,
                &mut out,
                &mut emitter,
            )
        } else {
            (Rect::ZERO, Vec::new())
        };

    DevToolsPanelOutput {
        output: out,
        layout,
        tree_clip_rect: layout.tree_rect,
        detail_clip_rect: layout.detail_rect,
        tree_primitive_range: tree_start..tree_end,
        detail_primitive_range: detail_start..detail_end,
        tree_content_height,
        detail_content_height,
        selectable_spans: emitter.spans,
        context_menu_rect,
        context_menu_item_rects,
    }
}

/// 无头测试入口：使用空文本塑形器发射画布高亮覆盖层（四层盒模型 + 静态违规双层红框）。
#[must_use]
pub fn emit_devtools_highlight_overlay(
    snapshot: &DevToolsSnapshot,
    state: &DevToolsState,
) -> WidgetOutput {
    emit_devtools_highlight_overlay_with_shaper(snapshot, state, |_, _, _, _, _, _| Vec::new())
}

/// 完整发射画布高亮覆盖层（深度严格位于 `65_000..=65_199`，零热区、零闪烁动画）。
///
/// * 当 `state.show_violations` 为真时，对 `snapshot.violations` 绘制静态高对比双层红框；
/// * 当 `state.show_box_model` 为真且存在高亮目标（优先 `state.hovered_tree_key` /
///   `snapshot.hovered_node_key`，否则 `snapshot.selected`）时，绘制四层盒模型半透明彩色填充与线框
///   及自动钳制在 `viewport` 内的浮动尺寸/源码标牌。
pub fn emit_devtools_highlight_overlay_with_shaper<F>(
    snapshot: &DevToolsSnapshot,
    state: &DevToolsState,
    mut shaper: F,
) -> WidgetOutput
where
    F: FnMut(&str, Rect, f32, u16, AlignX, AlignY) -> Vec<GlyphQuad>,
{
    let mut out = WidgetOutput::default();
    if snapshot.viewport.x <= 1.0 || snapshot.viewport.y <= 1.0 {
        return out;
    }

    // 1. 静态高对比双层红框（零定时动画，满足 ADR-0071 空闲零自激重绘红线）。
    if state.show_violations {
        for violation in &snapshot.violations {
            let r = violation.rect;
            if r.size.x <= 0.0 || r.size.y <= 0.0 {
                continue;
            }
            let halo_rect = r.inflate(2.0);
            push_rgba_rect(
                &mut out.primitives,
                halo_rect,
                VIOLATION_HALO_FILL_RGBA,
                0.0,
                DEVTOOLS_HIGHLIGHT_Z_BASE,
            );
            push_rgba_outline(
                &mut out.primitives,
                halo_rect,
                VIOLATION_HALO_BORDER_RGBA,
                2.0,
                DEVTOOLS_HIGHLIGHT_Z_BASE + 1,
            );
            push_rgba_outline(
                &mut out.primitives,
                r,
                VIOLATION_SOLID_BORDER_RGBA,
                2.0,
                DEVTOOLS_HIGHLIGHT_Z_BASE + 2,
            );
        }
    }

    // 2. 四层盒模型半透明彩色覆盖与浮动标签标牌。
    if state.show_box_model {
        if let Some(target) = resolve_highlight_target(snapshot, state) {
            emit_box_model_highlight(&target, snapshot.viewport, &mut out, &mut shaper);
        }
    }

    // 强制保证覆盖层零热区，不阻挡任何应用交互或拾取。
    out.hit = None;
    out.sub_hits.clear();
    out
}

/// 画布四层盒模型高亮目标元数据。
struct HighlightTarget<'a> {
    key: u64,
    tag: &'a str,
    label: &'a str,
    display_name: Option<&'a str>,
    semantic_id: Option<&'a str>,
    source_loc: &'a str,
    box_model: BoxModelMetrics,
}

/// 解析当前画布高亮目标：优先悬停节点（`state.hovered_tree_key` / `snapshot.hovered_node_key`），
/// 否则回退到当前选中节点（`snapshot.selected`）。
fn resolve_highlight_target<'a>(
    snapshot: &'a DevToolsSnapshot,
    state: &DevToolsState,
) -> Option<HighlightTarget<'a>> {
    let hovered_key = state.hovered_tree_key.or(snapshot.hovered_node_key);
    if let Some(key) = hovered_key {
        if let Some(selected) = snapshot.selected.as_ref() {
            if selected.key == key {
                return Some(HighlightTarget {
                    key: selected.key,
                    tag: selected.tag.as_str(),
                    label: selected.label.as_str(),
                    display_name: selected.display_name.as_deref(),
                    semantic_id: selected.semantic_id.as_deref(),
                    source_loc: selected.source_loc.as_str(),
                    box_model: selected.box_model,
                });
            }
        }
        if let Some(node) = snapshot.nodes.iter().find(|n| n.key == key) {
            return Some(HighlightTarget {
                key: node.key,
                tag: node.tag.as_str(),
                label: node.label.as_str(),
                display_name: node.display_name.as_deref(),
                semantic_id: node.semantic_id.as_deref(),
                source_loc: "",
                box_model: BoxModelMetrics::from_border_rect(
                    node.world_rect,
                    [0.0; 4],
                    [0.0; 4],
                    [0.0; 4],
                ),
            });
        }
    }

    snapshot.selected.as_ref().map(|selected| HighlightTarget {
        key: selected.key,
        tag: selected.tag.as_str(),
        label: selected.label.as_str(),
        display_name: selected.display_name.as_deref(),
        semantic_id: selected.semantic_id.as_deref(),
        source_loc: selected.source_loc.as_str(),
        box_model: selected.box_model,
    })
}

/// 在画布上发射四层盒模型非重叠色带、线框与视口钳制浮动标签标牌。
fn emit_box_model_highlight<F>(
    target: &HighlightTarget<'_>,
    viewport: Vec2,
    out: &mut WidgetOutput,
    shaper: &mut F,
) where
    F: FnMut(&str, Rect, f32, u16, AlignX, AlignY) -> Vec<GlyphQuad>,
{
    let bm = target.box_model;
    let z_fill = DEVTOOLS_HIGHLIGHT_Z_BASE + 10;
    let z_line = DEVTOOLS_HIGHLIGHT_Z_BASE + 18;
    let z_tip = DEVTOOLS_HIGHLIGHT_Z_BASE + 30;

    // 非重叠色带填充：Margin（橙）-> Border（黄）-> Padding（绿）-> Content（蓝）。
    push_rgba_ring(
        &mut out.primitives,
        bm.margin_rect,
        bm.border_rect,
        MARGIN_FILL_RGBA,
        z_fill,
    );
    push_rgba_ring(
        &mut out.primitives,
        bm.border_rect,
        bm.padding_rect,
        BORDER_FILL_RGBA,
        z_fill + 1,
    );
    push_rgba_ring(
        &mut out.primitives,
        bm.padding_rect,
        bm.content_rect,
        PADDING_FILL_RGBA,
        z_fill + 2,
    );
    if bm.content_rect.size.x > 0.0 && bm.content_rect.size.y > 0.0 {
        push_rgba_rect(
            &mut out.primitives,
            bm.content_rect,
            CONTENT_FILL_RGBA,
            0.0,
            z_fill + 3,
        );
    }

    // 各层细线轮廓。
    if bm.margin_rect != bm.border_rect {
        push_rgba_outline(
            &mut out.primitives,
            bm.margin_rect,
            MARGIN_BORDER_RGBA,
            1.0,
            z_line,
        );
    }
    if bm.border_rect.size.x > 0.0 && bm.border_rect.size.y > 0.0 {
        push_rgba_outline(
            &mut out.primitives,
            bm.border_rect,
            BORDER_BORDER_RGBA,
            1.0,
            z_line + 1,
        );
    }
    if bm.padding_rect != bm.border_rect
        && bm.padding_rect.size.x > 0.0
        && bm.padding_rect.size.y > 0.0
    {
        push_rgba_outline(
            &mut out.primitives,
            bm.padding_rect,
            PADDING_BORDER_RGBA,
            1.0,
            z_line + 2,
        );
    }
    if bm.content_rect.size.x > 0.0 && bm.content_rect.size.y > 0.0 {
        push_rgba_outline(
            &mut out.primitives,
            bm.content_rect,
            CONTENT_BORDER_RGBA,
            1.0,
            z_line + 3,
        );
    }

    // Chrome 风格浮动节点信息标牌（tag#key / label · WxH · source_loc），自动钳制在视口范围内不溢出。
    let display = target.display_name.map(str::trim).filter(|s| !s.is_empty());
    let semantic = target.semantic_id.map(str::trim).filter(|s| !s.is_empty());
    let identity = if let Some(name) = display {
        let short_name: String = name.chars().take(20).collect();
        if let Some(sem) = semantic {
            let short_sem: String = sem.chars().take(18).collect();
            format!("{short_name} <{}> #{short_sem}", target.tag)
        } else {
            format!("{short_name} <{}>", target.tag)
        }
    } else if let Some(sem) = semantic {
        let short_sem: String = sem.chars().take(20).collect();
        format!("<{}> #{short_sem}", target.tag)
    } else if !target.label.is_empty() {
        let short_name: String = target.label.chars().take(20).collect();
        format!("{} \"{}\"", target.tag, short_name)
    } else {
        format!("{}#{:x}", target.tag, target.key & 0xFFFF)
    };
    let size_text = format!(
        "{identity}  {:.0}x{:.0}",
        bm.border_rect.size.x, bm.border_rect.size.y
    );
    let label = if target.source_loc.is_empty() {
        size_text
    } else {
        let short_loc = shorten_source_loc(target.source_loc);
        format!("{size_text}  {short_loc}")
    };

    let tip_h = 22.0;
    let est_w = (label.len() as f32 * 6.5 + 16.0).clamp(84.0, (viewport.x - 8.0).max(84.0));
    let anchor = if bm.margin_rect.size.x > 0.0 || bm.margin_rect.size.y > 0.0 {
        bm.margin_rect
    } else {
        bm.border_rect
    };
    let max_x = (viewport.x - est_w - 4.0).max(4.0);
    let max_y = (viewport.y - tip_h - 4.0).max(4.0);
    let tip_x = anchor.origin.x.clamp(4.0, max_x);
    let preferred_y = anchor.origin.y - tip_h - 4.0;
    let tip_y = if preferred_y >= 4.0 {
        preferred_y.min(max_y)
    } else {
        (anchor.max().y + 4.0).clamp(4.0, max_y)
    };
    let tip_rect = Rect::new(tip_x, tip_y, est_w, tip_h);

    out.primitives.push(outlined(
        tip_rect,
        4.0,
        Token::HUD_BG,
        Token::OUTLINE_STRONG,
        1.0,
        4.0,
        z_tip,
    ));
    let text_rect = Rect::new(
        tip_rect.origin.x + 6.0,
        tip_rect.origin.y,
        (tip_rect.size.x - 12.0).max(0.0),
        tip_rect.size.y,
    );
    if text_rect.size.x > 2.0 {
        let quads = shaper(&label, text_rect, 11.0, 500, AlignX::Left, AlignY::Middle);
        emit_glyphs(
            &quads,
            Token::HUD_TEXT,
            z_tip + 2,
            &mut out.primitives,
            &mut out.payloads,
        );
    }
}

/// 发射抽屉边缘缩放手柄及其视觉指示条。
fn emit_resize_handle(
    layout: &DevToolsPanelLayout,
    state: &DevToolsState,
    z: u16,
    out: &mut WidgetOutput,
) {
    let rect = layout.resize_handle_rect;
    if rect.size.x <= 0.0 || rect.size.y <= 0.0 {
        return;
    }
    let bar_token = if state.resizing {
        Token::PRIMARY
    } else {
        Token::DIVIDER
    };
    let (visual_rect, cursor) = match state.dock {
        DevToolsDockSide::Right => (
            Rect::new(
                rect.origin.x,
                rect.origin.y,
                2.0_f32.min(rect.size.x),
                rect.size.y,
            ),
            CursorKind::ResizeEastWest,
        ),
        DevToolsDockSide::Bottom => (
            Rect::new(
                rect.origin.x,
                rect.origin.y,
                rect.size.x,
                2.0_f32.min(rect.size.y),
            ),
            CursorKind::ResizeNorthSouth,
        ),
    };
    out.primitives.push(surface(visual_rect, 0.0, bar_token, z));
    out.sub_hits.push(
        HitRegion::new(
            devtools_resize_handle_key(),
            DEBUG_LAYER,
            u32::from(z),
            rect,
        )
        .with_cursor(cursor),
    );
}

/// 发射顶部工具栏与 5 个操作按钮（Pick / Dock / Box / Health / 复制反馈胶囊 / Close）。
fn emit_toolbar(
    toolbar_rect: &Rect,
    snapshot: &DevToolsSnapshot,
    state: &DevToolsState,
    z_bg: u16,
    z_text: u16,
    out: &mut WidgetOutput,
    emitter: &mut SpanTextEmitter<'_>,
) {
    if toolbar_rect.size.x <= 2.0 || toolbar_rect.size.y <= 2.0 {
        return;
    }
    out.primitives
        .push(surface(*toolbar_rect, 0.0, Token::HEADER_BG, z_bg));
    // 底部 1px 分隔线。
    out.primitives.push(surface(
        Rect::new(
            toolbar_rect.origin.x,
            toolbar_rect.max().y - 1.0,
            toolbar_rect.size.x,
            1.0,
        ),
        0.0,
        Token::DIVIDER,
        z_bg + 1,
    ));

    let pad_x = 6.0;
    let gap = 4.0;
    let btn_h = (toolbar_rect.size.y - 8.0).clamp(16.0, 24.0);
    let btn_y = toolbar_rect.origin.y + (toolbar_rect.size.y - btn_h) * 0.5;
    let close_w = 42.0_f32.min((toolbar_rect.size.x * 0.2).max(24.0));
    let close_rect = Rect::new(
        (toolbar_rect.max().x - pad_x - close_w).max(toolbar_rect.origin.x),
        btn_y,
        close_w,
        btn_h,
    );

    let strings = DevToolsStrings::for_locale(state.locale);
    let dock_label = match state.dock {
        DevToolsDockSide::Right => strings.dock_right,
        DevToolsDockSide::Bottom => strings.dock_bottom,
    };
    let health_label = if snapshot.violations.is_empty() {
        strings.health.to_owned()
    } else {
        format!("{} ({})", strings.health, snapshot.violations.len())
    };

    let left_buttons: [(u64, &str, bool, bool); 4] = [
        (
            devtools_pick_button_key(),
            strings.pick,
            state.pick_mode,
            false,
        ),
        (devtools_dock_toggle_key(), dock_label, false, false),
        (
            devtools_toggle_box_model_key(),
            strings.box_model,
            state.show_box_model,
            false,
        ),
        (
            devtools_toggle_violations_key(),
            health_label.as_str(),
            state.show_violations,
            !snapshot.violations.is_empty(),
        ),
    ];

    // 若存在短暂复制成功反馈（如 "Copied" / "已复制"），在 Close 按钮左侧绘制轻提示胶囊。
    let mut right_edge = close_rect.origin.x;
    if let Some((msg, ttl)) = state.copy_feedback.as_ref() {
        if *ttl > 0 && !msg.is_empty() {
            let pill_w = (msg.chars().count() as f32 * 8.0 + 14.0).clamp(44.0, 96.0);
            let pill_x = close_rect.origin.x - gap - pill_w;
            if pill_x > toolbar_rect.origin.x + pad_x + 120.0 {
                let pill_rect = Rect::new(pill_x, btn_y, pill_w, btn_h);
                out.primitives.push(outlined(
                    pill_rect,
                    4.0,
                    Token::SUCCESS_SOFT,
                    Token::SUCCESS,
                    1.0,
                    0.0,
                    z_bg + 2,
                ));
                emitter.push_plain(
                    out,
                    msg,
                    pill_rect,
                    10.5,
                    600,
                    AlignX::Center,
                    AlignY::Middle,
                    Token::SUCCESS,
                    z_text,
                );
                right_edge = pill_rect.origin.x;
            }
        }
    }
    let left_limit = (right_edge - gap).max(toolbar_rect.origin.x + pad_x);
    let avail_left = (left_limit - (toolbar_rect.origin.x + pad_x)).max(0.0);
    let total_gaps = gap * 3.0;
    let max_btn_w = ((avail_left - total_gaps) / 4.0).max(0.0);

    let mut cur_x = toolbar_rect.origin.x + pad_x;
    for (key, label, active, warn_dot) in left_buttons {
        let desired_w = (label.len() as f32 * 6.8 + 14.0).clamp(38.0, 76.0);
        let btn_w = desired_w
            .min(max_btn_w.max(32.0))
            .min((left_limit - cur_x).max(0.0));
        if btn_w < 8.0 {
            break;
        }
        let btn_rect = Rect::new(cur_x, btn_y, btn_w, btn_h);
        let (fill, border, fg) = if active {
            (Token::PRIMARY, Token::PRIMARY, Token::ON_PRIMARY)
        } else {
            (Token::SURFACE_RAISED, Token::OUTLINE, Token::TEXT_PRIMARY)
        };
        out.primitives
            .push(outlined(btn_rect, 4.0, fill, border, 1.0, 0.0, z_bg + 2));
        if warn_dot && !active && btn_w > 18.0 {
            let dot = Rect::new(btn_rect.max().x - 8.0, btn_rect.origin.y + 3.0, 5.0, 5.0);
            out.primitives
                .push(surface(dot, 2.5, Token::ERROR, z_bg + 3));
        }
        emitter.push_plain(
            out,
            label,
            btn_rect,
            11.0,
            if active { 600 } else { 500 },
            AlignX::Center,
            AlignY::Middle,
            fg,
            z_text,
        );
        out.sub_hits.push(
            HitRegion::new(key, DEBUG_LAYER, u32::from(z_text), btn_rect)
                .with_cursor(CursorKind::Pointer),
        );
        cur_x += btn_w + gap;
    }

    // 右对齐 Close 按钮。
    if close_rect.size.x >= 8.0 {
        out.primitives.push(outlined(
            close_rect,
            4.0,
            Token::SURFACE_RAISED,
            Token::OUTLINE,
            1.0,
            0.0,
            z_bg + 2,
        ));
        emitter.push_plain(
            out,
            strings.close,
            close_rect,
            11.0,
            500,
            AlignX::Center,
            AlignY::Middle,
            Token::TEXT_PRIMARY,
            z_text,
        );
        out.sub_hits.push(
            HitRegion::new(
                devtools_close_button_key(),
                DEBUG_LAYER,
                u32::from(z_text),
                close_rect,
            )
            .with_cursor(CursorKind::Pointer),
        );
    }
}

/// 发射内联搜索过滤框。
fn emit_search_bar(
    search_rect: &Rect,
    state: &DevToolsState,
    z_bg: u16,
    z_text: u16,
    out: &mut WidgetOutput,
    emitter: &mut SpanTextEmitter<'_>,
) {
    if search_rect.size.x <= 4.0 || search_rect.size.y <= 4.0 {
        return;
    }
    out.primitives
        .push(surface(*search_rect, 0.0, Token::SURFACE, z_bg));

    let input_rect = Rect::new(
        search_rect.origin.x + 6.0,
        search_rect.origin.y + 3.0,
        (search_rect.size.x - 12.0).max(0.0),
        (search_rect.size.y - 6.0).max(0.0),
    );
    if input_rect.size.x <= 2.0 || input_rect.size.y <= 2.0 {
        return;
    }

    let (border, border_w) = if state.search_focused {
        (Token::FOCUS_RING, 2.0)
    } else {
        (Token::OUTLINE, 1.0)
    };
    out.primitives.push(outlined(
        input_rect,
        4.0,
        Token::SURFACE_SUNKEN,
        border,
        border_w,
        0.0,
        z_bg + 2,
    ));

    let strings = DevToolsStrings::for_locale(state.locale);
    let (display_text, color) = if state.search_query.is_empty() {
        (strings.search_placeholder, Token::TEXT_SECONDARY)
    } else {
        (state.search_query.as_str(), Token::TEXT_PRIMARY)
    };
    let text_rect = Rect::new(
        input_rect.origin.x + 8.0,
        input_rect.origin.y,
        (input_rect.size.x - 16.0).max(0.0),
        input_rect.size.y,
    );
    emitter.push_plain(
        out,
        display_text,
        text_rect,
        11.0,
        400,
        AlignX::Left,
        AlignY::Middle,
        color,
        z_text,
    );

    out.sub_hits.push(
        HitRegion::new(
            devtools_search_box_key(),
            DEBUG_LAYER,
            u32::from(z_text),
            input_rect,
        )
        .with_cursor(CursorKind::Text),
    );
}

/// 发射 Elements 节点树区的虚拟化可见切片（所有行热区与展开箭头热区均带 `tree_rect` 裁剪）。
#[expect(clippy::too_many_arguments)]
fn emit_tree_pane(
    tree_rect: &Rect,
    visible_indices: &[usize],
    snapshot: &DevToolsSnapshot,
    state: &DevToolsState,
    content_height: f32,
    z_row: u16,
    z_text: u16,
    out: &mut WidgetOutput,
    emitter: &mut SpanTextEmitter<'_>,
) {
    if tree_rect.size.x <= 2.0 || tree_rect.size.y <= 2.0 {
        return;
    }

    if visible_indices.is_empty() {
        let empty_msg = if state.search_query.trim().is_empty() {
            "No UI nodes"
        } else {
            "No matching nodes"
        };
        emitter.push_plain(
            out,
            empty_msg,
            *tree_rect,
            11.0,
            400,
            AlignX::Center,
            AlignY::Middle,
            Token::TEXT_SECONDARY,
            z_text,
        );
        return;
    }

    let max_scroll = (content_height - tree_rect.size.y).max(0.0);
    let raw_scroll = state.tree_scroll.offset().y;
    let scroll_y = if raw_scroll.is_finite() {
        raw_scroll.clamp(0.0, max_scroll)
    } else {
        0.0
    };

    let first_idx = ((scroll_y - TREE_PADDING_Y).max(0.0) / TREE_ROW_HEIGHT).floor() as usize;
    let last_idx = (((scroll_y + tree_rect.size.y - TREE_PADDING_Y).max(0.0)) / TREE_ROW_HEIGHT)
        .ceil() as usize;
    let start = first_idx.min(visible_indices.len());
    let end = last_idx.min(visible_indices.len());
    let clip = ClipRect::new(*tree_rect);
    let search_active = !state.search_query.trim().is_empty();

    for (offset, &node_idx) in visible_indices[start..end].iter().enumerate() {
        let node = &snapshot.nodes[node_idx];
        let idx = start + offset;
        let row_y = tree_rect.origin.y + TREE_PADDING_Y + (idx as f32) * TREE_ROW_HEIGHT - scroll_y;
        if row_y + TREE_ROW_HEIGHT <= tree_rect.origin.y || row_y >= tree_rect.max().y {
            continue;
        }
        let row_rect = Rect::new(tree_rect.origin.x, row_y, tree_rect.size.x, TREE_ROW_HEIGHT);

        let is_selected = state.selected_key == Some(node.key);
        let is_hovered =
            state.hovered_tree_key == Some(node.key) || snapshot.hovered_node_key == Some(node.key);

        if is_selected {
            out.primitives
                .push(surface(row_rect, 2.0, Token::SELECTION, z_row));
        } else if is_hovered {
            out.primitives
                .push(surface(row_rect, 2.0, Token::HOVER, z_row));
        }

        let indent = f32::from(node.depth.min(12)) * TREE_INDENT_STEP;
        let toggle_x = tree_rect.origin.x + 6.0 + indent;
        let toggle_size = 16.0;

        // 展开/折叠三角指示器及独立命中热区（Z 高于整行热区）。
        if node.has_children {
            let toggle_rect = Rect::new(
                toggle_x,
                row_y + (TREE_ROW_HEIGHT - toggle_size) * 0.5,
                toggle_size,
                toggle_size,
            );
            let arrow = if search_active || state.is_node_expanded(node) {
                "v"
            } else {
                ">"
            };
            let arrow_color = if is_selected {
                Token::ON_SELECTION
            } else {
                Token::TEXT_SECONDARY
            };
            emitter.push_plain(
                out,
                arrow,
                toggle_rect,
                10.0,
                600,
                AlignX::Center,
                AlignY::Middle,
                arrow_color,
                z_text,
            );
            out.sub_hits.push(
                HitRegion::new(
                    devtools_tree_toggle_key(node_idx),
                    DEBUG_LAYER,
                    u32::from(z_text + 2),
                    toggle_rect,
                )
                .with_cursor(CursorKind::Pointer)
                .with_clip(clip),
            );
        }

        // 右侧图元数徽标与违规标记点。
        let mut right_cursor = tree_rect.max().x - 6.0;
        if node.has_violation {
            let dot_size = 6.0;
            let dot_rect = Rect::new(
                right_cursor - dot_size,
                row_y + (TREE_ROW_HEIGHT - dot_size) * 0.5,
                dot_size,
                dot_size,
            );
            out.primitives
                .push(surface(dot_rect, 3.0, Token::ERROR, z_row + 2));
            right_cursor -= dot_size + 6.0;
        }

        let badge_text = format!("{}p", node.primitive_count);
        let badge_w = (badge_text.len() as f32 * 6.0 + 10.0).clamp(24.0, 48.0);
        if right_cursor - badge_w > toggle_x + 48.0 {
            let badge_rect = Rect::new(
                right_cursor - badge_w,
                row_y + 4.0,
                badge_w,
                TREE_ROW_HEIGHT - 8.0,
            );
            out.primitives.push(surface(
                badge_rect,
                3.0,
                if is_selected {
                    Token::PRIMARY
                } else {
                    Token::SURFACE_RAISED
                },
                z_row + 1,
            ));
            emitter.push_plain(
                out,
                &badge_text,
                badge_rect,
                9.5,
                500,
                AlignX::Center,
                AlignY::Middle,
                if is_selected {
                    Token::ON_PRIMARY
                } else {
                    Token::TEXT_SECONDARY
                },
                z_text,
            );
            right_cursor -= badge_w + 6.0;
        }

        // 主文本：Tag + 可读 label + WxH 尺寸。
        let text_x = toggle_x + toggle_size + 2.0;
        let text_w = (right_cursor - text_x).max(0.0);
        if text_w > 8.0 {
            let row_label = format_tree_row_label(node);
            let text_color = if is_selected {
                Token::ON_SELECTION
            } else if node.is_hidden {
                Token::TEXT_DISABLED
            } else {
                Token::TEXT_PRIMARY
            };
            emitter.push_selectable(
                out,
                &row_label,
                Rect::new(text_x, row_y, text_w, TREE_ROW_HEIGHT),
                11.0,
                if is_selected { 600 } else { 400 },
                AlignX::Left,
                AlignY::Middle,
                text_color,
                z_text,
                DevToolsSpanSection::TreeRow,
                Some(&node.tag),
                Some(&row_label),
                false,
                Some(clip),
            );
        }

        // 整行热区（附带 tree_rect 裁剪，防止滚动出界后穿透命中）。
        out.sub_hits.push(
            HitRegion::new(
                devtools_tree_row_key(node_idx),
                DEBUG_LAYER,
                u32::from(z_row + 1),
                row_rect,
            )
            .with_cursor(CursorKind::Pointer)
            .with_clip(clip),
        );
    }
}

/// 格式化 Elements 树单行展示文本：优先本地化 `display_name` + `<Tag>` + `#semantic_id` + `WxH`，
/// 无语义元数据时优雅回退至原有 `Tag "label"  WxH` 格式。
fn format_tree_row_label(node: &DevToolsNodeItem) -> String {
    let w = node.world_rect.size.x.round() as i32;
    let h = node.world_rect.size.y.round() as i32;
    let display = node
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let semantic = node
        .semantic_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(name) = display {
        let short_name = truncate_ascii_or_chars(name, 24);
        if let Some(sem) = semantic {
            let short_sem = truncate_ascii_or_chars(sem, 20);
            return format!("{short_name} <{}> #{short_sem}  {w}x{h}", node.tag);
        }
        return format!("{short_name} <{}>  {w}x{h}", node.tag);
    }
    if let Some(sem) = semantic {
        let short_sem = truncate_ascii_or_chars(sem, 24);
        return format!("<{}> #{short_sem}  {w}x{h}", node.tag);
    }
    if node.label.is_empty() {
        format!("{}  {}x{}", node.tag, w, h)
    } else {
        let short = truncate_ascii_or_chars(&node.label, 24);
        format!("{} \"{}\"  {}x{}", node.tag, short, w, h)
    }
}

/// 发射树区与详情区之间的分隔拖拽条。
fn emit_splitter(
    layout: &DevToolsPanelLayout,
    state: &DevToolsState,
    z: u16,
    out: &mut WidgetOutput,
) {
    let rect = layout.splitter_rect;
    if rect.size.x <= 0.0 || rect.size.y <= 0.0 {
        return;
    }
    out.primitives.push(surface(rect, 0.0, Token::DIVIDER, z));

    let (grip_rect, cursor) = match state.dock {
        DevToolsDockSide::Right => {
            let gw = 28.0_f32.min(rect.size.x * 0.5);
            let gh = 2.0_f32.min(rect.size.y);
            (
                Rect::new(
                    rect.origin.x + (rect.size.x - gw) * 0.5,
                    rect.origin.y + (rect.size.y - gh) * 0.5,
                    gw,
                    gh,
                ),
                CursorKind::ResizeNorthSouth,
            )
        }
        DevToolsDockSide::Bottom => {
            let gw = 2.0_f32.min(rect.size.x);
            let gh = 28.0_f32.min(rect.size.y * 0.5);
            (
                Rect::new(
                    rect.origin.x + (rect.size.x - gw) * 0.5,
                    rect.origin.y + (rect.size.y - gh) * 0.5,
                    gw,
                    gh,
                ),
                CursorKind::ResizeEastWest,
            )
        }
    };
    out.primitives
        .push(surface(grip_rect, 1.0, Token::OUTLINE_STRONG, z + 1));
    out.sub_hits.push(
        HitRegion::new(
            devtools_splitter_handle_key(),
            DEBUG_LAYER,
            u32::from(z + 1),
            rect,
        )
        .with_cursor(cursor),
    );
}

/// 发射详情区 4 个标签页切换按钮（Styles / A11y / Events / Perf）。
fn emit_tab_bar(
    tab_bar_rect: &Rect,
    state: &DevToolsState,
    z_bg: u16,
    z_text: u16,
    out: &mut WidgetOutput,
    emitter: &mut SpanTextEmitter<'_>,
) {
    if tab_bar_rect.size.x <= 2.0 || tab_bar_rect.size.y <= 2.0 {
        return;
    }
    out.primitives
        .push(surface(*tab_bar_rect, 0.0, Token::HEADER_BG, z_bg));
    out.primitives.push(surface(
        Rect::new(
            tab_bar_rect.origin.x,
            tab_bar_rect.max().y - 1.0,
            tab_bar_rect.size.x,
            1.0,
        ),
        0.0,
        Token::DIVIDER,
        z_bg + 1,
    ));

    let count = DevToolsTab::ALL.len() as f32;
    let tab_w = tab_bar_rect.size.x / count;
    for (i, tab) in DevToolsTab::ALL.iter().copied().enumerate() {
        let x = tab_bar_rect.origin.x + (i as f32) * tab_w;
        let rect = Rect::new(x, tab_bar_rect.origin.y, tab_w, tab_bar_rect.size.y);
        let active = state.active_tab == tab;
        if active {
            out.primitives
                .push(surface(rect, 0.0, Token::PRIMARY_SOFT, z_bg + 1));
            out.primitives.push(surface(
                Rect::new(rect.origin.x, rect.max().y - 2.0, rect.size.x, 2.0),
                0.0,
                Token::PRIMARY,
                z_bg + 2,
            ));
        }

        let strings = DevToolsStrings::for_locale(state.locale);
        let short_label = match tab {
            DevToolsTab::StylesAndLayout => strings.tab_styles,
            DevToolsTab::A11y => strings.tab_a11y,
            DevToolsTab::EventsAndHealth => strings.tab_events,
            DevToolsTab::Perf => strings.tab_perf,
        };
        emitter.push_plain(
            out,
            short_label,
            rect,
            11.0,
            if active { 600 } else { 500 },
            AlignX::Center,
            AlignY::Middle,
            if active {
                Token::PRIMARY
            } else {
                Token::TEXT_SECONDARY
            },
            z_text,
        );
        out.sub_hits.push(
            HitRegion::new(devtools_tab_key(tab), DEBUG_LAYER, u32::from(z_text), rect)
                .with_cursor(CursorKind::Pointer),
        );
    }
}

/// 发射当前激活详情标签页的可滚动内容区。
#[expect(clippy::too_many_arguments)]
fn emit_detail_pane(
    detail_rect: &Rect,
    snapshot: &DevToolsSnapshot,
    state: &DevToolsState,
    content_height: f32,
    z_base: u16,
    z_text: u16,
    out: &mut WidgetOutput,
    emitter: &mut SpanTextEmitter<'_>,
) {
    if detail_rect.size.x <= 4.0 || detail_rect.size.y <= 4.0 {
        return;
    }

    let max_scroll = (content_height - detail_rect.size.y).max(0.0);
    let raw_scroll = state.detail_scroll.offset().y;
    let scroll_y = if raw_scroll.is_finite() {
        raw_scroll.clamp(0.0, max_scroll)
    } else {
        0.0
    };
    let clip = ClipRect::new(*detail_rect);
    let content_x = detail_rect.origin.x + DETAIL_PADDING;
    let content_w = (detail_rect.size.x - DETAIL_PADDING * 2.0).max(0.0);
    let start_y = detail_rect.origin.y + DETAIL_PADDING - scroll_y;

    match state.active_tab {
        DevToolsTab::StylesAndLayout => emit_styles_tab(
            detail_rect,
            content_x,
            content_w,
            start_y,
            snapshot.selected.as_ref(),
            state,
            clip,
            z_base,
            z_text,
            out,
            emitter,
        ),
        DevToolsTab::A11y => emit_a11y_tab(
            detail_rect,
            content_x,
            content_w,
            start_y,
            snapshot.selected.as_ref(),
            DevToolsStrings::for_locale(state.locale),
            clip,
            z_base,
            z_text,
            out,
            emitter,
        ),
        DevToolsTab::EventsAndHealth => emit_events_and_health_tab(
            detail_rect,
            content_x,
            content_w,
            start_y,
            snapshot,
            DevToolsStrings::for_locale(state.locale),
            clip,
            z_base,
            z_text,
            out,
            emitter,
        ),
        DevToolsTab::Perf => emit_perf_tab(
            detail_rect,
            content_x,
            content_w,
            start_y,
            snapshot,
            DevToolsStrings::for_locale(state.locale),
            clip,
            z_base,
            z_text,
            out,
            emitter,
        ),
    }
}

/// 发射 `Styles & Layout` 标签页：四层盒模型示意图、源码位置 + Copy 按钮、样式属性分组与色块。
#[expect(clippy::too_many_arguments)]
fn emit_styles_tab(
    detail_rect: &Rect,
    x: f32,
    w: f32,
    mut y: f32,
    selected: Option<&DevToolsSelectedDetail>,
    state: &DevToolsState,
    clip: ClipRect,
    z_base: u16,
    z_text: u16,
    out: &mut WidgetOutput,
    emitter: &mut SpanTextEmitter<'_>,
) {
    let strings = DevToolsStrings::for_locale(state.locale);
    let Some(detail) = selected else {
        out.primitives.push(outlined(
            Rect::new(x, detail_rect.origin.y + DETAIL_PADDING, w, 28.0),
            4.0,
            Token::SURFACE_RAISED,
            Token::DIVIDER,
            1.0,
            0.0,
            z_base,
        ));
        emitter.push_plain(
            out,
            strings.select_node_hint,
            Rect::new(x, detail_rect.origin.y + DETAIL_PADDING, w, 28.0),
            11.0,
            400,
            AlignX::Center,
            AlignY::Middle,
            Token::TEXT_SECONDARY,
            z_text,
        );
        return;
    };

    // 1. 四层盒模型嵌套矩形图。
    let diagram_rect = Rect::new(x, y, w, BOX_MODEL_DIAGRAM_HEIGHT);
    if rect_intersects_y(diagram_rect, *detail_rect) {
        emit_box_model_diagram(
            diagram_rect,
            &detail.box_model,
            clip,
            z_base,
            z_text,
            out,
            emitter,
        );
    }
    y += BOX_MODEL_DIAGRAM_HEIGHT + 8.0;

    // 2. 源码位置行 + Copy 按钮。
    let source_row = Rect::new(x, y, w, SOURCE_ROW_HEIGHT);
    if rect_intersects_y(source_row, *detail_rect) {
        out.primitives.push(outlined(
            source_row,
            4.0,
            Token::CODE_BG,
            Token::DIVIDER,
            1.0,
            0.0,
            z_base,
        ));
        let summary_w = 58.0_f32.min((w * 0.24).max(40.0));
        let copy_w = 46.0_f32.min((w * 0.2).max(34.0));
        let summary_rect = Rect::new(
            (source_row.max().x - summary_w - 3.0).max(source_row.origin.x),
            source_row.origin.y + 3.0,
            summary_w,
            (SOURCE_ROW_HEIGHT - 6.0).max(0.0),
        );
        let copy_rect = Rect::new(
            (summary_rect.origin.x - copy_w - 4.0).max(source_row.origin.x),
            source_row.origin.y + 3.0,
            copy_w,
            (SOURCE_ROW_HEIGHT - 6.0).max(0.0),
        );
        let loc_text = if detail.source_loc.is_empty() {
            strings.no_source_location
        } else {
            detail.source_loc.as_str()
        };
        let loc_rect = Rect::new(
            source_row.origin.x + 6.0,
            source_row.origin.y,
            (copy_rect.origin.x - source_row.origin.x - 8.0).max(0.0),
            source_row.size.y,
        );
        emitter.push_selectable(
            out,
            loc_text,
            loc_rect,
            10.5,
            400,
            AlignX::Left,
            AlignY::Middle,
            Token::CODE_TEXT,
            z_text,
            DevToolsSpanSection::StylesSource,
            Some("Source"),
            Some(loc_text),
            true,
            Some(clip),
        );

        let copied = !detail.source_loc.is_empty()
            && state.last_copied_source.as_deref() == Some(detail.source_loc.as_str());
        out.primitives.push(outlined(
            copy_rect,
            3.0,
            if copied {
                Token::SUCCESS_SOFT
            } else {
                Token::SURFACE_RAISED
            },
            Token::OUTLINE,
            1.0,
            0.0,
            z_base + 1,
        ));
        emitter.push_plain(
            out,
            if copied { strings.copied } else { strings.copy },
            copy_rect,
            10.0,
            600,
            AlignX::Center,
            AlignY::Middle,
            if copied {
                Token::SUCCESS
            } else {
                Token::TEXT_PRIMARY
            },
            z_text,
        );
        out.sub_hits.push(
            HitRegion::new(
                devtools_copy_source_key(),
                DEBUG_LAYER,
                u32::from(z_text + 1),
                copy_rect,
            )
            .with_cursor(CursorKind::Pointer)
            .with_clip(clip),
        );

        let summary_copied = state.last_copied_summary.is_some();
        out.primitives.push(outlined(
            summary_rect,
            3.0,
            if summary_copied {
                Token::SUCCESS_SOFT
            } else {
                Token::SURFACE_RAISED
            },
            Token::OUTLINE,
            1.0,
            0.0,
            z_base + 1,
        ));
        emitter.push_plain(
            out,
            if summary_copied {
                strings.copied
            } else {
                strings.summary
            },
            summary_rect,
            10.0,
            600,
            AlignX::Center,
            AlignY::Middle,
            if summary_copied {
                Token::SUCCESS
            } else {
                Token::TEXT_PRIMARY
            },
            z_text,
        );
        out.sub_hits.push(
            HitRegion::new(
                devtools_copy_summary_key(),
                DEBUG_LAYER,
                u32::from(z_text + 1),
                summary_rect,
            )
            .with_cursor(CursorKind::Pointer)
            .with_clip(clip),
        );
    }
    y += SOURCE_ROW_HEIGHT + 8.0;

    // 2.5 Identity / 语义标识区（展示 Display Name / Semantic ID / i18n Key / Tree Path）。
    let id_header = Rect::new(x, y, w, SECTION_HEADER_HEIGHT);
    if rect_intersects_y(id_header, *detail_rect) {
        out.primitives
            .push(surface(id_header, 3.0, Token::SURFACE_RAISED, z_base));
        emitter.push_plain(
            out,
            strings.identity_section,
            Rect::new(x + 6.0, y, (w - 12.0).max(0.0), SECTION_HEADER_HEIGHT),
            11.0,
            600,
            AlignX::Left,
            AlignY::Middle,
            Token::TEXT_PRIMARY,
            z_text,
        );
    }
    y += SECTION_HEADER_HEIGHT + 4.0;

    let display_val = detail
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| non_empty_or_dash(&detail.label));
    let semantic_val = detail
        .semantic_id
        .as_deref()
        .map(non_empty_or_dash)
        .unwrap_or("-");
    let i18n_val = detail
        .i18n_key
        .as_deref()
        .map(non_empty_or_dash)
        .unwrap_or("-");
    let path_val = non_empty_or_dash(&detail.tree_path);
    let identity_rows: [(&str, &str); 4] = [
        (strings.display_name, display_val),
        (strings.semantic_id, semantic_val),
        (strings.i18n_key, i18n_val),
        (strings.tree_path, path_val),
    ];
    for (label, value) in identity_rows {
        let row_rect = Rect::new(x, y, w, DETAIL_ROW_HEIGHT);
        if rect_intersects_y(row_rect, *detail_rect) {
            emit_kv_row(
                row_rect,
                label,
                value,
                DevToolsSpanSection::StylesIdentity,
                clip,
                z_text,
                out,
                emitter,
            );
        }
        y += DETAIL_ROW_HEIGHT;
    }
    y += 6.0;

    // 3. 样式属性分组列表（含 10x10 颜色小方块预览）。
    for group in &detail.style_groups {
        let header_rect = Rect::new(x, y, w, SECTION_HEADER_HEIGHT);
        if rect_intersects_y(header_rect, *detail_rect) {
            out.primitives
                .push(surface(header_rect, 3.0, Token::SURFACE_RAISED, z_base));
            emitter.push_plain(
                out,
                &group.title,
                Rect::new(x + 6.0, y, (w - 12.0).max(0.0), SECTION_HEADER_HEIGHT),
                11.0,
                600,
                AlignX::Left,
                AlignY::Middle,
                Token::TEXT_PRIMARY,
                z_text,
            );
        }
        y += SECTION_HEADER_HEIGHT + 4.0;

        for prop in &group.properties {
            let row_rect = Rect::new(x, y, w, DETAIL_ROW_HEIGHT);
            if rect_intersects_y(row_rect, *detail_rect) {
                let name_w = (w * 0.42).clamp(64.0, 140.0);
                let name_rect = Rect::new(x + 6.0, y, (name_w - 6.0).max(0.0), DETAIL_ROW_HEIGHT);
                emitter.push_selectable(
                    out,
                    &prop.name,
                    name_rect,
                    10.5,
                    500,
                    AlignX::Left,
                    AlignY::Middle,
                    Token::TEXT_SECONDARY,
                    z_text,
                    DevToolsSpanSection::StylesProperty,
                    Some(&prop.name),
                    Some(&prop.value),
                    true,
                    Some(clip),
                );

                let mut val_x = x + name_w + 4.0;
                if let Some(rgba) = prop.swatch_rgba {
                    let swatch_rect =
                        Rect::new(val_x, y + (DETAIL_ROW_HEIGHT - 10.0) * 0.5, 10.0, 10.0);
                    push_rgba_rect(&mut out.primitives, swatch_rect, rgba, 2.0, z_base + 1);
                    out.primitives.push(outlined(
                        swatch_rect,
                        2.0,
                        Token::NONE,
                        Token::OUTLINE,
                        1.0,
                        0.0,
                        z_base + 2,
                    ));
                    val_x += 14.0;
                }
                let val_rect =
                    Rect::new(val_x, y, (x + w - val_x - 4.0).max(0.0), DETAIL_ROW_HEIGHT);
                emitter.push_selectable(
                    out,
                    &prop.value,
                    val_rect,
                    10.5,
                    400,
                    AlignX::Left,
                    AlignY::Middle,
                    Token::TEXT_PRIMARY,
                    z_text,
                    DevToolsSpanSection::StylesProperty,
                    Some(&prop.name),
                    Some(&prop.value),
                    true,
                    Some(clip),
                );
            }
            y += DETAIL_ROW_HEIGHT;
        }
        y += 6.0;
    }
}

/// 在详情区绘制四层盒模型嵌套矩形图（Margin 橙 / Border 黄 / Padding 绿 / Content 蓝 + 四边数值）。
fn emit_box_model_diagram(
    rect: Rect,
    bm: &BoxModelMetrics,
    clip: ClipRect,
    z_base: u16,
    z_text: u16,
    out: &mut WidgetOutput,
    emitter: &mut SpanTextEmitter<'_>,
) {
    let margin_box = rect;
    let border_box = inset_uniform(margin_box, 18.0, 14.0);
    let padding_box = inset_uniform(border_box, 18.0, 14.0);
    let content_box = inset_uniform(padding_box, 18.0, 14.0);

    // 四层嵌套色块与细边框。
    push_rgba_rect(
        &mut out.primitives,
        margin_box,
        MARGIN_FILL_RGBA,
        4.0,
        z_base,
    );
    push_rgba_outline(
        &mut out.primitives,
        margin_box,
        MARGIN_BORDER_RGBA,
        1.0,
        z_base + 1,
    );

    push_rgba_rect(
        &mut out.primitives,
        border_box,
        BORDER_FILL_RGBA,
        3.0,
        z_base + 1,
    );
    push_rgba_outline(
        &mut out.primitives,
        border_box,
        BORDER_BORDER_RGBA,
        1.0,
        z_base + 2,
    );

    push_rgba_rect(
        &mut out.primitives,
        padding_box,
        PADDING_FILL_RGBA,
        2.0,
        z_base + 2,
    );
    push_rgba_outline(
        &mut out.primitives,
        padding_box,
        PADDING_BORDER_RGBA,
        1.0,
        z_base + 3,
    );

    push_rgba_rect(
        &mut out.primitives,
        content_box,
        CONTENT_FILL_RGBA,
        2.0,
        z_base + 3,
    );
    push_rgba_outline(
        &mut out.primitives,
        content_box,
        CONTENT_BORDER_RGBA,
        1.0,
        z_base + 4,
    );

    // 左上角层名标签。
    emitter.push_plain(
        out,
        "margin",
        Rect::new(
            margin_box.origin.x + 4.0,
            margin_box.origin.y + 1.0,
            44.0,
            12.0,
        ),
        9.0,
        500,
        AlignX::Left,
        AlignY::Middle,
        Token::TEXT_PRIMARY,
        z_text,
    );
    emitter.push_plain(
        out,
        "border",
        Rect::new(
            border_box.origin.x + 4.0,
            border_box.origin.y + 1.0,
            40.0,
            12.0,
        ),
        9.0,
        500,
        AlignX::Left,
        AlignY::Middle,
        Token::TEXT_PRIMARY,
        z_text,
    );
    emitter.push_plain(
        out,
        "padding",
        Rect::new(
            padding_box.origin.x + 4.0,
            padding_box.origin.y + 1.0,
            46.0,
            12.0,
        ),
        9.0,
        500,
        AlignX::Left,
        AlignY::Middle,
        Token::TEXT_PRIMARY,
        z_text,
    );

    // 各层四边数值文本（top / right / bottom / left），均注册可选中文本跨度。
    emit_box_side_values(
        margin_box, "margin", bm.margin, 14.0, clip, z_text, out, emitter,
    );
    emit_box_side_values(
        border_box, "border", bm.border, 14.0, clip, z_text, out, emitter,
    );
    emit_box_side_values(
        padding_box,
        "padding",
        bm.padding,
        14.0,
        clip,
        z_text,
        out,
        emitter,
    );

    // 中心 Content 尺寸文本。
    let content_label = format!(
        "{:.0} x {:.0}",
        bm.content_size.x.max(0.0),
        bm.content_size.y.max(0.0)
    );
    emitter.push_selectable(
        out,
        &content_label,
        content_box,
        10.5,
        600,
        AlignX::Center,
        AlignY::Middle,
        Token::TEXT_PRIMARY,
        z_text,
        DevToolsSpanSection::StylesBoxModel,
        Some("content"),
        Some(&content_label),
        true,
        Some(clip),
    );
}

/// 在盒模型某一层的四边中点发射 `[top, right, bottom, left]` 可选中数值文本。
#[expect(clippy::too_many_arguments)]
fn emit_box_side_values(
    box_rect: Rect,
    layer_name: &str,
    sides: [f32; 4],
    band: f32,
    clip: ClipRect,
    z_text: u16,
    out: &mut WidgetOutput,
    emitter: &mut SpanTextEmitter<'_>,
) {
    let top_s = format_side_value(sides[0]);
    let right_s = format_side_value(sides[1]);
    let bottom_s = format_side_value(sides[2]);
    let left_s = format_side_value(sides[3]);
    let top_key = format!("{layer_name}-top");
    let right_key = format!("{layer_name}-right");
    let bottom_key = format!("{layer_name}-bottom");
    let left_key = format!("{layer_name}-left");

    let top_w = (box_rect.size.x - (band + 4.0) * 2.0).max(16.0);
    let top_x = box_rect.origin.x + (box_rect.size.x - top_w) * 0.5;
    emitter.push_selectable(
        out,
        &top_s,
        Rect::new(top_x, box_rect.origin.y, top_w, band),
        9.0,
        500,
        AlignX::Center,
        AlignY::Middle,
        Token::TEXT_PRIMARY,
        z_text,
        DevToolsSpanSection::StylesBoxModel,
        Some(&top_key),
        Some(&top_s),
        true,
        Some(clip),
    );
    emitter.push_selectable(
        out,
        &bottom_s,
        Rect::new(top_x, box_rect.max().y - band, top_w, band),
        9.0,
        500,
        AlignX::Center,
        AlignY::Middle,
        Token::TEXT_PRIMARY,
        z_text,
        DevToolsSpanSection::StylesBoxModel,
        Some(&bottom_key),
        Some(&bottom_s),
        true,
        Some(clip),
    );
    let side_h = (box_rect.size.y - band * 2.0).max(12.0);
    let side_y = box_rect.origin.y + (box_rect.size.y - side_h) * 0.5;
    emitter.push_selectable(
        out,
        &left_s,
        Rect::new(box_rect.origin.x, side_y, band + 4.0, side_h),
        9.0,
        500,
        AlignX::Center,
        AlignY::Middle,
        Token::TEXT_PRIMARY,
        z_text,
        DevToolsSpanSection::StylesBoxModel,
        Some(&left_key),
        Some(&left_s),
        true,
        Some(clip),
    );
    emitter.push_selectable(
        out,
        &right_s,
        Rect::new(box_rect.max().x - (band + 4.0), side_y, band + 4.0, side_h),
        9.0,
        500,
        AlignX::Center,
        AlignY::Middle,
        Token::TEXT_PRIMARY,
        z_text,
        DevToolsSpanSection::StylesBoxModel,
        Some(&right_key),
        Some(&right_s),
        true,
        Some(clip),
    );
}

/// 发射 `A11y` 标签页：直接展示 `A11yNodeInfo` 各字段（无数据时显示 `"No accessibility node"`）。
#[expect(clippy::too_many_arguments)]
fn emit_a11y_tab(
    detail_rect: &Rect,
    x: f32,
    w: f32,
    mut y: f32,
    selected: Option<&DevToolsSelectedDetail>,
    strings: &DevToolsStrings,
    clip: ClipRect,
    z_base: u16,
    z_text: u16,
    out: &mut WidgetOutput,
    emitter: &mut SpanTextEmitter<'_>,
) {
    let a11y = selected.and_then(|s| s.a11y.as_ref());
    let Some(info) = a11y else {
        let box_rect = Rect::new(x, detail_rect.origin.y + DETAIL_PADDING, w, 28.0);
        out.primitives.push(outlined(
            box_rect,
            4.0,
            Token::SURFACE_RAISED,
            Token::DIVIDER,
            1.0,
            0.0,
            z_base,
        ));
        emitter.push_plain(
            out,
            strings.no_a11y_node,
            box_rect,
            11.0,
            400,
            AlignX::Center,
            AlignY::Middle,
            Token::TEXT_SECONDARY,
            z_text,
        );
        return;
    };

    let header_rect = Rect::new(x, y, w, SECTION_HEADER_HEIGHT);
    if rect_intersects_y(header_rect, *detail_rect) {
        out.primitives
            .push(surface(header_rect, 3.0, Token::SURFACE_RAISED, z_base));
        emitter.push_plain(
            out,
            strings.a11y_section,
            Rect::new(x + 6.0, y, (w - 12.0).max(0.0), SECTION_HEADER_HEIGHT),
            11.0,
            600,
            AlignX::Left,
            AlignY::Middle,
            Token::TEXT_PRIMARY,
            z_text,
        );
    }
    y += SECTION_HEADER_HEIGHT + 4.0;

    let bounds_text = format!(
        "({:.0}, {:.0}) {:.0}x{:.0}",
        info.bounds.origin.x, info.bounds.origin.y, info.bounds.size.x, info.bounds.size.y
    );
    let states_text = if info.states.is_empty() {
        "-".to_owned()
    } else {
        info.states.join(", ")
    };
    let actions_text = if info.actions.is_empty() {
        "-".to_owned()
    } else {
        info.actions.join(", ")
    };

    let rows: [(&str, &str); 8] = [
        (strings.a11y_role, non_empty_or_dash(&info.role)),
        (strings.a11y_label, non_empty_or_dash(&info.label)),
        (strings.a11y_value, non_empty_or_dash(&info.value)),
        (
            strings.a11y_description,
            non_empty_or_dash(&info.description),
        ),
        (strings.a11y_bounds, bounds_text.as_str()),
        (strings.a11y_states, states_text.as_str()),
        (strings.a11y_actions, actions_text.as_str()),
        (
            strings.a11y_semantic_path,
            non_empty_or_dash(&info.semantic_path),
        ),
    ];

    for (label, value) in rows {
        let row_rect = Rect::new(x, y, w, DETAIL_ROW_HEIGHT);
        if rect_intersects_y(row_rect, *detail_rect) {
            emit_kv_row(
                row_rect,
                label,
                value,
                DevToolsSpanSection::A11y,
                clip,
                z_text,
                out,
                emitter,
            );
        }
        y += DETAIL_ROW_HEIGHT;
    }
}

/// 发射 `Events & Health` 标签页：事件冒泡轨迹（高亮 `stopped_at`）与可点击跳转的违规列表。
#[expect(clippy::too_many_arguments)]
fn emit_events_and_health_tab(
    detail_rect: &Rect,
    x: f32,
    w: f32,
    mut y: f32,
    snapshot: &DevToolsSnapshot,
    strings: &DevToolsStrings,
    clip: ClipRect,
    z_base: u16,
    z_text: u16,
    out: &mut WidgetOutput,
    emitter: &mut SpanTextEmitter<'_>,
) {
    // 1. Event Trace 区块。
    let trace_header = Rect::new(x, y, w, SECTION_HEADER_HEIGHT);
    if rect_intersects_y(trace_header, *detail_rect) {
        out.primitives
            .push(surface(trace_header, 3.0, Token::SURFACE_RAISED, z_base));
        emitter.push_plain(
            out,
            &format!("{} ({})", strings.event_trace, snapshot.event_trace.len()),
            Rect::new(x + 6.0, y, (w - 12.0).max(0.0), SECTION_HEADER_HEIGHT),
            11.0,
            600,
            AlignX::Left,
            AlignY::Middle,
            Token::TEXT_PRIMARY,
            z_text,
        );
    }
    y += SECTION_HEADER_HEIGHT + 4.0;

    if snapshot.event_trace.is_empty() {
        let empty_rect = Rect::new(x, y, w, DETAIL_ROW_HEIGHT);
        if rect_intersects_y(empty_rect, *detail_rect) {
            emitter.push_plain(
                out,
                strings.no_recent_events,
                empty_rect,
                10.5,
                400,
                AlignX::Left,
                AlignY::Middle,
                Token::TEXT_SECONDARY,
                z_text,
            );
        }
        y += DETAIL_ROW_HEIGHT;
    } else {
        for entry in &snapshot.event_trace {
            let card_rect = Rect::new(x, y, w, EVENT_TRACE_ROW_HEIGHT);
            if rect_intersects_y(card_rect, *detail_rect) {
                let border = if entry.stopped_at.is_some() {
                    Token::WARNING
                } else {
                    Token::DIVIDER
                };
                out.primitives.push(outlined(
                    card_rect,
                    4.0,
                    Token::CARD_BG,
                    border,
                    1.0,
                    0.0,
                    z_base,
                ));
                let top_line = format!("{} -> #{}", entry.event_kind, entry.target_key);
                emitter.push_selectable(
                    out,
                    &top_line,
                    Rect::new(x + 6.0, y + 2.0, (w - 12.0).max(0.0), 15.0),
                    10.5,
                    600,
                    AlignX::Left,
                    AlignY::Middle,
                    Token::TEXT_PRIMARY,
                    z_text,
                    DevToolsSpanSection::EventsAndHealth,
                    Some(&entry.event_kind),
                    Some(&top_line),
                    true,
                    Some(clip),
                );

                let chain = entry
                    .path
                    .iter()
                    .map(|k| {
                        if entry.stopped_at == Some(*k) {
                            format!("[#{} STOP]", k)
                        } else {
                            format!("#{k}")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" > ");
                let chain_color = if entry.stopped_at.is_some() {
                    Token::WARNING
                } else {
                    Token::TEXT_SECONDARY
                };
                emitter.push_selectable(
                    out,
                    &chain,
                    Rect::new(x + 6.0, y + 17.0, (w - 12.0).max(0.0), 15.0),
                    9.5,
                    if entry.stopped_at.is_some() { 600 } else { 400 },
                    AlignX::Left,
                    AlignY::Middle,
                    chain_color,
                    z_text,
                    DevToolsSpanSection::EventsAndHealth,
                    Some("Path"),
                    Some(&chain),
                    true,
                    Some(clip),
                );
            }
            y += EVENT_TRACE_ROW_HEIGHT + 4.0;
        }
    }

    y += 10.0;

    // 2. Layout Violations 区块（支持点击条目跳转选中节点）。
    let health_header = Rect::new(x, y, w, SECTION_HEADER_HEIGHT);
    if rect_intersects_y(health_header, *detail_rect) {
        out.primitives
            .push(surface(health_header, 3.0, Token::SURFACE_RAISED, z_base));
        emitter.push_plain(
            out,
            &format!("{} ({})", strings.violations, snapshot.violations.len()),
            Rect::new(x + 6.0, y, (w - 12.0).max(0.0), SECTION_HEADER_HEIGHT),
            11.0,
            600,
            AlignX::Left,
            AlignY::Middle,
            if snapshot.violations.is_empty() {
                Token::SUCCESS
            } else {
                Token::ERROR
            },
            z_text,
        );
    }
    y += SECTION_HEADER_HEIGHT + 4.0;

    if snapshot.violations.is_empty() {
        let empty_rect = Rect::new(x, y, w, DETAIL_ROW_HEIGHT);
        if rect_intersects_y(empty_rect, *detail_rect) {
            emitter.push_plain(
                out,
                strings.no_layout_violations,
                empty_rect,
                10.5,
                400,
                AlignX::Left,
                AlignY::Middle,
                Token::TEXT_SECONDARY,
                z_text,
            );
        }
        return;
    }

    for (idx, violation) in snapshot.violations.iter().enumerate() {
        let row_rect = Rect::new(x, y, w, VIOLATION_ROW_HEIGHT);
        if rect_intersects_y(row_rect, *detail_rect) {
            out.primitives.push(outlined(
                row_rect,
                4.0,
                Token::ERROR_SOFT,
                Token::ERROR,
                1.0,
                0.0,
                z_base,
            ));
            let title = format!("{}  (#{})", violation.rule, violation.node_key);
            emitter.push_selectable(
                out,
                &title,
                Rect::new(x + 8.0, y + 3.0, (w - 16.0).max(0.0), 16.0),
                10.5,
                600,
                AlignX::Left,
                AlignY::Middle,
                Token::ERROR,
                z_text,
                DevToolsSpanSection::EventsAndHealth,
                Some(&violation.rule),
                Some(&title),
                false,
                Some(clip),
            );
            emitter.push_selectable(
                out,
                &violation.message,
                Rect::new(x + 8.0, y + 19.0, (w - 16.0).max(0.0), 16.0),
                10.0,
                400,
                AlignX::Left,
                AlignY::Middle,
                Token::TEXT_PRIMARY,
                z_text,
                DevToolsSpanSection::EventsAndHealth,
                Some(&violation.rule),
                Some(&violation.message),
                false,
                Some(clip),
            );
            out.sub_hits.push(
                HitRegion::new(
                    devtools_violation_row_key(idx),
                    DEBUG_LAYER,
                    u32::from(z_text + 1),
                    row_rect,
                )
                .with_cursor(CursorKind::Pointer)
                .with_clip(clip),
            );
        }
        y += VIOLATION_ROW_HEIGHT + 4.0;
    }
}

/// 发射 `Perf` 标签页：展示 FPS、Frame ms、Layout us、Nodes、Primitives 摘要。
#[expect(clippy::too_many_arguments)]
fn emit_perf_tab(
    detail_rect: &Rect,
    x: f32,
    w: f32,
    mut y: f32,
    snapshot: &DevToolsSnapshot,
    strings: &DevToolsStrings,
    clip: ClipRect,
    z_base: u16,
    z_text: u16,
    out: &mut WidgetOutput,
    emitter: &mut SpanTextEmitter<'_>,
) {
    let header_rect = Rect::new(x, y, w, SECTION_HEADER_HEIGHT);
    if rect_intersects_y(header_rect, *detail_rect) {
        out.primitives
            .push(surface(header_rect, 3.0, Token::SURFACE_RAISED, z_base));
        emitter.push_plain(
            out,
            strings.perf_summary,
            Rect::new(x + 6.0, y, (w - 12.0).max(0.0), SECTION_HEADER_HEIGHT),
            11.0,
            600,
            AlignX::Left,
            AlignY::Middle,
            Token::TEXT_PRIMARY,
            z_text,
        );
    }
    y += SECTION_HEADER_HEIGHT + 6.0;

    let perf = snapshot.perf;
    let metrics = [
        (strings.perf_fps, format!("{:.1}", perf.fps)),
        (strings.perf_frame_time, format!("{:.2} ms", perf.frame_ms)),
        (strings.perf_layout_time, format!("{} us", perf.layout_us)),
        (strings.perf_nodes, format!("{}", perf.node_count)),
        (strings.perf_primitives, format!("{}", perf.primitive_count)),
    ];

    for (label, value) in metrics {
        let row_rect = Rect::new(x, y, w, DETAIL_ROW_HEIGHT);
        if rect_intersects_y(row_rect, *detail_rect) {
            out.primitives.push(outlined(
                row_rect,
                4.0,
                Token::CARD_BG,
                Token::DIVIDER,
                1.0,
                0.0,
                z_base,
            ));
            emit_kv_row(
                row_rect,
                label,
                &value,
                DevToolsSpanSection::Perf,
                clip,
                z_text,
                out,
                emitter,
            );
        }
        y += DETAIL_ROW_HEIGHT + 4.0;
    }
}

/// 发射底栏祖先面包屑路径条（`Root > ... > Selected`），支持点击任意祖先节点切换选中并注册可选中跨度。
fn emit_breadcrumb_bar(
    rect: &Rect,
    snapshot: &DevToolsSnapshot,
    state: &DevToolsState,
    z_chrome: u16,
    z_text: u16,
    out: &mut WidgetOutput,
    emitter: &mut SpanTextEmitter<'_>,
) {
    if rect.size.x <= 4.0 || rect.size.y <= 4.0 {
        return;
    }
    out.primitives
        .push(surface(*rect, 0.0, Token::SURFACE_RAISED, z_chrome));
    out.primitives.push(surface(
        Rect::new(rect.origin.x, rect.origin.y, rect.size.x, 1.0),
        0.0,
        Token::DIVIDER,
        z_chrome + 1,
    ));

    let selected_key = state
        .selected_key
        .or_else(|| snapshot.selected.as_ref().map(|d| d.key));
    let chain = ancestor_chain_indices(&snapshot.nodes, selected_key);
    if chain.is_empty() {
        emitter.push_plain(
            out,
            "No node selected",
            Rect::new(
                rect.origin.x + 8.0,
                rect.origin.y,
                (rect.size.x - 16.0).max(0.0),
                rect.size.y,
            ),
            10.5,
            400,
            AlignX::Left,
            AlignY::Middle,
            Token::TEXT_SECONDARY,
            z_text,
        );
        return;
    }

    // 超长路径保留尾部节点，确保当前选中项与就近祖先始终可见。
    let max_items = ((rect.size.x / 68.0).floor() as usize).clamp(2, 8);
    let start_idx = chain.len().saturating_sub(max_items);
    let visible_chain = &chain[start_idx..];

    let mut x = rect.origin.x + 6.0;
    let right_limit = rect.max().x - 6.0;
    let btn_h = (rect.size.y - 4.0).max(12.0);
    let btn_y = rect.origin.y + (rect.size.y - btn_h) * 0.5;

    for (pos, &node_idx) in visible_chain.iter().enumerate() {
        if x >= right_limit {
            break;
        }
        if pos > 0 {
            let sep_w = 10.0;
            if x + sep_w >= right_limit {
                break;
            }
            emitter.push_plain(
                out,
                ">",
                Rect::new(x, rect.origin.y, sep_w, rect.size.y),
                10.0,
                400,
                AlignX::Center,
                AlignY::Middle,
                Token::TEXT_SECONDARY,
                z_text,
            );
            x += sep_w;
        }
        let node = &snapshot.nodes[node_idx];
        let is_selected = Some(node.key) == selected_key;
        let item_text = if node.label.is_empty() {
            node.tag.clone()
        } else {
            let short_lbl: String = node.label.chars().take(10).collect();
            format!("{}({})", node.tag, short_lbl)
        };
        let est_w = (item_text.len() as f32 * 6.0 + 12.0).clamp(32.0, 120.0);
        let avail_w = (right_limit - x).max(0.0);
        if avail_w < 24.0 {
            break;
        }
        let btn_w = est_w.min(avail_w);
        let btn_rect = Rect::new(x, btn_y, btn_w, btn_h);
        if is_selected {
            out.primitives.push(outlined(
                btn_rect,
                3.0,
                Token::ACCENT_SOFT,
                Token::ACCENT,
                1.0,
                0.0,
                z_chrome + 2,
            ));
        }
        emitter.push_selectable(
            out,
            &item_text,
            Rect::new(
                btn_rect.origin.x + 4.0,
                btn_rect.origin.y,
                (btn_rect.size.x - 8.0).max(0.0),
                btn_rect.size.y,
            ),
            10.5,
            if is_selected { 600 } else { 400 },
            AlignX::Left,
            AlignY::Middle,
            if is_selected {
                Token::ACCENT
            } else {
                Token::TEXT_SECONDARY
            },
            z_text,
            DevToolsSpanSection::Breadcrumb,
            Some("Breadcrumb"),
            Some(&node.tree_path),
            true,
            None,
        );
        out.sub_hits.push(
            HitRegion::new(
                devtools_breadcrumb_node_key(node_idx),
                DEBUG_LAYER,
                u32::from(z_text + 1),
                btn_rect,
            )
            .with_cursor(CursorKind::Pointer),
        );
        x += btn_w + 2.0;
    }
}

/// 发射单条左键右值属性行，并为键名与键值分别登记可选中文本跨度与 I-beam 热区。
#[expect(clippy::too_many_arguments)]
fn emit_kv_row(
    rect: Rect,
    key: &str,
    value: &str,
    section: DevToolsSpanSection,
    clip: ClipRect,
    z_text: u16,
    out: &mut WidgetOutput,
    emitter: &mut SpanTextEmitter<'_>,
) {
    let key_w = (rect.size.x * 0.42).clamp(64.0, 140.0);
    emitter.push_selectable(
        out,
        key,
        Rect::new(
            rect.origin.x + 6.0,
            rect.origin.y,
            (key_w - 6.0).max(0.0),
            rect.size.y,
        ),
        10.5,
        500,
        AlignX::Left,
        AlignY::Middle,
        Token::TEXT_SECONDARY,
        z_text,
        section,
        Some(key),
        Some(value),
        true,
        Some(clip),
    );
    emitter.push_selectable(
        out,
        value,
        Rect::new(
            rect.origin.x + key_w + 4.0,
            rect.origin.y,
            (rect.size.x - key_w - 10.0).max(0.0),
            rect.size.y,
        ),
        10.5,
        500,
        AlignX::Left,
        AlignY::Middle,
        Token::TEXT_PRIMARY,
        z_text,
        section,
        Some(key),
        Some(value),
        true,
        Some(clip),
    );
}

/// DevTools 文本整形回调类型别名。
type TextShaperFn<'a> = &'a mut dyn FnMut(&str, Rect, f32, u16, AlignX, AlignY) -> Vec<GlyphQuad>;

/// 带可选中文本跨度登记与半透明蓝选区高亮的文本发射器。
struct SpanTextEmitter<'a> {
    spans: Vec<DevToolsSelectableSpan>,
    selection: Option<DevToolsTextSelection>,
    shaper: TextShaperFn<'a>,
}

impl SpanTextEmitter<'_> {
    /// 发射普通非可选中文本（按钮、分组标题、占位文案、菜单项等）。
    #[expect(clippy::too_many_arguments)]
    fn push_plain(
        &mut self,
        out: &mut WidgetOutput,
        text: &str,
        rect: Rect,
        size: f32,
        weight: u16,
        align_x: AlignX,
        align_y: AlignY,
        color: Token,
        z: u16,
    ) {
        if rect.size.x <= 2.0 || rect.size.y <= 2.0 || text.is_empty() {
            return;
        }
        let quads = (self.shaper)(text, rect, size, weight, align_x, align_y);
        emit_glyphs(&quads, color, z, &mut out.primitives, &mut out.payloads);
    }

    /// 发射可选中文本跨度：计算每字符 X 坐标表、绘制选区高亮背景并按需发射 `CursorKind::Text` 热区。
    #[expect(clippy::too_many_arguments)]
    fn push_selectable(
        &mut self,
        out: &mut WidgetOutput,
        text: &str,
        rect: Rect,
        size: f32,
        weight: u16,
        align_x: AlignX,
        align_y: AlignY,
        color: Token,
        z_text: u16,
        tab_section: DevToolsSpanSection,
        key_label: Option<&str>,
        value_text: Option<&str>,
        emit_hit: bool,
        clip: Option<ClipRect>,
    ) {
        if rect.size.x <= 2.0 || rect.size.y <= 2.0 || text.is_empty() {
            return;
        }
        let quads = (self.shaper)(text, rect, size, weight, align_x, align_y);
        let char_xs = compute_char_xs(text, &quads, rect, size, align_x);
        let span_id = self.spans.len() as u32;
        let span = DevToolsSelectableSpan {
            id: span_id,
            rect,
            text: text.to_owned(),
            key_label: key_label.map(str::to_owned),
            value_text: value_text.map(str::to_owned),
            tab_section,
            char_xs,
        };

        if let Some(sel) = self.selection {
            if sel.span_id == span_id && !sel.is_empty() {
                if let Some(sel_rect) = span.selection_rect(sel.anchor, sel.focus) {
                    push_rgba_rect(
                        &mut out.primitives,
                        sel_rect,
                        SELECTION_HIGHLIGHT_RGBA,
                        2.0,
                        z_text.saturating_sub(1),
                    );
                }
            }
        }

        emit_glyphs(
            &quads,
            color,
            z_text,
            &mut out.primitives,
            &mut out.payloads,
        );

        if emit_hit {
            let mut hit = HitRegion::new(
                devtools_selectable_span_key(span_id),
                DEBUG_LAYER,
                u32::from(z_text),
                rect,
            )
            .with_cursor(CursorKind::Text);
            if let Some(c) = clip {
                hit = hit.with_clip(c);
            }
            out.sub_hits.push(hit);
        }

        self.spans.push(span);
    }
}

/// 根据字形四元组或等比例字符宽度计算每个字符前缘相对 `rect.origin.x` 的 X 坐标序列（长度 `char_count + 1`）。
fn compute_char_xs(
    text: &str,
    quads: &[GlyphQuad],
    rect: Rect,
    font_size: f32,
    align_x: AlignX,
) -> Vec<f32> {
    let char_count = text.chars().count();
    if char_count == 0 {
        return vec![0.0];
    }
    if quads.len() == char_count {
        let mut xs = Vec::with_capacity(char_count + 1);
        let mut prev = 0.0_f32;
        for q in quads {
            let x = (q.rect.origin.x - rect.origin.x).max(prev);
            xs.push(x);
            prev = x;
        }
        if let Some(last) = quads.last() {
            let end_x = (last.rect.max().x - rect.origin.x).max(prev);
            xs.push(end_x);
        }
        return xs;
    }

    let mut total_weight = 0.0_f32;
    for ch in text.chars() {
        total_weight += if ch.is_ascii() { 0.58 } else { 1.0 };
    }
    let (start_x, total_w) = if let (Some(first), Some(last)) = (quads.first(), quads.last()) {
        (
            (first.rect.origin.x - rect.origin.x).max(0.0),
            (last.rect.max().x - first.rect.origin.x).max(0.0),
        )
    } else {
        let est_w = (total_weight * font_size.max(6.0)).min(rect.size.x.max(0.0));
        let sx = match align_x {
            AlignX::Left => 0.0,
            AlignX::Center => ((rect.size.x - est_w) * 0.5).max(0.0),
            AlignX::Right => (rect.size.x - est_w).max(0.0),
        };
        (sx, est_w)
    };

    let mut xs = Vec::with_capacity(char_count + 1);
    xs.push(start_x);
    let mut acc = 0.0_f32;
    for ch in text.chars() {
        acc += if ch.is_ascii() { 0.58 } else { 1.0 };
        let frac = if total_weight > 0.0 {
            acc / total_weight
        } else {
            1.0
        };
        xs.push(start_x + total_w * frac);
    }
    xs
}

/// 在 `DEBUG_LAYER` 顶层发射 Chrome DevTools 风格深色上下文菜单，并自动执行视口边界夹紧。
fn emit_context_menu(
    menu: &DevToolsContextMenuState,
    viewport: Vec2,
    z_menu: u16,
    out: &mut WidgetOutput,
    emitter: &mut SpanTextEmitter<'_>,
) -> (Rect, Vec<Rect>) {
    let vw = if viewport.x.is_finite() {
        viewport.x.max(120.0)
    } else {
        800.0
    };
    let vh = if viewport.y.is_finite() {
        viewport.y.max(80.0)
    } else {
        600.0
    };
    let max_chars = menu
        .items
        .iter()
        .map(|item| item.label.chars().count())
        .max()
        .unwrap_or(12);
    let desired_w = (max_chars as f32 * 7.5 + 28.0).clamp(180.0, 280.0);
    let menu_w = desired_w.min((vw - 8.0).max(120.0));
    let sep_count = menu
        .items
        .iter()
        .enumerate()
        .filter(|(i, item)| *i > 0 && item.separator_before)
        .count();
    let menu_h = CONTEXT_MENU_PAD_Y * 2.0
        + (menu.items.len() as f32) * CONTEXT_MENU_ITEM_H
        + (sep_count as f32) * CONTEXT_MENU_SEP_H;

    let max_x = (vw - menu_w - 4.0).max(4.0);
    let max_y = (vh - menu_h - 4.0).max(4.0);
    let ax = if menu.anchor.x.is_finite() {
        menu.anchor.x
    } else {
        4.0
    };
    let ay = if menu.anchor.y.is_finite() {
        menu.anchor.y
    } else {
        4.0
    };
    let menu_rect = Rect::new(ax.clamp(4.0, max_x), ay.clamp(4.0, max_y), menu_w, menu_h);

    // 深色圆角面板底板与 1px 边框。
    push_rgba_rect(
        &mut out.primitives,
        menu_rect,
        CONTEXT_MENU_BG_RGBA,
        6.0,
        z_menu,
    );
    push_rgba_outline(
        &mut out.primitives,
        menu_rect,
        CONTEXT_MENU_BORDER_RGBA,
        1.0,
        z_menu + 1,
    );
    out.sub_hits.push(
        HitRegion::new(
            devtools_context_menu_key(),
            DEBUG_LAYER,
            u32::from(z_menu),
            menu_rect,
        )
        .with_cursor(CursorKind::Default),
    );

    let mut item_rects = Vec::with_capacity(menu.items.len());
    let mut cur_y = menu_rect.origin.y + CONTEXT_MENU_PAD_Y;
    for (idx, item) in menu.items.iter().enumerate() {
        if idx > 0 && item.separator_before {
            let sep_y = cur_y + (CONTEXT_MENU_SEP_H - 1.0) * 0.5;
            push_rgba_rect(
                &mut out.primitives,
                Rect::new(
                    menu_rect.origin.x + 8.0,
                    sep_y,
                    (menu_rect.size.x - 16.0).max(0.0),
                    1.0,
                ),
                CONTEXT_MENU_SEP_RGBA,
                0.0,
                z_menu + 2,
            );
            cur_y += CONTEXT_MENU_SEP_H;
        }

        let item_rect = Rect::new(
            menu_rect.origin.x + 4.0,
            cur_y,
            (menu_rect.size.x - 8.0).max(0.0),
            CONTEXT_MENU_ITEM_H,
        );
        if item.enabled && menu.hovered_index == Some(idx) {
            push_rgba_rect(
                &mut out.primitives,
                item_rect,
                CONTEXT_MENU_HOVER_RGBA,
                4.0,
                z_menu + 2,
            );
        }
        let text_color = if item.enabled {
            Token::HUD_TEXT
        } else {
            Token::TEXT_DISABLED
        };
        emitter.push_plain(
            out,
            &item.label,
            Rect::new(
                item_rect.origin.x + 8.0,
                item_rect.origin.y,
                (item_rect.size.x - 16.0).max(0.0),
                item_rect.size.y,
            ),
            11.0,
            400,
            AlignX::Left,
            AlignY::Middle,
            text_color,
            z_menu + 4,
        );
        out.sub_hits.push(
            HitRegion::new(
                devtools_context_menu_item_key(idx),
                DEBUG_LAYER,
                u32::from(z_menu + 4),
                item_rect,
            )
            .with_cursor(if item.enabled {
                CursorKind::Pointer
            } else {
                CursorKind::Default
            }),
        );
        item_rects.push(item_rect);
        cur_y += CONTEXT_MENU_ITEM_H;
    }

    (menu_rect, item_rects)
}

/// 推入直接 RGBA8 填充圆角矩形图元（经 `PrimFlags::DIRECT_RGBA_FILL` 直传，无需修改主题 LUT）。
fn push_rgba_rect(
    primitives: &mut Vec<GpuPrimitiveInstance>,
    rect: Rect,
    rgba: [u8; 4],
    radius: f32,
    z: u16,
) {
    if rect.size.x <= 0.0 || rect.size.y <= 0.0 || rgba[3] == 0 {
        return;
    }
    let clamped_radius = if radius.is_finite() {
        radius.max(0.0)
    } else {
        0.0
    };
    let mut prim = instance(
        rect,
        [clamped_radius; 4],
        Token::NONE,
        Token::NONE,
        0.0,
        0.0,
        PrimType::RoundedRect,
        SubElement::Background,
        z,
    );
    prim.fill_token_or_uv = pack_rgba8(rgba);
    prim.prim_type_and_flags = GpuPrimitiveInstance::pack_type(
        PrimType::RoundedRect,
        BlendMode::Normal,
        PrimFlags::with_sub(SubElement::Background, PrimFlags::DIRECT_RGBA_FILL).bits(),
    );
    prim.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(z, 1.0);
    primitives.push(prim);
}

/// 以 4 条无重叠边条绘制直接 RGBA8 矩形线框。
fn push_rgba_outline(
    primitives: &mut Vec<GpuPrimitiveInstance>,
    rect: Rect,
    rgba: [u8; 4],
    thickness: f32,
    z: u16,
) {
    if rect.size.x <= 0.0 || rect.size.y <= 0.0 || thickness <= 0.0 || rgba[3] == 0 {
        return;
    }
    let t = thickness
        .min(rect.size.x * 0.5)
        .min(rect.size.y * 0.5)
        .max(0.5);
    // 上边与下边。
    push_rgba_rect(
        primitives,
        Rect::new(rect.origin.x, rect.origin.y, rect.size.x, t),
        rgba,
        0.0,
        z,
    );
    push_rgba_rect(
        primitives,
        Rect::new(rect.origin.x, rect.max().y - t, rect.size.x, t),
        rgba,
        0.0,
        z,
    );
    // 左边与右边（扣除上下角避免半透明叠色）。
    let mid_h = (rect.size.y - t * 2.0).max(0.0);
    if mid_h > 0.0 {
        push_rgba_rect(
            primitives,
            Rect::new(rect.origin.x, rect.origin.y + t, t, mid_h),
            rgba,
            0.0,
            z,
        );
        push_rgba_rect(
            primitives,
            Rect::new(rect.max().x - t, rect.origin.y + t, t, mid_h),
            rgba,
            0.0,
            z,
        );
    }
}

/// 绘制 `outer` 减去 `inner` 后的 4 条无重叠环形色带（用于四层盒模型避免半透明中心叠色）。
fn push_rgba_ring(
    primitives: &mut Vec<GpuPrimitiveInstance>,
    outer: Rect,
    inner: Rect,
    rgba: [u8; 4],
    z: u16,
) {
    if outer.size.x <= 0.0 || outer.size.y <= 0.0 || rgba[3] == 0 {
        return;
    }
    let top_h = (inner.origin.y - outer.origin.y).clamp(0.0, outer.size.y);
    let bottom_h = (outer.max().y - inner.max().y).clamp(0.0, (outer.size.y - top_h).max(0.0));
    let mid_y = outer.origin.y + top_h;
    let mid_h = (outer.size.y - top_h - bottom_h).max(0.0);
    let left_w = (inner.origin.x - outer.origin.x).clamp(0.0, outer.size.x);
    let right_w = (outer.max().x - inner.max().x).clamp(0.0, (outer.size.x - left_w).max(0.0));

    if top_h > 0.0 {
        push_rgba_rect(
            primitives,
            Rect::new(outer.origin.x, outer.origin.y, outer.size.x, top_h),
            rgba,
            0.0,
            z,
        );
    }
    if bottom_h > 0.0 {
        push_rgba_rect(
            primitives,
            Rect::new(
                outer.origin.x,
                outer.max().y - bottom_h,
                outer.size.x,
                bottom_h,
            ),
            rgba,
            0.0,
            z,
        );
    }
    if mid_h > 0.0 && left_w > 0.0 {
        push_rgba_rect(
            primitives,
            Rect::new(outer.origin.x, mid_y, left_w, mid_h),
            rgba,
            0.0,
            z,
        );
    }
    if mid_h > 0.0 && right_w > 0.0 {
        push_rgba_rect(
            primitives,
            Rect::new(outer.max().x - right_w, mid_y, right_w, mid_h),
            rgba,
            0.0,
            z,
        );
    }
}

/// 将矩形在水平与垂直方向分别向内均匀收缩，保持非负宽高。
fn inset_uniform(rect: Rect, dx: f32, dy: f32) -> Rect {
    let nx = rect.origin.x + dx.min(rect.size.x * 0.5);
    let ny = rect.origin.y + dy.min(rect.size.y * 0.5);
    let nw = (rect.size.x - dx * 2.0).max(0.0);
    let nh = (rect.size.y - dy * 2.0).max(0.0);
    Rect::new(nx, ny, nw, nh)
}

/// 判断子矩形在垂直方向上是否与裁剪视口相交。
fn rect_intersects_y(item: Rect, clip: Rect) -> bool {
    item.max().y > clip.origin.y && item.origin.y < clip.max().y
}

/// 格式化盒模型单边数值（零值显示 `"0"`，整值不带小数点）。
fn format_side_value(v: f32) -> String {
    if !v.is_finite() || v.abs() < 0.05 {
        return "0".to_owned();
    }
    if (v - v.round()).abs() < 0.05 {
        format!("{}", v.round() as i32)
    } else {
        format!("{v:.1}")
    }
}

/// 空字符串回退为 `"-"`。
fn non_empty_or_dash(s: &str) -> &str {
    if s.is_empty() { "-" } else { s }
}

/// 截断过长文本（按字符边界安全截断并附加 `"..."`）。
fn truncate_ascii_or_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}...")
    } else {
        collected
    }
}

/// 压缩源码路径，仅保留末级文件名与行列号，避免浮动标牌过宽。
fn shorten_source_loc(loc: &str) -> &str {
    loc.rsplit(['/', '\\']).next().unwrap_or(loc)
}

#[cfg(test)]
mod tests {
    use unbound_input::DEBUG_LAYER;
    use unbound_math::{Rect, Vec2};

    use super::{
        DEVTOOLS_HIGHLIGHT_Z_BASE, DEVTOOLS_HIGHLIGHT_Z_MAX, DEVTOOLS_PANEL_Z_BASE,
        DEVTOOLS_PANEL_Z_MAX, compute_panel_layout, emit_devtools_highlight_overlay,
        emit_devtools_panel,
    };
    use crate::devtools::{
        A11yNodeInfo, BoxModelMetrics, DevToolsDockSide, DevToolsHitTarget, DevToolsNodeItem,
        DevToolsSelectedDetail, DevToolsSnapshot, DevToolsState, DevToolsTab, EventTraceEntry,
        PerfSummary, StyleProperty, StylePropertyGroup, ViolationEntry, decode_devtools_key,
        is_devtools_key,
    };

    fn make_node(
        key: u64,
        parent_key: Option<u64>,
        depth: u16,
        has_children: bool,
    ) -> DevToolsNodeItem {
        DevToolsNodeItem {
            key,
            parent_key,
            depth,
            has_children,
            tag: "Button".to_owned(),
            label: format!("Item {key}"),
            semantic_id: None,
            display_name: None,
            tree_path: String::new(),
            world_rect: Rect::new(20.0, 40.0 + (key as f32) * 2.0, 120.0, 32.0),
            primitive_count: 3,
            has_violation: key % 10 == 0,
            is_hidden: false,
            is_portal: false,
        }
    }

    fn make_rich_snapshot(node_count: usize) -> DevToolsSnapshot {
        let mut nodes = Vec::with_capacity(node_count);
        if node_count > 0 {
            nodes.push(make_node(1, None, 0, node_count > 1));
            for i in 2..=node_count {
                nodes.push(make_node(i as u64, Some(1), 1, false));
            }
        }
        let selected = DevToolsSelectedDetail {
            key: 2,
            tag: "Button".to_owned(),
            label: "Save".to_owned(),
            semantic_id: Some("SaveButton".to_owned()),
            i18n_key: None,
            display_name: Some("Save".to_owned()),
            tree_path: "Root > SaveButton".to_owned(),
            source_loc: "crates/unbound-app/src/demo.rs:88:12".to_owned(),
            box_model: BoxModelMetrics::from_border_rect(
                Rect::new(120.0, 100.0, 180.0, 44.0),
                [8.0, 8.0, 8.0, 8.0],
                [2.0, 2.0, 2.0, 2.0],
                [6.0, 12.0, 6.0, 12.0],
            ),
            style_groups: vec![
                StylePropertyGroup {
                    title: "Layout".to_owned(),
                    properties: vec![StyleProperty {
                        name: "size".to_owned(),
                        value: "180 x 44".to_owned(),
                        swatch_rgba: None,
                    }],
                },
                StylePropertyGroup {
                    title: "Paint".to_owned(),
                    properties: vec![StyleProperty {
                        name: "fill".to_owned(),
                        value: "Token::PRIMARY (#2563EBFF)".to_owned(),
                        swatch_rgba: Some([37, 99, 235, 255]),
                    }],
                },
            ],
            a11y: Some(A11yNodeInfo {
                role: "Button".to_owned(),
                label: "Save".to_owned(),
                value: String::new(),
                description: "Save active document".to_owned(),
                bounds: Rect::new(120.0, 100.0, 180.0, 44.0),
                states: vec!["focused".to_owned()],
                actions: vec!["click".to_owned()],
                semantic_path: "Window > Toolbar > Save".to_owned(),
            }),
            primitive_count: 4,
        };
        DevToolsSnapshot {
            viewport: Vec2::new(1280.0, 720.0),
            nodes,
            selected: Some(selected),
            hovered_node_key: None,
            event_trace: vec![EventTraceEntry {
                event_kind: "PointerDown".to_owned(),
                target_key: 2,
                path: vec![2, 1],
                stopped_at: Some(2),
            }],
            violations: vec![ViolationEntry {
                node_key: 2,
                rule: "clip_overflow".to_owned(),
                message: "Child extends past parent clip rect".to_owned(),
                rect: Rect::new(120.0, 100.0, 180.0, 44.0),
            }],
            perf: PerfSummary {
                fps: 120.0,
                frame_ms: 4.2,
                layout_us: 320,
                node_count,
                primitive_count: 64,
            },
            total_nodes: node_count,
            total_primitives: 64,
        }
    }

    #[test]
    fn panel_hits_use_debug_layer_and_devtools_namespace_in_both_dock_modes() {
        let snapshot = make_rich_snapshot(12);
        for dock in [DevToolsDockSide::Right, DevToolsDockSide::Bottom] {
            let mut state = DevToolsState::new();
            state.open = true;
            state.dock = dock;
            state.selected_key = Some(2);

            let emitted = emit_devtools_panel(&snapshot, &state);
            let layout = compute_panel_layout(&state, snapshot.viewport);
            assert_eq!(emitted.layout, layout);
            assert!(layout.tree_rect.size.x > 0.0 && layout.tree_rect.size.y > 0.0);
            assert!(layout.detail_rect.size.x > 0.0 && layout.detail_rect.size.y > 0.0);

            let root_hit = emitted.output.hit.as_ref().expect("panel catch-all hit");
            assert_eq!(root_hit.layer, DEBUG_LAYER);
            assert!(is_devtools_key(root_hit.node));
            assert_eq!(
                decode_devtools_key(root_hit.node),
                Some(DevToolsHitTarget::Panel)
            );

            assert!(!emitted.output.sub_hits.is_empty());
            for hit in &emitted.output.sub_hits {
                assert_eq!(hit.layer, DEBUG_LAYER, "hit must stay on DEBUG_LAYER");
                assert!(
                    is_devtools_key(hit.node),
                    "hit node {:#x} must belong to DEVTOOLS_KEY_BASE",
                    hit.node
                );
            }

            // 全部面板图元深度均必须位于 DEVTOOLS_PANEL_Z_BASE..=DEVTOOLS_PANEL_Z_MAX。
            assert!(!emitted.output.primitives.is_empty());
            for prim in &emitted.output.primitives {
                let z = prim.depth_u16();
                assert!(
                    (DEVTOOLS_PANEL_Z_BASE..=DEVTOOLS_PANEL_Z_MAX).contains(&z),
                    "panel primitive depth {z} out of range"
                );
            }
        }
    }

    #[test]
    fn tree_virtualizes_large_node_list_and_ranges_stay_in_bounds() {
        let snapshot = make_rich_snapshot(200);
        let mut state = DevToolsState::new();
        state.open = true;
        state.sync_default_roots(&snapshot.nodes);
        state.selected_key = Some(2);

        let emitted = emit_devtools_panel(&snapshot, &state);
        let total_prims = emitted.output.primitives.len();
        assert!(emitted.tree_primitive_range.start <= emitted.tree_primitive_range.end);
        assert!(emitted.tree_primitive_range.end <= total_prims);
        assert!(emitted.detail_primitive_range.start <= emitted.detail_primitive_range.end);
        assert!(emitted.detail_primitive_range.end <= total_prims);
        assert!(emitted.tree_primitive_range.end <= emitted.detail_primitive_range.start);

        // 统计发射出的树行热区数，应远小于 200（仅渲染可视切片）。
        let tree_row_hits: Vec<_> = emitted
            .output
            .sub_hits
            .iter()
            .filter(|h| {
                matches!(
                    decode_devtools_key(h.node),
                    Some(DevToolsHitTarget::TreeRow(_))
                )
            })
            .collect();
        assert!(!tree_row_hits.is_empty());
        assert!(
            tree_row_hits.len() < 40,
            "expected virtualized slice, got {} tree row hits",
            tree_row_hits.len()
        );
        for hit in tree_row_hits {
            assert!(
                hit.clip.is_some(),
                "tree row hit must carry ClipRect for tree_rect"
            );
        }
        assert!(emitted.tree_content_height > emitted.layout.tree_rect.size.y);
    }

    #[test]
    fn all_four_tabs_emit_primitives_and_required_interactive_hits() {
        let snapshot = make_rich_snapshot(8);
        let mut state = DevToolsState::new();
        state.open = true;
        state.selected_key = Some(2);

        for tab in DevToolsTab::ALL {
            state.active_tab = tab;
            let emitted = emit_devtools_panel(&snapshot, &state);
            assert!(
                !emitted.detail_primitive_range.is_empty(),
                "tab {tab:?} should emit non-empty detail primitives"
            );
            assert!(emitted.detail_content_height > 0.0);

            if tab == DevToolsTab::StylesAndLayout {
                let has_copy = emitted.output.sub_hits.iter().any(|h| {
                    decode_devtools_key(h.node) == Some(DevToolsHitTarget::CopySourceButton)
                        && h.clip.is_some()
                });
                assert!(
                    has_copy,
                    "StylesAndLayout tab must emit clipped CopySourceButton hit"
                );
            }
            if tab == DevToolsTab::EventsAndHealth {
                let has_violation = emitted.output.sub_hits.iter().any(|h| {
                    decode_devtools_key(h.node) == Some(DevToolsHitTarget::ViolationRow(0))
                        && h.clip.is_some()
                });
                assert!(
                    has_violation,
                    "EventsAndHealth tab must emit clipped ViolationRow hit"
                );
            }
        }
    }

    #[test]
    fn highlight_overlay_depth_is_clamped_and_has_zero_hit_regions() {
        let snapshot = make_rich_snapshot(6);
        let mut state = DevToolsState::new();
        state.open = true;
        state.show_box_model = true;
        state.show_violations = true;

        let overlay = emit_devtools_highlight_overlay(&snapshot, &state);
        assert!(overlay.hit.is_none());
        assert!(overlay.sub_hits.is_empty());
        assert!(!overlay.primitives.is_empty());

        for prim in &overlay.primitives {
            let z = prim.depth_u16();
            assert!(
                (DEVTOOLS_HIGHLIGHT_Z_BASE..=DEVTOOLS_HIGHLIGHT_Z_MAX).contains(&z),
                "highlight primitive depth {z} out of range 65_000..=65_199"
            );
        }
    }

    #[test]
    fn panel_emits_selectable_spans_selection_highlight_and_clamped_context_menu() {
        use crate::devtools::{DevToolsSpanSection, DevToolsTextSelection};
        use unbound_input::CursorKind;

        let snapshot = make_rich_snapshot(6);
        let mut state = DevToolsState::new();
        state.open = true;
        state.selected_key = Some(2);
        state.sync_default_roots(&snapshot.nodes);

        // 1. 首次发射收集 Styles 页签、TreeRow、Breadcrumb 全部可选中跨度。
        let first = emit_devtools_panel(&snapshot, &state);
        assert!(!first.selectable_spans.is_empty());
        assert!(
            first
                .selectable_spans
                .iter()
                .any(|s| s.tab_section == DevToolsSpanSection::TreeRow)
        );
        assert!(
            first
                .selectable_spans
                .iter()
                .any(|s| s.tab_section == DevToolsSpanSection::StylesIdentity)
        );
        // 在 720px 右侧停靠高度下 StylesProperty 位于折线下方，向下滚动详情区后即可发射并选中。
        state
            .detail_scroll
            .set_offset_unclamped(Vec2::new(0.0, 220.0));
        let scrolled = emit_devtools_panel(&snapshot, &state);
        assert!(
            scrolled
                .selectable_spans
                .iter()
                .any(|s| s.tab_section == DevToolsSpanSection::StylesProperty)
        );
        state.detail_scroll.set_offset_unclamped(Vec2::ZERO);
        assert!(
            first
                .selectable_spans
                .iter()
                .any(|s| s.tab_section == DevToolsSpanSection::StylesSource)
        );
        assert!(
            first
                .selectable_spans
                .iter()
                .any(|s| s.tab_section == DevToolsSpanSection::StylesBoxModel)
        );
        assert!(
            first
                .selectable_spans
                .iter()
                .any(|s| s.tab_section == DevToolsSpanSection::Breadcrumb)
        );

        // 详情跨度热区必须携带 CursorKind::Text。
        let has_text_cursor_hit = first.output.sub_hits.iter().any(|h| {
            matches!(
                decode_devtools_key(h.node),
                Some(DevToolsHitTarget::SelectableSpan(_))
            ) && h.cursor == Some(CursorKind::Text)
        });
        assert!(has_text_cursor_hit);

        // 2. 选中首个 Identity 跨度并在视口右下角弹出右键菜单，验证选区高亮与菜单视口夹紧。
        let id_span = first
            .selectable_spans
            .iter()
            .find(|s| s.tab_section == DevToolsSpanSection::StylesIdentity && s.char_count() >= 4)
            .expect("identity selectable span");
        state.selectable_spans = first.selectable_spans.clone();
        state.text_selection = Some(DevToolsTextSelection {
            span_id: id_span.id,
            anchor: 0,
            focus: 4,
            dragging: false,
        });
        state.open_tree_context_menu(&snapshot, 1, Vec2::new(1275.0, 715.0));

        let second = emit_devtools_panel(&snapshot, &state);
        assert!(second.context_menu_rect.size.x >= 120.0);
        assert!(second.context_menu_rect.max().x <= snapshot.viewport.x);
        assert!(second.context_menu_rect.max().y <= snapshot.viewport.y);
        assert_eq!(
            second.context_menu_item_rects.len(),
            state.context_menu.items.len()
        );
        assert!(second.output.sub_hits.iter().any(|h| {
            decode_devtools_key(h.node) == Some(DevToolsHitTarget::ContextMenu)
                && h.layer == DEBUG_LAYER
        }));
        assert!(second.output.sub_hits.iter().any(|h| {
            decode_devtools_key(h.node) == Some(DevToolsHitTarget::ContextMenuItem(0))
                && h.layer == DEBUG_LAYER
        }));
    }
}
