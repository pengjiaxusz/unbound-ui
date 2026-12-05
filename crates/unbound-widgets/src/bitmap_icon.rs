//! 位图图标（`BitmapIcon`）。
//!
//! 对齐 WinUI 3 `BitmapIcon`：默认以单色模式（`monochrome: true`）使用主题前景色
//! 渲染确定性栅格图标几何块，并支持非单色模式切换，保持 24 态恒定图元数。

use accesskit::Role;
use unbound_a11y::A11yNode;
use unbound_icons::BitmapIconSource;
use unbound_input::{HitRegion, Shape};
use unbound_math::Rect;
use unbound_theme::Token;

use crate::primitive::{focus_ring, surface};
use crate::switch::CONTROL_LAYER;
use crate::{ControlState, PointerPhase, WidgetOutput};

/// 图标槽位圆角半径（对齐 WinUI `ControlCornerRadius = 4.0`）。
const ICON_RADIUS: f32 = 4.0;
/// 位图像素块直角圆角半径（保持锐利栅格边缘）。
const PIXEL_RADIUS: f32 = 0.0;

/// 位图图标描述符。
#[derive(Clone, Debug, PartialEq)]
pub struct BitmapIconDesc {
    /// 图标外框矩形。
    pub rect: Rect,
    /// 是否以单色主题前景色渲染（`ShowAsMonochrome`）。
    pub monochrome: bool,
    /// 可选真实位图数据源（供图集/纹理管线消费）。
    pub source: Option<BitmapIconSource>,
    /// 基础绘制顺序键。
    pub z: f32,
}

impl BitmapIconDesc {
    /// 创建位图图标描述符（默认单色模式）。
    #[must_use]
    pub fn new(rect: Rect) -> Self {
        Self {
            rect,
            monochrome: true,
            source: None,
            z: 100.0,
        }
    }

    /// 从统一图标源 [`BitmapIconSource`] 创建位图图标描述符。
    #[must_use]
    pub fn from_source(rect: Rect, source: BitmapIconSource) -> Self {
        let monochrome = source.show_as_monochrome;
        Self {
            rect,
            monochrome,
            source: Some(source),
            z: 100.0,
        }
    }

    /// 设置单色渲染开关。
    #[must_use]
    pub fn with_monochrome(mut self, monochrome: bool) -> Self {
        self.monochrome = monochrome;
        self
    }

    /// 设置基础绘制顺序键。
    #[must_use]
    pub fn with_z(mut self, z: f32) -> Self {
        self.z = z;
        self
    }

    /// 构造标准对等展示示例（单色模式 `monochrome: true`）。
    #[must_use]
    pub fn default_parity(rect: Rect) -> Self {
        Self::new(rect).with_monochrome(true)
    }
}

/// 将浮点深度安全钳制为 `u16`。
fn z_to_u16(z: f32) -> u16 {
    z.clamp(0.0, f32::from(u16::MAX)) as u16
}

/// 发射位图图标图元。
#[must_use]
pub fn emit_bitmap_icon(node: u64, desc: &BitmapIconDesc, state: ControlState) -> WidgetOutput {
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
    let mono_fg = if disabled {
        Token::TEXT_DISABLED
    } else if state.selected {
        Token::PRIMARY
    } else {
        Token::TEXT_PRIMARY
    };

    let cell_colors = if desc.monochrome {
        [mono_fg, mono_fg, mono_fg, mono_fg]
    } else if disabled {
        [
            Token::TEXT_DISABLED,
            Token::TEXT_DISABLED,
            Token::TEXT_DISABLED,
            Token::TEXT_DISABLED,
        ]
    } else {
        [
            Token::PRIMARY,
            Token::SECONDARY,
            Token::ACCENT,
            Token::SUCCESS,
        ]
    };

    let side = desc.rect.width().min(desc.rect.height()).max(0.0);
    let glyph_side = side;
    let gx = desc.rect.origin.x + (desc.rect.width() - glyph_side) * 0.5;
    let gy = desc.rect.origin.y + (desc.rect.height() - glyph_side) * 0.5;
    let gap = 0.0;
    let cell = ((glyph_side - gap) * 0.5).max(0.0);

    let cells = [
        Rect::new(gx, gy, cell, cell),
        Rect::new(gx + cell + gap, gy, cell, cell),
        Rect::new(gx, gy + cell + gap, cell, cell),
        Rect::new(gx + cell + gap, gy + cell + gap, cell, cell),
    ];

    let mut primitives = Vec::with_capacity(6);
    primitives.push(surface(desc.rect, ICON_RADIUS, bg, base_z));

    let cell_z = base_z.saturating_add(1);
    for (cell_rect, color) in cells.iter().zip(cell_colors.iter()) {
        primitives.push(surface(*cell_rect, PIXEL_RADIUS, *color, cell_z));
    }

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
        payloads: Vec::new(),
        hit: (!disabled).then(|| {
            HitRegion::new(node, CONTROL_LAYER, u32::from(base_z), desc.rect).with_shape(
                Shape::Rounded {
                    radii: [ICON_RADIUS; 4],
                },
            )
        }),
        a11y: Some(A11yNode::new(Role::Image, "BitmapIcon", desc.rect).disabled(disabled)),
        focusable: !disabled,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use unbound_math::Rect;
    use unbound_theme::Token;

    use crate::bitmap_icon::{emit_bitmap_icon, BitmapIconDesc};
    use crate::{ControlState, PointerPhase};

    #[test]
    fn monochrome_switches_between_primary_and_disabled_tokens() {
        let desc = BitmapIconDesc::default_parity(Rect::new(0.0, 0.0, 32.0, 32.0));
        assert!(desc.monochrome);

        let enabled = emit_bitmap_icon(1, &desc, ControlState::default());
        assert_eq!(
            enabled.primitives[1].fill_token_or_uv,
            u32::from(Token::TEXT_PRIMARY.raw())
        );

        let disabled = emit_bitmap_icon(
            1,
            &desc,
            ControlState {
                disabled: true,
                ..ControlState::default()
            },
        );
        assert_eq!(
            disabled.primitives[1].fill_token_or_uv,
            u32::from(Token::TEXT_DISABLED.raw())
        );
    }

    #[test]
    fn primitive_count_is_constant_across_24_states() {
        let desc = BitmapIconDesc::default_parity(Rect::new(0.0, 0.0, 32.0, 32.0));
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
                        counts.push(emit_bitmap_icon(1, &desc, state).primitives.len());
                    }
                }
            }
        }
        assert_eq!(counts.len(), 24);
        assert!(counts.windows(2).all(|w| w[0] == w[1]), "{counts:?}");
    }
}
