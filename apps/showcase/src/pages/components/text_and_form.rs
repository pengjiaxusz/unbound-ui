//! `text_and_form` 分类组件的真实交互示例、专属旋钮与 API 代码片段。
//! lang-allow: bilingual showcase labels and widget API snippets

use unbound_math::{Rect, Vec2};
use unbound_text::{TextSpan, TextStyle};
use unbound_theme::Token;
use unbound_widgets::autocomplete::{emit_autocomplete_with_suggestions, AutoCompleteDesc};
use unbound_widgets::cascader::{emit_cascader, CascaderDesc, CascaderOption};
use unbound_widgets::descriptions::{
    emit_descriptions_with_glyphs, DescriptionsDesc, DescriptionsState, DESCRIPTION_ROW_HEIGHT,
};
use unbound_widgets::expression_number_box::{
    emit_expression_number_box_with_shaper, ExpressionNumberBoxDesc,
};
use unbound_widgets::file_drop::{emit_file_drop, FileDropDesc, FileDropState};
use unbound_widgets::form::{
    emit_form_label, emit_form_message, emit_form_root, layout_form, FormDesc, FormField,
    FormFieldDesc, FormLayout,
};
use unbound_widgets::headered_text_block::{
    emit_headered_text_block_with_shaper, HeaderedTextBlockDesc,
};
use unbound_widgets::hotkey_input::{emit_hotkey_input_with_text_ctx, HotkeyInputDesc};
use unbound_widgets::markdown_text_block::{
    emit_markdown_text_block, MarkdownBlock, MarkdownTextBlockDesc, MarkdownTextBlockState,
};
use unbound_widgets::number_input::{emit_number_input, NumberInputDesc, NumberInputState};
use unbound_widgets::password_box::{emit_password_box, PasswordBoxDesc, PasswordBoxState};
use unbound_widgets::pin_input::{emit_pin_input, PinInputDesc};
use unbound_widgets::primitive::{glyphs as push_glyphs, outlined, surface};
use unbound_widgets::property_grid::{
    emit_property_grid, PropertyDesc, PropertyGridDesc, PropertyGridState, PropertySection,
    PropertyValue,
};
use unbound_widgets::query_builder::{
    emit_query_builder, QueryBuilderDesc, QueryCombinator, QueryRule,
};
use unbound_widgets::rich_edit_box::{emit_rich_edit_box, RichEditBoxDesc};
use unbound_widgets::rich_suggest_box::{emit_rich_suggest_box_with_shaper, RichSuggestBoxDesc};
use unbound_widgets::rich_text::{emit_rich_text, parse_markdown, BlockKind, RichTextDesc};
use unbound_widgets::rich_text_block_overflow::{
    emit_rich_text_block_overflow_with_shaper, RichTextBlockOverflowDesc,
};
use unbound_widgets::rich_text_line::{
    emit_rich_text_line, ColoredGlyphQuad, RichTextLineDesc, SpanDecoration,
};
use unbound_widgets::schema_form::{
    emit_schema_form, SchemaFieldKind, SchemaFieldSpec, SchemaFormDesc, SchemaFormState,
    SchemaValue,
};
use unbound_widgets::tag_input::{emit_tag_input, layout_tags, TagInputDesc, TagInputState};
use unbound_widgets::text_area::{emit_text_area, TextAreaDesc, TextAreaState, TextAreaVisual};
use unbound_widgets::text_block::{emit_text_block_with_shaper, TextBlockDesc};
use unbound_widgets::text_input::{
    emit_text_input, TextEditState, TextInputDesc, TextInputVisual, ValidationState,
};
use unbound_widgets::transfer::{emit_transfer, TransferDesc};
use unbound_widgets::{PointerPhase, WidgetCatalogId, WidgetOutput};

use crate::canvas::{AlignX, AlignY};
use crate::pages::{DemoCtx, KnobSpec};

