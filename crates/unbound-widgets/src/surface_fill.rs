//! GPU 程序化表面填充：四向自定义双色渐变与严格像素级正方形棋盘格。
//!
//! 两者均以单图元 + 单 48B [`GpuPayload`] 发射，复杂度恒为 `O(1)`，不随视口尺寸或缩放级别膨胀。

use unbound_gpu::data::{
    BlendMode, GpuPayload, GpuPrimitiveInstance, PrimFlags, PrimType, SubElement,
};
use unbound_math::{Rect, Vec2};
use unbound_theme::Token;

use crate::primitive::instance;
use crate::WidgetOutput;

/// GPU 渐变方向枚举（支持水平、垂直、对角与径向 4 向）。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum GradientDirection {
    /// 水平渐变：自左边缘 `(0.0, 0.5)` 过渡至右边缘 `(1.0, 0.5)`。
    #[default]
    Horizontal,
    /// 垂直渐变：自上边缘 `(0.5, 0.0)` 过渡至下边缘 `(0.5, 1.0)`。
    Vertical,
    /// 对角渐变：自左上角 `(0.0, 0.0)` 过渡至右下角 `(1.0, 1.0)`。
    Diagonal,
    /// 径向渐变：自中心 `(0.5, 0.5)` 向外半径 `(0.5, 0.5)` 扩散。
    Radial,
}

impl GradientDirection {
    /// 返回归一化局部空间中的起点/圆心与终点/半径参数 `(p0, p1)`。
    #[must_use]
    pub const fn normalized_endpoints(self) -> ([f32; 2], [f32; 2]) {
        match self {
            Self::Horizontal => ([0.0, 0.5], [1.0, 0.5]),
            Self::Vertical => ([0.5, 0.0], [0.5, 1.0]),
            Self::Diagonal => ([0.0, 0.0], [1.0, 1.0]),
            Self::Radial => ([0.5, 0.5], [0.5, 0.5]),
        }
    }

    /// 返回对应的 GPU 图元标志位（线性或径向渐变）。
    #[must_use]
    pub const fn prim_flag(self) -> PrimFlags {
        match self {
            Self::Horizontal | Self::Vertical | Self::Diagonal => PrimFlags::GRADIENT_LINEAR,
            Self::Radial => PrimFlags::GRADIENT_RADIAL,
        }
    }
}

/// GPU 自定义双色渐变表面描述符。
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct GradientSurfaceDesc {
    /// 绘制包围盒。
    pub rect: Rect,
    /// 渐变方向（水平 / 垂直 / 对角 / 径向）。
    pub direction: GradientDirection,
    /// 起点/中心 sRGB RGBA8 颜色。
    pub start_rgba: [u8; 4],
    /// 终点/外缘 sRGB RGBA8 颜色。
    pub end_rgba: [u8; 4],
    /// 插值偏置指数（`1.0` 为线性）。
    pub exponent: f32,
    /// 四角独立圆角半径 `[左上, 右上, 右下, 左下]`。
    pub radius: [f32; 4],
    /// 整体不透明度（范围 `0.0..=1.0`）。
    pub opacity: f32,
    /// 绘制顺序键。
    pub z: u16,
}

impl Default for GradientSurfaceDesc {
    fn default() -> Self {
        Self::new(
            Rect::ZERO,
            GradientDirection::Horizontal,
            [32, 32, 36, 255],
            [16, 16, 20, 255],
        )
    }
}

impl GradientSurfaceDesc {
    /// 构造指定方向与自定义双色的渐变表面描述符。
    #[must_use]
    pub const fn new(
        rect: Rect,
        direction: GradientDirection,
        start_rgba: [u8; 4],
        end_rgba: [u8; 4],
    ) -> Self {
        Self {
            rect,
            direction,
            start_rgba,
            end_rgba,
            exponent: 1.0,
            radius: [0.0; 4],
            opacity: 1.0,
            z: 80,
        }
    }

    /// 构造水平双色渐变描述符。
    #[must_use]
    pub const fn horizontal(rect: Rect, start_rgba: [u8; 4], end_rgba: [u8; 4]) -> Self {
        Self::new(rect, GradientDirection::Horizontal, start_rgba, end_rgba)
    }

    /// 构造垂直双色渐变描述符。
    #[must_use]
    pub const fn vertical(rect: Rect, start_rgba: [u8; 4], end_rgba: [u8; 4]) -> Self {
        Self::new(rect, GradientDirection::Vertical, start_rgba, end_rgba)
    }

