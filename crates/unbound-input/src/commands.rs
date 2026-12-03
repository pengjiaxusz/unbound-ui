//! 命令目录（[`CommandRegistry`]）、运行时快捷键上下文栈（[`ShortcutContextStack`]）、
//! 增量键绑定覆盖表（[`KeymapOverrides`]）与分级冲突检测。
//!
//! 本模块与 `unbound_app::KeyScope`（负责 UI 节点 ID 哈希）严格正交：
//! [`ShortcutContextStack`] 仅表达当前焦点与命中冒泡链路（例如
//! `Window -> Pane -> TextInput`），用于决定命令归属与由内向外冒泡优先级。

#![forbid(unsafe_op_in_unsafe_fn)]

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::shortcut::{
    InputChord, InputKey, InputSequence, MouseButton, ShortcutBinding, ShortcutEngine, TriggerPhase,
};
use crate::shortcut_display::ShortcutDisplaySpec;

/// 稳定语义命令标识（例如 `"unbound.text_input.copy"`）。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CommandId(pub String);

impl CommandId {
    /// 创建语义命令标识。
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// 返回底层字符串切片。
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for CommandId {
    fn from(id: &str) -> Self {
        Self(id.to_owned())
    }
}

impl From<String> for CommandId {
    fn from(id: String) -> Self {
        Self(id)
    }
}

impl fmt::Display for CommandId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// 内置标准组件命令 ID 常量集。
pub mod builtin_commands {
    pub const TEXT_COPY: &str = "unbound.text_input.copy";
    pub const TEXT_CUT: &str = "unbound.text_input.cut";
    pub const TEXT_PASTE: &str = "unbound.text_input.paste";
    pub const TEXT_SELECT_ALL: &str = "unbound.text_input.select_all";
    pub const TEXT_UNDO: &str = "unbound.text_input.undo";
    pub const TEXT_REDO: &str = "unbound.text_input.redo";
    pub const TEXT_SUBMIT: &str = "unbound.text_input.submit";

    pub const NAV_UP: &str = "unbound.nav.up";
    pub const NAV_DOWN: &str = "unbound.nav.down";
    pub const NAV_LEFT: &str = "unbound.nav.left";
    pub const NAV_RIGHT: &str = "unbound.nav.right";
    pub const NAV_HOME: &str = "unbound.nav.home";
    pub const NAV_END: &str = "unbound.nav.end";
    pub const NAV_PAGE_UP: &str = "unbound.nav.page_up";
    pub const NAV_PAGE_DOWN: &str = "unbound.nav.page_down";
    pub const NAV_CONFIRM: &str = "unbound.nav.confirm";
    pub const NAV_CANCEL: &str = "unbound.nav.cancel";

    pub const TAB_CLOSE: &str = "unbound.tab_view.close";
    pub const TAB_DUPLICATE: &str = "unbound.tab_view.duplicate";
    pub const TAB_REOPEN_CLOSED: &str = "unbound.tab_view.reopen_closed";
    pub const TAB_TOGGLE_VERTICAL: &str = "unbound.tab_view.toggle_vertical";
    pub const TAB_SEARCH: &str = "unbound.tab_view.search";
    pub const TAB_NEXT: &str = "unbound.tab_view.next";
    pub const TAB_PREV: &str = "unbound.tab_view.prev";

    pub const TREE_EXPAND: &str = "unbound.tree_view.expand";
    pub const TREE_COLLAPSE: &str = "unbound.tree_view.collapse";

    pub const PALETTE_TOGGLE: &str = "unbound.command_palette.toggle";
    pub const SHORTCUT_MANAGER_TOGGLE: &str = "unbound.shortcut_manager.toggle";
}

/// 命令注册来源。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CommandSource {
    /// 框架内置交互组件注册的标准命令。
    #[default]
    Builtin,
    /// 宿主应用注册的业务命令。
    Host,
}

/// 命令的默认绑定描述。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefaultBinding {
    /// 默认和弦序列。
    pub sequence: InputSequence,
    /// 默认触发时机。
    pub phase: TriggerPhase,
}

