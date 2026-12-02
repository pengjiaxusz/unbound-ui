//! 非零相机原点下的 GPU 仿射变换（旋转、镜像与裁剪）离屏像素回归测试。
//!
//! 通过真实 Vulkan 离屏渲染管线与像素回读验证 `Camera::ui(640.0, 480.0, 1.0)`
//! （`camera.local = (320.0, 240.0)` 非零）下：
//! - 单位变换基准帧的四象限颜色与覆盖面积；
//! - 绕窗口中心 90° / 180° / 270° 顺时针旋转后的精确象限坐标与像素守恒；
//! - 绕图元中心与窗口中心的水平/垂直/双向镜像（负行列式不丢面、颜色精确翻转）；
//! - 旋转与水平镜像组合变换的像素精度；
//! - 结合 `GpuClipNode` 包裹与半裁场景时的防误裁与框外清零契约。

use std::f32::consts::{FRAC_PI_2, PI};

use unbound_gpu::data::{
    BlendMode, GpuClipNode, GpuPrimitiveInstance, GpuTransform, PassLayer, PrimFlags, PrimType,
    SubElement, CLIP_NONE,
};
use unbound_gpu::device::{gpu_test_guard, test_device};
use unbound_gpu::frame::{Camera, Renderer, SceneUpload};
use unbound_math::{Affine2, Color, Vec2};
use unbound_theme::Token;

const VIEWPORT_W: u32 = 640;
const VIEWPORT_H: u32 = 480;
const WINDOW_CENTER: Vec2 = Vec2::new(320.0, 240.0);

/// 非对称偏移出窗口中心的四象限测试块：`[120, 80]..[280, 200]`（宽 160 × 高 120）。
const BLOCK_MIN_X: f32 = 120.0;
const BLOCK_MIN_Y: f32 = 80.0;
const QUAD_W: f32 = 80.0;
const QUAD_H: f32 = 60.0;
const BLOCK_CENTER: Vec2 = Vec2::new(BLOCK_MIN_X + QUAD_W, BLOCK_MIN_Y + QUAD_H);
const EXPECTED_BLOCK_AREA: usize = 160 * 120;

/// 允许的 sRGB <-> 线性 f16 往返量化误差。
const CHANNEL_TOLERANCE: u8 = 6;
/// 允许的变换边缘光栅化像素数浮动上限（约 2% 面积）。
const AREA_TOLERANCE: usize = 360;

const TOKEN_RED: u32 = 10;
const TOKEN_GREEN: u32 = 11;
const TOKEN_BLUE: u32 = 12;
const TOKEN_YELLOW: u32 = 13;

const COLOR_BG: [u8; 4] = [16, 16, 20, 255];
const COLOR_RED: [u8; 4] = [240, 32, 32, 255];
const COLOR_GREEN: [u8; 4] = [32, 240, 32, 255];
const COLOR_BLUE: [u8; 4] = [32, 32, 240, 255];
const COLOR_YELLOW: [u8; 4] = [240, 240, 32, 255];

/// 单个象限的基准中心坐标与预期颜色。
#[derive(Copy, Clone, Debug)]
struct QuadrantSpec {
    name: &'static str,
    center: Vec2,
    rgba: [u8; 4],
}

const QUADRANTS: [QuadrantSpec; 4] = [
    QuadrantSpec {
        name: "top-left (red)",
        center: Vec2::new(BLOCK_MIN_X + QUAD_W * 0.5, BLOCK_MIN_Y + QUAD_H * 0.5),
        rgba: COLOR_RED,
    },
    QuadrantSpec {
        name: "top-right (green)",
        center: Vec2::new(BLOCK_MIN_X + QUAD_W * 1.5, BLOCK_MIN_Y + QUAD_H * 0.5),
        rgba: COLOR_GREEN,
    },
    QuadrantSpec {
        name: "bottom-left (blue)",
        center: Vec2::new(BLOCK_MIN_X + QUAD_W * 0.5, BLOCK_MIN_Y + QUAD_H * 1.5),
        rgba: COLOR_BLUE,
    },
    QuadrantSpec {
        name: "bottom-right (yellow)",
        center: Vec2::new(BLOCK_MIN_X + QUAD_W * 1.5, BLOCK_MIN_Y + QUAD_H * 1.5),
        rgba: COLOR_YELLOW,
    },
];

