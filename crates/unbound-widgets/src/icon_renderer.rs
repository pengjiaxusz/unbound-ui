//! 统一图标渲染管线：覆盖全部 8 大主流图标形态（ADR-0078）。
//!
//! 本模块将 `unbound_icons::IconSource` 统一发射为现有 `uber_normal` GPU 图元，
//! 实现零着色器修改的物理像素光栅化闭环：
//! - 单色 / 双色图层 → `u_atlas_r8[56..64]` + `PrimType::Glyph`（切换主题/Accent 零重光栅化）
//! - 多色 SVG / 全彩位图 / 系统图标 → `u_atlas_rgba[40..48]` + `PrimType::Image`（`Token::NONE` + `Nearest`）
//! - 动态矢量图标 → 解析曲线图元（零图集抖动，支持 `reduced_motion` 静态关键帧降级）

use unbound_gpu::data::{
    ExternalTextureFilter, GpuPayload, GpuPrimitiveInstance, ImageChannelMask, PrimType, SubElement,
};
use unbound_icons::{
    AnimatedIconPreset, AnimatedIconSource, BitmapIconSource, FluentIcon, FontIconSource,
    IconAtlas, IconCacheKey, IconImageData, IconLayerSource, IconObjectFit, IconRasterMode,
    IconRenderOptions, IconSource, IconVariant, ImageIconSource, LayeredIconSource, PathIconSource,
    SvgColorMode, SvgIconSource, SymbolIconSource, SystemIconKind, SystemIconSource,
    decode_png_rgba8, hash_bytes_fnv1a64, hash_extend_fnv1a64, pack_rgba_alpha_mask_padded,
    pack_rgba_straight_padded_bleed, physical_icon_size, rasterize_path_r8, rasterize_svg_r8,
    rasterize_svg_rgba8, resize_rgba8_bilinear, split_semantic_svg_layers,
};
use unbound_math::{Rect, Vec2};
use unbound_text::GlyphQuad;
use unbound_theme::Token;

use crate::WINUI_DISABLED_OPACITY;
use crate::primitive::{curve_stroke, glyphs as emit_glyphs, instance};

/// 平台原生系统图标提取回调（Windows 运行时接入 `unbound_platform::extract_system_icon_rgba`）。
pub type SystemIconExtractor<'a> = &'a dyn Fn(&SystemIconKind, u32) -> Option<Vec<u8>>;

/// 统一发射 [`IconSource`]（不注入外部字体塑形器，字体/符号图标自动走确定性内置矢量回退）。
#[allow(clippy::too_many_arguments)]
pub fn emit_icon_source(
    source: &IconSource,
    rect: Rect,
    options: IconRenderOptions,
    scale: f32,
    atlas: &mut IconAtlas,
    system_extractor: Option<SystemIconExtractor<'_>>,
    primitives: &mut Vec<GpuPrimitiveInstance>,
    payloads: &mut Vec<GpuPayload>,
) {
    emit_icon_source_with_shaper(
        source,
        rect,
        options,
        scale,
        atlas,
        system_extractor,
        |_, _, _| Vec::new(),
        primitives,
        payloads,
    );
}

/// 统一发射 [`IconSource`]，并允许宿主注入字体字形塑形回调（供 `Symbol` / `Font` 优先使用原生符号字体）。
#[allow(clippy::too_many_arguments)]
pub fn emit_icon_source_with_shaper<F>(
    source: &IconSource,
    rect: Rect,
    options: IconRenderOptions,
    scale: f32,
    atlas: &mut IconAtlas,
    system_extractor: Option<SystemIconExtractor<'_>>,
    mut shape_font: F,
    primitives: &mut Vec<GpuPrimitiveInstance>,
    payloads: &mut Vec<GpuPayload>,
) where
    F: FnMut(&str, Vec2, f32) -> Vec<GlyphQuad>,
{
    let target = centered_icon_rect(rect, options.size);
    if target.width() <= 0.0 || target.height() <= 0.0 || options.opacity <= 0.0 {
        return;
    }

    match source {
        IconSource::Fluent { icon, variant } => {
            emit_fluent_icon(
                *icon, *variant, target, options, scale, atlas, primitives, payloads,
            );
        }
        IconSource::Svg(svg) => {
            emit_svg_icon(svg, target, options, scale, atlas, primitives, payloads);
        }
        IconSource::Path(path) => {
            emit_path_icon_source(path, target, options, scale, atlas, primitives, payloads);
        }
        IconSource::Symbol(sym) => {
            emit_symbol_icon_source(
                sym,
                target,
                options,
                scale,
                atlas,
                &mut shape_font,
                primitives,
                payloads,
            );
        }
        IconSource::Font(font) => {
            emit_font_icon_source(
                font,
                target,
                options,
                scale,
                atlas,
                &mut shape_font,
                primitives,
                payloads,
            );
        }
        IconSource::Bitmap(bmp) => {
            emit_bitmap_icon_source(bmp, target, options, scale, atlas, primitives, payloads);
        }
        IconSource::Image(img) => {
            emit_image_icon_source(img, target, options, scale, atlas, primitives, payloads);
        }
        IconSource::Layered(layered) => {
            emit_layered_icon_source(
                layered,
                target,
                options,
                scale,
                atlas,
                &mut shape_font,
                primitives,
                payloads,
            );
        }
        IconSource::System(sys) => {
            emit_system_icon_source(
                sys,
                target,
                options,
                scale,
                atlas,
                system_extractor,
                primitives,
                payloads,
            );
        }
        IconSource::Animated(anim) => {
            emit_animated_icon_source(*anim, target, options, primitives, payloads);
        }
    }
}

