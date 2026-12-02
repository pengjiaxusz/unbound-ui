//! 轻量级 2D 批量绘制原语列表。
//!
//! 面向高频 2D 矢量图元（波形柱、刻度线、网格、折线、圆点等）提供零 Taffy 子节点开销的
//! 批量发射通道：所有命令坐标均以宿主容器 `bounds.origin` 为原点，经 [`emit_draw_list`]
//! 直接打包为 [`GpuPrimitiveInstance`] 与 [`GpuPayload`] 并可选挂载单一 AABB 裁剪节点。

use unbound_gpu::data::{
    pack_rgba8, BlendMode, GpuClipNode, GpuPayload, GpuPrimitiveInstance, ImageChannelMask,
    PrimFlags, PrimType, SubElement, CLIP_NONE, TRIANGLE_EDGE_AA_0, TRIANGLE_EDGE_AA_1,
    TRIANGLE_EDGE_AA_2,
};
use unbound_math::{Rect, Vec2};
use unbound_theme::Token;

use crate::surface_fill::GradientDirection;
use crate::{primitive, WidgetOutput};

/// 单条 2D 批量绘制命令（坐标均相对于容器 `bounds.origin`）。
#[derive(Clone, Debug, PartialEq)]
pub enum Draw2dCommand {
    /// 直角矩形（支持填充、描边或纯描边）。
    Rect {
        rect: Rect,
        fill: Token,
        stroke: Token,
        stroke_width: f32,
        opacity: f32,
    },
    /// 四角独立圆角矩形（支持填充、描边或纯描边）。
    RoundedRect {
        rect: Rect,
        radii: [f32; 4],
        fill: Token,
        stroke: Token,
        stroke_width: f32,
        opacity: f32,
    },
    /// 单段直线（通过退化二次 Bézier 曲线解析抗锯齿渲染）。
    Line {
        start: Vec2,
        end: Vec2,
        color: Token,
        width: f32,
        opacity: f32,
    },
    /// 折线或多边形轮廓（支持可选闭合）。
    Polyline {
        points: Vec<Vec2>,
        color: Token,
        width: f32,
        closed: bool,
        opacity: f32,
    },
    /// 圆形（支持填充、描边或纯描边）。
    Circle {
        center: Vec2,
        radius: f32,
        fill: Token,
        stroke: Token,
        stroke_width: f32,
        opacity: f32,
    },
    /// 半透明任意简单多边形填充（支持凸/凹多边形与直接 sRGB RGBA8 颜色）。
    FillPolygon {
        points: Vec<Vec2>,
        color: [u8; 4],
        opacity: f32,
    },
    /// 四向自定义双色 GPU 渐变矩形。
    GradientRect {
        rect: Rect,
        direction: GradientDirection,
        start_rgba: [u8; 4],
        end_rgba: [u8; 4],
        exponent: f32,
        radii: [f32; 4],
        opacity: f32,
    },
    /// 严格像素级正方形程序化棋盘格矩形。
    CheckerboardRect {
        rect: Rect,
        cell_size: f32,
        color_a: [u8; 4],
        color_b: [u8; 4],
        origin_offset: Vec2,
        radii: [f32; 4],
        opacity: f32,
    },
    /// 任意直接 RGBA8 实心圆角矩形（经 `DIRECT_RGBA_FILL` 直传颜色通道，零额外 Taffy 子节点）。
    SolidRectRgba {
        rect: Rect,
        rgba: [u8; 4],
        radius: f32,
    },
    /// 外部纹理批量绘制命令（支持归一化 UV 裁切 `[u_min, v_min, u_max, v_max]`、圆角与不透明度）。
    ///
    /// 在 `unbound-app` 视图管线中传入 `ExternalTextureHandle.0` 时，运行时会在发射前自动解析为
    /// GPU Bindless 纹理槽位；直接调用 [`emit_draw_list`] 时 `handle` 作为已解析槽位索引发射。
    ExternalImage {
        rect: Rect,
        handle: u64,
        uv_rect: [f32; 4],
        radius: f32,
        opacity: f32,
    },
    /// 异步资源图集图像批量绘制命令（传入 `AssetId.0`，支持归一化 UV 裁切、圆角与不透明度）。
    ///
    /// 在 `unbound-app` 视图管线中会在发射前通过 `ImageAssetResolver` 解析为图集槽位与子区域 UV；
    /// 资源尚未就绪时自动跳过，直接调用 [`emit_draw_list`] 时亦安全忽略。
    AssetImage {
        rect: Rect,
        asset_id: u64,
        uv_rect: [f32; 4],
        radius: f32,
        opacity: f32,
    },
}

impl Draw2dCommand {
    /// 构造默认不透明度 `1.0`、无描边的填充直角矩形命令。
    #[must_use]
    pub const fn rect(rect: Rect, fill: Token) -> Self {
        Self::Rect {
            rect,
            fill,
            stroke: Token::NONE,
            stroke_width: 0.0,
            opacity: 1.0,
        }
    }

    /// 构造默认不透明度 `1.0`、无描边的填充圆角矩形命令。
    #[must_use]
    pub const fn rounded_rect(rect: Rect, radii: [f32; 4], fill: Token) -> Self {
        Self::RoundedRect {
            rect,
            radii,
            fill,
            stroke: Token::NONE,
            stroke_width: 0.0,
            opacity: 1.0,
        }
    }

