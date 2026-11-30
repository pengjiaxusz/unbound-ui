//! 工单 #388 无头集成测试：任意 RGBA8 填充、四向渐变、像素正方形棋盘格、外部纹理平铺与多边形填充。

use core::f32::consts::FRAC_PI_6;

use unbound_app::prelude::*;
use unbound_gpu::{pack_rgba8, GpuPrimitiveInstance, PrimFlags, PrimType};
use unbound_widgets::ObjectFit;

#[derive(Default)]
struct GpuPrimitivesState {
    ext_handle: Option<ExternalTextureHandle>,
    tiling_mode: TilingMode,
    address_mode: TextureAddressMode,
    rotation: f32,
}

struct GpuPrimitivesApp;

impl Application for GpuPrimitivesApp {
    type State = GpuPrimitivesState;

    fn init(&mut self, _ctx: &mut AppContext) -> Self::State {
        GpuPrimitivesState {
            ext_handle: None,
            tiling_mode: TilingMode::FourWay,
            address_mode: TextureAddressMode::Repeat,
            rotation: FRAC_PI_6,
        }
    }

    fn reduce(
        &mut self,
        _state: &mut Self::State,
        _event: AppEvent,
        _ctx: &mut AppContext,
    ) -> EventOutcome {
        EventOutcome::new(DirtyFlags::NONE)
    }

    fn view(&mut self, state: &Self::State, ui: &mut ViewBuilder<'_>) {
        ui.container(
            1,
            RawNodeDesc::container()
                .size(640.0, 480.0)
                .fill_rgba([18, 24, 32, 230])
                .border_rgba([240, 120, 40, 255], 2.0)
                .radius(0.0),
            |ui| {
                ui.gradient_surface(
                    2,
                    GradientSurfaceDesc::diagonal(
                        Rect::new(0.0, 0.0, 200.0, 80.0),
                        [255, 0, 80, 255],
                        [0, 180, 255, 160],
                    ),
                );
                ui.checkerboard(
                    3,
                    CheckerboardDesc::new(Rect::new(0.0, 0.0, 320.0, 40.0))
                        .with_cell_size(12.0)
                        .with_colors([220, 220, 220, 255], [160, 160, 160, 255]),
                );
                if let Some(handle) = state.ext_handle {
                    let desc =
                        ExternalTextureDesc::sharp(handle, Vec2::new(64.0, 64.0), ObjectFit::Fill)
                            .with_filter(ExternalTextureFilter::Nearest)
                            .with_address_mode(state.address_mode)
                            .with_tiling_mode(state.tiling_mode)
                            .with_tiling_viewport(Rect::new(0.0, 0.0, 320.0, 240.0))
                            .with_rotation(state.rotation);
                    ui.image_external_with(4, desc);
                }
                let concave = vec![
                    Vec2::new(0.0, 0.0),
                    Vec2::new(100.0, 0.0),
                    Vec2::new(100.0, 30.0),
                    Vec2::new(30.0, 30.0),
                    Vec2::new(30.0, 100.0),
                    Vec2::new(0.0, 100.0),
                ];
                ui.canvas_draw_list(
                    5,
                    Some(Vec2::new(120.0, 120.0)),
                    vec![Draw2dCommand::fill_polygon(concave, [40, 200, 120, 140])],
                );
            },
        );
    }
}

