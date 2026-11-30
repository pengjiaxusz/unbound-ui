//! 基准差分器容器标准插桩通用辅助模块。
//!
//! 统一转接并扩展 [`unbound_widgets::slot_fixture`]，供基准差分器与展台离屏渲染共用。
//! 同时承载 Windows Community Toolkit 8.x 社区控件的确定性 Parity 夹具配方
//! （与 `tools/winui-reference/Catalog.cs` 的文案、状态与几何尺寸严格对齐）。

use unbound_math::{Rect, Vec2};
use unbound_theme::Token;
use unbound_widgets::primitive;
use unbound_widgets::{
    emit_color_swatch, emit_data_grid, emit_headered_content, emit_image_cropper, emit_masonry,
    emit_radial_gauge, emit_range_selector, emit_skeleton, emit_split_pane, emit_table,
    emit_tag_input, layout_tags, AlignX, AlignY, ColorSwatchDesc, ColumnSpec, ControlState,
    DataGridDesc, HeaderedContentDesc, ImageCropperDesc, MasonryDesc, MasonryItem, RadialGaugeDesc,
    RangeSelectorDesc, SkeletonDesc, SkeletonState, SplitPaneDesc, SplitPaneState, SplitPaneTokens,
    TableDesc, TableRow, TableState, TagInputDesc, TagInputState, TextCtx, WidgetOutput, WrapDesc,
    SWATCH_GAP, SWATCH_SIZE,
};

pub use unbound_widgets::slot_fixture::*;

/// 社区控件 Parity 夹具渲染结果。
pub struct CommunityFixtureOutput {
    /// 控件图元与字形载荷。
    pub output: WidgetOutput,
    /// 夹具计算出的固有尺寸。
    pub total_size: Vec2,
}

/// 构造 `WrapPanel`（对应 `WrapDesc`）确定性 Parity 夹具。
///
/// 对齐 `Catalog.cs`：宽 240px、水平/垂直间距 8px、4 枚 72×28 卡片项（`Alpha`、`Beta`、`Gamma`、`Delta`）。
#[must_use]
pub fn emit_wct_wrap_panel_fixture(
    rect: Rect,
    control: ControlState,
    text_ctx: &mut TextCtx<'_>,
    z: u16,
) -> CommunityFixtureOutput {
    let labels = ["Alpha", "Beta", "Gamma", "Delta"];
    let sizes = [Vec2::new(72.0, 28.0); 4];
    let width = if rect.width() > 0.0 {
        rect.width()
    } else {
        240.0
    };
    let probe = WrapDesc::new(Rect::new(rect.origin.x, rect.origin.y, width, 1.0), 28.0)
        .with_gaps(8.0, 8.0);
    let intrinsic_h = probe.content_height(&sizes).max(28.0);
    let height = if rect.height() > 0.0 {
        rect.height()
    } else {
        intrinsic_h
    };
    let desc = WrapDesc::new(Rect::new(rect.origin.x, rect.origin.y, width, height), 28.0)
        .with_gaps(8.0, 8.0);
    let item_rects = desc.layout(&sizes);

    let disabled = control.disabled;
    let fill = if disabled {
        Token::CONTROL_DISABLED_BG
    } else {
        Token::CARD_BG
    };
    let border = if disabled {
        Token::CONTROL_DISABLED_BORDER
    } else {
        Token::CARD_BORDER
    };
    let ink = if disabled {
        Token::TEXT_DISABLED
    } else {
        Token::TEXT_PRIMARY
    };

    let mut out = WidgetOutput::default();
    for (item_rect, label) in item_rects.into_iter().zip(labels) {
        out.primitives.push(primitive::outlined(
            item_rect, 4.0, fill, border, 1.0, 0.0, z,
        ));
        let quads =
            text_ctx.shape_line(label, item_rect, 13.0, 400, AlignX::Center, AlignY::Middle);
        primitive::glyphs(&quads, ink, z + 1, &mut out.primitives, &mut out.payloads);
    }

    if control.focused && !disabled {
        out.primitives.push(primitive::focus_ring(
            Rect::new(rect.origin.x, rect.origin.y, width, height),
            4.0,
            Token::FOCUS_RING,
            2.0,
            z + 2,
            true,
        ));
    }

    CommunityFixtureOutput {
        output: out,
        total_size: Vec2::new(width, intrinsic_h),
    }
}

