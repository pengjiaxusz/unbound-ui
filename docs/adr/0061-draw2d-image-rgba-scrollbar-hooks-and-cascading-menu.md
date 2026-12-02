# ADR-0061：CanvasDrawList 任意 RGBA/外部纹理批量绘制、滚动条人机与交互钩子及通用级联右键菜单

**Status**: accepted

**Date**: 2026-12-02

**Related**: 关联 [ADR-0031（Overlay Scrollbar 内核）](0031-overlay-scrollbar-kernel-and-capability-boundary-gate.md)、[ADR-0056（统一可滚动区基础设施）](0056-unified-scrollable-area-infrastructure.md)、[ADR-0060（统一浮层通道与 Z 域分层）](0060-unified-overlay-surface-channel-and-z-band-invariants.md)

## Context

在构建高密度自定义导航条、缩略图概览轨道与桌面级增强滚动交互时，`unbound-ui` 现有三处通用基础设施存在明显能力短板：

1. **`Draw2dCommand` 缺少数据驱动色块与外部纹理批量命令**：`CanvasDrawList` 已验证可在单个 Taffy 节点内零子节点开销发射上千图元，但当前 `Draw2dCommand` 的矩形填充仅接受静态主题 `Token`，且不包含任何外部纹理绘制变体。调用方若需在同一画布内高频绘制成百上千个动态 RGBA8 色块或带源裁切的外部纹理缩略块，只能退化为逐项挂载 `RawNodeDesc` 节点，触发 Taffy 布局与场景树膨胀。
2. **滚动条人机热区与宿主扩展钩子不足**：`ScrollBar` 固定 `12px` 宽（静止 `2px` → 悬停 `6px`），在无边框桌面窗口（外侧 `8px` 系统调宽边）下有效抓取区偏窄；同时 `ViewBuilder::scroll_view` 硬编码合成默认滚动条，未暴露隐藏/定制外观参数，也未向宿主暴露 `is_scrollbar_hovered(key)`、轨道/滑块命中查询及「空白滑道点击/擦洗与右键事件」的可选拦截钩子。
3. **通用右键菜单尚未支持级联子菜单展开**：`unbound-widgets::MenuItem` 已预留 `submenu` 字段与右箭头渲染，但 `unbound-app` 的 `WidgetSpec::ContextMenu` 仅渲染顶层菜单项（完整级联子菜单目前仅存在于托盘菜单宿主中）。

## Decision

1. **扩展 `Draw2dCommand` 支持零节点批渲染数据色块与外部纹理**：
   - 新增 `Draw2dCommand::SolidRectRgba { rect, rgba: [u8; 4], radius: f32 }`，直接发射带圆角的任意 RGBA8 实心矩形，零 Taffy 子节点；
   - 新增 `Draw2dCommand::ExternalImage { rect, handle: ExternalTextureHandle, uv_rect: [f32; 4], radius: f32, opacity: f32 }`，支持源 UV 裁切与圆角外部纹理批量发射，满足高密度缩略图轨道与自定义画布零节点开销渲染。
2. **增强滚动条人机几何配置与宿主交互扩展点**：
   - 支持可配置滚动条热区厚度、静止/展开滑块厚度（例如默认或可选 `14px` 热区 + `4px → 10px` 展开滑块，兼容无边框窗口 `8px` 系统调宽边）；
   - 为 `ViewBuilder::scroll_view_with` 暴露 `ScrollBarVisibility` 与滚动条外观配置；
   - 在运行时上下文暴露 `is_scrollbar_hovered(key)`、轨道/滑块布局矩形查询，并支持宿主注册可选的空白滑道按压/擦洗拦截与滚动条右键事件路由，同时保留滑块原生拖拽与两端步进语义。
3. **补齐 `WidgetSpec::ContextMenu` 级联子菜单能力**：
   - 统一复用 `ADR-0060` 的 `OverlaySurface` / `Popup` 栈序通道，在 `unbound-app` 中完整实现 `MenuItem.submenu` 的悬停/点击多级展开、自动左右视口翻转、键盘方向键导航、勾选态与多实例会话隔离关闭。

## Considered Options

- **继续用数百个 `RawNodeDesc` 容器拼装高密度画布**：在数千图元下会引发显著的 Taffy 布局与节点表开销，无法满足 120fps 连续擦洗与超大规模列表场景，予以否决。
- **在应用层完全重写自定义右键菜单绕过 `ContextMenu`**：会导致全应用右键菜单风格、键盘导航与无障碍行为分裂，且违背 `MenuItem.submenu` 既有 API 承诺，予以否决。

## Consequences

- `Draw2dCommand` 新增变体保持向后兼容，既有 `CanvasDrawList` 调用方零改动；
- 增强滚动条钩子与级联子菜单均为通用框架能力，可供任何桌面应用视图复用，并需在 `unbound-widgets` / `unbound-app` 中配套完整单测与无头集成测试验证。
