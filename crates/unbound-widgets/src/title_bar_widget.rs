//! 应用标题栏业务控件（`TitleBarWidget`）。
//!
//! 对齐 WinUI 3 `TitleBar`：在左侧呈现应用主标题与副标题，
//! 在右侧呈现最小化、最大化与关闭三个窗口控制按钮槽位，并在 24 态下维持恒定图元数。

use accesskit::Role;
use unbound_a11y::A11yNode;
use unbound_input::{HitRegion, Shape};
use unbound_math::{Rect, Vec2};
use unbound_text::GlyphQuad;
use unbound_theme::Token;

use crate::primitive::{curve_stroke, focus_ring, glyphs as emit_glyphs, outlined, surface};
use crate::switch::CONTROL_LAYER;
use crate::{ControlState, PointerPhase, WidgetOutput};

/// 标题栏与窗口按钮槽位圆角半径（对齐 WinUI `ControlCornerRadius = 4.0`）。
const BAR_RADIUS: f32 = 4.0;
/// 按钮内部矢量图标直角圆角半径（`0.0`）。
const GLYPH_RADIUS: f32 = 0.0;
/// 标题栏水平内边距（逻辑像素）。
const BAR_PADDING_X: f32 = 10.0;
/// 标题栏垂直内边距（逻辑像素）。
const BAR_PADDING_Y: f32 = 4.0;
/// 右侧窗口控制按钮宽度（逻辑像素）。
const CAPTION_BUTTON_WIDTH: f32 = 30.0;
/// 右侧窗口控制按钮间距（逻辑像素）。
const CAPTION_BUTTON_GAP: f32 = 4.0;
/// 主标题字号（逻辑像素）。
const TITLE_FONT_SIZE: f32 = 13.0;
/// 副标题字号（逻辑像素）。
const SUBTITLE_FONT_SIZE: f32 = 11.0;

/// 应用标题栏业务控件描述符。
#[derive(Clone, Debug, PartialEq)]
pub struct TitleBarWidgetDesc {
    /// 标题栏外框矩形。
    pub rect: Rect,
    /// 应用主标题文本。
    pub title: String,
    /// 应用副标题文本。
    pub subtitle: String,
    /// 基础绘制顺序键。
    pub z: f32,
}

impl TitleBarWidgetDesc {
    /// 创建应用标题栏业务控件描述符。
    #[must_use]
    pub fn new(rect: Rect, title: impl Into<String>, subtitle: impl Into<String>) -> Self {
        Self {
            rect,
            title: title.into(),
            subtitle: subtitle.into(),
            z: 100.0,
        }
    }

    /// 设置基础绘制顺序键。
    #[must_use]
    pub fn with_z(mut self, z: f32) -> Self {
        self.z = z;
        self
    }

    /// 构造标准对等展示示例（`"Unbound App"` / `"Preview"`）。
    #[must_use]
    pub fn default_parity(rect: Rect) -> Self {
        Self::new(rect, "Unbound App", "Preview")
    }
}

/// 将浮点深度安全钳制为 `u16`。
fn z_to_u16(z: f32) -> u16 {
    z.clamp(0.0, f32::from(u16::MAX)) as u16
}

/// 发射应用标题栏业务控件图元（不含文本字形塑形）。
#[must_use]
pub fn emit_title_bar_widget(
    node: u64,
    desc: &TitleBarWidgetDesc,
    state: ControlState,
) -> WidgetOutput {
    emit_title_bar_widget_with_shaper(node, desc, state, |_, _, _| Vec::new())
}