// 各组件的专属属性旋钮定义。
const KNOBS_TEXT_BOX: &[KnobSpec] = &[
    KnobSpec::segmented("Validation", &["None", "Warning", "Error"], 0),
    KnobSpec::toggle("Clearable", true),
    KnobSpec::toggle("ReadOnly", false),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_TEXT_BOX_MULTILINE: &[KnobSpec] = &[
    KnobSpec::toggle("ReadOnly", false),
    KnobSpec::toggle("Disabled", false),
    KnobSpec::slider("LineHeight", 16.0, 28.0, 2.0, 20.0, "px"),
];

const KNOBS_PASSWORD_BOX: &[KnobSpec] = &[
    KnobSpec::toggle("Reveal", false),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_NUMBER_BOX: &[KnobSpec] = &[
    KnobSpec::slider("Value", 0.0, 100.0, 1.0, 42.0, ""),
    KnobSpec::segmented("Precision", &["0", "1", "2"], 0),
    KnobSpec::segmented("Unit", &["None", "px", "%"], 1),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_AUTO_SUGGEST_BOX: &[KnobSpec] = &[
    KnobSpec::toggle("Open Suggestions", true),
    KnobSpec::segmented("Highlighted", &["0", "1", "2"], 0),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_RICH_EDIT_BOX: &[KnobSpec] = &[
    KnobSpec::toggle("Bold", true),
    KnobSpec::toggle("Italic", false),
    KnobSpec::toggle("Underline", false),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_RICH_TEXT_BLOCK: &[KnobSpec] = &[
    KnobSpec::slider("Block Gap", 4.0, 16.0, 2.0, 8.0, "px"),
    KnobSpec::slider("Indent", 8.0, 32.0, 4.0, 18.0, "px"),
];

const KNOBS_RICH_TEXT_LINE: &[KnobSpec] = &[
    KnobSpec::segmented("Sample", &["Rust", "Shader", "JSON"], 0),
    KnobSpec::slider("FontSize", 11.0, 18.0, 1.0, 13.0, "px"),
];

const KNOBS_TAG_INPUT: &[KnobSpec] = &[
    KnobSpec::slider("Max Tags", 2.0, 6.0, 1.0, 4.0, ""),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_PIN_INPUT: &[KnobSpec] = &[
    KnobSpec::slider("Length", 4.0, 6.0, 1.0, 4.0, ""),
    KnobSpec::slider("Filled", 0.0, 6.0, 1.0, 3.0, ""),
    KnobSpec::toggle("Masked", false),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_HOTKEY_INPUT: &[KnobSpec] = &[
    KnobSpec::segmented("Shortcut", &["Ctrl+K", "Ctrl+Shift+P", "Alt+Enter"], 0),
    KnobSpec::toggle("Recording", false),
    KnobSpec::toggle("Conflict", false),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_CASCADER: &[KnobSpec] = &[
    KnobSpec::segmented(
        "Path",
        &["Layout / Flex", "Widgets / Table", "Vulkan / Pass"],
        0,
    ),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_FORM: &[KnobSpec] = &[
    KnobSpec::segmented("Layout", &["Vertical", "Horizontal"], 0),
    KnobSpec::toggle("Required", true),
    KnobSpec::toggle("Validation Error", false),
];

const KNOBS_SCHEMA_FORM: &[KnobSpec] = &[
    KnobSpec::toggle("Adaptive Label", true),
    KnobSpec::slider("Frame Budget", 4.0, 33.3, 0.5, 16.6, "ms"),
    KnobSpec::toggle("Auto Capture", true),
];

const KNOBS_DESCRIPTIONS: &[KnobSpec] = &[
    KnobSpec::segmented("Columns", &["1", "2", "3"], 1),
    KnobSpec::slider("Radius", 0.0, 12.0, 2.0, 4.0, "px"),
];

const KNOBS_PROPERTY_GRID: &[KnobSpec] = &[
    KnobSpec::toggle("Collapse Section", false),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_QUERY_BUILDER: &[KnobSpec] = &[
    KnobSpec::segmented("Combinator", &["AND", "OR"], 0),
    KnobSpec::slider("Rules", 1.0, 3.0, 1.0, 2.0, ""),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_TRANSFER: &[KnobSpec] = &[
    KnobSpec::slider("Target Count", 0.0, 5.0, 1.0, 2.0, ""),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_FILE_DROP: &[KnobSpec] = &[
    KnobSpec::toggle("Multiple", true),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_TEXT_BLOCK: &[KnobSpec] = &[
    KnobSpec::slider("FontSize", 11.0, 24.0, 1.0, 14.0, "px"),
    KnobSpec::toggle("Selected", false),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_RICH_TEXT_BLOCK_OVERFLOW: &[KnobSpec] = &[
    KnobSpec::slider("Column Gap", 4.0, 24.0, 2.0, 8.0, "px"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_MARKDOWN_TEXT_BLOCK: &[KnobSpec] = &[
    KnobSpec::slider("Block Gap", 4.0, 16.0, 2.0, 8.0, "px"),
    KnobSpec::slider("Line Height", 16.0, 26.0, 2.0, 20.0, "px"),
    KnobSpec::slider("Indent", 8.0, 28.0, 4.0, 16.0, "px"),
];

const KNOBS_RICH_SUGGEST_BOX: &[KnobSpec] = &[
    KnobSpec::segmented("Trigger Prefix", &["@", "#", "/"], 0),
    KnobSpec::toggle("Prefilled", false),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_HEADERED_TEXT_BLOCK: &[KnobSpec] = &[
    KnobSpec::segmented("Sample", &["Author", "License", "Backend"], 0),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_EXPRESSION_NUMBER_BOX: &[KnobSpec] = &[
    KnobSpec::segmented("Expression", &["120 + 48", "1920 / 2", "16 * 16 - 32"], 0),
    KnobSpec::toggle("Disabled", false),
];

/// 返回该分类下各组件的专属属性旋钮；未覆盖时返回 `None` 走默认回退。
#[must_use]
pub const fn knobs_for(id: WidgetCatalogId) -> Option<&'static [KnobSpec]> {
    match id {
        WidgetCatalogId::TextBox => Some(KNOBS_TEXT_BOX),
        WidgetCatalogId::TextBoxMultiline => Some(KNOBS_TEXT_BOX_MULTILINE),
        WidgetCatalogId::PasswordBox => Some(KNOBS_PASSWORD_BOX),
        WidgetCatalogId::NumberBox => Some(KNOBS_NUMBER_BOX),
        WidgetCatalogId::AutoSuggestBox => Some(KNOBS_AUTO_SUGGEST_BOX),
        WidgetCatalogId::RichEditBox => Some(KNOBS_RICH_EDIT_BOX),
        WidgetCatalogId::RichTextBlock => Some(KNOBS_RICH_TEXT_BLOCK),
        WidgetCatalogId::RichTextLine => Some(KNOBS_RICH_TEXT_LINE),
        WidgetCatalogId::TagInput => Some(KNOBS_TAG_INPUT),
        WidgetCatalogId::PinInput => Some(KNOBS_PIN_INPUT),
        WidgetCatalogId::HotkeyInput => Some(KNOBS_HOTKEY_INPUT),
        WidgetCatalogId::Cascader => Some(KNOBS_CASCADER),
        WidgetCatalogId::Form => Some(KNOBS_FORM),
        WidgetCatalogId::SchemaForm => Some(KNOBS_SCHEMA_FORM),
        WidgetCatalogId::Descriptions => Some(KNOBS_DESCRIPTIONS),
        WidgetCatalogId::PropertyGrid => Some(KNOBS_PROPERTY_GRID),
        WidgetCatalogId::QueryBuilder => Some(KNOBS_QUERY_BUILDER),
        WidgetCatalogId::Transfer => Some(KNOBS_TRANSFER),
        WidgetCatalogId::FileDrop => Some(KNOBS_FILE_DROP),
        WidgetCatalogId::TextBlock => Some(KNOBS_TEXT_BLOCK),
        WidgetCatalogId::RichTextBlockOverflow => Some(KNOBS_RICH_TEXT_BLOCK_OVERFLOW),
        WidgetCatalogId::MarkdownTextBlock => Some(KNOBS_MARKDOWN_TEXT_BLOCK),
        WidgetCatalogId::RichSuggestBox => Some(KNOBS_RICH_SUGGEST_BOX),
        WidgetCatalogId::HeaderedTextBlock => Some(KNOBS_HEADERED_TEXT_BLOCK),
        WidgetCatalogId::ExpressionNumberBox => Some(KNOBS_EXPRESSION_NUMBER_BOX),
        _ => None,
    }
}

/// 返回该分类下各组件的真实 API 示例代码；未覆盖时返回 `None` 走默认回退。
#[must_use]
pub const fn code_for(id: WidgetCatalogId) -> Option<&'static str> {
    match id {
        WidgetCatalogId::TextBox => Some(
            "let desc = TextInputDesc::new(rect)\n    .with_placeholder(\"Type here...\")\n    .with_validation(ValidationState::None)\n    .clearable(true);\nemit_text_input(node, &desc, state, &edit, &TextInputVisual::default(), &mut glyphs);",
        ),
        WidgetCatalogId::TextBoxMultiline => Some(
            "let mut desc = TextAreaDesc::new(rect);\ndesc.line_height = 20.0;\nlet area = TextAreaState::with_text(\"Line 1\\nLine 2\");\nemit_text_area(node, &desc, &area, state, &TextAreaVisual::default(), &mut glyphs);",
        ),
        WidgetCatalogId::PasswordBox => Some(
            "let desc = PasswordBoxDesc::new(rect).with_placeholder(\"Password\");\nlet mut pw = PasswordBoxState::with_text(\"hunter2\");\npw.reveal = false;\nemit_password_box(node, &desc, &pw, state, &mut glyphs);",
        ),
        WidgetCatalogId::NumberBox => Some(
            "let mut desc = NumberInputDesc::new(rect, 0.0, 100.0);\ndesc.precision = 1;\ndesc.unit = \"px\".to_owned();\nlet num = NumberInputState::new(42.0);\nemit_number_input(node, &desc, &num, state, &mut glyphs);",
        ),
        WidgetCatalogId::AutoSuggestBox => Some(
            "let desc = AutoCompleteDesc::new(rect, \"unb\", 3)\n    .with_suggestions(vec![\"unbound-widgets\".into(), \"unbound-text\".into()], true);\nemit_autocomplete_with_suggestions(node, &desc, state, Some(0), &label_g, &list_g);",
        ),
        WidgetCatalogId::RichEditBox => Some(
            "let desc = RichEditBoxDesc::new(rect, \"Rich text\")\n    .with_marks(true, false, false);\nemit_rich_edit_box(node, &desc, state, &mut glyphs);",
        ),
        WidgetCatalogId::RichTextBlock => Some(
            "let desc = RichTextDesc::new(rect).with_label(\"Release Notes\");\nlet doc = parse_markdown(\"# Title\\n\\nBody with **bold**.\");\nlet layout = desc.layout(&doc, &[28.0, 22.0]);\nemit_rich_text(node, &desc, &doc, &layout, &glyphs, state);",
        ),
        WidgetCatalogId::RichTextLine => Some(
            "let desc = RichTextLineDesc::new(rect, line, spans)\n    .with_base_style(TextStyle::monospace(13.0));\nemit_rich_text_line(node, &desc, &colored_quads, &decorations, state);",
        ),
        WidgetCatalogId::TagInput => Some(
            "let desc = TagInputDesc::new(rect);\nlet tags = TagInputState::with_tags([\"rust\".into(), \"vulkan\".into()]);\nlet layout = layout_tags(&desc, &tags, |t| t.len() as f32 * 8.0);\nemit_tag_input(node, &desc, &tags, state, &layout, &mut glyphs);",
        ),
        WidgetCatalogId::PinInput => Some(
            "let desc = PinInputDesc::new(rect, 4, 3).with_masked(false);\nemit_pin_input(node, &desc, state, &glyphs);",
        ),
        WidgetCatalogId::HotkeyInput => Some(
            "let desc = HotkeyInputDesc::new(rect, \"Ctrl+Shift+P\");\nemit_hotkey_input_with_text_ctx(node, &desc, state, &glyphs, Some(&mut text_ctx));",
        ),
        WidgetCatalogId::Cascader => Some(
            "let desc = CascaderDesc::new(rect, options, vec![\"UI / Layout / Flex\".into()]);\nemit_cascader(node, &desc, state, &glyphs);",
        ),
        WidgetCatalogId::Form => Some(
            "let desc = FormDesc::new(rect);\nlet fields = [FormField::new(1, FormFieldDesc::new(\"Display Name\").required(true))];\nlet layouts = layout_form(&desc, &fields);\nemit_form_label(&fields[0], &layouts[0], &mut lbl_glyphs);",
        ),
        WidgetCatalogId::SchemaForm => Some(
            "let desc = SchemaFormDesc::new(rect, fields.clone()).with_adaptive_label_column(true);\nlet sf_state = SchemaFormState::from_schema(&fields);\nemit_schema_form(node, &desc, &sf_state, state, &glyphs);",
        ),
        WidgetCatalogId::Descriptions => Some(
            "let desc = DescriptionsDesc::new(rect, \"Engine Details\")\n    .columns(2)\n    .item(\"Engine\", \"Unbound UI\");\nemit_descriptions_with_glyphs(node, &desc, &DescriptionsState::new(), state, &glyphs);",
        ),
        WidgetCatalogId::PropertyGrid => Some(
            "let desc = PropertyGridDesc::new(rect, vec![section]);\nlet pg_state = PropertyGridState::new();\nemit_property_grid(node, &desc, &pg_state, &glyphs, state);",
        ),
        WidgetCatalogId::QueryBuilder => Some(
            "let desc = QueryBuilderDesc::new(rect, QueryCombinator::And, rules);\nemit_query_builder(node, &desc, state, &glyphs);",
        ),
        WidgetCatalogId::Transfer => Some(
            "let desc = TransferDesc::new(rect, 5, 2);\nemit_transfer(node, &desc, state, &glyphs);",
        ),
        WidgetCatalogId::FileDrop => Some(
            "let desc = FileDropDesc::new(rect);\nemit_file_drop(node, &desc, &FileDropState::new(), state, &mut glyphs);",
        ),
        WidgetCatalogId::TextBlock => Some(
            "let desc = TextBlockDesc::new(rect, \"Fluent TextBlock sample\").with_font_size(14.0);\nemit_text_block_with_shaper(node, &desc, state, shaper);",
        ),
        WidgetCatalogId::RichTextBlockOverflow => Some(
            "let desc = RichTextBlockOverflowDesc::new(rect, \"Column 1 flow\", \"Overflow column\").with_gap(8.0);\nemit_rich_text_block_overflow_with_shaper(node, &desc, state, shaper);",
        ),
        WidgetCatalogId::MarkdownTextBlock => Some(
            "let desc = MarkdownTextBlockDesc::new(rect).with_block_gap(8.0);\nlet md = MarkdownTextBlockState::from_markdown(\"# Heading\\n\\nBody with **bold**.\");\nemit_markdown_text_block(node, &desc, &md, state, &glyphs);",
        ),
        WidgetCatalogId::RichSuggestBox => Some(
            "let desc = RichSuggestBoxDesc::new(rect, \"Type @ to mention...\").with_prefix(\"@\");\nemit_rich_suggest_box_with_shaper(node, &desc, state, shaper);",
        ),
        WidgetCatalogId::HeaderedTextBlock => Some(
            "let desc = HeaderedTextBlockDesc::new(rect, \"Author\", \"Unbound Team\");\nemit_headered_text_block_with_shaper(node, &desc, state, shaper);",
        ),
        WidgetCatalogId::ExpressionNumberBox => Some(
            "let desc = ExpressionNumberBoxDesc::new(rect, \"120 + 48\");\nemit_expression_number_box_with_shaper(node, &desc, state, shaper);",
        ),
        _ => None,
    }
}

/// 渲染该分类下组件的真实交互舞台；已处理返回 `true`，否则返回 `false` 走默认回退。
#[allow(clippy::too_many_lines)]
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
    let selected = checked || selected_idx > 0;

    let output = match id {
        WidgetCatalogId::TextBox => {
            let validation = match ctx.knob(0).round().max(0.0) as usize {
                1 => ValidationState::Warning,
                2 => ValidationState::Error,
                _ => ValidationState::None,
            };
            let clearable = ctx.knob_on(1);
            let read_only = ctx.knob_on(2);
            let disabled = ctx.knob_on(3);
            let mut state = ctx.canvas.control_state(node, disabled, selected);
            if disabled {
                state.phase = PointerPhase::Idle;
            }
            let ctrl_rect = Rect::new(
                stage.origin.x,
                stage.origin.y,
                stage.size.x.min(320.0),
                32.0_f32.min(stage.size.y),
            );
            let buf = ctx.state.sandbox.get_text(id, "Unbound UI");
            let desc = TextInputDesc::new(ctrl_rect)
                .with_placeholder("Type here...")
                .with_validation(validation)
                .clearable(clearable)
                .read_only(read_only)
                .disabled(disabled);
            let edit = if buf.is_empty() {
                TextEditState::new()
            } else {
                TextEditState::with_text(buf)
            };
            let display = if buf.is_empty() { "Type here..." } else { buf };
            let mut glyphs = ctx.canvas.shape(
                display,
                Vec2::new(
                    ctrl_rect.origin.x + 10.0,
                    ctrl_rect.origin.y + (ctrl_rect.size.y - 13.0) * 0.5,
                ),
                13.0,
            );
            emit_text_input(
                node,
                &desc,
                state,
                &edit,
                &TextInputVisual::default(),
                &mut glyphs,
            )
        }
        WidgetCatalogId::TextBoxMultiline => {
            let read_only = ctx.knob_on(0);
            let disabled = ctx.knob_on(1);
            let line_height = ctx.knob(2).clamp(16.0, 28.0);
            let mut state = ctx.canvas.control_state(node, disabled, selected);
            if disabled {
                state.phase = PointerPhase::Idle;
            }
            let mut desc = TextAreaDesc::new(stage);
            desc.read_only = read_only;
            desc.disabled = disabled;
            desc.line_height = line_height;
            let text = ctx.state.sandbox.get_text(
                id,
                "First line: notes\nSecond line: metrics\nThird line: parity\nFourth line: ready",
            );
            let area = TextAreaState::with_text(text);
            let mut glyphs = Vec::new();
            for (idx, line) in text.lines().enumerate() {
                let y = stage.origin.y + 10.0 + idx as f32 * line_height;
                if y + 14.0 > stage.max().y {
                    break;
                }
                glyphs.extend(
                    ctx.canvas
                        .shape(line, Vec2::new(stage.origin.x + 42.0, y), 13.0),
                );
            }
            emit_text_area(
                node,
                &desc,
                &area,
                state,
                &TextAreaVisual::default(),
                &mut glyphs,
            )
        }
        WidgetCatalogId::PasswordBox => {
            let reveal = ctx.knob_on(0) || checked;
            let disabled = ctx.knob_on(1);
            let mut state = ctx.canvas.control_state(node, disabled, selected);
            if disabled {
                state.phase = PointerPhase::Idle;
            }
            let pw_r = Rect::new(
                stage.origin.x,
                stage.origin.y,
                stage.size.x.min(260.0),
                32.0_f32.min(stage.size.y),
            );
            let desc = PasswordBoxDesc::new(pw_r)
                .with_placeholder("Password")
                .disabled(disabled);
            let buf = ctx.state.sandbox.get_text(id, "hunter2");
            let mut pw = PasswordBoxState::with_text(buf);
            pw.reveal = reveal;
            let display = if pw.text.is_empty() {
                "Password".to_owned()
            } else {
                pw.display_text()
            };
            let mut glyphs = ctx.canvas.shape(
                &display,
                Vec2::new(
                    pw_r.origin.x + 10.0,
                    pw_r.origin.y + (pw_r.size.y - 13.0) * 0.5,
                ),
                13.0,
            );
            emit_password_box(node, &desc, &pw, state, &mut glyphs)
        }
        WidgetCatalogId::NumberBox => {
            let val = if let Some(&sandbox_val) = ctx.state.sandbox.slider_values.get(&(id as u8)) {
                f64::from(sandbox_val)
            } else {
                f64::from(ctx.knob(0))
            };
            let precision = (ctx.knob(1).round().max(0.0) as usize).min(2) as u8;
            let unit = match ctx.knob(2).round().max(0.0) as usize {
                1 => "px",
                2 => "%",
                _ => "",
            };
            let disabled = ctx.knob_on(3);
            let mut state = ctx.canvas.control_state(node, disabled, selected);
            if disabled {
                state.phase = PointerPhase::Idle;
            }
            let ctrl_rect = Rect::new(
                stage.origin.x,
                stage.origin.y,
                stage.size.x.min(220.0),
                32.0_f32.min(stage.size.y),
            );
            let mut desc = NumberInputDesc::new(ctrl_rect, 0.0, 100.0);
            desc.precision = precision;
            desc.unit = unit.to_owned();
            desc.disabled = disabled;
            let number = NumberInputState::new(val);
            let text = number.display_text(&desc);
            let mut glyphs = ctx.canvas.shape(
                &text,
                Vec2::new(
                    ctrl_rect.origin.x + 10.0,
                    ctrl_rect.origin.y + (ctrl_rect.size.y - 13.0) * 0.5,
                ),
                13.0,
            );
            emit_number_input(node, &desc, &number, state, &mut glyphs)
        }
        WidgetCatalogId::AutoSuggestBox => {
            let open = ctx.knob_on(0);
            let highlighted = (ctx.knob(1).round().max(0.0) as usize).min(2);
            let disabled = ctx.knob_on(2);
            let mut state = ctx.canvas.control_state(node, disabled, selected);
            if disabled {
                state.phase = PointerPhase::Idle;
            }
            let ctrl_rect = Rect::new(
                stage.origin.x,
                stage.origin.y,
                stage.size.x.min(300.0),
                32.0_f32.min(stage.size.y),
            );
            let query = ctx.state.sandbox.get_text(id, "unb");
            let suggestions = vec![
                "unbound-widgets".to_owned(),
                "unbound-text".to_owned(),
                "unbound-layout".to_owned(),
            ];
            let desc = AutoCompleteDesc::new(ctrl_rect, query, suggestions.len())
                .with_suggestions(suggestions.clone(), open);
            let label_glyphs = ctx.canvas.shape(
                query,
                Vec2::new(
                    ctrl_rect.origin.x + 10.0,
                    ctrl_rect.origin.y + (ctrl_rect.size.y - 13.0) * 0.5,
                ),
                13.0,
            );
            let mut suggestion_glyphs = Vec::new();
            if open && !disabled {
                for (idx, item) in suggestions.iter().enumerate() {
                    let row_r = Rect::new(
                        ctrl_rect.origin.x + 12.0,
                        ctrl_rect.max().y + 8.0 + idx as f32 * 26.0,
                        (ctrl_rect.width() - 24.0).max(16.0),
                        24.0,
                    );
                    let (q, _) =
                        ctx.canvas
                            .layout_text(item, row_r, 12.0, AlignX::Start, AlignY::Center);
                    suggestion_glyphs.extend(q);
                }
            }
            emit_autocomplete_with_suggestions(
                node,
                &desc,
                state,
                Some(highlighted),
                &label_glyphs,
                &suggestion_glyphs,
            )
        }
        WidgetCatalogId::RichEditBox => {
            let bold = ctx.knob_on(0);
            let italic = ctx.knob_on(1);
            let underline = ctx.knob_on(2);
            let disabled = ctx.knob_on(3);
            let mut state = ctx.canvas.control_state(node, disabled, selected);
            if disabled {
                state.phase = PointerPhase::Idle;
            }
            let toolbar_h = 28.0;
            let toolbar_r = Rect::new(stage.origin.x, stage.origin.y, stage.size.x, toolbar_h);
            let edit_y = stage.origin.y + toolbar_h + 4.0;
            let edit_h = (stage.size.y - toolbar_h - 4.0).max(64.0);
            let edit_r = Rect::new(stage.origin.x, edit_y, stage.size.x, edit_h);

            let mut out = WidgetOutput::default();
            out.primitives
                .push(surface(toolbar_r, 4.0, Token::SURFACE_SUNKEN, 700));

            let marks = [("B", bold), ("I", italic), ("U", underline)];
            for (idx, (label_txt, active)) in marks.into_iter().enumerate() {
                let btn_r = Rect::new(
                    toolbar_r.origin.x + 6.0 + idx as f32 * 28.0,
                    toolbar_r.origin.y + 4.0,
                    22.0,
                    20.0,
                );
                let fill = if active && !disabled {
                    Token::PRIMARY_SOFT
                } else {
                    Token::CONTROL_FILL
                };
                let stroke = if active && !disabled {
                    Token::PRIMARY
                } else {
                    Token::NONE
                };
                out.primitives
                    .push(outlined(btn_r, 3.0, fill, stroke, 1.0, 0.0, 702));
                let (btn_g, _) =
                    ctx.canvas
                        .layout_text(label_txt, btn_r, 11.0, AlignX::Center, AlignY::Center);
                let text_color = if disabled {
                    Token::TEXT_DISABLED
                } else if active {
                    Token::TEXT_PRIMARY
                } else {
                    Token::TEXT_SECONDARY
                };
                push_glyphs(
                    &btn_g,
                    text_color,
                    704,
                    &mut out.primitives,
                    &mut out.payloads,
                );
            }

            let desc = RichEditBoxDesc::new(edit_r, "Rich text with toolbar")
                .with_marks(bold, italic, underline)
                .disabled(disabled);
            let editor = desc.editor_rect();
            let mut glyphs = Vec::new();
            glyphs.extend(ctx.canvas.shape(
                "Project Design Brief",
                Vec2::new(editor.origin.x, editor.origin.y + 2.0),
                if bold { 15.5 } else { 14.5 },
            ));
            let active_summary = format!(
                "Format marks: B={} I={} U={}",
                if bold { "on" } else { "off" },
                if italic { "on" } else { "off" },
                if underline { "on" } else { "off" },
            );
            glyphs.extend(ctx.canvas.shape(
                &active_summary,
                Vec2::new(editor.origin.x, editor.origin.y + 24.0),
                12.5,
            ));
            let editor_out = emit_rich_edit_box(node, &desc, state, &mut glyphs);
            out.hit = editor_out.hit.clone();
            out.a11y = editor_out.a11y.clone();
            out.focusable = editor_out.focusable;
            out.append_child_primitives(editor_out);
            out
        }
        WidgetCatalogId::RichTextBlock => {
            let gap = ctx.knob(0).clamp(4.0, 16.0);
            let indent = ctx.knob(1).clamp(8.0, 32.0);
            let state = ctx.canvas.control_state(node, false, selected);
            let mut desc = RichTextDesc::new(stage).with_label("Release Notes");
            desc.gap = gap;
            desc.indent = indent;
            let md = concat!(
                "# Release Notes v2.4\n\n",
                "GPU-accelerated Markdown block with **bold**, `inline code`, and [links](https://example.com).\n\n",
                "## Highlights\n",
                "- Analytical SDF arcs and curves\n",
                "- Multi-weight DirectWrite glyph runs",
            );
            let document = parse_markdown(md);
            let heights = [24.0, 20.0, 20.0, 18.0, 18.0];
            let layout = desc.layout(&document, &heights);
            let mut glyphs = Vec::new();
            for (block, block_rect) in document.blocks.iter().zip(&layout) {
                let font_size = match block.kind {
                    BlockKind::Heading(1) => 16.0,
                    BlockKind::Heading(_) => 13.5,
                    _ => 12.0,
                };
                let prefix = if block.kind == BlockKind::Bullet {
                    "• "
                } else {
                    ""
                };
                let line = format!("{prefix}{}", block.text);
                glyphs.extend(ctx.canvas.shape(
                    &line,
                    Vec2::new(block_rect.origin.x, block_rect.origin.y + 2.0),
                    font_size,
                ));
            }
            emit_rich_text(node, &desc, &document, &layout, &glyphs, state)
        }
        WidgetCatalogId::RichTextLine => {
            let sample_idx = (ctx.knob(0).round().max(0.0) as usize) % 3;
            let font_size = ctx.knob(1).clamp(11.0, 18.0);
            let state = ctx.canvas.control_state(node, false, selected);
            let base = TextStyle::monospace(font_size);
            let (line, spans): (&str, Vec<TextSpan>) = match sample_idx {
                1 => (
                    "vec4 color = texture(u_atlas, v_uv);",
                    vec![
                        TextSpan {
                            range: 0..4,
                            style: base.clone(),
                            color: Token::PRIMARY,
                            underline: false,
                            background: None,
                            link_id: None,
                        },
                        TextSpan {
                            range: 13..20,
                            style: base.clone(),
                            color: Token::SUCCESS,
                            underline: false,
                            background: Some(Token::CODE_BG),
                            link_id: None,
                        },
                    ],
                ),
                2 => (
                    "{\"fps\": 120, \"backend\": \"vulkan\"}",
                    vec![
                        TextSpan {
                            range: 1..6,
                            style: base.clone(),
                            color: Token::PRIMARY,
                            underline: false,
                            background: None,
                            link_id: None,
                        },
                        TextSpan {
                            range: 8..11,
                            style: base.clone(),
                            color: Token::WARNING,
                            underline: false,
                            background: Some(Token::CODE_BG),
                            link_id: None,
                        },
                        TextSpan {
                            range: 24..32,
                            style: base.clone(),
                            color: Token::SUCCESS,
                            underline: false,
                            background: None,
                            link_id: None,
                        },
                    ],
                ),
                _ => (
                    "let count: usize = 42;",
                    vec![
                        TextSpan {
                            range: 0..3,
                            style: base.clone(),
                            color: Token::PRIMARY,
                            underline: false,
                            background: None,
                            link_id: None,
                        },
                        TextSpan {
                            range: 11..16,
                            style: base.clone(),
                            color: Token::SUCCESS,
                            underline: false,
                            background: Some(Token::CODE_BG),
                            link_id: None,
                        },
                        TextSpan {
                            range: 19..21,
                            style: base.clone(),
                            color: Token::WARNING,
                            underline: false,
                            background: None,
                            link_id: None,
                        },
                    ],
                ),
            };
            let line_rect = Rect::new(stage.origin.x, stage.origin.y, stage.size.x, 34.0);
            let desc = RichTextLineDesc::new(line_rect, line, spans)
                .with_base_style(base)
                .with_monospace(true);
            let raw_quads = ctx.canvas.shape(
                line,
                Vec2::new(line_rect.origin.x + 8.0, line_rect.origin.y + 8.0),
                font_size,
            );
            let colored: Vec<ColoredGlyphQuad> = raw_quads
                .into_iter()
                .enumerate()
                .map(|(idx, quad)| ColoredGlyphQuad {
                    quad,
                    color: desc.color_at(idx.min(line.len().saturating_sub(1))),
                })
                .collect();
            let decorations: Vec<SpanDecoration> = Vec::new();
            emit_rich_text_line(node, &desc, &colored, &decorations, state)
        }
        WidgetCatalogId::TagInput => {
            let max_tags = (ctx.knob(0).round().max(2.0) as usize).clamp(2, 6);
            let disabled = ctx.knob_on(1);
            let mut state = ctx.canvas.control_state(node, disabled, selected);
            if disabled {
                state.phase = PointerPhase::Idle;
            }
            let ctrl_rect = Rect::new(
                stage.origin.x,
                stage.origin.y,
                stage.size.x.min(360.0),
                36.0_f32.min(stage.size.y),
            );
            let mut desc = TagInputDesc::new(ctrl_rect);
            desc.max_tags = max_tags;
            desc.disabled = disabled;
            let sample_pool = ["rust", "vulkan", "wgpu", "fluent", "sdf", "a11y"];
            let count = max_tags.min(sample_pool.len());
            let tags =
                TagInputState::with_tags(sample_pool.iter().take(count).map(|s| (*s).to_owned()));
            let layout = layout_tags(&desc, &tags, |tag| tag.len() as f32 * 8.0);
            let mut glyphs = Vec::new();
            for (idx, tag) in tags.tags().iter().enumerate() {
                if let Some(&chip_r) = layout.chips.get(idx) {
                    glyphs.extend(ctx.canvas.shape(
                        tag,
                        Vec2::new(chip_r.origin.x + 10.0, chip_r.origin.y + 4.0),
                        12.0,
                    ));
                }
            }
            emit_tag_input(node, &desc, &tags, state, &layout, &mut glyphs)
        }
        WidgetCatalogId::PinInput => {
            let length = (ctx.knob(0).round().max(4.0) as usize).clamp(4, 6);
            let filled = (ctx.knob(1).round().max(0.0) as usize).min(length);
            let masked = ctx.knob_on(2);
            let disabled = ctx.knob_on(3);
            let mut state = ctx.canvas.control_state(node, disabled, selected);
            if disabled {
                state.phase = PointerPhase::Idle;
            }
            let pin_r = Rect::new(
                stage.origin.x,
                stage.origin.y,
                stage.size.x.min(length as f32 * 44.0),
                40.0_f32.min(stage.size.y),
            );
            let desc = PinInputDesc::new(pin_r, length, filled).with_masked(masked);
            let digits = ["4", "8", "2", "9", "5", "1"];
            let mut glyphs = Vec::new();
            if !masked {
                for (idx, digit) in digits.iter().take(filled).enumerate() {
                    let cell = desc.cell_rect(idx);
                    let (q, _) =
                        ctx.canvas
                            .layout_text(digit, cell, 14.0, AlignX::Center, AlignY::Center);
                    glyphs.extend(q);
                }
            }
            emit_pin_input(node, &desc, state, &glyphs)
        }
        WidgetCatalogId::HotkeyInput => {
            let chords = ["Ctrl+K", "Ctrl+Shift+P", "Alt+Enter"];
            let chord = chords[(ctx.knob(0).round().max(0.0) as usize) % chords.len()];
            let recording = ctx.knob_on(1);
            let conflict = ctx.knob_on(2);
            let disabled = ctx.knob_on(3);
            let mut state = ctx.canvas.control_state(node, disabled, selected);
            if disabled {
                state.phase = PointerPhase::Idle;
            }
            let ctrl_rect = Rect::new(
                stage.origin.x,
                stage.origin.y,
                stage.size.x.min(280.0),
                34.0_f32.min(stage.size.y),
            );
            let mut desc = HotkeyInputDesc::new(ctrl_rect, chord);
            desc.recording = recording;
            desc.conflict = conflict;
            let glyphs = ctx.canvas.shape(
                chord,
                Vec2::new(ctrl_rect.origin.x + 14.0, ctrl_rect.origin.y + 10.0),
                13.0,
            );
            let mut text_ctx = ctx.canvas.text_ctx(1);
            emit_hotkey_input_with_text_ctx(node, &desc, state, &glyphs, Some(&mut text_ctx))
        }
        WidgetCatalogId::Cascader => {
            let paths = [
                "UI / Layout / Flex",
                "UI / Widgets / Table",
                "GPU / Vulkan / Pass",
            ];
            let idx = (ctx.knob(0).round().max(0.0) as usize + selected_idx) % paths.len();
            let path = paths[idx];
            let disabled = ctx.knob_on(1);
            let mut state = ctx.canvas.control_state(node, disabled, selected);
            if disabled {
                state.phase = PointerPhase::Idle;
            }
            let ctrl_rect = Rect::new(
                stage.origin.x,
                stage.origin.y,
                stage.size.x.min(300.0),
                34.0_f32.min(stage.size.y),
            );
            let desc = CascaderDesc::new(
                ctrl_rect,
                vec![CascaderOption::leaf("ui", path)],
                vec![path.to_owned()],
            );
            let glyphs = ctx.canvas.shape(
                path,
                Vec2::new(ctrl_rect.origin.x + 14.0, ctrl_rect.origin.y + 10.0),
                12.5,
            );
            emit_cascader(node, &desc, state, &glyphs)
        }
        WidgetCatalogId::Form => {
            let layout_mode = if ctx.knob(0).round().max(0.0) as usize == 1 {
                FormLayout::Horizontal
            } else {
                FormLayout::Vertical
            };
            let required = ctx.knob_on(1);
            let has_error = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, false, selected);
            let desc = FormDesc::new(stage);
            let mut field_desc = FormFieldDesc::new("Display Name")
                .required(required)
                .help("Enter your full display name");
            field_desc.layout = layout_mode;
            let fields = [FormField::new(1, field_desc)];
            let layouts = layout_form(&desc, &fields);
            let mut out = emit_form_root(stage, "Registration");
            let label_text = if required {
                "Display Name *"
            } else {
                "Display Name"
            };
            let mut lbl_g = ctx.canvas.shape(
                label_text,
                Vec2::new(layouts[0].label.origin.x, layouts[0].label.origin.y + 4.0),
                13.0,
            );
            let input_r = Rect::new(
                layouts[0].input.origin.x,
                layouts[0].input.origin.y,
                layouts[0].input.size.x.min(280.0),
                layouts[0].input.size.y,
            );
            let input_val = if has_error { "" } else { "Ada Lovelace" };
            let input_desc = TextInputDesc::new(input_r)
                .with_placeholder("Ada Lovelace")
                .with_validation(if has_error {
                    ValidationState::Error
                } else {
                    ValidationState::None
                });
            let mut input_g = ctx.canvas.shape(
                if input_val.is_empty() {
                    "Ada Lovelace"
                } else {
                    input_val
                },
                Vec2::new(
                    input_r.origin.x + 10.0,
                    input_r.origin.y + (input_r.size.y - 13.0) * 0.5,
                ),
                13.0,
            );
            let edit_state = if input_val.is_empty() {
                TextEditState::new()
            } else {
                TextEditState::with_text(input_val)
            };
            let input_out = emit_text_input(
                node,
                &input_desc,
                state,
                &edit_state,
                &TextInputVisual::default(),
                &mut input_g,
            );
            let msg_text = if has_error {
                "Display name is required"
            } else {
                "Enter your full display name"
            };
            let mut msg_g = ctx.canvas.shape(
                msg_text,
                Vec2::new(
                    layouts[0].message.origin.x,
                    layouts[0].message.origin.y + 2.0,
                ),
                11.5,
            );
            let label_out = emit_form_label(&fields[0], &layouts[0], &mut lbl_g);
            let msg_out = emit_form_message(
                &fields[0],
                &layouts[0],
                has_error.then_some(msg_text),
                &mut msg_g,
                10,
            );
            out.hit = input_out.hit.clone();
            out.a11y = input_out.a11y.clone();
            out.focusable = input_out.focusable;
            out.append_child_primitives(label_out);
            out.append_child_primitives(input_out);
            out.append_child_primitives(msg_out);
            out
        }
        WidgetCatalogId::SchemaForm => {
            let adaptive = ctx.knob_on(0);
            let budget = f64::from(ctx.knob(1));
            let auto_capture = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, false, selected);
            let sf_r = Rect::new(
                stage.origin.x,
                stage.origin.y,
                stage.size.x,
                stage.size.y.max(132.0),
            );
            let fields = vec![
                SchemaFieldSpec::new(
                    "shuangpin",
                    "Shuangpin scheme",
                    "Input",
                    SchemaFieldKind::Select {
                        options: vec!["Xiaohe".into(), "Ziranma".into(), "Microsoft".into()],
                    },
                    SchemaValue::EnumIndex(0),
                ),
                SchemaFieldSpec::new(
                    "auto_capture",
                    "Auto frame capture",
                    "Capture",
                    SchemaFieldKind::Switch,
                    SchemaValue::Bool(auto_capture),
                ),
                SchemaFieldSpec::new(
                    "frame_budget",
                    "Frame budget cap",
                    "Capture",
                    SchemaFieldKind::Number {
                        min: 1.0,
                        max: 33.3,
                        step: 0.1,
                        unit: "ms",
                    },
                    SchemaValue::Number(budget),
                )
                .enabled_when("auto_capture"),
            ];
            let desc =
                SchemaFormDesc::new(sf_r, fields.clone()).with_adaptive_label_column(adaptive);
            let mut sf_state = SchemaFormState::from_schema(&fields);
            sf_state.set("auto_capture", SchemaValue::Bool(auto_capture));
            sf_state.set("frame_budget", SchemaValue::Number(budget));
            let rows = desc.layout_rows();
            let mut glyphs = Vec::new();
            for (idx, row) in rows.iter().enumerate() {
                let (lbl_q, _) = ctx.canvas.layout_text(
                    &row.display_label,
                    row.label_rect,
                    12.0,
                    AlignX::Start,
                    AlignY::Center,
                );
                glyphs.extend(lbl_q);
                let val_txt = match idx {
                    0 => "Xiaohe".to_owned(),
                    1 => if auto_capture { "Enabled" } else { "Disabled" }.to_owned(),
                    _ => format!("{budget:.1} ms"),
                };
                let val_r = Rect::new(
                    row.control_rect.origin.x + 8.0,
                    row.control_rect.origin.y,
                    (row.control_rect.width() - 16.0).max(20.0),
                    row.control_rect.height(),
                );
                let (val_q, _) =
                    ctx.canvas
                        .layout_text(&val_txt, val_r, 12.0, AlignX::Start, AlignY::Center);
                glyphs.extend(val_q);
            }
            emit_schema_form(node, &desc, &sf_state, state, &glyphs)
        }
        WidgetCatalogId::Descriptions => {
            let cols = (ctx.knob(0).round().max(0.0) as usize + 1).clamp(1, 3);
            let radius = ctx.knob(1).clamp(0.0, 12.0);
            let state = ctx.canvas.control_state(node, false, selected);
            let mut desc = DescriptionsDesc::new(stage, "Engine Details")
                .columns(cols)
                .item("Engine", "Unbound UI")
                .item("Backend", "Vulkan 1.3")
                .item("Pacing", "120 FPS");
            desc.radius = radius;
            let row_h = DESCRIPTION_ROW_HEIGHT.min((stage.height() / 4.0).max(18.0));
            let col_w = (stage.width() / cols as f32).max(60.0);
            let mut glyphs = Vec::new();
            for (idx, item) in desc.items.iter().enumerate() {
                let col = idx % cols;
                let row = idx / cols;
                let text = format!("{}: {}", item.label, item.value);
                glyphs.extend(ctx.canvas.shape(
                    &text,
                    Vec2::new(
                        stage.origin.x + 12.0 + col as f32 * col_w,
                        stage.origin.y + 8.0 + row as f32 * row_h,
                    ),
                    12.5,
                ));
            }
            emit_descriptions_with_glyphs(node, &desc, &DescriptionsState::new(), state, &glyphs)
        }
        WidgetCatalogId::PropertyGrid => {
            let collapsed = ctx.knob_on(0);
            let disabled = ctx.knob_on(1);
            let mut state = ctx.canvas.control_state(node, disabled, selected);
            if disabled {
                state.phase = PointerPhase::Idle;
            }
            let desc = PropertyGridDesc::new(
                stage,
                vec![PropertySection::new("Transform")
                    .with_row(PropertyDesc::new("Position X", PropertyValue::Number(10.0)))
                    .with_row(PropertyDesc::new("Scale Y", PropertyValue::Number(1.25)))
                    .with_row(PropertyDesc::new("Visible", PropertyValue::Bool(true)))],
            );
            let mut pg_state = PropertyGridState::new();
            if collapsed {
                pg_state.toggle_section(0);
            }
            let glyphs = ctx.canvas.shape(
                "Transform",
                Vec2::new(stage.origin.x + 12.0, stage.origin.y + 8.0),
                13.0,
            );
            let mut out = emit_property_grid(node, &desc, &pg_state, &glyphs, state);
            if !collapsed {
                for (idx, (k, v)) in [
                    ("Position X", "10.0 px"),
                    ("Scale Y", "1.25 x"),
                    ("Visible", "true"),
                ]
                .iter()
                .enumerate()
                {
                    let ry = stage.origin.y + 38.0 + idx as f32 * 28.0;
                    let row_k = ctx
                        .canvas
                        .shape(k, Vec2::new(stage.origin.x + 16.0, ry), 12.0);
                    let row_v = ctx.canvas.shape(
                        v,
                        Vec2::new(stage.origin.x + stage.size.x * 0.55, ry),
                        12.0,
                    );
                    push_glyphs(
                        &row_k,
                        Token::TEXT_SECONDARY,
                        desc.z + 2,
                        &mut out.primitives,
                        &mut out.payloads,
                    );
                    push_glyphs(
                        &row_v,
                        Token::TEXT_PRIMARY,
                        desc.z + 2,
                        &mut out.primitives,
                        &mut out.payloads,
                    );
                }
            }
            out
        }
        WidgetCatalogId::QueryBuilder => {
            let comb = if ctx.knob(0).round().max(0.0) as usize == 1 {
                QueryCombinator::Or
            } else {
                QueryCombinator::And
            };
            let rule_count = (ctx.knob(1).round().max(1.0) as usize).clamp(1, 3);
            let disabled = ctx.knob_on(2);
            let mut state = ctx.canvas.control_state(node, disabled, selected);
            if disabled {
                state.phase = PointerPhase::Idle;
            }
            let all_rules = [
                QueryRule::new("tag", "contains", "material"),
                QueryRule::new("vram_mb", "<=", "16.0"),
                QueryRule::new("visible", "==", "true"),
            ];
            let qb_r = Rect::new(
                stage.origin.x,
                stage.origin.y,
                stage.size.x,
                (48.0 + rule_count as f32 * 34.0).max(stage.size.y.min(148.0)),
            );
            let desc = QueryBuilderDesc::new(qb_r, comb, all_rules[..rule_count].to_vec());
            let comb_r = Rect::new(qb_r.origin.x + 12.0, qb_r.origin.y + 10.0, 56.0, 24.0);
            let comb_txt = match comb {
                QueryCombinator::And => "AND",
                QueryCombinator::Or => "OR",
            };
            let (mut glyphs, _) =
                ctx.canvas
                    .layout_text(comb_txt, comb_r, 11.5, AlignX::Center, AlignY::Center);
            for (idx, rule) in desc.rules.iter().enumerate() {
                let y = qb_r.origin.y + 42.0 + idx as f32 * 34.0;
                let row_r = Rect::new(qb_r.origin.x + 18.0, y, qb_r.size.x - 36.0, 28.0);
                let (field_q, _) =
                    ctx.canvas
                        .layout_text(&rule.field, row_r, 12.0, AlignX::Start, AlignY::Center);
                glyphs.extend(field_q);
                let op_r = Rect::new(qb_r.origin.x + 108.0, y + 4.0, 48.0, 20.0);
                let (op_q, _) = ctx.canvas.layout_text(
                    &rule.operator,
                    op_r,
                    11.0,
                    AlignX::Center,
                    AlignY::Center,
                );
                glyphs.extend(op_q);
                let val_r = Rect::new(
                    qb_r.origin.x + 168.0,
                    y,
                    (qb_r.size.x - 180.0).max(40.0),
                    28.0,
                );
                let (val_q, _) =
                    ctx.canvas
                        .layout_text(&rule.value, val_r, 12.0, AlignX::Start, AlignY::Center);
                glyphs.extend(val_q);
            }
            emit_query_builder(node, &desc, state, &glyphs)
        }
        WidgetCatalogId::Transfer => {
            let target_count = (ctx.knob(0).round().max(0.0) as usize).min(5);
            let source_count = 7usize.saturating_sub(target_count);
            let disabled = ctx.knob_on(1);
            let mut state = ctx.canvas.control_state(node, disabled, selected);
            if disabled {
                state.phase = PointerPhase::Idle;
            }
            let tr_r = Rect::new(
                stage.origin.x,
                stage.origin.y,
                stage.size.x,
                96.0_f32.max(stage.size.y.min(120.0)),
            );
            let desc = TransferDesc::new(tr_r, source_count, target_count);
            let (right_btn, left_btn) = desc.action_button_rects();
            let (mut glyphs, _) =
                ctx.canvas
                    .layout_text(">", right_btn, 12.0, AlignX::Center, AlignY::Center);
            let (left_q, _) =
                ctx.canvas
                    .layout_text("<", left_btn, 12.0, AlignX::Center, AlignY::Center);
            glyphs.extend(left_q);
            let src_label = format!("Source items ({source_count})");
            let tgt_label = format!("Target items ({target_count})");
            glyphs.extend(ctx.canvas.shape(
                &src_label,
                Vec2::new(tr_r.origin.x + 14.0, tr_r.origin.y + 12.0),
                12.0,
            ));
            let pad = 6.0;
            let mid_w = 28.0;
            let pane_w = ((tr_r.width() - pad * 4.0 - mid_w) * 0.5).max(24.0);
            glyphs.extend(ctx.canvas.shape(
                &tgt_label,
                Vec2::new(
                    tr_r.origin.x + pad * 3.0 + pane_w + mid_w + 8.0,
                    tr_r.origin.y + 12.0,
                ),
                12.0,
            ));
            emit_transfer(node, &desc, state, &glyphs)
        }
        WidgetCatalogId::FileDrop => {
            let accept_multiple = ctx.knob_on(0);
            let disabled = ctx.knob_on(1);
            let mut state = ctx.canvas.control_state(node, disabled, selected);
            if disabled {
                state.phase = PointerPhase::Idle;
            }
            let mut desc = FileDropDesc::new(stage);
            desc.accept_multiple = accept_multiple;
            desc.disabled = disabled;
            let hint = if accept_multiple {
                "Drop multiple files here or click to browse"
            } else {
                "Drop a single file here or click to browse"
            };
            let (mut glyphs, _) =
                ctx.canvas
                    .layout_text(hint, stage, 13.0, AlignX::Center, AlignY::Center);
            emit_file_drop(node, &desc, &FileDropState::new(), state, &mut glyphs)
        }
        WidgetCatalogId::TextBlock => {
            let font_size = ctx.knob(0).clamp(11.0, 24.0);
            let force_selected = ctx.knob_on(1);
            let disabled = ctx.knob_on(2);
            let mut state = ctx
                .canvas
                .control_state(node, disabled, selected || force_selected);
            if disabled {
                state.phase = PointerPhase::Idle;
            }
            let text = ctx.state.sandbox.get_text(id, "Fluent TextBlock sample");
            let desc = TextBlockDesc::new(stage, text).with_font_size(font_size);
            emit_text_block_with_shaper(node, &desc, state, |t, o, s| ctx.canvas.shape(t, o, s))
        }
        WidgetCatalogId::RichTextBlockOverflow => {
            let gap = ctx.knob(0).clamp(4.0, 24.0);
            let disabled = ctx.knob_on(1);
            let mut state = ctx.canvas.control_state(node, disabled, selected);
            if disabled {
                state.phase = PointerPhase::Idle;
            }
            let desc = RichTextBlockOverflowDesc::new(stage, "Column 1 flow", "Overflow column")
                .with_gap(gap);
            emit_rich_text_block_overflow_with_shaper(node, &desc, state, |t, o, s| {
                ctx.canvas.shape(t, o, s)
            })
        }
        WidgetCatalogId::MarkdownTextBlock => {
            let block_gap = ctx.knob(0).clamp(4.0, 16.0);
            let line_height = ctx.knob(1).clamp(16.0, 26.0);
            let indent = ctx.knob(2).clamp(8.0, 28.0);
            let state = ctx.canvas.control_state(node, false, selected);
            let desc = MarkdownTextBlockDesc::new(stage)
                .with_block_gap(block_gap)
                .with_line_height(line_height)
                .with_indent(indent);
            let md_state = MarkdownTextBlockState::from_markdown(
                "# Heading\n\nBody text with **bold**, `inline code`, and [links](https://example.com).\n\n- Analytical SDF rendering\n- DirectWrite glyph shaping",
            );
            let layout = desc.layout(&md_state);
            let mut glyphs = Vec::new();
            for (block, block_rect) in md_state.blocks().iter().zip(&layout.block_rects) {
                if block_rect.origin.y >= stage.max().y {
                    break;
                }
                match block {
                    MarkdownBlock::Heading { level, inlines } => {
                        let txt: String = inlines.iter().map(|i| i.plain_text()).collect();
                        let size = if *level == 1 { 16.0 } else { 14.0 };
                        glyphs.extend(ctx.canvas.shape(&txt, block_rect.origin, size));
                    }
                    MarkdownBlock::Paragraph { inlines } => {
                        let txt: String = inlines.iter().map(|i| i.plain_text()).collect();
                        glyphs.extend(ctx.canvas.shape(&txt, block_rect.origin, 12.5));
                    }
                    MarkdownBlock::List { items, .. } => {
                        if let Some(first) = items.first() {
                            let txt: String = first.iter().map(|i| i.plain_text()).collect();
                            let line = format!("• {txt}");
                            glyphs.extend(ctx.canvas.shape(&line, block_rect.origin, 12.0));
                        }
                    }
                    _ => {}
                }
            }
            emit_markdown_text_block(node, &desc, &md_state, state, &glyphs)
        }
        WidgetCatalogId::RichSuggestBox => {
            let prefixes = ["@", "#", "/"];
            let prefix = prefixes[(ctx.knob(0).round().max(0.0) as usize) % prefixes.len()];
            let prefilled = ctx.knob_on(1);
            let disabled = ctx.knob_on(2);
            let mut state = ctx.canvas.control_state(node, disabled, selected);
            if disabled {
                state.phase = PointerPhase::Idle;
            }
            let ctrl_rect = Rect::new(
                stage.origin.x,
                stage.origin.y,
                stage.size.x.min(320.0),
                34.0_f32.min(stage.size.y),
            );
            let placeholder = format!("Type {prefix} to mention...");
            let mut desc = RichSuggestBoxDesc::new(ctrl_rect, placeholder).with_prefix(prefix);
            if prefilled {
                desc = desc.with_text(format!("{prefix}ada-lovelace "));
            }
            emit_rich_suggest_box_with_shaper(node, &desc, state, |t, o, s| {
                ctx.canvas.shape(t, o, s)
            })
        }
        WidgetCatalogId::HeaderedTextBlock => {
            let samples = [
                ("Author", "Unbound Team"),
                ("License", "Apache-2.0 / MIT"),
                ("Backend", "Vulkan 1.3 + DirectWrite"),
            ];
            let (header, body) = samples[(ctx.knob(0).round().max(0.0) as usize) % samples.len()];
            let disabled = ctx.knob_on(1);
            let mut state = ctx.canvas.control_state(node, disabled, selected);
            if disabled {
                state.phase = PointerPhase::Idle;
            }
            let ctrl_rect = Rect::new(
                stage.origin.x,
                stage.origin.y,
                stage.size.x.min(280.0),
                56.0_f32.min(stage.size.y),
            );
            let desc = HeaderedTextBlockDesc::new(ctrl_rect, header, body);
            emit_headered_text_block_with_shaper(node, &desc, state, |t, o, s| {
                ctx.canvas.shape(t, o, s)
            })
        }
        WidgetCatalogId::ExpressionNumberBox => {
            let exprs = ["120 + 48", "1920 / 2", "16 * 16 - 32"];
            let expr = exprs[(ctx.knob(0).round().max(0.0) as usize) % exprs.len()];
            let disabled = ctx.knob_on(1);
            let mut state = ctx.canvas.control_state(node, disabled, selected);
            if disabled {
                state.phase = PointerPhase::Idle;
            }
            let ctrl_rect = Rect::new(
                stage.origin.x,
                stage.origin.y,
                stage.size.x.min(240.0),
                36.0_f32.min(stage.size.y),
            );
            let desc = ExpressionNumberBoxDesc::new(ctrl_rect, expr);
            emit_expression_number_box_with_shaper(node, &desc, state, |t, o, s| {
                ctx.canvas.shape(t, o, s)
            })
        }
        _ => return false,
    };

    ctx.canvas.widget_output(id, node, &output);
    true
}
