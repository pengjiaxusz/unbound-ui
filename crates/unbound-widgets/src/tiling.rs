//! 外部纹理无限平铺几何计算与 GPU 实例化/硬件 `REPEAT` 无缝发射。
//!
//! 支持任意旋转角度下的正交基向量投影、四向/双向水平/双向垂直/镜像/半砖错位平铺，以及两类渲染路径：
//! - **硬件 `REPEAT` 零缝隙单图元路径**：当外部纹理采用 [`TextureAddressMode::Repeat`]、无局部裁切
//!   且平铺模式支持硬件重复（`FourWay`/`HorizontalTwoWay`/`VerticalTwoWay`）时，
//!   在旋转后的局部坐标系中发射单个扩展四边形并设置超出 `[0, 1]` 的 UV 跨度，彻底消除图块接缝与抗锯齿发丝线；
//! - **GPU 实例化平铺路径**：当使用 `ClampToEdge`、子矩形裁切或 `Mirror`/`HalfBrick` 模式时，
//!   按可见晶格范围发射逐图块实例并共享旋转变换。

use unbound_gpu::TextureAddressMode;
use unbound_gpu::data::{
    GpuClipNode, GpuPayload, GpuPrimitiveInstance, ImageChannelMask, PrimType, SubElement,
};
use unbound_math::{Affine2, Rect, Vec2};
use unbound_theme::Token;

use crate::WidgetOutput;
use crate::primitive::instance;

/// 单次实例化平铺允许发射的最大图块实例上限（防止极小瓦片在大视口下导致内存暴涨）。
pub const MAX_TILING_INSTANCES: usize = 4096;

/// 外部纹理平铺模式。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum TilingMode {
    /// 不平铺，仅绘制原始单张纹理。
    #[default]
    None,
    /// 四向无限平铺（沿旋转后的局部 X 轴与 Y 轴双向延展）。
    FourWay,
    /// 水平双向无限平铺（仅沿旋转后的局部 X 轴双向延展）。
    HorizontalTwoWay,
    /// 垂直双向无限平铺（仅沿旋转后的局部 Y 轴双向延展）。
    VerticalTwoWay,
    /// 四向镜像平铺（相邻瓦片沿局部 X/Y 轴交替翻转 UV，消除边缘接缝）。
    Mirror,
    /// 水平双向镜像平铺（仅沿局部 X 轴双向延展，相邻瓦片交替水平翻转 UV）。
    HorizontalTwoWayMirror,
    /// 垂直双向镜像平铺（仅沿局部 Y 轴双向延展，相邻瓦片交替垂直翻转 UV）。
    VerticalTwoWayMirror,
    /// 四向半砖错位平铺（奇数行沿局部 X 轴错位半个瓦片宽度）。
    HalfBrick,
}

impl TilingMode {
    /// 是否沿局部 X 轴平铺。
    #[inline]
    #[must_use]
    pub const fn repeats_x(self) -> bool {
        matches!(
            self,
            Self::FourWay
                | Self::HorizontalTwoWay
                | Self::Mirror
                | Self::HorizontalTwoWayMirror
                | Self::HalfBrick
        )
    }

    /// 是否沿局部 Y 轴平铺。
    #[inline]
    #[must_use]
    pub const fn repeats_y(self) -> bool {
        matches!(
            self,
            Self::FourWay
                | Self::VerticalTwoWay
                | Self::Mirror
                | Self::VerticalTwoWayMirror
                | Self::HalfBrick
        )
    }

    /// 是否在局部 X 轴方向对奇数瓦片交替水平镜像翻转 UV。
    #[inline]
    #[must_use]
    pub const fn mirrors_x(self) -> bool {
        matches!(self, Self::Mirror | Self::HorizontalTwoWayMirror)
    }

    /// 是否在局部 Y 轴方向对奇数瓦片交替垂直镜像翻转 UV。
    #[inline]
    #[must_use]
    pub const fn mirrors_y(self) -> bool {
        matches!(self, Self::Mirror | Self::VerticalTwoWayMirror)
    }

    /// 是否允许走硬件 `REPEAT` 单图元零缝隙路径。
    ///
    /// [`Self::Mirror`]（交替翻转 UV）与 [`Self::HalfBrick`]（奇数行半格错位）需走 GPU 实例化瓦片路径。
    #[inline]
    #[must_use]
    pub const fn supports_hardware_repeat(self) -> bool {
        matches!(
            self,
            Self::FourWay | Self::HorizontalTwoWay | Self::VerticalTwoWay
        )
    }
}