/// 初始化离屏渲染器并写入固定的背景与四象限纯色主题表。
fn create_test_renderer() -> Option<Renderer> {
    let gpu = test_device()?;
    let mut renderer =
        Renderer::new(gpu, VIEWPORT_W, VIEWPORT_H).expect("offscreen renderer creation failed");
    let mut lut = vec![[0u16; 4]; 512];
    lut[usize::from(Token::SURFACE.raw())] =
        Color::from_srgb8(COLOR_BG[0], COLOR_BG[1], COLOR_BG[2], COLOR_BG[3]).to_rgba16f();
    lut[TOKEN_RED as usize] =
        Color::from_srgb8(COLOR_RED[0], COLOR_RED[1], COLOR_RED[2], COLOR_RED[3]).to_rgba16f();
    lut[TOKEN_GREEN as usize] = Color::from_srgb8(
        COLOR_GREEN[0],
        COLOR_GREEN[1],
        COLOR_GREEN[2],
        COLOR_GREEN[3],
    )
    .to_rgba16f();
    lut[TOKEN_BLUE as usize] =
        Color::from_srgb8(COLOR_BLUE[0], COLOR_BLUE[1], COLOR_BLUE[2], COLOR_BLUE[3]).to_rgba16f();
    lut[TOKEN_YELLOW as usize] = Color::from_srgb8(
        COLOR_YELLOW[0],
        COLOR_YELLOW[1],
        COLOR_YELLOW[2],
        COLOR_YELLOW[3],
    )
    .to_rgba16f();
    renderer
        .write_theme(&lut)
        .expect("failed to upload test theme LUT");
    Some(renderer)
}

/// 构造单个直角纯色矩形图元。
fn solid_quad(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    token: u32,
    transform_idx: u32,
    clip_idx: u32,
) -> GpuPrimitiveInstance {
    GpuPrimitiveInstance {
        chunk_id: [0, 0],
        local_pos: [x, y],
        size: [w, h],
        corner_radii: [0; 4],
        border_width: 0,
        shadow_blur: 0,
        transform_idx,
        clip_idx,
        fill_token_or_uv: token,
        border_token_or_tex: token,
        prim_type_and_flags: GpuPrimitiveInstance::pack_type(
            PrimType::RoundedRect,
            BlendMode::Normal,
            PrimFlags::with_sub(SubElement::Background, PrimFlags::EMPTY).bits(),
        ),
        z_and_opacity: GpuPrimitiveInstance::pack_z_opacity(1000, 1.0),
        extra_payload_idx: 0,
    }
}

/// 构造共享同一 `transform_idx` 与 `clip_idx` 的四象限纯色矩形块。
fn build_four_quadrants(transform_idx: u32, clip_idx: u32) -> [GpuPrimitiveInstance; 4] {
    [
        solid_quad(
            BLOCK_MIN_X,
            BLOCK_MIN_Y,
            QUAD_W,
            QUAD_H,
            TOKEN_RED,
            transform_idx,
            clip_idx,
        ),
        solid_quad(
            BLOCK_MIN_X + QUAD_W,
            BLOCK_MIN_Y,
            QUAD_W,
            QUAD_H,
            TOKEN_GREEN,
            transform_idx,
            clip_idx,
        ),
        solid_quad(
            BLOCK_MIN_X,
            BLOCK_MIN_Y + QUAD_H,
            QUAD_W,
            QUAD_H,
            TOKEN_BLUE,
            transform_idx,
            clip_idx,
        ),
        solid_quad(
            BLOCK_MIN_X + QUAD_W,
            BLOCK_MIN_Y + QUAD_H,
            QUAD_W,
            QUAD_H,
            TOKEN_YELLOW,
            transform_idx,
            clip_idx,
        ),
    ]
}