impl DefaultBinding {
    /// 创建单步默认按下绑定。
    #[must_use]
    pub fn press(chord: InputChord) -> Self {
        Self {
            sequence: InputSequence::single(chord),
            phase: TriggerPhase::Press,
        }
    }

    /// 创建指定序列与触发时机的默认绑定。
    #[must_use]
    pub fn new(sequence: impl Into<InputSequence>, phase: TriggerPhase) -> Self {
        Self {
            sequence: sequence.into(),
            phase,
        }
    }
}

/// 注册到命令目录中的单条命令元数据（不含业务逻辑闭包）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandMeta {
    /// 稳定语义命令 ID。
    pub id: CommandId,
    /// 显示标题（英文）。
    pub title: String,
    /// 所属分组（英文）。
    pub group: String,
    /// 搜索关键词。
    pub keywords: Vec<String>,
    /// 默认快捷键上下文；`None` 表示全局。
    pub context: Option<String>,
    /// 出厂默认绑定（可为空，表示默认未绑定）。
    pub default_binding: Option<DefaultBinding>,
    /// 命令来源（内置或宿主）。
    pub source: CommandSource,
}

impl CommandMeta {
    /// 创建宿主命令元数据。
    #[must_use]
    pub fn new(
        id: impl Into<CommandId>,
        title: impl Into<String>,
        group: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            group: group.into(),
            keywords: Vec::new(),
            context: None,
            default_binding: None,
            source: CommandSource::Host,
        }
    }

    /// 标记为内置命令。
    #[must_use]
    pub const fn with_source(mut self, source: CommandSource) -> Self {
        self.source = source;
        self
    }

    /// 设置快捷键上下文。
    #[must_use]
    pub fn with_context(mut self, context: impl Into<String>) -> Self {
        self.context = Some(context.into());
        self
    }

    /// 设置搜索关键词。
    #[must_use]
    pub fn with_keywords(mut self, keywords: &[&str]) -> Self {
        self.keywords = keywords.iter().map(|s| (*s).to_owned()).collect();
        self
    }

    /// 设置默认绑定。
    #[must_use]
    pub fn with_default_binding(mut self, binding: DefaultBinding) -> Self {
        self.default_binding = Some(binding);
        self
    }
}

/// 合并默认目录与增量覆盖后的当前生效绑定。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectiveBinding {
    /// 命令 ID。
    pub command_id: CommandId,
    /// 命令标题。
    pub title: String,
    /// 命令分组。
    pub group: String,
    /// 当前生效的和弦序列（`None` 表示已被解绑）。
    pub sequence: Option<InputSequence>,
    /// 当前生效的触发时机。
    pub phase: TriggerPhase,
    /// 当前生效的上下文。
    pub context: Option<String>,
    /// 是否被用户增量覆盖。
    pub overridden: bool,
    /// 命令来源。
    pub source: CommandSource,
}

/// 中心化命令目录：维护所有可快捷键触发命令的元数据与默认绑定真相源。
#[derive(Clone, Debug, Default)]
pub struct CommandRegistry {
    commands: Vec<CommandMeta>,
}

impl CommandRegistry {
    /// 创建空命令目录。
    #[must_use]
    pub fn new() -> Self {
        Self {
            commands: Vec::new(),
        }
    }

    /// 创建并预注册框架内置交互组件标准命令的目录。
    #[must_use]
    pub fn with_builtin_defaults() -> Self {
        let mut reg = Self::new();
        reg.register_builtin_defaults();
        reg
    }

    /// 注册或更新一条命令元数据（同 `CommandId` 覆盖更新）。
    pub fn register(&mut self, meta: CommandMeta) {
        if let Some(existing) = self.commands.iter_mut().find(|c| c.id == meta.id) {
            *existing = meta;
        } else {
            self.commands.push(meta);
        }
    }

