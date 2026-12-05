//! 全彩图像图标（`ImageIcon`）。
//!
//! 对齐 WinUI 3 `ImageIcon`：保留全彩图标底框与主题强调色层次标记，
//! 以多色层级与单色 `BitmapIcon` 区分，保持 24 态恒定图元数。

use accesskit::Role;
use unbound_a11y::A11yNode;
use unbound_icons::ImageIconSource;
use unbound_input::{HitRegion, Shape};
use unbound_math::Rect;
use unbound_theme::Token;

use crate::primitive::{focus_ring, outlined, surface};
use crate::switch::CONTROL_LAYER;
use crate::{ControlState, PointerPhase, WidgetOutput};

/// 图标外框圆角半径（对齐 WinUI `ControlCornerRadius = 4.0`）。
const ICON_RADIUS: f32 = 4.0;
/// 内部彩色图层块圆角半径。
const LAYER_RADIUS: f32 = 0.0;

/// 全彩图像图标描述符。
#[derive(Clone, Debug, PartialEq)]
pub struct ImageIconDesc {
    /// 图标外框矩形。
    pub rect: Rect,
    /// 可选全彩图像数据源（供图集/纹理管线消费）。
    pub source: Option<ImageIconSource>,
    /// 基础绘制顺序键。
    pub z: f32,
}

impl ImageIconDesc {
    /// 创建全彩图像图标描述符。
    #[must_use]
    pub fn new(rect: Rect) -> Self {
        Self {
            rect,
            source: None,
            z: 100.0,
        }
    }

    /// 从统一图标源 [`ImageIconSource`] 创建全彩图像图标描述符。
    #[must_use]
    pub fn from_source(rect: Rect, source: ImageIconSource) -> Self {
        Self {
            rect,
            source: Some(source),
            z: 100.0,
        }
    }

    /// 设置基础绘制顺序键。
    #[must_use]
    pub fn with_z(mut self, z: f32) -> Self {
        self.z = z;
        self
    }

    /// 构造标准对等展示示例。
    #[must_use]
    pub fn default_parity(rect: Rect) -> Self {
        Self::new(rect)
    }
}

/// 将浮点深度安全钳制为 `u16`。
fn z_to_u16(z: f32) -> u16 {
    z.clamp(0.0, f32::from(u16::MAX)) as u16
}

/// 发射全彩图像图标图元。
#[must_use]
pub fn emit_image_icon(node: u64, desc: &ImageIconDesc, state: ControlState) -> WidgetOutput {
    let base_z = z_to_u16(desc.z);
    let disabled = state.disabled;
    let hovered = !disabled && state.phase == PointerPhase::Hovered;
    let pressed = !disabled && state.phase == PointerPhase::Pressed;

    let frame_bg = if disabled {
        Token::CONTROL_DISABLED_BG
    } else if state.selected {
        Token::PRIMARY_SOFT
    } else if pressed {
        Token::PRESSED
    } else if hovered {
        Token::CONTROL_HOVER
    } else {
        Token::CARD_BG
    };
    let frame_border = if disabled {
        Token::CONTROL_DISABLED_BORDER
    } else if state.selected {
        Token::PRIMARY
    } else if hovered || pressed {
        Token::INPUT_BORDER_HOVER
    } else {
        Token::CARD_BORDER
    };

    let badge_color = if disabled {
        Token::CONTROL_DISABLED_THUMB
    } else {
        Token::ACCENT
    };
    let primary_layer = if disabled {
        Token::CONTROL_DISABLED_BORDER
    } else {
        Token::PRIMARY
    };
    let secondary_layer = if disabled {
        Token::TEXT_DISABLED
    } else {
        Token::SECONDARY
    };

    let side = desc.rect.width().min(desc.rect.height()).max(0.0);
    let frame_rect = Rect::new(
        desc.rect.origin.x + (desc.rect.width() - side) * 0.5,
        desc.rect.origin.y + (desc.rect.height() - side) * 0.5,
        side,
        side,
    );

    let inset = (side * 0.14).max(2.0);
    let inner_w = (side - inset * 2.0).max(0.0);
    let inner_h = (side - inset * 2.0).max(0.0);
    let ix = frame_rect.origin.x + inset;
    let iy = frame_rect.origin.y + inset;

    let sun_size = (inner_w * 0.28).max(0.0);
    let sun_rect = Rect::new(ix + inner_w * 0.1, iy + inner_h * 0.08, sun_size, sun_size);

    let left_band = Rect::new(
        ix,
        iy + inner_h * 0.54,
        inner_w * 0.64,
        inner_h * 0.46,
    );
    let right_band = Rect::new(
        ix + inner_w * 0.42,
        iy + inner_h * 0.4,
        inner_w * 0.58,
        inner_h * 0.6,
    );

    let mut primitives = Vec::with_capacity(5);
    primitives.push(outlined(
        frame_rect,
        ICON_RADIUS,
        frame_bg,
        frame_border,
        1.0,
        0.0,
        base_z,
    ));
    primitives.push(surface(
        sun_rect,
        sun_size * 0.5,
        badge_color,
        base_z.saturating_add(1),
    ));
    primitives.push(surface(
        left_band,
        LAYER_RADIUS,
        primary_layer,
        base_z.saturating_add(1),
    ));
    primitives.push(surface(
        right_band,
        LAYER_RADIUS,
        secondary_layer,
        base_z.saturating_add(2),
    ));
    primitives.push(focus_ring(
        desc.rect,
        ICON_RADIUS,
        Token::FOCUS_RING,
        2.0,
        base_z.saturating_add(3),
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
        a11y: Some(A11yNode::new(Role::Image, "ImageIcon", desc.rect).disabled(disabled)),
        focusable: !disabled,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use unbound_math::Rect;
    use unbound_theme::Token;

    use crate::image_icon::{emit_image_icon, ImageIconDesc};
    use crate::{ControlState, PointerPhase};

    #[test]
    fn uses_distinct_accent_and_primary_tokens_for_layered_icon() {
        let desc = ImageIconDesc::default_parity(Rect::new(0.0, 0.0, 32.0, 32.0));
        let output = emit_image_icon(1, &desc, ControlState::default());
        assert_eq!(
            output.primitives[1].fill_token_or_uv,
            u32::from(Token::ACCENT.raw())
        );
        assert_eq!(
            output.primitives[2].fill_token_or_uv,
            u32::from(Token::PRIMARY.raw())
        );
        assert_eq!(
            output.primitives[3].fill_token_or_uv,
            u32::from(Token::SECONDARY.raw())
        );
    }

    #[test]
    fn primitive_count_is_constant_across_24_states() {
        let desc = ImageIconDesc::default_parity(Rect::new(0.0, 0.0, 32.0, 32.0));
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
                        counts.push(emit_image_icon(1, &desc, state).primitives.len());
                    }
                }
            }
        }
        assert_eq!(counts.len(), 24);
        assert!(counts.windows(2).all(|w| w[0] == w[1]), "{counts:?}");
    }
}
