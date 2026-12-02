# ADR-0064：通用搜索框组件（SearchBox）与统一检索引擎（SearchMatcher）契约

**Status**: accepted

**Supersedes**: [ADR-0018（搜索覆盖层就地修复而非复用 CommandPalette 组件）](0018-search-overlay-fix-in-app-layer.md)

**Related**: [ADR-0011（编辑核心与 IME 组合缓冲区）](0011-ime-composition-is-buffer-text.md)、[ADR-0046（统一快捷键与 CommandRegistry）](0046-unified-shortcut-and-trigger-system.md)、[ADR-0056（统一可滚动区域基础设施）](0056-unified-scrollable-area-infrastructure.md)、[ADR-0060（统一浮层通道与五段式 Z 域分层不变量）](0060-unified-overlay-surface-channel-and-z-band-invariants.md)、[ADR-0062（ScrollableArea 持久化与延迟水合）](0062-scrollable-area-persistence-and-deferred-hydration.md)

## Context

`unbound-ui` 在早期通过 ADR-0018 临时在 `apps/showcase` 应用层手写了顶栏搜索框，并在 `unbound-widgets` 中分散演化出多个各自实现过滤、输入与下拉逻辑的控件（`AutoComplete`、`CommandPalette`、`Combobox`、`AddressBar`、`NavigationView`、`Transfer`、`ShortcutManager`、`GenericDataTable` 等）。随着组件规模扩大，这种分散实现暴露出五类结构性问题：

1. **编辑核心与 IME 割裂**：部分控件（如 `CommandPalette`、`NavigationView::search_query`、`DataGrid`）仍使用裸 `String` 而非 `TextEditState`，违背 ADR-0011，缺失 IME 组合态隔离、选区与撤销栈。
2. **检索能力参差不齐**：`unbound-text` 已具备覆盖 27,500+ 汉字、200+ 多音字、6 套双拼方案与 `char_ranges` 高亮区间的 `PinyinMatcher`，但仅有 Showcase 与 `GenericDataTable` 接入，且缺少统一的多词 `AND`、多字段加权、`TextSpan` 高亮切片、连接符容错、有界安全护栏与查询缓存。
3. **浮层、滚动与交互不变量缺失**：Showcase 顶栏搜索框硬截断 6 条不可滚动且绕过 `OverlaySurface`；各下拉控件在键盘环绕、跳禁用项、多段式 `Esc`、指针/键盘模态隔离（防静止鼠标抢焦点）、防 Light-Dismiss 重开守卫与 Non-Necessary-No-Scrollbar 等体验细节上各自为政。
4. **树形过滤、历史记录与异步防竞态无统一抽象**：`TreeView` / `TreeTable` / `Cascader` 缺少保留祖先路径且清空可无损恢复折叠态的树过滤适配；地址栏与高频搜索缺少可单条删除（含 `Shift+Delete`）的 MRU 历史槽与隐私开关；外部/异步检索缺少 `query_seq` 防乱序覆盖契约。
5. **测试覆盖与独立验收缺少刚性护栏**：缺少针对拼音/双拼边界、超长回溯安全、IME 组合态、浮层子树命中保护与全仓迁移回归的独立契约测试门禁。

## Decision

1. **三层正交架构（Q1）**：
   - **`unbound-text` 检索引擎层（`SearchMatcher`）**：在现有 `PinyinMatcher` 之上封装多词 `AND` 分词、多字段加权（标题 > 副标题 > 关键词）、可选 `recency` 加权、可选连接符容错（忽略 `-`/`_`/`/`）、可选英文离散子序列回退与 `char_ranges -> TextSpan` UTF-8 字节高亮转换；默认读取全局原子 `PinyinConfig` 并支持实例覆写（Q4、Q12）。
   - **`unbound-widgets` 通用搜索框（`SearchBox`：`SearchBoxState` + `SearchBoxDesc`）**：复用 `TextEditState`、`OverlaySurface`（`ZBand::Popup`）、`place_anchored_popup`、`ScrollableArea(ScrollPersistence::Ephemeral)` 与 `RichTextLineDesc`，原生支持 **Inline Filter（纯搜索框驱动外部容器）** 与 **Dropdown Suggest（带弹出候选列表/分组/树/历史）** 两种模式，支持单选与可选多选（将右键排除与 AND/OR 三态分面留给上层 `FilterPopup` 组合，Q3）。
   - **领域外壳复用与全仓三梯队迁移（Q5、Q14、Q15）**：第一梯队（Showcase 顶栏、`AutoComplete`、`CommandPalette`、`Combobox`、`AddressBar`、`NavigationView`、`Transfer`、`ShortcutManager`、`GenericDataTable`）、第二梯队（`Select`、`TagInput`、`Cascader`、`RichSuggestBox`、`ExcelColumnFilterTable`）、第三梯队（`ListBox`、`TreeView`、`TreeTable`、`PropertyGrid`、`DataGrid`）按波次迁移；WinUI 3 基准对齐控件严守 Parity 视觉零退化，内部裸 `String` 搜索字段彻底清零。
