# 62. ScrollableArea 显式持久化契约与延迟滚动水合机制

- **Status**: accepted
- **关联**: 演进扩展 ADR-0050（内置工作区引擎与会话快照）、ADR-0056（统一 `ScrollableArea` 底层基础设施）

## 背景

ADR-0050 已在 `unbound-workspace` 中提供了进程级多窗口会话快照（`WorkspaceSessionSnapshot`，含窗口几何、布局树、关闭历史与每页不透明 `page_payloads`），ADR-0056 已将全仓滚动状态收口至运行时的统一 `ScrollableArea` 基础设施。但 `unbound-app` 的 `StateStore`（持有所有 `ScrollState`）仍完全停留在内存瞬态，缺少与会话持久化衔接的通用机制：

1. **异步内容加载导致首帧钳制归零**：列表、树状视图或分页文档在冷启动水合时，首帧 `content_size` 尚未就绪（常为 `0`）。若业务层直接调用 `set_scroll_offset(target)`，运行时会在首帧几何合入后将其立即钳制回 `0`，导致滚动位置恢复失效。
2. **缺少显式持久化声明导致新增控件易遗漏**：当前 `ScrollableArea` 仅接受易变的数字 `id: u64`，框架无法区分某滚动区域“应当跨重启持久化”还是“刻意保持瞬态”，新控件与新页面极易在不知情的情况下漏接持久化。

## 决策

在保持 `unbound-ui` **严格无磁盘 I/O（存储后端无关）**的前提下，将通用 UI 控件状态持久化与延迟水合下沉为框架级机制：

1. **显式 `ScrollPersistence` 策略与稳定 `PersistKey`**：
   - `ScrollableArea` 要求调用方显式声明 `persistence: ScrollPersistence`，分为 `Ephemeral`（显式瞬态）与 `Persist(PersistKey)`（跨重启持久化）；不再提供静默跳过持久化的隐式默认构造，借助 Rust 类型系统在编译期防遗漏。
   - `PersistKey` 采用与运行时节点号解耦的稳定语义键（如 `"tab:{content_id}/main"`），确保跨会话重启、窗口重建后键名一致。
2. **`ScrollRestoreTicket` 延迟滚动恢复票据**：
   - 水合时，运行时为每个待恢复的 `PersistKey` 挂起一张 `ScrollRestoreTicket`（包含目标 `offset: Vec2`、可选业务锚点解析结果与超时上限，默认 `3s`）。
   - 每帧合入最新 `content_size` 后：若内容仍在加载或尚未达到可承载目标偏移的尺寸，保留票据而不提前钳制销毁；一旦内容就绪（业务显式标记 `content_ready` 或布局满足条件/达到超时上限），一次性精准落位并消费票据。
   - **用户中断优先（User-Interrupt-Wins）**：在票据被消费前，只要用户主动触发滚轮、拖拽滑块、中键自动滚动或键盘滚动，立即作废对应票据，绝不与用户争夺滚动控制权。
3. **纯数据导出与水合接口（零磁盘 I/O）**：
   - `unbound-app` 暴露纯数据接口 `export_persisted_ui_state()` 与 `hydrate_persisted_ui_state(snapshot)`，统一收口所有 `ScrollPersistence::Persist` 区域的滚动偏移（后续 `SplitPane`、`TreeView` 展开态等可复用同一快照通道），由宿主应用决定序列化格式、防抖时机、原子写盘与隐私过滤。
4. **文档与 Agent 约束**：
   - 在 `AGENTS.md` 追加极简持久化红线指针，并配套按需阅读的 `docs/persistence-guide.md`，确保后续新增有状态控件时零遗漏且不增加常驻上下文负担。

## Considered Options

- **方案 B（否决）：全部留在宿主应用侧手写恢复胶水**。每个异步滚动视图都需重复实现“等待内容就绪、避免首帧钳制、检测用户中断”的状态机，且无法在编译期约束新增滚动区。
- **方案 C（否决）：由 `unbound-ui` 直接托管文件读写与自动落盘循环**。会侵入宿主应用的数据目录规划、便携模式、多数据根与隐私脱敏策略，破坏框架无 I/O 边界。

## 后果

- 所有基于 `ScrollableArea` 构建的异步列表、树视图与文档视口均可获得一致、防首帧归零且尊重用户中断的跨重启滚动恢复能力。
- 现有 `ScrollableArea` 调用点需显式标注 `ScrollPersistence::Persist(...)` 或 `ScrollPersistence::Ephemeral`，为后续新增功能提供编译期防遗漏保障。
- 框架层与宿主应用职责清晰分离：`unbound-workspace` 负责多窗布局与 `page_payloads` 容错协议，`unbound-app` 负责控件态导出与延迟水合，宿主负责落盘与业务语义。
