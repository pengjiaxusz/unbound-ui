//! 容器无关的通用 2D 框选会话（[`MarqueeSession`]）、严格正面积相交判定与标准 Fluent 选框原语（ADR-0061）。
//!
//! 本模块不绑定任何具体列表、网格或画布容器：
//! - 锚点与当前点统一存储在二维内容坐标系，滚动期间保持选区自然延伸；
//! - 视口投影 [`MarqueeSession::viewport_rect`] 严格裁剪在视口矩形内，支持双轴 `scroll_offset`；
//! - 边缘自动滚动配置与四向缓入曲线由 [`crate::scroll`] 提供并在本模块重导出；
//! - 标准 Fluent 选框视觉原语 [`emit_marquee_overlay`] 直接按主题强调色绘制 17% 半透明填充、
//!   `1px` 强调色描边与 `2px` 圆角，并强制绑定视口裁剪节点，绝不溢出视口。

use unbound_gpu::data::{
    pack_rgba8, BlendMode, GpuClipNode, GpuPrimitiveInstance, PrimFlags, PrimType, SubElement,
};
use unbound_math::color::linear_to_srgb;
use unbound_math::{Color, Rect, Vec2};
use unbound_theme::Token;

use crate::primitive;
use crate::WidgetOutput;

pub use crate::scroll::{
    compute_edge_autoscroll_2d, compute_edge_autoscroll_velocity_2d, EdgeAutoScrollConfig,
    EdgeScrollAxes, DEFAULT_EDGE_AUTOSCROLL_INNER_MAX_SPEED_DP_S,
    DEFAULT_EDGE_AUTOSCROLL_MARGIN_DP, DEFAULT_EDGE_AUTOSCROLL_MIN_SPEED_DP_S,
    DEFAULT_EDGE_AUTOSCROLL_OUTER_MAX_SPEED_DP_S,
};

/// 框选起拖默认欧氏距离死区（单位：逻辑像素 dp）。
pub const DEFAULT_MARQUEE_THRESHOLD_DP: f32 = 5.0;

/// Fluent 选框半透明填充不透明度（16%–18% 规范中值 17%）。
pub const FLUENT_MARQUEE_FILL_ALPHA: f32 = 0.17;

/// Fluent 选框描边宽度（单位：逻辑像素 dp）。
pub const FLUENT_MARQUEE_BORDER_WIDTH_DP: f32 = 1.0;

/// Fluent 选框圆角半径（单位：逻辑像素 dp）。
pub const FLUENT_MARQUEE_CORNER_RADIUS_DP: f32 = 2.0;

/// 框选叠加模式。
///
/// 修饰键解析严格遵循 **`Alt > Ctrl > Shift > Replace`** 优先级。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum MarqueeMode {
    /// 无修饰键：替换当前选择集。
    #[default]
    Replace,
    /// `Shift`：向当前选择集追加命中项。
    Add,
    /// `Ctrl`：对命中项执行反选切换。
    Toggle,
    /// `Alt`：从当前选择集中减去命中项。
    Subtract,
}

impl MarqueeMode {
    /// 按严格优先级 **`Alt > Ctrl > Shift > Replace`** 从实时修饰键状态推导框选模式。
    #[inline]
    #[must_use]
    pub const fn from_modifiers(alt: bool, ctrl: bool, shift: bool) -> Self {
        if alt {
            Self::Subtract
        } else if ctrl {
            Self::Toggle
        } else if shift {
            Self::Add
        } else {
            Self::Replace
        }
    }
}

