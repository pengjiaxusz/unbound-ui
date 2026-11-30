# 进程级强类型拖拽仲裁、结构化幽灵窗路由与 Windows 跨权限桥接

- **Status**: accepted

桌面多窗应用同时面临工作区标签拖拽、标题栏窗口移动、分屏拖动以及跨程序/跨权限文件拖放。此前 `WindowRole::Ghost` 缺少结构化用途字段导致标题前缀路由串台，无键 FIFO 队列导致副窗载荷存在错配风险，而各交互通道各自维护局部拖拽状态则容易互相抢占热区或在异常中断时卡死。因此决定在 `unbound-platform` 与 `unbound-app` 建立统一的强类型拖拽仲裁体系与结构化多窗身份契约。

## 关键架构裁决

1. **结构化 `GhostPurpose` 与 `WindowLaunchToken`**：`WindowConfig` 废除以标题字符串区分幽灵窗用途的做法，改为强类型 `GhostPurpose::{DragProxy, TearOutPreview, Custom(u64)}`，其中 `DragProxy` 与 `TearOutPreview` 由框架单一拖拽协调器统一驱动；辅助窗口创建携带显式 `WindowLaunchToken`，多窗工厂按键精确配对载荷，废除无键 FIFO 队列。
2. **进程级互斥仲裁（`ActiveDragKind`）与双保险类型系统**：全进程同一时刻仅允许唯一激活态（`None | DataDrag | TabDrag | WindowDrag | SplitResizeDrag`），进入工作区拖拽时文件放置区与外部轮询强制静默，反之亦然。`DataDrag` 采用开放式多形态 `DragPayload`，一等内置 `StandardPayload::{Files, Text, Url, Image, VirtualFiles}` 五类标准载荷并支持与 `Custom<T>` 同会话混装（应用内消费强类型，拖出窗外自动降级标准系统协议）。所有目标控件实现声明式 `DropTarget::negotiate` 返回 `Ignore | Reject(reason) | Accept`，兼作第二道类型隔离防线并直接驱动统一无焦点胶囊 `DragFeedbackHud`。
3. **热区物理隔离与主/副窗拖动分流**：原生 `WM_NCHITTEST` 仅负责外圈缩放边框（最大化返 `HTCLIENT`），严禁返回 `HTCAPTION`，标题栏空白区拖动权收归 UI 命中层并与 `ShellTabStrip` 严格空间互补。主窗空白标题区走 OS 原生移动以保留系统贴边分屏；副窗走半透明（`~0.55`）自绘跟踪并在目标窗 `12dp` 容差内原地悬停满 `500ms` 才武装整窗回靠，避免快速路过主窗时误合并。`DragSource` 采用位移阈值（`5dp`）与双击防抖延迟提交（`drag_committed`），不吞单击并与空白区框选消歧。
4. **Windows 全权限双向文件拖拽闭环**：
   - **本进程内（同窗同 Tab / 同窗跨 Tab 悬停 `500ms` 切页 / 跨窗口）**：无论管理员或非管理员权限，一律走进程内直通路由（含 `HoldGate` 与修饰键预览），避免管理员停用 `IDropTarget` 后内部体验退化；
   - **跨程序外拖**：仅写纯 UTF-16 `CF_HDROP` 防第三方软件乱码；启动时初始化 COM `Low Mandatory Label` 安全描述符解决 High IL 向 Medium IL 投递 `RPC_E_ACCESS_DENIED`；非管理员向管理员外拖受 UIPI 硬限制时，经 `30ms` 目标探测在 `DragFeedbackHud` 明确提示禁止原因；
   - **跨程序拖入**：非管理员走原生 OLE `IDropTarget`；管理员自动放行 `WM_DROPFILES` 过滤并配合受 `mouse_down_inside == false && ActiveDragKind == None` 保护的 `30ms` 非侵入式悬停轮询，保证全维度均有实时视觉提示。
5. **异常中断看门狗与平台护栏**：拖拽期启用原生 `SetCapture` 并按 OS 真实顶层 Z 序探测目标窗（防止穿透第三方遮挡窗）；吞掉 `Alt` 触发的 `SC_KEYMENU` 防止菜单循环劫持焦点；`Alt+Tab` 按拖拽类型分流（文件拖拽绝不取消以支持切窗投递；Tab/副窗切至第三方程序松手则安全取消回滚，切至本应用其他窗保持存活）；右键取消、`Esc`、`WM_CAPTURECHANGED`、锁屏与 `16ms` 左键松手补漏共同保证永不卡死拖拽态。

## Considered Options

- **继续靠标题前缀区分幽灵窗并仅修补标题更新竞态**：仍把框架内部代理窗与宿主自定义幽灵窗耦合在脆弱字符串约定上，无法根治串台，故否决。
- **全链路统一走 OS OLE 而不做进程内直通**：管理员模式下为兼容外部 `WM_DROPFILES` 执行 `RevokeDragDrop` 后，本程序内部文件拖拽与跨 Tab 悬停切页会同步退化，故否决。

## Consequences

- 框架内置开箱即用的多类型跨权限拖拽能力，外部应用通过 `DragSource`、`DropTarget::negotiate` 与 `DragPolicy` 即可自由消费内置类型或扩展 `Custom<T>`。
- 一期先打穿 `Files` 全权限双向闭环与 `Text/Url`，`Image` 与 `VirtualFiles` 平台流编解码按二期增量补齐，但公开类型与协商接口一期到位。
- 关联规格追踪：Ref #373。

## 2026-11 修订：真实内容撕出预览、单标签升级整窗移动与固定标签越界自动解固

在工作区拖拽端到端 UX 质检中，补充以下四项强约束并回写至框架核心契约：

1. **`GhostPurpose::TearOutPreview` 升级为真实内容预览窗**：不再仅渲染抽象轮廓线框，而是在拖出窗外瞬间捕获源视图帧快照并套用半透明真实窗口外壳，尺寸 1:1 跟随源视口（并在拆壳建窗时通过 `Workspace::from_detached_slot` 保持内容与结构连续性）。
2. **单顶层槽位拖出自动升级整窗移动（`DockCandidate::UpgradeToWindowMove`）**：当窗口仅剩唯一的顶层槽位（单普通 Tab 或唯一顶层嵌套工作台整壳）且指针离开窗口边界时，停靠判定禁止返回 `DockCandidate::TearOut`，改为返回合法候选 `DockCandidate::UpgradeToWindowMove { window_id }`，由多窗协调器直接切换为整窗移动；若顶层仅 1 个嵌套工作台但内部含 ≥2 个叶子 Tab，拖拽内部子 Tab 仍允许正常 `TearOut` 建新副窗。
3. **常驻按键引导提示**：拖拽反馈胶囊（`DragFeedbackHud`）在工作区拖拽全程保持简洁的修饰键与层级操作引导（如 `Alt` 嵌套、`Wheel / Arrows` 切层级、`Esc` 取消），避免用户因隐藏快捷键而难以发现高阶能力。
4. **固定标签（Pinned）越界自动解固**：固定标签在同组内仍严格遵守左侧固定分区隔离；一旦跨出原固定分区（拖入其他标签组、拖向分屏边缘/窗口根边、并入嵌套工作台、跨窗挂载或撕出为独立副窗），内核自动清除 `pinned = false` 并发出可观测的 `WorkspaceLifecycleEvent::UnpinnedByDrag` 事件，避免跨区停靠被分区错误阻断。
