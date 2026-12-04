# ADR-0073: 统一上下文菜单会话服务与声明式贡献装配体系

- **状态**：已采纳（Accepted）
- **日期**：2026-12-04
- **关联 Issue**：#679

## 背景与问题

随着多视图桌面工作台（树视图、地址栏面包屑、主内容列表/画布、标签栏等）复杂度增长，早期仅提供静态 `Vec<MenuItem>` 与位置下标回调的上下文菜单原语暴露出四类共性架构问题：

1. **下标耦合与脆弱路由**：`MenuItem` 缺少稳定语义标识，激活回调仅返回扁平索引或路径 `Vec<usize>`，业务层被迫维护易碎的下标常量或文案反查。
2. **缺少保活交互语义**：开关行（`Switch`）与分段切换行（`Segment`）在桌面菜单中需要支持「点击不解散（Zero-Dismiss on Toggle）」，允许用户在同一会话内连续调整多项设置后再触发执行。
3. **单会话防护与多窗互斥不足**：缺少单调递增 `SessionToken` 防止延迟事件串台、缺少标准收敛的解散原因枚举，且 `OverlayManager` 缺少面向失焦/多窗口协调的批量轻关闭原语。
4. **跨视图菜单重复拼装**：树视图、地址栏、主视图常共享大部分实体操作，但各自手写菜单构建逻辑导致分隔符残留、规则分叉与维护成本剧增。

## 决策

在 `unbound-widgets` 与 `unbound-app` 中引入两层纯框架、零业务耦合的上下文菜单架构：

### 第一层：语义菜单项模型与单会话服务

- **稳定语义标识 `MenuItemId`**：为 `MenuItem` 增加 `id: Option<MenuItemId>`、`keep_open: bool`、`is_switch: bool`、`segments: Option<Vec<SegmentOption>>`、`active_segment: Option<String>` 与 `tooltip: Option<String>`，同时提供 `find_menu_item_by_id` / `find_menu_item_by_path` / `set_menu_item_checked_by_id` / `set_menu_item_segment_by_id` / `sanitize_menu_separators`。
- **单会话 `ContextMenuService`**：维护 64 位单调递增 `SessionToken`、空菜单拒绝、原子替换（`ContextMenuDismissReason::Replaced`）、陈旧令牌静默拦截、8 类收敛解散原因、按语义 ID / 路径深搜激活与零解散保活切换（`MenuInteraction::Toggled` / `SegmentSelected`）。
- **运行时与控件基座联动**：
  - `AppRuntime` 点击标记 `keep_open == true` 的叶子菜单项时不关闭当前菜单与级联路径，仅派发 `AppEvent::ContextMenuAction` 并刷新重绘；
  - `OverlayManager` 补充 `dismiss_all_light_dismiss`，`AppRuntime` 补充 `dismiss_transient_overlays`，`MultiWindowCoordinator` 补充跨窗临时浮层解散广播钩子；
  - `AddressBar` 导出 `resolve_address_bar_segment_hit` / `resolve_address_bar_sub_node`，`TreeView` 导出 `resolve_tree_row_hit`（归一折叠箭头与行键）。

### 第二层：声明式菜单贡献与装配引擎

- 在 `unbound_widgets::menu_composer` 中提供泛型 `MenuSection`、`MenuContribution`、`MenuContributor<Ctx>` 与 `MenuComposer<Ctx>`。
- 任意宿主可按上下文类型 `Ctx` 注册共享贡献者与视图专属贡献者；`compose(&ctx)` 确定性排序、在非空相邻分组间自动插入分隔符，并递归清理首尾及连续重复分隔符。

## 权衡与兼容性

- **严格向后兼容**：所有 `MenuItem` 新增字段均通过默认构造器填充，`ContextClose` 保持不变，新增独立 `ContextMenuDismissReason` 与 `From<ContextClose>` 转换，避免破坏任何现有调用方的穷举匹配。
- **零业务耦合**：框架层不感知文件系统、驱动器或特定业务域规则，所有领域过滤与安全策略由下游应用在各自的 `MenuContributor<Ctx>` 中表达。
