# ADR 0075: DevTools 节点语义命名体系、双语本地化、面板光标仲裁与交互增强

## 状态

已采纳（2026-12-04）

## 背景

内置 Chrome 风格 UI DevTools（ADR-0074）落地后，在实际桌面应用调试中暴露出四类体验与架构缺陷：

1. **悬停分隔条/调宽手柄光标疯狂闪烁**：`AppRuntime::pointer_move` 在指针进入 DevTools 面板时由 `handle_devtools_pointer_move` 短路返回，未同步更新 `Router::last_position`。每当下一帧渲染调用 `Router::set_regions` 与 `sync_router_context` 时，路由器基于进入面板前的陈旧宿主坐标重新拾取并将 `ctx.cursor` 覆写为底层宿主按钮的 `Pointer`，与移动事件写入的 `ResizeEastWest`/`ResizeNorthSouth` 高频交替闪烁；同时 `Router::refresh_cursor_at` 对 5 个 `CursorSource` 全表扫描且跳过 `cursor: None` 的高层遮挡区域，导致高 `layer`（如 `DEBUG_LAYER`）面板空白区可能穿透出低层宿主控件的光标。
2. **Elements 树缺乏语义名称**：`RawNodeDesc` 是 `#[repr(C)] Pod + Zeroable` 值类型，无法直接携带变长字符串；大量布局容器未申报 A11y 语义节点，Elements 树与画布悬停提示退化为 `Container "#12760394077185558270"`，难以快速定位业务模块。
3. **`source_location` 全部指向框架内部**：`ViewBuilder` 中调用 `reconcile_node(..., Location::caller())` 的核心入口与薄包装方法缺失 `#[track_caller]`，导致检查器报告的源码位置一律停留在 `crates/unbound-app/src/lib.rs` 内部行号。
4. **DevTools 面板文案硬编码英文且缺少选中复制与右键菜单基座**：面板按钮、页签、属性分组标签与空态提示均硬编码英文，无法跟随 `AppContext::locale()` 热切换至中文；面板内文本缺少可选中复制与独立于宿主 `PORTAL_LAYER` 的 `DEBUG_LAYER` 右键菜单规范。

## 决策

1. **跨层光标遮挡隔离与运行时光标权威仲裁**：
   - `Router` 新增 `set_last_position(pos: Vec2)`，在 `AppRuntime::pointer_move` 入口无条件同步指针坐标，杜绝 `set_regions` 重放陈旧宿主位置。
   - `Router::refresh_cursor_at` 改为两遍同层仲裁：先找出覆盖指针的最高 `layer`，再仅在该最高 `layer` 内按 `(z, node)` 挑选声明了光标的区域；若最高层覆盖指针但未显式声明光标，则解析为 `CursorKind::Default`，严禁穿透到低层宿主控件或画布工具光标。
   - DevTools 面板背景热区（`devtools_panel_key()`）显式声明 `.with_cursor(CursorKind::Default)`。
   - `AppRuntime::sync_router_context` 增加与 `auto_scroll` 同级的 DevTools 光标仲裁：拖拽调宽/分隔条时锁定对应 Resize 光标，面板内保持 DevTools 解析光标，Pick 模式在画布区锁定 `Crosshair`。
2. **零 ABI 侵入的节点语义调试元数据（`NodeDebugMeta`）与全量 `#[track_caller]`**：
   - 在 `unbound-world` 引入轻量 `NodeDebugMeta { semantic_id, i18n_key, display_name, role_name }`，以 `UiWorld::debug_metas` sidecar 映射表存储（节点移除时同步清理，写入不触发重排/重绘标脏），保持 `RawNodeDesc` ABI 布局零变更。
   - `ViewBuilder` 提供 `named_container`、`set_node_debug_meta`、`annotate_current_node` 三种语义标注入口，并为内置容器（`ScrollView`、`VirtualList`、`VirtualMasonry`、`OverlayLayer`、`WindowContentOverlay`、`TitleBar`、`Spacer`）自动填充不覆盖用户标注的默认元数据。
   - 为 `ViewBuilder` 全部节点构造与薄包装方法补齐 `#[track_caller]`，确保 `source_location` 精准指向业务调用源码行。
3. **DevTools 内置双语（`en-US` / `zh-CN`）与快照语义解析链**：
   - 在 `unbound-widgets::devtools` 新增 `DevToolsLocale` 与零分配静态文案表 `DevToolsStrings`（涵盖工具栏、搜索框、四页签、Identity/A11y/Events/Perf 字段与后续右键菜单词条），由运行时将 `AppContext::locale()` 实时同步至 `DevToolsState::locale`。
   - `DevToolsNodeItem` 与 `DevToolsSelectedDetail` 扩展 `semantic_id`、`display_name`、`i18n_key`（仅详情）与祖先 `tree_path`。`Inspector::build_snapshot` 接收 `&I18nBundle`，按 `i18n_key` → `display_name` → `a11y.label` → `world.text` 优先级解析本地化名称，并按 `role_name` → `a11y.role` → `NodeTag` 解析标签。
   - Elements 树行、画布悬停悬浮提示条与 Styles 页签新增的 `Identity` 区块优先呈现本地化 `display_name`、`<Tag>`、`#semantic_id` 与 `tree_path`，无语义元数据时优雅回退至原有格式。
4. **后续面板文本选中与独立右键菜单演进边界**：
   - DevTools 内部右键菜单与面板文本选区必须在 `DEBUG_LAYER` 内由 `Inspector` / `DevToolsState` 独立托管，高于面板手柄与内容 Z 深度，天然规避 `PORTAL_LAYER` 被 `DEBUG_LAYER` 压盖以及递归注入 `devtools.inspect_element` 的风险。

## 权衡与后果

- **正面**：彻底消除 F12 面板悬停闪烁；业务层无需为纯布局容器构造完整 A11y 节点即可在 Elements 树获得清晰的中英文语义名称与准确源码行号；`RawNodeDesc` 保持纯 `Pod` 零膨胀。
- **约束**：`unbound-widgets` 仍不得反向依赖 `unbound-app`，因此 DevTools 自身静态文案以 `DevToolsStrings` 常量表维护；内置中文词条模块须按仓库语言守卫规范在文件头标注 `//! lang-allow: ...`。
