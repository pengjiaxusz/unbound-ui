//! 物理像素矢量光栅化管线：基于 `resvg` + `tiny-skia`（ADR-0078）。
//!
//! 契约要点：
//! - 单色与双色图层光栅化后提取 `px[3]` 覆盖率写入带 `1px` 透明 padding 的 R8 缓冲区；
//! - 多色 SVG 与彩色位图执行精确整数反预乘（Straight Alpha）与单趟 8-邻域 Alpha Bleeding，
//!   在深色背景动画 `BILINEAR` 采样下严格保证零黑边。

use std::io::Cursor;

use resvg::tiny_skia;
use resvg::usvg;

use crate::types::{FillRule, LineCap, LineJoin, PathIconSource, PathPaint};

/// 图标图集允许的单边最大物理像素尺寸（超出部分应走外部纹理槽位）。
pub const MAX_ICON_ATLAS_DIM: u32 = 512;

/// 按逻辑边长与窗口缩放倍率计算精确物理像素尺寸（钳制至 `1..=512`）。
#[must_use]
pub fn physical_icon_size(logical: f32, scale_factor: f32) -> u32 {
    if !logical.is_finite() || !scale_factor.is_finite() {
        return 1;
    }
    let px = (logical.max(1.0) * scale_factor.max(0.25)).round();
    (px as u32).clamp(1, MAX_ICON_ATLAS_DIM)
}

/// 稳定 64-bit FNV-1a 哈希（用于跨帧确定性图标缓存键，不依赖随机 HashState）。
#[must_use]
pub fn hash_bytes_fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// 在已有 64-bit FNV-1a 哈希值上继续混入字节序列。
#[must_use]
pub fn hash_extend_fnv1a64(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// 将 `tiny-skia` 输出的预乘 RGBA8 精确反预乘为 `unbound-gpu` 要求的直通 Alpha RGBA8。
pub fn unpremultiply_rgba8(pm: &[u8], out: &mut [u8]) {
    for (src, dst) in pm.chunks_exact(4).zip(out.chunks_exact_mut(4)) {
        let a = src[3];
        if a == 0 {
            dst.copy_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            dst.copy_from_slice(src);
        } else {
            let a32 = u32::from(a);
            let half = a32 >> 1;
            dst[0] = ((u32::from(src[0]) * 255 + half) / a32).min(255) as u8;
            dst[1] = ((u32::from(src[1]) * 255 + half) / a32).min(255) as u8;
            dst[2] = ((u32::from(src[2]) * 255 + half) / a32).min(255) as u8;
            dst[3] = a;
        }
    }
}

/// 单趟 8-邻域 Alpha Bleeding：将非透明边缘像素 RGB 外扩至相邻 `a == 0` 透明像素（保持 `a = 0`）。
///
/// 用于防止动画期 `BILINEAR` 采样跨透明边缘插值出 `[0,0,0]` 黑晕。
pub fn apply_alpha_bleeding_1pass(rgba: &mut [u8], width: u32, height: u32) {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return;
    }
    let snapshot = rgba.to_vec();
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            if snapshot[idx + 3] != 0 {
                continue;
            }
            let mut sum_r: u32 = 0;
            let mut sum_g: u32 = 0;
            let mut sum_b: u32 = 0;
            let mut count: u32 = 0;

            let y0 = y.saturating_sub(1);
            let y1 = (y + 1).min(h - 1);
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(w - 1);
            for ny in y0..=y1 {
                for nx in x0..=x1 {
                    if ny == y && nx == x {
                        continue;
                    }
                    let nidx = (ny * w + nx) * 4;
                    if snapshot[nidx + 3] > 0 {
                        sum_r += u32::from(snapshot[nidx]);
                        sum_g += u32::from(snapshot[nidx + 1]);
                        sum_b += u32::from(snapshot[nidx + 2]);
                        count += 1;
                    }
                }
            }
            if let Some(nz) = std::num::NonZeroU32::new(count) {
                rgba[idx] = (sum_r / nz) as u8;
                rgba[idx + 1] = (sum_g / nz) as u8;
                rgba[idx + 2] = (sum_b / nz) as u8;
                rgba[idx + 3] = 0;
            }
        }
    }
}