2. **检索安全与性能红线（Q4、Q11）**：
   - 修复空文本误匹配边界，保证全 Unicode 标量安全（零字节切片 panic），对超长输入与回溯步数施加明确上限以杜绝指数级卡死；
   - 引入查询版本脏标记缓存，消除每帧重复全量扫描；
   - 同时支持本地托管与外部/异步受控模式（`SearchSource::External`），内置递增 `query_seq` 序号防止旧慢响应覆盖新查询；下拉列表采用视口切片虚拟化并满足 Non-Necessary-No-Scrollbar（未超最大高度时不显滚动条）。
3. **统一交互状态机与领域升级（Q2、Q3、Q7–Q10、Q13）**：
   - **键盘与四段式 `Esc`**：`ArrowUp`/`ArrowDown`（及可选 `Ctrl+N`/`Ctrl+P`）跳过禁用项/分组头/分隔线且默认首尾环绕并自动 `scroll_into_view`；`PageUp`/`PageDown` 按页截断；`Home`/`End` 聚焦有文本时优先服务光标编辑；IME 组合态期间 `Enter` 绝不提交；`Escape` 严格按“取消 IME 组合 → 清空搜索词 → 收起下拉 → 失焦/关闭”四段推进。
   - **补全与输入增强**：内置 `CompletionMode::{None, TabFill, InlineGhost}`（默认 `None` 保护无障碍 Tab 链）；支持 `autoHidden` 键入即搜、一键清空、窄宽自动折叠为放大镜、自定义项提交槽（`Add "..."`）、实时输入校验提示条、1.5px 指针/键盘模态隔离与防 Light-Dismiss 重开守卫。
   - **`AddressBar` 升级**：未主动选择建议时 `Enter` 优先按原文本解析路径/搜索，主动选择建议后优先提交高亮项；外部点击一步退出编辑态。
   - **树形过滤（`TreeSearchFilter`）**：默认过滤裁剪并保留祖先桥接路径，清空搜索后无损恢复搜索前原始展开/折叠状态；同步提供“高亮跳转（`F3`/`Shift+F3`）”可选模式。
   - **历史记录 / MRU**：支持空查询展示历史、单条删除按钮与 `Shift+Delete` 快捷键删除、清空历史及 `record_history: false` 隐私开关；严守 ADR-0062 零磁盘 I/O，通过事件回调由宿主负责持久化。
4. **独立测试 Agent 与反假绿门禁（Q6、Q16）**：
   - 后续按 Spec 拆分为实现 Ticket 与独立测试 Ticket，由独立测试 Agent 仅依据 Spec 契约与公开 API 编写覆盖检索引擎、安全边界、交互状态机、树形过滤、浮层/无障碍/滚动契约、异步竞态及全仓迁移回归的测试集，严禁恒真断言与跳过核心路径。

## Considered Options

- **继续沿用 ADR-0018 在应用层与各控件内各自维护搜索逻辑**：导致 IME、拼音/双拼、高亮、滚动与浮层行为持续漂移且每帧重复分配，予以否决。
- **将三态分面过滤（右键排除、AND/OR）全部塞入通用 `SearchBox`**：会让基础搜索框过度膨胀并污染地址栏/下拉框语义，决定仅内置单选与可选多选，将三态分面留在上层 `FilterPopup` 组合。
- **在框架层直接读写历史记录 JSON 文件**：违背 ADR-0062 框架零磁盘 I/O 红线，改为纯内存 MRU + 宿主持久化回调。

## Consequences

- ADR-0018 正式被本 ADR 取代，Showcase 顶栏与全仓 18+ 搜索/下拉/过滤控件收口至单一真相源（`SearchMatcher` + `SearchBox`）；
- 所有新增与迁移后的搜索控件天然具备 6 套双拼/多音字/高亮、完整 IME 隔离、统一 `OverlaySurface` 与 `ScrollableArea(Ephemeral)` 滚动、视口虚拟化、树形无损过滤及无障碍 Combobox 语义；
- 全仓迁移将按三梯队分波次推进，既保证架构统一，又通过 WinUI 3 Parity 守护与独立测试 Agent 验收控制变更风险。