/// 框选会话生命周期阶段。
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub enum MarqueePhase {
    /// 空闲态：尚未按下或已提交/取消。
    #[default]
    Idle,
    /// 待激活态：已按下但指针移动尚未跨越起拖死区。
    Pending {
        /// 按下瞬间指针在视口坐标系中的位置（用于计算欧氏死区距离）。
        press_viewport: Vec2,
        /// 按下瞬间指针在内容坐标系中的位置（晋升为 `Active` 后锁定为真实锚点）。
        press_content: Vec2,
    },
    /// 活跃框选态：已在二维内容坐标系中形成有效拉框。
    Active {
        /// 真实按下点对应的内容坐标锚点。
        anchor_content: Vec2,
        /// 当前指针对应的内容坐标终点。
        current_content: Vec2,
        /// 当前生效的框选叠加模式。
        mode: MarqueeMode,
    },
}

/// 容器无关的通用二维内容坐标框选会话状态机。
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MarqueeSession {
    phase: MarqueePhase,
    threshold_dp: f32,
    pending_mode: MarqueeMode,
}

impl Default for MarqueeSession {
    fn default() -> Self {
        Self::new()
    }
}

impl MarqueeSession {
    /// 使用默认起拖死区（[`DEFAULT_MARQUEE_THRESHOLD_DP`] = `5.0dp`）创建空闲框选会话。
    #[must_use]
    pub const fn new() -> Self {
        Self {
            phase: MarqueePhase::Idle,
            threshold_dp: DEFAULT_MARQUEE_THRESHOLD_DP,
            pending_mode: MarqueeMode::Replace,
        }
    }

    /// 使用自定义欧氏距离起拖死区（`>= 0.0`）创建空闲框选会话。
    #[must_use]
    pub fn with_threshold(threshold_dp: f32) -> Self {
        Self {
            phase: MarqueePhase::Idle,
            threshold_dp: threshold_dp.max(0.0),
            pending_mode: MarqueeMode::Replace,
        }
    }

    /// 当前配置的起拖死区阈值（单位：dp）。
    #[inline]
    #[must_use]
    pub const fn threshold_dp(&self) -> f32 {
        self.threshold_dp
    }

    /// 更新起拖死区阈值（负值将被钳制为 `0.0`）。
    pub fn set_threshold_dp(&mut self, threshold_dp: f32) {
        self.threshold_dp = threshold_dp.max(0.0);
    }

    /// 当前会话阶段快照。
    #[inline]
    #[must_use]
    pub const fn phase(&self) -> MarqueePhase {
        self.phase
    }

    /// 是否处于空闲态。
    #[inline]
    #[must_use]
    pub const fn is_idle(&self) -> bool {
        matches!(self.phase, MarqueePhase::Idle)
    }

    /// 是否处于待激活（死区内）态。
    #[inline]
    #[must_use]
    pub const fn is_pending(&self) -> bool {
        matches!(self.phase, MarqueePhase::Pending { .. })
    }

    /// 是否处于活跃拉框态。
    #[inline]
    #[must_use]
    pub const fn is_active(&self) -> bool {
        matches!(self.phase, MarqueePhase::Active { .. })
    }

    /// 返回当前会话模式（`Idle` 时为 `None`）。
    #[inline]
    #[must_use]
    pub const fn mode(&self) -> Option<MarqueeMode> {
        match self.phase {
            MarqueePhase::Idle => None,
            MarqueePhase::Pending { .. } => Some(self.pending_mode),
            MarqueePhase::Active { mode, .. } => Some(mode),
        }
    }

    /// 指针按下时进入 `Pending` 待激活态，记录视口与内容坐标及初始模式。
    pub fn begin_pending(&mut self, press_viewport: Vec2, press_content: Vec2, mode: MarqueeMode) {
        self.phase = MarqueePhase::Pending {
            press_viewport,
            press_content,
        };
        self.pending_mode = mode;
    }

