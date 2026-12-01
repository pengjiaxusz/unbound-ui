# 56. 统一 ScrollableArea 底层基础设施（滚动条、滚轮链与全仓中键自动滚动）

- **Status**: accepted
- **关联**: 演进扩展 ADR-0031（叠加滚动条内核与能力边界门禁）、ADR-0055（浏览器风格鼠标中键自动滚动）

## 背景

ADR-0031 引入了独立的 `emit_scrollbar` 绘制内核，ADR-0055 在 `AppRuntime` 中增加了面向 `ScrollView` 的中键自动滚动；但二者仍停留在“局部组件/局部原语”层面：

1. `AppRuntime` 仅识别声明式 `view.scroll_view(...)` 与 `ViewBuilder` 内置 `TreeView` 注册的 `scroll_regions`，导致 `apps/showcase`（侧边栏 `NavigationView`、所有组件页面、卡片与对照列表）以及直接经 `WidgetOutput` / `SceneCollector` 产出的可滚动容器均无法获得中键自动滚动。
2. 滚动条与滚动状态散落在各复合控件（`NavigationView`、`TreeView`、`Table`、`GenericDataTable`、`VirtualGrid`、`TextArea`、`Menu`）及 `apps/showcase` 手写的 `struct Scrollbar` 中，每处各自维护 `scroll_offset`、拖拽状态与滚轮转发，既重复建设又容易漏掉标准桌面交互。

## 决策

参照 Chromium Blink 的 `ScrollableArea` + 宿主托管 `Scrollbar` + 全局 `AutoscrollController` 架构，将滚动能力与叠加滚动条提升为框架级底层基础设施：

1. **统一 `ScrollableAreaDesc` 声明通道**：
   - 在 `unbound-widgets` 定义统一的可滚动区域描述 `ScrollableAreaDesc`（`id`、`viewport_rect`、`content_size`、`axes`、`visibility`、`auto_scroll`、`overscroll_behavior`、`z`、`clip_index`），同时提供 `WidgetOutput.scroll_areas`（复合控件声明固定表头/页脚之外的纯可滚动子视口）与 `SceneCollector::register_scroll_area(...)`（声明式 `ViewBuilder` 与低层应用壳层入口），合入场景后全部进入运行时的统一 `ScrollableArea` 注册表。
2. **运行时作为滚动状态的单一事实源**：
   - 运行时统一托管每个 `ScrollableArea` 的 `ScrollState`（偏移、平滑滚轮速度、滚动条展开/拖拽态）；通过 `AppContext::scroll_offset(id)` 提供只读查询，通过 `AppContext::scroll_to(id, offset)` 与 `AppContext::scroll_into_view(id, rect)` 提供程序化驱动；每帧合入新几何后自动 clamp 越界偏移，不再出现的区域按生命周期惰性回收。
   - 脱离 `AppRuntime` 的单测与 WinUI 3 Parity 场景复用同一个公开的叠加滚动条合成器 helper，确保像素基线与能力边界契约测试同源无分叉。
3. **滚动条由基础设施自动合成与托管**：
   - 从 7 个复合可滚动控件及 `apps/showcase` 中剥离手写滚动条绘制与拖拽状态机，由 `ScrollableArea` 基础设施在视口顶层统一合成 Win11 叠加滚动条（2px 静止条 → 6px 展开滑块与半透明轨道胶囊），并内置左键滑块拖拽、轨道点击翻页（含按住连发）、中键或 `Shift + 左键` 点击轨道直接跳转（对齐 Chrome，且中键点滚动条本身不触发自动滚动）。
   - `AnnotatedScrollBar` 等装饰性滚动条或 `TabView` 仍通过 `ScrollBarVisibility::Hidden` 显式关闭默认叠加滚动条。
4. **嵌套滚动链（Scroll Chaining）与全仓中键仲裁**：
   - **滚轮**：由运行时 `SmoothWheel2D` 统一驱动，支持 `Shift + 滚轮` 水平滚动；内层 `ScrollableArea` 触及边界或当前轴不可滚时默认沿链向外层冒泡，`OverscrollBehavior::Contain` 可阻断冒泡。
   - **中键自动滚动**：沿命中链穿透无溢出内层，锁定最近的可溢出 `ScrollableArea`；锁定后专注驱动该目标（触边即停，不链式切换外层）。左键可点击项（导航行、列表项、卡片、表格行等）默认不阻断中键自动滚动，仅 Tab 中键关闭、`HyperlinkButton`、3D 视口及显式返回 `Propagation::Stop` 的控件优先消费中键。

## 后果

- 任意控件或页面只要声明 `ScrollableAreaDesc`，即自动具备一致的 Win11 叠加滚动条、滑块拖拽、轨道翻页/跳转、平滑滚轮链与浏览器风格中键自动滚动。
- ADR-0031 的能力边界编译期穷举与运行期契约门禁继续有效，ADR-0055 的双模式状态机、速度曲线与 8 向高 DPI 光标保持复用并推广至全仓所有 `ScrollableArea`。
