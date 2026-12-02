# ADR-0063：正交分层 UI 自动避让与指针空闲自动隐藏契约

**Status**: accepted

**Related**: [ADR-0060（统一浮层通道与五段式 Z 域分层不变量）](0060-unified-overlay-surface-channel-and-z-band-invariants.md)、[#543](https://github.com/pengjiaxusz/unbound-ui/issues/543)、[#544](https://github.com/pengjiaxusz/unbound-ui/issues/544)

## Context

`unbound-ui` 已通过 ADR-0060 建立五段式 `ZBand` 深度硬分区与 `OverlaySurface` 浮层通道，解决了浮层遮挡与裁剪逃逸问题。但在沉浸式画布、媒体播放器与多 HUD 浮动工作台场景下，仍存在两类高频共性缺口：

1. **同层浮动 Chrome 互相重叠**：工具栏、播控条、浮动信息卡、缩略导航等浮动 UI 若依赖应用各自硬编码几何分支，扩展困难；若强行按 `ZBand` 互相推挤，又会导致弹出的右键菜单、弹窗或 Toast 把底层常驻 HUD 推得四处乱跑；而视口收窄时强行隐藏用户主动打开的面板则违背直觉。
2. **指针静止自动隐藏与光标隐藏缺失**：沉浸式视口需要在指针静止一段时间后将浮动 Chrome 淡出并同步隐藏光标，但框架层尚无 `CursorIcon::Hidden` 变体，也缺少统一处理防抖阈值、悬停/弹窗抑制、`reduced_motion` 瞬切与 `next_wake_in` 定时唤醒（避免空转高刷）的空闲自动隐藏状态机；且自动隐藏与自动避让存在直接耦合——淡出控件若突然释放避让占位，会导致同层可见兄弟控件剧烈跳动。

## Decision

1. **引入正交于 `ZBand` 的分层 UI 自动避让系统（`AvoidanceLayerId` + `LayeredAvoidanceSolver`）**：
   - `AvoidanceLayerId` 与五段式 `ZBand` 严格正交：同一 `AvoidanceLayerId` 内的节点按 `priority` 降序与 `AvoidanceRole`（`Fixed` / `Movable`）自动避让、互不重叠；不同避让层之间完全互不干扰。
   - **避让优先、放不下时最小重叠回退**：求解器依次尝试首选位 → 方向偏好迭代滑移 → 安全区镜像换边；仅当安全区内所有无重叠候选位均容纳不下时，回退至安全区内总重叠面积最小的落位（`overlapped = true`），绝不擅自隐藏或丢弃用户界面。
   - **临时渲染偏移与平滑归位**：求解结果仅产出相对 `desired_rect` 的临时偏移量（配合 `AvoidanceOffsetAnimator` 平滑插值并尊重 `reduced_motion`），绝不覆写调用方持久化的用户自定义坐标。
2. **隐藏态默认保留避让占位不变量（`keeps_footprint_when_hidden = true`）**：
   - 浮动 UI 因空闲自动隐藏进入视觉淡出态时，默认继续保留同层避让占位，仅做不透明度淡出与命中穿透，保证同层常驻或豁免隐藏的兄弟控件绝不发生位移跳动。
3. **补齐跨平台隐藏光标与通用空闲自动隐藏控制器（`CursorIcon::Hidden` + `IdleAutoHideController`）**：
   - 在 `unbound-abi`（`NodeCursorIcon::Hidden`）、`unbound-input`（`CursorKind::Hidden`）与 `unbound-platform`（`CursorIcon::Hidden`，Win32 `SetCursor(NULL)`、Wayland `set_cursor(None)` 及无头编码）统一提供隐藏光标原语。
   - 在 `unbound-app` 提供 `IdleAutoHideController` 纯状态机（`Visible` / `FadingOut` / `Hidden` / `FadingIn`），统一管理空闲超时（默认 `2500ms`）、淡出/淡入时长（`250ms` / `120ms`）、移动防抖（`4dp`）、`reduced_motion` 瞬切、外部抑制原因（悬停/弹窗/拖拽/焦点/自定义抑制）以及 `next_wake_in()` 定时唤醒。

## Considered Options

- **直接复用 `ZBand` 作为避让层**：会导致同一 `ZBand` 内的弹窗/菜单与浮动 HUD 互相推挤，破坏预期叠放行为，予以否决。
- **空间不足时由框架内置强制隐藏低优先级节点**：框架无法理解应用侧哪个面板对用户更重要，擅自隐藏用户手动打开的面板体验恶劣，予以否决。
- **自动隐藏时释放避让占位**：鼠标每次静止与晃动都会让常驻/暂停态控件跟着来回跳动，视觉干扰严重，予以否决。

## Consequences

- 应用层可直接通过声明式 `AvoidanceItem` 获得跨层隔离、同层无重叠、窄屏最小重叠回退与障碍消失自动归位能力，不再手写硬编码避让分支；
- 沉浸式视口与媒体播放控件可复用 `IdleAutoHideController` + `CursorIcon::Hidden` 与 `next_wake_in()`，实现零空转功耗的平滑淡出/淡入与光标隐藏，且与分层避让天然零抖动协同。
