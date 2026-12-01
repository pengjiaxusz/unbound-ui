# 55. 浏览器风格鼠标中键自动滚动（Middle-Mouse Auto-Scroll）

- **Status**: accepted（目标范围已由 ADR-0056 演进扩展至全仓统一 `ScrollableArea` 基础设施）

## 背景

桌面端长文档、列表与画布视图普遍需要浏览器（Chrome / Edge / Firefox）风格的鼠标中键自动滚动（Auto-Scroll）交互。此前 `unbound-ui` 的 `ScrollView` 仅支持滚轮、`ScrollBar` 拖拽及程序化滚动，鼠标中键仅用于 Tab 关闭等局部动作，缺少完整的自动滚动会话、速度曲线、视觉锚点与动态方向光标。

## 决策

1. **运行时全局会话 + 控件层纯数学/视觉分离**：在 `unbound-widgets::scroll` 中实现纯无状态的轴向判定、死区与非线性速度曲线（`compute_auto_scroll_velocity`）、即时滚动状态推进（`ScrollState::scroll_by_immediate`）以及 Fluent 锚点指示器（`build_auto_scroll_anchor_output`）；在 `unbound-app` 的 `AppRuntime` 中维护全局 `AutoScrollSession`，统一仲裁中键按下、事件隔离、帧推进与退出。
   - 相比将自动滚动分散到各个 `ScrollState`，全局会话能够天然保证单会话互斥、跨视口拖拽不中断、激活期间屏蔽底层 Hover/Tooltip/Wheel、消费退出点击以及在所有裁剪区之上绘制锚点浮层。
2. **双模式状态机**：支持浏览器标准的 `PendingMiddleDown` → `HoldDrag`（移动超过 `6px` 阈值，松开中键退出）与 `ClickLocked`（原地单击中键锁定，再次点击任意鼠标键或按 `Esc` 退出），并在锚点周围保留 `12px` 静止死区，超出死区后按分段非线性曲线平滑加速（上限 `2400 px/s`）。
3. **高 DPI 自定义光标 + 系统光标降级**：通过 `unbound_platform::register_custom_cursor` 注册矢量化栅格的中心与八向自动滚动 RGBA 位图光标（热点居中），在无头或不支持自定义位图光标的后端自动降级为系统 `Move` / `NsResize` / `EwResize` / `NwseResize` / `NeswResize`，无需改动底层 `CursorIcon` 枚举 ABI。

## 后果

- 所有 `ScrollView` 默认获得与桌面浏览器一致的中键自动滚动能力，同时保留按控件关闭（`auto_scroll_disabled`）及子控件优先消费中键（如 Tab 中键关闭）的仲裁优先级。
- `AppRuntime::next_wake_in` 在自动滚动激活且速度非零时主动返回短唤醒间隔（`8ms`），保证 `WaitUntil` 事件循环在鼠标静止于偏离位置时仍能持续平滑滚动。