    /// 批量注册内置组件默认命令。
    pub fn register_builtin_defaults(&mut self) {
        let builtins = [
            CommandMeta::new(builtin_commands::TEXT_COPY, "Copy", "Editing")
                .with_source(CommandSource::Builtin)
                .with_context("TextInput")
                .with_keywords(&["copy", "clipboard"])
                .with_default_binding(DefaultBinding::press(
                    InputChord::character('c').with_ctrl(),
                )),
            CommandMeta::new(builtin_commands::TEXT_CUT, "Cut", "Editing")
                .with_source(CommandSource::Builtin)
                .with_context("TextInput")
                .with_keywords(&["cut", "clipboard"])
                .with_default_binding(DefaultBinding::press(
                    InputChord::character('x').with_ctrl(),
                )),
            CommandMeta::new(builtin_commands::TEXT_PASTE, "Paste", "Editing")
                .with_source(CommandSource::Builtin)
                .with_context("TextInput")
                .with_keywords(&["paste", "clipboard"])
                .with_default_binding(DefaultBinding::press(
                    InputChord::character('v').with_ctrl(),
                )),
            CommandMeta::new(builtin_commands::TEXT_SELECT_ALL, "Select All", "Editing")
                .with_source(CommandSource::Builtin)
                .with_context("TextInput")
                .with_keywords(&["select", "all"])
                .with_default_binding(DefaultBinding::press(
                    InputChord::character('a').with_ctrl(),
                )),
            CommandMeta::new(builtin_commands::TEXT_UNDO, "Undo", "Editing")
                .with_source(CommandSource::Builtin)
                .with_context("TextInput")
                .with_keywords(&["undo", "history"])
                .with_default_binding(DefaultBinding::press(
                    InputChord::character('z').with_ctrl(),
                )),
            CommandMeta::new(builtin_commands::TEXT_REDO, "Redo", "Editing")
                .with_source(CommandSource::Builtin)
                .with_context("TextInput")
                .with_keywords(&["redo", "history"])
                .with_default_binding(DefaultBinding::press(
                    InputChord::character('y').with_ctrl(),
                )),
            CommandMeta::new(builtin_commands::TEXT_SUBMIT, "Submit Input", "Editing")
                .with_source(CommandSource::Builtin)
                .with_context("TextInput")
                .with_keywords(&["enter", "submit", "confirm"])
                .with_default_binding(DefaultBinding::press(InputChord::named("Enter"))),
            CommandMeta::new(builtin_commands::NAV_UP, "Move Up", "Navigation")
                .with_source(CommandSource::Builtin)
                .with_context("List")
                .with_default_binding(DefaultBinding::new(
                    InputChord::named("ArrowUp"),
                    TriggerPhase::PressRepeat,
                )),
            CommandMeta::new(builtin_commands::NAV_DOWN, "Move Down", "Navigation")
                .with_source(CommandSource::Builtin)
                .with_context("List")
                .with_default_binding(DefaultBinding::new(
                    InputChord::named("ArrowDown"),
                    TriggerPhase::PressRepeat,
                )),
            CommandMeta::new(
                builtin_commands::NAV_CONFIRM,
                "Confirm Selection",
                "Navigation",
            )
            .with_source(CommandSource::Builtin)
            .with_context("List")
            .with_default_binding(DefaultBinding::press(InputChord::named("Enter"))),
            CommandMeta::new(builtin_commands::NAV_CANCEL, "Cancel / Close", "Navigation")
                .with_source(CommandSource::Builtin)
                .with_context("Modal")
                .with_default_binding(DefaultBinding::press(InputChord::named("Escape"))),
            CommandMeta::new(builtin_commands::TAB_CLOSE, "Close Tab", "Tabs")
                .with_source(CommandSource::Builtin)
                .with_context("TabView")
                .with_default_binding(DefaultBinding::press(
                    InputChord::character('w').with_ctrl(),
                )),
            CommandMeta::new(builtin_commands::TAB_DUPLICATE, "Duplicate Tab", "Tabs")
                .with_source(CommandSource::Builtin)
                .with_context("TabView")
                .with_default_binding(DefaultBinding::press(
                    InputChord::character('k').with_ctrl().with_shift(),
                )),
            CommandMeta::new(
                builtin_commands::TAB_REOPEN_CLOSED,
                "Reopen Closed Tab",
                "Tabs",
            )
            .with_source(CommandSource::Builtin)
            .with_context("TabView")
            .with_default_binding(DefaultBinding::press(
                InputChord::character('t').with_ctrl().with_shift(),
            )),
            CommandMeta::new(
                builtin_commands::TAB_TOGGLE_VERTICAL,
                "Toggle Vertical Tabs",
                "Tabs",
            )
            .with_source(CommandSource::Builtin)
            .with_context("TabView")
            .with_default_binding(DefaultBinding::press(
                InputChord::character(',').with_ctrl().with_shift(),
            )),
            CommandMeta::new(builtin_commands::TAB_SEARCH, "Search Tabs", "Tabs")
                .with_source(CommandSource::Builtin)
                .with_context("TabView")
                .with_keywords(&["search", "tabs", "switch", "find", "workspaces"])
                .with_default_binding(DefaultBinding::press(
                    InputChord::character('a').with_ctrl().with_shift(),
                )),
            CommandMeta::new(builtin_commands::TAB_NEXT, "Next Tab", "Tabs")
                .with_source(CommandSource::Builtin)
                .with_context("TabView")
                .with_default_binding(DefaultBinding::press(InputChord::named("Tab").with_ctrl())),
            CommandMeta::new(builtin_commands::TAB_PREV, "Previous Tab", "Tabs")
                .with_source(CommandSource::Builtin)
                .with_context("TabView")
                .with_default_binding(DefaultBinding::press(
                    InputChord::named("Tab").with_ctrl().with_shift(),
                )),
            CommandMeta::new(builtin_commands::TREE_EXPAND, "Expand Node", "Tree")
                .with_source(CommandSource::Builtin)
                .with_context("TreeView")
                .with_default_binding(DefaultBinding::press(InputChord::named("ArrowRight"))),
            CommandMeta::new(builtin_commands::TREE_COLLAPSE, "Collapse Node", "Tree")
                .with_source(CommandSource::Builtin)
                .with_context("TreeView")
                .with_default_binding(DefaultBinding::press(InputChord::named("ArrowLeft"))),
            CommandMeta::new(
                builtin_commands::PALETTE_TOGGLE,
                "Toggle Command Palette",
                "Application",
            )
            .with_source(CommandSource::Builtin)
            .with_keywords(&["palette", "commands", "search"])
            .with_default_binding(DefaultBinding::press(
                InputChord::character('p').with_ctrl().with_shift(),
            )),
            CommandMeta::new(
                builtin_commands::SHORTCUT_MANAGER_TOGGLE,
                "Open Shortcut Manager",
                "Application",
            )
            .with_source(CommandSource::Builtin)
            .with_keywords(&["shortcuts", "keybindings", "hotkeys"])
            .with_default_binding(DefaultBinding::new(
                [
                    InputChord::character('k').with_ctrl(),
                    InputChord::character('s').with_ctrl(),
                ],
                TriggerPhase::Press,
            )),
        ];
        for meta in builtins {
            self.register(meta);
        }
    }