/// 执行一次离屏渲染并回读完整帧缓冲（BGRA8）。
fn render_and_readback(
    renderer: &mut Renderer,
    prims: &[GpuPrimitiveInstance],
    transforms: &[GpuTransform],
    clips: &[GpuClipNode],
    generation: u64,
) -> Vec<u8> {
    let camera = Camera::ui((VIEWPORT_W as f32, VIEWPORT_H as f32), 1.0);
    assert!(
        (camera.local[0] - WINDOW_CENTER.x).abs() < 1e-4
            && (camera.local[1] - WINDOW_CENTER.y).abs() < 1e-4,
        "Camera::ui must place camera_local at non-zero window center, got {:?}",
        camera.local
    );
    let scene = SceneUpload {
        primitives: prims,
        transforms,
        clips,
        payloads: &[],
        generation,
        camera,
        key_prefix: (PassLayer::Ui as u64) << 56,
        dirty_ranges: &[],
        aux_changed: false,
        backdrops: &[],
        canvas_camera: None,
        canvas_primitive_count: 0,
    };
    renderer.render(&scene).expect("offscreen render failed");
    let pixels = renderer.read_pixels().expect("pixel readback failed");
    assert_eq!(
        pixels.len(),
        (VIEWPORT_W as usize) * (VIEWPORT_H as usize) * 4,
        "readback buffer size mismatch"
    );
    pixels
}

/// 从 BGRA8 回读缓冲中按 `(x, y)` 采样并转换为 RGBA8。
fn sample_rgba(pixels: &[u8], x: u32, y: u32) -> [u8; 4] {
    assert!(
        x < VIEWPORT_W && y < VIEWPORT_H,
        "sample coordinate ({x}, {y}) out of viewport bounds ({VIEWPORT_W}x{VIEWPORT_H})"
    );
    let idx = ((y as usize) * (VIEWPORT_W as usize) + (x as usize)) * 4;
    // `Renderer::read_pixels` 回读格式为 B8G8R8A8_SRGB，需交换 B/R 通道转为 RGBA8。
    [
        pixels[idx + 2],
        pixels[idx + 1],
        pixels[idx],
        pixels[idx + 3],
    ]
}

/// 判断两个 RGBA8 像素是否在允许的通道容差内一致。
fn rgba_matches(actual: [u8; 4], expected: [u8; 4], tol: u8) -> bool {
    actual[0].abs_diff(expected[0]) <= tol
        && actual[1].abs_diff(expected[1]) <= tol
        && actual[2].abs_diff(expected[2]) <= tol
        && actual[3].abs_diff(expected[3]) <= tol
}

/// 断言浮点逻辑坐标处的像素与期望 RGBA8 颜色一致。
fn assert_pixel_at(pixels: &[u8], pos: Vec2, expected: [u8; 4], label: &str) {
    assert!(
        pos.x >= 0.0 && pos.y >= 0.0,
        "{label}: expected screen coordinate must be non-negative, got ({}, {})",
        pos.x,
        pos.y
    );
    let x = pos.x.round() as u32;
    let y = pos.y.round() as u32;
    let actual = sample_rgba(pixels, x, y);
    assert!(
        rgba_matches(actual, expected, CHANNEL_TOLERANCE),
        "{label}: pixel at ({x}, {y}) expected RGBA {expected:?} (+/-{CHANNEL_TOLERANCE}), got {actual:?}"
    );
}

/// 统计整帧中偏离背景色的非背景像素总数。
fn count_non_background_pixels(pixels: &[u8]) -> usize {
    pixels
        .chunks_exact(4)
        .filter(|bgra| {
            let rgba = [bgra[2], bgra[1], bgra[0], bgra[3]];
            !rgba_matches(rgba, COLOR_BG, CHANNEL_TOLERANCE)
        })
        .count()
}