    /// 构造默认不透明度 `1.0` 的直线命令。
    #[must_use]
    pub const fn line(start: Vec2, end: Vec2, color: Token, width: f32) -> Self {
        Self::Line {
            start,
            end,
            color,
            width,
            opacity: 1.0,
        }
    }

    /// 构造默认不透明度 `1.0` 的折线命令。
    #[must_use]
    pub fn polyline(points: Vec<Vec2>, color: Token, width: f32, closed: bool) -> Self {
        Self::Polyline {
            points,
            color,
            width,
            closed,
            opacity: 1.0,
        }
    }

    /// 构造默认不透明度 `1.0`、无描边的填充圆命令。
    #[must_use]
    pub const fn circle(center: Vec2, radius: f32, fill: Token) -> Self {
        Self::Circle {
            center,
            radius,
            fill,
            stroke: Token::NONE,
            stroke_width: 0.0,
            opacity: 1.0,
        }
    }

    /// 构造默认不透明度 `1.0` 的任意多边形填充命令（支持直接 RGBA8 半透明颜色）。
    #[must_use]
    pub fn fill_polygon(points: Vec<Vec2>, color: [u8; 4]) -> Self {
        Self::FillPolygon {
            points,
            color,
            opacity: 1.0,
        }
    }

    /// 构造默认不透明度 `1.0` 的四向自定义双色渐变矩形命令。
    #[must_use]
    pub const fn gradient_rect(
        rect: Rect,
        direction: GradientDirection,
        start_rgba: [u8; 4],
        end_rgba: [u8; 4],
    ) -> Self {
        Self::GradientRect {
            rect,
            direction,
            start_rgba,
            end_rgba,
            exponent: 1.0,
            radii: [0.0; 4],
            opacity: 1.0,
        }
    }

    /// 构造默认不透明度 `1.0` 的像素级正方形程序化棋盘格矩形命令。
    #[must_use]
    pub const fn checkerboard_rect(
        rect: Rect,
        cell_size: f32,
        color_a: [u8; 4],
        color_b: [u8; 4],
    ) -> Self {
        Self::CheckerboardRect {
            rect,
            cell_size,
            color_a,
            color_b,
            origin_offset: Vec2::ZERO,
            radii: [0.0; 4],
            opacity: 1.0,
        }
    }

    /// 构造任意直接 RGBA8 实心圆角矩形命令。
    #[must_use]
    pub const fn solid_rect_rgba(rect: Rect, rgba: [u8; 4], radius: f32) -> Self {
        Self::SolidRectRgba { rect, rgba, radius }
    }

    /// 构造外部纹理批量绘制命令（`uv_rect` 为 `[u_min, v_min, u_max, v_max]`）。
    #[must_use]
    pub const fn external_image(
        rect: Rect,
        handle: u64,
        uv_rect: [f32; 4],
        radius: f32,
        opacity: f32,
    ) -> Self {
        Self::ExternalImage {
            rect,
            handle,
            uv_rect,
            radius,
            opacity,
        }
    }

    /// 构造异步资源图集图像批量绘制命令（`uv_rect` 为 `[u_min, v_min, u_max, v_max]`）。
    #[must_use]
    pub const fn asset_image(
        rect: Rect,
        asset_id: u64,
        uv_rect: [f32; 4],
        radius: f32,
        opacity: f32,
    ) -> Self {
        Self::AssetImage {
            rect,
            asset_id,
            uv_rect,
            radius,
            opacity,
        }
    }

    /// 为矩形、圆角矩形或圆形附加描边颜色与线宽（其他命令保持不变）。
    #[must_use]
    pub fn with_stroke(mut self, stroke: Token, stroke_width: f32) -> Self {
        match &mut self {
            Self::Rect {
                stroke: s,
                stroke_width: w,
                ..
            }
            | Self::RoundedRect {
                stroke: s,
                stroke_width: w,
                ..
            }
            | Self::Circle {
                stroke: s,
                stroke_width: w,
                ..
            } => {
                *s = stroke;
                *w = stroke_width;
            }
            Self::Line { .. }
            | Self::Polyline { .. }
            | Self::FillPolygon { .. }
            | Self::GradientRect { .. }
            | Self::CheckerboardRect { .. }
            | Self::SolidRectRgba { .. }
            | Self::ExternalImage { .. }
            | Self::AssetImage { .. } => {}
        }
        self
    }