/// 旋转后平铺晶格的正交基向量（世界/视口逻辑像素空间）。
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct TilingBasis {
    /// 基准瓦片中心点。
    pub origin_center: Vec2,
    /// 局部 X 轴单位方向向量 `(cos θ, sin θ)`。
    pub axis_u: Vec2,
    /// 局部 Y 轴单位方向向量 `(-sin θ, cos θ)`。
    pub axis_v: Vec2,
    /// 单个瓦片宽度（逻辑像素）。
    pub tile_width: f32,
    /// 单个瓦片高度（逻辑像素）。
    pub tile_height: f32,
}

impl TilingBasis {
    /// 由基准瓦片矩形与顺时针旋转角（弧度）构造平铺基向量。
    #[must_use]
    pub fn from_rect_and_rotation(tile_rect: Rect, rotation_rad: f32) -> Self {
        let angle = if rotation_rad.is_finite() {
            rotation_rad
        } else {
            0.0
        };
        let (sin_a, cos_a) = angle.sin_cos();
        Self {
            origin_center: tile_rect.center(),
            axis_u: Vec2::new(cos_a, sin_a),
            axis_v: Vec2::new(-sin_a, cos_a),
            tile_width: tile_rect.width().max(0.0),
            tile_height: tile_rect.height().max(0.0),
        }
    }

    /// 沿局部 X 轴步进一个瓦片的位移向量。
    #[inline]
    #[must_use]
    pub fn step_u(self) -> Vec2 {
        self.axis_u * self.tile_width
    }

    /// 沿局部 Y 轴步进一个瓦片的位移向量。
    #[inline]
    #[must_use]
    pub fn step_v(self) -> Vec2 {
        self.axis_v * self.tile_height
    }

    /// 计算晶格坐标 `(ix, iy)` 处瓦片在世界空间中的中心点。
    #[inline]
    #[must_use]
    pub fn tile_center(self, ix: i32, iy: i32) -> Vec2 {
        self.origin_center + self.step_u() * (ix as f32) + self.step_v() * (iy as f32)
    }
}

/// 覆盖目标视口所需的闭合晶格索引范围 `[min_x..=max_x] × [min_y..=max_y]`。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct TilingRange {
    pub min_x: i32,
    pub max_x: i32,
    pub min_y: i32,
    pub max_y: i32,
}

impl TilingRange {
    /// 仅包含中心单瓦片 `(0, 0)` 的范围。
    pub const SINGLE: Self = Self {
        min_x: 0,
        max_x: 0,
        min_y: 0,
        max_y: 0,
    };

    /// X 方向覆盖的瓦片数量。
    #[inline]
    #[must_use]
    pub const fn count_x(self) -> usize {
        if self.max_x < self.min_x {
            0
        } else {
            (self.max_x as i64 - self.min_x as i64 + 1) as usize
        }
    }

    /// Y 方向覆盖的瓦片数量。
    #[inline]
    #[must_use]
    pub const fn count_y(self) -> usize {
        if self.max_y < self.min_y {
            0
        } else {
            (self.max_y as i64 - self.min_y as i64 + 1) as usize
        }
    }

    /// 范围内的总瓦片数量。
    #[inline]
    #[must_use]
    pub const fn total_tiles(self) -> usize {
        self.count_x().saturating_mul(self.count_y())
    }
}

/// 计算任意旋转基向量下完全覆盖 `viewport` 所需的最小整数晶格索引范围。
///
/// 将视口四角投影到旋转后的正交基 `(axis_u, axis_v)`，保证任意旋转角度下均无边角漏白。
#[must_use]
pub fn compute_tiling_range(basis: TilingBasis, viewport: Rect, mode: TilingMode) -> TilingRange {
    if mode == TilingMode::None
        || basis.tile_width <= 1e-4
        || basis.tile_height <= 1e-4
        || viewport.width() <= 0.0
        || viewport.height() <= 0.0
    {
        return TilingRange::SINGLE;
    }

    let corners = [
        Vec2::new(viewport.origin.x, viewport.origin.y),
        Vec2::new(viewport.origin.x + viewport.width(), viewport.origin.y),
        Vec2::new(viewport.origin.x, viewport.origin.y + viewport.height()),
        Vec2::new(
            viewport.origin.x + viewport.width(),
            viewport.origin.y + viewport.height(),
        ),
    ];

    let mut min_u = f32::INFINITY;
    let mut max_u = f32::NEG_INFINITY;
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;

    for corner in corners {
        let delta = corner - basis.origin_center;
        let su = (delta.x * basis.axis_u.x + delta.y * basis.axis_u.y) / basis.tile_width;
        let sv = (delta.x * basis.axis_v.x + delta.y * basis.axis_v.y) / basis.tile_height;
        min_u = min_u.min(su);
        max_u = max_u.max(su);
        min_v = min_v.min(sv);
        max_v = max_v.max(sv);
    }

    let (min_x, max_x) = if mode.repeats_x() {
        // 瓦片中心在整数 `i` 处覆盖 `[i - 0.5, i + 0.5]`，额外外扩 0.5 防止浮点边界漏缝；
        // 半砖模式奇数行沿 +X 偏移 0.5 个瓦片，左边界多外扩 0.5 格确保奇数行左侧无漏白。
        let extra_left = if mode == TilingMode::HalfBrick {
            1.0
        } else {
            0.5
        };
        (
            (min_u - extra_left).floor() as i32,
            (max_u + 0.5).ceil() as i32,
        )
    } else {
        (0, 0)
    };
    let (min_y, max_y) = if mode.repeats_y() {
        ((min_v - 0.5).floor() as i32, (max_v + 0.5).ceil() as i32)
    } else {
        (0, 0)
    };

    TilingRange {
        min_x,
        max_x,
        min_y,
        max_y,
    }
}

