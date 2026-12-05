//! 动态矢量图标（`AnimatedIcon`）。
//!
//! 对齐 WinUI 3 `AnimatedIcon`：以静止关键帧形式呈现 3 条水平菜单/方向矢量线，
//! 随交互状态切换主题色令牌，并在 24 态下维持恒定图元数。

use accesskit::Role;
use unbound_a11y::A11yNode;
use unbound_icons::{AnimatedIconPreset, AnimatedIconSource};
use unbound_input::{CursorKind, HitRegion, Shape};
use unbound_math::Rect;
use unbound_theme::Token;

use crate::primitive::{curve_stroke, focus_ring, outlined};
use crate::switch::CONTROL_LAYER;
use crate::{ControlState, PointerPhase, WidgetOutput};

/// 图标容器圆角半径（对齐 WinUI `ControlCornerRadius = 4.0`）。
const ICON_RADIUS: f32 = 4.0;
/// 矢量线条粗细（逻辑像素）。
const STROKE_THICKNESS: f32 = 1.75;

/// 动态矢量图标描述符。
#[derive(Clone, Debug, PartialEq)]
pub struct AnimatedIconDesc {
    /// 图标外框矩形。
    pub rect: Rect,
    /// 动画预设种类。
    pub preset: AnimatedIconPreset,
    /// 关键帧插值进度（`0.0..=1.0`）。
    pub progress: f32,
    /// 是否遵守系统减少动态效果（降级为静态关键帧）。
    pub reduced_motion: bool,
    /// 基础绘制顺序键。
    pub z: f32,
}

impl AnimatedIconDesc {
    /// 创建动态矢量图标描述符。
    #[must_use]
    pub fn new(rect: Rect) -> Self {
        Self {
            rect,
            preset: AnimatedIconPreset::MenuToBack,
            progress: 0.0,
            reduced_motion: false,
            z: 100.0,
        }
    }

    /// 从统一图标源 [`AnimatedIconSource`] 创建动态图标描述符。
    #[must_use]
    pub fn from_source(rect: Rect, source: AnimatedIconSource) -> Self {
        Self {
            rect,
            preset: source.preset,
            progress: source.progress.clamp(0.0, 1.0),
            reduced_motion: source.reduced_motion,
            z: 100.0,
        }
    }

    /// 设置动画预设种类。
    #[must_use]
    pub const fn with_preset(mut self, preset: AnimatedIconPreset) -> Self {
        self.preset = preset;
        self
    }

    /// 设置减少动态效果降级标志。
    #[must_use]
    pub const fn with_reduced_motion(mut self, reduced_motion: bool) -> Self {
        self.reduced_motion = reduced_motion;
        self
    }

    /// 设置关键帧插值进度（自动钳制到 `0.0..=1.0`）。
    #[must_use]
    pub fn with_progress(mut self, progress: f32) -> Self {
        self.progress = progress.clamp(0.0, 1.0);
        self
    }

    /// 设置基础绘制顺序键。
    #[must_use]
    pub fn with_z(mut self, z: f32) -> Self {
        self.z = z;
        self
    }

    /// 构造标准对等展示示例（静止首帧 `progress = 0.0`）。
    #[must_use]
    pub fn default_parity(rect: Rect) -> Self {
        Self::new(rect).with_progress(0.0)
    }
}

/// 将浮点深度安全钳制为 `u16`。
fn z_to_u16(z: f32) -> u16 {
    z.clamp(0.0, f32::from(u16::MAX)) as u16
}

