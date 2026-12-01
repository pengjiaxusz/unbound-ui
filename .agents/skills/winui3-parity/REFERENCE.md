# WinUI 3 Parity 参考手册

本文档是 [SKILL.md](SKILL.md) 的配套参考，收录按控件类别的代表性插桩规范、双端接入点清单、T1 剩余控件覆盖边界分类表、四重门禁与双轨 CI 验证命令。

## 1. 按控件类别的最小代表性状态与标准插桩表

遵循 ADR-0016 与 ADR-0058，所有 `ReferenceBacked` 控件必须使用确定性、能展示核心视觉与布局特征的代表性场景，禁止空壳默认态：

| 控件类别 | 最小代表性状态 | 代表性场景与标准插桩要求 | 固定约定 |
| --- | --- | --- | --- |
| **基础输入 / 按钮 / 切换** | `normal`, `disabled`（可选中类加 `checked`；可聚焦输入类加 `focused`） | 显式文案或图标 + 典型尺寸；禁用态同步变灰前景色与描边 | 强调色由 `CaptureWindow.xaml` 钉死为 `#005FB8` / `#60CDFF` |
| **分组选择（`RadioButtons` 等）** | `normal`, `disabled` | 至少 3 个选项且第 1 项默认选中，验证分组标题、间距与选中圆点 | `disabled` 必须递归应用到全部子项 |
| **文本与排版（`TextBlock`、`RichTextBlockOverflow` 等）** | `normal`, `disabled` | 包含标题/正文/折行或双列溢出流，验证字阶、行高、基线与裁剪 | 统一 `Segoe UI Variable` / `Segoe UI` 英文确定性文案 |
| **图标家族（`SymbolIcon`、`PathIcon`、`BitmapIcon`、`ImageIcon`）** | `normal`, `disabled` | 固定标准字号（16/20px）与确定性图标源（内置符号、固定 SVG Path、代码生成的确定性 64×64 RGBA 位图） | 禁止引用网络 URL 或随机像素；`BitmapIcon` 验证单色前景着色，`ImageIcon` 验证原色保留 |
| **布局容器（`Grid`、`Canvas`、`RelativePanel`、`VariableSizedWrapGrid`、`Viewbox`、`ContentPresenter`、`TwoPaneView`）** | `normal`（交互容器如 `TwoPaneView` 可加 `disabled`） | 用 3~4 个带固定背景/边框和短标签的子块触发真实布局语义：`Grid` 必须含 `Auto` / `*` / 固定像素与 `RowSpan`/`ColumnSpan`；`Canvas` 含显式 `(Left, Top)` 坐标与叠放；`RelativePanel` 含相对锚定；`Viewbox` 含非 1:1 缩放；`TwoPaneView` 含主副双窗格 | 必须在 `HasExplicitWidth` 声明显式外框宽度，防止自由维度漂移 |
| **集合与滚动（`ItemsControl`、`ItemsRepeater`、`SemanticZoom`、`ScrollViewer`、`ScrollPresenter`）** | `normal`, `disabled` | 固定 3~4 条确定性数据项（如 `Row 1` / `Row 2` / `Row 3`），带显式容器尺寸，必要时触发溢出裁剪与滚动条 | `SemanticZoom` 固定展示确定性视图（默认 zoomed-in 含分组头） |
| **导航与浮层（`Frame`、`Popup`、`TitleBar`、`SplitMenuFlyoutItem`、`AppBarElementContainer`）** | `normal`, `disabled` | `Frame` 承载确定性页面内容；`Popup` 使用静态可视表面宿主（遵循 `FlyoutPresenter` / `TeachingTip` 静态宿主惯例）；`SplitMenuFlyoutItem` 展示主动作 + 分隔线 + 子菜单箭头 | 浮层不可用全屏随机坐标，必须锚定在槽位内 |
| **确定性静态帧媒体/动效/笔迹（`MediaTransportControls`、`MediaPlayerElement`、`AnimatedIcon`、`AnimatedVisualPlayer`、`ParallaxView`、`InkCanvas`、`InkPresenter`）** | `normal`, `disabled` | 锁定静止状态：固定进度条位置（如 30%）、固定 poster 位图、静止首帧/目标关键帧、固定滚动偏移、预设 2~3 条确定性笔迹折线 | 禁止依赖实时时钟、动画播放计时器或外部视频流解码 |