    /// 按命令 ID 查找元数据。
    #[must_use]
    pub fn get(&self, id: &CommandId) -> Option<&CommandMeta> {
        self.commands.iter().find(|c| &c.id == id)
    }

    /// 返回全部已注册命令切片。
    #[must_use]
    pub fn all(&self) -> &[CommandMeta] {
        &self.commands
    }

    /// 结合增量覆盖表计算所有命令的当前生效绑定列表。
    #[must_use]
    pub fn resolve_effective_bindings(&self, overrides: &KeymapOverrides) -> Vec<EffectiveBinding> {
        self.commands
            .iter()
            .map(|meta| {
                if let Some(entry) = overrides.get(&meta.id) {
                    match &entry.kind {
                        KeymapOverrideKind::Unbind => EffectiveBinding {
                            command_id: meta.id.clone(),
                            title: meta.title.clone(),
                            group: meta.group.clone(),
                            sequence: None,
                            phase: meta
                                .default_binding
                                .as_ref()
                                .map_or(TriggerPhase::Press, |d| d.phase),
                            context: meta.context.clone(),
                            overridden: true,
                            source: meta.source,
                        },
                        KeymapOverrideKind::Bind {
                            sequence,
                            phase,
                            context,
                        } => EffectiveBinding {
                            command_id: meta.id.clone(),
                            title: meta.title.clone(),
                            group: meta.group.clone(),
                            sequence: Some(sequence.clone()),
                            phase: *phase,
                            context: context.clone().or_else(|| meta.context.clone()),
                            overridden: true,
                            source: meta.source,
                        },
                    }
                } else {
                    EffectiveBinding {
                        command_id: meta.id.clone(),
                        title: meta.title.clone(),
                        group: meta.group.clone(),
                        sequence: meta.default_binding.as_ref().map(|d| d.sequence.clone()),
                        phase: meta
                            .default_binding
                            .as_ref()
                            .map_or(TriggerPhase::Press, |d| d.phase),
                        context: meta.context.clone(),
                        overridden: false,
                        source: meta.source,
                    }
                }
            })
            .collect()
    }

