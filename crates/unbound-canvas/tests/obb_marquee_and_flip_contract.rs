//! ADR-0063 纯同步契约测试：OBB 精确拉框相交、多选组 OBB、跨轴镜像翻转与修饰键优先级。

use std::f32::consts::FRAC_PI_4;

use unbound_canvas::{
    DEFAULT_TILE_HALO_PX, DEFAULT_TILE_SIZE, Handle, HandleDrag, LooseQuadtree, Marquee, Modifiers,
    Obb, Selection, SelectionMode, TilePyramidCache, TilePyramidSpec,
};
use unbound_math::{Rect, Vec2};

#[test]
fn obb_marquee_rejects_inflated_aabb_corner_and_hits_true_rotated_edge() {
    // 200x40 的矩形绕中心 (300, 300) 顺时针旋转 45°
    let obb = Obb::from_center_size(Vec2::new(300.0, 300.0), Vec2::new(200.0, 40.0), FRAC_PI_4);
    let aabb = obb.aabb();

    let mut tree = LooseQuadtree::new(1000.0);
    tree.insert(1, aabb, 0);

    // 1. 仅擦过膨胀 AABB 右上角的选框（Y-down 顺时针 +45° 时左上/右下为长轴端点，右上/左下为空隙）
    let corner_rect = Rect::new(aabb.max().x - 26.0, aabb.min().y + 2.0, 24.0, 24.0);
    assert!(
        aabb.intersects(&corner_rect),
        "sanity: corner_rect must overlap inflated AABB"
    );
    assert!(
        !obb.intersects_rect(corner_rect),
        "rotated OBB must NOT intersect marquee grazing only inflated AABB corner"
    );

    let mut corner_marquee = Marquee::new(corner_rect.min());
    corner_marquee.drag_to(corner_rect.max());
    let mut sel = Selection::new();
    corner_marquee.apply_obb(&mut tree, SelectionMode::Replace, &mut sel, |id| {
        (id == 1).then_some(obb)
    });
    assert!(
        sel.is_empty(),
        "apply_obb must NOT select entity when marquee only touches inflated AABB corner"
    );

    // 2. 擦过旋转 OBB 真实边缘的选框：必须精确相交并选中
    let corners = obb.corners(); // [NW, NE, SE, SW]
    let edge_mid = (corners[0] + corners[1]) * 0.5;
    let edge_rect = Rect::new(edge_mid.x - 4.0, edge_mid.y - 4.0, 8.0, 8.0);
    assert!(
        obb.intersects_rect(edge_rect),
        "rotated OBB must intersect marquee crossing its true edge"
    );

    let mut edge_marquee = Marquee::new(edge_rect.min());
    edge_marquee.drag_to(edge_rect.max());
    edge_marquee.apply_obb(&mut tree, SelectionMode::Replace, &mut sel, |id| {
        (id == 1).then_some(obb)
    });
    assert_eq!(
        sel.ids(),
        &[1],
        "apply_obb must select entity when marquee crosses true rotated edge"
    );
}

#[test]
fn obb_group_bounds_encloses_all_member_corners_tightly() {
    let obb_a = Obb::from_center_size(Vec2::new(100.0, 100.0), Vec2::new(80.0, 30.0), FRAC_PI_4);
    let obb_b = Obb::from_center_size(Vec2::new(220.0, 220.0), Vec2::new(60.0, 40.0), FRAC_PI_4);

    assert_eq!(Obb::group_bounds([], FRAC_PI_4), None);

    let group = Obb::group_bounds([obb_a, obb_b], FRAC_PI_4)
        .expect("non-empty member OBBs must produce group_bounds");

    // 组 OBB 必须包含两个成员的全部 8 个世界空间角点（允许 1e-3 浮点边界误差），且比未对齐 AABB 更紧致
    let inflated_group = Obb::from_center_size(
        group.center(),
        Vec2::new(group.bounds.width() + 1e-3, group.bounds.height() + 1e-3),
        group.rotation,
    );
    for corner in obb_a.corners().into_iter().chain(obb_b.corners()) {
        assert!(
            inflated_group.contains_point(corner),
            "group OBB must contain member corner {corner:?}"
        );
    }
    assert!(
        group.bounds.area() < group.aabb().area(),
        "oriented group OBB must be tighter than its world AABB"
    );

    // 通过 Selection::obb_bounds 验证同一组边界契约
    let mut sel = Selection::new();
    sel.set(&[10, 20]);
    let sel_group = sel
        .obb_bounds(FRAC_PI_4, |id| match id {
            10 => Some(obb_a),
            20 => Some(obb_b),
            _ => None,
        })
        .expect("selection obb_bounds must return Some");
    assert_eq!(sel_group, group);
}