/// 构造 `StaggeredPanel`（对应 `MasonryDesc` / `emit_masonry`）确定性 Parity 夹具。
///
/// 对齐 `Catalog.cs`：240×140 容器、2 列、间距 8px、4 块确定性高度图块（48 / 32 / 40 / 52）。
#[must_use]
pub fn emit_wct_staggered_panel_fixture(
    node: u64,
    rect: Rect,
    control: ControlState,
    z: u16,
) -> CommunityFixtureOutput {
    let width = if rect.width() > 0.0 {
        rect.width()
    } else {
        240.0
    };
    let height = if rect.height() > 0.0 {
        rect.height()
    } else {
        140.0
    };
    let panel_rect = Rect::new(rect.origin.x, rect.origin.y, width, height);
    let mut desc = MasonryDesc::new(
        panel_rect,
        2,
        vec![
            MasonryItem { height: 48.0 },
            MasonryItem { height: 32.0 },
            MasonryItem { height: 40.0 },
            MasonryItem { height: 52.0 },
        ],
    );
    desc.gap = 8.0;
    desc.z = z;
    let out = emit_masonry(node, &desc, control);
    CommunityFixtureOutput {
        output: out,
        total_size: Vec2::new(width, height),
    }
}

/// 构造 `TokenizingTextBox`（对应 `TagInputDesc` / `emit_tag_input`）确定性 Parity 夹具。
///
/// 对齐 `Catalog.cs`：宽 260px、高 40px、占位文案 `Add tag`、预置令牌 `Rust` 与 `WinUI`。
#[must_use]
pub fn emit_wct_tokenizing_text_box_fixture(
    node: u64,
    rect: Rect,
    control: ControlState,
    text_ctx: &mut TextCtx<'_>,
    z: u16,
) -> CommunityFixtureOutput {
    let width = if rect.width() > 0.0 {
        rect.width()
    } else {
        260.0
    };
    let height = if rect.height() > 0.0 {
        rect.height()
    } else {
        40.0
    };
    let box_rect = Rect::new(rect.origin.x, rect.origin.y, width, height);
    let mut desc = TagInputDesc::new(box_rect);
    desc.label = "TokenizingTextBox".to_owned();
    desc.placeholder = "Add tag".to_owned();
    desc.disabled = control.disabled;
    desc.z = z;

    let state = TagInputState::with_tags(["Rust".to_owned(), "WinUI".to_owned()]);
    let measured: Vec<(String, f32)> = state
        .tags()
        .iter()
        .map(|tag| (tag.clone(), text_ctx.measure_line(tag, 13.0, 400).x))
        .collect();
    let layout = layout_tags(&desc, &state, |tag| {
        measured
            .iter()
            .find(|(name, _)| name == tag)
            .map_or(32.0, |(_, w)| *w)
    });

    let mut glyphs = Vec::new();
    for (tag, chip_rect) in state.tags().iter().zip(&layout.chips) {
        let label_rect = Rect::new(
            chip_rect.origin.x + 8.0,
            chip_rect.origin.y,
            (chip_rect.width() - 22.0).max(1.0),
            chip_rect.height(),
        );
        glyphs.extend(text_ctx.shape_line(
            tag,
            label_rect,
            13.0,
            400,
            AlignX::Left,
            AlignY::Middle,
        ));
    }

    let out = emit_tag_input(node, &desc, &state, control, &layout, &mut glyphs);
    CommunityFixtureOutput {
        output: out,
        total_size: Vec2::new(width, height),
    }
}

/// 构造 `RangeSelector`（对应 `RangeSelectorDesc` / `emit_range_selector`）确定性 Parity 夹具。
///
/// 对齐 `Catalog.cs`：宽 200px、高 32px，取值 `[0, 100]`，激活区间 `[25, 75]`。
#[must_use]
pub fn emit_wct_range_selector_fixture(
    node: u64,
    rect: Rect,
    control: ControlState,
    z: u16,
) -> CommunityFixtureOutput {
    let width = if rect.width() > 0.0 {
        rect.width()
    } else {
        200.0
    };
    let height = if rect.height() > 0.0 {
        rect.height()
    } else {
        32.0
    };
    let range_rect = Rect::new(rect.origin.x, rect.origin.y, width, height);
    let mut desc = RangeSelectorDesc::new(range_rect, 0.0, 100.0)
        .with_range(25.0, 75.0)
        .label("RangeSelector")
        .disabled(control.disabled);
    desc.z = z;
    let out = emit_range_selector(node, &desc, control, &mut []);
    CommunityFixtureOutput {
        output: out,
        total_size: Vec2::new(width, height),
    }
}