/// 渲染单位变换基准帧并验证四象限中心像素与基准覆盖面积。
fn render_baseline_and_verify(renderer: &mut Renderer, generation: u64) -> usize {
    let prims = build_four_quadrants(0, CLIP_NONE);
    let transforms = [GpuTransform::IDENTITY];
    let pixels = render_and_readback(renderer, &prims, &transforms, &[], generation);

    for q in QUADRANTS {
        assert_pixel_at(&pixels, q.center, q.rgba, q.name);
    }

    let baseline_count = count_non_background_pixels(&pixels);
    assert!(
        baseline_count.abs_diff(EXPECTED_BLOCK_AREA) <= AREA_TOLERANCE,
        "baseline non-background pixel count {baseline_count} diverged from expected area {EXPECTED_BLOCK_AREA} (+/-{AREA_TOLERANCE})"
    );
    baseline_count
}

#[test]
fn identity_transform_renders_four_asymmetric_quadrants_at_expected_positions() {
    let _guard = gpu_test_guard();
    let Some(mut renderer) = create_test_renderer() else {
        return;
    };

    let prims = build_four_quadrants(0, CLIP_NONE);
    let transforms = [GpuTransform::IDENTITY];
    let pixels = render_and_readback(&mut renderer, &prims, &transforms, &[], 1);

    for q in QUADRANTS {
        assert_pixel_at(&pixels, q.center, q.rgba, q.name);
    }

    // 校验块外及窗口中心像素保持背景色。
    let outside_samples = [
        ("top-left viewport corner", Vec2::new(8.0, 8.0)),
        ("above block", Vec2::new(200.0, 60.0)),
        ("left of block", Vec2::new(100.0, 140.0)),
        ("right of block", Vec2::new(300.0, 140.0)),
        ("below block", Vec2::new(200.0, 220.0)),
        ("window center", WINDOW_CENTER),
        ("bottom-right viewport corner", Vec2::new(620.0, 460.0)),
    ];
    for (label, pos) in outside_samples {
        assert_pixel_at(&pixels, pos, COLOR_BG, label);
    }

    let non_bg = count_non_background_pixels(&pixels);
    assert!(
        non_bg.abs_diff(EXPECTED_BLOCK_AREA) <= AREA_TOLERANCE,
        "identity non-background pixel count {non_bg} diverged from expected {EXPECTED_BLOCK_AREA}"
    );
    assert_eq!(
        renderer.stats.visible, 4,
        "all 4 quadrants must survive culling"
    );

    renderer.destroy();
}

#[test]
fn clockwise_rotations_around_window_center_preserve_quadrant_colors_and_area() {
    let _guard = gpu_test_guard();
    let Some(mut renderer) = create_test_renderer() else {
        return;
    };

    let baseline_count = render_baseline_and_verify(&mut renderer, 1);
    let prims = build_four_quadrants(1, CLIP_NONE);

    // 顺时针旋转角度及其在屏幕坐标系（+X 向右、+Y 向下）下相对窗口中心的解析映射。
    type OffsetMapper = fn(f32, f32) -> (f32, f32);
    let cases: [(&str, f32, OffsetMapper); 3] = [
        ("cw 90 deg", FRAC_PI_2, |dx, dy| (-dy, dx)),
        ("cw 180 deg", PI, |dx, dy| (-dx, -dy)),
        ("cw 270 deg", 3.0 * FRAC_PI_2, |dx, dy| (dy, -dx)),
    ];

    for (idx, (case_name, radians, map_offset)) in cases.iter().enumerate() {
        let affine = Affine2::around(WINDOW_CENTER, Vec2::ONE, *radians, Vec2::ZERO);
        let transforms = [GpuTransform::IDENTITY, GpuTransform::from_affine(affine)];
        let pixels = render_and_readback(&mut renderer, &prims, &transforms, &[], (idx + 2) as u64);

        for q in QUADRANTS {
            let dx = q.center.x - WINDOW_CENTER.x;
            let dy = q.center.y - WINDOW_CENTER.y;
            let (rx, ry) = map_offset(dx, dy);
            let expected_pos = Vec2::new(WINDOW_CENTER.x + rx, WINDOW_CENTER.y + ry);
            let affine_pos = affine.apply(q.center);
            assert!(
                (affine_pos.x - expected_pos.x).abs() < 1e-3
                    && (affine_pos.y - expected_pos.y).abs() < 1e-3,
                "{case_name} {}: analytic expectation {expected_pos:?} disagrees with Affine2::apply {affine_pos:?}",
                q.name
            );

            let label = format!("{case_name} {}", q.name);
            assert_pixel_at(&pixels, expected_pos, q.rgba, &label);

            // 原始未旋转位置必须退回背景色，确保图元确实发生了绕窗口中心旋转。
            let old_label = format!("{case_name} vacated original {}", q.name);
            assert_pixel_at(&pixels, q.center, COLOR_BG, &old_label);
        }

        let rotated_count = count_non_background_pixels(&pixels);
        assert!(
            rotated_count.abs_diff(baseline_count) <= AREA_TOLERANCE,
            "{case_name}: non-background pixel count {rotated_count} diverged from baseline {baseline_count} (+/-{AREA_TOLERANCE})"
        );
    }

    renderer.destroy();
}

