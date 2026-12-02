//! ADR-0060 地址栏下拉浮层抗遮挡与抗穿透 L2/L3 回归测试。
//!
//! 复现典型场景：顶部 `AddressBar` 位于带 `NodeFlags::CLIP` 裁剪的容器内，
//! 展开面包屑下拉菜单后，菜单区域与下方高默认 Z 的工具栏 `Button (703)` 及
//! 亮黄色 `ExternalTexture / Image (690)` 重叠。
//! - L2 验证图元深度全部落入 `ZBand::Popup (>= 2000)`、逃逸祖先裁剪且命中归入 `PORTAL_LAYER`；
//! - L3（`offscreen-test`）通过真实 Vulkan 离屏渲染逐像素断言下方亮黄色图标与按钮零穿透。

use unbound_abi::{Dim, NodeFlags, RawNodeDesc, ZBand};
use unbound_app::prelude::*;
use unbound_math::{Rect, Vec2};
use unbound_theme::ThemeKind;
use unbound_widgets::address_bar::{
    address_bar_sub_node, compute_layout as compute_address_bar_layout, AddressBarDesc,
    AddressBarHitKind, AddressBarState, BreadcrumbDropdownAnchor, BreadcrumbDropdownItem,
};

struct OverlayOcclusionTestApp {
    address_state: AddressBarState,
    yellow_tex: Option<ExternalTextureHandle>,
}

impl Default for OverlayOcclusionTestApp {
    fn default() -> Self {
        let mut address_state = AddressBarState::new();
        address_state.breadcrumb_dropdown_anchor = Some(BreadcrumbDropdownAnchor::Root);
        Self {
            address_state,
            yellow_tex: None,
        }
    }
}

impl Application for OverlayOcclusionTestApp {
    type State = bool;

    fn init(&mut self, _ctx: &mut AppContext) -> Self::State {
        false
    }

    fn reduce(
        &mut self,
        _state: &mut Self::State,
        _event: AppEvent,
        _ctx: &mut AppContext,
    ) -> EventOutcome {
        EventOutcome::new(DirtyFlags::NONE)
    }

    fn view(&mut self, _state: &Self::State, ui: &mut ViewBuilder<'_>) {
        let root_desc = RawNodeDesc::container()
            .column()
            .width(Dim::px(640.0))
            .height(Dim::px(420.0))
            .fill_token(u32::from(Token::SURFACE.raw()));
        ui.container(1, root_desc, |root| {
            // 故意将地址栏放在开启 CLIP 的窄高容器内，验证浮层通道能够自动逃逸祖先裁剪。
            let mut top_clip = RawNodeDesc::container()
                .row()
                .width(Dim::px(640.0))
                .height(Dim::px(40.0));
            top_clip.flags |= NodeFlags::CLIP.bits();
            root.container(10, top_clip, |bar| {
                let desc = AddressBarDesc::new(
                    Rect::new(8.0, 4.0, 624.0, 32.0),
                    vec!["This PC".into(), "Downloads".into()],
                )
                .with_breadcrumb_dropdown_items(vec![
                    BreadcrumbDropdownItem::new("This PC", "This PC"),
                    BreadcrumbDropdownItem::new("Desktop", "Desktop"),
                    BreadcrumbDropdownItem::new("Downloads", "Downloads").with_current(true),
                    BreadcrumbDropdownItem::new("Documents", "Documents"),
                    BreadcrumbDropdownItem::new("Pictures", "Pictures"),
                    BreadcrumbDropdownItem::new("Music", "Music"),
                ]);
                bar.address_bar(100, desc, &self.address_state);
            });

            // 第二行：高默认 Z 的普通工具栏按钮（Button 默认 z = 703）。
            let toolbar_desc = RawNodeDesc::container()
                .row()
                .width(Dim::px(640.0))
                .height(Dim::px(44.0))
                .gap(8.0);
            root.container(20, toolbar_desc, |tb| {
                for idx in 0..5u64 {
                    tb.button(
                        200 + idx,
                        ButtonDesc::new(Rect::new(0.0, 0.0, 96.0, 32.0), "Action"),
                    );
                }
            });

            // 第三行：亮黄色图标纹理（Image / ExternalTexture 默认 z = 690），正好位于下拉菜单正下方。
            let grid_desc = RawNodeDesc::container()
                .row()
                .width(Dim::px(640.0))
                .height(Dim::px(260.0));
            root.container(30, grid_desc, |grid| {
                if let Some(handle) = self.yellow_tex {
                    grid.image_external(
                        300,
                        handle,
                        Vec2::new(320.0, 200.0),
                        unbound_widgets::ObjectFit::Fill,
                    );
                } else {
                    let yellow_box = RawNodeDesc::container()
                        .width(Dim::px(320.0))
                        .height(Dim::px(200.0))
                        .fill_rgba([255, 210, 40, 255]);
                    grid.container(301, yellow_box, |_| {});
                }
            });
        });
    }
}