/// 外部平铺图像发射描述符。
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct TiledImageDesc {
    /// 基准单瓦片在视口空间中的未旋转矩形。
    pub tile_rect: Rect,
    /// 可见裁剪视口（平铺延展的目标覆盖范围）。
    pub viewport: Rect,
    /// 外部纹理 Bindless 槽位。
    pub texture_layer: u32,
    /// 平铺模式。
    pub tiling_mode: TilingMode,
    /// 采样器寻址模式。
    pub address_mode: TextureAddressMode,
    /// 顺时针旋转角（弧度，绕 `tile_rect.center()` 旋转）。
    pub rotation: f32,
    /// 水平镜像标志。
    pub flip_x: bool,
    /// 垂直镜像标志。
    pub flip_y: bool,
    /// 可选采样子矩形（归一化 UV）。
    pub sample_uv: Option<Rect>,
    /// 着色色调（`Token::NONE` 保持原色）。
    pub tint: Token,
    /// RGBA 通道隔离掩码。
    pub channel_mask: ImageChannelMask,
    /// 是否启用 Alpha 混合。
    pub enable_alpha: bool,
    /// 整体不透明度。
    pub opacity: f32,
    /// 绘制顺序键。
    pub z: u16,
}

/// 发射无限平铺外部纹理的 GPU 图元集合，并同时返回需推入渲染收集器的局部旋转变换（若存在）。
///
/// 返回 `(WidgetOutput, Option<Affine2>)`：
/// - 当 `address_mode == TextureAddressMode::Repeat`、`sample_uv.is_none()` 且
///   `tiling_mode.supports_hardware_repeat()` 时，
///   使用单个扩展四边形配合硬件 `REPEAT` 采样实现真正零缝隙无限平铺；
/// - 否则（含 `Mirror` 镜像交替翻转 UV 与 `HalfBrick` 奇数行半格错位）按可见晶格范围发射 GPU 实例化瓦片
///   （受 [`MAX_TILING_INSTANCES`] 保护）。
///
/// 注意：返回的 `output.clips[0]` 为未旋转的父/视口坐标系 `desc.viewport` 裁剪框；
/// 向 [`crate::SceneCollector`] 提交时应使用 [`crate::SceneCollector::push_tiled_image`]
/// （或先于 `local_tf` 推入裁剪作用域），避免 `viewport` 被 `local_tf` 二次旋转或偏心移位。
#[must_use]
pub fn emit_tiled_image(desc: &TiledImageDesc) -> (WidgetOutput, Option<Affine2>) {
    if desc.tile_rect.width() <= 0.0
        || desc.tile_rect.height() <= 0.0
        || desc.viewport.width() <= 0.0
        || desc.viewport.height() <= 0.0
        || desc.opacity <= 0.0
    {
        return (WidgetOutput::default(), None);
    }

    let basis = TilingBasis::from_rect_and_rotation(desc.tile_rect, desc.rotation);
    let range = compute_tiling_range(basis, desc.viewport, desc.tiling_mode);
    let mut output = WidgetOutput::default();
    let clip_min = desc.viewport.min();
    let clip_max = desc.viewport.max();
    let clip_idx = output.push_clip(GpuClipNode::from_aabb([
        clip_min.x, clip_min.y, clip_max.x, clip_max.y,
    ]));

    let has_rotation = desc.rotation.abs() > 1e-6 && desc.rotation.is_finite();
    let use_hardware_repeat = desc.address_mode == TextureAddressMode::Repeat
        && desc.sample_uv.is_none()
        && desc.tiling_mode.supports_hardware_repeat();
    let opacity = desc.opacity.clamp(0.0, 1.0);

    if use_hardware_repeat {
        // 在基准瓦片的局部未旋转空间中扩展整个可见晶格区间，配合硬件 REPEAT 采样零缝隙覆盖。
        let span_x = range.count_x() as f32;
        let span_y = range.count_y() as f32;
        let expanded_rect = Rect::new(
            desc.tile_rect.origin.x + (range.min_x as f32) * desc.tile_rect.width(),
            desc.tile_rect.origin.y + (range.min_y as f32) * desc.tile_rect.height(),
            span_x * desc.tile_rect.width(),
            span_y * desc.tile_rect.height(),
        );
        let (u0, u1) = if desc.flip_x {
            (range.max_x as f32 + 1.0, range.min_x as f32)
        } else {
            (range.min_x as f32, range.max_x as f32 + 1.0)
        };
        let (v0, v1) = if desc.flip_y {
            (range.max_y as f32 + 1.0, range.min_y as f32)
        } else {
            (range.min_y as f32, range.max_y as f32 + 1.0)
        };
        let payload = GpuPayload::image_with_channel(
            [u0, v0],
            [u1, v1],
            desc.channel_mask,
            desc.enable_alpha,
        );
        let mut prim = instance(
            expanded_rect,
            [0.0; 4],
            desc.tint,
            Token::NONE,
            0.0,
            0.0,
            PrimType::Image,
            SubElement::Content,
            desc.z,
        );
        prim.border_token_or_tex = desc.texture_layer;
        prim.extra_payload_idx = 0;
        prim.clip_idx = clip_idx;
        prim.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(desc.z, opacity);
        output.primitives.push(prim);
        output.payloads.push(payload);

        let local_tf = if has_rotation {
            Some(Affine2::around(
                desc.tile_rect.center(),
                Vec2::ONE,
                desc.rotation,
                Vec2::ZERO,
            ))
        } else {
            None
        };
        return (output, local_tf);
    }

    // 实例化平铺路径：按可见晶格逐图块发射实例，共享单一旋转变换。
    let uv = desc.sample_uv.unwrap_or(Rect::new(0.0, 0.0, 1.0, 1.0));
    let u_min = uv.origin.x;
    let u_max = uv.origin.x + uv.width();
    let v_min = uv.origin.y;
    let v_max = uv.origin.y + uv.height();

    let mirrors_x = desc.tiling_mode.mirrors_x();
    let mirrors_y = desc.tiling_mode.mirrors_y();
    let is_mirror = mirrors_x || mirrors_y;
    let is_half_brick = desc.tiling_mode == TilingMode::HalfBrick;

    if is_mirror {
        // 预建 4 组 UV 翻转组合：索引 = (flip_x as u32) | ((flip_y as u32) << 1)。
        for fy in [false, true] {
            for fx in [false, true] {
                let (pu0, pu1) = if fx { (u_max, u_min) } else { (u_min, u_max) };
                let (pv0, pv1) = if fy { (v_max, v_min) } else { (v_min, v_max) };
                output.payloads.push(GpuPayload::image_with_channel(
                    [pu0, pv0],
                    [pu1, pv1],
                    desc.channel_mask,
                    desc.enable_alpha,
                ));
            }
        }
    } else {
        let (u0, u1) = if desc.flip_x {
            (u_max, u_min)
        } else {
            (u_min, u_max)
        };
        let (v0, v1) = if desc.flip_y {
            (v_max, v_min)
        } else {
            (v_min, v_max)
        };
        output.payloads.push(GpuPayload::image_with_channel(
            [u0, v0],
            [u1, v1],
            desc.channel_mask,
            desc.enable_alpha,
        ));
    }

    let capped = range.total_tiles().min(MAX_TILING_INSTANCES);
    output.primitives.reserve(capped);
    let mut emitted = 0usize;
    'outer: for iy in range.min_y..=range.max_y {
        let odd_y = iy.rem_euclid(2) == 1;
        let row_offset_x = if is_half_brick && odd_y {
            0.5 * desc.tile_rect.width()
        } else {
            0.0
        };
        for ix in range.min_x..=range.max_x {
            if emitted >= MAX_TILING_INSTANCES {
                break 'outer;
            }
            let tile_rect = Rect::new(
                desc.tile_rect.origin.x + (ix as f32) * desc.tile_rect.width() + row_offset_x,
                desc.tile_rect.origin.y + (iy as f32) * desc.tile_rect.height(),
                desc.tile_rect.width(),
                desc.tile_rect.height(),
            );
            let payload_idx = if is_mirror {
                let tile_flip_x = desc.flip_x ^ (mirrors_x && ix.rem_euclid(2) == 1);
                let tile_flip_y = desc.flip_y ^ (mirrors_y && odd_y);
                u32::from(tile_flip_x) | (u32::from(tile_flip_y) << 1)
            } else {
                0
            };
            let mut prim = instance(
                tile_rect,
                [0.0; 4],
                desc.tint,
                Token::NONE,
                0.0,
                0.0,
                PrimType::Image,
                SubElement::Content,
                desc.z,
            );
            prim.border_token_or_tex = desc.texture_layer;
            prim.extra_payload_idx = payload_idx;
            prim.clip_idx = clip_idx;
            prim.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(desc.z, opacity);
            output.primitives.push(prim);
            emitted += 1;
        }
    }

    let local_tf = if has_rotation {
        Some(Affine2::around(
            desc.tile_rect.center(),
            Vec2::ONE,
            desc.rotation,
            Vec2::ZERO,
        ))
    } else {
        None
    };
    (output, local_tf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f32::consts::FRAC_PI_4;

    #[test]
    fn tiling_basis_rotates_orthogonally_and_steps_accurately() {
        let tile = Rect::new(100.0, 100.0, 50.0, 25.0);
        let basis = TilingBasis::from_rect_and_rotation(tile, FRAC_PI_4);
        let dot = basis.axis_u.x * basis.axis_v.x + basis.axis_u.y * basis.axis_v.y;
        assert!(dot.abs() < 1e-5, "rotated axes must stay orthogonal");

        let c10 = basis.tile_center(1, 0);
        let expected_dx = 50.0 * FRAC_PI_4.cos();
        let expected_dy = 50.0 * FRAC_PI_4.sin();
        assert!((c10.x - (125.0 + expected_dx)).abs() < 1e-4);
        assert!((c10.y - (112.5 + expected_dy)).abs() < 1e-4);
    }

    #[test]
    fn computes_axis_specific_tiling_ranges_for_all_modes() {
        let tile = Rect::new(200.0, 150.0, 100.0, 100.0);
        let viewport = Rect::new(0.0, 0.0, 500.0, 400.0);
        let basis = TilingBasis::from_rect_and_rotation(tile, 0.0);

        let none = compute_tiling_range(basis, viewport, TilingMode::None);
        assert_eq!(none, TilingRange::SINGLE);

        let horiz = compute_tiling_range(basis, viewport, TilingMode::HorizontalTwoWay);
        assert!(horiz.min_x <= -2 && horiz.max_x >= 2);
        assert_eq!((horiz.min_y, horiz.max_y), (0, 0));

        let vert = compute_tiling_range(basis, viewport, TilingMode::VerticalTwoWay);
        assert_eq!((vert.min_x, vert.max_x), (0, 0));
        assert!(vert.min_y <= -1 && vert.max_y >= 2);

        let four = compute_tiling_range(basis, viewport, TilingMode::FourWay);
        assert!(four.count_x() >= 5 && four.count_y() >= 4);

        let mirror = compute_tiling_range(basis, viewport, TilingMode::Mirror);
        assert_eq!(mirror, four);

        let half_brick = compute_tiling_range(basis, viewport, TilingMode::HalfBrick);
        assert!(half_brick.min_x <= four.min_x);
        assert_eq!(half_brick.max_x, four.max_x);
        assert_eq!(
            (half_brick.min_y, half_brick.max_y),
            (four.min_y, four.max_y)
        );
    }

    #[test]
    fn repeat_mode_emits_single_seamless_quad_with_unclamped_uv_and_rotation() {
        let desc = TiledImageDesc {
            tile_rect: Rect::new(100.0, 100.0, 64.0, 64.0),
            viewport: Rect::new(0.0, 0.0, 320.0, 240.0),
            texture_layer: 52,
            tiling_mode: TilingMode::FourWay,
            address_mode: TextureAddressMode::Repeat,
            rotation: FRAC_PI_4,
            flip_x: false,
            flip_y: false,
            sample_uv: None,
            tint: Token::NONE,
            channel_mask: ImageChannelMask::Rgba,
            enable_alpha: true,
            opacity: 1.0,
            z: 690,
        };
        let (out, tf) = emit_tiled_image(&desc);
        assert_eq!(out.primitives.len(), 1);
        assert_eq!(out.payloads.len(), 1);
        assert_eq!(out.clips.len(), 1);
        assert!(tf.is_some());
        let pl = out.payloads[0];
        assert!(pl.p1[0] - pl.p0[0] >= 5.0);
        assert!(pl.p1[1] - pl.p0[1] >= 4.0);
        assert_eq!(out.primitives[0].border_token_or_tex, 52);
        assert_eq!(out.primitives[0].clip_idx, 0);
    }

    #[test]
    fn clamp_mode_emits_instanced_tiles_covering_viewport() {
        let desc = TiledImageDesc {
            tile_rect: Rect::new(100.0, 100.0, 100.0, 100.0),
            viewport: Rect::new(0.0, 0.0, 300.0, 200.0),
            texture_layer: 60,
            tiling_mode: TilingMode::HorizontalTwoWay,
            address_mode: TextureAddressMode::ClampToEdge,
            rotation: 0.0,
            flip_x: true,
            flip_y: false,
            sample_uv: None,
            tint: Token::NONE,
            channel_mask: ImageChannelMask::Rgba,
            enable_alpha: true,
            opacity: 0.75,
            z: 500,
        };
        let (out, tf) = emit_tiled_image(&desc);
        assert!(tf.is_none());
        assert!(out.primitives.len() >= 3);
        assert_eq!(out.payloads.len(), 1);
        // 水平镜像翻转 UV 端点。
        assert_eq!(out.payloads[0].p0[0], 1.0);
        assert_eq!(out.payloads[0].p1[0], 0.0);
    }

    #[test]
    fn vertical_two_way_emits_column_only_tiles_along_y() {
        let desc = TiledImageDesc {
            tile_rect: Rect::new(80.0, 100.0, 50.0, 50.0),
            viewport: Rect::new(0.0, 0.0, 300.0, 250.0),
            texture_layer: 61,
            tiling_mode: TilingMode::VerticalTwoWay,
            address_mode: TextureAddressMode::ClampToEdge,
            rotation: 0.0,
            flip_x: false,
            flip_y: false,
            sample_uv: None,
            tint: Token::NONE,
            channel_mask: ImageChannelMask::Rgba,
            enable_alpha: true,
            opacity: 1.0,
            z: 500,
        };
        let (out, tf) = emit_tiled_image(&desc);
        assert!(tf.is_none());
        assert!(out.primitives.len() >= 5);
        for prim in &out.primitives {
            // 仅沿 Y 轴扩展，所有瓦片的 X 坐标与宽度保持与基准瓦片一致。
            assert!((prim.local_pos[0] - 80.0).abs() < 1e-4);
            assert!((prim.size[0] - 50.0).abs() < 1e-4);
        }
    }

    #[test]
    fn mirror_mode_uses_instanced_tiles_with_alternating_flipped_uvs() {
        let desc = TiledImageDesc {
            tile_rect: Rect::new(100.0, 100.0, 50.0, 50.0),
            viewport: Rect::new(0.0, 0.0, 200.0, 200.0),
            texture_layer: 62,
            tiling_mode: TilingMode::Mirror,
            // 即使传入 Repeat 也必须走实例化路径，以保证相邻瓦片 UV 镜像翻转。
            address_mode: TextureAddressMode::Repeat,
            rotation: 0.0,
            flip_x: false,
            flip_y: false,
            sample_uv: None,
            tint: Token::NONE,
            channel_mask: ImageChannelMask::Rgba,
            enable_alpha: true,
            opacity: 1.0,
            z: 500,
        };
        let (out, tf) = emit_tiled_image(&desc);
        assert!(tf.is_none());
        assert!(out.primitives.len() > 1);
        assert_eq!(out.payloads.len(), 4);

        let find_uv = |x: f32, y: f32| -> ([f32; 2], [f32; 2]) {
            let prim = out
                .primitives
                .iter()
                .find(|p| (p.local_pos[0] - x).abs() < 1e-3 && (p.local_pos[1] - y).abs() < 1e-3)
                .unwrap_or_else(|| panic!("expected tile at ({x}, {y})"));
            let pl = out.payloads[prim.extra_payload_idx as usize];
            (pl.p0, pl.p1)
        };

        // (ix=0, iy=0) 基准瓦片：正向 UV。
        assert_eq!(find_uv(100.0, 100.0), ([0.0, 0.0], [1.0, 1.0]));
        // (ix=1, iy=0) 与 (ix=-1, iy=0)：水平翻转。
        assert_eq!(find_uv(150.0, 100.0), ([1.0, 0.0], [0.0, 1.0]));
        assert_eq!(find_uv(50.0, 100.0), ([1.0, 0.0], [0.0, 1.0]));
        // (ix=0, iy=1) 与 (ix=0, iy=-1)：垂直翻转。
        assert_eq!(find_uv(100.0, 150.0), ([0.0, 1.0], [1.0, 0.0]));
        assert_eq!(find_uv(100.0, 50.0), ([0.0, 1.0], [1.0, 0.0]));
        // (ix=1, iy=1)：水平与垂直同时翻转。
        assert_eq!(find_uv(150.0, 150.0), ([1.0, 1.0], [0.0, 0.0]));
    }

    #[test]
    fn single_axis_two_way_mirror_modes_only_tile_and_flip_one_axis() {
        let h_desc = TiledImageDesc {
            tile_rect: Rect::new(100.0, 100.0, 50.0, 50.0),
            viewport: Rect::new(0.0, 0.0, 200.0, 200.0),
            texture_layer: 64,
            tiling_mode: TilingMode::HorizontalTwoWayMirror,
            address_mode: TextureAddressMode::Repeat,
            rotation: 0.0,
            flip_x: false,
            flip_y: false,
            sample_uv: None,
            tint: Token::NONE,
            channel_mask: ImageChannelMask::Rgba,
            enable_alpha: true,
            opacity: 1.0,
            z: 500,
        };
        let (h_out, h_tf) = emit_tiled_image(&h_desc);
        assert!(h_tf.is_none());
        assert!(h_out.primitives.len() > 1);
        for p in &h_out.primitives {
            assert!((p.local_pos[1] - 100.0).abs() < 1e-3);
            let pl = h_out.payloads[p.extra_payload_idx as usize];
            assert!((pl.p0[1] - 0.0).abs() < 1e-5 && (pl.p1[1] - 1.0).abs() < 1e-5);
        }
        let h_even = h_out
            .primitives
            .iter()
            .find(|p| (p.local_pos[0] - 100.0).abs() < 1e-3)
            .unwrap();
        let h_odd = h_out
            .primitives
            .iter()
            .find(|p| (p.local_pos[0] - 150.0).abs() < 1e-3)
            .unwrap();
        assert_eq!(
            h_out.payloads[h_even.extra_payload_idx as usize].p0,
            [0.0, 0.0]
        );
        assert_eq!(
            h_out.payloads[h_odd.extra_payload_idx as usize].p0,
            [1.0, 0.0]
        );

        let v_desc = TiledImageDesc {
            tiling_mode: TilingMode::VerticalTwoWayMirror,
            ..h_desc
        };
        let (v_out, v_tf) = emit_tiled_image(&v_desc);
        assert!(v_tf.is_none());
        assert!(v_out.primitives.len() > 1);
        for p in &v_out.primitives {
            assert!((p.local_pos[0] - 100.0).abs() < 1e-3);
            let pl = v_out.payloads[p.extra_payload_idx as usize];
            assert!((pl.p0[0] - 0.0).abs() < 1e-5 && (pl.p1[0] - 1.0).abs() < 1e-5);
        }
        let v_even = v_out
            .primitives
            .iter()
            .find(|p| (p.local_pos[1] - 100.0).abs() < 1e-3)
            .unwrap();
        let v_odd = v_out
            .primitives
            .iter()
            .find(|p| (p.local_pos[1] - 150.0).abs() < 1e-3)
            .unwrap();
        assert_eq!(
            v_out.payloads[v_even.extra_payload_idx as usize].p0,
            [0.0, 0.0]
        );
        assert_eq!(
            v_out.payloads[v_odd.extra_payload_idx as usize].p0,
            [0.0, 1.0]
        );
    }

    #[test]
    fn half_brick_mode_offsets_odd_rows_by_half_tile_width() {
        let desc = TiledImageDesc {
            tile_rect: Rect::new(0.0, 0.0, 60.0, 40.0),
            viewport: Rect::new(0.0, 0.0, 180.0, 120.0),
            texture_layer: 63,
            tiling_mode: TilingMode::HalfBrick,
            // 即使传入 Repeat 也必须走实例化路径，以保证奇数行半格错位。
            address_mode: TextureAddressMode::Repeat,
            rotation: 0.0,
            flip_x: false,
            flip_y: false,
            sample_uv: None,
            tint: Token::NONE,
            channel_mask: ImageChannelMask::Rgba,
            enable_alpha: true,
            opacity: 1.0,
            z: 500,
        };
        let (out, tf) = emit_tiled_image(&desc);
        assert!(tf.is_none());
        assert!(out.primitives.len() > 1);
        assert_eq!(out.payloads.len(), 1);

        let even_row_xs: Vec<f32> = out
            .primitives
            .iter()
            .filter(|p| (p.local_pos[1] - 0.0).abs() < 1e-3)
            .map(|p| p.local_pos[0])
            .collect();
        let odd_row_xs: Vec<f32> = out
            .primitives
            .iter()
            .filter(|p| (p.local_pos[1] - 40.0).abs() < 1e-3)
            .map(|p| p.local_pos[0])
            .collect();

        assert!(even_row_xs.contains(&0.0));
        assert!(even_row_xs.contains(&60.0));
        assert!(even_row_xs.contains(&120.0));
        // 奇数行（iy=1, y=40）沿 +X 错位半个瓦片宽度（30px），且左边界应覆盖 x=0（含 -30.0）。
        assert!(odd_row_xs.contains(&-30.0));
        assert!(odd_row_xs.contains(&30.0));
        assert!(odd_row_xs.contains(&90.0));
        assert!(odd_row_xs.contains(&150.0));
    }

    #[test]
    fn push_tiled_image_preserves_viewport_clip_at_45_deg_and_eccentric_offset() {
        let viewport = Rect::new(40.0, 20.0, 480.0, 320.0);
        let tile_rect = Rect::new(340.0, 220.0, 80.0, 60.0);
        for (address_mode, tiling_mode) in [
            (TextureAddressMode::Repeat, TilingMode::FourWay),
            (TextureAddressMode::ClampToEdge, TilingMode::FourWay),
            (TextureAddressMode::Repeat, TilingMode::Mirror),
            (TextureAddressMode::Repeat, TilingMode::HalfBrick),
        ] {
            let desc = TiledImageDesc {
                tile_rect,
                viewport,
                texture_layer: 70,
                tiling_mode,
                address_mode,
                rotation: FRAC_PI_4,
                flip_x: false,
                flip_y: false,
                sample_uv: None,
                tint: Token::NONE,
                channel_mask: ImageChannelMask::Rgba,
                enable_alpha: true,
                opacity: 1.0,
                z: 690,
            };
            let mut collector = crate::SceneCollector::new(1);
            collector.push_tiled_image(0x7100, &desc);
            assert!(!collector.primitives.is_empty());
            let expected_clip = [40.0, 20.0, 520.0, 340.0];
            for prim in &collector.primitives {
                assert_ne!(prim.clip_idx, unbound_gpu::CLIP_NONE);
                let clip = collector.clips[prim.clip_idx as usize];
                for (i, (&actual, &exp)) in
                    clip.aabb_clip.iter().zip(expected_clip.iter()).enumerate()
                {
                    assert!(
                        (actual - exp).abs() < 1e-3,
                        "mode={tiling_mode:?} addr={address_mode:?}: clip[{i}]={actual} expected={exp}",
                    );
                }
                assert_ne!(prim.transform_idx, 0, "rotated tiling must keep local_tf");
            }
        }
    }

    #[test]
    fn push_tiled_image_preserves_viewport_clip_at_90_deg_and_free_angle() {
        use core::f32::consts::FRAC_PI_2;
        let viewport = Rect::new(0.0, 0.0, 640.0, 360.0);
        let tile_rect = Rect::new(460.0, 240.0, 100.0, 64.0);
        for rotation in [FRAC_PI_2, -FRAC_PI_2, 1.13_f32] {
            let desc = TiledImageDesc {
                tile_rect,
                viewport,
                texture_layer: 71,
                tiling_mode: TilingMode::FourWay,
                address_mode: TextureAddressMode::Repeat,
                rotation,
                flip_x: false,
                flip_y: false,
                sample_uv: None,
                tint: Token::NONE,
                channel_mask: ImageChannelMask::Rgba,
                enable_alpha: true,
                opacity: 1.0,
                z: 690,
            };
            let mut collector = crate::SceneCollector::new(1);
            collector.push_tiled_image(0x7101, &desc);
            assert_eq!(collector.primitives.len(), 1);
            let prim = collector.primitives[0];
            let clip = collector.clips[prim.clip_idx as usize];
            assert!((clip.aabb_clip[0] - 0.0).abs() < 1e-3);
            assert!((clip.aabb_clip[1] - 0.0).abs() < 1e-3);
            assert!((clip.aabb_clip[2] - 640.0).abs() < 1e-3);
            assert!((clip.aabb_clip[3] - 360.0).abs() < 1e-3);
        }
    }

    #[test]
    fn push_tiled_image_applies_outer_parent_transform_without_rotating_viewport_clip() {
        let mut collector = crate::SceneCollector::new(1);
        let parent_offset = Vec2::new(100.0, 50.0);
        collector.push_transform(unbound_gpu::GpuTransform::from_affine(
            Affine2::translation(parent_offset),
        ));
        let outer_rect = Rect::new(0.0, 0.0, 500.0, 300.0);
        collector.push_clip(GpuClipNode::from_aabb([0.0, 0.0, 500.0, 300.0]), outer_rect);

        let desc = TiledImageDesc {
            tile_rect: Rect::new(320.0, 180.0, 64.0, 64.0),
            viewport: Rect::new(20.0, 10.0, 400.0, 250.0),
            texture_layer: 72,
            tiling_mode: TilingMode::FourWay,
            address_mode: TextureAddressMode::Repeat,
            rotation: FRAC_PI_4,
            flip_x: false,
            flip_y: false,
            sample_uv: None,
            tint: Token::NONE,
            channel_mask: ImageChannelMask::Rgba,
            enable_alpha: true,
            opacity: 1.0,
            z: 690,
        };
        collector.push_tiled_image(0x7102, &desc);
        collector.pop_clip();
        collector.pop_transform();

        assert_eq!(collector.primitives.len(), 1);
        let prim = collector.primitives[0];
        let clip = collector.clips[prim.clip_idx as usize];
        // 裁剪框仅随父平移偏移 (+100, +50)，不被瓦片 45° local_tf 旋转变形。
        let expected = [120.0, 60.0, 520.0, 310.0];
        for (i, (&actual, &exp)) in clip.aabb_clip.iter().zip(expected.iter()).enumerate() {
            assert!(
                (actual - exp).abs() < 1e-3,
                "clip[{i}]={actual} expected={exp}",
            );
        }
    }
}
