//! 字体图标（`FontIcon`）。
//!
//! 对齐 WinUI 3 `FontIcon`：独立于位图 `IconDesc`，支持系统符号字体（Windows 运行时
//! DirectWrite `Segoe Fluent Icons`）、自定义字体族、双层叠色字形与确定性内置矢量回退，
//! 在 24 态下维持恒定图元数。

use accesskit::Role;
use unbound_a11y::A11yNode;
use unbound_icons::{FluentIcon, FontIconSource, IconLayerColor};
use unbound_input::{HitRegion, Shape};
use unbound_math::{Rect, Vec2};
use unbound_text::GlyphQuad;
use unbound_theme::Token;

use crate::primitive::{focus_ring, glyphs as emit_glyphs, surface};
use crate::switch::CONTROL_LAYER;
use crate::{ControlState, PointerPhase, WidgetOutput};

/// 图标槽位圆角半径（对齐 WinUI `ControlCornerRadius = 4.0`）。
const ICON_RADIUS: f32 = 4.0;
/// 默认字体图标字号（逻辑像素）。
const DEFAULT_FONT_SIZE: f32 = 20.0;

/// 字体图标描述符。
#[derive(Clone, Debug, PartialEq)]
pub struct FontIconDesc {
    /// 图标外框矩形。
    pub rect: Rect,
    /// 字体图标源（字形码位、字体族、可选叠色层与确定性矢量回退）。
    pub source: FontIconSource,
    /// 图标逻辑字号。
    pub font_size: f32,
    /// 基础绘制顺序键。
    pub z: f32,
}

impl FontIconDesc {
    /// 以系统符号字体字形构造字体图标描述符。
    #[must_use]
    pub fn new(rect: Rect, glyph: &'static str) -> Self {
        Self {
            rect,
            source: FontIconSource::system(glyph).with_fallback(FluentIcon::AllApps),
            font_size: DEFAULT_FONT_SIZE,
            z: 100.0,
        }
    }

    /// 从完整 [`FontIconSource`] 构造字体图标描述符。
    #[must_use]
    pub fn from_source(rect: Rect, source: FontIconSource) -> Self {
        let font_size = source.font_size.unwrap_or(DEFAULT_FONT_SIZE).max(1.0);
        Self {
            rect,
            source,
            font_size,
            z: 100.0,
        }
    }

    /// 设置图标逻辑字号（最小钳制为 `1.0`）。
    #[must_use]
    pub fn with_font_size(mut self, font_size: f32) -> Self {
        self.font_size = font_size.max(1.0);
        self.source.font_size = Some(self.font_size);
        self
    }

    /// 设置字体不可用时的确定性矢量回退图标。
    #[must_use]
    pub fn with_fallback(mut self, fallback: FluentIcon) -> Self {
        self.source = self.source.with_fallback(fallback);
        self
    }

    /// 追加叠加字形层（用于 Windows 双层叠色字体图标）。
    #[must_use]
    pub fn with_overlay(mut self, glyph: &'static str, color: IconLayerColor) -> Self {
        self.source = self.source.with_overlay(glyph, color);
        self
    }

    /// 设置基础绘制顺序键。
    #[must_use]
    pub fn with_z(mut self, z: f32) -> Self {
        self.z = z;
        self
    }

    /// 构造标准对等展示示例（AllApps `U+E71D`，字号 `20.0`）。
    #[must_use]
    pub fn default_parity(rect: Rect) -> Self {
        Self::new(rect, "\u{E71D}")
            .with_font_size(DEFAULT_FONT_SIZE)
            .with_fallback(FluentIcon::AllApps)
    }
}

/// 将浮点深度安全钳制为 `u16`。
fn z_to_u16(z: f32) -> u16 {
    z.clamp(0.0, f32::from(u16::MAX)) as u16
}

/// 发射字体图标图元（不含字形塑形回调，保持 24 态恒定图元数）。
#[must_use]
pub fn emit_font_icon(node: u64, desc: &FontIconDesc, state: ControlState) -> WidgetOutput {
    emit_font_icon_with_shaper(node, desc, state, |_, _, _| Vec::new())
}