    /// 构造对角双色渐变描述符。
    #[must_use]
    pub const fn diagonal(rect: Rect, start_rgba: [u8; 4], end_rgba: [u8; 4]) -> Self {
        Self::new(rect, GradientDirection::Diagonal, start_rgba, end_rgba)
    }

    /// 构造径向双色渐变描述符。
    #[must_use]
    pub const fn radial(rect: Rect, center_rgba: [u8; 4], edge_rgba: [u8; 4]) -> Self {
        Self::new(rect, GradientDirection::Radial, center_rgba, edge_rgba)
    }

    /// 设置渐变插值指数。
    #[must_use]
    pub const fn with_exponent(mut self, exponent: f32) -> Self {
        self.exponent = exponent;
        self
    }

    /// 设置统一圆角半径。
    #[must_use]
    pub const fn with_radius(mut self, radius: f32) -> Self {
        self.radius = [radius; 4];
        self
    }

    /// 设置四角独立圆角半径。
    #[must_use]
    pub const fn with_radii(mut self, radii: [f32; 4]) -> Self {
        self.radius = radii;
        self
    }

    /// 设置整体不透明度。
    #[must_use]
    pub const fn with_opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    /// 设置绘制顺序键。
    #[must_use]
    pub const fn with_z(mut self, z: u16) -> Self {
        self.z = z;
        self
    }
}

/// 将渐变表面描述符发射为单个 `PrimType::RoundedRect` 图元与直接 RGBA8 渐变载荷。
#[must_use]
pub fn emit_gradient_surface(desc: &GradientSurfaceDesc) -> WidgetOutput {
    if desc.rect.width() <= 0.0 || desc.rect.height() <= 0.0 || desc.opacity <= 0.0 {
        return WidgetOutput::default();
    }
    let (p0, p1) = desc.direction.normalized_endpoints();
    let exponent = if desc.exponent.is_finite() && desc.exponent > 0.0 {
        desc.exponent
    } else {
        1.0
    };
    let payload = match desc.direction {
        GradientDirection::Radial => {
            GpuPayload::gradient_radial_rgba(p0, p1, desc.start_rgba, desc.end_rgba, exponent)
        }
        GradientDirection::Horizontal
        | GradientDirection::Vertical
        | GradientDirection::Diagonal => {
            GpuPayload::gradient_linear_rgba(p0, p1, desc.start_rgba, desc.end_rgba, exponent)
        }
    };
    let mut prim = instance(
        desc.rect,
        desc.radius,
        Token::NONE,
        Token::NONE,
        0.0,
        0.0,
        PrimType::RoundedRect,
        SubElement::Background,
        desc.z,
    );
    prim.prim_type_and_flags = GpuPrimitiveInstance::pack_type(
        PrimType::RoundedRect,
        BlendMode::Normal,
        PrimFlags::with_sub(SubElement::Background, desc.direction.prim_flag()).bits(),
    );
    prim.extra_payload_idx = 0;
    prim.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(desc.z, desc.opacity.clamp(0.0, 1.0));
    WidgetOutput {
        primitives: vec![prim],
        payloads: vec![payload],
        ..WidgetOutput::default()
    }
}

/// 严格像素级正方形程序化棋盘格描述符（不随窗口或容器宽高比拉伸变形）。
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct CheckerboardDesc {
    /// 绘制包围盒。
    pub rect: Rect,
    /// 单个正方形格子的边长（逻辑像素，最小钳制为 `1.0`）。
    pub cell_size: f32,
    /// 偶数格 sRGB RGBA8 颜色。
    pub color_a: [u8; 4],
    /// 奇数格 sRGB RGBA8 颜色。
    pub color_b: [u8; 4],
    /// 棋盘格原点相对包围盒左上角的局部偏移（逻辑像素）。
    pub origin_offset: Vec2,
    /// 四角独立圆角半径 `[左上, 右上, 右下, 左下]`。
    pub radius: [f32; 4],
    /// 整体不透明度（范围 `0.0..=1.0`）。
    pub opacity: f32,
    /// 绘制顺序键。
    pub z: u16,
}

impl Default for CheckerboardDesc {
    fn default() -> Self {
        Self::new(Rect::ZERO)
    }
}

