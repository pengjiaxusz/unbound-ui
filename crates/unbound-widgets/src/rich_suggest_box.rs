//! 富文本自动建议框（`RichSuggestBox`）。
//!
//! 对齐 Windows Community Toolkit 8.2 `RichSuggestBox`：
//! 提供支持前缀触发（如 `@`）的富文本输入外框、底边强调条与占位提示文本，
//! 并在 24 态下维持恒定图元数。

use accesskit::Role;
use unbound_a11y::A11yNode;
use unbound_input::{CursorKind, HitRegion, Shape};
use unbound_math::{Rect, Vec2};
use unbound_text::GlyphQuad;
use unbound_theme::Token;

use crate::primitive::{focus_ring, glyphs as emit_glyphs, outlined, surface};
use crate::switch::CONTROL_LAYER;
use crate::{ControlState, PointerPhase, WidgetOutput};

/// 输入框外框圆角半径（对齐 WinUI `ControlCornerRadius = 4.0`）。
const BOX_RADIUS: f32 = 4.0;
/// 底边强调线直角圆角半径（`0.0`）。
const LINE_RADIUS: f32 = 0.0;
/// 输入框水平内边距（逻辑像素）。
const BOX_PADDING_X: f32 = 10.0;
/// 文本字号（逻辑像素）。
const INPUT_FONT_SIZE: f32 = 13.0;

/// 富文本自动建议框的纯数据描述符。
#[derive(Clone, Debug, PartialEq)]
pub struct RichSuggestBoxDesc {
    /// 输入框外框矩形。
    pub rect: Rect,
    /// 当前输入正文文本。
    pub text: String,
    /// 输入为空时的占位提示文本。
    pub placeholder: String,
    /// 自动建议触发前缀（默认 `"@"`）。
    pub prefix: String,
    /// 无障碍名称。
    pub label: String,
    /// 基础绘制顺序键。
    pub z: f32,
}

impl RichSuggestBoxDesc {
    /// 创建指定外框与占位文本的富文本自动建议框描述符。
    #[must_use]
    pub fn new(rect: Rect, placeholder: impl Into<String>) -> Self {
        Self {
            rect,
            text: String::new(),
            placeholder: placeholder.into(),
            prefix: "@".to_owned(),
            label: "RichSuggestBox".to_owned(),
            z: 710.0,
        }
    }

    /// 设置当前输入文本。
    #[must_use]
    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }

    /// 设置自动建议触发前缀。
    #[must_use]
    pub fn with_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = prefix.into();
        self
    }

    /// 设置基础绘制顺序键。
    #[must_use]
    pub const fn with_z(mut self, z: f32) -> Self {
        self.z = z;
        self
    }

    /// 返回当前应展示的文本切片（正文非空时显示正文，否则显示占位文本）。
    #[must_use]
    pub fn display_text(&self) -> &str {
        if self.text.is_empty() {
            &self.placeholder
        } else {
            &self.text
        }
    }

    /// 与 WinUI 3 WCT `RichSuggestBox` 对齐的默认样例描述符。
    #[must_use]
    pub fn default_parity(rect: Rect) -> Self {
        Self::new(rect, "Type @ to mention...")
    }
}

/// 将浮点深度安全钳制为 `u16`。
fn z_to_u16(z: f32) -> u16 {
    z.clamp(0.0, f32::from(u16::MAX)) as u16
}

/// 发射富文本自动建议框图元（不含文本字形塑形）。
#[must_use]
pub fn emit_rich_suggest_box(
    node: u64,
    desc: &RichSuggestBoxDesc,
    state: ControlState,
) -> WidgetOutput {
    emit_rich_suggest_box_with_shaper(node, desc, state, |_, _, _| Vec::new())
}