/// 构造 `RadialGauge`（对应 `RadialGaugeDesc` / `emit_radial_gauge`）确定性 Parity 夹具。
///
/// 对齐 `Catalog.cs`：160×160 表盘、取值 `65`（0..100）、单位 `%`。
#[must_use]
pub fn emit_wct_radial_gauge_fixture(
    node: u64,
    rect: Rect,
    control: ControlState,
    text_ctx: &mut TextCtx<'_>,
    z: u16,
) -> CommunityFixtureOutput {
    let width = if rect.width() > 0.0 {
        rect.width()
    } else {
        160.0
    };
    let height = if rect.height() > 0.0 {
        rect.height()
    } else {
        160.0
    };
    let gauge_rect = Rect::new(rect.origin.x, rect.origin.y, width, height);
    let mut desc = RadialGaugeDesc::new(gauge_rect)
        .value_norm(0.65)
        .disabled(control.disabled);
    desc.label = "RadialGauge".to_owned();
    desc.z = z;

    let label_rect = Rect::new(
        gauge_rect.origin.x,
        gauge_rect.origin.y + height * 0.62,
        width,
        height * 0.28,
    );
    let mut label_glyphs =
        text_ctx.shape_line("65%", label_rect, 16.0, 600, AlignX::Center, AlignY::Middle);
    let out = emit_radial_gauge(node, &desc, control, &mut label_glyphs);
    CommunityFixtureOutput {
        output: out,
        total_size: Vec2::new(width, height),
    }
}

/// 构造 `HeaderedContentControl`（对应 `HeaderedContentDesc` / `emit_headered_content`）确定性 Parity 夹具。
///
/// 对齐 `Catalog.cs`：220×100 容器、标题 `Header`、正文 `Content`。
#[must_use]
pub fn emit_wct_headered_content_fixture(
    node: u64,
    rect: Rect,
    control: ControlState,
    text_ctx: &mut TextCtx<'_>,
    z: u16,
) -> CommunityFixtureOutput {
    let width = if rect.width() > 0.0 {
        rect.width()
    } else {
        220.0
    };
    let height = if rect.height() > 0.0 {
        rect.height()
    } else {
        100.0
    };
    let hcc_rect = Rect::new(rect.origin.x, rect.origin.y, width, height);
    let mut desc = HeaderedContentDesc::new(hcc_rect, "Header").disabled(control.disabled);
    desc.z = z;

    let header_rect = desc.header_rect();
    let header_label_rect = Rect::new(
        header_rect.origin.x + 12.0,
        header_rect.origin.y,
        (header_rect.width() - 24.0).max(1.0),
        header_rect.height(),
    );
    let mut header_glyphs = text_ctx.shape_line(
        "Header",
        header_label_rect,
        14.0,
        600,
        AlignX::Left,
        AlignY::Middle,
    );
    let mut out = emit_headered_content(node, &desc, control, &mut header_glyphs);

    let content_rect = desc.content_rect();
    let content_label_rect = Rect::new(
        content_rect.origin.x + 12.0,
        content_rect.origin.y,
        (content_rect.width() - 24.0).max(1.0),
        content_rect.height(),
    );
    let content_quads = text_ctx.shape_line(
        "Content",
        content_label_rect,
        14.0,
        400,
        AlignX::Left,
        AlignY::Middle,
    );
    let content_ink = if control.disabled {
        Token::TEXT_DISABLED
    } else {
        Token::TEXT_PRIMARY
    };
    primitive::glyphs(
        &content_quads,
        content_ink,
        z + 5,
        &mut out.primitives,
        &mut out.payloads,
    );

    CommunityFixtureOutput {
        output: out,
        total_size: Vec2::new(width, height),
    }
}

