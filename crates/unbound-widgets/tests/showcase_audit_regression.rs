//! Showcase 全面诊断与核心控件修复的回归契约测试。
//!
//! 覆盖：
//! 1. `TagInput` 标签芯片关闭按钮右侧留白对称性（`TAG_CLOSE_RIGHT_INSET`）。
//! 2. `OverlaySurface::append_child_primitives` 的载荷偏移与裁剪节点重定位。
//! 3. `SearchBox` 下拉列表多行富文本载荷索引不重叠、不越界，且列表行受 `list_viewport` 裁剪不覆盖底部栏。
//! 4. `CalendarDatePicker` 展开态通过 `UiWidget::emit_laid_out` 渲染真实日历视图并支持点击归约。

use std::collections::HashSet;

use unbound_gpu::data::{GpuPayload, PrimType};
use unbound_gpu::{GpuClipNode, CLIP_NONE};
use unbound_input::PointerButton;
use unbound_math::{Rect, Vec2};
use unbound_text::{AtlasCache, GlyphQuad, TextEngine};
use unbound_theme::Token;
use unbound_widgets::calendar_date_picker::{
    CalendarDatePickerDesc, CalendarDatePickerState,
};
use unbound_widgets::date_picker::NaiveDate;
use unbound_widgets::rich_text_line::ColoredGlyphQuad;
use unbound_widgets::search_box::{
    emit_search_box, SearchBoxDesc, SearchBoxMode, SearchBoxState, SearchBoxVisual, SearchItem,
};
use unbound_widgets::tag_input::{
    layout_tags, TagInputDesc, TagInputState, TAG_CLOSE, TAG_CLOSE_RIGHT_INSET,
};
use unbound_widgets::{
    ControlState, OverlaySurface, ShellIcon, TextCtx, UiWidget, WidgetInputEvent, WidgetOutput,
};

#[test]
fn tag_input_close_button_preserves_right_inset() {
    let desc = TagInputDesc::new(Rect::new(0.0, 0.0, 420.0, 40.0));
    let mut state = TagInputState::new();
    for tag in ["rust", "vulkan", "wgpu", "fluent"] {
        assert!(state.insert_tag(tag, &desc));
    }

    let layout = layout_tags(&desc, &state, |s| s.chars().count() as f32 * 7.5);
    assert_eq!(layout.chips.len(), 4);
    assert_eq!(layout.close.len(), 4);

    for (chip, close) in layout.chips.iter().zip(layout.close.iter()) {
        assert!(
            close.origin.x >= chip.origin.x,
            "关闭按钮左边界不得超出芯片左边界"
        );
        assert!(
            close.max().x <= chip.max().x,
            "关闭按钮右边界不得超出芯片右边界"
        );
        let right_margin = chip.max().x - close.max().x;
        assert!(
            (right_margin - TAG_CLOSE_RIGHT_INSET).abs() < 1e-3,
            "关闭按钮右侧留白应等于 TAG_CLOSE_RIGHT_INSET ({TAG_CLOSE_RIGHT_INSET})，实际为 {right_margin}"
        );
        assert!(
            (close.width() - TAG_CLOSE).abs() < 1e-3,
            "关闭按钮宽度应保持 TAG_CLOSE ({TAG_CLOSE})"
        );
    }
}

#[test]
fn overlay_append_child_primitives_relocates_payload_and_clip_indices() {
    let mut overlay = OverlaySurface::popover(1, Rect::new(0.0, 0.0, 300.0, 200.0));
    // 预置 2 个载荷与 1 个裁剪节点，模拟已绘制图标/视口后的状态。
    overlay.payloads.push(GpuPayload::default());
    overlay.payloads.push(GpuPayload::default());
    overlay
        .clips
        .push(GpuClipNode::rect(Rect::new(0.0, 0.0, 300.0, 200.0)));

    let mut child = WidgetOutput::default();
    let mut glyph_prim = unbound_widgets::primitive::surface(
        Rect::new(10.0, 10.0, 12.0, 12.0),
        0.0,
        Token::TEXT_PRIMARY,
        1,
    );
    glyph_prim.prim_type = PrimType::Glyph as u32;
    glyph_prim.extra_payload_idx = 0;
    glyph_prim.clip_idx = 0;
    child.primitives.push(glyph_prim);
    child.payloads.push(GpuPayload::default());
    child
        .clips
        .push(GpuClipNode::rect(Rect::new(4.0, 4.0, 100.0, 20.0)));

    overlay.append_child_primitives(child);

    assert_eq!(overlay.payloads.len(), 3);
    assert_eq!(overlay.clips.len(), 2);
    let appended = overlay.primitives.last().expect("child primitive appended");
    assert_eq!(
        appended.extra_payload_idx, 2,
        "子图元载荷索引应偏移 +2，避免覆盖父浮层既有载荷"
    );
    assert_eq!(
        appended.clip_idx, 1,
        "子图元局部裁剪索引应偏移 +1，避免误用父浮层 0 号裁剪节点"
    );
}

