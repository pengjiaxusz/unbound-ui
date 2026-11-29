# 内置泛化工作区引擎、受控 N 路分屏与实时停靠布局预览

- **Status**: accepted

桌面应用若各自在应用层拼装工作区布局树、分屏比例同步与多窗停靠，极易演变成双份状态机、跨窗撕出串台与测试绕过命中链路的长期维护负担。因此决定在框架内新增零 GPU、零平台依赖的纯逻辑 crate `unbound-workspace`，将泛化工作区拓扑、五步原子布局事务（`Clone → Mutate → Normalize → Validate → Commit`）、停靠候选计算、进程级 4 态标签关闭历史（`ClosedTabHistory`）与策略配置（`WorkspacePolicy`）下沉为框架一等内置能力，并与 `unbound-widgets` / `unbound-app` 形成统一闭环。

## 关键架构裁决

1. **N 路同向展平分屏与受控单一事实源**：工作区树采用 N 路 `Split(orientation, children, weights)`，归一化时自动展平同向子分屏，拖动第 `i` 根分隔条仅调整相邻两栏权重且不影响其他兄弟栏。`SplitPane` / `MultiSplit` 全面改为受控模式，每帧消费工作区树权重作为唯一事实源，分隔条由框架原生指针捕获接管（彻底修复父/子键与非冒泡 `Drag` 错配）；拖动中执行比例 `[0.20, 0.80]` 与最小像素（默认 `180dp`，小窗退化为 `pair_extent / 2`）双钳制、等分磁吸（`gap * 2`）、双击复位与纵向顶部死区避让，松手单次提交事务。
2. **多层嵌套工作台与单窗格壳层融合**：两者均作为框架可配置一等能力内置。嵌套工作台（`TabSlot::Nested`）支持 `Alt` 停靠、多标签/分屏副窗回靠与显式命令创建，默认 `max_nesting_depth = 3`、强制防循环自嵌套、未固定且未命名时剩最后 1 个普通 `Page` 自动拆包坍缩；内部普通标签启用 `RootEdge` 免疫（允许拖入外层标签栏或拖出独立窗），后台未激活嵌套按祖先 `active_slot` 链路严格隔离，渲染层固化级联 `top_inset`、按深度递进主题视觉 Token 与节点级 `min_size = 0 + CLIP`。
3. **冻结基准树驱动的实时停靠布局预览**：为发挥框架高帧率渲染优势并彻底避免“布局一让位就把光标下热区移跑”的反馈振荡，起拖瞬间冻结 `BaselineHitSnapshot` 专用于热区命中计算（叠加 `6~8px` 边界滞回），仅在候选实质变化时运行 `simulate_drop` 生成预测布局树并由 `unbound-anim` 平滑插值让位（同窗 `ContentId` 零重建真内容实时渲染，跨窗展示高保真结构预览，自由空间切 `GhostPurpose::TearOutPreview`）。滚轮与 `↑`/`←`（上浮外层）、`↓`/`→`（下钻内层）实时切换嵌套层级并同步变形预览（移动超 `72dp` 自动复位）。
4. **同窗零重建、精确生命周期事件与 4 态关闭历史**：同窗内始终以 `ContentId` 作为稳定渲染键保证零重建；事务提交产出 `WorkspaceLifecycleEvent` 取代宿主手写全树孤儿扫描，并内置 `before_close` 拦截钩子与空副窗帧尾异步销毁。进程级 `ClosedTabHistory` 按时间倒序记录 `SingleTab`、`BatchTabs`、`NestedWorkbench`、`ClosedWindow` 四态复合条目（仅存轻量纯数据快照，默认上限 50 条，支持跨重启持久化与 `persistable: false` 隐私豁免），恢复时沿 `RestoreAnchor` 优雅降级。
5. **开箱即用扩展契约（`WorkspaceDelegate`）与标准窗口分层**：宿主只需实现 `tab_meta` 与 `render_content` 两项必填方法即可运行完整工作区，其余单例、克隆（含 `Ctrl+拖拽` 复制与嵌套递归过滤克隆）、状态快照、菜单扩展与关闭策略均为带默认值的可选钩子。`WorkspaceWindowShell` 固化标准 Z 序插槽（含 `WindowContentOverlay` 并在激活时屏蔽底层工作区拖拽）与统一 `Esc` 取消优先级链。

## Considered Options

- **仅在框架层修补 `SplitPane` 与 `Ghost`，把工作区树与停靠编排留在应用层**：无法消除各应用重复维护双份 `DockOverlayState`、分屏比例同步队列与孤儿扫描的根因，故否决。
- **采用纯二叉树分屏**：连续 3 栏同向分屏时拖动左侧分隔条会按比例挤压右侧全部子栏，且难以提供直观的多等分磁吸，故选用 N 路同向展平。
- **在实时预览中直接拿变形后的布局做命中测试**：会触发剧烈热区振荡，故强制采用「冻结基准树命中 + 预测树渲染」双树分离。

## Consequences

- `unbound-workspace` 保持纯逻辑零渲染依赖，所有拓扑、嵌套、预览模拟与关闭历史不变量均可在毫秒级单测中完备覆盖。
- 所有分屏拖动、壳层融合与停靠集成测试必须通过无头真实指针坐标流（`pointer_move → pointer_down → pointer_move → pointer_up`）验证，严禁手工伪造目标节点 `AppEvent::Drag` 绕过命中链路。
- 关联规格追踪：Ref #373。