/// 构造 `GridSplitter`（对应 `SplitPaneDesc` / `emit_split_pane`）确定性 Parity 夹具。
///
/// 对齐 `Catalog.cs`：240×120 水平分栏，居中 12px 分隔条，左右面板标签分别为 `Left` 与 `Right`。
#[must_use]
pub fn emit_wct_grid_splitter_fixture(
    node: u64,
    rect: Rect,
    control: ControlState,
    text_ctx: &mut TextCtx<'_>,
    z: u16,
) -> CommunityFixtureOutput {
    let width = if rect.width() > 0.0 {
        rect.width()
    } else {
        240.0
    };
    let height = if rect.height() > 0.0 {
        rect.height()
    } else {
        120.0
    };
    let split_rect = Rect::new(rect.origin.x, rect.origin.y, width, height);
    let mut desc = SplitPaneDesc::horizontal(split_rect).with_handle(12.0);
    desc.z = z + 2;
    let state = SplitPaneState::new(0.5);
    let layout = state.layout(&desc);

    let mut out = emit_split_pane(node, &desc, &state, control, SplitPaneTokens::standard());

    let disabled = control.disabled;
    let pane_fill = if disabled {
        Token::CONTROL_DISABLED_BG
    } else {
        Token::CARD_BG
    };
    let pane_border = if disabled {
        Token::CONTROL_DISABLED_BORDER
    } else {
        Token::CARD_BORDER
    };
    let pane_ink = if disabled {
        Token::TEXT_DISABLED
    } else {
        Token::TEXT_PRIMARY
    };

    for (pane_rect, label) in [(layout.first, "Left"), (layout.second, "Right")] {
        out.primitives.push(primitive::outlined(
            pane_rect,
            4.0,
            pane_fill,
            pane_border,
            1.0,
            0.0,
            z,
        ));
        let quads =
            text_ctx.shape_line(label, pane_rect, 14.0, 400, AlignX::Center, AlignY::Middle);
        primitive::glyphs(
            &quads,
            pane_ink,
            z + 1,
            &mut out.primitives,
            &mut out.payloads,
        );
    }

    CommunityFixtureOutput {
        output: out,
        total_size: Vec2::new(width, height),
    }
}

/// 构造 `Shimmer`（对应 `SkeletonDesc` / `emit_skeleton`）确定性 Parity 夹具。
///
/// 对齐 `Catalog.cs`：220×32 静态圆角（4px）骨架占位块。
#[must_use]
pub fn emit_wct_shimmer_fixture(
    rect: Rect,
    control: ControlState,
    z: u16,
) -> CommunityFixtureOutput {
    let width = if rect.width() > 0.0 {
        rect.width()
    } else {
        220.0
    };
    let height = if rect.height() > 0.0 {
        rect.height()
    } else {
        32.0
    };
    let skel_rect = Rect::new(rect.origin.x, rect.origin.y, width, height);
    let mut desc = SkeletonDesc::new(skel_rect).with_radius(4.0);
    desc.z = z;
    let state = SkeletonState::new();
    let mut out = emit_skeleton(&desc, &state);
    if control.focused && !control.disabled {
        out.primitives.push(primitive::focus_ring(
            skel_rect,
            4.0,
            Token::FOCUS_RING,
            2.0,
            z + 2,
            true,
        ));
    }
    CommunityFixtureOutput {
        output: out,
        total_size: Vec2::new(width, height),
    }
}