    /// 从命令目录与增量覆盖表构建运行时 [`ShortcutEngine<CommandId>`]。
    #[must_use]
    pub fn build_engine(&self, overrides: &KeymapOverrides) -> ShortcutEngine<CommandId> {
        let mut engine = ShortcutEngine::new();
        for eff in self.resolve_effective_bindings(overrides) {
            if let Some(seq) = eff.sequence {
                engine.bind(ShortcutBinding {
                    sequence: seq,
                    phase: eff.phase,
                    context: eff.context,
                    action: eff.command_id,
                });
            }
        }
        engine
    }

    /// 查找指定命令的当前生效绑定详情（已合并默认绑定与增量覆盖）。
    #[must_use]
    pub fn effective_binding_for(
        &self,
        id: &CommandId,
        overrides: &KeymapOverrides,
    ) -> Option<EffectiveBinding> {
        self.resolve_effective_bindings(overrides)
            .into_iter()
            .find(|b| &b.command_id == id)
    }

    /// 查找指定命令当前的格式化快捷键字符串（供 `CommandPalette` / `ShortcutBar` 消费）。
    #[must_use]
    pub fn shortcut_label_for(
        &self,
        id: &CommandId,
        overrides: &KeymapOverrides,
    ) -> Option<String> {
        self.effective_binding_for(id, overrides)
            .and_then(|b| b.sequence.map(|s| s.display_label()))
    }

    /// 查找指定命令当前的统一快捷键展示规格 IR（若未注册或已解绑则返回 `None`）。
    #[must_use]
    pub fn display_spec_for(
        &self,
        id: &CommandId,
        overrides: &KeymapOverrides,
    ) -> Option<ShortcutDisplaySpec> {
        self.effective_binding_for(id, overrides)
            .as_ref()
            .and_then(ShortcutDisplaySpec::from_effective_binding)
    }
}

/// 增量键绑定覆盖项类型。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeymapOverrideKind {
    /// 覆盖为新的和弦序列、触发时机或上下文。
    Bind {
        sequence: InputSequence,
        phase: TriggerPhase,
        context: Option<String>,
    },
    /// 显式解绑该命令。
    Unbind,
}

/// 单条增量键绑定覆盖记录。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeymapOverrideEntry {
    pub command_id: CommandId,
    pub kind: KeymapOverrideKind,
}

/// 纯增量可序列化键绑定覆盖表（仅记录相对默认命令目录的变更）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeymapOverrides {
    pub entries: Vec<KeymapOverrideEntry>,
}

impl KeymapOverrides {
    /// 创建空覆盖表。
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// 查找某条命令的覆盖记录。
    #[must_use]
    pub fn get(&self, id: &CommandId) -> Option<&KeymapOverrideEntry> {
        self.entries.iter().find(|e| &e.command_id == id)
    }

    /// 是否存在覆盖记录。
    #[must_use]
    pub fn is_overridden(&self, id: &CommandId) -> bool {
        self.get(id).is_some()
    }

