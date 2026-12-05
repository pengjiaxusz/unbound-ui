//! 符号字体图标（`SymbolIcon`）。
//!
//! 对齐 WinUI 3 `SymbolIcon`：基于 Fluent 符号字体码位（如 Settings `U+E713`）
//! 居中绘制单色主题图标字形，保持 24 态恒定图元数。

use accesskit::Role;
use unbound_a11y::A11yNode;
use unbound_icons::{Symbol, SymbolIconSource};
use unbound_input::{HitRegion, Shape};
use unbound_math::{Rect, Vec2};
use unbound_text::GlyphQuad;
use unbound_theme::Token;

use crate::primitive::{focus_ring, glyphs as emit_glyphs, surface};
use crate::switch::CONTROL_LAYER;
use crate::{ControlState, PointerPhase, WidgetOutput};

/// 图标槽位圆角半径（对齐 WinUI `ControlCornerRadius = 4.0`）。
const ICON_RADIUS: f32 = 4.0;
/// 默认符号图标字号（逻辑像素）。
const DEFAULT_FONT_SIZE: f32 = 20.0;

/// 符号图标描述符。
#[derive(Clone, Debug, PartialEq)]
pub struct SymbolIconDesc {
    /// 图标外框矩形。
    pub rect: Rect,
    /// 符号字体字形字符串（如 `"\u{E713}"`）。
    pub glyph: String,
    /// 图标字号（逻辑像素）。
    pub font_size: f32,
    /// 基础绘制顺序键。
    pub z: f32,
}

impl SymbolIconDesc {
    /// 从类型化 [`Symbol`] 枚举创建符号图标描述符。
    #[must_use]
    pub fn from_symbol(rect: Rect, symbol: Symbol) -> Self {
        Self::new(rect, symbol.glyph())
    }

    /// 从统一图标源 [`SymbolIconSource`] 创建符号图标描述符。
    #[must_use]
    pub fn from_source(rect: Rect, source: SymbolIconSource) -> Self {
        Self {
            rect,
            glyph: source.symbol.glyph().to_string(),
            font_size: source.font_size.unwrap_or(DEFAULT_FONT_SIZE).max(1.0),
            z: 100.0,
        }
    }

    /// 创建符号图标描述符。
    #[must_use]
    pub fn new(rect: Rect, glyph: impl Into<String>) -> Self {
        Self {
            rect,
            glyph: glyph.into(),
            font_size: DEFAULT_FONT_SIZE,
            z: 100.0,
        }
    }

    /// 设置图标字号（最小钳制为 `1.0`）。
    #[must_use]
    pub fn with_font_size(mut self, font_size: f32) -> Self {
        self.font_size = font_size.max(1.0);
        self
    }

    /// 设置基础绘制顺序键。
    #[must_use]
    pub fn with_z(mut self, z: f32) -> Self {
        self.z = z;
        self
    }

    /// 构造标准对等展示示例（Settings 图标 `"\u{E713}"`，字号 `20.0`）。
    #[must_use]
    pub fn default_parity(rect: Rect) -> Self {
        Self::new(rect, "\u{E713}").with_font_size(DEFAULT_FONT_SIZE)
    }
}

/// 将浮点深度安全钳制为 `u16`。
fn z_to_u16(z: f32) -> u16 {
    z.clamp(0.0, f32::from(u16::MAX)) as u16
}

/// 发射符号图标图元（不含字形塑形）。
#[must_use]
pub fn emit_symbol_icon(node: u64, desc: &SymbolIconDesc, state: ControlState) -> WidgetOutput {
    emit_symbol_icon_with_shaper(node, desc, state, |_, _, _| Vec::new())
}

/// 发射符号图标图元，并通过外部字形塑形回调绘制符号字形。
#[must_use]
pub fn emit_symbol_icon_with_shaper<F: FnMut(&str, Vec2, f32) -> Vec<GlyphQuad>>(
    node: u64,
    desc: &SymbolIconDesc,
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

    let mut primitives = Vec::with_capacity(2);
    let mut payloads = Vec::new();

    primitives.push(surface(desc.rect, ICON_RADIUS, bg, base_z));

    let font_size = desc.font_size.max(1.0);
    let origin = Vec2::new(
        desc.rect.origin.x + (desc.rect.width() - font_size).max(0.0) * 0.5,
        desc.rect.origin.y + ((desc.rect.height() - font_size).max(0.0) * 0.5 - 4.0).max(0.0),
    );
    let quads = shape(&desc.glyph, origin, font_size);
    emit_glyphs(
        &quads,
        fg,
        base_z.saturating_add(1),
        &mut primitives,
        &mut payloads,
    );

    primitives.push(focus_ring(
        desc.rect,
        ICON_RADIUS,
        Token::FOCUS_RING,
        2.0,
        base_z.saturating_add(2),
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
        a11y: Some(A11yNode::new(Role::Image, "SymbolIcon", desc.rect).disabled(disabled)),
        focusable: !disabled,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use unbound_math::Rect;

    use crate::symbol_icon::{emit_symbol_icon, SymbolIconDesc};
    use crate::{ControlState, PointerPhase};

    #[test]
    fn default_parity_uses_settings_glyph_and_size_20() {
        let desc = SymbolIconDesc::default_parity(Rect::new(0.0, 0.0, 32.0, 32.0));
        assert_eq!(desc.glyph, "\u{E713}");
        assert_eq!(desc.font_size, 20.0);
    }

    #[test]
    fn primitive_count_is_constant_across_24_states() {
        let desc = SymbolIconDesc::default_parity(Rect::new(0.0, 0.0, 32.0, 32.0));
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
                        counts.push(emit_symbol_icon(1, &desc, state).primitives.len());
                    }
                }
            }
        }
        assert_eq!(counts.len(), 24);
        assert!(counts.windows(2).all(|w| w[0] == w[1]), "{counts:?}");
    }
}
