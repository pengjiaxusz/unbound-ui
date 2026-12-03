# 0071：有界布局后收敛与压缩纹理 GPU 可采样就绪态（ADR-0071）

- **Status**: accepted

## 背景与问题

在构建虚拟化网格、自适应分栏与异步压缩纹理（BC7）重负载界面时，原有帧流水线暴露出两类通用框架级缺口：

1. **单次尺寸跳变的 1 帧滞后死角**：`on_before_render` 执行于 `AppRuntime::frame()` 布局之前。当窗口发生单次尺寸跳变（最大化、还原、系统分屏贴靠或开关侧边栏/检查器）时，依赖弹性容器实际 `widget_rect` 的虚拟化视图在当帧只能读到上一帧的旧矩形；若事件归约未再追加下一帧重绘，视图会长期停留在旧尺寸。
2. **异步压缩资产缺少真实 GPU 就绪态查询与无占位安全网**：`AssetHub::submit_compressed_bc7` 在入队时即返回 `AssetId`，而实际 GPU 槽位需等待帧级节拍队列排空及运行器回写 Bindless 槽位。此前下游应用无法区分 `Queued / PendingGpu / Ready`，一旦提前渲染或遇到未解析资产，`ImageDesc` 默认绘制的深色 `SURFACE_SUNKEN` 占位矩形会在暗色主题下呈现大面积黑块。

## 决策内容

1. **有界布局后收敛（Bounded Post-Layout Convergence）**
   - 在 `Application` trait 新增默认方法 `on_after_layout(&mut self, state, layout: &LayoutQuery<'_>, ctx) -> DirtyFlags`。
   - `AppRuntime::frame()` 在首次 `view() + layout_pending()` 完成后立即构造只读 `LayoutQuery`（暴露本帧最新 `widget_rect`、`viewport` 与 `scroll_offset`）并调用 `on_after_layout`。
   - 若返回非空 `DirtyFlags`，运行时在**同一帧内**立即执行**最多 1 次**二次 `view() + layout_pending()` 收敛，随后进入语义树重建与 GPU 提交；硬上限 1 次从数学上杜绝布局震荡死循环。
2. **压缩纹理 GPU 可采样就绪态（`CompressedAssetState`）与无占位安全网**
   - 在 `AssetHub` 公开 `CompressedAssetState`（`Missing / Queued / PendingGpu / Ready / Evicted / Failed`），提供 `bc7_asset_state(id)`、`is_bc7_ready(id)` 与 `take_newly_ready_bc7_assets()`（仅在真实 Bindless 槽位就绪后触发）。
   - 为 `ImageDesc` 新增 `placeholder_when_unresolved: bool`（默认 `true` 保持向后兼容）及 `.without_placeholder()` 构造器，允许下游在资产尚未 `Ready` 时跳过默认深色占位矩形绘制，由外层图标或低档保底图平滑承接。

## 权衡与备选方案

- **在应用层监听 `AppEvent::Resize` 手动补帧**：会引入 1 帧可见闪烁且每个下游应用都要重复编写状态机，无法覆盖侧边栏/分屏等非窗口级尺寸变化；框架层同帧有界收敛一次性解决全部场景。
- **不限次数的多轮布局收敛**：存在互相约束控件导致的无限震荡风险；硬上限 1 次已覆盖所有“容器尺寸 → 虚拟内容重排”单向依赖。
- **直接改变 `ImageDesc` 默认不画占位**：会破坏既有依赖默认 `SURFACE_SUNKEN` 占位骨架的控件与测试；采用显式 `.without_placeholder()` 兼顾向后兼容与零闪黑需求。

## 下游影响

- 所有需要依赖容器实测矩形的虚拟列表、自适应网格与嵌入式视口应优先在 `on_after_layout` 中同步几何，实现单次尺寸跳变的 0 帧滞后。
- 下游使用 BC7 异步纹理时应以 `AssetHub::is_bc7_ready` / `take_newly_ready_bc7_assets` 作为真实可采样就绪判据，并在外层已有占位图标的场景启用 `ImageDesc::without_placeholder()`。
