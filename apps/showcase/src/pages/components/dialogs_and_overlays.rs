//! `dialogs_and_overlays` 分类组件的真实交互示例、专属旋钮与 API 代码片段。
//! lang-allow: bilingual showcase labels and widget API snippets

use unbound_math::{Rect, Vec2};
use unbound_text::GlyphQuad;
use unbound_theme::Token;
use unbound_widgets::overlay::place_anchored_popup_detailed;
use unbound_widgets::primitive::{glyphs as emit_glyphs, outlined, surface};
use unbound_widgets::stacked_notifications_behavior::StackedNotificationItem;
use unbound_widgets::{
    emit_alert_dialog, emit_callout_with_glyphs, emit_growl_with_shaper, emit_hover_card,
    emit_modal, emit_notification_center, emit_popconfirm, emit_popover, emit_popup_with_shaper,
    emit_splash_screen_with_shaper, emit_stacked_notifications_behavior_with_shaper,
    emit_teaching_tip, emit_toast, emit_tour, emit_transition_helper_with_shaper, AlertDialogDesc,
    CalloutDesc, CalloutState, GrowlDesc, GrowlSeverity, HoverCardDesc, ModalDesc,
    NotificationCenterDesc, NotificationItem, Placement, PopconfirmDesc, PopoverDesc, PopupDesc,
    Severity, SplashScreenDesc, StackedNotificationsBehaviorDesc, TeachingTipDesc, TeachingTipTail,
    ToastEntry, TooltipDesc, TourDesc, TransitionHelperDesc, WidgetCatalogId, WidgetOutput,
};

use crate::canvas::{AlignX, AlignY, Canvas};
use crate::pages::{DemoCtx, KnobSpec};

/// `TextStyle::sized` 对应的默认行高系数。
const TEXT_LINE_HEIGHT_RATIO: f32 = 1.4;

