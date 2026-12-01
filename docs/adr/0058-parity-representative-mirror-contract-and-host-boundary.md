# ADR-0058：代表性双端镜像契约与外部宿主/硬件控件的 Parity 覆盖边界

**Status**: accepted

**Related**: 演进自 [ADR-0016](0016-parity-recipe-single-source-of-truth.md)、[ADR-0028](0028-general-parity-exemption.md)、[ADR-0053](0053-showcase-controls-navigation-and-community-parity.md)

## Context

在将剩余 T1 Microsoft WinUI 3 官方控件（如布局面板、文本/图标家族、集合与媒体/宿主控件）陆续实现并纳入真机像素对照（Parity）的过程中，现有体系存在两处未封口的边界：

1. **外部引擎/硬件/顶层窗口宿主控件无法静态离屏截图**：`WebView2`（Chromium 进程）、`CaptureElement`（摄像头硬件流）、`SwapChainPanel`（DirectX 交换链）、`AppWindow`（顶层 OS 窗口）与 `MapControl`（在线瓦片地图）在 WinUI 3 静态 `RenderTargetBitmap` 动态拼版页中物理上无法产出稳定像素参考图。现有 `ParityCoverage` 四个变体（`ReferenceBacked`、`NoUpstreamWinUi3Package`、`InternalPrimitive`、`ExclusiveNative`）无法准确描述这一类“官方 WinUI 3 存在但不可静态截图”的控件，容易诱发手写假人或误报遗漏。
2. **配方质量缺少面向 Agent 的可执行准绳**：ADR-0016 确立了单一事实源与禁止展台兜底的原则，但新增大量控件时，Agent 仍容易写出“空壳默认态”对比或双端参数漂移，且缺乏脱离编译链路的秒级静态自检。

## Decision

1. **扩展 `ParityCoverage::HostOrHardwareDependent` 覆盖边界**：
   - 在 `crates/unbound-widgets/src/canonical.rs` 的 `ParityCoverage` 枚举中新增第 5 个变体 `HostOrHardwareDependent`（不纳入 1:1 静态像素差分，改由结构与契约单测验证），同步纳入 `docs/winui3-control-inventory.md` 自动生成清单与 `GLOSSARY.md`。
   - 凡是能通过确定性初始帧或预设数据驱动真实 WinUI 3 控件稳定渲染的组件（例如 `MediaTransportControls`、带固定 poster 首帧的 `MediaPlayerElement`、静止关键帧的 `AnimatedIcon`/`AnimatedVisualPlayer`、预设静态笔迹的 `InkCanvas`/`InkPresenter`），仍一律归入 `ReferenceBacked`，不得借此逃避像素对照。
2. **确立“代表性对比用例 + 双端镜像契约”四条红线**：
   - **禁止空壳对比**：每个 `ReferenceBacked` 控件必须构造能体现其核心视觉/布局特征的最小代表性场景。
   - **按类别规定最小代表性状态集**：交互控件必测 `normal` + `disabled`（及对应的 `checked`/`focused`）；纯布局与展示容器必测 `normal` + 典型子项结构。
   - **双端 1:1 镜像契约**：尺寸约束、文案、字号、子项数量、初始选中/展开态、固定区域/时间（`en-US`、`24HourClock`）、确定性位图/矢量源与递归禁用传播在 `Catalog.cs` 与 `apps/showcase/src/parity.rs` 保持 1:1 镜像，严禁回退展台 mock。
   - **零假人红线**：无法静态离屏渲染的外部宿主/硬件控件与无上游包的控件，严禁在 WinUI 3 参考宿主中手写 XAML 假人凑对照。
3. **操作规范与静态门禁收口至项目专属技能**：
   - 具体编写步骤、按控件类别的标准插桩模板、双轨验证路由（编译/门禁走 `ci-worker-01`，真机采图与像素差分走 `parity-smoke.yml` 或 `just parity`）以及确定性静态校验脚本，统一沉淀在 `.agents/skills/winui3-parity/`。

## Considered Options

- **为外部宿主/硬件控件在 WinUI 3 参考宿主中绘制静态占位框凑 `ReferenceBacked`**：违背 ADR-0009/0053 的零假人原则，只会制造“假人对比假人”的虚假通过率，因此否决。
- **直接复用 `NoUpstreamWinUi3Package` 标记外部宿主控件**：语义失真——`WebView2`、`AppWindow`、`SwapChainPanel` 等均属于官方 WinUI 3 正式包，不可截图的原因是运行期宿主/硬件边界而非缺少上游包，因此新增独立的 `HostOrHardwareDependent`。

## Consequences

- `ParityCoverage` 变为 5 个编译期穷举变体，新增控件时必须在 `canonical.rs` 中显式声明真实边界。
- `GLOSSARY.md` 与 `docs/winui3-control-inventory.md` 同步反映新边界，避免清单统计与实际差分覆盖率产生歧义。
- 后续实现 T1 剩余 39 个 WinUI 3 控件时，Agent 统一遵循 `.agents/skills/winui3-parity/` 执行编写与自检。