    /// 指针移动时推进状态机。
    ///
    /// - 处于 `Pending` 且视口欧氏位移达到 `threshold_dp` 时，自动晋升为 `Active`
    ///   并锁定真实按下点 `press_content` 为锚点，返回 `true`。
    /// - 处于 `Active` 时更新当前内容坐标与模式；若坐标或模式发生变化则返回 `true`。
    /// - 处于 `Idle` 或尚未跨越死区时返回 `false`。
    pub fn update_pointer(
        &mut self,
        pointer_viewport: Vec2,
        pointer_content: Vec2,
        mode: MarqueeMode,
    ) -> bool {
        match self.phase {
            MarqueePhase::Idle => false,
            MarqueePhase::Pending {
                press_viewport,
                press_content,
            } => {
                self.pending_mode = mode;
                let dist = (pointer_viewport - press_viewport).length();
                if dist >= self.threshold_dp {
                    self.phase = MarqueePhase::Active {
                        anchor_content: press_content,
                        current_content: pointer_content,
                        mode,
                    };
                    true
                } else {
                    false
                }
            }
            MarqueePhase::Active {
                anchor_content,
                current_content,
                mode: prev_mode,
            } => {
                let changed = current_content != pointer_content || prev_mode != mode;
                self.phase = MarqueePhase::Active {
                    anchor_content,
                    current_content: pointer_content,
                    mode,
                };
                changed
            }
        }
    }

    /// 在指针静止时即时响应修饰键变化并切换模式。
    ///
    /// 若模式实际发生变化则返回 `true`，调用方可据此即时刷新预览选集。
    pub fn update_modifiers(&mut self, mode: MarqueeMode) -> bool {
        match &mut self.phase {
            MarqueePhase::Idle => false,
            MarqueePhase::Pending { .. } => {
                if self.pending_mode != mode {
                    self.pending_mode = mode;
                    true
                } else {
                    false
                }
            }
            MarqueePhase::Active {
                mode: active_mode, ..
            } => {
                if *active_mode != mode {
                    *active_mode = mode;
                    true
                } else {
                    false
                }
            }
        }
    }

    /// 仅更新活跃框选的当前内容坐标终点（供边缘自动滚动“先滚后算”实时重算选区）。
    ///
    /// 若当前处于 `Active` 且终点坐标发生变化则返回 `true`。
    pub fn update_content_point(&mut self, content_point: Vec2) -> bool {
        if let MarqueePhase::Active {
            current_content, ..
        } = &mut self.phase
        {
            if *current_content != content_point {
                *current_content = content_point;
                return true;
            }
        }
        false
    }

    /// 提交当前框选并重置回 `Idle`。
    ///
    /// 仅当处于 `Active` 态时返回规范化后的内容坐标矩形；`Idle` / `Pending` 返回 `None`。
    pub fn commit(&mut self) -> Option<Rect> {
        let rect = self.content_rect();
        self.phase = MarqueePhase::Idle;
        self.pending_mode = MarqueeMode::Replace;
        rect
    }

    /// 立即取消当前框选并重置回 `Idle`（不提交选区）。
    pub fn cancel(&mut self) {
        self.phase = MarqueePhase::Idle;
        self.pending_mode = MarqueeMode::Replace;
    }

    /// 返回活跃框选在内容坐标系中的规范化（非负宽高）矩形；非 `Active` 态返回 `None`。
    #[must_use]
    pub fn content_rect(&self) -> Option<Rect> {
        let MarqueePhase::Active {
            anchor_content,
            current_content,
            ..
        } = self.phase
        else {
            return None;
        };
        let min_x = anchor_content.x.min(current_content.x);
        let min_y = anchor_content.y.min(current_content.y);
        let max_x = anchor_content.x.max(current_content.x);
        let max_y = anchor_content.y.max(current_content.y);
        Some(Rect::new(min_x, min_y, max_x - min_x, max_y - min_y))
    }

