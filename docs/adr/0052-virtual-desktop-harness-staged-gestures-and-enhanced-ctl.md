# 多窗虚拟桌面测试宿主、有状态手势会话与增强控制面

- **Status**: accepted

随着内置工作区引擎、实时停靠布局预览与跨权限强类型拖拽系统（ADR-0050 / ADR-0051）落地，单窗原子测试宿主（ADR-0045）与仅限 9 种原子语义动作的控制面（ADR-0047）已无法无窗覆盖“拖到一半按 `Alt` 嵌套、滚轮切层级、拖出窗外生成 `TearOutPreview` 幽灵窗、跨权限 HUD 提示与中途抓帧”等高复杂度交互。因此决定将多窗测试与分阶段交互能力系统性前移至 L2/L3 与 `<app> ctl`，把必须依赖真机的边界收窄到真实双进程 OS 内核 UIPI 路径。

## 关键架构裁决

1. **L2/L3 升级为多窗虚拟桌面测试宿主（Virtual Desktop Harness）**：在 `unbound-app` 现有测试模块内扩展多窗宿主，驱动真实 `MultiWindowCoordinator`、多块虚拟显示器工作区与多份独立离屏 Vulkan 表面（复用进程级共享离屏设备，兼容硬件 GPU 与 Lavapipe/SwiftShader）。同时提供单窗截屏、`--desktop` 虚拟桌面 Z 序合成图（合并主窗、副窗、`TearOutPreview` 幽灵窗与 `DragFeedbackHud` 并附窗口外框元数据）与分阶段编号落盘的**手势取证包（Gesture Evidence Bundle）**。
2. **L2/L3 与 `<app> ctl` 1:1 共享有状态手势会话与统一时钟**：将一次性原子拖拽升级为可暂停的**有状态手势会话（Staged Gesture Session）**（`begin → move / hover / modifier / key / wheel → status / screenshot → commit / cancel`），会话激活期间截屏与状态查询绝不自动结束手势或执行抹掉瞬态预览的默认 `settle`。引入统一时钟抽象：L2/L3 与 `--headless --ctl` 默认使用确定性虚拟时钟（毫秒级无抖动推进 `500ms` 悬停、`30ms` 轮询与动画插值）；真机 GUI 保留真实墙钟。
3. **修订 ADR-0047 寻址边界并建立租约防卡死机制**：保留“语义优先、严禁 OS 全局鼠键注入”的核心原则，正式引入**语义锚点寻址（Semantic Anchor Target）**（节点 + 相对区域锚点 + 可选偏移）与窗外相对坐标（专用于撕出建窗与跨窗移动），并保留显式原始坐标调试开关；全链路穿透框架进程内真实指针/键盘命中路由。真机 GUI 下的控制面手势会话强制绑定 `session_id`、默认 30 秒租约超时自动回滚，并在检测到真人物理鼠标按下或 `Esc` 时立即抢占取消。
4. **`<app> ctl` 四组正交命令面与无窗离屏宿主**：在 `unbound-agent` 扩展协议、**拖拽诊断快照（Drag Diagnostics Snapshot）**与 `ActionLog` / `ctl repro` 录制模型；在 `unbound-app` 将 `<app> ctl`、HTTP/JSON 与 `/mcp` 统一收口为 `gesture`、`dnd`、`clock`、`drag status` + `screenshot [--desktop]` 四组正交能力，并为 `<app> --headless --ctl` 原生接入离屏 Vulkan 渲染模式（`--offscreen`）。其中 `ctl dnd` 与 `ctl clock` 仅在无头或显式测试模式下开放，Release 常规 GUI 默认拒绝注入以维持 ADR-0047 零攻击面策略。
5. **虚拟平台拖拽注入器 + 最小化 L4 双进程 UIPI 探针**：在 `unbound-platform` 抽象可注入的平台拖拽与中断接缝（`VirtualPlatformDnD`），使 L2/L3 与无头 `ctl` 100% 覆盖 `drag_bridge` 权限分流、UIPI 提示胶囊、第三方遮挡窗 Z 序探测与 `Alt+Tab` / `WM_CAPTURECHANGED` / 锁屏回滚。Windows 真机内核边界收口为独立自动化探针 `tools/uipi-probe`（`just verify-uipi-l4`），自动配对 Medium IL 与 High IL 真实进程并经 `ctl` 截屏取证验证 4 条核心跨权限路径。

## Considered Options

- **继续把多窗停靠与幽灵窗全部留在 L4 真机人工测试**：回归周期长、无法在 CI 拦截、拖拽中途状态难以稳定复现与取证，故否决。
- **在 `ctl` 中全面放开原始像素坐标或引入 OS 全局 `SendInput` 注入**：前者导致脚本脆弱易碎，后者污染宿主桌面焦点且无法在无头 CI 运行，故改用语义锚点 + 窗外相对坐标并走进程内真实指针路由。
- **在 `ctl` 中仅增加高层工作区语义命令（如 `workspace.dock`）**：绕过真实命中测试、拖拽防抖与实时预览管线，无法捕获同类真机交互缺陷，故否决。

## Consequences

- `ADR-0045` 的 L2/L3 边界由单窗扩展至多窗虚拟桌面与平台拖拽契约模拟，L4 进一步收窄至真实多进程 UIPI、原生 `SetCapture` / OLE / DWM 等不可替代的 OS 内核边界。
- `ADR-0047` 的“禁止外部坐标”红线正式演进为“语义锚点优先 + 窗外相对坐标 + 进程内真实事件路由（仍严禁 OS 全局键鼠注入）”。
- `GLOSSARY.md` 已同步收录新增领域术语；下游宿主应用零配置即可复用多窗无头/离屏测试宿主与增强 `<app> ctl`。
- 关联规格追踪：Ref #401。

## 2026-11 修订：反作弊端到端 UX 质检宪章

为确保 L2/L3 与 `<app> ctl` 自动化验收真正代表真实用户交互质量，正式确立**反作弊端到端 UX 质检宪章**：

1. **严禁绕过外壳与控件树自测**：所有工作区拖拽、停靠、嵌套、撕出、分屏与关闭历史验收用例，必须通过真实窗口外壳（`WorkspaceWindowShell`）、真实布局控件树命中路径与 `Virtual Desktop Harness` / `<app> ctl` 有状态手势会话驱动；禁止在 UX 验收用例中直接调用底层 `Workspace` 事务方法跳过指针命中、防抖、几何快照校准与预览管线。
2. **快照几何必须与真实控件树对齐**：`BaselineHitSnapshot` 构造参数（`SnapshotLayoutMetrics`）显式校准顶层 Chrome 偏移、嵌套标签条高度、右侧窗口按钮预留宽度与标签卡片最小/最大宽度，确保命中热区与屏幕真实渲染坐标严格一致。
3. **过程帧与终态双重取证**：关键手势场景必须同时校验中途诊断快照（候选语义、合法性、修饰键与嵌套面包屑、事件回执）与分阶段合成截屏（含主/副窗、`TearOutPreview` 真实帧预览窗与 `DragFeedbackHud`），杜绝仅断言最终数据模型而放过视觉错位、幽灵窗缺失或热区漂移。