impl CheckerboardDesc {
    /// 以默认 `8px` 灰白格长创建像素正方形棋盘格描述符。
    #[must_use]
    pub const fn new(rect: Rect) -> Self {
        Self {
            rect,
            cell_size: 8.0,
            color_a: [204, 204, 204, 255],
            color_b: [153, 153, 153, 255],
            origin_offset: Vec2::ZERO,
            radius: [0.0; 4],
            opacity: 1.0,
            z: 80,
        }
    }

    /// 设置单个正方形格子的边长（逻辑像素）。
    #[must_use]
    pub const fn with_cell_size(mut self, cell_size: f32) -> Self {
        self.cell_size = cell_size;
        self
    }

    /// 设置棋盘格双色（偶数格 `color_a` 与奇数格 `color_b`）。
    #[must_use]
    pub const fn with_colors(mut self, color_a: [u8; 4], color_b: [u8; 4]) -> Self {
        self.color_a = color_a;
        self.color_b = color_b;
        self
    }

    /// 设置棋盘格原点局部偏移（逻辑像素）。
    #[must_use]
    pub const fn with_origin_offset(mut self, offset: Vec2) -> Self {
        self.origin_offset = offset;
        self
    }

    /// 设置统一圆角半径。
    #[must_use]
    pub const fn with_radius(mut self, radius: f32) -> Self {
        self.radius = [radius; 4];
        self
    }

    /// 设置四角独立圆角半径。
    #[must_use]
    pub const fn with_radii(mut self, radii: [f32; 4]) -> Self {
        self.radius = radii;
        self
    }

    /// 设置整体不透明度。
    #[must_use]
    pub const fn with_opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    /// 设置绘制顺序键。
    #[must_use]
    pub const fn with_z(mut self, z: u16) -> Self {
        self.z = z;
        self
    }
}

/// CPU 侧参考求值函数：判断指定局部坐标 `(x, y)` 落入偶数格（`false`）还是奇数格（`true`）。
///
/// 严格按像素正方形计算，与着色器 `uber.frag` 中 `PRIM_ROUNDED_RECT | FLAG_CHECKERBOARD` 数学等价。
#[must_use]
pub fn checkerboard_cell_parity(local_pos: Vec2, origin_offset: Vec2, cell_size: f32) -> bool {
    let step = if cell_size.is_finite() {
        cell_size.max(1.0)
    } else {
        8.0
    };
    let cx = ((local_pos.x - origin_offset.x) / step).floor() as i64;
    let cy = ((local_pos.y - origin_offset.y) / step).floor() as i64;
    (cx + cy).rem_euclid(2) != 0
}