    /// 设置或更新某条命令的键绑定覆盖。
    pub fn set_binding(
        &mut self,
        command_id: CommandId,
        sequence: impl Into<InputSequence>,
        phase: TriggerPhase,
        context: Option<String>,
    ) {
        let kind = KeymapOverrideKind::Bind {
            sequence: sequence.into(),
            phase,
            context,
        };
        if let Some(entry) = self.entries.iter_mut().find(|e| e.command_id == command_id) {
            entry.kind = kind;
        } else {
            self.entries.push(KeymapOverrideEntry { command_id, kind });
        }
    }

    /// 解绑某条命令。
    pub fn unbind(&mut self, command_id: CommandId) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.command_id == command_id) {
            entry.kind = KeymapOverrideKind::Unbind;
        } else {
            self.entries.push(KeymapOverrideEntry {
                command_id,
                kind: KeymapOverrideKind::Unbind,
            });
        }
    }

    /// 恢复单条命令至默认绑定。
    pub fn reset_command(&mut self, command_id: &CommandId) {
        self.entries.retain(|e| &e.command_id != command_id);
    }

    /// 清空全部增量覆盖（全局恢复默认）。
    pub fn reset_all(&mut self) {
        self.entries.clear();
    }
}

/// 快捷键上下文栈单层帧。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutContextFrame {
    /// 语义上下文名称（如 `"Window"`、`"Pane"`、`"TextInput"`）。
    pub context: String,
    /// 该层对应的目标组件实例节点 ID（用于多实例精准路由）。
    pub target_node: Option<u64>,
}

/// 运行时快捷键上下文栈（由外向内存储，求值时由内向外冒泡）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShortcutContextStack {
    frames: Vec<ShortcutContextFrame>,
}

impl ShortcutContextStack {
    /// 创建空上下文栈。
    #[must_use]
    pub fn new() -> Self {
        Self { frames: Vec::new() }
    }

    /// 压入一层上下文与可选目标组件节点 ID。
    pub fn push(&mut self, context: impl Into<String>, target_node: Option<u64>) {
        self.frames.push(ShortcutContextFrame {
            context: context.into(),
            target_node,
        });
    }

    /// 弹出最内层上下文。
    pub fn pop(&mut self) -> Option<ShortcutContextFrame> {
        self.frames.pop()
    }

    /// 清空上下文栈。
    pub fn clear(&mut self) {
        self.frames.clear();
    }

    /// 返回当前上下文帧切片（由外到内）。
    #[must_use]
    pub fn frames(&self) -> &[ShortcutContextFrame] {
        &self.frames
    }

    /// 提取上下文名称切片供 [`ShortcutEngine::process`] 使用。
    #[must_use]
    pub fn context_names(&self) -> Vec<&str> {
        self.frames.iter().map(|f| f.context.as_str()).collect()
    }

    /// 当前焦点是否处于文本编辑上下文（用于裸字符隔离护栏）。
    #[must_use]
    pub fn is_text_input_active(&self) -> bool {
        self.frames.iter().rev().any(|f| {
            matches!(
                f.context.as_str(),
                "TextInput" | "TextArea" | "CodeEditor" | "RichEditBox"
            )
        })
    }

    /// 根据命中的上下文名称由内向外解析目标组件实例 ID。
    #[must_use]
    pub fn resolve_target_for_context(&self, matched_ctx: Option<&str>) -> Option<u64> {
        match matched_ctx {
            Some(ctx) => self
                .frames
                .iter()
                .rev()
                .find(|f| f.context == ctx)
                .and_then(|f| f.target_node),
            None => self.frames.iter().rev().find_map(|f| f.target_node),
        }
    }
}

/// 分级冲突严重程度。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ConflictSeverity {
    /// 硬冲突：同（或冒泡重叠）上下文下序列相同且触发时机互斥（如 `Press` vs `Press`）。
    Hard,
    /// 可共存提示：互补触发时机共存（如 `Click` + `Hold`），或存在序列前缀关系（存在延时/竞争）。
    CoexistHint,
}

/// 单条冲突检测结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutConflict {
    /// 发生冲突或共存的既有命令 ID。
    pub other_command_id: CommandId,
    /// 既有命令标题。
    pub other_title: String,
    /// 冲突分级。
    pub severity: ConflictSeverity,
    /// 冲突原因摘要（英文）。
    pub reason: String,
}

