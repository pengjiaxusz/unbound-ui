# ADR-0053：展台 Controls 导航解耦、Parity 检视台锁屏滚动与社区控件真机 Parity 边界

**Status**: accepted

**Related**: 演进自 [ADR-0036](0036-showcase-information-architecture-and-parity-inspector.md)、[ADR-0048](0048-winui3-ecosystem-provenance-and-roadmap-catalog.md)

## Context

在 ADR-0036（展台信息架构与主从式像素对照检视台）与 ADR-0048（WinUI 3 生态双层来历模型与规划注册表）落地后，实际使用暴露出四处结构性体验与契约缺口：

1. **Parity Inspector 滚动与视口错位**：左侧用例列表仅响应滚轮偏移而未渲染可视滚动条，也缺少滑块拖拽与轨道点击；外层页面同时以固定高度撑开滚动，导致滑动外层时顶部标题与筛选栏被滚出视口，形成双滚动条体验割裂。
2. **Controls 侧边栏导航反直觉**：`● By Category` 与 `○ By Origin` 以普通 `NavigationViewItem` 形式混排在 `All Components` 与分类树之间，外观像页面入口却只执行视图模式切换，且污染了导航高亮语义。
3. **未实现生态组件默认不可见**：`ControlRoadmap` 虽已落地，但展台默认关闭 `include_planned_controls` 且侧边栏跳过空分组，导致所有规划中组件与 5 个零实现社区库默认隐藏，用户误以为生态清单仅覆盖少量组件；同时 `ControlRoadmap` 仍未完整收录 WinUI 3 官方与 Windows Community Toolkit 8.x 全部组件。
4. **Community 控件真机 Parity 覆盖缺口与边界模糊**：WinUI 3 官方基准控件已覆盖 70/71，但 22 个已实现社区控件中仅 `SettingsCard` / `SettingsExpander`（及其映射表单）具备真机参考配方；同时缺乏显式元数据区分“有 WinUI 3 8.x 上游对照包”“停留在 UWP 7.x 无上游包”与“行级内部原语”，导致清单统计易被误判为漏做 Parity。

## Decision

1. **Parity Inspector 锁屏吸顶与列表独立滚动条**：
   - Parity 报告页改为占满视口高度的锁屏布局：顶部概览与状态/维度筛选栏常驻吸顶，仅左侧用例列表区内部滚动，右侧对比舞台随剩余视口自适应，彻底消除外层双滚动条。
   - 左侧用例列表补齐标准可视滚动条，支持鼠标滚轮、滑块拖拽与轨道点击跳转。
2. **Controls 侧边栏视图切换与导航解耦（保持 `NavigationView` 纯洁）**：
   - 移除混在导航树中的 `● By Category` / `○ By Origin` 伪菜单项。
   - 不修改 `NavigationViewMenuItem`（严守 WinUI 3 1:1 规范，避免影响其 9 组真机 Parity 基准），改由展台壳层在 `Controls` 区域顶部独立绘制紧凑的分段切换条（`Category | Origin`）与轻量 `Planned` 显隐开关，将“分组模式切换”与“页面导航”彻底解耦。
3. **生态规划组件默认可见与全量盘点**：
   - 展台默认开启 `include_planned_controls = true`，在 `All Components`、分类/来历页与侧边栏中默认以虚线边框 + `Planned` 徽章展示未实现组件，并保留快速切换为“仅看已实现”的开关。
   - 侧边栏按来历分组时不再跳过 0 实现社区库，统一展示 `已实现/总计` 计数（如 `DevWinUI (0/N)`）。
   - 对照 Microsoft WinUI 3 官方控件目录与 Windows Community Toolkit 8.x 全面盘点补齐 `ControlRoadmap`，继续由 `just gen-inventory` 单源驱动生成并校验 `docs/winui3-control-inventory.md`。
4. **显式 `ParityCoverage` 契约与社区控件真机 Parity 全量补齐**：
   - 在控件编译期元数据中引入 `ParityCoverage` 维度，明确区分：
     - `ReferenceBacked`：具备真实 WinUI 3 / 社区 8.x NuGet 真机参考宿主配方，纳入像素对照报告。
     - `NoUpstreamWinUi3Package`：停留在 UWP 7.x 或无原生 WinUI 3 对应包（如 `BladeView`、`OrbitView`），不伪造手绘假人参考图。
     - `InternalPrimitive`：行级或内部合成原语（如 `RichTextLine`），由上层完整控件承担真机对照。
   - 为 WinUI 3 参考宿主按需引入 `CommunityToolkit.WinUI.Controls.*` 8.x 与 `WinUI.TableView` 等原生 NuGet 包，补齐全部 `ReferenceBacked` 社区控件的真机参考配方与 Rust 侧对齐配方；基础样式/尺寸偏差直接调优至 Pass 或按 ADR-0028 合理 Exempt，复杂复合控件（如 `ImageCropper`、`DataGrid/TableView`）若有残余模板差异则保留真实 Fail 暴露在检视台中持续追踪。

## Trade-offs & Alternatives

- **在 `NavigationView` 控件层扩展自定义插槽（`PaneCustomContent`）**：虽然更通用，但会扩大 `NavigationView` 公共 API 并增加影响现有 9 组 WinUI 3 真机 Parity 基准的风险；展台壳层顶部槽位更轻量且零风险。
- **为无 WinUI 3 原生包的旧控件手写 XAML 假人参与 Parity**：违背 ADR-0009 与 `SettingsControls` 教训（手写假人会产生虚假像素偏差），因此通过 `ParityCoverage::NoUpstreamWinUi3Package` 在编译期显式声明边界。

## Consequences

- `GLOSSARY.md` 同步新增 `Parity 覆盖边界（ParityCoverage）`、`检视台锁屏滚动布局（Locked Viewport Inspector Layout）` 与 `侧边栏视图切换器（Sidebar Grouping Switcher）` 术语定义。
- `just gen-inventory` 与 `just gate-check` 将把 `ParityCoverage` 统计纳入自动生成清单，使“已对照 / 无上游包 / 内部原语”一目了然。
- 后续实施按垂直切片拆分为独立 GitHub 工单，先落元数据与展台交互，再分批在 Windows 真机补齐社区控件 Parity 采集与调优。