/// 发射应用标题栏业务控件图元，并通过外部字形塑形回调绘制主标题与副标题文本。
#[must_use]
pub fn emit_title_bar_widget_with_shaper<F: FnMut(&str, Vec2, f32) -> Vec<GlyphQuad>>(
    node: u64,
    desc: &TitleBarWidgetDesc,
    state: ControlState,
    mut shape: F,
) -> WidgetOutput {
    let base_z = z_to_u16(desc.z);
    let disabled = state.disabled;
    let hovered = !disabled && state.phase == PointerPhase::Hovered;
    let pressed = !disabled && state.phase == PointerPhase::Pressed;

    let bar_bg = if disabled {
        Token::CONTROL_DISABLED_BG
    } else {
        Token::CARD_BG
    };
    let bar_border = if disabled {
        Token::CONTROL_DISABLED_BORDER
    } else if state.selected {
        Token::PRIMARY
    } else if hovered || pressed {
        Token::INPUT_BORDER_HOVER
    } else {
        Token::CARD_BORDER
    };
    let slot_bg = if disabled {
        Token::CONTROL_DISABLED_BG
    } else if pressed {
        Token::PRESSED
    } else if hovered {
        Token::CONTROL_HOVER
    } else {
        Token::CONTROL_FILL
    };
    let slot_border = if disabled {
        Token::CONTROL_DISABLED_BORDER
    } else {
        Token::CONTROL_STROKE
    };
    let close_bg = if disabled {
        Token::CONTROL_DISABLED_BG
    } else if pressed {
        Token::CAPTION_CLOSE_PRESSED
    } else if hovered {
        Token::CAPTION_CLOSE_HOVER
    } else {
        Token::CONTROL_FILL
    };
    let close_border = if disabled {
        Token::CONTROL_DISABLED_BORDER
    } else if pressed {
        Token::CAPTION_CLOSE_PRESSED
    } else if hovered {
        Token::CAPTION_CLOSE_HOVER
    } else {
        Token::CONTROL_STROKE
    };
    let icon_color = if disabled {
        Token::TEXT_DISABLED
    } else {
        Token::TEXT_PRIMARY
    };
    let close_icon_color = if disabled {
        Token::TEXT_DISABLED
    } else if pressed || hovered {
        Token::ON_CAPTION_CLOSE
    } else {
        Token::TEXT_PRIMARY
    };
    let title_color = if disabled {
        Token::TEXT_DISABLED
    } else {
        Token::TEXT_PRIMARY
    };
    let subtitle_color = if disabled {
        Token::TEXT_DISABLED
    } else {
        Token::TEXT_SECONDARY
    };

    let mut primitives = Vec::with_capacity(9);
    let mut payloads = Vec::new();

    primitives.push(outlined(
        desc.rect, BAR_RADIUS, bar_bg, bar_border, 1.0, 0.0, base_z,
    ));

    let slot_z = base_z.saturating_add(1);
    let glyph_z = base_z.saturating_add(2);

    let title_origin = Vec2::new(
        desc.rect.origin.x + BAR_PADDING_X,
        desc.rect.origin.y + (desc.rect.height() - TITLE_FONT_SIZE).max(0.0) * 0.5,
    );
    let title_quads = shape(&desc.title, title_origin, TITLE_FONT_SIZE);
    emit_glyphs(
        &title_quads,
        title_color,
        glyph_z,
        &mut primitives,
        &mut payloads,
    );

    let subtitle_x = desc.rect.origin.x + BAR_PADDING_X + 96.0;
    let subtitle_origin = Vec2::new(
        subtitle_x,
        desc.rect.origin.y + (desc.rect.height() - SUBTITLE_FONT_SIZE).max(0.0) * 0.5,
    );
    let subtitle_quads = shape(&desc.subtitle, subtitle_origin, SUBTITLE_FONT_SIZE);
    emit_glyphs(
        &subtitle_quads,
        subtitle_color,
        glyph_z,
        &mut primitives,
        &mut payloads,
    );

    let btn_h = (desc.rect.height() - BAR_PADDING_Y * 2.0).max(0.0);
    let btn_y = desc.rect.origin.y + BAR_PADDING_Y;
    let right_edge = desc.rect.origin.x + desc.rect.width() - BAR_PADDING_Y;

    let close_rect = Rect::new(
        right_edge - CAPTION_BUTTON_WIDTH,
        btn_y,
        CAPTION_BUTTON_WIDTH,
        btn_h,
    );
    let max_rect = Rect::new(
        close_rect.origin.x - CAPTION_BUTTON_GAP - CAPTION_BUTTON_WIDTH,
        btn_y,
        CAPTION_BUTTON_WIDTH,
        btn_h,
    );
    let min_rect = Rect::new(
        max_rect.origin.x - CAPTION_BUTTON_GAP - CAPTION_BUTTON_WIDTH,
        btn_y,
        CAPTION_BUTTON_WIDTH,
        btn_h,
    );

    // 最小化按钮槽位与横线图标。
    primitives.push(outlined(
        min_rect,
        BAR_RADIUS,
        slot_bg,
        slot_border,
        1.0,
        0.0,
        slot_z,
    ));
    let min_cx = min_rect.origin.x + min_rect.width() * 0.5;
    let min_cy = min_rect.origin.y + min_rect.height() * 0.5;
    primitives.push(surface(
        Rect::new(min_cx - 4.0, min_cy, 8.0, 1.5),
        GLYPH_RADIUS,
        icon_color,
        glyph_z,
    ));

    // 最大化按钮槽位与方框图标。
    primitives.push(outlined(
        max_rect,
        BAR_RADIUS,
        slot_bg,
        slot_border,
        1.0,
        0.0,
        slot_z,
    ));
    let max_cx = max_rect.origin.x + max_rect.width() * 0.5;
    let max_cy = max_rect.origin.y + max_rect.height() * 0.5;
    primitives.push(outlined(
        Rect::new(max_cx - 4.0, max_cy - 4.0, 8.0, 8.0),
        GLYPH_RADIUS,
        Token::NONE,
        icon_color,
        1.0,
        0.0,
        glyph_z,
    ));

    // 关闭按钮槽位与交叉线图标。
    primitives.push(outlined(
        close_rect,
        BAR_RADIUS,
        close_bg,
        close_border,
        1.0,
        0.0,
        slot_z,
    ));
    let close_cx = close_rect.origin.x + close_rect.width() * 0.5;
    let close_cy = close_rect.origin.y + close_rect.height() * 0.5;
    curve_stroke(
        [close_cx - 3.5, close_cy - 3.5],
        [close_cx + 3.5, close_cy + 3.5],
        1.25,
        close_icon_color,
        glyph_z,
        &mut primitives,
        &mut payloads,
    );
    curve_stroke(
        [close_cx + 3.5, close_cy - 3.5],
        [close_cx - 3.5, close_cy + 3.5],
        1.25,
        close_icon_color,
        glyph_z,
        &mut primitives,
        &mut payloads,
    );

    primitives.push(focus_ring(
        desc.rect,
        BAR_RADIUS,
        Token::FOCUS_RING,
        2.0,
        base_z.saturating_add(3),
        state.focused && !disabled,
    ));

    WidgetOutput {
        primitives,
        payloads,
        hit: (!disabled).then(|| {
            HitRegion::new(node, CONTROL_LAYER, u32::from(base_z), desc.rect).with_shape(
                Shape::Rounded {
                    radii: [BAR_RADIUS; 4],
                },
            )
        }),
        a11y: Some(A11yNode::new(Role::Banner, desc.title.clone(), desc.rect).disabled(disabled)),
        focusable: !disabled,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use unbound_math::Rect;

    use crate::title_bar_widget::{emit_title_bar_widget, TitleBarWidgetDesc};
    use crate::{ControlState, PointerPhase};

    #[test]
    fn default_parity_sets_title_and_subtitle() {
        let desc = TitleBarWidgetDesc::default_parity(Rect::new(0.0, 0.0, 320.0, 36.0));
        assert_eq!(desc.title, "Unbound App");
        assert_eq!(desc.subtitle, "Preview");
    }

    #[test]
    fn primitive_count_is_constant_across_24_states() {
        let desc = TitleBarWidgetDesc::default_parity(Rect::new(0.0, 0.0, 320.0, 36.0));
        let mut counts = Vec::with_capacity(24);
        for phase in [
            PointerPhase::Idle,
            PointerPhase::Hovered,
            PointerPhase::Pressed,
        ] {
            for focused in [false, true] {
                for disabled in [false, true] {
                    for selected in [false, true] {
                        let state = ControlState {
                            phase,
                            focused,
                            disabled,
                            selected,
                        };
                        counts.push(emit_title_bar_widget(1, &desc, state).primitives.len());
                    }
                }
            }
        }
        assert_eq!(counts.len(), 24);
        assert!(counts.windows(2).all(|w| w[0] == w[1]), "{counts:?}");
    }
}