/// 将内部紧凑 R8 覆盖率图打包为四周带 `1px` 透明边界（`0x00`）的上传缓冲。
#[must_use]
pub fn pack_r8_with_padding(alpha: &[u8], phys_w: u32, phys_h: u32) -> Vec<u8> {
    let pw = (phys_w + 2) as usize;
    let ph = (phys_h + 2) as usize;
    let w = phys_w as usize;
    let h = phys_h as usize;
    let mut padded = vec![0u8; pw * ph];
    for y in 0..h {
        let src_start = y * w;
        let dst_start = (y + 1) * pw + 1;
        if src_start + w <= alpha.len() {
            padded[dst_start..dst_start + w].copy_from_slice(&alpha[src_start..src_start + w]);
        }
    }
    padded
}

/// 从直通或预乘 RGBA8 像素中提取 Alpha 通道，并打包为带 `1px` 透明边界的 R8 上传缓冲。
#[must_use]
pub fn pack_rgba_alpha_mask_padded(rgba: &[u8], phys_w: u32, phys_h: u32) -> Vec<u8> {
    let pw = (phys_w + 2) as usize;
    let ph = (phys_h + 2) as usize;
    let w = phys_w as usize;
    let h = phys_h as usize;
    let mut padded = vec![0u8; pw * ph];
    for y in 0..h {
        let dst_row = (y + 1) * pw + 1;
        for x in 0..w {
            let src_idx = (y * w + x) * 4 + 3;
            if src_idx < rgba.len() {
                padded[dst_row + x] = rgba[src_idx];
            }
        }
    }
    padded
}

/// 将直通 RGBA8 像素打包为四周带 `1px` 边界的上传缓冲并执行单趟 Alpha Bleeding。
#[must_use]
pub fn pack_rgba_straight_padded_bleed(straight_rgba: &[u8], phys_w: u32, phys_h: u32) -> Vec<u8> {
    let pw = phys_w + 2;
    let ph = phys_h + 2;
    let w = phys_w as usize;
    let h = phys_h as usize;
    let mut padded = vec![0u8; (pw as usize) * (ph as usize) * 4];
    for y in 0..h {
        let src_start = y * w * 4;
        let dst_start = ((y + 1) * (pw as usize) + 1) * 4;
        let row_bytes = w * 4;
        if src_start + row_bytes <= straight_rgba.len() {
            padded[dst_start..dst_start + row_bytes]
                .copy_from_slice(&straight_rgba[src_start..src_start + row_bytes]);
        }
    }
    apply_alpha_bleeding_1pass(&mut padded, pw, ph);
    padded
}

/// 将 SVG 文本光栅化到物理像素 `tiny-skia::Pixmap`（等比居中适应 `phys_w × phys_h`）。
fn rasterize_svg_pixmap(svg: &str, phys_w: u32, phys_h: u32) -> Option<tiny_skia::Pixmap> {
    if phys_w == 0 || phys_h == 0 || phys_w > MAX_ICON_ATLAS_DIM || phys_h > MAX_ICON_ATLAS_DIM {
        return None;
    }
    let opts = usvg::Options::default();
    let tree = usvg::Tree::from_str(svg, &opts).ok()?;
    let tree_size = tree.size();
    if tree_size.width() <= 0.0 || tree_size.height() <= 0.0 {
        return None;
    }

    let scale_x = phys_w as f32 / tree_size.width();
    let scale_y = phys_h as f32 / tree_size.height();
    let scale = scale_x.min(scale_y);
    let tx = (phys_w as f32 - tree_size.width() * scale) * 0.5;
    let ty = (phys_h as f32 - tree_size.height() * scale) * 0.5;
    let transform = tiny_skia::Transform::from_scale(scale, scale).post_translate(tx, ty);

    let mut pixmap = tiny_skia::Pixmap::new(phys_w, phys_h)?;
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Some(pixmap)
}