## 2. 双端镜像契约检查清单（Mirror Contract）

每次新增或修改控件配方时，在 `Catalog.cs` 与 `apps/showcase/src/parity.rs` 两侧分支顶部写入简短 `Mirror:` 注释，并逐项核对：

1. **外框尺寸**：显式宽/高一致；凡在 `Catalog.cs` 设了固定 `Width`，必须同步登记到 `Catalog.HasExplicitWidth()`。
2. **文案与字体**：字符串逐字符一致（纯英文或指定 CJK 测试串），字号与字重一致，图标统一使用 `Segoe Fluent Icons`。
3. **子项与初始态**：子项数量、顺序、初始选中索引、初始展开节点完全一致。
4. **区域与时钟**：涉及日期/时间时强制锁定 `en-US`、`24HourClock` 与固定日期 `2026-01-15`。
5. **禁用态传播**：`state == "disabled"` 时，容器类控件必须递归禁用所有子项，保证子文本和图标同步变灰。
6. **禁止展台兜底**：`parity.rs` 必须走该控件独立分支，严禁回退 `catalog.rs` 展台演示 mock。
7. **指纹更新**：修改 `Catalog.cs` 中的默认规格参数时，同步更新 `ComputeFingerprint()` 中的 `specSignature`（必要时递增 `CaptureRecipeVersion`）。

## 3. 代码接入点速查

| 文件 | 变更内容 |
| --- | --- |
| `crates/unbound-widgets/src/canonical.rs` | 注册 `WidgetCatalogId`、`ControlCategory`、`ControlOrigin`、`ParityCoverage`、`WidgetCapabilities`，移除对应的 `ControlRoadmap` 项 |
| `docs/winui3-control-inventory.md` | 运行 `just gen-inventory`（或保持与 `inventory.rs` 输出逐字节一致） |
| `tools/winui-reference/Catalog.cs` | 更新 `ControlNameList`、`SupportsState`、`HasExplicitWidth`、`ComputeFingerprint` 与控件构造 `switch` 分支 |
| `apps/showcase/src/parity.rs` | 更新 `SUPPORTED_CONTROLS`、`catalog_id_for` 与发射分支 |
| `apps/showcase/src/parity_fixtures.rs` | 复用或补充标准化插桩结构（如 `FixtureState`、固定子项/树节点/位图数据） |
| `apps/showcase/src/png_diff.rs` | 仅当满足 ADR-0028 全部前提时，在 `EXEMPT_CASES` 登记带详细 `reason` 的豁免项 |

## 4. T1 Microsoft WinUI 3 控件 `ParityCoverage` 归类终态（110/110 已清零）

（清理已完整落地的 `dropdown-button-parity` 后，剩余 39 项 T1 控件按 ADR-0058 归类如下）

| `ParityCoverage` | 数量 | 控件列表 |
| --- | --- | --- |
| `ReferenceBacked`（布局容器） | 7 | `Grid`, `Canvas`, `RelativePanel`, `VariableSizedWrapGrid`, `Viewbox`, `ContentPresenter`, `TwoPaneView` |
| `ReferenceBacked`（文本与输入） | 5 | `TextBlock`, `RichTextBlockOverflow`, `RadioButtons`, `SplitMenuFlyoutItem`, `AppBarElementContainer` |
| `ReferenceBacked`（图标家族） | 4 | `SymbolIcon`, `BitmapIcon`, `PathIcon`, `ImageIcon` |
| `ReferenceBacked`（集合与滚动） | 5 | `ItemsControl`, `ItemsRepeater`, `SemanticZoom`, `ScrollViewer`, `ScrollPresenter` |
| `ReferenceBacked`（导航与浮层） | 3 | `Frame`, `Popup`, `TitleBar`（补齐 `WidgetCatalogId`） |
| `ReferenceBacked`（确定性静态帧） | 7 | `MediaTransportControls`, `MediaPlayerElement`, `AnimatedIcon`, `AnimatedVisualPlayer`, `ParallaxView`, `InkCanvas / InkToolbar`, `InkPresenter` |
| `HostOrHardwareDependent` | 5 | `WebView2`, `CaptureElement`, `SwapChainPanel`, `AppWindow`, `MapControl` |
| `InternalPrimitive` | 1 | `LottieVisualSource`（纯动画数据源，由 `AnimatedVisualPlayer`/`AnimatedIcon` 承担视觉对照） |
| 视 SDK 实测包决定（`ReferenceBacked` 或 `NoUpstreamWinUi3Package`） | 2 | `TableView (WASDK Experimental)`, `Chart (WASDK Experimental)` |