/// 发射动态矢量图标图元（3 条矢量线 + 背景容器 + 焦点环）。
#[must_use]
pub fn emit_animated_icon(
    node: u64,
    desc: &AnimatedIconDesc,
    state: ControlState,
) -> WidgetOutput {
    let base_z = z_to_u16(desc.z);
    let disabled = state.disabled;
    let hovered = !disabled && state.phase == PointerPhase::Hovered;
    let pressed = !disabled && state.phase == PointerPhase::Pressed;

    let bg = if disabled {
        Token::CONTROL_DISABLED_BG
    } else if state.selected {
        Token::PRIMARY_SOFT
    } else if pressed {
        Token::PRESSED
    } else if hovered {
        Token::CONTROL_HOVER
    } else {
        Token::CONTROL_FILL
    };
    let border = if disabled {
        Token::CONTROL_DISABLED_BORDER
    } else if state.selected {
        Token::PRIMARY
    } else if hovered || pressed {
        Token::INPUT_BORDER_HOVER
    } else {
        Token::CONTROL_STROKE
    };
    let stroke_color = if disabled {
        Token::TEXT_DISABLED
    } else if state.selected || pressed {
        Token::PRIMARY
    } else if hovered {
        Token::PRIMARY_HOVER
    } else {
        Token::TEXT_PRIMARY
    };

    let mut primitives = Vec::with_capacity(5);
    let mut payloads = Vec::new();

    let _ = (bg, border);
    primitives.push(outlined(
        desc.rect,
        ICON_RADIUS,
        Token::NONE,
        Token::NONE,
        0.0,
        0.0,
        base_z,
    ));

    let cx = desc.rect.origin.x + desc.rect.width() * 0.5;
    let cy = desc.rect.origin.y + desc.rect.height() * 0.5;
    let half_w = (desc.rect.width() * 0.28).max(4.0);
    let step_y = (desc.rect.height() * 0.18).max(3.0);
    let eff = AnimatedIconSource::new(desc.preset, desc.progress).with_reduced_motion(desc.reduced_motion).effective_progress(false);
    let shift = eff * (half_w * 0.35);
    let glyph_z = base_z.saturating_add(1);

    // 上、中、下 3 条水平菜单/方向矢量线，随关键帧进度微调端点。
    curve_stroke(
        [cx - half_w + shift, cy - step_y],
        [cx + half_w, cy - step_y],
        STROKE_THICKNESS,
        stroke_color,
        glyph_z,
        &mut primitives,
        &mut payloads,
    );
    curve_stroke(
        [cx - half_w, cy],
        [cx + half_w, cy],
        STROKE_THICKNESS,
        stroke_color,
        glyph_z,
        &mut primitives,
        &mut payloads,
    );
    curve_stroke(
        [cx - half_w + shift, cy + step_y],
        [cx + half_w, cy + step_y],
        STROKE_THICKNESS,
        stroke_color,
        glyph_z,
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
            HitRegion::new(node, CONTROL_LAYER, u32::from(base_z), desc.rect)
                .with_shape(Shape::Rounded {
                    radii: [ICON_RADIUS; 4],
                })
                .with_cursor(CursorKind::Pointer)
        }),
        a11y: Some(A11yNode::new(Role::Button, "AnimatedIcon", desc.rect).disabled(disabled)),
        focusable: !disabled,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use unbound_math::Rect;

    use crate::animated_icon::{emit_animated_icon, AnimatedIconDesc};
    use crate::{ControlState, PointerPhase};

    #[test]
    fn default_parity_emits_three_vector_lines() {
        let desc = AnimatedIconDesc::default_parity(Rect::new(0.0, 0.0, 36.0, 36.0));
        let output = emit_animated_icon(1, &desc, ControlState::default());
        assert_eq!(output.primitives.len(), 5);
        assert_eq!(output.payloads.len(), 3);
    }

    #[test]
    fn primitive_count_is_constant_across_24_states() {
        let desc = AnimatedIconDesc::default_parity(Rect::new(0.0, 0.0, 36.0, 36.0));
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
                        counts.push(emit_animated_icon(1, &desc, state).primitives.len());
                    }
                }
            }
        }
        assert_eq!(counts.len(), 24);
        assert!(counts.windows(2).all(|w| w[0] == w[1]), "{counts:?}");
    }
}