/// 两个上下文是否存在冒泡重叠关系（任一为全局 `None`，或两者相等）。
#[must_use]
pub fn contexts_overlap(a: Option<&str>, b: Option<&str>) -> bool {
    match (a, b) {
        (None, _) | (_, None) => true,
        (Some(ca), Some(cb)) => ca == cb,
    }
}

/// 检测候选绑定与现有生效绑定集合之间的分级冲突。
#[must_use]
pub fn detect_conflicts(
    candidate_id: &CommandId,
    candidate_seq: &InputSequence,
    candidate_phase: TriggerPhase,
    candidate_ctx: Option<&str>,
    existing: &[EffectiveBinding],
) -> Vec<ShortcutConflict> {
    let mut conflicts = Vec::new();
    if candidate_seq.is_empty() {
        return conflicts;
    }

    for other in existing {
        if &other.command_id == candidate_id {
            continue;
        }
        let Some(other_seq) = &other.sequence else {
            continue;
        };
        if !contexts_overlap(candidate_ctx, other.context.as_deref()) {
            continue;
        }

        if candidate_seq == other_seq {
            if candidate_phase.conflicts_mutually_with(other.phase) {
                conflicts.push(ShortcutConflict {
                    other_command_id: other.command_id.clone(),
                    other_title: other.title.clone(),
                    severity: ConflictSeverity::Hard,
                    reason: format!(
                        "Mutually exclusive phase {} conflicts with {}",
                        candidate_phase.label(),
                        other.phase.label()
                    ),
                });
            } else {
                conflicts.push(ShortcutConflict {
                    other_command_id: other.command_id.clone(),
                    other_title: other.title.clone(),
                    severity: ConflictSeverity::CoexistHint,
                    reason: format!(
                        "Coexists with {} phase on the same chord",
                        other.phase.label()
                    ),
                });
            }
        } else if is_strict_prefix(candidate_seq, other_seq)
            || is_strict_prefix(other_seq, candidate_seq)
        {
            conflicts.push(ShortcutConflict {
                other_command_id: other.command_id.clone(),
                other_title: other.title.clone(),
                severity: ConflictSeverity::CoexistHint,
                reason: "Shares sequence prefix; triggers with sequence window".to_owned(),
            });
        }
    }

    conflicts
}

fn is_strict_prefix(prefix: &InputSequence, full: &InputSequence) -> bool {
    prefix.len() < full.len() && full.steps()[..prefix.len()] == prefix.steps()[..]
}

/// 安全护栏：禁止在全局上下文绑定无修饰键的鼠标左键按下/单击/连发，防止锁死界面。
#[must_use]
pub fn is_forbidden_global_left_click(
    sequence: &InputSequence,
    phase: TriggerPhase,
    context: Option<&str>,
) -> bool {
    if context.is_some() {
        return false;
    }
    let Some(first) = sequence.first() else {
        return false;
    };
    sequence.len() == 1
        && first.key == InputKey::Mouse(MouseButton::Left)
        && first.has_no_modifiers()
        && matches!(
            phase,
            TriggerPhase::Press | TriggerPhase::Click | TriggerPhase::PressRepeat
        )
}