#[test]
fn headless_runtime_emits_direct_rgba_gradient_checkerboard_tiled_image_and_polygon() {
    let mut rt = AppRuntime::new(GpuPrimitivesApp, Vec2::new(640.0, 480.0));

    let ext = rt.asset_hub_mut().upload_external_rgba8_with_sampler(
        8,
        8,
        true,
        ExternalTextureFilter::Nearest,
        TextureAddressMode::Repeat,
        vec![255u8; 8 * 8 * 4],
    );
    rt.state_mut().ext_handle = Some(ext);
    let report1 = rt.frame(1.0 / 60.0);
    assert!(matches!(
        report1.external_texture_ops.as_slice(),
        [ExternalTextureOp::Upload {
            handle,
            filter: ExternalTextureFilter::Nearest,
            address_mode: TextureAddressMode::Repeat,
            ..
        }] if *handle == ext
    ));

    // 回写外部纹理槽位并重建场景。
    rt.asset_hub_mut().commit_external_texture_slot(ext, Ok(52));
    rt.invalidate();
    let _ = rt.frame(1.0 / 60.0);

    let scene = rt.scene();

    // 1. 直接 RGBA8 填充与边框容器。
    let rgba_box = scene
        .primitives
        .iter()
        .find(|p| {
            let (ty, _, flags) = GpuPrimitiveInstance::unpack_type(p.prim_type_and_flags);
            ty == PrimType::RoundedRect
                && (flags & PrimFlags::DIRECT_RGBA_FILL.bits()) != 0
                && (flags & PrimFlags::DIRECT_RGBA_BORDER.bits()) != 0
        })
        .expect("direct RGBA BoxSurface primitive must be emitted");
    assert_eq!(rgba_box.fill_token_or_uv, pack_rgba8([18, 24, 32, 230]));
    assert_eq!(
        rgba_box.border_token_or_tex,
        pack_rgba8([240, 120, 40, 255])
    );
    assert_eq!(rgba_box.radii(), [0.0; 4]);

    // 2. 对角双色 RGBA8 GPU 渐变。
    let grad_prim = scene
        .primitives
        .iter()
        .find(|p| {
            let (ty, _, flags) = GpuPrimitiveInstance::unpack_type(p.prim_type_and_flags);
            ty == PrimType::RoundedRect && (flags & PrimFlags::GRADIENT_LINEAR.bits()) != 0
        })
        .expect("direct RGBA gradient primitive must be emitted");
    let grad_payload = scene.payloads[grad_prim.extra_payload_idx as usize];
    assert!(grad_payload.is_direct_rgba_gradient());
    assert_eq!(
        grad_payload.gradient_rgba_stops(),
        Some(([255, 0, 80, 255], [0, 180, 255, 160]))
    );

    // 3. 严格像素级正方形程序化棋盘格。
    let cb_prim = scene
        .primitives
        .iter()
        .find(|p| {
            let (ty, _, flags) = GpuPrimitiveInstance::unpack_type(p.prim_type_and_flags);
            ty == PrimType::RoundedRect && (flags & PrimFlags::CHECKERBOARD.bits()) != 0
        })
        .expect("checkerboard primitive must be emitted");
    let cb_payload = scene.payloads[cb_prim.extra_payload_idx as usize];
    assert_eq!(cb_payload.p1[0], 12.0);

    // 4. 外部纹理 REPEAT 零缝隙旋转平铺（直角零圆角 + 超出 0..1 的 UV 跨度）。
    let img_prim = scene
        .primitives
        .iter()
        .find(|p| p.prim_type() == PrimType::Image && p.border_token_or_tex == 52)
        .expect("tiled external texture primitive must be emitted");
    assert_eq!(img_prim.radii(), [0.0; 4]);
    let img_payload = scene.payloads[img_prim.extra_payload_idx as usize];
    assert!(img_payload.p1[0] - img_payload.p0[0] > 1.0);
    assert!(img_payload.p1[1] - img_payload.p0[1] > 1.0);

    // 5. 半透明凹 L 形多边形（剖分为 4 个直接 RGBA8 三角形图元）。
    let tri_prims: Vec<&GpuPrimitiveInstance> = scene
        .primitives
        .iter()
        .filter(|p| p.prim_type() == PrimType::Triangle)
        .collect();
    assert_eq!(tri_prims.len(), 4);
    for tri in tri_prims {
        assert_eq!(tri.fill_token_or_uv, pack_rgba8([40, 200, 120, 140]));
        let (_, _, flags) = GpuPrimitiveInstance::unpack_type(tri.prim_type_and_flags);
        assert_ne!(flags & PrimFlags::DIRECT_RGBA_FILL.bits(), 0);
    }
}