/// 将单色 SVG 光栅化为带 `1px` 透明边界的 R8 覆盖率掩码（尺寸 `(phys_w+2) × (phys_h+2)`）。
#[must_use]
pub fn rasterize_svg_r8(svg: &str, phys_w: u32, phys_h: u32) -> Option<Vec<u8>> {
    // 将 currentColor 统一替换为纯白，确保 resvg 产出完整不透明覆盖率。
    let normalized;
    let svg_src = if svg.contains("currentColor") {
        normalized = svg.replace("currentColor", "#ffffff");
        normalized.as_str()
    } else {
        svg
    };
    let pixmap = rasterize_svg_pixmap(svg_src, phys_w, phys_h)?;
    Some(pack_rgba_alpha_mask_padded(pixmap.data(), phys_w, phys_h))
}

/// 将多色 SVG 光栅化为带 `1px` Bleeding 边界的直通 RGBA8 缓冲（尺寸 `(phys_w+2) × (phys_h+2) × 4`）。
#[must_use]
pub fn rasterize_svg_rgba8(svg: &str, phys_w: u32, phys_h: u32) -> Option<Vec<u8>> {
    let pixmap = rasterize_svg_pixmap(svg, phys_w, phys_h)?;
    let mut straight = vec![0u8; (phys_w as usize) * (phys_h as usize) * 4];
    unpremultiply_rgba8(pixmap.data(), &mut straight);
    Some(pack_rgba_straight_padded_bleed(&straight, phys_w, phys_h))
}

/// 将 `PathIconSource` 组装为标准最小 SVG 并光栅化为带 `1px` 边界的 R8 覆盖率掩码。
#[must_use]
pub fn rasterize_path_r8(path: &PathIconSource, phys_w: u32, phys_h: u32) -> Option<Vec<u8>> {
    let svg = path_source_to_svg(path);
    rasterize_svg_r8(&svg, phys_w, phys_h)
}

/// 将 `PathIconSource` 转换为最小无 XML 冗余的纯白 `<svg>` 文本。
#[must_use]
pub fn path_source_to_svg(path: &PathIconSource) -> String {
    let vb = path.view_box;
    let vb_w = vb.size.x.max(1.0);
    let vb_h = vb.size.y.max(1.0);
    let fill_rule_str = |r: FillRule| match r {
        FillRule::NonZero => "nonzero",
        FillRule::EvenOdd => "evenodd",
    };
    let cap_str = |c: LineCap| match c {
        LineCap::Butt => "butt",
        LineCap::Round => "round",
        LineCap::Square => "square",
    };
    let join_str = |j: LineJoin| match j {
        LineJoin::Miter => "miter",
        LineJoin::Round => "round",
        LineJoin::Bevel => "bevel",
    };

    let attrs = match path.paint {
        PathPaint::Fill { fill_rule } => {
            format!(
                r##"fill="#ffffff" fill-rule="{}" stroke="none""##,
                fill_rule_str(fill_rule)
            )
        }
        PathPaint::Stroke { width, cap, join } => {
            format!(
                r##"fill="none" stroke="#ffffff" stroke-width="{width}" stroke-linecap="{}" stroke-linejoin="{}""##,
                cap_str(cap),
                join_str(join)
            )
        }
        PathPaint::FillAndStroke {
            fill_rule,
            stroke_width,
            cap,
            join,
        } => {
            format!(
                r##"fill="#ffffff" fill-rule="{}" stroke="#ffffff" stroke-width="{stroke_width}" stroke-linecap="{}" stroke-linejoin="{}""##,
                fill_rule_str(fill_rule),
                cap_str(cap),
                join_str(join)
            )
        }
    };

    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{} {} {} {}"><path d="{}" {attrs}/></svg>"#,
        vb.origin.x, vb.origin.y, vb_w, vb_h, path.data
    )
}