    /// 将活跃内容选区按二维 `scroll_offset` 投影至视口坐标系，并严格裁剪在 `viewport` 内。
    ///
    /// 若选区完全落在视口外或当前不处于 `Active` 态，返回 `None`。
    #[must_use]
    pub fn viewport_rect(&self, viewport: Rect, scroll_offset: Vec2) -> Option<Rect> {
        if viewport.size.x <= 0.0 || viewport.size.y <= 0.0 {
            return None;
        }
        let r = self.content_rect()?;
        let vp_min = viewport.origin;
        let vp_max = viewport.max();

        let raw_x0 = vp_min.x + r.origin.x - scroll_offset.x;
        let raw_y0 = vp_min.y + r.origin.y - scroll_offset.y;
        let raw_x1 = vp_min.x + r.max().x - scroll_offset.x;
        let raw_y1 = vp_min.y + r.max().y - scroll_offset.y;

        if raw_x1 <= vp_min.x || raw_x0 >= vp_max.x || raw_y1 <= vp_min.y || raw_y0 >= vp_max.y {
            return None;
        }

        let x0 = raw_x0.clamp(vp_min.x, vp_max.x);
        let y0 = raw_y0.clamp(vp_min.y, vp_max.y);
        let x1 = raw_x1.clamp(vp_min.x, vp_max.x);
        let y1 = raw_y1.clamp(vp_min.y, vp_max.y);
        let w = (x1 - x0).max(0.0);
        let h = (y1 - y0).max(0.0);
        (w > 0.0 || h > 0.0).then_some(Rect::new(x0, y0, w, h))
    }
}

/// 严格正面积相交判定：要求两矩形的重叠宽与重叠高均严格大于 `0.0`。
///
/// 0px 贴边、零宽/零高矩形或负尺寸矩形均返回 `false`。
#[inline]
#[must_use]
pub fn rects_strictly_intersect(a: Rect, b: Rect) -> bool {
    if a.size.x <= 0.0 || a.size.y <= 0.0 || b.size.x <= 0.0 || b.size.y <= 0.0 {
        return false;
    }
    let overlap_w = a.max().x.min(b.max().x) - a.origin.x.max(b.origin.x);
    let overlap_h = a.max().y.min(b.max().y) - a.origin.y.max(b.origin.y);
    overlap_w > 0.0 && overlap_h > 0.0
}

/// 返回内容坐标系中与 `marquee` 严格正面积相交的全部条目下标。
#[must_use]
pub fn hit_items_strict(marquee: Rect, items: &[Rect]) -> Vec<usize> {
    if marquee.size.x <= 0.0 || marquee.size.y <= 0.0 {
        return Vec::new();
    }
    items
        .iter()
        .enumerate()
        .filter_map(|(idx, &item)| rects_strictly_intersect(marquee, item).then_some(idx))
        .collect()
}

#[inline]
fn linear_color_to_srgb8(color: Color, alpha_scale: f32) -> [u8; 4] {
    let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    [
        to_u8(linear_to_srgb(color.r.clamp(0.0, 1.0))),
        to_u8(linear_to_srgb(color.g.clamp(0.0, 1.0))),
        to_u8(linear_to_srgb(color.b.clamp(0.0, 1.0))),
        to_u8((color.a * alpha_scale).clamp(0.0, 1.0)),
    ]
}

