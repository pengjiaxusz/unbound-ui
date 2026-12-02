# ADR-0063：无限画布通用渲染、双相机通道、OBB 命中与旋转光标原语

- **Status**: accepted
- **Related**: ADR-0020（瓦片金字塔渲染契约）、ADR-0060（统一 OverlaySurface 与五段式 ZBand）、ADR-0061（Draw2dCommand 扩展与通用 2D 框选）

## 背景与决策

构建高性能 2D 无限画布与自由排布视图时，当前框架在四个横切层面存在结构性缺口：`Draw2dCommand::ExternalImage` 仅支持轴对齐矩形与基础双线性/最近邻采样，导致旋转或高画质缩放退化为逐节点布局；`unbound-app` 硬编码单一 `Camera::ui` 而未开放已存在的 `Camera::canvas` 分层通道；`unbound-input` 与 `unbound-canvas` 在 OBB 旋转命中和框选修饰键优先级上与 `unbound-widgets` 存在分叉；`CustomCursorRegistry` 缺少按角度量化缓存的旋转光标辅助与常驻保护。

本决策确立四项通用 UI 框架级原语契约：

1. **批量 2D 仿射变换、高阶采样滤波与瓦片直通**：扩展 `Draw2dCommand::ExternalImage` 支持逐项 `Affine2`（含旋转与单轴/双轴镜像）、`channel_mask`、`enable_alpha` 以及 7 档统一采样滤波枚举（`Nearest`、`Bilinear`、`Trilinear`、`Bicubic`、`Mitchell`、`Lanczos2`、`Lanczos3`），并在 `ViewBuilder` 暴露零节点瓦片批渲染入口（`canvas_tile_layer`），直接消费 `TilePyramidCache` 产出的 `ResolvedTileDraw` 列表。
2. **双相机分层管线（`PassLayer::Canvas` + `PassLayer::Ui`）**：在 `unbound-app` 与 `unbound-gpu` 打通 `PassLayer::Canvas` 通道，允许应用层提交 chunked 世界坐标的 `CanvasCamera2D` 场景以实现相机平移零重传与大坐标防抖，同时将标尺、变换 Gizmo、工具栏与悬浮 HUD 保持在屏幕空间的 `PassLayer::Ui` / `OverlaySurface`。
3. **原生 OBB 旋转命中与统一框选契约**：在 `unbound-input` 与 `unbound-canvas` 补齐原生 `Obb` 旋转命中测试、精确旋转四边形框选相交与跨轴镜像缩放语义，并将 `unbound-canvas::SelectionMode` 的修饰键优先级收敛为与 `unbound-widgets::MarqueeMode` 一致的 `Alt(减选) > Ctrl(反选) > Shift(加选) > Replace`。
4. **量化角度旋转光标缓存与常驻保护**：在 `unbound-input` / `unbound-platform` 提供按 5° 角度桶与 DPR 缓存的旋转缩放/旋转自定义位图光标生成器，并为常驻工具光标提供 `pin` 保护以防高频角度光栅化将其按 FIFO 淘汰。

## 权衡与后果

- **为何下沉至框架层而非由上层拼装**：旋转瓦片投影、7 档片元重建滤镜与 chunked 双相机渲染均直接依赖 `unbound-gpu` 渲染管线与 `unbound-platform` 光标注册表；若留给业务层拼装，旋转态会退化为膨胀 AABB 或产生多套互不兼容的坐标/光标实现。
- **下游影响**：`unbound-gpu` 着色器需新增紧凑的 4-tap / 6-tap 重建采样分支；`unbound-canvas` 与 `unbound-widgets` 的框选修饰键行为彻底对齐，消除跨控件交互不一致。