#[test]
fn mirror_transforms_around_block_and_window_center_flip_quadrants_without_culling() {
    let _guard = gpu_test_guard();
    let Some(mut renderer) = create_test_renderer() else {
        return;
    };

    let baseline_count = render_baseline_and_verify(&mut renderer, 1);
    let prims = build_four_quadrants(1, CLIP_NONE);

    let pivots = [
        ("block center", BLOCK_CENTER, false),
        ("window center", WINDOW_CENTER, true),
    ];
    let scales = [
        ("horizontal mirror scale(-1, 1)", Vec2::new(-1.0, 1.0)),
        ("vertical mirror scale(1, -1)", Vec2::new(1.0, -1.0)),
        ("both-axis mirror scale(-1, -1)", Vec2::new(-1.0, -1.0)),
    ];

    let mut generation = 2u64;
    for (pivot_name, pivot, vacates_original) in pivots {
        for (scale_name, scale) in scales {
            let affine = Affine2::around(pivot, scale, 0.0, Vec2::ZERO);
            let transforms = [GpuTransform::IDENTITY, GpuTransform::from_affine(affine)];
            let pixels = render_and_readback(&mut renderer, &prims, &transforms, &[], generation);
            generation += 1;

            let mirrored_count = count_non_background_pixels(&pixels);
            assert!(
                mirrored_count > 0,
                "{pivot_name} / {scale_name}: rendered frame is completely background (possible backface culling)"
            );
            assert!(
                mirrored_count.abs_diff(baseline_count) <= AREA_TOLERANCE,
                "{pivot_name} / {scale_name}: non-background pixel count {mirrored_count} diverged from baseline {baseline_count} (+/-{AREA_TOLERANCE})"
            );

            for q in QUADRANTS {
                let expected_pos = Vec2::new(
                    pivot.x + (q.center.x - pivot.x) * scale.x,
                    pivot.y + (q.center.y - pivot.y) * scale.y,
                );
                let label = format!("{pivot_name} / {scale_name} {}", q.name);
                assert_pixel_at(&pixels, expected_pos, q.rgba, &label);

                if vacates_original {
                    let old_label =
                        format!("{pivot_name} / {scale_name} vacated original {}", q.name);
                    assert_pixel_at(&pixels, q.center, COLOR_BG, &old_label);
                }
            }
        }
    }

    renderer.destroy();
}