/// 安全护栏：判断当前输入和弦在文本编辑上下文中是否应隔离放行给文本输入。
#[must_use]
pub fn should_isolate_for_text_input(
    chord: InputChord,
    ime_preedit_active: bool,
    context_stack: &ShortcutContextStack,
) -> bool {
    if ime_preedit_active {
        return true;
    }
    if context_stack.is_text_input_active() {
        if let InputKey::Char(_) = chord.key {
            return chord.is_plain_or_shift_only();
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_registry_and_overrides_round_trip() {
        let registry = CommandRegistry::with_builtin_defaults();
        let mut overrides = KeymapOverrides::new();
        let copy_id = CommandId::new(builtin_commands::TEXT_COPY);

        let new_seq = InputSequence::from([
            InputChord::character('k').with_ctrl(),
            InputChord::character('c').with_ctrl(),
        ]);
        overrides.set_binding(copy_id.clone(), new_seq.clone(), TriggerPhase::Press, None);

        let bytes = postcard::to_allocvec(&overrides).expect("serialize overrides");
        let decoded: KeymapOverrides = postcard::from_bytes(&bytes).expect("deserialize overrides");
        assert_eq!(decoded, overrides);

        let label = registry.shortcut_label_for(&copy_id, &decoded);
        assert_eq!(label.as_deref(), Some("Ctrl+K, Ctrl+C"));

        overrides.reset_command(&copy_id);
        assert_eq!(
            registry.shortcut_label_for(&copy_id, &overrides).as_deref(),
            Some("Ctrl+C")
        );
    }

    #[test]
    fn graded_conflict_detection_distinguishes_hard_and_coexist() {
        let registry = CommandRegistry::with_builtin_defaults();
        let overrides = KeymapOverrides::new();
        let existing = registry.resolve_effective_bindings(&overrides);

        // 1. 与全局 Toggle Command Palette 同键同阶段 -> Hard 冲突
        let hard = detect_conflicts(
            &CommandId::new("host.custom"),
            &InputSequence::single(InputChord::character('p').with_ctrl().with_shift()),
            TriggerPhase::Press,
            None,
            &existing,
        );
        assert_eq!(hard.len(), 1);
        assert_eq!(hard[0].severity, ConflictSeverity::Hard);

        // 2. 与 Ctrl+K, Ctrl+S 共享前缀 Ctrl+K -> CoexistHint
        let prefix_hint = detect_conflicts(
            &CommandId::new("host.prefix"),
            &InputSequence::single(InputChord::character('k').with_ctrl()),
            TriggerPhase::Press,
            None,
            &existing,
        );
        assert_eq!(prefix_hint.len(), 1);
        assert_eq!(prefix_hint[0].severity, ConflictSeverity::CoexistHint);
    }

    #[test]
    fn context_stack_routes_to_focused_instance_and_protects_text_and_left_click() {
        let mut stack = ShortcutContextStack::new();
        stack.push("Window", Some(1));
        stack.push("Pane", Some(10));
        stack.push("TextInput", Some(42));

        assert_eq!(
            stack.resolve_target_for_context(Some("TextInput")),
            Some(42)
        );
        assert_eq!(stack.resolve_target_for_context(Some("Pane")), Some(10));
        assert_eq!(stack.resolve_target_for_context(None), Some(42));

        assert!(should_isolate_for_text_input(
            InputChord::character('a'),
            false,
            &stack
        ));
        assert!(should_isolate_for_text_input(
            InputChord::character('A').with_shift(),
            false,
            &stack
        ));
        assert!(!should_isolate_for_text_input(
            InputChord::character('c').with_ctrl(),
            false,
            &stack
        ));
        assert!(should_isolate_for_text_input(
            InputChord::character('c').with_ctrl(),
            true,
            &stack
        ));

        assert!(is_forbidden_global_left_click(
            &InputSequence::single(InputChord::mouse(MouseButton::Left)),
            TriggerPhase::Click,
            None
        ));
        assert!(!is_forbidden_global_left_click(
            &InputSequence::single(InputChord::mouse(MouseButton::Left).with_ctrl()),
            TriggerPhase::Click,
            None
        ));
        assert!(!is_forbidden_global_left_click(
            &InputSequence::single(InputChord::mouse(MouseButton::Left)),
            TriggerPhase::Click,
            Some("Canvas")
        ));
    }

    #[test]
    fn tab_search_command_is_registered_with_ctrl_shift_a() {
        let registry = CommandRegistry::with_builtin_defaults();
        let overrides = KeymapOverrides::new();
        let id = CommandId::new(builtin_commands::TAB_SEARCH);
        let meta = registry.get(&id).expect("TAB_SEARCH must be registered");
        assert_eq!(meta.title, "Search Tabs");
        assert_eq!(
            registry.shortcut_label_for(&id, &overrides).as_deref(),
            Some("Ctrl+Shift+A")
        );
    }
}