/// 发射富文本自动建议框图元，并通过外部字形塑形回调绘制输入或占位文本。
#[must_use]
pub fn emit_rich_suggest_box_with_shaper<F: FnMut(&str, Vec2, f32) -> Vec<GlyphQuad>>(
    node: u64,
    desc: &RichSuggestBoxDesc,
    state: ControlState,
    mut shape: F,
) -> WidgetOutput {
    let base_z = z_to_u16(desc.z);
    let disabled = state.disabled;
    let hovered = !disabled && state.phase == PointerPhase::Hovered;
    let pressed = !disabled && state.phase == PointerPhase::Pressed;
    let is_placeholder = desc.text.is_empty();

    let bg = if disabled {
        Token::CONTROL_DISABLED_BG
    } else if pressed {
        Token::PRESSED
    } else if hovered {
        Token::CONTROL_HOVER
    } else {
        Token::INPUT_BG
    };
    let border = if disabled {
        Token::CONTROL_DISABLED_BORDER
    } else if state.focused || state.selected {
        Token::PRIMARY
    } else if hovered || pressed {
        Token::INPUT_BORDER_HOVER
    } else {
        Token::CONTROL_STROKE
    };
    let bottom_stroke = if disabled {
        Token::CONTROL_DISABLED_BORDER
    } else if state.focused || state.selected {
        Token::PRIMARY
    } else {
        Token::CONTROL_STROKE_STRONG
    };
    let text_color = if disabled {
        Token::TEXT_DISABLED
    } else if is_placeholder {
        Token::TEXT_SECONDARY
    } else {
        Token::TEXT_PRIMARY
    };

    let mut primitives = Vec::with_capacity(3);
    let mut payloads = Vec::new();

    primitives.push(outlined(
        desc.rect,
        BOX_RADIUS,
        bg,
        border,
        1.0,
        0.0,
        base_z,
    ));

    // WinUI 风格输入框底边强调线（聚焦时加粗为 2px 主题色）。
    let line_h = if state.focused && !disabled { 2.0 } else { 1.0 };
    primitives.push(surface(
        Rect::new(
            desc.rect.origin.x + 2.0,
            desc.rect.origin.y + desc.rect.height() - line_h,
            (desc.rect.width() - 4.0).max(0.0),
            line_h,
        ),
        LINE_RADIUS,
        bottom_stroke,
        base_z.saturating_add(1),
    ));

    let origin = Vec2::new(
        desc.rect.origin.x + BOX_PADDING_X,
        desc.rect.origin.y + (desc.rect.height() - INPUT_FONT_SIZE).max(0.0) * 0.5,
    );
    let quads = shape(desc.display_text(), origin, INPUT_FONT_SIZE);
    emit_glyphs(
        &quads,
        text_color,
        base_z.saturating_add(2),
        &mut primitives,
        &mut payloads,
    );

    primitives.push(focus_ring(
        desc.rect,
        BOX_RADIUS,
        Token::FOCUS_RING,
        2.0,
        base_z.saturating_add(4),
        state.focused && !disabled,
    ));

    WidgetOutput {
        primitives,
        payloads,
        hit: (!disabled).then(|| {
            HitRegion::new(node, CONTROL_LAYER, u32::from(base_z), desc.rect)
                .with_shape(Shape::Rounded {
                    radii: [BOX_RADIUS; 4],
                })
                .with_cursor(CursorKind::Text)
        }),
        a11y: Some(
            A11yNode::new(Role::TextInput, desc.label.clone(), desc.rect).disabled(disabled),
        ),
        focusable: !disabled,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use unbound_math::Rect;

    use crate::rich_suggest_box::{emit_rich_suggest_box, RichSuggestBoxDesc};
    use crate::{ControlState, PointerPhase};

    #[test]
    fn default_parity_shows_mention_placeholder() {
        let desc = RichSuggestBoxDesc::default_parity(Rect::new(0.0, 0.0, 220.0, 36.0));
        assert_eq!(desc.display_text(), "Type @ to mention...");
        assert_eq!(desc.prefix, "@");
    }

    #[test]
    fn primitive_count_is_constant_across_24_states() {
        let desc = RichSuggestBoxDesc::default_parity(Rect::new(0.0, 0.0, 220.0, 36.0));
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
                        counts.push(emit_rich_suggest_box(1, &desc, state).primitives.len());
                    }
                }
            }
        }
        assert_eq!(counts.len(), 24);
        assert!(counts.windows(2).all(|w| w[0] == w[1]), "{counts:?}");
    }
}