#[test]
fn combined_rotation_and_horizontal_mirror_maps_quadrants_accurately() {
    let _guard = gpu_test_guard();
    let Some(mut renderer) = create_test_renderer() else {
        return;
    };

    let baseline_count = render_baseline_and_verify(&mut renderer, 1);
    let prims = build_four_quadrants(1, CLIP_NONE);

    // `Affine2::around` 先绕枢轴执行水平镜像 `scale(-1, 1)`，再顺时针旋转 90°：
    // `(cx + dx, cy + dy)` -> `(-dx, dy)` -> `(cx - dy, cy - dx)`。
    let affine = Affine2::around(WINDOW_CENTER, Vec2::new(-1.0, 1.0), FRAC_PI_2, Vec2::ZERO);
    let transforms = [GpuTransform::IDENTITY, GpuTransform::from_affine(affine)];
    let pixels = render_and_readback(&mut renderer, &prims, &transforms, &[], 2);

    for q in QUADRANTS {
        let dx = q.center.x - WINDOW_CENTER.x;
        let dy = q.center.y - WINDOW_CENTER.y;
        let expected_pos = Vec2::new(WINDOW_CENTER.x - dy, WINDOW_CENTER.y - dx);
        let affine_pos = affine.apply(q.center);
        assert!(
            (affine_pos.x - expected_pos.x).abs() < 1e-3
                && (affine_pos.y - expected_pos.y).abs() < 1e-3,
            "combined transform {}: analytic expectation {expected_pos:?} disagrees with Affine2::apply {affine_pos:?}",
            q.name
        );

        let label = format!("cw90 + mirror_x {}", q.name);
        assert_pixel_at(&pixels, expected_pos, q.rgba, &label);

        let old_label = format!("cw90 + mirror_x vacated original {}", q.name);
        assert_pixel_at(&pixels, q.center, COLOR_BG, &old_label);
    }

    let combined_count = count_non_background_pixels(&pixels);
    assert!(
        combined_count.abs_diff(baseline_count) <= AREA_TOLERANCE,
        "cw90 + mirror_x: non-background pixel count {combined_count} diverged from baseline {baseline_count} (+/-{AREA_TOLERANCE})"
    );

    renderer.destroy();
}

/// 断言裁剪框外（保留 2px 边界抗锯齿裕度）的所有像素均为背景色。
fn assert_outside_clip_is_background(pixels: &[u8], clip_aabb: [f32; 4], case_name: &str) {
    let min_x = (clip_aabb[0].floor() as i32 - 2).max(0) as u32;
    let min_y = (clip_aabb[1].floor() as i32 - 2).max(0) as u32;
    let max_x = (clip_aabb[2].ceil() as i32 + 2).min(VIEWPORT_W as i32) as u32;
    let max_y = (clip_aabb[3].ceil() as i32 + 2).min(VIEWPORT_H as i32) as u32;

    for y in 0..VIEWPORT_H {
        for x in 0..VIEWPORT_W {
            let inside_margin = x >= min_x && x < max_x && y >= min_y && y < max_y;
            if inside_margin {
                continue;
            }
            let actual = sample_rgba(pixels, x, y);
            assert!(
                rgba_matches(actual, COLOR_BG, CHANNEL_TOLERANCE),
                "{case_name}: pixel ({x}, {y}) outside clip {clip_aabb:?} leaked non-background RGBA {actual:?}"
            );
        }
    }
}