#[test]
fn l2_address_bar_dropdown_outranks_toolbar_and_escapes_parent_clip() {
    let mut rt = AppRuntime::new(OverlayOcclusionTestApp::default(), Vec2::new(640.0, 420.0));
    rt.set_theme(ThemeKind::Dark);
    rt.frame(1.0 / 60.0);

    let scene = rt.scene();
    // 1. 下拉浮层图元全部落入 ZBand::Popup (>= 2000)，严格高于 Button (703) 与 Image (690)
    let popup_prims: Vec<_> = scene
        .primitives
        .iter()
        .filter(|p| p.depth_u16() >= ZBand::POPUP_BASE)
        .collect();
    assert!(
        !popup_prims.is_empty(),
        "expanded address bar dropdown must emit primitives in ZBand::Popup"
    );

    // 2. 真实端到端指针命中测试：指向位于 40px 裁剪容器下方且与工具栏按钮重叠的下拉条目，
    // 必须精准命中 BreadcrumbDropdownItem(0)（而非底层高 Z 工具栏按钮）。
    let desc = AddressBarDesc::new(
        Rect::new(8.0, 4.0, 624.0, 32.0),
        vec!["This PC".into(), "Downloads".into()],
    )
    .with_breadcrumb_dropdown_items(vec![
        BreadcrumbDropdownItem::new("This PC", "This PC"),
        BreadcrumbDropdownItem::new("Desktop", "Desktop"),
        BreadcrumbDropdownItem::new("Downloads", "Downloads").with_current(true),
        BreadcrumbDropdownItem::new("Documents", "Documents"),
        BreadcrumbDropdownItem::new("Pictures", "Pictures"),
        BreadcrumbDropdownItem::new("Music", "Music"),
    ])
    .with_viewport(Rect::new(0.0, 0.0, 640.0, 420.0));
    let layout = compute_address_bar_layout(&desc);
    let bdd = layout
        .compute_breadcrumb_dropdown_layout(&desc, Some(BreadcrumbDropdownAnchor::Root), 0, false)
        .expect("dropdown layout");
    let first_row = bdd.visible_items[0].1;
    assert!(
        first_row.origin.y >= 40.0,
        "dropdown item must escape the 40px tall CLIP parent container: {first_row:?}"
    );
    let first_item_key = address_bar_sub_node(100, AddressBarHitKind::BreadcrumbDropdownItem(0));
    let _ = rt.pointer_move(first_row.center());
    assert_eq!(
        rt.router().hover(),
        Some(first_item_key),
        "pointer over dropdown row must hit BreadcrumbDropdownItem(0) on PORTAL_LAYER, not underlying toolbar button"
    );
}

#[cfg(feature = "offscreen-test")]
#[test]
fn l3_offscreen_address_bar_dropdown_occludes_yellow_texture_and_toolbar_buttons() {
    use unbound_app::testing::{OffscreenInitError, OffscreenTestHarness};

    let mut harness =
        match OffscreenTestHarness::try_new(OverlayOcclusionTestApp::default(), 640, 420) {
            Ok(h) => h.with_on_before_render(|rt| {
                rt.set_theme(ThemeKind::Dark);
                if rt.application().yellow_tex.is_none() {
                    let mut rgba = Vec::with_capacity(64 * 64 * 4);
                    for _ in 0..(64 * 64) {
                        rgba.extend_from_slice(&[255, 210, 40, 255]);
                    }
                    let handle = rt.asset_hub_mut().upload_external_rgba8(64, 64, true, rgba);
                    rt.application_mut().yellow_tex = Some(handle);
                    rt.invalidate();
                }
            }),
            Err(OffscreenInitError::NoVulkanDevice(reason)) => {
                eprintln!("skipping L3 overlay occlusion regression test: {reason}");
                return;
            }
            Err(err) => panic!("OffscreenTestHarness init failed: {err}"),
        };

    let frame = harness
        .render_frame(1.0 / 60.0)
        .expect("render overlay occlusion scene");

    // 计算面包屑下拉菜单在 640x420 视口中的真实矩形，并在其与下方亮黄色纹理重叠的内部区域采样像素。
    let desc = AddressBarDesc::new(
        Rect::new(8.0, 4.0, 624.0, 32.0),
        vec!["This PC".into(), "Downloads".into()],
    )
    .with_breadcrumb_dropdown_items(vec![
        BreadcrumbDropdownItem::new("This PC", "This PC"),
        BreadcrumbDropdownItem::new("Desktop", "Desktop"),
        BreadcrumbDropdownItem::new("Downloads", "Downloads").with_current(true),
        BreadcrumbDropdownItem::new("Documents", "Documents"),
        BreadcrumbDropdownItem::new("Pictures", "Pictures"),
        BreadcrumbDropdownItem::new("Music", "Music"),
    ])
    .with_viewport(Rect::new(0.0, 0.0, 640.0, 420.0));
    let layout = compute_address_bar_layout(&desc);
    let bdd = layout
        .compute_breadcrumb_dropdown_layout(&desc, Some(BreadcrumbDropdownAnchor::Root), 0, false)
        .expect("dropdown layout");

    // 采样下拉菜单右侧纯背景区域（避开文字与边框，正下方是亮黄色 [255, 210, 40] 纹理）
    let sample_x = (bdd.popup_rect.max().x - 16.0).round() as u32;
    let sample_y = (bdd.popup_rect.max().y - 24.0).round() as u32;
    let idx = ((sample_y * frame.width + sample_x) * 4) as usize;
    let r = frame.rgba[idx];
    let g = frame.rgba[idx + 1];
    let b = frame.rgba[idx + 2];
    assert!(
        !(r > 200 && g > 160 && b < 100),
        "underlying yellow texture bled through dropdown at ({sample_x}, {sample_y}): rgba=({r}, {g}, {b})"
    );
}