/// 将图标对齐到容器中心，优先使用 `options.size`，否则取容器短边。
fn centered_icon_rect(rect: Rect, explicit_size: Option<f32>) -> Rect {
    let side = explicit_size
        .unwrap_or_else(|| rect.width().min(rect.height()))
        .max(0.0);
    Rect::new(
        rect.origin.x + (rect.width() - side) * 0.5,
        rect.origin.y + (rect.height() - side) * 0.5,
        side,
        side,
    )
}

/// 计算多色/位图图标在禁用态下的有效不透明度。
fn effective_color_opacity(options: IconRenderOptions) -> f32 {
    let base = options.opacity.clamp(0.0, 1.0);
    if options.disabled {
        base * WINUI_DISABLED_OPACITY
    } else {
        base
    }
}

/// 将单色 R8 图集槽位发射为 `PrimType::Glyph` 图元。
#[allow(clippy::too_many_arguments)]
fn push_r8_slot_prim(
    rect: Rect,
    layer: u32,
    uv_rect: [f32; 4],
    color: Token,
    opacity: f32,
    z: u16,
    primitives: &mut Vec<GpuPrimitiveInstance>,
    payloads: &mut Vec<GpuPayload>,
) {
    let payload_idx = payloads.len() as u32;
    payloads.push(GpuPayload {
        p0: [uv_rect[0], uv_rect[1]],
        p1: [uv_rect[2], uv_rect[3]],
        p2: [0.0, 0.0],
        line_width: 0.0,
        extra: 0,
        flags: 0,
        _reserved: [0; 3],
    });
    let mut prim = instance(
        rect,
        [0.0; 4],
        color,
        Token::NONE,
        0.0,
        0.0,
        PrimType::Glyph,
        SubElement::Content,
        z,
    );
    prim.border_token_or_tex = layer;
    prim.extra_payload_idx = payload_idx;
    prim.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(z, opacity.clamp(0.0, 1.0));
    primitives.push(prim);
}

/// 将多色 RGBA8 图集槽位或外部纹理发射为 `PrimType::Image` 图元（自动 sRGB→Linear）。
#[allow(clippy::too_many_arguments)]
fn push_rgba_slot_prim(
    rect: Rect,
    layer: u32,
    uv_rect: [f32; 4],
    tint: Token,
    opacity: f32,
    filter: ExternalTextureFilter,
    z: u16,
    primitives: &mut Vec<GpuPrimitiveInstance>,
    payloads: &mut Vec<GpuPayload>,
) {
    let payload_idx = payloads.len() as u32;
    payloads.push(GpuPayload::image_sampled(
        [uv_rect[0], uv_rect[1]],
        [uv_rect[2], uv_rect[3]],
        ImageChannelMask::Rgba,
        true,
        filter,
        false,
    ));
    let mut prim = instance(
        rect,
        [0.0; 4],
        tint,
        Token::NONE,
        0.0,
        0.0,
        PrimType::Image,
        SubElement::Content,
        z,
    );
    prim.border_token_or_tex = layer;
    prim.extra_payload_idx = payload_idx;
    prim.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(z, opacity.clamp(0.0, 1.0));
    primitives.push(prim);
}