#[test]
fn handle_drag_allow_flip_mirrors_across_anchor_vs_default_clamp() {
    let start = Rect::new(100.0, 100.0, 100.0, 80.0);
    // 从 East 手柄 (200, 140) 开始拖拽，West 锚点在 x = 100
    let start_ptr = Vec2::new(200.0, 140.0);

    // 1. 默认 allow_flip = false：向左拖过锚点 (x = 40 < 100) 应钳制，不产生负缩放
    let mut clamped_drag = HandleDrag::new(Handle::East, start, start_ptr, 24.0);
    assert!(!clamped_drag.allow_flip());
    let t_clamped = clamped_drag.update(Vec2::new(40.0, 140.0), Modifiers::NONE);
    assert!(
        !t_clamped.is_flipped_x() && !t_clamped.is_flipped_y(),
        "default HandleDrag must clamp without negative scale"
    );
    assert!(
        t_clamped.scale.x > 0.0,
        "clamped scale.x must remain positive, got {}",
        t_clamped.scale.x
    );

    // 2. 开启 allow_flip = true：向左拖过锚点到 x = 0（锚点在 100，镜像宽度 100）应产生负缩放
    let mut flip_drag = HandleDrag::new(Handle::East, start, start_ptr, 24.0).with_allow_flip(true);
    assert!(flip_drag.allow_flip());
    let t_flipped = flip_drag.update(Vec2::new(0.0, 140.0), Modifiers::NONE);
    assert!(
        t_flipped.is_flipped_x(),
        "allow_flip = true must produce negative scale.x when dragged past anchor"
    );
    assert!(!t_flipped.is_flipped_y());
    assert!(
        (t_flipped.scale.x - (-1.0)).abs() < 1e-3,
        "dragging East handle from 200 to 0 around West anchor 100 must yield scale.x == -1.0, got {}",
        t_flipped.scale.x
    );

    // 3. 旋转态 OBB 下同样支持双轴跨轴镜像
    let mut rotated_flip =
        HandleDrag::new_rotated(Handle::SouthEast, start, FRAC_PI_4, start_ptr, 24.0)
            .with_allow_flip(true);
    let nw_corner = Handle::obb_corners(start, FRAC_PI_4)[0];
    let far_past_nw = nw_corner - Vec2::new(100.0, 100.0);
    let t_rot = rotated_flip.update(far_past_nw, Modifiers::NONE);
    assert!(
        t_rot.is_flipped_x() || t_rot.is_flipped_y(),
        "rotated HandleDrag with allow_flip = true must flip when dragged past opposite anchor"
    );
}

#[test]
fn selection_mode_modifier_priority_alt_gt_ctrl_gt_shift_gt_replace() {
    // 严格校验 Alt > Ctrl > Shift > Replace 全组合
    assert_eq!(
        SelectionMode::from_modifiers(false, false, false),
        SelectionMode::Replace
    );
    assert_eq!(
        SelectionMode::from_modifiers(false, false, true),
        SelectionMode::Add
    );
    assert_eq!(
        SelectionMode::from_modifiers(false, true, false),
        SelectionMode::Toggle
    );
    assert_eq!(
        SelectionMode::from_modifiers(false, true, true),
        SelectionMode::Toggle
    );
    assert_eq!(
        SelectionMode::from_modifiers(true, false, false),
        SelectionMode::Subtract
    );
    assert_eq!(
        SelectionMode::from_modifiers(true, false, true),
        SelectionMode::Subtract
    );
    assert_eq!(
        SelectionMode::from_modifiers(true, true, false),
        SelectionMode::Subtract
    );
    assert_eq!(
        SelectionMode::from_modifiers(true, true, true),
        SelectionMode::Subtract
    );

    // 与 SelectionMode::from(Modifiers) 完全一致
    for alt in [false, true] {
        for ctrl in [false, true] {
            for shift in [false, true] {
                let mods = Modifiers { shift, alt, ctrl };
                assert_eq!(
                    SelectionMode::from(mods),
                    SelectionMode::from_modifiers(alt, ctrl, shift)
                );
            }
        }
    }
}

#[test]
fn tile_pyramid_4px_halo_uv_inset_is_exact() {
    let spec = TilePyramidSpec::new(1024, 1024, DEFAULT_TILE_SIZE);
    assert_eq!(spec.physical_tile_size(DEFAULT_TILE_HALO_PX), 520);
    let inset = spec.apply_halo_uv(Rect::new(0.0, 0.0, 1.0, 1.0), DEFAULT_TILE_HALO_PX);
    let eps = 1e-6;
    assert!((inset.min().x - 4.0 / 520.0).abs() < eps);
    assert!((inset.min().y - 4.0 / 520.0).abs() < eps);
    assert!((inset.max().x - 516.0 / 520.0).abs() < eps);
    assert!((inset.max().y - 516.0 / 520.0).abs() < eps);

    let cache = TilePyramidCache::with_halo(spec, 16, DEFAULT_TILE_HALO_PX);
    assert_eq!(cache.halo_px(), 4);
}