/// 绘制标准 Fluent 选框叠加层视觉原语。
///
/// 按 Fluent 规范输出主题强调色 17% 半透明填充 + `1px` 强调色描边 + `2px` 圆角，
/// 并强制绑定 `viewport_clip` 裁剪节点，确保选框绝不溢出视口。
#[must_use]
pub fn emit_marquee_overlay(
    marquee_viewport_rect: Rect,
    viewport_clip: Rect,
    accent: Color,
    z: f32,
) -> WidgetOutput {
    let mut out = WidgetOutput::default();
    if viewport_clip.size.x <= 0.0 || viewport_clip.size.y <= 0.0 {
        return out;
    }
    if marquee_viewport_rect.size.x <= 0.0 && marquee_viewport_rect.size.y <= 0.0 {
        return out;
    }
    if marquee_viewport_rect.max().x <= viewport_clip.origin.x
        || marquee_viewport_rect.origin.x >= viewport_clip.max().x
        || marquee_viewport_rect.max().y <= viewport_clip.origin.y
        || marquee_viewport_rect.origin.y >= viewport_clip.max().y
    {
        return out;
    }

    let z_u16 = z.clamp(0.0, f32::from(u16::MAX)).round() as u16;
    let clip_idx = out.push_clip(GpuClipNode::from_aabb(viewport_clip.to_min_max_array()));

    let fill_rgba = linear_color_to_srgb8(accent, FLUENT_MARQUEE_FILL_ALPHA);
    let border_rgba = linear_color_to_srgb8(accent, 1.0);

    let mut rect_prim = primitive::instance(
        marquee_viewport_rect,
        [FLUENT_MARQUEE_CORNER_RADIUS_DP; 4],
        Token::NONE,
        Token::NONE,
        FLUENT_MARQUEE_BORDER_WIDTH_DP,
        0.0,
        PrimType::RoundedRect,
        SubElement::Background,
        z_u16,
    );
    rect_prim.fill_token_or_uv = pack_rgba8(fill_rgba);
    rect_prim.border_token_or_tex = pack_rgba8(border_rgba);
    rect_prim.border_width = unbound_math::f16::f32_to_f16(FLUENT_MARQUEE_BORDER_WIDTH_DP);
    rect_prim.clip_idx = clip_idx;
    let flags = PrimFlags::with_sub(
        SubElement::Background,
        PrimFlags(PrimFlags::DIRECT_RGBA_FILL.bits() | PrimFlags::DIRECT_RGBA_BORDER.bits()),
    );
    rect_prim.prim_type_and_flags =
        GpuPrimitiveInstance::pack_type(PrimType::RoundedRect, BlendMode::Normal, flags.bits());
    out.primitives.push(rect_prim);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use unbound_gpu::data::{unpack_rgba8, CLIP_NONE};

    #[test]
    fn marquee_mode_follows_strict_modifier_priority() {
        assert_eq!(
            MarqueeMode::from_modifiers(false, false, false),
            MarqueeMode::Replace
        );
        assert_eq!(
            MarqueeMode::from_modifiers(false, false, true),
            MarqueeMode::Add
        );
        assert_eq!(
            MarqueeMode::from_modifiers(false, true, false),
            MarqueeMode::Toggle
        );
        assert_eq!(
            MarqueeMode::from_modifiers(false, true, true),
            MarqueeMode::Toggle
        );
        assert_eq!(
            MarqueeMode::from_modifiers(true, false, false),
            MarqueeMode::Subtract
        );
        assert_eq!(
            MarqueeMode::from_modifiers(true, false, true),
            MarqueeMode::Subtract
        );
        assert_eq!(
            MarqueeMode::from_modifiers(true, true, false),
            MarqueeMode::Subtract
        );
        assert_eq!(
            MarqueeMode::from_modifiers(true, true, true),
            MarqueeMode::Subtract
        );
    }

    #[test]
    fn marquee_session_threshold_promotion_locks_press_anchor_and_supports_live_updates() {
        let mut session = MarqueeSession::new();
        assert!(session.is_idle());
        assert_eq!(session.threshold_dp(), DEFAULT_MARQUEE_THRESHOLD_DP);

        let press_vp = Vec2::new(100.0, 100.0);
        let press_content = Vec2::new(150.0, 300.0);
        session.begin_pending(press_vp, press_content, MarqueeMode::Replace);
        assert!(session.is_pending());
        assert_eq!(session.content_rect(), None);

        // 3-4 距离 4.9dp 未跨过 5dp 死区，仍停留在 Pending。
        assert!(!session.update_pointer(
            Vec2::new(103.0, 103.8),
            Vec2::new(153.0, 303.8),
            MarqueeMode::Replace,
        ));
        assert!(session.is_pending());

        // 3-4-5 距离恰为 5.0dp，晋升为 Active 并锁定真实按下点 press_content 为锚点。
        assert!(session.update_pointer(
            Vec2::new(103.0, 104.0),
            Vec2::new(153.0, 304.0),
            MarqueeMode::Add,
        ));
        assert!(session.is_active());
        assert_eq!(
            session.phase(),
            MarqueePhase::Active {
                anchor_content: press_content,
                current_content: Vec2::new(153.0, 304.0),
                mode: MarqueeMode::Add,
            }
        );
        assert_eq!(
            session.content_rect(),
            Some(Rect::new(150.0, 300.0, 3.0, 4.0))
        );

        // 指针静止时切换修饰键立即生效。
        assert!(session.update_modifiers(MarqueeMode::Subtract));
        assert!(!session.update_modifiers(MarqueeMode::Subtract));
        assert_eq!(session.mode(), Some(MarqueeMode::Subtract));

        // 边缘自动滚动后直接更新内容坐标点。
        assert!(session.update_content_point(Vec2::new(50.0, 100.0)));
        assert_eq!(
            session.content_rect(),
            Some(Rect::new(50.0, 100.0, 100.0, 200.0))
        );

        let committed = session.commit();
        assert_eq!(committed, Some(Rect::new(50.0, 100.0, 100.0, 200.0)));
        assert!(session.is_idle());
    }

    #[test]
    fn marquee_session_cancel_resets_without_commit_and_viewport_rect_clips_2d() {
        let mut session = MarqueeSession::with_threshold(0.0);
        session.begin_pending(
            Vec2::new(20.0, 20.0),
            Vec2::new(100.0, 200.0),
            MarqueeMode::Replace,
        );
        assert!(session.update_pointer(
            Vec2::new(20.0, 20.0),
            Vec2::new(500.0, 700.0),
            MarqueeMode::Replace,
        ));

        let viewport = Rect::new(10.0, 20.0, 300.0, 200.0);
        // 2D 滚动偏移 (150, 250) -> raw x: [10-50, 10+350] = [-40, 360], y: [20-50, 20+450] = [-30, 470]
        // 严格裁剪到 viewport [10..310, 20..220]
        let projected = session
            .viewport_rect(viewport, Vec2::new(150.0, 250.0))
            .expect("clipped viewport rect");
        assert_eq!(projected, viewport);

        // 完全滚出视口外时返回 None。
        assert_eq!(
            session.viewport_rect(viewport, Vec2::new(1000.0, 0.0)),
            None
        );

        session.cancel();
        assert!(session.is_idle());
        assert_eq!(session.commit(), None);
    }

    #[test]
    fn strict_intersection_rejects_touching_edges_and_degenerate_rects() {
        let base = Rect::new(10.0, 10.0, 100.0, 100.0);
        // 0px 右贴边
        assert!(!rects_strictly_intersect(
            base,
            Rect::new(110.0, 10.0, 50.0, 100.0)
        ));
        // 0px 下贴边
        assert!(!rects_strictly_intersect(
            base,
            Rect::new(10.0, 110.0, 100.0, 50.0)
        ));
        // 零宽高矩形
        assert!(!rects_strictly_intersect(
            base,
            Rect::new(50.0, 50.0, 0.0, 20.0)
        ));
        assert!(!rects_strictly_intersect(
            Rect::new(50.0, 50.0, 20.0, 0.0),
            base
        ));
        // 严格正面积相交
        assert!(rects_strictly_intersect(
            base,
            Rect::new(109.5, 109.5, 10.0, 10.0)
        ));

        let items = [
            Rect::new(0.0, 0.0, 10.0, 10.0),   // 仅角点贴边 -> false
            Rect::new(10.0, 10.0, 0.0, 50.0),  // 零宽 -> false
            Rect::new(50.0, 50.0, 20.0, 20.0), // 包含 -> true
            Rect::new(109.0, 50.0, 5.0, 5.0),  // 1px 重叠 -> true
        ];
        assert_eq!(hit_items_strict(base, &items), vec![2, 3]);
    }

    #[test]
    fn edge_autoscroll_2d_curve_respects_zones_axes_and_progressive_outer_ramp() {
        let vp = Rect::new(100.0, 50.0, 400.0, 300.0);
        let cfg = EdgeAutoScrollConfig::default();

        // 安全区中央恒为 0
        assert_eq!(
            compute_edge_autoscroll_2d(
                vp,
                Vec2::new(300.0, 200.0),
                EdgeScrollAxes::BOTH,
                &cfg,
                0.1
            ),
            Vec2::ZERO
        );

        // 内热区中点 (ratio = 0.5): speed = 120 + (1600 - 120) * 0.25 = 490 dp/s
        let mid_right = compute_edge_autoscroll_2d(
            vp,
            Vec2::new(500.0 - 18.0, 200.0),
            EdgeScrollAxes::BOTH,
            &cfg,
            1.0,
        );
        assert!((mid_right.x - 490.0).abs() < 1e-3);
        assert_eq!(mid_right.y, 0.0);

        // 恰好贴在视口上边缘 (ratio = 1.0): speed = -1600 dp/s
        let top_edge =
            compute_edge_autoscroll_2d(vp, Vec2::new(300.0, 50.0), EdgeScrollAxes::BOTH, &cfg, 0.5);
        assert_eq!(top_edge.x, 0.0);
        assert!((top_edge.y - (-800.0)).abs() < 1e-3);

        // 越过左/下边界一个 margin: 渐进加速至 outer_max_speed_dp_s = 3200 dp/s
        let outer = compute_edge_autoscroll_2d(
            vp,
            Vec2::new(100.0 - 36.0, 350.0 + 72.0),
            EdgeScrollAxes::BOTH,
            &cfg,
            0.25,
        );
        assert!((outer.x - (-800.0)).abs() < 1e-3);
        assert!((outer.y - 800.0).abs() < 1e-3);

        // 非可滚动轴恒为 0.0
        let vertical_only = compute_edge_autoscroll_2d(
            vp,
            Vec2::new(100.0 - 36.0, 350.0 + 36.0),
            EdgeScrollAxes::VERTICAL,
            &cfg,
            0.5,
        );
        assert_eq!(vertical_only.x, 0.0);
        assert!((vertical_only.y - 1600.0).abs() < 1e-3);
    }

    #[test]
    fn emit_marquee_overlay_uses_fluent_accent_fill_border_radius_and_clip() {
        let clip = Rect::new(10.0, 20.0, 300.0, 200.0);
        let marquee = Rect::new(40.0, 50.0, 120.0, 80.0);
        let accent = Color::from_srgb8(0, 120, 212, 255);
        let out = emit_marquee_overlay(marquee, clip, accent, 950.0);

        assert_eq!(out.clips.len(), 1);
        assert_eq!(out.clips[0].aabb_clip, clip.to_min_max_array());
        assert_eq!(out.primitives.len(), 1);

        let prim = &out.primitives[0];
        assert_ne!(prim.clip_idx, CLIP_NONE);
        assert_eq!(prim.clip_idx, 0);
        assert_eq!(prim.depth_u16(), 950);

        let fill = unpack_rgba8(prim.fill_token_or_uv);
        let border = unpack_rgba8(prim.border_token_or_tex);
        assert_eq!([fill[0], fill[1], fill[2]], [0, 120, 212]);
        assert!(
            (41..=46).contains(&fill[3]),
            "fill alpha={} (~17%)",
            fill[3]
        );
        assert_eq!(border, [0, 120, 212, 255]);

        let flags = (prim.prim_type_and_flags >> 16) as u16;
        assert_ne!(flags & PrimFlags::DIRECT_RGBA_FILL.bits(), 0);
        assert_ne!(flags & PrimFlags::DIRECT_RGBA_BORDER.bits(), 0);

        // 视口外矩形不输出图元。
        let outside = emit_marquee_overlay(Rect::new(400.0, 50.0, 40.0, 40.0), clip, accent, 950.0);
        assert!(outside.primitives.is_empty());
    }
}