/// 将程序化像素正方形棋盘格发射为单个图元与单个 [`GpuPayload::checkerboard`] 载荷。
#[must_use]
pub fn emit_checkerboard(desc: &CheckerboardDesc) -> WidgetOutput {
    if desc.rect.width() <= 0.0 || desc.rect.height() <= 0.0 || desc.opacity <= 0.0 {
        return WidgetOutput::default();
    }
    let payload = GpuPayload::checkerboard(
        [desc.origin_offset.x, desc.origin_offset.y],
        desc.cell_size,
        desc.color_a,
        desc.color_b,
    );
    let mut prim = instance(
        desc.rect,
        desc.radius,
        Token::NONE,
        Token::NONE,
        0.0,
        0.0,
        PrimType::RoundedRect,
        SubElement::Background,
        desc.z,
    );
    prim.prim_type_and_flags = GpuPrimitiveInstance::pack_type(
        PrimType::RoundedRect,
        BlendMode::Normal,
        PrimFlags::with_sub(SubElement::Background, PrimFlags::CHECKERBOARD).bits(),
    );
    prim.extra_payload_idx = 0;
    prim.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(desc.z, desc.opacity.clamp(0.0, 1.0));
    WidgetOutput {
        primitives: vec![prim],
        payloads: vec![payload],
        ..WidgetOutput::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unbound_gpu::data::unpack_rgba8;

    #[test]
    fn emits_all_four_gradient_directions_with_direct_rgba8_stops() {
        let rect = Rect::new(10.0, 20.0, 300.0, 120.0);
        let c0 = [255, 64, 32, 255];
        let c1 = [16, 128, 255, 192];

        for (dir, expected_flag, expected_p0, expected_p1) in [
            (
                GradientDirection::Horizontal,
                PrimFlags::GRADIENT_LINEAR,
                [0.0, 0.5],
                [1.0, 0.5],
            ),
            (
                GradientDirection::Vertical,
                PrimFlags::GRADIENT_LINEAR,
                [0.5, 0.0],
                [0.5, 1.0],
            ),
            (
                GradientDirection::Diagonal,
                PrimFlags::GRADIENT_LINEAR,
                [0.0, 0.0],
                [1.0, 1.0],
            ),
            (
                GradientDirection::Radial,
                PrimFlags::GRADIENT_RADIAL,
                [0.5, 0.5],
                [0.5, 0.5],
            ),
        ] {
            let desc = GradientSurfaceDesc::new(rect, dir, c0, c1)
                .with_exponent(1.2)
                .with_radius(6.0)
                .with_opacity(0.85)
                .with_z(150);
            let out = emit_gradient_surface(&desc);
            assert_eq!(out.primitives.len(), 1);
            assert_eq!(out.payloads.len(), 1);
            let prim = out.primitives[0];
            assert_eq!(prim.prim_type(), PrimType::RoundedRect);
            assert!(WidgetOutput::primitive_uses_payload(&prim));
            let (_, _, flags) = GpuPrimitiveInstance::unpack_type(prim.prim_type_and_flags);
            assert_ne!(flags & expected_flag.bits(), 0);
            assert_eq!(prim.depth_u16(), 150);

            let pl = out.payloads[0];
            assert!(pl.is_direct_rgba_gradient());
            assert_eq!(pl.p0, expected_p0);
            assert_eq!(pl.p1, expected_p1);
            assert_eq!(pl.gradient_rgba_stops(), Some((c0, c1)));
            assert!((pl.gradient_exponent() - 1.2).abs() < 1e-6);
        }
    }

    #[test]
    fn emits_pixel_square_checkerboard_invariant_to_aspect_ratio() {
        // 极端细长矩形（800×40）下仍保持 16×16 逻辑像素正方形格子。
        let desc = CheckerboardDesc::new(Rect::new(0.0, 0.0, 800.0, 40.0))
            .with_cell_size(16.0)
            .with_colors([230, 230, 230, 255], [170, 170, 170, 255])
            .with_origin_offset(Vec2::new(4.0, 4.0))
            .with_z(90);
        let out = emit_checkerboard(&desc);
        assert_eq!(out.primitives.len(), 1);
        assert_eq!(out.payloads.len(), 1);
        let prim = out.primitives[0];
        assert_eq!(prim.prim_type(), PrimType::RoundedRect);
        assert!(WidgetOutput::primitive_uses_payload(&prim));
        let (_, _, flags) = GpuPrimitiveInstance::unpack_type(prim.prim_type_and_flags);
        assert_ne!(flags & PrimFlags::CHECKERBOARD.bits(), 0);

        let pl = out.payloads[0];
        assert_eq!(pl.p0, [4.0, 4.0]);
        assert_eq!(pl.p1[0], 16.0);
        assert_eq!(unpack_rgba8(pl.extra), [230, 230, 230, 255]);
        assert_eq!(unpack_rgba8(pl.flags), [170, 170, 170, 255]);

        // 校验像素正方形奇偶交替：沿 X 和 Y 移动相同格长 16px 均翻转奇偶性。
        let p00 = checkerboard_cell_parity(Vec2::new(4.5, 4.5), Vec2::new(4.0, 4.0), 16.0);
        let p10 = checkerboard_cell_parity(Vec2::new(20.5, 4.5), Vec2::new(4.0, 4.0), 16.0);
        let p01 = checkerboard_cell_parity(Vec2::new(4.5, 20.5), Vec2::new(4.0, 4.0), 16.0);
        let p11 = checkerboard_cell_parity(Vec2::new(20.5, 20.5), Vec2::new(4.0, 4.0), 16.0);
        assert!(!p00);
        assert!(p10);
        assert!(p01);
        assert!(!p11);
    }

    #[test]
    fn skips_degenerate_gradient_and_checkerboard_rects() {
        let g = GradientSurfaceDesc::horizontal(Rect::new(0.0, 0.0, 0.0, 100.0), [0; 4], [255; 4]);
        assert!(emit_gradient_surface(&g).primitives.is_empty());

        let cb = CheckerboardDesc::new(Rect::new(0.0, 0.0, 100.0, 100.0)).with_opacity(0.0);
        assert!(emit_checkerboard(&cb).primitives.is_empty());
    }
}
