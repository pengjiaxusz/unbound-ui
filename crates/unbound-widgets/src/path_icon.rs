//! 矢量路径图标（`PathIcon`）。
//!
//! 对齐 WinUI 3 `PathIcon`：使用主题前景色渲染确定性矢量菱形与折线路径图元，
//! 保持 24 态恒定图元数。

use accesskit::Role;
use unbound_a11y::A11yNode;
use unbound_icons::PathIconSource;
use unbound_input::{HitRegion, Shape};
use unbound_math::Rect;
use unbound_theme::Token;

use crate::primitive::{curve_stroke, focus_ring, surface};
use crate::switch::CONTROL_LAYER;
use crate::{ControlState, PointerPhase, WidgetOutput};

/// 图标槽位圆角半径（对齐 WinUI `ControlCornerRadius = 4.0`）。
const ICON_RADIUS: f32 = 4.0;
/// 矢量路径描边线宽（逻辑像素）。
const PATH_STROKE_WIDTH: f32 = 1.75;

/// 矢量路径图标描述符。
#[derive(Clone, Debug, PartialEq)]
pub struct PathIconDesc {
    /// 图标外框矩形。
    pub rect: Rect,
    /// 可选自定义 SVG 路径源（供图集渲染管线消费）。
    pub source: Option<PathIconSource>,
    /// 基础绘制顺序键。
    pub z: f32,
}

impl PathIconDesc {
    /// 创建矢量路径图标描述符。
    #[must_use]
    pub fn new(rect: Rect) -> Self {
        Self {
            rect,
            source: None,
            z: 100.0,
        }
    }

    /// 从统一图标源 [`PathIconSource`] 创建矢量路径图标描述符。
    #[must_use]
    pub fn from_source(rect: Rect, source: PathIconSource) -> Self {
        Self {
            rect,
            source: Some(source),
            z: 100.0,
        }
    }

    /// 设置自定义 SVG 路径源。
    #[must_use]
    pub fn with_source(mut self, source: PathIconSource) -> Self {
        self.source = Some(source);
        self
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

/// 发射矢量路径图标图元。
#[must_use]
pub fn emit_path_icon(node: u64, desc: &PathIconDesc, state: ControlState) -> WidgetOutput {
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

    let cx = desc.rect.origin.x + desc.rect.width() * 0.5;
    let cy = desc.rect.origin.y + desc.rect.height() * 0.5;
    let half = desc.rect.width().min(desc.rect.height()).max(0.0) * 0.40625;

    let top = [cx, cy - half];
    let right = [cx + half, cy];
    let bottom = [cx, cy + half];
    let left = [cx - half, cy];
    let mid_left = [cx - half * 0.38, cy];
    let mid_peak = [cx, cy - half * 0.38];
    let mid_right = [cx + half * 0.38, cy];

    let mut primitives = Vec::with_capacity(8);
    let mut payloads = Vec::with_capacity(6);

    primitives.push(surface(desc.rect, ICON_RADIUS, bg, base_z));

    let path_z = base_z.saturating_add(1);
    let segments = [
        (top, right),
        (right, bottom),
        (bottom, left),
        (left, top),
        (mid_left, mid_peak),
        (mid_peak, mid_right),
    ];
    for (start, end) in segments {
        curve_stroke(
            start,
            end,
            PATH_STROKE_WIDTH,
            fg,
            path_z,
            &mut primitives,
            &mut payloads,
        );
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
        payloads,
        hit: (!disabled).then(|| {
            HitRegion::new(node, CONTROL_LAYER, u32::from(base_z), desc.rect).with_shape(
                Shape::Rounded {
                    radii: [ICON_RADIUS; 4],
                },
            )
        }),
        a11y: Some(A11yNode::new(Role::Image, "PathIcon", desc.rect).disabled(disabled)),
        focusable: !disabled,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use unbound_math::Rect;

    use crate::path_icon::{emit_path_icon, PathIconDesc};
    use crate::{ControlState, PointerPhase};

    #[test]
    fn emits_vector_diamond_and_polyline_segments() {
        let desc = PathIconDesc::default_parity(Rect::new(0.0, 0.0, 32.0, 32.0));
        let output = emit_path_icon(1, &desc, ControlState::default());
        assert_eq!(output.payloads.len(), 6);
        assert_eq!(output.primitives.len(), 8);
    }

    #[test]
    fn primitive_count_is_constant_across_24_states() {
        let desc = PathIconDesc::default_parity(Rect::new(0.0, 0.0, 32.0, 32.0));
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
                        counts.push(emit_path_icon(1, &desc, state).primitives.len());
                    }
                }
            }
        }
        assert_eq!(counts.len(), 24);
        assert!(counts.windows(2).all(|w| w[0] == w[1]), "{counts:?}");
    }
}
