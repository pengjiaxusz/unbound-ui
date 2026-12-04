# ADR-0076: 窗口圆角偏好、无边框阴影配置与全局资源生命周期协调器

**Date**: 2026-12-04
**Status**: Accepted
**Related**: [#706](https://github.com/unbound-ui/unbound-ui/issues/706)

## 背景与问题

1. **无边框窗口 DWM 圆角与阴影配置僵化**：
   - 先前 `unbound-platform` 在 Win32 无边框路径（`apply_borderless_dwm`、`install_frame_subclass` 与 `WM_DWMCOMPOSITIONCHANGED`）中硬编码了 `DWMWCP_ROUND` 与 1px 顶边 `DwmExtendFrameIntoClientArea` 扩展，仅在建窗阶段针对 `WindowRole::Ghost` 特判 `DWMWCP_DONOTROUND`。
   - 这导致业务窗口或特定浮层无法声明方角（`DoNotRound`）、小圆角（`RoundSmall`）或显式关闭无边框 1px 顶边阴影；且一旦安装自定义边框子类或系统触发 `WM_DWMCOMPOSITIONCHANGED`，硬编码逻辑会覆写窗口原始意图。
2. **跨子系统资源占用协调与空闲回收缺失**：
   - 桌面应用往往同时运行多个独立子系统（如媒体解码、缩略图缓存、后台索引、前台交互预览等），它们可能在后台线程持有文件句柄或大块内存缓冲。
   - 当用户执行文件重命名、删除、移动或切换工作区时，若缺乏统一的进程级协调机制，容易出现：
     - 文件句柄未同步释放导致操作系统拒绝变更；
     - 刚中断旧任务，另一后台线程立刻竞态重入再次打开同一路径；
     - 各子系统各自手写空闲回收定时器与字节预算 LRU，增加样板代码与维护成本。

## 决策

### 1. 窗口圆角偏好与无边框阴影开关（`unbound-platform` + `unbound-ui` 门面）

- 在 `crates/unbound-platform/src/window.rs` 新增：
  - `WindowCornerPreference` 枚举：`Default`（默认）、`DoNotRound`、`Round`、`RoundSmall`，映射到 Win11 `DWMWA_WINDOW_CORNER_PREFERENCE`（`DWMWCP_DEFAULT` / `DWMWCP_DONOTROUND` / `DWMWCP_ROUND` / `DWMWCP_ROUNDSMALL`）。
  - `WindowConfig` 新增字段 `corner_preference: WindowCornerPreference`（默认 `Default`）与 `borderless_shadow: bool`（默认 `true`），提供链式方法 `.with_corner_preference(...)` 与 `.with_borderless_shadow(...)`。
  - `WindowConfig::ghost()` 与 `WindowConfig::ghost_with_purpose()` 默认配置为 `corner_preference = WindowCornerPreference::DoNotRound`、`borderless_shadow = false`。
- 在 `crates/unbound-platform/src/win32_frame.rs` 与 `crates/unbound-platform/src/backend.rs`：
  - 引入每窗 `BorderlessDwmConfig` 进程内注册表（并在 `WM_DESTROY` / `WM_NCDESTROY` 自动清理），抽离 `set_window_corner_preference`、`apply_borderless_dwm_with_config` 与纯函数 `resolve_borderless_dwm_margins(backdrop_extended, borderless_shadow)`。
  - 仅在 `borderless_shadow == true` 或存在活跃后景材质（`backdrop`）时调用 `DwmExtendFrameIntoClientArea`；当 `borderless_shadow == false` 且无后景材质时跳过 1px 顶边阴影扩展。
  - 在窗口创建、`install_frame_subclass` 以及 `WM_DWMCOMPOSITIONCHANGED` 中统一读取每窗配置，消除硬编码。
- 在 `crates/unbound-ui` 门面导出 `WindowCornerPreference`，并在 `AppConfig` 提供同名配置字段与链式方法透传至 `WindowConfig`。

### 2. 全局资源生命周期与驱逐协调器（`unbound-app::resource` + `unbound-ui` 门面）

- 在 `crates/unbound-app/src/resource.rs` 提供轻量、零业务耦合、线程安全的进程级协调原语：
  - `ResourceKey`：支持 `ResourceKey::new(...)` 与 `ResourceKey::from_path(...)`，统一将 `\` 转为 `/`、剥离 `\\?\` 长路径前缀、去除末尾 `/`、对 Windows 盘符前缀小写归一化，并提供严格路径边界匹配的 `matches_scope(&self, scope: &ResourceKey) -> bool`。
  - `ResourceOwnerPriority`：`BackgroundAutoRelease` 与 `ForegroundInteractive`。
  - `ResourceOwnerSpec`：声明 `owner_id`、`priority`、`idle_ttl`、`on_interrupt` 与可选 `on_idle_reclaim`。
  - `ResourceLease`（RAII 占用租约，Drop 自动释放）与 `OperationSilenceGuard`（RAII 操作静默闸，Drop 自动解除）。
  - `ResourceRegistry`（提供独立构造 `ResourceRegistry::new()` 与全局单例 `ResourceRegistry::global()`）：
    - `register_owner` / `unregister_owner` / `has_idle_reclaim_owners`；
    - `acquire`（命中任意活跃静默闸时返回 `None` 拒绝重入）/ `is_silenced` / `active_leases_matching`；
    - `interrupt_owner` / `interrupt_scopes`（释放内部锁后同步执行回调，避免自死锁且不依赖窗口重绘）；
    - `reclaim_and_guard`（先挂静默闸防竞态重入，再同步打断所有匹配注册者，最后返回 RAII 闸门）；
    - `tick_idle_reclaim(now)`（触发所有注册者的空闲回收钩子）。
  - `ByteBudgetLru<K, V>`：提供 `max_bytes`、`idle_ttl`、`get`/`get_at`、`get_mut`/`get_mut_at`、`insert`/`insert_at`、`remove`、`retain`、`trim_idle(now)`、`clear`、`current_bytes`、`len` 等受预算与 TTL 管控的通用 LRU 缓存。
- 在 `MultiWindowCoordinator` 事件循环（`frame` / `event` / `next_wake`）中按 1 秒低频节流调用 `ResourceRegistry::global().tick_idle_reclaim(Instant::now())`，且仅在存在空闲回收注册者时参与 `next_wake` 调度，保持空闲零渲染能效。
- 经 `unbound-app` 与 `unbound-ui` 门面统一导出上述全部类型。

## 后果与影响

- **向后兼容**：`WindowConfig::default()` 与 `AppConfig::default()` 保持 `corner_preference = Default`、`borderless_shadow = true`，既有窗口外观不受破坏；幽灵窗配置从建窗特判收敛为声明式默认值。
- **零死锁与异常安全**：`ResourceRegistry` 在执行外部回调前严格释放内部互斥锁，并在 `reclaim_and_guard` 回调前即构造 `OperationSilenceGuard`，即使回调 panic 也能自动清理静默闸。
- **零业务耦合**：资源协调器仅操作标准化字符串/路径键与闭包钩子，不引入任何具体文件系统或业务领域依赖。
