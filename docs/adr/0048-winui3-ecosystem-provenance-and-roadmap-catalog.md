# ADR-0048: WinUI 3 生态双层来历模型、规划注册表与全量清单自动生成

Status: accepted（后续演进见 [ADR-0053](0053-showcase-controls-navigation-and-community-parity.md)）

## 背景

`unbound-ui` 计划逐步纳入 WinUI 3 全生态组件，但当前体系存在三处结构性缺口：
1. `canonical.rs` 仅提供三档粗粒度 `ControlClass`（`Baseline` / `Toolkit` / `Exclusive`），无法区分具体社区来源（例如 Windows Community Toolkit 与 DevWinUI、WinUI.TableView、WinUIEx、LiveCharts2 等主流开源项目），且 `SettingsCard` / `SettingsExpander` 等组件归属存在偏差。
2. `apps/showcase` 侧边栏仅按 10 个功能分类组织，缺少“按组件来历”分组视图与详情页出处说明卡；同时团队希望尚未实现的 WinUI 3 生态组件也能提前在 Showcase 中以“未实现 / 规划中”状态可见。
3. `docs/winui3-control-inventory.md` 依赖手工维护，已与 `canonical.rs` 实际变体数产生漂移，亟需单一事实源驱动自动生成。

## 决策

1. **三正交领域维度建模（`ControlClass` × `ControlOrigin` × `ControlStatus`）**：
   - 保留 `ControlClass`（`Baseline` / `Community` / `Exclusive`，其中 `Community` 覆盖原 `Toolkit` 与第三方社区库）作为工程对齐与像素差分策略开关。
   - 新增细粒度 `ControlOrigin`（`WinUi3Official`、`WindowsCommunityToolkit`、`DevWinUI`、`WinUITableView`、`WinUIEx`、`LiveCharts2`、`PowerToys`、`UnboundNative` 等），作为 Showcase 来历分组与详情页归属卡的唯一事实源；同步修正 `SettingsCard` / `SettingsExpander` 为 `Community` + `WindowsCommunityToolkit`。
   - 新增 `ControlStatus`（`Implemented` / `Planned`）标识工程实现状态。

2. **独立 `ControlRoadmap` 注册表，严守 `WidgetCatalogId` 零假人红线**：
   - `WidgetCatalogId` **仅收录已实现并拥有真实发射器**的控件，继续受 `Stable Shape` 探针、`WidgetCapabilities` 穷举门禁与 Showcase 100% 真实发射器覆盖率门禁约束。
   - 尚未实现的 WinUI 3 官方与社区控件统一登记在独立的静态路线图注册表 `ControlRoadmap` 中（记录名称、`ControlOrigin`、`ControlCategory`、扩充梯队 `T1/T2/T3/T4` 与用途简述）。控件实现完成后再从 `ControlRoadmap` 迁入 `WidgetCatalogId`。

3. **Rust 元数据单源驱动自动生成 `docs/winui3-control-inventory.md`**：
   - 以 `WidgetCatalogId`（已实现）+ `ControlRoadmap`（未实现）为单一事实源，提供 `just gen-inventory` 自动渲染 `docs/winui3-control-inventory.md`（按来历、分类、实现状态汇总统计），并在 `just gate-check` 中校验文档与代码元数据一致，消除手工维护漂移。

4. **Showcase 分来历视图与“未实现”占位展示**：
   - `apps/showcase` 侧边栏顶部增加视图切换（`按功能分类` / `按组件来历`），卡片与详情页展示醒目的来历徽章与出处项目说明卡。
   - 分类页/全部组件页提供 `仅看已实现 / 含规划中` 筛选开关并展示 `已实现 X / 生态总计 Y` 进度；`ControlRoadmap` 条目以虚线边框 + `未实现` 徽章呈现，点击可查看目标定位、参考出处与优先级说明，但不伪造交互控件、不计入 `emitted_widgets` 覆盖率。

## 权衡与备选方案

- **将未实现控件直接塞入 `WidgetCatalogId`**：会导致数百个规划占位变体被迫编写假发射器或污染 `Stable Shape` 与覆盖率门禁，违背 ADR-0036 确立的零假人原则，因此选择 `ControlRoadmap` 双注册表隔离。
- **使用外部 TOML/JSON 生成 Rust 代码与文档**：会引入额外的构建期代码生成链路，而 Rust 编译期 `const` 元数据已是 ADR-0036 的既定事实源，故直接由 Rust 元数据驱动导出 Markdown 清单。

## 影响

- `GLOSSARY.md` 已同步更新 `控件分类元数据` 并新增 `ControlClass`、`ControlOrigin`、`ControlStatus`、`ControlRoadmap` 术语定义。
- 后续实施按三步推进：① 在 `unbound-widgets` 落地 `ControlOrigin` 与 `ControlRoadmap`；② 增加 `just gen-inventory` 与门禁校验；③ 在 `apps/showcase` 接入来历视图切换与规划占位详情页。