/// 发射字体图标图元，并通过外部字形塑形回调绘制主字形及叠加层。
#[must_use]
pub fn emit_font_icon_with_shaper<F: FnMut(&str, Vec2, f32) -> Vec<GlyphQuad>>(
    node: u64,
    desc: &FontIconDesc,
    state: ControlState,
    mut shape: F,
) -> WidgetOutput {
    let base_z = z_to_u16(desc.z);
    let disabled = state.disabled;
    let hovered = !disabled && state.phase == PointerPhase::Hovered;
    let pressed = !disabled && state.phase == PointerPhase::Pressed;

    let bg = if disabled {
        Token::NONE
    } else if state.selected {
        Token::PRIMARY_SOFT
    } else if pressed {
        Token::PRESSED
    } else if hovered {
        Token::HOVER
    } else {
        Token::NONE
    };
    let fg = if disabled {
        Token::TEXT_DISABLED
    } else if state.selected {
        Token::PRIMARY
    } else {
        Token::TEXT_PRIMARY
    };
    let accent = if disabled {
        Token::TEXT_DISABLED
    } else {
        Token::ACCENT
    };

    let mut primitives = Vec::with_capacity(4);
    let mut payloads = Vec::new();

    primitives.push(surface(desc.rect, ICON_RADIUS, bg, base_z));

    let font_size = desc.font_size.max(1.0);
    let origin = Vec2::new(
        desc.rect.origin.x + (desc.rect.width() - font_size).max(0.0) * 0.5,
        desc.rect.origin.y + ((desc.rect.height() - font_size).max(0.0) * 0.5 - 2.0).max(0.0),
    );
    let quads = shape(desc.source.glyph.as_ref(), origin, font_size);
    emit_glyphs(
        &quads,
        fg,
        base_z.saturating_add(1),
        &mut primitives,
        &mut payloads,
    );

    for (idx, overlay) in desc.source.overlay_layers.iter().enumerate() {
        let ov_quads = shape(overlay.glyph.as_ref(), origin, font_size);
        let ov_color = match overlay.color {
            IconLayerColor::Foreground => fg,
            IconLayerColor::Accent => accent,
            IconLayerColor::Token(tok) => {
                if disabled {
                    Token::TEXT_DISABLED
                } else {
                    tok
                }
            }
        };
        emit_glyphs(
            &ov_quads,
            ov_color,
            base_z.saturating_add(2 + idx as u16),
            &mut primitives,
            &mut payloads,
        );
    }

    primitives.push(focus_ring(
        desc.rect,
        ICON_RADIUS,
        Token::FOCUS_RING,
        2.0,
        base_z.saturating_add(4),
        state.focused && !disabled,
    ));

    WidgetOutput {
        primitives,
        payloads,
        hit: (!disabled).then(|| {
            HitRegion::new(node, CONTROL_LAYER, u32::from(base_z), desc.rect).with_shape(
                Shape::Rounded {
                    radii: [ICON_RADIUS; 4],
                },
            )
        }),
        a11y: Some(A11yNode::new(Role::Image, "FontIcon", desc.rect).disabled(disabled)),
        focusable: !disabled,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use unbound_math::Rect;

    use crate::font_icon::{FontIconDesc, emit_font_icon};
    use crate::{ControlState, PointerPhase};

    #[test]
    fn default_parity_uses_all_apps_glyph() {
        let desc = FontIconDesc::default_parity(Rect::new(0.0, 0.0, 32.0, 32.0));
        assert_eq!(desc.source.glyph.as_ref(), "\u{E71D}");
        assert_eq!(desc.font_size, 20.0);
    }

    #[test]
    fn primitive_count_is_constant_across_24_states() {
        let desc = FontIconDesc::default_parity(Rect::new(0.0, 0.0, 32.0, 32.0));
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
                        counts.push(emit_font_icon(1, &desc, state).primitives.len());
                    }
                }
            }
        }
        assert_eq!(counts.len(), 24);
        assert!(counts.windows(2).all(|w| w[0] == w[1]), "{counts:?}");
    }
}