## 5. ROI 四重门禁与 ADR-0028 豁免判定

| 指标 | Pass 门槛 | Exempt 门槛（ADR-0028） | 说明 |
| --- | --- | --- | --- |
| `bbox_matches` | 逐边 ≤ 1px | 逐边 ≤ 1px（不可放宽） | 含阴影与焦点环 |
| `intrinsic_matches` | 自由维度 ≤ 1px | 自由维度 ≤ 1px（不可放宽） | 受 `HasExplicitWidth` 控制 |
| `mean_de` (ROI) | ≤ 1.5 | ≤ 2.0（不可放宽） | ROI = `union(ref_bbox, ours_bbox, controlBounds) + 2px` |
| `p95_de` (ROI) | ≤ 4.0 | 允许超限（须复核） | 仅允许字形/边缘混合模型残差 |
| `over_limit_ratio` (`ΔE > 5.0`) | ≤ 2.0% | 允许超限（须复核） | 登记 `EXEMPT_CASES` 必须附具体 `reason` |

## 6. 双轨验证命令速查

### 轨道 A：本地静态契约自检 + 本仓库原生 `gate.yml` / 分区 `ci.yml`

```bash
# 1. 秒级静态契约自检（无需 Rust/.NET）
python3 .agents/skills/winui3-parity/scripts/check_parity_contract.py

# 2. 触发 ci-worker-01 验证当前分支提交（suite: all / fast / linux / windows）
gh workflow run ci-run.yml \
  --repo pengjiaxusz/ci-worker-01 \
  --ref main \
  -f sha="$(git rev-parse HEAD)" \
  -f base_sha="$(git merge-base origin/main HEAD)" \
  -f ref="$(git rev-parse --abbrev-ref HEAD)" \
  -f suite="all"
```

### 轨道 B：Windows 真机 WinUI 3 采图与像素差分

```bash
# 云端触发 parity-smoke.yml（按单个或逗号分隔控件精准回归）
gh workflow run parity-smoke.yml \
  --repo pengjiaxusz/unbound-ui \
  --ref "$(git rev-parse --abbrev-ref HEAD)" \
  -f control="Grid,Canvas,TextBlock" \
  -f theme="all" \
  -f refresh="true"
```

本机 Windows 环境等效命令：

```powershell
just parity capture --control Grid,Canvas,TextBlock --theme all --refresh
just parity diff --control Grid,Canvas,TextBlock --refresh
```

## 7. 常见坑

- **只跑 `just parity diff` 没跑 `capture`**：修改 `Catalog.cs` 或强调色资源后，必须先跑 `capture --refresh` 重新生成参考图，否则差分用的仍是旧 PNG。
- **漏加 `HasExplicitWidth`**：在 `Catalog.cs` 给控件设了 `Width = 200` 却忘了加进 `HasExplicitWidth()`，会导致固有宽度门禁误报失败。
- **把交互外壳揉进基准控件**：基准控件只还原 WinUI 3 官方模板（如 `RichEditBox` 不带自定义格式工具栏），组合外壳放在展台示例页中。
- **忘记 `lang-allow` 与 `rustfmt`**：Rust 生产代码与字符串默认禁中文（注释除外），格式化严格遵循 `rustfmt.toml`（edition 2021）。