/// 构造 `ColorPalette`（对应 WCT `ColorPicker` 调色板模式 / `ColorSwatchDesc`）确定性 Parity 夹具。
///
/// 对齐 `Catalog.cs`：5 列 × 2 行共 10 枚品牌色块，首项（索引 0）处于选中态。
#[must_use]
pub fn emit_wct_color_palette_fixture(
    node: u64,
    rect: Rect,
    control: ControlState,
    z: u16,
) -> CommunityFixtureOutput {
    const COLS: usize = 5;
    const ROWS: usize = 2;
    let intrinsic_w = COLS as f32 * SWATCH_SIZE + (COLS - 1) as f32 * SWATCH_GAP;
    let intrinsic_h = ROWS as f32 * SWATCH_SIZE + (ROWS - 1) as f32 * SWATCH_GAP;
    let width = if rect.width() > 0.0 {
        rect.width()
    } else {
        intrinsic_w
    };
    let height = if rect.height() > 0.0 {
        rect.height()
    } else {
        intrinsic_h
    };
    let cell_w = ((width - (COLS - 1) as f32 * SWATCH_GAP) / COLS as f32).max(16.0);
    let cell_h = ((height - (ROWS - 1) as f32 * SWATCH_GAP) / ROWS as f32).max(16.0);
    let cell = cell_w.min(cell_h);

    let mut out = WidgetOutput::default();
    for idx in 0..(COLS * ROWS) {
        let col = idx % COLS;
        let row = idx / COLS;
        let x = rect.origin.x + col as f32 * (cell + SWATCH_GAP);
        let y = rect.origin.y + row as f32 * (cell + SWATCH_GAP);
        let swatch_rect = Rect::new(x, y, cell, cell);
        let mut desc = ColorSwatchDesc::new(
            swatch_rect,
            Token::accent_swatch(idx),
            format!("Swatch {idx}"),
        )
        .selected(idx == 0);
        desc.z = z;
        let swatch_control = ControlState {
            focused: control.focused && idx == 0,
            ..control
        };
        let swatch_out = emit_color_swatch(node + idx as u64, &desc, swatch_control);
        out.primitives.extend(swatch_out.primitives);
    }

    CommunityFixtureOutput {
        output: out,
        total_size: Vec2::new(intrinsic_w, intrinsic_h),
    }
}

/// 社区复合数据表共享的确定性列名与行数据（与 `Catalog.cs` 的 `CreateTableViewReference` 严格一致）。
const PARITY_TABLE_HEADERS: [&str; 3] = ["Name", "Role", "Status"];
const PARITY_TABLE_ROWS: [[&str; 3]; 3] = [
    ["Alice", "Designer", "Active"],
    ["Bob", "Engineer", "Review"],
    ["Carol", "Manager", "Ready"],
];

/// 构造 `ImageCropper`（对应 `ImageCropperDesc` / `emit_image_cropper`）确定性 Parity 夹具。
///
/// 对齐 `Catalog.cs`：280×180 矩形裁剪区域与 8 枚角/边手柄。
#[must_use]
pub fn emit_wct_image_cropper_fixture(
    node: u64,
    rect: Rect,
    control: ControlState,
    z: u16,
) -> CommunityFixtureOutput {
    let width = if rect.width() > 0.0 {
        rect.width()
    } else {
        280.0
    };
    let height = if rect.height() > 0.0 {
        rect.height()
    } else {
        180.0
    };
    let cropper_rect = Rect::new(rect.origin.x, rect.origin.y, width, height);
    let mut desc = ImageCropperDesc::new(cropper_rect).disabled(control.disabled);
    desc.label = "ImageCropper".to_owned();
    desc.z = z;
    let out = emit_image_cropper(node, &desc, control, &mut []);
    CommunityFixtureOutput {
        output: out,
        total_size: Vec2::new(width, height),
    }
}