#[allow(clippy::too_many_arguments)]
fn emit_fluent_icon(
    icon: FluentIcon,
    variant: IconVariant,
    rect: Rect,
    options: IconRenderOptions,
    scale: f32,
    atlas: &mut IconAtlas,
    primitives: &mut Vec<GpuPrimitiveInstance>,
    payloads: &mut Vec<GpuPayload>,
) {
    let phys = physical_icon_size(rect.width().min(rect.height()), scale);
    let mut h = hash_bytes_fnv1a64(b"fluent:v1:");
    h = hash_extend_fnv1a64(h, icon.name().as_bytes());
    h = hash_extend_fnv1a64(
        h,
        match variant {
            IconVariant::Regular => b":reg",
            IconVariant::Filled => b":fill",
        },
    );
    let key = IconCacheKey {
        source_hash: h,
        phys_w: phys as u16,
        phys_h: phys as u16,
        mode: IconRasterMode::Monochrome,
    };
    if let Some(slot) = atlas.get_or_insert_r8(key, || {
        let svg = icon.to_svg(variant);
        rasterize_svg_r8(&svg, phys, phys)
    }) {
        push_r8_slot_prim(
            rect,
            slot.layer,
            slot.uv_rect,
            options.effective_color(),
            options.opacity,
            options.z,
            primitives,
            payloads,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_svg_icon(
    svg: &SvgIconSource,
    rect: Rect,
    options: IconRenderOptions,
    scale: f32,
    atlas: &mut IconAtlas,
    primitives: &mut Vec<GpuPrimitiveInstance>,
    payloads: &mut Vec<GpuPayload>,
) {
    let phys = physical_icon_size(rect.width().min(rect.height()), scale);
    let raw = svg.data.as_str();
    let base_hash = hash_extend_fnv1a64(hash_bytes_fnv1a64(b"svg:v1:"), raw.as_bytes());

    match svg.color_mode {
        SvgColorMode::Monochrome => {
            let key = IconCacheKey {
                source_hash: base_hash,
                phys_w: phys as u16,
                phys_h: phys as u16,
                mode: IconRasterMode::Monochrome,
            };
            if let Some(slot) = atlas.get_or_insert_r8(key, || rasterize_svg_r8(raw, phys, phys)) {
                push_r8_slot_prim(
                    rect,
                    slot.layer,
                    slot.uv_rect,
                    options.effective_color(),
                    options.opacity,
                    options.z,
                    primitives,
                    payloads,
                );
            }
        }
        SvgColorMode::Multicolor => {
            let key = IconCacheKey {
                source_hash: base_hash,
                phys_w: phys as u16,
                phys_h: phys as u16,
                mode: IconRasterMode::Multicolor,
            };
            if let Some(slot) =
                atlas.get_or_insert_rgba8(key, || rasterize_svg_rgba8(raw, phys, phys))
            {
                push_rgba_slot_prim(
                    rect,
                    slot.layer,
                    slot.uv_rect,
                    Token::NONE,
                    effective_color_opacity(options),
                    ExternalTextureFilter::Nearest,
                    options.z,
                    primitives,
                    payloads,
                );
            }
        }
        SvgColorMode::SemanticTokens { primary, accent } => {
            let (layer0_svg, layer1_svg) = split_semantic_svg_layers(raw);
            let primary_tok = if options.disabled {
                Token::TEXT_DISABLED
            } else {
                primary
            };
            let accent_tok = if options.disabled {
                Token::TEXT_DISABLED
            } else {
                accent
            };

            let key0 = IconCacheKey {
                source_hash: base_hash,
                phys_w: phys as u16,
                phys_h: phys as u16,
                mode: IconRasterMode::DuotoneLayer(0),
            };
            if let Some(slot0) =
                atlas.get_or_insert_r8(key0, || rasterize_svg_r8(&layer0_svg, phys, phys))
            {
                push_r8_slot_prim(
                    rect,
                    slot0.layer,
                    slot0.uv_rect,
                    primary_tok,
                    options.opacity,
                    options.z,
                    primitives,
                    payloads,
                );
            }

            let key1 = IconCacheKey {
                source_hash: base_hash,
                phys_w: phys as u16,
                phys_h: phys as u16,
                mode: IconRasterMode::DuotoneLayer(1),
            };
            if let Some(slot1) =
                atlas.get_or_insert_r8(key1, || rasterize_svg_r8(&layer1_svg, phys, phys))
            {
                push_r8_slot_prim(
                    rect,
                    slot1.layer,
                    slot1.uv_rect,
                    accent_tok,
                    options.opacity,
                    options.z.saturating_add(1),
                    primitives,
                    payloads,
                );
            }
        }
    }
}

fn hash_path_source(path: &PathIconSource) -> u64 {
    let mut h = hash_bytes_fnv1a64(b"path:v1:");
    h = hash_extend_fnv1a64(h, path.data.as_bytes());
    h = hash_extend_fnv1a64(h, &path.view_box.origin.x.to_bits().to_le_bytes());
    h = hash_extend_fnv1a64(h, &path.view_box.origin.y.to_bits().to_le_bytes());
    h = hash_extend_fnv1a64(h, &path.view_box.size.x.to_bits().to_le_bytes());
    h = hash_extend_fnv1a64(h, &path.view_box.size.y.to_bits().to_le_bytes());
    let paint_tag = format!("{:?}", path.paint);
    hash_extend_fnv1a64(h, paint_tag.as_bytes())
}

#[allow(clippy::too_many_arguments)]
fn emit_path_icon_source(
    path: &PathIconSource,
    rect: Rect,
    options: IconRenderOptions,
    scale: f32,
    atlas: &mut IconAtlas,
    primitives: &mut Vec<GpuPrimitiveInstance>,
    payloads: &mut Vec<GpuPayload>,
) {
    let phys = physical_icon_size(rect.width().min(rect.height()), scale);
    let key = IconCacheKey {
        source_hash: hash_path_source(path),
        phys_w: phys as u16,
        phys_h: phys as u16,
        mode: IconRasterMode::Monochrome,
    };
    if let Some(slot) = atlas.get_or_insert_r8(key, || rasterize_path_r8(path, phys, phys)) {
        push_r8_slot_prim(
            rect,
            slot.layer,
            slot.uv_rect,
            options.effective_color(),
            options.opacity,
            options.z,
            primitives,
            payloads,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_symbol_icon_source<F>(
    sym: &SymbolIconSource,
    rect: Rect,
    options: IconRenderOptions,
    scale: f32,
    atlas: &mut IconAtlas,
    shape_font: &mut F,
    primitives: &mut Vec<GpuPrimitiveInstance>,
    payloads: &mut Vec<GpuPayload>,
) where
    F: FnMut(&str, Vec2, f32) -> Vec<GlyphQuad>,
{
    let font_size = sym
        .font_size
        .unwrap_or_else(|| rect.width().min(rect.height()))
        .max(1.0);
    let origin = Vec2::new(
        rect.origin.x + (rect.width() - font_size).max(0.0) * 0.5,
        rect.origin.y + (rect.height() - font_size).max(0.0) * 0.5,
    );
    let quads = shape_font(sym.symbol.glyph(), origin, font_size);
    if !quads.is_empty() {
        let start = primitives.len();
        emit_glyphs(
            &quads,
            options.effective_color(),
            options.z,
            primitives,
            payloads,
        );
        for p in &mut primitives[start..] {
            p.z_and_opacity =
                GpuPrimitiveInstance::pack_z_opacity(options.z, options.opacity.clamp(0.0, 1.0));
        }
        return;
    }

    // 非 Windows 或系统符号字体不可用时，确定性回退到内置 FluentIcon 矢量光栅。
    emit_fluent_icon(
        sym.symbol.fallback_fluent(),
        IconVariant::Regular,
        rect,
        options,
        scale,
        atlas,
        primitives,
        payloads,
    );
}

#[allow(clippy::too_many_arguments)]
fn emit_font_icon_source<F>(
    font: &FontIconSource,
    rect: Rect,
    options: IconRenderOptions,
    scale: f32,
    atlas: &mut IconAtlas,
    shape_font: &mut F,
    primitives: &mut Vec<GpuPrimitiveInstance>,
    payloads: &mut Vec<GpuPayload>,
) where
    F: FnMut(&str, Vec2, f32) -> Vec<GlyphQuad>,
{
    let font_size = font
        .font_size
        .unwrap_or_else(|| rect.width().min(rect.height()))
        .max(1.0);
    let origin = Vec2::new(
        rect.origin.x + (rect.width() - font_size).max(0.0) * 0.5,
        rect.origin.y + (rect.height() - font_size).max(0.0) * 0.5,
    );
    let quads = shape_font(font.glyph.as_ref(), origin, font_size);
    if !quads.is_empty() {
        let start = primitives.len();
        emit_glyphs(
            &quads,
            options.effective_color(),
            options.z,
            primitives,
            payloads,
        );
        for p in &mut primitives[start..] {
            p.z_and_opacity =
                GpuPrimitiveInstance::pack_z_opacity(options.z, options.opacity.clamp(0.0, 1.0));
        }
        for (idx, overlay) in font.overlay_layers.iter().enumerate() {
            let ov_quads = shape_font(overlay.glyph.as_ref(), origin, font_size);
            if !ov_quads.is_empty() {
                let ov_z = options.z.saturating_add(1 + idx as u16);
                let ov_start = primitives.len();
                emit_glyphs(
                    &ov_quads,
                    overlay.color.resolve(options),
                    ov_z,
                    primitives,
                    payloads,
                );
                for p in &mut primitives[ov_start..] {
                    p.z_and_opacity =
                        GpuPrimitiveInstance::pack_z_opacity(ov_z, options.opacity.clamp(0.0, 1.0));
                }
            }
        }
        return;
    }

    let fallback = font.fallback.unwrap_or(FluentIcon::AllApps);
    emit_fluent_icon(
        fallback,
        IconVariant::Regular,
        rect,
        options,
        scale,
        atlas,
        primitives,
        payloads,
    );
}

fn hash_image_data(data: &IconImageData) -> u64 {
    match data {
        IconImageData::ExternalTexture(slot) => {
            hash_extend_fnv1a64(hash_bytes_fnv1a64(b"img:ext:"), &slot.to_le_bytes())
        }
        IconImageData::InlineRgba {
            width,
            height,
            pixels,
        } => {
            let mut h = hash_bytes_fnv1a64(b"img:rgba:");
            h = hash_extend_fnv1a64(h, &width.to_le_bytes());
            h = hash_extend_fnv1a64(h, &height.to_le_bytes());
            hash_extend_fnv1a64(h, pixels)
        }
        IconImageData::InlinePng(bytes) => {
            hash_extend_fnv1a64(hash_bytes_fnv1a64(b"img:png:"), bytes.as_ref())
        }
    }
}

fn decode_image_data_rgba(data: &IconImageData) -> Option<(u32, u32, Vec<u8>)> {
    match data {
        IconImageData::ExternalTexture(_) => None,
        IconImageData::InlineRgba {
            width,
            height,
            pixels,
        } => {
            if *width == 0 || *height == 0 {
                return None;
            }
            let expected = (*width as usize)
                .saturating_mul(*height as usize)
                .saturating_mul(4);
            if pixels.len() != expected {
                return None;
            }
            Some((*width, *height, pixels.to_vec()))
        }
        IconImageData::InlinePng(bytes) => decode_png_rgba8(bytes.as_ref()),
    }
}

fn fit_icon_subrect(rect: Rect, natural_w: u32, natural_h: u32, fit: IconObjectFit) -> Rect {
    if natural_w == 0 || natural_h == 0 {
        return rect;
    }
    match fit {
        IconObjectFit::Fill | IconObjectFit::Cover => rect,
        IconObjectFit::Contain => {
            let nw = natural_w as f32;
            let nh = natural_h as f32;
            let scale = (rect.width() / nw).min(rect.height() / nh);
            let w = nw * scale;
            let h = nh * scale;
            Rect::new(
                rect.origin.x + (rect.width() - w) * 0.5,
                rect.origin.y + (rect.height() - h) * 0.5,
                w,
                h,
            )
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_bitmap_icon_source(
    bmp: &BitmapIconSource,
    rect: Rect,
    options: IconRenderOptions,
    scale: f32,
    atlas: &mut IconAtlas,
    primitives: &mut Vec<GpuPrimitiveInstance>,
    payloads: &mut Vec<GpuPayload>,
) {
    if let IconImageData::ExternalTexture(slot) = bmp.data {
        let tint = if bmp.show_as_monochrome {
            options.effective_color()
        } else {
            Token::NONE
        };
        push_rgba_slot_prim(
            rect,
            slot as u32,
            [0.0, 0.0, 1.0, 1.0],
            tint,
            effective_color_opacity(options),
            ExternalTextureFilter::Nearest,
            options.z,
            primitives,
            payloads,
        );
        return;
    }

    let phys = physical_icon_size(rect.width().min(rect.height()), scale);
    let h = hash_image_data(&bmp.data);
    if bmp.show_as_monochrome {
        let key = IconCacheKey {
            source_hash: h,
            phys_w: phys as u16,
            phys_h: phys as u16,
            mode: IconRasterMode::Monochrome,
        };
        if let Some(slot) = atlas.get_or_insert_r8(key, || {
            let (sw, sh, rgba) = decode_image_data_rgba(&bmp.data)?;
            let resized = if sw == phys && sh == phys {
                rgba
            } else {
                resize_rgba8_bilinear(&rgba, sw, sh, phys, phys)
            };
            Some(pack_rgba_alpha_mask_padded(&resized, phys, phys))
        }) {
            push_r8_slot_prim(
                rect,
                slot.layer,
                slot.uv_rect,
                options.effective_color(),
                options.opacity,
                options.z,
                primitives,
                payloads,
            );
        }
    } else {
        let key = IconCacheKey {
            source_hash: h,
            phys_w: phys as u16,
            phys_h: phys as u16,
            mode: IconRasterMode::Multicolor,
        };
        if let Some(slot) = atlas.get_or_insert_rgba8(key, || {
            let (sw, sh, rgba) = decode_image_data_rgba(&bmp.data)?;
            let resized = if sw == phys && sh == phys {
                rgba
            } else {
                resize_rgba8_bilinear(&rgba, sw, sh, phys, phys)
            };
            Some(pack_rgba_straight_padded_bleed(&resized, phys, phys))
        }) {
            push_rgba_slot_prim(
                rect,
                slot.layer,
                slot.uv_rect,
                Token::NONE,
                effective_color_opacity(options),
                ExternalTextureFilter::Nearest,
                options.z,
                primitives,
                payloads,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_image_icon_source(
    img: &ImageIconSource,
    rect: Rect,
    options: IconRenderOptions,
    scale: f32,
    atlas: &mut IconAtlas,
    primitives: &mut Vec<GpuPrimitiveInstance>,
    payloads: &mut Vec<GpuPayload>,
) {
    if let IconImageData::ExternalTexture(slot) = img.data {
        push_rgba_slot_prim(
            rect,
            slot as u32,
            [0.0, 0.0, 1.0, 1.0],
            Token::NONE,
            effective_color_opacity(options),
            ExternalTextureFilter::Nearest,
            options.z,
            primitives,
            payloads,
        );
        return;
    }

    let phys = physical_icon_size(rect.width().min(rect.height()), scale);
    let key = IconCacheKey {
        source_hash: hash_image_data(&img.data),
        phys_w: phys as u16,
        phys_h: phys as u16,
        mode: IconRasterMode::Multicolor,
    };
    let fitted = match &img.data {
        IconImageData::InlineRgba { width, height, .. } => {
            fit_icon_subrect(rect, *width, *height, img.fit)
        }
        _ => rect,
    };
    if let Some(slot) = atlas.get_or_insert_rgba8(key, || {
        let (sw, sh, rgba) = decode_image_data_rgba(&img.data)?;
        let resized = if sw == phys && sh == phys {
            rgba
        } else {
            resize_rgba8_bilinear(&rgba, sw, sh, phys, phys)
        };
        Some(pack_rgba_straight_padded_bleed(&resized, phys, phys))
    }) {
        push_rgba_slot_prim(
            fitted,
            slot.layer,
            slot.uv_rect,
            Token::NONE,
            effective_color_opacity(options),
            ExternalTextureFilter::Nearest,
            options.z,
            primitives,
            payloads,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_layered_icon_source<F>(
    layered: &LayeredIconSource,
    rect: Rect,
    options: IconRenderOptions,
    scale: f32,
    atlas: &mut IconAtlas,
    shape_font: &mut F,
    primitives: &mut Vec<GpuPrimitiveInstance>,
    payloads: &mut Vec<GpuPayload>,
) where
    F: FnMut(&str, Vec2, f32) -> Vec<GlyphQuad>,
{
    for (idx, layer) in layered.layers.iter().enumerate() {
        let layer_scale = layer.scale.max(0.05);
        let w = rect.width() * layer_scale;
        let h = rect.height() * layer_scale;
        let sub_rect = Rect::new(
            rect.origin.x + (rect.width() - w) * 0.5 + layer.offset.x * rect.width(),
            rect.origin.y + (rect.height() - h) * 0.5 + layer.offset.y * rect.height(),
            w,
            h,
        );
        let mut layer_opts = options;
        layer_opts.color = layer.color.resolve(options);
        layer_opts.opacity = (options.opacity * layer.opacity).clamp(0.0, 1.0);
        layer_opts.disabled = false;
        layer_opts.z = options.z.saturating_add(idx as u16);

        match &layer.source {
            IconLayerSource::Fluent { icon, variant } => {
                emit_fluent_icon(
                    *icon, *variant, sub_rect, layer_opts, scale, atlas, primitives, payloads,
                );
            }
            IconLayerSource::Path(path) => {
                emit_path_icon_source(
                    path, sub_rect, layer_opts, scale, atlas, primitives, payloads,
                );
            }
            IconLayerSource::Svg(svg) => {
                emit_svg_icon(
                    svg, sub_rect, layer_opts, scale, atlas, primitives, payloads,
                );
            }
            IconLayerSource::Font(font) => {
                emit_font_icon_source(
                    font, sub_rect, layer_opts, scale, atlas, shape_font, primitives, payloads,
                );
            }
            IconLayerSource::Bitmap(bmp) => {
                emit_bitmap_icon_source(
                    bmp, sub_rect, layer_opts, scale, atlas, primitives, payloads,
                );
            }
        }
    }
}

fn hash_system_kind(kind: &SystemIconKind) -> u64 {
    let mut h = hash_bytes_fnv1a64(b"sys:v1:");
    match kind {
        SystemIconKind::Stock(id) => {
            h = hash_extend_fnv1a64(h, b"stock:");
            hash_extend_fnv1a64(h, format!("{id:?}").as_bytes())
        }
        SystemIconKind::FileExtension(ext) => {
            h = hash_extend_fnv1a64(h, b"ext:");
            hash_extend_fnv1a64(h, ext.as_bytes())
        }
        SystemIconKind::FilePath(path) => {
            h = hash_extend_fnv1a64(h, b"path:");
            hash_extend_fnv1a64(h, path.to_string_lossy().as_bytes())
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_system_icon_source(
    sys: &SystemIconSource,
    rect: Rect,
    options: IconRenderOptions,
    scale: f32,
    atlas: &mut IconAtlas,
    system_extractor: Option<SystemIconExtractor<'_>>,
    primitives: &mut Vec<GpuPrimitiveInstance>,
    payloads: &mut Vec<GpuPayload>,
) {
    let phys = physical_icon_size(rect.width().min(rect.height()), scale);
    if let Some(extractor) = system_extractor {
        let key = IconCacheKey {
            source_hash: hash_system_kind(&sys.kind),
            phys_w: phys as u16,
            phys_h: phys as u16,
            mode: IconRasterMode::Multicolor,
        };
        if let Some(slot) = atlas.get_or_insert_rgba8(key, || {
            let rgba = extractor(&sys.kind, phys)?;
            if rgba.len() != (phys as usize) * (phys as usize) * 4 {
                return None;
            }
            Some(pack_rgba_straight_padded_bleed(&rgba, phys, phys))
        }) {
            push_rgba_slot_prim(
                rect,
                slot.layer,
                slot.uv_rect,
                Token::NONE,
                effective_color_opacity(options),
                ExternalTextureFilter::Nearest,
                options.z,
                primitives,
                payloads,
            );
            return;
        }
    }

    // 非 Windows 或系统提取不可用时，确定性回退到内置 FluentIcon 矢量光栅。
    emit_fluent_icon(
        sys.effective_fallback(),
        IconVariant::Regular,
        rect,
        options,
        scale,
        atlas,
        primitives,
        payloads,
    );
}

/// 发射动态/状态矢量图标（解析曲线直绘，零图集页抖动，严格遵守 `reduced_motion`）。
pub fn emit_animated_icon_source(
    anim: AnimatedIconSource,
    rect: Rect,
    options: IconRenderOptions,
    primitives: &mut Vec<GpuPrimitiveInstance>,
    payloads: &mut Vec<GpuPayload>,
) {
    let p = anim.effective_progress(options.reduced_motion);
    let color = options.effective_color();
    let side = rect.width().min(rect.height()).max(4.0);
    let cx = rect.origin.x + rect.width() * 0.5;
    let cy = rect.origin.y + rect.height() * 0.5;
    let stroke = (side * 0.085).clamp(1.2, 2.4);
    let z = options.z;

    let start_idx = primitives.len();
    let mut final_opacity = options.opacity.clamp(0.0, 1.0);

    match anim.preset {
        AnimatedIconPreset::RefreshSpin => {
            let angle = p * std::f32::consts::TAU;
            let r = side * 0.34;
            let steps = 8usize;
            let sweep = 275.0_f32.to_radians();
            let base = -40.0_f32.to_radians() + angle;
            for i in 0..steps {
                let a0 = base + sweep * (i as f32 / steps as f32);
                let a1 = base + sweep * ((i + 1) as f32 / steps as f32);
                curve_stroke(
                    [cx + r * a0.cos(), cy + r * a0.sin()],
                    [cx + r * a1.cos(), cy + r * a1.sin()],
                    stroke,
                    color,
                    z,
                    primitives,
                    payloads,
                );
            }
            // 旋转同步的箭头尖。
            let tip_a = base + sweep;
            let tip = [cx + r * tip_a.cos(), cy + r * tip_a.sin()];
            let tang = [-tip_a.sin(), tip_a.cos()];
            let rad = [tip_a.cos(), tip_a.sin()];
            let head = side * 0.16;
            let wing1 = [
                tip[0] - tang[0] * head + rad[0] * (head * 0.55),
                tip[1] - tang[1] * head + rad[1] * (head * 0.55),
            ];
            let wing2 = [
                tip[0] - tang[0] * head - rad[0] * (head * 0.65),
                tip[1] - tang[1] * head - rad[1] * (head * 0.65),
            ];
            curve_stroke(wing1, tip, stroke, color, z, primitives, payloads);
            curve_stroke(wing2, tip, stroke, color, z, primitives, payloads);
        }
        AnimatedIconPreset::Spinner => {
            let start_a = p * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let sweep =
                (0.25 + 0.55 * (p * std::f32::consts::PI).sin().abs()) * std::f32::consts::TAU;
            let r = side * 0.35;
            let steps = 8usize;
            for i in 0..steps {
                let a0 = start_a + sweep * (i as f32 / steps as f32);
                let a1 = start_a + sweep * ((i + 1) as f32 / steps as f32);
                curve_stroke(
                    [cx + r * a0.cos(), cy + r * a0.sin()],
                    [cx + r * a1.cos(), cy + r * a1.sin()],
                    stroke * 1.1,
                    color,
                    z,
                    primitives,
                    payloads,
                );
            }
        }
        AnimatedIconPreset::ChevronRotate { from_deg, to_deg } => {
            let rad = (from_deg + (to_deg - from_deg) * p).to_radians();
            let (s, c) = rad.sin_cos();
            let rot = |dx: f32, dy: f32| [cx + dx * c - dy * s, cy + dx * s + dy * c];
            let half = side * 0.24;
            let depth = side * 0.14;
            let left = rot(-half, -depth * 0.5);
            let mid = rot(0.0, depth);
            let right = rot(half, -depth * 0.5);
            curve_stroke(left, mid, stroke, color, z, primitives, payloads);
            curve_stroke(mid, right, stroke, color, z, primitives, payloads);
        }
        AnimatedIconPreset::CheckmarkDraw => {
            let p0 = [cx - side * 0.28, cy + side * 0.02];
            let p1 = [cx - side * 0.06, cy + side * 0.24];
            let p2 = [cx + side * 0.30, cy - side * 0.22];
            let t1 = (p / 0.4).clamp(0.0, 1.0);
            if t1 > 0.01 {
                let mid = [p0[0] + (p1[0] - p0[0]) * t1, p0[1] + (p1[1] - p0[1]) * t1];
                curve_stroke(p0, mid, stroke * 1.1, color, z, primitives, payloads);
            }
            if p > 0.4 {
                let t2 = ((p - 0.4) / 0.6).clamp(0.0, 1.0);
                let end = [p1[0] + (p2[0] - p1[0]) * t2, p1[1] + (p2[1] - p1[1]) * t2];
                curve_stroke(p1, end, stroke * 1.1, color, z, primitives, payloads);
            }
        }
        AnimatedIconPreset::Pulse => {
            let wave = (p * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            let r = side * (0.24 + 0.12 * wave);
            final_opacity *= 0.55 + 0.45 * wave;
            let steps = 8usize;
            for i in 0..steps {
                let a0 = std::f32::consts::TAU * (i as f32 / steps as f32);
                let a1 = std::f32::consts::TAU * ((i + 1) as f32 / steps as f32);
                curve_stroke(
                    [cx + r * a0.cos(), cy + r * a0.sin()],
                    [cx + r * a1.cos(), cy + r * a1.sin()],
                    stroke,
                    color,
                    z,
                    primitives,
                    payloads,
                );
            }
        }
        AnimatedIconPreset::MenuToBack => {
            let hw = side * 0.30;
            let dy = side * 0.20;
            let top_l = [cx - hw, cy - dy * (1.0 - p)];
            let top_r = [cx + hw * (1.0 - p * 0.75), cy - dy];
            let mid_l = [cx - hw, cy];
            let mid_r = [cx + hw, cy];
            let bot_l = [cx - hw, cy + dy * (1.0 - p)];
            let bot_r = [cx + hw * (1.0 - p * 0.75), cy + dy];
            curve_stroke(top_l, top_r, stroke, color, z, primitives, payloads);
            curve_stroke(mid_l, mid_r, stroke, color, z, primitives, payloads);
            curve_stroke(bot_l, bot_r, stroke, color, z, primitives, payloads);
        }
        AnimatedIconPreset::MenuToClose => {
            let hw = side * 0.28;
            let dy = side * 0.20;
            let top_l = [cx - hw, cy - dy];
            let top_r = [cx + hw, cy - dy + 2.0 * dy * p];
            let bot_l = [cx - hw, cy + dy];
            let bot_r = [cx + hw, cy + dy - 2.0 * dy * p];
            curve_stroke(top_l, top_r, stroke, color, z, primitives, payloads);
            if p < 0.85 {
                let mid_half = hw * (1.0 - p);
                curve_stroke(
                    [cx - mid_half, cy],
                    [cx + mid_half, cy],
                    stroke,
                    color,
                    z,
                    primitives,
                    payloads,
                );
            }
            curve_stroke(bot_l, bot_r, stroke, color, z, primitives, payloads);
        }
    }

    for prim in &mut primitives[start_idx..] {
        prim.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(z, final_opacity);
    }
}

#[cfg(test)]
mod tests {
    use unbound_icons::{
        AnimatedIconPreset, DuotonePreset, FluentIcon, IconAtlas, IconRenderOptions, IconSource,
        StockIconId, Symbol, SymbolIconSource,
    };
    use unbound_math::Rect;
    use unbound_theme::Token;

    use crate::icon_renderer::emit_icon_source;

    #[test]
    fn emits_fluent_and_duotone_icons_with_zero_reraster_on_theme_switch() {
        let mut atlas = IconAtlas::new();
        atlas.begin_frame(1);
        let rect = Rect::new(0.0, 0.0, 20.0, 20.0);

        let duotone = IconSource::duotone(DuotonePreset::NavigationPane);
        let mut prims = Vec::new();
        let mut payloads = Vec::new();
        emit_icon_source(
            &duotone,
            rect,
            IconRenderOptions::new(Token::TEXT_PRIMARY).with_accent(Token::ACCENT),
            1.5,
            &mut atlas,
            None,
            &mut prims,
            &mut payloads,
        );
        assert_eq!(prims.len(), 2);
        assert_eq!(atlas.stats().rasterizations, 2);

        // 切换强调色再次绘制，图集光栅化次数必须严格保持 2（零重光栅化）。
        atlas.begin_frame(2);
        prims.clear();
        payloads.clear();
        emit_icon_source(
            &duotone,
            rect,
            IconRenderOptions::new(Token::TEXT_PRIMARY).with_accent(Token::SUCCESS),
            1.5,
            &mut atlas,
            None,
            &mut prims,
            &mut payloads,
        );
        assert_eq!(prims.len(), 2);
        assert_eq!(atlas.stats().rasterizations, 2);
        assert_eq!(atlas.stats().cache_hits, 2);
    }

    #[test]
    fn symbol_and_system_icons_fallback_deterministically_when_platform_unavailable() {
        let mut atlas = IconAtlas::new();
        atlas.begin_frame(1);
        let rect = Rect::new(0.0, 0.0, 24.0, 24.0);
        let mut prims = Vec::new();
        let mut payloads = Vec::new();

        emit_icon_source(
            &IconSource::Symbol(SymbolIconSource::new(Symbol::Settings)),
            rect,
            IconRenderOptions::default(),
            1.0,
            &mut atlas,
            None,
            &mut prims,
            &mut payloads,
        );
        emit_icon_source(
            &IconSource::system_stock(StockIconId::Folder),
            rect,
            IconRenderOptions::default(),
            1.0,
            &mut atlas,
            None,
            &mut prims,
            &mut payloads,
        );
        emit_icon_source(
            &IconSource::animated(AnimatedIconPreset::RefreshSpin, 0.5),
            rect,
            IconRenderOptions::default().with_reduced_motion(true),
            1.0,
            &mut atlas,
            None,
            &mut prims,
            &mut payloads,
        );
        emit_icon_source(
            &IconSource::fluent(FluentIcon::Refresh),
            rect,
            IconRenderOptions::default(),
            2.0,
            &mut atlas,
            None,
            &mut prims,
            &mut payloads,
        );
        assert!(prims.len() >= 10);
    }
}