const KNOBS_CONTENT_DIALOG: &[KnobSpec] = &[
    KnobSpec::segmented("Size", &["Sm", "Md", "Lg"], 1),
    KnobSpec::toggle("Close Button", true),
    KnobSpec::toggle("Footer", true),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_ALERT_DIALOG: &[KnobSpec] = &[
    KnobSpec::segmented("Tone", &["Primary", "Destructive"], 1),
    KnobSpec::toggle("Backdrop Blur", true),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_FLYOUT: &[KnobSpec] = &[
    KnobSpec::segmented("Placement", &["Bottom", "Top", "Right", "Left"], 0),
    KnobSpec::toggle("Show Arrow", true),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_HOVER_CARD: &[KnobSpec] = &[
    KnobSpec::segmented("Placement", &["Bottom", "Top", "Right", "Left"], 0),
    KnobSpec::slider("Radius", 0.0, 16.0, 2.0, 8.0, "px"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_TOOLTIP: &[KnobSpec] = &[
    KnobSpec::segmented("Placement", &["Top", "Bottom", "Right", "Left"], 0),
    KnobSpec::toggle("Show Shortcut", true),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_TEACHING_TIP: &[KnobSpec] = &[
    KnobSpec::segmented("Tail", &["Top", "Bottom", "Left", "Right"], 0),
    KnobSpec::toggle("Close Button", true),
    KnobSpec::toggle("Secondary Action", true),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_CALLOUT: &[KnobSpec] = &[
    KnobSpec::segmented("Severity", &["Info", "Success", "Warning", "Error"], 0),
    KnobSpec::toggle("Closable", true),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_POPCONFIRM: &[KnobSpec] = &[
    KnobSpec::segmented("Action", &["Delete", "Archive", "Reset"], 0),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_TOAST: &[KnobSpec] = &[
    KnobSpec::segmented("Severity", &["Info", "Success", "Warning", "Error"], 1),
    KnobSpec::toggle("Action Button", true),
    KnobSpec::slider("Opacity", 0.2, 1.0, 0.1, 1.0, ""),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_TOUR: &[KnobSpec] = &[
    KnobSpec::segmented("Step", &["1 / 3", "2 / 3", "3 / 3"], 0),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_NOTIFICATION_CENTER: &[KnobSpec] = &[
    KnobSpec::segmented("Filter", &["All", "Unread", "Errors"], 0),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_OVERLAY: &[KnobSpec] = &[
    KnobSpec::segmented("Placement", &["Bottom", "Top", "Right", "Left"], 0),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_POPUP: &[KnobSpec] = &[
    KnobSpec::slider("Depth Z", 100.0, 900.0, 100.0, 200.0, ""),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_STACKED_NOTIFICATIONS: &[KnobSpec] = &[
    KnobSpec::slider("Queued", 0.0, 5.0, 1.0, 2.0, ""),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_TRANSITION_HELPER: &[KnobSpec] = &[
    KnobSpec::slider("Progress", 0.0, 1.0, 0.05, 0.5, ""),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_GROWL: &[KnobSpec] = &[
    KnobSpec::segmented("Severity", &["Info", "Success", "Warning", "Error"], 1),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_SPLASH_SCREEN: &[KnobSpec] = &[
    KnobSpec::slider("Progress", 0.0, 1.0, 0.05, 0.6, ""),
    KnobSpec::toggle("Disabled", false),
];

/// 返回该分类下各组件的专属属性旋钮；未覆盖时返回 `None` 走默认回退。
#[must_use]
pub const fn knobs_for(id: WidgetCatalogId) -> Option<&'static [KnobSpec]> {
    match id {
        WidgetCatalogId::ContentDialog => Some(KNOBS_CONTENT_DIALOG),
        WidgetCatalogId::AlertDialog => Some(KNOBS_ALERT_DIALOG),
        WidgetCatalogId::Flyout => Some(KNOBS_FLYOUT),
        WidgetCatalogId::HoverCard => Some(KNOBS_HOVER_CARD),
        WidgetCatalogId::ToolTip => Some(KNOBS_TOOLTIP),
        WidgetCatalogId::TeachingTip => Some(KNOBS_TEACHING_TIP),
        WidgetCatalogId::Callout => Some(KNOBS_CALLOUT),
        WidgetCatalogId::Popconfirm => Some(KNOBS_POPCONFIRM),
        WidgetCatalogId::Toast => Some(KNOBS_TOAST),
        WidgetCatalogId::Tour => Some(KNOBS_TOUR),
        WidgetCatalogId::NotificationCenter => Some(KNOBS_NOTIFICATION_CENTER),
        WidgetCatalogId::Overlay => Some(KNOBS_OVERLAY),
        WidgetCatalogId::Popup => Some(KNOBS_POPUP),
        WidgetCatalogId::StackedNotificationsBehavior => Some(KNOBS_STACKED_NOTIFICATIONS),
        WidgetCatalogId::TransitionHelper => Some(KNOBS_TRANSITION_HELPER),
        WidgetCatalogId::Growl => Some(KNOBS_GROWL),
        WidgetCatalogId::SplashScreen => Some(KNOBS_SPLASH_SCREEN),
        _ => None,
    }
}

/// 返回该分类下各组件的真实 API 示例代码；未覆盖时返回 `None` 走默认回退。
#[must_use]
pub const fn code_for(id: WidgetCatalogId) -> Option<&'static str> {
    match id {
        WidgetCatalogId::ContentDialog => Some(
            "let desc = ModalDesc::new(card_rect)\n    .with_label(\"Settings\")\n    .with_close_button()\n    .with_footer(48.0);\nlet modal = emit_modal(node, viewport, &desc, &[10, 11], state);",
        ),
        WidgetCatalogId::AlertDialog => Some(
            "let desc = AlertDialogDesc::new(card_rect, \"Delete workspace?\")\n    .with_message(\"Removes local caches permanently.\")\n    .with_actions(\"Cancel\", \"Delete\")\n    .destructive();\nlet dlg = emit_alert_dialog(node, viewport, &desc, &glyphs, state);",
        ),
        WidgetCatalogId::Flyout => Some(
            "let mut desc = PopoverDesc::new(anchor_rect, viewport, Vec2::new(200.0, 64.0));\ndesc.placement = Placement::BottomStart;\ndesc.show_arrow = true;\nlet popover = emit_popover(node, anchor_node, &desc, state);",
        ),
        WidgetCatalogId::HoverCard => Some(
            "let desc = HoverCardDesc::new(anchor_rect, viewport, Vec2::new(220.0, 72.0))\n    .with_placement(Placement::BottomStart);\nlet (output, entry) = emit_hover_card(node, anchor_node, &desc, &glyphs, state);",
        ),
        WidgetCatalogId::ToolTip => Some(
            "let desc = TooltipDesc::labeled(anchor_rect, viewport, \"Save workspace\")\n    .with_placement(Placement::Top)\n    .with_shortcut_str(\"Ctrl+S\");\nlet (output, entry) = desc.render_with_text_ctx(node, anchor_node, state, &mut text_ctx);",
        ),
        WidgetCatalogId::TeachingTip => Some(
            "let desc = TeachingTipDesc::new(rect, \"Try the inspector\", \"Pin the inspector.\")\n    .tail(TeachingTipTail::Top)\n    .with_actions(\"Pin\", \"Later\");\nlet output = emit_teaching_tip(node, &desc, state, &mut glyphs);",
        ),
        WidgetCatalogId::Callout => Some(
            "let desc = CalloutDesc::new(rect, \"Render budget\", Severity::Info)\n    .message(\"GPU memory usage is within the 64 MiB frame budget.\")\n    .closable(true);\nlet output = emit_callout_with_glyphs(node, &desc, &CalloutState::new(), state, &glyphs);",
        ),
        WidgetCatalogId::Popconfirm => Some(
            "let desc = PopconfirmDesc::new(rect, \"Delete item?\");\nlet output = emit_popconfirm(node, &desc, state, &glyphs);",
        ),
        WidgetCatalogId::Toast => Some(
            "let mut entry = ToastEntry::new(1, \"Saved\", Severity::Success)\n    .with_message(\"All changes stored.\")\n    .with_action(\"Undo\");\nentry.y_spring.value = 0.0;\nentry.opacity_spring.value = 1.0;\nlet toast = emit_toast(node, &entry, toast_rect, &glyphs, state);",
        ),
        WidgetCatalogId::Tour => Some(
            "let mut desc = TourDesc::new(viewport, target_rect, \"Step 1: Welcome\");\ndesc.step = 1;\ndesc.total_steps = 3;\nlet output = emit_tour(node, &desc, state, &glyphs);",
        ),
        WidgetCatalogId::NotificationCenter => Some(
            "let desc = NotificationCenterDesc::new(rect, items);\nlet glyphs = desc.shape_item_glyphs(&mut text_ctx, 12.0, 400);\nlet output = emit_notification_center(node, &desc, state, &glyphs);",
        ),
        WidgetCatalogId::Overlay => Some(
            "let placed = place_anchored_popup_detailed(\n    anchor_rect,\n    Vec2::new(220.0, 56.0),\n    viewport,\n    Placement::BottomStart,\n);",
        ),
        WidgetCatalogId::Popup => Some(
            "let desc = PopupDesc::new(rect, \"Popup Surface\", \"Unanchored overlay\").with_z(200.0);\nlet output = emit_popup_with_shaper(node, &desc, state, |text, origin, size| {\n    canvas.shape(text, origin, size)\n});",
        ),
        WidgetCatalogId::StackedNotificationsBehavior => Some(
            "let desc = StackedNotificationsBehaviorDesc::new(\n    rect,\n    StackedNotificationItem::new(\"Saved\", \"2 queued\"),\n    2,\n);\nlet output = emit_stacked_notifications_behavior_with_shaper(node, &desc, state, shaper);",
        ),
        WidgetCatalogId::TransitionHelper => Some(
            "let desc = TransitionHelperDesc::new(rect, \"From\", \"To\").with_progress(0.5);\nlet output = emit_transition_helper_with_shaper(node, &desc, state, shaper);",
        ),
        WidgetCatalogId::Growl => Some(
            "let desc = GrowlDesc::new(rect, GrowlSeverity::Success, \"Build Succeeded\", \"0 warnings\");\nlet output = emit_growl_with_shaper(node, &desc, state, shaper);",
        ),
        WidgetCatalogId::SplashScreen => Some(
            "let desc = SplashScreenDesc::new(rect, \"Unbound Studio\")\n    .with_status(\"Loading modules...\")\n    .with_progress(0.6);\nlet output = emit_splash_screen_with_shaper(node, &desc, state, shaper);",
        ),
        _ => None,
    }
}

/// 辅助函数：将单行文本居中排版在目标矩形内。
fn shape_centered(
    canvas: &mut Canvas<'_>,
    text: &str,
    rect: Rect,
    font_size: f32,
) -> Vec<GlyphQuad> {
    let line_h = font_size * TEXT_LINE_HEIGHT_RATIO;
    let origin = Vec2::new(
        rect.origin.x + 8.0,
        rect.origin.y + (rect.size.y - line_h) * 0.5,
    );
    let mut quads = canvas.shape(text, origin, font_size);
    if let (Some(first), Some(last)) = (quads.first(), quads.last()) {
        let text_w = (last.rect.max().x - first.rect.origin.x).max(0.0);
        let target_x = rect.origin.x + ((rect.size.x - text_w) * 0.5).max(4.0);
        let dx = target_x - first.rect.origin.x;
        for q in &mut quads {
            q.rect.origin.x += dx;
        }
    }
    quads
}

/// 辅助函数：以指定水平起点排版文本，并在目标矩形内垂直居中。
fn shape_centered_y(
    canvas: &mut Canvas<'_>,
    text: &str,
    rect: Rect,
    x: f32,
    font_size: f32,
) -> Vec<GlyphQuad> {
    let line_h = font_size * TEXT_LINE_HEIGHT_RATIO;
    let origin = Vec2::new(x, rect.origin.y + (rect.size.y - line_h) * 0.5);
    canvas.shape(text, origin, font_size)
}

/// 辅助函数：将字形切片追加到 [`WidgetOutput`] 中。
fn push_glyphs(out: &mut WidgetOutput, quads: &[GlyphQuad], color: Token, z: u16) {
    emit_glyphs(quads, color, z, &mut out.primitives, &mut out.payloads);
}

/// 将旋钮索引映射为四向放置策略。
const fn placement_from_idx(idx: usize, top_first: bool) -> Placement {
    if top_first {
        match idx % 4 {
            0 => Placement::Top,
            1 => Placement::Bottom,
            2 => Placement::Right,
            _ => Placement::Left,
        }
    } else {
        match idx % 4 {
            0 => Placement::BottomStart,
            1 => Placement::TopStart,
            2 => Placement::RightStart,
            _ => Placement::LeftStart,
        }
    }
}

/// 将旋钮索引映射为通知严重级别。
const fn severity_from_idx(idx: usize) -> Severity {
    match idx % 4 {
        0 => Severity::Info,
        1 => Severity::Success,
        2 => Severity::Warning,
        _ => Severity::Error,
    }
}

/// 读取旋钮分段索引。
fn knob_index(ctx: &DemoCtx<'_, '_>, idx: usize) -> usize {
    ctx.knob(idx).round().max(0.0) as usize
}

/// 渲染该分类下组件的真实交互舞台；已处理返回 `true`，否则返回 `false` 走默认回退。
pub fn render(ctx: &mut DemoCtx<'_, '_>, id: WidgetCatalogId) -> bool {
    if !matches!(
        id,
        WidgetCatalogId::ContentDialog
            | WidgetCatalogId::AlertDialog
            | WidgetCatalogId::Flyout
            | WidgetCatalogId::HoverCard
            | WidgetCatalogId::ToolTip
            | WidgetCatalogId::TeachingTip
            | WidgetCatalogId::Callout
            | WidgetCatalogId::Popconfirm
            | WidgetCatalogId::Toast
            | WidgetCatalogId::Tour
            | WidgetCatalogId::NotificationCenter
            | WidgetCatalogId::Overlay
            | WidgetCatalogId::Popup
            | WidgetCatalogId::StackedNotificationsBehavior
            | WidgetCatalogId::TransitionHelper
            | WidgetCatalogId::Growl
            | WidgetCatalogId::SplashScreen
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
    let o = stage.origin;

    match id {
        WidgetCatalogId::ContentDialog => {
            let size_idx = knob_index(ctx, 0);
            let close_btn = ctx.knob_on(1);
            let show_footer = ctx.knob_on(2);
            let disabled = ctx.knob_on(3);
            let state = ctx.canvas.control_state(node, disabled, selected);

            let (target_w, target_h) = match size_idx % 3 {
                0 => (260.0_f32, 148.0_f32),
                1 => (340.0_f32, 180.0_f32),
                _ => (420.0_f32, 210.0_f32),
            };
            let w = target_w.min((stage.size.x - 16.0).max(160.0));
            let h = target_h.min((stage.size.y - 16.0).max(120.0));
            let card_rect = Rect::new(
                o.x + (stage.size.x - w) * 0.5,
                o.y + (stage.size.y - h) * 0.5,
                w,
                h,
            );
            let mut desc = ModalDesc::new(card_rect).with_label("Settings");
            if close_btn {
                desc = desc.with_close_button();
            }
            if show_footer {
                desc = desc.with_footer(48.0);
            }
            let mut out = emit_modal(node, stage, &desc, &[10, 11], state).output;
            let title_r = desc.title_bar_rect();
            let title_g = shape_centered_y(
                ctx.canvas,
                "Settings",
                title_r,
                title_r.origin.x + 20.0,
                14.0,
            );
            let body_g = ctx.canvas.shape(
                "Modal dialog with focus trap and scrim.",
                Vec2::new(card_rect.origin.x + 20.0, card_rect.origin.y + 52.0),
                12.5,
            );
            let ink_primary = if disabled {
                Token::TEXT_DISABLED
            } else {
                Token::TEXT_PRIMARY
            };
            let ink_secondary = if disabled {
                Token::TEXT_DISABLED
            } else {
                Token::TEXT_SECONDARY
            };
            push_glyphs(&mut out, &title_g, ink_primary, desc.z + 2);
            push_glyphs(&mut out, &body_g, ink_secondary, desc.z + 2);

            if show_footer {
                let actions = desc.footer_actions(2);
                if let Some(&cancel_r) = actions.first() {
                    out.primitives.push(outlined(
                        cancel_r,
                        4.0,
                        Token::CONTROL_FILL,
                        Token::CONTROL_STROKE,
                        1.0,
                        0.0,
                        desc.z + 1,
                    ));
                    let cg = shape_centered(ctx.canvas, "Cancel", cancel_r, 12.0);
                    push_glyphs(&mut out, &cg, ink_primary, desc.z + 2);
                }
                if let Some(&save_r) = actions.get(1) {
                    out.primitives.push(surface(
                        save_r,
                        4.0,
                        if disabled {
                            Token::CONTROL_DISABLED_BG
                        } else {
                            Token::PRIMARY
                        },
                        desc.z + 1,
                    ));
                    let sg = shape_centered(ctx.canvas, "Save", save_r, 12.0);
                    push_glyphs(
                        &mut out,
                        &sg,
                        if disabled {
                            Token::TEXT_DISABLED
                        } else {
                            Token::ON_PRIMARY
                        },
                        desc.z + 2,
                    );
                }
            }
            ctx.canvas.widget_output(id, node, &out);
        }
        WidgetCatalogId::AlertDialog => {
            let tone_idx = knob_index(ctx, 0);
            let blur_on = ctx.knob_on(1);
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, selected);

            let w = stage.size.x.min(400.0);
            let h = stage.size.y.min(176.0);
            let card_rect = Rect::new(
                o.x + (stage.size.x - w) * 0.5,
                o.y + (stage.size.y - h) * 0.5,
                w,
                h,
            );
            let mut desc = AlertDialogDesc::new(card_rect, "Delete workspace?")
                .with_message("Removes local caches permanently.")
                .with_actions("Cancel", "Delete");
            if tone_idx % 2 == 1 {
                desc = desc.destructive();
            }
            desc.backdrop_blur = if blur_on { 8.0 } else { 0.0 };

            let layout = desc.layout();
            let mut dlg_glyphs = shape_centered_y(
                ctx.canvas,
                &desc.title,
                layout.title,
                layout.title.origin.x,
                14.0,
            );
            dlg_glyphs.extend(ctx.canvas.shape(
                &desc.message,
                Vec2::new(layout.message.origin.x, layout.message.origin.y + 2.0),
                12.0,
            ));
            dlg_glyphs.extend(shape_centered(
                ctx.canvas,
                &desc.cancel_label,
                layout.cancel,
                12.5,
            ));
            let confirm_glyphs =
                shape_centered(ctx.canvas, &desc.confirm_label, layout.confirm, 12.5);
            let mut out = emit_alert_dialog(node, stage, &desc, &dlg_glyphs, state).output;
            push_glyphs(&mut out, &confirm_glyphs, Token::ON_PRIMARY, desc.z + 2);
            ctx.canvas.widget_output(id, node, &out);
        }
        WidgetCatalogId::Flyout => {
            let placement = placement_from_idx(knob_index(ctx, 0), false);
            let show_arrow = ctx.knob_on(1);
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, selected);

            let trig_w = 120.0_f32.min(stage.size.x * 0.45);
            let trig_r = Rect::new(
                o.x + (stage.size.x - trig_w) * 0.5,
                o.y + (stage.size.y - 32.0) * 0.5,
                trig_w,
                32.0,
            );
            let pop_size = Vec2::new(200.0_f32.min(stage.size.x), 64.0);
            let mut desc = PopoverDesc::new(trig_r, stage, pop_size);
            desc.placement = placement;
            desc.show_arrow = show_arrow;
            let pop_r = desc.rect();
            let mut out = emit_popover(node, 2, &desc, state).output;
            out.primitives.insert(
                0,
                outlined(
                    trig_r,
                    4.0,
                    Token::SURFACE_RAISED,
                    Token::CONTROL_STROKE,
                    1.0,
                    0.0,
                    desc.z.saturating_sub(1),
                ),
            );
            let trig_g = shape_centered(ctx.canvas, "Open Flyout", trig_r, 12.5);
            let body_g = ctx.canvas.shape(
                "Anchored flyout content",
                Vec2::new(pop_r.origin.x + 14.0, pop_r.origin.y + 18.0),
                12.5,
            );
            push_glyphs(&mut out, &trig_g, Token::TEXT_PRIMARY, desc.z);
            push_glyphs(&mut out, &body_g, Token::TEXT_PRIMARY, desc.z + 2);
            ctx.canvas.widget_output(id, node, &out);
        }
        WidgetCatalogId::HoverCard => {
            let placement = placement_from_idx(knob_index(ctx, 0), false);
            let radius = ctx.knob(1).clamp(0.0, 16.0);
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, selected);

            let trig_w = 128.0_f32.min(stage.size.x * 0.45);
            let trig_r = Rect::new(
                o.x + (stage.size.x - trig_w) * 0.5,
                o.y + (stage.size.y - 32.0) * 0.5,
                trig_w,
                32.0,
            );
            let card_size = Vec2::new(220.0_f32.min(stage.size.x), 72.0);
            let mut desc = HoverCardDesc::new(trig_r, stage, card_size).with_placement(placement);
            desc.radius = radius;
            let card_r = desc.rect();

            let mut card_glyphs = ctx.canvas.shape(
                "Ada Lovelace • Principal",
                Vec2::new(card_r.origin.x + 14.0, card_r.origin.y + 14.0),
                12.5,
            );
            card_glyphs.extend(ctx.canvas.shape(
                "Maintainer of GPU kernel.",
                Vec2::new(card_r.origin.x + 14.0, card_r.origin.y + 38.0),
                11.5,
            ));
            let (mut out, _) = emit_hover_card(node, 2, &desc, &card_glyphs, state);
            out.flatten_overlays_for_preview();
            out.primitives.insert(
                0,
                outlined(
                    trig_r,
                    4.0,
                    Token::SURFACE_RAISED,
                    Token::CONTROL_STROKE,
                    1.0,
                    0.0,
                    desc.z.saturating_sub(1),
                ),
            );
            let trig_g = shape_centered(ctx.canvas, "@ada_lovelace", trig_r, 12.0);
            push_glyphs(&mut out, &trig_g, Token::TEXT_PRIMARY, desc.z);
            ctx.canvas.widget_output(id, node, &out);
        }
        WidgetCatalogId::ToolTip => {
            let placement = placement_from_idx(knob_index(ctx, 0), true);
            let show_shortcut = ctx.knob_on(1);
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, selected);

            let trig_w = 124.0_f32.min(stage.size.x * 0.45);
            let trig_r = Rect::new(
                o.x + (stage.size.x - trig_w) * 0.5,
                o.y + (stage.size.y - 32.0) * 0.5,
                trig_w,
                32.0,
            );
            let mut desc =
                TooltipDesc::labeled(trig_r, stage, "Save workspace").with_placement(placement);
            if show_shortcut {
                desc = desc.with_shortcut_str("Ctrl+S");
            }
            let (mut out, _) = {
                let mut text_ctx = ctx.canvas.text_ctx(1);
                desc.render_with_text_ctx(node, 2, state, &mut text_ctx)
            };
            out.primitives.insert(
                0,
                outlined(
                    trig_r,
                    4.0,
                    Token::SURFACE_RAISED,
                    Token::CONTROL_STROKE,
                    1.0,
                    0.0,
                    desc.z.saturating_sub(1),
                ),
            );
            let trig_g = shape_centered(ctx.canvas, "Hover target", trig_r, 12.0);
            push_glyphs(&mut out, &trig_g, Token::TEXT_PRIMARY, desc.z);
            ctx.canvas.widget_output(id, node, &out);
        }
        WidgetCatalogId::TeachingTip => {
            let tail = match knob_index(ctx, 0) % 4 {
                0 => TeachingTipTail::Top,
                1 => TeachingTipTail::Bottom,
                2 => TeachingTipTail::Left,
                _ => TeachingTipTail::Right,
            };
            let closable = ctx.knob_on(1);
            let secondary_action = ctx.knob_on(2);
            let disabled = ctx.knob_on(3);
            let state = ctx.canvas.control_state(node, disabled, selected);

            let tt_r = Rect::new(
                o.x + 8.0,
                o.y + 8.0,
                (stage.size.x - 16.0).max(160.0),
                (stage.size.y - 16.0).max(112.0),
            );
            let mut desc = TeachingTipDesc::new(
                tt_r,
                "Try the inspector",
                "Pin the inspector to keep properties visible.",
            )
            .tail(tail)
            .disabled(disabled);
            if secondary_action {
                desc = desc.with_actions("Pin", "Later");
            }
            if !closable {
                desc = desc.without_close();
            }

            let mut glyphs = shape_centered_y(
                ctx.canvas,
                &desc.title,
                Rect::new(
                    tt_r.origin.x + 16.0,
                    tt_r.origin.y + 12.0,
                    (tt_r.width() - 32.0).max(40.0),
                    20.0,
                ),
                tt_r.origin.x + 16.0,
                13.0,
            );
            glyphs.extend(ctx.canvas.shape(
                &desc.body,
                Vec2::new(tt_r.origin.x + 16.0, tt_r.origin.y + 38.0),
                11.5,
            ));
            glyphs.extend(shape_centered(
                ctx.canvas,
                &desc.primary_label,
                desc.primary_rect(),
                11.5,
            ));
            if secondary_action {
                glyphs.extend(shape_centered(
                    ctx.canvas,
                    "Later",
                    desc.secondary_rect(),
                    11.5,
                ));
            }
            let out = emit_teaching_tip(node, &desc, state, &mut glyphs);
            ctx.canvas.widget_output(id, node, &out);
        }
        WidgetCatalogId::Callout => {
            let sev = severity_from_idx(knob_index(ctx, 0));
            let closable = ctx.knob_on(1);
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, selected);

            let co_r = Rect::new(o.x, o.y, stage.size.x, 72.0_f32.min(stage.size.y));
            let desc = CalloutDesc::new(co_r, "Render budget", sev)
                .message("GPU memory usage is within the 64 MiB frame budget.")
                .closable(closable);
            let callout_state = CalloutState::new();
            let mut glyphs = ctx.canvas.shape(
                &desc.title,
                Vec2::new(co_r.origin.x + 16.0, co_r.origin.y + 12.0),
                13.0,
            );
            glyphs.extend(ctx.canvas.shape(
                &desc.message,
                Vec2::new(co_r.origin.x + 16.0, co_r.origin.y + 34.0),
                12.0,
            ));
            let out = emit_callout_with_glyphs(node, &desc, &callout_state, state, &glyphs);
            ctx.canvas.widget_output(id, node, &out);
        }
        WidgetCatalogId::Popconfirm => {
            let action_idx = knob_index(ctx, 0);
            let disabled = ctx.knob_on(1);
            let state = ctx.canvas.control_state(node, disabled, selected);

            let (title, confirm_label) = match action_idx % 3 {
                0 => ("Delete item?", "Delete"),
                1 => ("Archive item?", "Archive"),
                _ => ("Reset settings?", "Reset"),
            };
            let pc_w = 230.0_f32.min(stage.size.x);
            let pc_h = 84.0_f32.min(stage.size.y);
            let pc_r = Rect::new(
                o.x + (stage.size.x - pc_w) * 0.5,
                o.y + (stage.size.y - pc_h) * 0.5,
                pc_w,
                pc_h,
            );
            let mut desc = PopconfirmDesc::new(pc_r, title);
            desc.confirm_label = confirm_label.to_owned();

            let mut glyphs = ctx.canvas.shape(
                title,
                Vec2::new(pc_r.origin.x + 12.0, pc_r.origin.y + 12.0),
                13.0,
            );
            let btn_w = 56.0_f32.min((pc_r.width() - 24.0) * 0.45);
            let btn_h = 32.0_f32.min(pc_r.height() * 0.4);
            let btn_y = pc_r.max().y - btn_h - 8.0;
            let confirm_r = Rect::new(pc_r.max().x - btn_w - 8.0, btn_y, btn_w, btn_h);
            let cancel_r = Rect::new(confirm_r.origin.x - btn_w - 8.0, btn_y, btn_w, btn_h);
            glyphs.extend(shape_centered(ctx.canvas, "Cancel", cancel_r, 11.5));
            let confirm_g = shape_centered(ctx.canvas, confirm_label, confirm_r, 11.5);
            let mut out = emit_popconfirm(node, &desc, state, &glyphs);
            push_glyphs(&mut out, &confirm_g, Token::ON_PRIMARY, desc.z + 3);
            ctx.canvas.widget_output(id, node, &out);
        }
        WidgetCatalogId::Toast => {
            let sev = severity_from_idx(knob_index(ctx, 0));
            let show_action = ctx.knob_on(1);
            let opacity = ctx.knob(2).clamp(0.2, 1.0);
            let disabled = ctx.knob_on(3);
            let state = ctx.canvas.control_state(node, disabled, selected);

            let toast_r = Rect::new(
                o.x,
                o.y + 8.0,
                stage.size.x.min(340.0),
                72.0_f32.min(stage.size.y),
            );
            let mut entry = ToastEntry::new(1, "Saved", sev).with_message("All changes stored.");
            if show_action {
                entry = entry.with_action("Undo");
            }
            entry.y_spring.value = 0.0;
            entry.opacity_spring.value = opacity;

            let content = entry.content_rect(toast_r);
            let mut glyphs = ctx.canvas.shape(
                &entry.title,
                Vec2::new(content.origin.x, content.origin.y),
                13.0,
            );
            glyphs.extend(ctx.canvas.shape(
                &entry.message,
                Vec2::new(content.origin.x, content.origin.y + 20.0),
                12.0,
            ));
            if let Some(act_r) = entry.action_rect(toast_r) {
                glyphs.extend(shape_centered(ctx.canvas, "Undo", act_r, 12.0));
            }
            let out = emit_toast(node, &entry, toast_r, &glyphs, state).output;
            ctx.canvas.widget_output(id, node, &out);
        }
        WidgetCatalogId::Tour => {
            let step_idx = knob_index(ctx, 0) % 3;
            let disabled = ctx.knob_on(1);
            let state = ctx.canvas.control_state(node, disabled, selected);

            let tr_r = Rect::new(o.x, o.y, stage.size.x, 124.0_f32.min(stage.size.y));
            let target_w = 88.0_f32.min(stage.size.x * 0.4);
            let travel = (stage.size.x - target_w - 24.0).max(0.0);
            let target_x = o.x + 12.0 + travel * (step_idx as f32 * 0.5);
            let target_r = Rect::new(target_x, o.y + 8.0, target_w, 28.0);
            let title = match step_idx {
                0 => "Step 1: Welcome",
                1 => "Step 2: Inspector",
                _ => "Step 3: Export",
            };
            let mut desc = TourDesc::new(tr_r, target_r, title);
            desc.step = step_idx + 1;
            desc.total_steps = 3;

            let mut glyphs = shape_centered(ctx.canvas, "Target", target_r, 12.0);
            let bubble_x = target_r
                .origin
                .x
                .min(tr_r.max().x - 248.0)
                .max(tr_r.origin.x + 8.0);
            let bubble_y = (target_r.max().y + 8.0).min(tr_r.max().y - 54.0);
            glyphs.extend(ctx.canvas.shape(
                title,
                Vec2::new(bubble_x + 14.0, bubble_y + 10.0),
                12.0,
            ));
            let out = emit_tour(node, &desc, state, &glyphs);
            ctx.canvas.widget_output(id, node, &out);
        }
        WidgetCatalogId::NotificationCenter => {
            let filter_idx = knob_index(ctx, 0) % 3;
            let disabled = ctx.knob_on(1);
            let state = ctx.canvas.control_state(node, disabled, selected);

            let all_items = [
                NotificationItem {
                    id: 1,
                    title: "Build finished".to_owned(),
                    severity: Severity::Success,
                    read: false,
                },
                NotificationItem {
                    id: 2,
                    title: "Shader cache warmed".to_owned(),
                    severity: Severity::Info,
                    read: true,
                },
                NotificationItem {
                    id: 3,
                    title: "Frame pacing spike".to_owned(),
                    severity: Severity::Warning,
                    read: false,
                },
                NotificationItem {
                    id: 4,
                    title: "Telemetry timeout".to_owned(),
                    severity: Severity::Error,
                    read: false,
                },
            ];
            let items: Vec<NotificationItem> = all_items
                .into_iter()
                .filter(|item| match filter_idx {
                    1 => !item.read,
                    2 => item.severity == Severity::Error,
                    _ => true,
                })
                .collect();

            let nc_r = Rect::new(o.x, o.y, stage.size.x, stage.size.y.min(144.0));
            let desc = NotificationCenterDesc::new(nc_r, items);
            let glyphs = {
                let mut text_ctx = ctx.canvas.text_ctx(1);
                desc.shape_item_glyphs(&mut text_ctx, 12.0, 400)
            };
            let out = emit_notification_center(node, &desc, state, &glyphs);
            ctx.canvas.widget_output(id, node, &out);
        }
        WidgetCatalogId::Overlay => {
            let placement = placement_from_idx(knob_index(ctx, 0), false);
            let disabled = ctx.knob_on(1);
            let _state = ctx.canvas.control_state(node, disabled, selected);

            let anchor_w = 128.0_f32.min(stage.size.x * 0.45);
            let anchor_r = Rect::new(
                o.x + (stage.size.x - anchor_w) * 0.5,
                o.y + (stage.size.y - 30.0) * 0.5,
                anchor_w,
                30.0,
            );
            let placed = place_anchored_popup_detailed(
                anchor_r,
                Vec2::new(220.0_f32.min(stage.size.x), 56.0),
                stage,
                placement,
            );
            let mut out = WidgetOutput::default();
            out.primitives.push(outlined(
                anchor_r,
                6.0,
                if disabled {
                    Token::CONTROL_DISABLED_BG
                } else {
                    Token::SURFACE_RAISED
                },
                Token::OUTLINE,
                1.0,
                0.0,
                890,
            ));
            out.primitives.push(outlined(
                placed.rect,
                8.0,
                if disabled {
                    Token::CONTROL_DISABLED_BG
                } else {
                    Token::OVERLAY_BG
                },
                if disabled {
                    Token::CONTROL_DISABLED_BORDER
                } else {
                    Token::PRIMARY
                },
                1.0,
                8.0,
                895,
            ));
            let g_anchor = shape_centered(ctx.canvas, "Anchor Layer", anchor_r, 12.0);
            let popup_label = format!("Overlay ({:?})", placed.chosen_placement);
            let g_popup = shape_centered(ctx.canvas, &popup_label, placed.rect, 12.0);
            let ink = if disabled {
                Token::TEXT_DISABLED
            } else {
                Token::TEXT_PRIMARY
            };
            push_glyphs(&mut out, &g_anchor, ink, 891);
            push_glyphs(&mut out, &g_popup, ink, 896);
            ctx.canvas.widget_output(id, node, &out);
        }
        WidgetCatalogId::Popup => {
            let z_val = ctx.knob(0).clamp(100.0, 900.0);
            let disabled = ctx.knob_on(1);
            let state = ctx.canvas.control_state(node, disabled, selected);

            let pop_r = Rect::new(o.x, o.y, stage.size.x.min(280.0), stage.size.y.min(110.0));
            let desc = PopupDesc::default_parity(pop_r).with_z(z_val);
            let out = emit_popup_with_shaper(node, &desc, state, |text, origin, size| {
                ctx.canvas.shape(text, origin, size)
            });
            ctx.canvas.widget_output(id, node, &out);
        }
        WidgetCatalogId::StackedNotificationsBehavior => {
            let queued = knob_index(ctx, 0);
            let disabled = ctx.knob_on(1);
            let state = ctx.canvas.control_state(node, disabled, selected);

            let summary = format!("{queued} queued");
            let snb_r = Rect::new(o.x, o.y, stage.size.x.min(320.0), stage.size.y.min(72.0));
            let desc = StackedNotificationsBehaviorDesc::new(
                snb_r,
                StackedNotificationItem::new("Saved", summary),
                queued,
            );
            let out = emit_stacked_notifications_behavior_with_shaper(
                node,
                &desc,
                state,
                |text, origin, size| ctx.canvas.shape(text, origin, size),
            );
            ctx.canvas.widget_output(id, node, &out);
        }
        WidgetCatalogId::TransitionHelper => {
            let progress = ctx.knob(0).clamp(0.0, 1.0);
            let disabled = ctx.knob_on(1);
            let state = ctx.canvas.control_state(node, disabled, selected);

            let th_r = Rect::new(o.x, o.y, stage.size.x.min(320.0), stage.size.y.min(64.0));
            let desc = TransitionHelperDesc::new(th_r, "From", "To").with_progress(progress);
            let out =
                emit_transition_helper_with_shaper(node, &desc, state, |text, origin, size| {
                    ctx.canvas.shape(text, origin, size)
                });
            ctx.canvas.widget_output(id, node, &out);
        }
        WidgetCatalogId::Growl => {
            let sev_idx = knob_index(ctx, 0);
            let disabled = ctx.knob_on(1);
            let state = ctx.canvas.control_state(node, disabled, selected);

            let (sev, title, msg) = match sev_idx % 4 {
                0 => (GrowlSeverity::Info, "Sync Started", "Checking remote cache"),
                1 => (GrowlSeverity::Success, "Build Succeeded", "0 warnings"),
                2 => (GrowlSeverity::Warning, "Disk Low", "1.4 GB remaining"),
                _ => (GrowlSeverity::Error, "Upload Failed", "Connection reset"),
            };
            let gr_r = Rect::new(o.x, o.y, stage.size.x.min(320.0), stage.size.y.min(72.0));
            let desc = GrowlDesc::new(gr_r, sev, title, msg);
            let out = emit_growl_with_shaper(node, &desc, state, |text, origin, size| {
                ctx.canvas.shape(text, origin, size)
            });
            ctx.canvas.widget_output(id, node, &out);
        }
        WidgetCatalogId::SplashScreen => {
            let progress = ctx.knob(0).clamp(0.0, 1.0);
            let disabled = ctx.knob_on(1);
            let state = ctx.canvas.control_state(node, disabled, selected);

            let status = format!("Loading modules ({:.0}%)...", progress * 100.0);
            let sp_r = Rect::new(o.x, o.y, stage.size.x.min(300.0), stage.size.y.min(116.0));
            let desc = SplashScreenDesc::new(sp_r, "Unbound Studio")
                .with_status(status)
                .with_progress(progress);
            let out = emit_splash_screen_with_shaper(node, &desc, state, |text, origin, size| {
                ctx.canvas.shape(text, origin, size)
            });
            ctx.canvas.widget_output(id, node, &out);
        }
        _ => return false,
    }

    true
}
