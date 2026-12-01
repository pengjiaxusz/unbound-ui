---
name: winui3-parity
description: >-
  指导在 unbound-ui 中设计、编写、自检与调优 WinUI 3 及社区生态控件的真机像素对照（Parity）配方与覆盖边界。当新增或修改 WinUI 3 控件的 Parity 用例、扩展 `Catalog.cs` 与 `parity.rs`、裁决 `ParityCoverage` 边界或登记豁免时使用。
---

# WinUI 3 像素对照（Parity）编写规范

本技能约束所有 `ReferenceBacked` 控件的 Parity 配方编写、代表性用例设计、双端镜像一致性与验收闭环，与 `fluent-control-design`（管视觉 Token、24 态 `Stable Shape` 与 `WidgetCapabilities`）职责正交。详细模板、T1 归类表与 CI 命令见 [REFERENCE.md](REFERENCE.md)。

## 四条不可违背的铁律

1. **禁止空壳对比（代表性对比用例）**：每个控件必须构造能触发其核心视觉与布局特征的最小代表性场景（例如 `Grid` 含跨行/跨列与 star/auto/fixed 混合、`Viewbox` 含缩放、`RadioButtons` 含分组与选中项），严禁用空白默认态凑通过。
2. **按控件类别覆盖最小代表性状态集**：交互控件必测 `normal` + `disabled`（具备选中/聚焦态时补齐 `checked` / `focused`）；纯布局与展示容器必测 `normal` + 代表性子项组合，不机械枚举无意义状态。
3. **双端镜像契约（Mirror Recipe Contract）**：`tools/winui-reference/Catalog.cs` 与 `apps/showcase/src/parity.rs`（及 `parity_fixtures.rs`）对同一控件的尺寸约束、文案、字号、子项数量、初始选中/展开态、固定区域/时间（`en-US`、`24HourClock`）、确定性位图/矢量源与递归 `disabled` 传播必须 1:1 镜像，严禁回退 `catalog.rs` 展台 mock。
4. **诚实边界与零假人红线（No-Dummy Rule）**：严禁为外部进程/硬件/顶层窗口宿主（`HostOrHardwareDependent`）或无 WinUI 3 上游包的控件（`NoUpstreamWinUi3Package`）手写 XAML 假人凑对照。

## 标准工作流

### 1. 先判 `ParityCoverage` 边界（ADR-0053 / ADR-0058）

- 真实 WinUI 3 / 社区 8.x NuGet 可静态离屏渲染（含确定性初始帧/预设数据驱动） → `ReferenceBacked`（走第 2~5 步）。
- 依赖外部进程、硬件流或顶层 OS 窗口（如 `WebView2`、`CaptureElement`、`SwapChainPanel`、`AppWindow`、`MapControl`） → `HostOrHardwareDependent`（不写假人，补齐契约/结构单测）。
- 纯内部合成原语或纯数据源（如 `RichTextLine`、`LottieVisualSource`） → `InternalPrimitive`。
- 无 WinUI 3 原生包（含当前 SDK 未包含的实验性包） → `NoUpstreamWinUi3Package`。

### 2. 设计代表性场景并锁定双端镜像参数

对照 [REFERENCE.md](REFERENCE.md) 的「按控件类别最小状态与标准插桩表」，先列出一份简明的镜像参数清单（显式宽/高、文案、子项、初始态、固定时间/区域），并在 `Catalog.cs` 与 `parity.rs` 对应分支头部同步注释 `Mirror:` 摘要，避免双端漂移。

### 3. 同步接入双端代码与元数据

1. `crates/unbound-widgets/src/canonical.rs`：声明 `WidgetCatalogId`、`ControlOrigin`、`ParityCoverage` 与 `WidgetCapabilities`，从 `ControlRoadmap` 移除已落地条目并更新 `docs/winui3-control-inventory.md`（`just gen-inventory`）。
2. `tools/winui-reference/Catalog.cs`：同步加入 `ControlNameList`、`SupportsState`、`HasExplicitWidth`（显式定宽时）、`ComputeFingerprint` 签名与真实 WinUI 3 控件构造分支。
3. `apps/showcase/src/parity.rs`（及 `parity_fixtures.rs`）：同步加入 `SUPPORTED_CONTROLS`、`catalog_id_for` 与独立发射分支，递归传递 `disabled`。

### 4. 秒级静态契约自检（提交前必跑）

```bash
python3 .agents/skills/winui3-parity/scripts/check_parity_contract.py
```

该脚本无需编译 Rust/.NET，秒级核验 `ControlNameList` ↔ `SUPPORTED_CONTROLS` 1:1 同步、`ReferenceBacked` 覆盖完整性、`EXEMPT_CASES` 理由非空以及无展台 mock 兜底逃逸。

### 5. 双轨验收与 Pass / Exempt 裁决

- **编译、契约与门禁**：推送分支后触发 `pengjiaxusz/ci-worker-01`（`suite: "all"` 或 `"windows"`），确认 `ci/gate`、`ci/non-ui-crates`、`ci/shell-and-backend`、`ci/windows-check` 全绿。
- **真机 WinUI 3 采图与像素差分**：触发本仓库 `.github/workflows/parity-smoke.yml`（按 `--control <Name>` 精准回归）或在本机执行 `just parity capture --control <Name>` + `just parity diff --control <Name>`。
- **结果裁决（ADR-0008 / ADR-0028）**：
  - 四重门禁全过（包围盒 ±1px、固有尺寸 ±1px、ROI `mean ≤ 1.5`、`p95 ≤ 4.0`、`overLimitRatio ≤ 2.0%`） → `Pass`。
  - 结构性差异（尺寸、描边、填充、排版、图标、禁用态）一律先修代码；严禁直接豁免结构错误。
  - 若包围盒 ±1px、固有尺寸 ±1px 且 `mean_de ≤ 2.0`，仅剩字形/边缘混合模型残差且经放大图复核确认无参数可收敛 → 按 ADR-0028 在 `apps/showcase/src/png_diff.rs` 的 `EXEMPT_CASES` 登记并写明具体 `reason`。