/// 构造 `TableView`（对应 `TableDesc` / `emit_table`）确定性 Parity 夹具。
///
/// 对齐 `Catalog.cs`：360×140 容器、32px 表头与行高、3 列（`Name` / `Role` / `Status`）× 3 行、首行选中。
#[must_use]
pub fn emit_community_table_view_fixture(
    node: u64,
    rect: Rect,
    control: ControlState,
    text_ctx: &mut TextCtx<'_>,
    z: u16,
) -> CommunityFixtureOutput {
    let width = if rect.width() > 0.0 {
        rect.width()
    } else {
        360.0
    };
    let height = if rect.height() > 0.0 {
        rect.height()
    } else {
        140.0
    };
    let table_rect = Rect::new(rect.origin.x, rect.origin.y, width, height);
    let col_w = (width / PARITY_TABLE_HEADERS.len() as f32).max(48.0);
    let columns: Vec<ColumnSpec> = PARITY_TABLE_HEADERS
        .iter()
        .map(|title| ColumnSpec::new(*title, col_w))
        .collect();
    let mut desc = TableDesc::new(table_rect, columns).with_label("TableView");
    desc.striped = false;
    desc.z = z;

    let mut state = TableState::new();
    state.set_row_count(PARITY_TABLE_ROWS.len());
    state.select_row(0);

    let mut header_glyphs = Vec::new();
    for (col_idx, title) in PARITY_TABLE_HEADERS.iter().enumerate() {
        if let Some(col_rect) = desc.column_rect(col_idx) {
            let label_rect = Rect::new(
                col_rect.origin.x + 12.0,
                col_rect.origin.y,
                (col_rect.width() - 24.0).max(1.0),
                col_rect.height(),
            );
            header_glyphs.extend(text_ctx.shape_line(
                title,
                label_rect,
                13.0,
                600,
                AlignX::Left,
                AlignY::Middle,
            ));
        }
    }

    let mut row_glyph_storage: Vec<Vec<unbound_text::GlyphQuad>> =
        Vec::with_capacity(PARITY_TABLE_ROWS.len());
    for (row_idx, cells) in PARITY_TABLE_ROWS.iter().enumerate() {
        let row_rect = desc.row_rect(row_idx, 0.0);
        let mut glyphs = Vec::new();
        for (col_idx, text) in cells.iter().enumerate() {
            let cell_x = desc.rect.origin.x + desc.column_x(col_idx);
            let cell_w = desc.columns[col_idx].width;
            let cell_rect = Rect::new(
                cell_x + 12.0,
                row_rect.origin.y,
                (cell_w - 24.0).max(1.0),
                row_rect.height(),
            );
            glyphs.extend(text_ctx.shape_line(
                text,
                cell_rect,
                13.0,
                400,
                AlignX::Left,
                AlignY::Middle,
            ));
        }
        row_glyph_storage.push(glyphs);
    }

    let rows: Vec<TableRow<'_>> = row_glyph_storage
        .iter()
        .enumerate()
        .map(|(index, glyphs)| TableRow { index, glyphs })
        .collect();

    let out = emit_table(node, &desc, &state, &rows, &header_glyphs, control);
    CommunityFixtureOutput {
        output: out,
        total_size: Vec2::new(width, height),
    }
}

/// 构造 `DataGrid`（对应 `DataGridDesc` / `emit_data_grid`）确定性 Parity 夹具。
///
/// 对齐 `Catalog.cs`：360×140 容器、表头行 + 3 行 × 3 列固定单元格矩阵，首个数据单元格 `(1, 0)` 激活。
#[must_use]
pub fn emit_community_data_grid_fixture(
    node: u64,
    rect: Rect,
    control: ControlState,
    text_ctx: &mut TextCtx<'_>,
    z: u16,
) -> CommunityFixtureOutput {
    let width = if rect.width() > 0.0 {
        rect.width()
    } else {
        360.0
    };
    let height = if rect.height() > 0.0 {
        rect.height()
    } else {
        140.0
    };
    let grid_rect = Rect::new(rect.origin.x, rect.origin.y, width, height);
    let col_w = (width / PARITY_TABLE_HEADERS.len() as f32).max(48.0);
    let columns: Vec<ColumnSpec> = PARITY_TABLE_HEADERS
        .iter()
        .map(|title| ColumnSpec::new(*title, col_w))
        .collect();

    let mut cells: Vec<Vec<String>> = Vec::with_capacity(1 + PARITY_TABLE_ROWS.len());
    cells.push(
        PARITY_TABLE_HEADERS
            .iter()
            .map(|h| (*h).to_owned())
            .collect(),
    );
    for row in &PARITY_TABLE_ROWS {
        cells.push(row.iter().map(|cell| (*cell).to_owned()).collect());
    }

    let mut desc = DataGridDesc::new(grid_rect, (1, 0), false)
        .with_columns(columns)
        .with_cells(cells);
    desc.label = "DataGrid".to_owned();
    desc.z = z;

    let mut label_glyphs = Vec::new();
    for (r, row) in desc.cells.iter().enumerate() {
        let weight = if r == 0 { 600 } else { 400 };
        for (c, text) in row.iter().enumerate() {
            let cell_rect = desc.cell_rect(r, c);
            let text_rect = Rect::new(
                cell_rect.origin.x + 8.0,
                cell_rect.origin.y,
                (cell_rect.width() - 16.0).max(1.0),
                cell_rect.height(),
            );
            label_glyphs.extend(text_ctx.shape_line(
                text,
                text_rect,
                13.0,
                weight,
                AlignX::Left,
                AlignY::Middle,
            ));
        }
    }

    let out = emit_data_grid(node, &desc, control, &label_glyphs);
    CommunityFixtureOutput {
        output: out,
        total_size: Vec2::new(width, height),
    }
}