#[test]
fn clip_node_preserves_transformed_target_and_clips_outside_pixels() {
    let _guard = gpu_test_guard();
    let Some(mut renderer) = create_test_renderer() else {
        return;
    };

    let baseline_count = render_baseline_and_verify(&mut renderer, 1);
    let clipped_prims = build_four_quadrants(1, 0);

    // 场景 1：绕窗口中心顺时针旋转 90°，目标包围盒为 `[360, 40]..[480, 200]`。
    let rot90 = Affine2::around(WINDOW_CENTER, Vec2::ONE, FRAC_PI_2, Vec2::ZERO);
    let rot90_transforms = [GpuTransform::IDENTITY, GpuTransform::from_affine(rot90)];
    let rot90_enclosing_clip = [352.0, 32.0, 488.0, 208.0];
    let rot90_pixels = render_and_readback(
        &mut renderer,
        &clipped_prims,
        &rot90_transforms,
        &[GpuClipNode::from_aabb(rot90_enclosing_clip)],
        2,
    );
    for q in QUADRANTS {
        let target = rot90.apply(q.center);
        assert_pixel_at(&rot90_pixels, target, q.rgba, "rot90 enclosing clip");
    }
    let rot90_count = count_non_background_pixels(&rot90_pixels);
    assert!(
        rot90_count.abs_diff(baseline_count) <= AREA_TOLERANCE,
        "rot90 enclosing clip: non-background count {rot90_count} diverged from baseline {baseline_count}"
    );
    assert_outside_clip_is_background(&rot90_pixels, rot90_enclosing_clip, "rot90 enclosing clip");

    // 场景 2：旋转 90° 配合半裁框 `[360, 40]..[420, 200]`，仅左半（蓝、黄）保留，右半（红、绿）被裁掉。
    let rot90_half_clip = [360.0, 40.0, 420.0, 200.0];
    let rot90_half_pixels = render_and_readback(
        &mut renderer,
        &clipped_prims,
        &rot90_transforms,
        &[GpuClipNode::from_aabb(rot90_half_clip)],
        3,
    );
    assert_pixel_at(
        &rot90_half_pixels,
        rot90.apply(QUADRANTS[2].center),
        COLOR_BLUE,
        "rot90 half clip keeps blue",
    );
    assert_pixel_at(
        &rot90_half_pixels,
        rot90.apply(QUADRANTS[3].center),
        COLOR_YELLOW,
        "rot90 half clip keeps yellow",
    );
    assert_pixel_at(
        &rot90_half_pixels,
        rot90.apply(QUADRANTS[0].center),
        COLOR_BG,
        "rot90 half clip removes red",
    );
    assert_pixel_at(
        &rot90_half_pixels,
        rot90.apply(QUADRANTS[1].center),
        COLOR_BG,
        "rot90 half clip removes green",
    );
    assert_outside_clip_is_background(&rot90_half_pixels, rot90_half_clip, "rot90 half clip");

    // 场景 3：绕窗口中心水平镜像 `scale(-1, 1)`，目标包围盒为 `[360, 80]..[520, 200]`。
    let mirror_x = Affine2::around(WINDOW_CENTER, Vec2::new(-1.0, 1.0), 0.0, Vec2::ZERO);
    let mirror_transforms = [GpuTransform::IDENTITY, GpuTransform::from_affine(mirror_x)];
    let mirror_enclosing_clip = [352.0, 72.0, 528.0, 208.0];
    let mirror_pixels = render_and_readback(
        &mut renderer,
        &clipped_prims,
        &mirror_transforms,
        &[GpuClipNode::from_aabb(mirror_enclosing_clip)],
        4,
    );
    for q in QUADRANTS {
        let target = mirror_x.apply(q.center);
        assert_pixel_at(&mirror_pixels, target, q.rgba, "mirror_x enclosing clip");
    }
    let mirror_count = count_non_background_pixels(&mirror_pixels);
    assert!(
        mirror_count.abs_diff(baseline_count) <= AREA_TOLERANCE,
        "mirror_x enclosing clip: non-background count {mirror_count} diverged from baseline {baseline_count}"
    );
    assert_outside_clip_is_background(
        &mirror_pixels,
        mirror_enclosing_clip,
        "mirror_x enclosing clip",
    );

    // 场景 4：水平镜像配合半裁框 `[360, 80]..[440, 200]`，仅左半（绿、黄）保留，右半（红、蓝）被裁掉。
    let mirror_half_clip = [360.0, 80.0, 440.0, 200.0];
    let mirror_half_pixels = render_and_readback(
        &mut renderer,
        &clipped_prims,
        &mirror_transforms,
        &[GpuClipNode::from_aabb(mirror_half_clip)],
        5,
    );
    assert_pixel_at(
        &mirror_half_pixels,
        mirror_x.apply(QUADRANTS[1].center),
        COLOR_GREEN,
        "mirror_x half clip keeps green",
    );
    assert_pixel_at(
        &mirror_half_pixels,
        mirror_x.apply(QUADRANTS[3].center),
        COLOR_YELLOW,
        "mirror_x half clip keeps yellow",
    );
    assert_pixel_at(
        &mirror_half_pixels,
        mirror_x.apply(QUADRANTS[0].center),
        COLOR_BG,
        "mirror_x half clip removes red",
    );
    assert_pixel_at(
        &mirror_half_pixels,
        mirror_x.apply(QUADRANTS[2].center),
        COLOR_BG,
        "mirror_x half clip removes blue",
    );
    assert_outside_clip_is_background(&mirror_half_pixels, mirror_half_clip, "mirror_x half clip");

    renderer.destroy();
}