/// 将同时包含主色（`currentColor`）与强调色（`var(--accent-color)` / `accentColor`）的 SVG
/// 拆分为两张单色掩码 SVG，分别供双层 R8 零重光栅化管线渲染。
///
/// 返回 `(primary_layer_svg, accent_layer_svg)`。
#[must_use]
pub fn split_semantic_svg_layers(svg: &str) -> (String, String) {
    let primary_svg = svg
        .replace("var(--accent-color)", "none")
        .replace("accentColor", "none")
        .replace("currentColor", "#ffffff");
    let accent_svg = svg
        .replace("currentColor", "none")
        .replace("var(--accent-color)", "#ffffff")
        .replace("accentColor", "#ffffff");
    (primary_svg, accent_svg)
}

/// 解码 PNG 字节流为直通 Alpha RGBA8 像素数据。
#[must_use]
pub fn decode_png_rgba8(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let buf_size = reader.output_buffer_size()?;
    let mut raw = vec![0u8; buf_size];
    let info = reader.next_frame(&mut raw).ok()?;
    let w = info.width;
    let h = info.height;
    let pixels = (w as usize).checked_mul(h as usize)?;
    let src = &raw[..info.buffer_size()];

    let rgba = match info.color_type {
        png::ColorType::Rgba => src.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(pixels * 4);
            for chunk in src.chunks_exact(3) {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity(pixels * 4);
            for chunk in src.chunks_exact(2) {
                out.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity(pixels * 4);
            for &g in src {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        png::ColorType::Indexed => return None,
    };
    Some((w, h, rgba))
}

/// 对直通 RGBA8 位图做简单高质量双线性缩放至目标物理尺寸（供 `BitmapIcon`/`ImageIcon` 按 DPI 入图集）。
#[must_use]
pub fn resize_rgba8_bilinear(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
) -> Vec<u8> {
    if src_w == dst_w && src_h == dst_h {
        return src.to_vec();
    }
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return Vec::new();
    }
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let mut out = vec![0u8; dw * dh * 4];

    for y in 0..dh {
        let fy =
            ((y as f32 + 0.5) * (src_h as f32 / dst_h as f32) - 0.5).clamp(0.0, (src_h - 1) as f32);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let wy = fy - y0 as f32;

        for x in 0..dw {
            let fx = ((x as f32 + 0.5) * (src_w as f32 / dst_w as f32) - 0.5)
                .clamp(0.0, (src_w - 1) as f32);
            let x0 = fx.floor() as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let wx = fx - x0 as f32;

            let sample = |sx: usize, sy: usize| -> [f32; 4] {
                let i = (sy * sw + sx) * 4;
                let a = f32::from(src[i + 3]) / 255.0;
                // 在预乘空间插值，防止透明边缘混入脏色。
                [
                    f32::from(src[i]) * a,
                    f32::from(src[i + 1]) * a,
                    f32::from(src[i + 2]) * a,
                    a,
                ]
            };

            let p00 = sample(x0, y0);
            let p10 = sample(x1, y0);
            let p01 = sample(x0, y1);
            let p11 = sample(x1, y1);

            let w00 = (1.0 - wx) * (1.0 - wy);
            let w10 = wx * (1.0 - wy);
            let w01 = (1.0 - wx) * wy;
            let w11 = wx * wy;

            let pm_r = p00[0] * w00 + p10[0] * w10 + p01[0] * w01 + p11[0] * w11;
            let pm_g = p00[1] * w00 + p10[1] * w10 + p01[1] * w01 + p11[1] * w11;
            let pm_b = p00[2] * w00 + p10[2] * w10 + p01[2] * w01 + p11[2] * w11;
            let a = (p00[3] * w00 + p10[3] * w10 + p01[3] * w01 + p11[3] * w11).clamp(0.0, 1.0);

            let di = (y * dw + x) * 4;
            if a > 1e-4 {
                out[di] = (pm_r / a).round().clamp(0.0, 255.0) as u8;
                out[di + 1] = (pm_g / a).round().clamp(0.0, 255.0) as u8;
                out[di + 2] = (pm_b / a).round().clamp(0.0, 255.0) as u8;
                out[di + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}