#[test]
fn search_box_dropdown_relocates_row_glyph_payloads_and_clips_rows() {
    let items = vec![
        SearchItem::new("item-0", "Schema Form").with_leading_icon(ShellIcon::Search),
        SearchItem::new("item-1", "Address Bar").with_leading_icon(ShellIcon::Folder),
        SearchItem::new("item-2", "Calendar Date Picker").with_leading_icon(ShellIcon::Calendar),
    ];
    let desc = SearchBoxDesc::new(Rect::new(20.0, 16.0, 320.0, 32.0))
        .with_mode(SearchBoxMode::DropdownSuggest)
        .with_items(items);
    let mut state = SearchBoxState::default();
    state.popup_open = true;

    let make_row_glyphs = |row_idx: usize| -> Vec<ColoredGlyphQuad> {
        (0..3)
            .map(|c| ColoredGlyphQuad {
                quad: GlyphQuad {
                    rect: Rect::new(40.0 + c as f32 * 8.0, 60.0 + row_idx as f32 * 32.0, 7.0, 14.0),
                    uv_min: Vec2::new(0.0, 0.0),
                    uv_max: Vec2::new(0.1, 0.1),
                    atlas_layer: 0,
                    is_color: false,
                },
                color: Token::TEXT_PRIMARY,
            })
            .collect()
    };
    let row_colored_glyphs = vec![make_row_glyphs(0), make_row_glyphs(1), make_row_glyphs(2)];
    let row_decorations = vec![Vec::new(), Vec::new(), Vec::new()];

    let visual = SearchBoxVisual {
        row_colored_glyphs: &row_colored_glyphs,
        row_decorations: &row_decorations,
        ..SearchBoxVisual::default()
    };

    let output = emit_search_box(
        100,
        &desc,
        &mut state,
        ControlState::default(),
        Rect::new(0.0, 0.0, 1280.0, 720.0),
        &visual,
    );

    assert_eq!(output.overlays.len(), 1, "展开态搜索框应输出 1 个下拉浮层");
    let overlay = &output.overlays[0];
    assert!(
        !overlay.clips.is_empty(),
        "下拉浮层应包含独立的列表视口裁剪节点"
    );

    let mut seen_glyph_payloads = HashSet::new();
    let mut glyph_count = 0usize;
    for prim in &overlay.primitives {
        if prim.prim_type == PrimType::Glyph as u32 {
            glyph_count += 1;
            assert!(
                (prim.extra_payload_idx as usize) < overlay.payloads.len(),
                "字形载荷索引 {} 不得越界 (len={})",
                prim.extra_payload_idx,
                overlay.payloads.len()
            );
            assert!(
                seen_glyph_payloads.insert(prim.extra_payload_idx),
                "不同行字形载荷索引 {} 不得发生碰撞复用",
                prim.extra_payload_idx
            );
            assert_ne!(
                prim.clip_idx, CLIP_NONE,
                "列表行字形图元必须绑定视口裁剪节点，避免溢出覆盖 Footer"
            );
        }
    }
    assert_eq!(glyph_count, 9, "3 行 × 3 字形应全部发出且载荷索引唯一");
}

#[test]
fn calendar_date_picker_open_flyout_renders_calendar_and_reduces_clicks() {
    let trigger = Rect::new(40.0, 40.0, 240.0, 32.0);
    let desc = CalendarDatePickerDesc::new(trigger);
    let today = NaiveDate::new(2026, 11, 24).expect("valid date");
    let closed_state = CalendarDatePickerState::with_date(today);
    let mut open_state = CalendarDatePickerState::with_date(today);
    open_state.open = true;

    let mut engine = TextEngine::new();
    let mut cache = AtlasCache::new(512, 512);
    let mut text_ctx = TextCtx {
        engine: &mut engine,
        cache: &mut cache,
        atlas_clock: 1,
        raster_scale: 1.0,
    };

    let closed_out = desc.emit_laid_out(1, trigger, ControlState::default(), &closed_state, &mut text_ctx);
    let open_out = desc.emit_laid_out(1, trigger, ControlState::default(), &open_state, &mut text_ctx);

    assert!(
        open_out.primitives.len() > closed_out.primitives.len() + 20,
        "展开态 CalendarDatePicker 必须渲染完整日历视图而非空白浮层壳 (closed={}, open={})",
        closed_out.primitives.len(),
        open_out.primitives.len()
    );

    // 验证点击触发器可正常切换展开态。
    let mut interactive = CalendarDatePickerState::with_date(today);
    assert!(!interactive.open);
    let toggled = desc.reduce(
        &mut interactive,
        trigger,
        &WidgetInputEvent::PointerDown {
            pos: trigger.center(),
            button: PointerButton::Left,
        },
    );
    assert!(toggled);
    assert!(interactive.open, "点击触发器后应展开日历浮层");
}