    /// 覆写当前命令的不透明度（发射时钳制到 `[0.0, 1.0]`）。
    #[must_use]
    pub fn with_opacity(mut self, opacity: f32) -> Self {
        match &mut self {
            Self::Rect { opacity: o, .. }
            | Self::RoundedRect { opacity: o, .. }
            | Self::Line { opacity: o, .. }
            | Self::Polyline { opacity: o, .. }
            | Self::Circle { opacity: o, .. }
            | Self::FillPolygon { opacity: o, .. }
            | Self::GradientRect { opacity: o, .. }
            | Self::CheckerboardRect { opacity: o, .. }
            | Self::ExternalImage { opacity: o, .. }
            | Self::AssetImage { opacity: o, .. } => {
                *o = opacity;
            }
            Self::SolidRectRgba { rgba, .. } => {
                let scale = if opacity.is_finite() {
                    opacity.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                rgba[3] = (f32::from(rgba[3]) * scale).round().clamp(0.0, 255.0) as u8;
            }
        }
        self
    }
}

/// 将 2D 绘制命令批次发射为 [`WidgetOutput`]。
///
/// - 当 `bounds` 退化（宽或高 `<= 0.0`）或 `commands` 为空时直接返回空输出；
/// - 当 `clip == true` 时仅推入一条 AABB [`GpuClipNode`] 并将其局部索引 `0` 写入所有图元；
/// - 直线与折线每段生成一条 [`PrimType::Curve`] 图元及对应 [`GpuPayload::curve`] 载荷。
#[must_use]
pub fn emit_draw_list(
    bounds: Rect,
    commands: &[Draw2dCommand],
    z_base: u16,
    clip: bool,
) -> WidgetOutput {
    if bounds.width() <= 0.0 || bounds.height() <= 0.0 || commands.is_empty() {
        return WidgetOutput::default();
    }

    let mut output = WidgetOutput::default();
    let clip_idx = if clip {
        let min = bounds.min();
        let max = bounds.max();
        output.push_clip(GpuClipNode::from_aabb([min.x, min.y, max.x, max.y]))
    } else {
        CLIP_NONE
    };
    output.primitives.reserve(commands.len());

    let origin = bounds.origin;
    for cmd in commands {
        match cmd {
            Draw2dCommand::Rect {
                rect,
                fill,
                stroke,
                stroke_width,
                opacity,
            } => {
                if rect.width() <= 0.0 || rect.height() <= 0.0 || *opacity <= 0.0 {
                    continue;
                }
                let world_rect = Rect::new(
                    origin.x + rect.origin.x,
                    origin.y + rect.origin.y,
                    rect.width(),
                    rect.height(),
                );
                emit_box_primitive(
                    &mut output,
                    world_rect,
                    [0.0; 4],
                    *fill,
                    *stroke,
                    *stroke_width,
                    *opacity,
                    z_base,
                    clip_idx,
                );
            }
            Draw2dCommand::RoundedRect {
                rect,
                radii,
                fill,
                stroke,
                stroke_width,
                opacity,
            } => {
                if rect.width() <= 0.0 || rect.height() <= 0.0 || *opacity <= 0.0 {
                    continue;
                }
                let world_rect = Rect::new(
                    origin.x + rect.origin.x,
                    origin.y + rect.origin.y,
                    rect.width(),
                    rect.height(),
                );
                emit_box_primitive(
                    &mut output,
                    world_rect,
                    *radii,
                    *fill,
                    *stroke,
                    *stroke_width,
                    *opacity,
                    z_base,
                    clip_idx,
                );
            }
            Draw2dCommand::Circle {
                center,
                radius,
                fill,
                stroke,
                stroke_width,
                opacity,
            } => {
                if *radius <= 0.0 || *opacity <= 0.0 {
                    continue;
                }
                let diameter = *radius * 2.0;
                let world_rect = Rect::new(
                    origin.x + center.x - *radius,
                    origin.y + center.y - *radius,
                    diameter,
                    diameter,
                );
                emit_box_primitive(
                    &mut output,
                    world_rect,
                    [*radius; 4],
                    *fill,
                    *stroke,
                    *stroke_width,
                    *opacity,
                    z_base,
                    clip_idx,
                );
            }
            Draw2dCommand::Line {
                start,
                end,
                color,
                width,
                opacity,
            } => {
                emit_segment(
                    &mut output,
                    origin + *start,
                    origin + *end,
                    *color,
                    *width,
                    *opacity,
                    z_base,
                    clip_idx,
                );
            }
            Draw2dCommand::Polyline {
                points,
                color,
                width,
                closed,
                opacity,
            } => {
                if points.len() < 2 || *width <= 0.0 || *color == Token::NONE || *opacity <= 0.0 {
                    continue;
                }
                for pair in points.windows(2) {
                    emit_segment(
                        &mut output,
                        origin + pair[0],
                        origin + pair[1],
                        *color,
                        *width,
                        *opacity,
                        z_base,
                        clip_idx,
                    );
                }
                if *closed && points.len() >= 3 {
                    let last = points[points.len() - 1];
                    let first = points[0];
                    emit_segment(
                        &mut output,
                        origin + last,
                        origin + first,
                        *color,
                        *width,
                        *opacity,
                        z_base,
                        clip_idx,
                    );
                }
            }
            Draw2dCommand::FillPolygon {
                points,
                color,
                opacity,
            } => {
                emit_filled_polygon(
                    &mut output,
                    origin,
                    points,
                    *color,
                    *opacity,
                    z_base,
                    clip_idx,
                );
            }
            Draw2dCommand::GradientRect {
                rect,
                direction,
                start_rgba,
                end_rgba,
                exponent,
                radii,
                opacity,
            } => {
                if rect.width() <= 0.0 || rect.height() <= 0.0 || *opacity <= 0.0 {
                    continue;
                }
                let world_rect = Rect::new(
                    origin.x + rect.origin.x,
                    origin.y + rect.origin.y,
                    rect.width(),
                    rect.height(),
                );
                let (p0, p1) = direction.normalized_endpoints();
                let exp = if exponent.is_finite() && *exponent > 0.0 {
                    *exponent
                } else {
                    1.0
                };
                let payload = match direction {
                    GradientDirection::Radial => {
                        GpuPayload::gradient_radial_rgba(p0, p1, *start_rgba, *end_rgba, exp)
                    }
                    GradientDirection::Horizontal
                    | GradientDirection::Vertical
                    | GradientDirection::Diagonal => {
                        GpuPayload::gradient_linear_rgba(p0, p1, *start_rgba, *end_rgba, exp)
                    }
                };
                let payload_idx = u32::try_from(output.payloads.len()).unwrap_or(u32::MAX);
                output.payloads.push(payload);
                let mut prim = primitive::instance(
                    world_rect,
                    *radii,
                    Token::NONE,
                    Token::NONE,
                    0.0,
                    0.0,
                    PrimType::RoundedRect,
                    SubElement::Background,
                    z_base,
                );
                prim.prim_type_and_flags = GpuPrimitiveInstance::pack_type(
                    PrimType::RoundedRect,
                    BlendMode::Normal,
                    PrimFlags::with_sub(SubElement::Background, direction.prim_flag()).bits(),
                );
                prim.extra_payload_idx = payload_idx;
                prim.clip_idx = clip_idx;
                prim.z_and_opacity =
                    GpuPrimitiveInstance::pack_z_opacity(z_base, opacity.clamp(0.0, 1.0));
                output.primitives.push(prim);
            }
            Draw2dCommand::CheckerboardRect {
                rect,
                cell_size,
                color_a,
                color_b,
                origin_offset,
                radii,
                opacity,
            } => {
                if rect.width() <= 0.0 || rect.height() <= 0.0 || *opacity <= 0.0 {
                    continue;
                }
                let world_rect = Rect::new(
                    origin.x + rect.origin.x,
                    origin.y + rect.origin.y,
                    rect.width(),
                    rect.height(),
                );
                let payload_idx = u32::try_from(output.payloads.len()).unwrap_or(u32::MAX);
                output.payloads.push(GpuPayload::checkerboard(
                    [origin_offset.x, origin_offset.y],
                    *cell_size,
                    *color_a,
                    *color_b,
                ));
                let mut prim = primitive::instance(
                    world_rect,
                    *radii,
                    Token::NONE,
                    Token::NONE,
                    0.0,
                    0.0,
                    PrimType::RoundedRect,
                    SubElement::Background,
                    z_base,
                );
                prim.prim_type_and_flags = GpuPrimitiveInstance::pack_type(
                    PrimType::RoundedRect,
                    BlendMode::Normal,
                    PrimFlags::with_sub(SubElement::Background, PrimFlags::CHECKERBOARD).bits(),
                );
                prim.extra_payload_idx = payload_idx;
                prim.clip_idx = clip_idx;
                prim.z_and_opacity =
                    GpuPrimitiveInstance::pack_z_opacity(z_base, opacity.clamp(0.0, 1.0));
                output.primitives.push(prim);
            }
            Draw2dCommand::SolidRectRgba { rect, rgba, radius } => {
                if rect.width() <= 0.0 || rect.height() <= 0.0 || rgba[3] == 0 {
                    continue;
                }
                let clamped_radius = if radius.is_finite() {
                    radius.max(0.0)
                } else {
                    0.0
                };
                let world_rect = Rect::new(
                    origin.x + rect.origin.x,
                    origin.y + rect.origin.y,
                    rect.width(),
                    rect.height(),
                );
                let mut prim = primitive::instance(
                    world_rect,
                    [clamped_radius; 4],
                    Token::NONE,
                    Token::NONE,
                    0.0,
                    0.0,
                    PrimType::RoundedRect,
                    SubElement::Background,
                    z_base,
                );
                prim.fill_token_or_uv = pack_rgba8(*rgba);
                prim.prim_type_and_flags = GpuPrimitiveInstance::pack_type(
                    PrimType::RoundedRect,
                    BlendMode::Normal,
                    PrimFlags::with_sub(SubElement::Background, PrimFlags::DIRECT_RGBA_FILL).bits(),
                );
                prim.clip_idx = clip_idx;
                prim.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(z_base, 1.0);
                output.primitives.push(prim);
            }
            Draw2dCommand::ExternalImage {
                rect,
                handle,
                uv_rect,
                radius,
                opacity,
            } => {
                let clamped_opacity = if opacity.is_finite() {
                    opacity.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                if rect.width() <= 0.0 || rect.height() <= 0.0 || clamped_opacity <= 0.0 {
                    continue;
                }
                let Ok(tex_slot) = u32::try_from(*handle) else {
                    continue;
                };
                let clamped_radius = if radius.is_finite() {
                    radius.max(0.0)
                } else {
                    0.0
                };
                let [u0, v0, u1, v1] = if uv_rect.iter().all(|v| v.is_finite()) {
                    let min_u = uv_rect[0].clamp(0.0, 1.0);
                    let min_v = uv_rect[1].clamp(0.0, 1.0);
                    let max_u = uv_rect[2].clamp(0.0, 1.0).max(min_u);
                    let max_v = uv_rect[3].clamp(0.0, 1.0).max(min_v);
                    [min_u, min_v, max_u, max_v]
                } else {
                    [0.0, 0.0, 1.0, 1.0]
                };
                let world_rect = Rect::new(
                    origin.x + rect.origin.x,
                    origin.y + rect.origin.y,
                    rect.width(),
                    rect.height(),
                );
                let payload_idx = u32::try_from(output.payloads.len()).unwrap_or(u32::MAX);
                output.payloads.push(GpuPayload::image_with_channel(
                    [u0, v0],
                    [u1, v1],
                    ImageChannelMask::Rgba,
                    true,
                ));
                let mut prim = primitive::instance(
                    world_rect,
                    [clamped_radius; 4],
                    Token::NONE,
                    Token::NONE,
                    0.0,
                    0.0,
                    PrimType::Image,
                    SubElement::Content,
                    z_base,
                );
                prim.border_token_or_tex = tex_slot;
                prim.extra_payload_idx = payload_idx;
                prim.clip_idx = clip_idx;
                prim.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(z_base, clamped_opacity);
                output.primitives.push(prim);
            }
            Draw2dCommand::AssetImage { .. } => {
                // 未经运行时解析的异步资产引用在纯控件层安全忽略。
                continue;
            }
        }
    }

    output
}

#[allow(clippy::too_many_arguments)]
fn emit_box_primitive(
    output: &mut WidgetOutput,
    world_rect: Rect,
    radii: [f32; 4],
    fill: Token,
    stroke: Token,
    stroke_width: f32,
    opacity: f32,
    z_base: u16,
    clip_idx: u32,
) {
    let clamped_opacity = opacity.clamp(0.0, 1.0);
    if fill != Token::NONE {
        let effective_stroke = if stroke == Token::NONE {
            0.0
        } else {
            stroke_width.max(0.0)
        };
        let mut prim = primitive::instance(
            world_rect,
            radii,
            fill,
            stroke,
            effective_stroke,
            0.0,
            PrimType::RoundedRect,
            SubElement::Background,
            z_base,
        );
        prim.clip_idx = clip_idx;
        prim.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(z_base, clamped_opacity);
        output.primitives.push(prim);
    } else if stroke != Token::NONE && stroke_width > 0.0 {
        let mut prim = primitive::instance(
            world_rect,
            radii,
            Token::NONE,
            stroke,
            stroke_width,
            0.0,
            PrimType::Stroke,
            SubElement::Border,
            z_base,
        );
        prim.clip_idx = clip_idx;
        prim.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(z_base, clamped_opacity);
        output.primitives.push(prim);
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_segment(
    output: &mut WidgetOutput,
    a: Vec2,
    b: Vec2,
    color: Token,
    width: f32,
    opacity: f32,
    z_base: u16,
    clip_idx: u32,
) {
    if width <= 0.0 || color == Token::NONE || opacity <= 0.0 {
        return;
    }
    let pad = width * 0.5 + 1.0;
    let aabb_min = Vec2::new(a.x.min(b.x) - pad, a.y.min(b.y) - pad);
    let aabb_max = Vec2::new(a.x.max(b.x) + pad, a.y.max(b.y) + pad);
    let size = aabb_max - aabb_min;
    if size.x <= 0.0 || size.y <= 0.0 {
        return;
    }
    let p0 = a - aabb_min;
    let p2 = b - aabb_min;
    let p1 = (p0 + p2) * 0.5;
    let payload_idx = u32::try_from(output.payloads.len()).unwrap_or(u32::MAX);
    output.payloads.push(GpuPayload::curve(
        [p0.x, p0.y],
        [p1.x, p1.y],
        [p2.x, p2.y],
        width,
    ));
    let mut prim = primitive::instance(
        Rect::new(aabb_min.x, aabb_min.y, size.x, size.y),
        [0.0; 4],
        color,
        Token::NONE,
        0.0,
        0.0,
        PrimType::Curve,
        SubElement::Content,
        z_base,
    );
    prim.clip_idx = clip_idx;
    prim.extra_payload_idx = payload_idx;
    prim.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(z_base, opacity.clamp(0.0, 1.0));
    output.primitives.push(prim);
}

/// 2D 向量叉积 `(b - a) × (c - a)`。
#[inline]
fn cross2d(a: Vec2, b: Vec2, c: Vec2) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// 计算简单多边形的 2 倍有向面积（逆时针为正、顺时针为负）。
#[must_use]
fn signed_area2(points: &[Vec2]) -> f32 {
    let n = points.len();
    if n < 3 {
        return 0.0;
    }
    let mut sum = 0.0f32;
    for i in 0..n {
        let p = points[i];
        let q = points[(i + 1) % n];
        sum += p.x * q.y - q.x * p.y;
    }
    sum
}

/// 判断点 `p` 是否严格位于或落于逆时针三角形 `(a, b, c)` 内部（排除顶点重合）。
#[inline]
fn point_in_ccw_triangle(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let c0 = cross2d(a, b, p);
    let c1 = cross2d(b, c, p);
    let c2 = cross2d(c, a, p);
    c0 >= -1e-5 && c1 >= -1e-5 && c2 >= -1e-5
}

/// 使用耳切法（Ear Clipping）将任意简单多边形（凸或凹）剖分为互不重叠的三角形索引列表。
///
/// 自动清理相邻重复点并兼容顺时针与逆时针绕序；退化（少于 3 个有效顶点或面积近似为零）时返回空。
#[must_use]
pub fn triangulate_polygon(points: &[Vec2]) -> Vec<[usize; 3]> {
    // 过滤非有限坐标与相邻重复顶点。
    let mut ring: Vec<usize> = Vec::with_capacity(points.len());
    for (idx, pt) in points.iter().enumerate() {
        if !pt.x.is_finite() || !pt.y.is_finite() {
            continue;
        }
        if let Some(&prev_idx) = ring.last() {
            let prev = points[prev_idx];
            if (pt.x - prev.x).hypot(pt.y - prev.y) < 1e-5 {
                continue;
            }
        }
        ring.push(idx);
    }
    while ring.len() > 1 {
        let first = points[ring[0]];
        let last = points[*ring.last().unwrap()];
        if (first.x - last.x).hypot(first.y - last.y) < 1e-5 {
            ring.pop();
        } else {
            break;
        }
    }
    if ring.len() < 3 {
        return Vec::new();
    }

    let cleaned_pts: Vec<Vec2> = ring.iter().map(|&i| points[i]).collect();
    let area2 = signed_area2(&cleaned_pts);
    if area2.abs() < 1e-5 {
        return Vec::new();
    }
    if area2 < 0.0 {
        ring.reverse();
    }

    let mut triangles = Vec::with_capacity(ring.len().saturating_sub(2));
    let mut guard = ring.len() * ring.len() + 8;

    while ring.len() > 3 && guard > 0 {
        guard -= 1;
        let len = ring.len();
        let mut ear_found = false;
        for i in 0..len {
            let prev = ring[(i + len - 1) % len];
            let curr = ring[i];
            let next = ring[(i + 1) % len];
            let a = points[prev];
            let b = points[curr];
            let c = points[next];
            if cross2d(a, b, c) <= 1e-5 {
                continue;
            }
            let mut has_interior_vertex = false;
            for &other in &ring {
                if other == prev || other == curr || other == next {
                    continue;
                }
                if point_in_ccw_triangle(points[other], a, b, c) {
                    has_interior_vertex = true;
                    break;
                }
            }
            if !has_interior_vertex {
                triangles.push([prev, curr, next]);
                ring.remove(i);
                ear_found = true;
                break;
            }
        }
        if !ear_found {
            // 存在共线顶点时剥离一个面积接近零的顶点以继续推进。
            let mut removed_collinear = false;
            for i in 0..len {
                let prev = ring[(i + len - 1) % len];
                let curr = ring[i];
                let next = ring[(i + 1) % len];
                if cross2d(points[prev], points[curr], points[next]).abs() <= 1e-5 {
                    ring.remove(i);
                    removed_collinear = true;
                    break;
                }
            }
            if !removed_collinear {
                // 极端自交输入回退为扇形收尾，避免死循环。
                break;
            }
        }
    }

    if ring.len() == 3 {
        let [i0, i1, i2] = [ring[0], ring[1], ring[2]];
        if cross2d(points[i0], points[i1], points[i2]).abs() > 1e-5 {
            triangles.push([i0, i1, i2]);
        }
    }
    triangles
}

/// 判断无向边 `(u, v)` 是否位于原始闭合多边形的外轮廓上。
#[inline]
fn is_polygon_boundary_edge(u: usize, v: usize, vertex_count: usize) -> bool {
    if vertex_count < 3 {
        return false;
    }
    let diff = u.abs_diff(v);
    diff == 1 || diff == vertex_count - 1
}

#[allow(clippy::too_many_arguments)]
fn emit_filled_polygon(
    output: &mut WidgetOutput,
    origin: Vec2,
    points: &[Vec2],
    color: [u8; 4],
    opacity: f32,
    z_base: u16,
    clip_idx: u32,
) {
    if points.len() < 3 || color[3] == 0 || opacity <= 0.0 {
        return;
    }
    let triangles = triangulate_polygon(points);
    if triangles.is_empty() {
        return;
    }
    let packed_rgba = pack_rgba8(color);
    let clamped_opacity = opacity.clamp(0.0, 1.0);
    let vertex_count = points.len();
    output.primitives.reserve(triangles.len());
    output.payloads.reserve(triangles.len());

    for [i0, i1, i2] in triangles {
        let a = origin + points[i0];
        let b = origin + points[i1];
        let c = origin + points[i2];
        let min_x = a.x.min(b.x).min(c.x) - 1.0;
        let min_y = a.y.min(b.y).min(c.y) - 1.0;
        let max_x = a.x.max(b.x).max(c.x) + 1.0;
        let max_y = a.y.max(b.y).max(c.y) + 1.0;
        let size_x = max_x - min_x;
        let size_y = max_y - min_y;
        if size_x <= 0.0 || size_y <= 0.0 {
            continue;
        }
        let mut edge_mask = 0u32;
        if is_polygon_boundary_edge(i0, i1, vertex_count) {
            edge_mask |= TRIANGLE_EDGE_AA_0;
        }
        if is_polygon_boundary_edge(i1, i2, vertex_count) {
            edge_mask |= TRIANGLE_EDGE_AA_1;
        }
        if is_polygon_boundary_edge(i2, i0, vertex_count) {
            edge_mask |= TRIANGLE_EDGE_AA_2;
        }
        let payload_idx = u32::try_from(output.payloads.len()).unwrap_or(u32::MAX);
        output.payloads.push(GpuPayload::triangle(
            [a.x - min_x, a.y - min_y],
            [b.x - min_x, b.y - min_y],
            [c.x - min_x, c.y - min_y],
            edge_mask,
        ));
        let mut prim = primitive::instance(
            Rect::new(min_x, min_y, size_x, size_y),
            [0.0; 4],
            Token::NONE,
            Token::NONE,
            0.0,
            0.0,
            PrimType::Triangle,
            SubElement::Content,
            z_base,
        );
        prim.fill_token_or_uv = packed_rgba;
        prim.prim_type_and_flags = GpuPrimitiveInstance::pack_type(
            PrimType::Triangle,
            BlendMode::Normal,
            PrimFlags::with_sub(SubElement::Content, PrimFlags::DIRECT_RGBA_FILL).bits(),
        );
        prim.clip_idx = clip_idx;
        prim.extra_payload_idx = payload_idx;
        prim.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(z_base, clamped_opacity);
        output.primitives.push(prim);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_all_five_command_variants_with_local_coordinates_and_clip() {
        let bounds = Rect::new(100.0, 50.0, 400.0, 200.0);
        let commands = vec![
            Draw2dCommand::rect(Rect::new(10.0, 20.0, 30.0, 40.0), Token::ACCENT),
            Draw2dCommand::rounded_rect(
                Rect::new(50.0, 10.0, 60.0, 25.0),
                [4.0, 4.0, 4.0, 4.0],
                Token::NONE,
            )
            .with_stroke(Token::CARD_BORDER, 2.0),
            Draw2dCommand::line(
                Vec2::new(0.0, 100.0),
                Vec2::new(100.0, 120.0),
                Token::TEXT_PRIMARY,
                2.0,
            ),
            Draw2dCommand::polyline(
                vec![
                    Vec2::new(10.0, 10.0),
                    Vec2::new(40.0, 20.0),
                    Vec2::new(70.0, 15.0),
                ],
                Token::ACCENT,
                1.5,
                true,
            ),
            Draw2dCommand::circle(Vec2::new(200.0, 100.0), 12.0, Token::ACCENT).with_opacity(0.5),
        ];

        let out = emit_draw_list(bounds, &commands, 120, true);
        // 1 个矩形 + 1 个纯描边圆角矩形 + 1 条直线 + 3 段闭合折线 + 1 个圆形 = 7
        assert_eq!(out.primitives.len(), 7);
        assert_eq!(out.payloads.len(), 4);
        assert_eq!(out.clips.len(), 1);
        assert_eq!(out.clips[0].aabb_clip, [100.0, 50.0, 500.0, 250.0]);
        for prim in &out.primitives {
            assert_eq!(prim.clip_idx, 0);
            assert_eq!(prim.depth_u16(), 120);
        }

        // Rect 坐标偏移到世界空间。
        assert_eq!(out.primitives[0].prim_type(), PrimType::RoundedRect);
        assert_eq!(out.primitives[0].local_pos, [110.0, 70.0]);
        assert_eq!(out.primitives[0].size, [30.0, 40.0]);

        // 纯描边圆角矩形应走 PrimType::Stroke。
        assert_eq!(out.primitives[1].prim_type(), PrimType::Stroke);
        assert_eq!(
            out.primitives[1].border_token_or_tex,
            u32::from(Token::CARD_BORDER.raw())
        );

        // 直线与折线均走 PrimType::Curve 且使用 fill_token_or_uv 着色。
        assert_eq!(out.primitives[2].prim_type(), PrimType::Curve);
        assert_eq!(
            out.primitives[2].fill_token_or_uv,
            u32::from(Token::TEXT_PRIMARY.raw())
        );
        assert_eq!(out.primitives[2].extra_payload_idx, 0);
        assert_eq!(out.primitives[5].extra_payload_idx, 3);

        // 圆形尺寸为 2r x 2r。
        assert_eq!(out.primitives[6].prim_type(), PrimType::RoundedRect);
        assert_eq!(out.primitives[6].local_pos, [288.0, 138.0]);
        assert_eq!(out.primitives[6].size, [24.0, 24.0]);
    }

    #[test]
    fn skips_empty_and_degenerate_inputs_and_supports_unclipped_mode() {
        let empty = emit_draw_list(Rect::new(0.0, 0.0, 100.0, 100.0), &[], 10, true);
        assert!(empty.primitives.is_empty());
        assert!(empty.clips.is_empty());

        let zero_bounds = emit_draw_list(
            Rect::new(0.0, 0.0, 0.0, 100.0),
            &[Draw2dCommand::rect(
                Rect::new(0.0, 0.0, 10.0, 10.0),
                Token::ACCENT,
            )],
            10,
            true,
        );
        assert!(zero_bounds.primitives.is_empty());

        let commands = vec![
            Draw2dCommand::rect(Rect::new(0.0, 0.0, 0.0, 10.0), Token::ACCENT),
            Draw2dCommand::circle(Vec2::new(5.0, 5.0), 0.0, Token::ACCENT),
            Draw2dCommand::line(Vec2::ZERO, Vec2::new(10.0, 10.0), Token::NONE, 2.0),
            Draw2dCommand::polyline(vec![Vec2::ZERO], Token::ACCENT, 2.0, true),
            Draw2dCommand::rect(Rect::new(2.0, 3.0, 8.0, 9.0), Token::ACCENT),
        ];
        let out = emit_draw_list(Rect::new(10.0, 20.0, 100.0, 100.0), &commands, 15, false);
        assert_eq!(out.primitives.len(), 1);
        assert!(out.clips.is_empty());
        assert_eq!(out.primitives[0].clip_idx, CLIP_NONE);
    }

    #[test]
    fn handles_high_volume_batch_of_over_1000_primitives() {
        let mut commands = Vec::with_capacity(1100);
        // 800 条柱状图矩形 + 200 条刻度线 + 1 条 101 点折线（100 段）= 1100 图元。
        for i in 0..800 {
            let x = i as f32 * 2.0;
            let h = 10.0 + ((i % 50) as f32);
            commands.push(Draw2dCommand::rect(
                Rect::new(x, 100.0 - h, 1.5, h),
                Token::ACCENT,
            ));
        }
        for i in 0..200 {
            let x = i as f32 * 8.0;
            commands.push(Draw2dCommand::line(
                Vec2::new(x, 100.0),
                Vec2::new(x, 108.0),
                Token::CARD_BORDER,
                1.0,
            ));
        }
        let poly_points: Vec<Vec2> = (0..101)
            .map(|i| Vec2::new(i as f32 * 16.0, 20.0 + ((i % 7) as f32) * 5.0))
            .collect();
        commands.push(Draw2dCommand::polyline(
            poly_points,
            Token::TEXT_PRIMARY,
            1.5,
            false,
        ));

        let out = emit_draw_list(Rect::new(0.0, 0.0, 1600.0, 120.0), &commands, 50, true);
        assert_eq!(out.primitives.len(), 1100);
        assert_eq!(out.payloads.len(), 300);
        assert_eq!(out.clips.len(), 1);
    }

    #[test]
    fn fill_polygon_triangulates_convex_and_concave_shapes_with_direct_rgba() {
        let bounds = Rect::new(10.0, 20.0, 200.0, 200.0);
        // 凹 L 形 6 边形（顺时针绕序），应剖分为 4 个互不重叠三角形。
        let l_shape = vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(80.0, 0.0),
            Vec2::new(80.0, 20.0),
            Vec2::new(20.0, 20.0),
            Vec2::new(20.0, 80.0),
            Vec2::new(0.0, 80.0),
        ];
        let tris = triangulate_polygon(&l_shape);
        assert_eq!(tris.len(), 4);
        // 校验三角剖分总面积精确等于 L 形真实面积：80*20 + 20*60 = 2800。
        let total_area: f32 = tris
            .iter()
            .map(|&[i0, i1, i2]| cross2d(l_shape[i0], l_shape[i1], l_shape[i2]).abs() * 0.5)
            .sum();
        assert!((total_area - 2800.0).abs() < 1e-2);

        let rgba = [255, 64, 128, 128];
        let cmds = vec![Draw2dCommand::fill_polygon(l_shape, rgba).with_opacity(0.6)];
        let out = emit_draw_list(bounds, &cmds, 77, true);
        assert_eq!(out.primitives.len(), 4);
        assert_eq!(out.payloads.len(), 4);
        for (idx, prim) in out.primitives.iter().enumerate() {
            assert_eq!(prim.prim_type(), PrimType::Triangle);
            assert!(WidgetOutput::primitive_uses_payload(prim));
            assert_eq!(prim.fill_token_or_uv, pack_rgba8(rgba));
            let (_, _, flags) = GpuPrimitiveInstance::unpack_type(prim.prim_type_and_flags);
            assert_ne!(flags & PrimFlags::DIRECT_RGBA_FILL.bits(), 0);
            assert_eq!(prim.extra_payload_idx, idx as u32);
            assert_eq!(prim.clip_idx, 0);
            assert_eq!(prim.depth_u16(), 77);
        }

        // 退化多边形（少于 3 点或透明色）应跳过发射。
        let degenerate = vec![
            Draw2dCommand::fill_polygon(vec![Vec2::ZERO, Vec2::new(10.0, 0.0)], rgba),
            Draw2dCommand::fill_polygon(
                vec![Vec2::ZERO, Vec2::new(10.0, 0.0), Vec2::new(0.0, 10.0)],
                [255, 0, 0, 0],
            ),
        ];
        assert!(emit_draw_list(bounds, &degenerate, 10, false)
            .primitives
            .is_empty());
    }

    #[test]
    fn emits_gradient_rect_and_checkerboard_rect_commands_in_draw_list() {
        let bounds = Rect::new(0.0, 0.0, 300.0, 200.0);
        let cmds = vec![
            Draw2dCommand::gradient_rect(
                Rect::new(0.0, 0.0, 120.0, 80.0),
                GradientDirection::Diagonal,
                [10, 20, 30, 255],
                [240, 230, 220, 255],
            ),
            Draw2dCommand::checkerboard_rect(
                Rect::new(130.0, 0.0, 120.0, 80.0),
                12.0,
                [200, 200, 200, 255],
                [140, 140, 140, 255],
            ),
        ];
        let out = emit_draw_list(bounds, &cmds, 50, false);
        assert_eq!(out.primitives.len(), 2);
        assert_eq!(out.payloads.len(), 2);
        assert!(out.payloads[0].is_direct_rgba_gradient());
        assert_eq!(out.payloads[1].p1[0], 12.0);
        assert!(WidgetOutput::primitive_uses_payload(&out.primitives[0]));
        assert!(WidgetOutput::primitive_uses_payload(&out.primitives[1]));
    }
}
