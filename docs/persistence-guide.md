# UI 状态持久化与延迟水合接入指南（ADR-0062）

本指南供新增或改造带滚动与视图状态的控件/页面时按需查阅。`unbound-ui` 保持**严格无磁盘 I/O**，仅提供状态快照导出、延迟水合与编译期类型防遗漏机制。

## 1. 声明 `ScrollableArea` 持久化策略

所有 `ScrollableArea` 构造器均强制要求传入 `ScrollPersistence`：

- **`ScrollPersistence::Persist(PersistKey)`**：跨重启需要恢复滚动位置的区域。`PersistKey` 必须使用与单次运行期 `NodeId` / 内存地址解耦的稳定语义键（例如 `"tab:{content_id}/list/main"`）。
- **`ScrollPersistence::Ephemeral`**：刻意不跨重启恢复的瞬态区域（如右键菜单、临时弹出面板、一次性预览浮层）。

## 2. 宿主导出与冷启动水合

- **导出**：宿主按自身防抖/退出策略调用 `AppRuntime::export_persisted_ui_state()` 获取 `PersistedUiStateSnapshot`，自行序列化落盘（可与 `unbound_workspace::WorkspaceSessionSnapshot` 组合使用）。
- **水合**：宿主冷启动读盘后调用 `AppRuntime::hydrate_persisted_ui_state(snapshot)`，运行时会为每个 `PersistKey` 自动挂起一张 `ScrollRestoreTicket`（默认超时 `3000ms`）。

## 3. 异步内容加载与锚点覆写

- 异步列表或文档在首帧 `content_size` 为 `0` 时，框架会保留 `ScrollRestoreTicket` 而不会提前钳制归零。
- 当宿主确认内容已加载完成但总高度小于旧偏移时，调用 `mark_scroll_content_ready(&key)` 立即安全钳制落位并消费票据。
- 当宿主基于业务条目锚点计算出更精确的偏移时，调用 `override_pending_scroll_target(&key, offset)` 覆写票据目标。

## 4. 交互不变量

- **User-Interrupt-Wins**：在票据落位前，用户触发滚轮、滑块拖拽、轨道点击、中键自动滚动或键盘滚动时，对应票据立即作废，框架绝不与用户争夺滚动条。
- **未访问区域零丢失**：尚未挂载或仍处于待恢复状态的持久化键，在再次调用 `export_persisted_ui_state()` 时会原样保留其目标偏移，不会被归零覆写。
