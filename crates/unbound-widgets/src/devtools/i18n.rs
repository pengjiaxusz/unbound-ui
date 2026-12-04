//! lang-allow: built-in DevTools i18n strings
//! DevTools 面板内置双语（`en-US` / `zh-CN`）本地化文案表。
//!
//! 由于 `unbound-widgets` 不反向依赖 `unbound-app`，本模块以零分配静态常量表提供
//! 工具栏、搜索框、页签、属性分组、覆写开关、性能渲染叠层、事件过滤、复制反馈及
//! 右键菜单的完整双语文案，由运行时将 `AppContext::locale()` 同步至 `DevToolsState::locale`
//! 实现热切换。

/// DevTools 面板界面语言。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum DevToolsLocale {
    /// 英文（美国，默认）。
    #[default]
    EnUs,
    /// 简体中文（中国大陆）。
    ZhCn,
}

impl DevToolsLocale {
    /// 从 BCP-47 语言标签（如 `"zh-CN"`、`"zh_CN"`、`"zh-Hans"`、`"en-US"`）解析面板语言。
    #[must_use]
    pub fn from_locale_tag(tag: &str) -> Self {
        let lower = tag.trim().to_ascii_lowercase();
        if lower == "zh" || lower.starts_with("zh-") || lower.starts_with("zh_") {
            Self::ZhCn
        } else {
            Self::EnUs
        }
    }

    /// 返回对应的标准 BCP-47 语言标签。
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::EnUs => "en-US",
            Self::ZhCn => "zh-CN",
        }
    }
}

/// DevTools 面板全量静态本地化文案表。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct DevToolsStrings {
    /// 工具栏：元素拾取按钮。
    pub pick: &'static str,
    /// 工具栏：右侧停靠标签。
    pub dock_right: &'static str,
    /// 工具栏：底部停靠标签。
    pub dock_bottom: &'static str,
    /// 工具栏：左侧停靠标签。
    pub dock_left: &'static str,
    /// 工具栏：独立窗口标签。
    pub dock_undocked: &'static str,
    /// 停靠菜单：独立窗口模式选项。
    pub dock_menu_undock: &'static str,
    /// 停靠菜单：停靠至左侧选项。
    pub dock_menu_left: &'static str,
    /// 停靠菜单：停靠至底部选项。
    pub dock_menu_bottom: &'static str,
    /// 停靠菜单：停靠至右侧选项。
    pub dock_menu_right: &'static str,
    /// 多窗口目标选择器默认标题。
    pub target_window: &'static str,
    /// 多窗口目标列表：当前活跃窗口标记。
    pub target_active_tag: &'static str,
    /// 多窗口目标列表：幽灵窗口标记。
    pub target_ghost_tag: &'static str,
    /// 工具栏：盒模型高亮开关。
    pub box_model: &'static str,
    /// 工具栏：几何体检开关。
    pub health: &'static str,
    /// 工具栏：关闭面板按钮。
    pub close: &'static str,
    /// 搜索框占位文本。
    pub search_placeholder: &'static str,
    /// 页签：样式与布局。
    pub tab_styles: &'static str,
    /// 页签：无障碍。
    pub tab_a11y: &'static str,
    /// 页签：事件与体检。
    pub tab_events: &'static str,
    /// 页签：性能。
    pub tab_perf: &'static str,
    /// 未选中节点提示。
    pub select_node_hint: &'static str,
    /// 无源码位置占位。
    pub no_source_location: &'static str,
    /// 复制按钮。
    pub copy: &'static str,
    /// 已复制反馈。
    pub copied: &'static str,
    /// 诊断摘要复制按钮。
    pub summary: &'static str,
    /// Styles 页签：样式过滤输入框占位文案。
    pub style_filter_placeholder: &'static str,
    /// Styles 页签：强制伪状态面板切换按钮。
    pub force_state_btn: &'static str,
    /// Styles 页签：强制伪状态面板标题。
    pub force_state_title: &'static str,
    /// Styles 页签：一键清除全部实时覆写按钮。
    pub clear_overrides: &'static str,
    /// Elements 树：节点实时隐藏覆写标记。
    pub hidden_badge: &'static str,
    /// Styles 页签：语义标识区块标题。
    pub identity_section: &'static str,
    /// Identity 字段：显示名称。
    pub display_name: &'static str,
    /// Identity 字段：语义 ID。
    pub semantic_id: &'static str,
    /// Identity 字段：i18n 键。
    pub i18n_key: &'static str,
    /// Identity 字段：树路径。
    pub tree_path: &'static str,
    /// A11y 页签：无节点提示。
    pub no_a11y_node: &'static str,
    /// A11y 页签：区块标题。
    pub a11y_section: &'static str,
    /// A11y 字段：角色。
    pub a11y_role: &'static str,
    /// A11y 字段：标签。
    pub a11y_label: &'static str,
    /// A11y 字段：当前值。
    pub a11y_value: &'static str,
    /// A11y 字段：描述。
    pub a11y_description: &'static str,
    /// A11y 字段：包围盒。
    pub a11y_bounds: &'static str,
    /// A11y 字段：状态列表。
    pub a11y_states: &'static str,
    /// A11y 字段：动作列表。
    pub a11y_actions: &'static str,
    /// A11y 字段：语义路径。
    pub a11y_semantic_path: &'static str,
    /// Events 页签：事件轨迹标题前缀。
    pub event_trace: &'static str,
    /// Events 页签：空事件提示。
    pub no_recent_events: &'static str,
    /// Events 页签：暂停录制按钮。
    pub events_pause: &'static str,
    /// Events 页签：恢复录制按钮。
    pub events_resume: &'static str,
    /// Events 页签：清空事件按钮。
    pub events_clear: &'static str,
    /// Events 过滤：全部。
    pub filter_all: &'static str,
    /// Events 过滤：指针。
    pub filter_pointer: &'static str,
    /// Events 过滤：键盘。
    pub filter_key: &'static str,
    /// Events 过滤：焦点。
    pub filter_focus: &'static str,
    /// Events 过滤：滚动。
    pub filter_scroll: &'static str,
    /// Events 过滤：动作。
    pub filter_action: &'static str,
    /// Events 展开详情：跳转选中目标节点按钮。
    pub inspect_target: &'static str,
    /// Events 展开详情：冒泡停止节点标签。
    pub stopped_at: &'static str,
    /// Events 页签：违规列表标题前缀。
    pub violations: &'static str,
    /// Events 页签：无违规提示。
    pub no_layout_violations: &'static str,
    /// Perf 页签：标题。
    pub perf_summary: &'static str,
    /// Perf 字段：帧率。
    pub perf_fps: &'static str,
    /// Perf 字段：帧耗时。
    pub perf_frame_time: &'static str,
    /// Perf 字段：P95 / 最大帧耗时。
    pub perf_p95_max: &'static str,
    /// Perf 字段：布局耗时。
    pub perf_layout_time: &'static str,
    /// Perf 字段：渲染耗时。
    pub perf_render_time: &'static str,
    /// Perf 字段：节点总数。
    pub perf_nodes: &'static str,
    /// Perf 字段：图元总数。
    pub perf_primitives: &'static str,
    /// Perf 字段：命中热区总数。
    pub perf_hit_regions: &'static str,
    /// Perf 字段：字形总数。
    pub perf_glyphs: &'static str,
    /// Perf 页签：实时帧耗时曲线标题。
    pub perf_frame_chart: &'static str,
    /// Perf 页签：渲染诊断叠层区块标题。
    pub rendering_overlays: &'static str,
    /// Rendering 叠层开关：布局边界线框。
    pub overlay_layout_bounds: &'static str,
    /// Rendering 叠层开关：命中热区线框。
    pub overlay_hit_regions: &'static str,
    /// Rendering 叠层开关：几何体检违规红框。
    pub overlay_health_violations: &'static str,
    /// 右键菜单：复制节点名称。
    pub menu_copy_label: &'static str,
    /// 右键菜单：复制节点键。
    pub menu_copy_key: &'static str,
    /// 右键菜单：复制语义 ID。
    pub menu_copy_semantic_id: &'static str,
    /// 右键菜单：复制树路径。
    pub menu_copy_tree_path: &'static str,
    /// 右键菜单：复制源码位置。
    pub menu_copy_source_loc: &'static str,
    /// 右键菜单：复制诊断摘要。
    pub menu_copy_summary: &'static str,
    /// 右键菜单：递归展开子树。
    pub menu_expand_recursively: &'static str,
    /// 右键菜单：折叠子节点。
    pub menu_collapse_children: &'static str,
    /// 右键菜单：滚动到视图中。
    pub menu_scroll_into_view: &'static str,
    /// 右键菜单：在画布中高亮定位。
    pub menu_reveal_in_canvas: &'static str,
    /// 右键菜单：隐藏元素。
    pub menu_hide_element: &'static str,
    /// 右键菜单：显示元素。
    pub menu_show_element: &'static str,
    /// 右键菜单：复制属性值。
    pub menu_copy_value: &'static str,
    /// 右键菜单：复制属性键值对。
    pub menu_copy_property: &'static str,
    /// 右键菜单：复制全部属性。
    pub menu_copy_all_properties: &'static str,
    /// 右键菜单：复制显示名称。
    pub menu_copy_display_name: &'static str,
    /// 右键菜单：选中父节点。
    pub menu_select_parent: &'static str,
    /// 右键菜单：切换盒模型高亮。
    pub menu_toggle_box_model: &'static str,
    /// 右键菜单：按标签过滤。
    pub menu_filter_by_tag: &'static str,
    /// 右键菜单：复制选中文本。
    pub menu_copy_selection: &'static str,
    /// 右键菜单：复制当前页签摘要。
    pub menu_copy_tab_summary: &'static str,
}

impl DevToolsStrings {
    /// 英文默认文案表。
    pub const EN_US: Self = Self {
        pick: "Pick",
        dock_right: "Right",
        dock_bottom: "Bottom",
        dock_left: "Left",
        dock_undocked: "Window",
        dock_menu_undock: "Undock into separate window",
        dock_menu_left: "Dock to left",
        dock_menu_bottom: "Dock to bottom",
        dock_menu_right: "Dock to right",
        target_window: "Target Window",
        target_active_tag: "active",
        target_ghost_tag: "ghost",
        box_model: "Box",
        health: "Health",
        close: "Close",
        search_placeholder: "Filter nodes...",
        tab_styles: "Styles",
        tab_a11y: "A11y",
        tab_events: "Events",
        tab_perf: "Perf",
        select_node_hint: "Select a node to inspect",
        no_source_location: "No source location",
        copy: "Copy",
        copied: "Copied",
        summary: "Summary",
        style_filter_placeholder: "Filter styles...",
        force_state_btn: ":hov",
        force_state_title: "Force element state",
        clear_overrides: "Reset",
        hidden_badge: "[hidden]",
        identity_section: "Identity",
        display_name: "Display Name",
        semantic_id: "Semantic ID",
        i18n_key: "i18n Key",
        tree_path: "Tree Path",
        no_a11y_node: "No accessibility node",
        a11y_section: "Accessibility Node",
        a11y_role: "Role",
        a11y_label: "Label",
        a11y_value: "Value",
        a11y_description: "Description",
        a11y_bounds: "Bounds",
        a11y_states: "States",
        a11y_actions: "Actions",
        a11y_semantic_path: "Semantic Path",
        event_trace: "Event Trace",
        no_recent_events: "No recent events",
        events_pause: "Pause",
        events_resume: "Resume",
        events_clear: "Clear",
        filter_all: "All",
        filter_pointer: "Pointer",
        filter_key: "Key",
        filter_focus: "Focus",
        filter_scroll: "Scroll",
        filter_action: "Action",
        inspect_target: "Inspect Target",
        stopped_at: "Stopped at",
        violations: "Violations",
        no_layout_violations: "No layout violations",
        perf_summary: "Frame Performance Summary",
        perf_fps: "FPS",
        perf_frame_time: "Frame Time",
        perf_p95_max: "P95 / Max",
        perf_layout_time: "Layout Time",
        perf_render_time: "Render Time",
        perf_nodes: "Nodes",
        perf_primitives: "Primitives",
        perf_hit_regions: "Hit Regions",
        perf_glyphs: "Glyphs",
        perf_frame_chart: "Frame Time History (120f)",
        rendering_overlays: "Rendering Overlays",
        overlay_layout_bounds: "Layout Bounds",
        overlay_hit_regions: "Hit Regions",
        overlay_health_violations: "Health Violations",
        menu_copy_label: "Copy Node Label",
        menu_copy_key: "Copy Node Key",
        menu_copy_semantic_id: "Copy Semantic ID",
        menu_copy_tree_path: "Copy Tree Path",
        menu_copy_source_loc: "Copy Source Location",
        menu_copy_summary: "Copy Diagnostic Summary",
        menu_expand_recursively: "Expand Recursively",
        menu_collapse_children: "Collapse Children",
        menu_scroll_into_view: "Scroll into View",
        menu_reveal_in_canvas: "Reveal in Canvas",
        menu_hide_element: "Hide element (H)",
        menu_show_element: "Show element (H)",
        menu_copy_value: "Copy Value",
        menu_copy_property: "Copy Property",
        menu_copy_all_properties: "Copy All Properties",
        menu_copy_display_name: "Copy Display Name",
        menu_select_parent: "Select Parent",
        menu_toggle_box_model: "Toggle Box Model",
        menu_filter_by_tag: "Filter by Tag",
        menu_copy_selection: "Copy Selection",
        menu_copy_tab_summary: "Copy Tab Summary",
    };

    /// 简体中文文案表。
    pub const ZH_CN: Self = Self {
        pick: "拾取",
        dock_right: "右侧",
        dock_bottom: "底部",
        dock_left: "左侧",
        dock_undocked: "独立窗",
        dock_menu_undock: "独立窗口打开",
        dock_menu_left: "停靠到左侧",
        dock_menu_bottom: "停靠到底部",
        dock_menu_right: "停靠到右侧",
        target_window: "目标窗口",
        target_active_tag: "活跃",
        target_ghost_tag: "幽灵",
        box_model: "盒模型",
        health: "体检",
        close: "关闭",
        search_placeholder: "过滤节点...",
        tab_styles: "样式",
        tab_a11y: "无障碍",
        tab_events: "事件",
        tab_perf: "性能",
        select_node_hint: "请选择要检查的节点",
        no_source_location: "无源码位置",
        copy: "复制",
        copied: "已复制",
        summary: "摘要",
        style_filter_placeholder: "过滤样式属性...",
        force_state_btn: ":hov",
        force_state_title: "强制元素伪状态",
        clear_overrides: "清除覆写",
        hidden_badge: "[已隐藏]",
        identity_section: "语义标识",
        display_name: "显示名称",
        semantic_id: "语义 ID",
        i18n_key: "i18n 键",
        tree_path: "树路径",
        no_a11y_node: "无无障碍语义节点",
        a11y_section: "无障碍节点",
        a11y_role: "角色",
        a11y_label: "标签",
        a11y_value: "值",
        a11y_description: "描述",
        a11y_bounds: "包围盒",
        a11y_states: "状态",
        a11y_actions: "动作",
        a11y_semantic_path: "语义路径",
        event_trace: "事件轨迹",
        no_recent_events: "暂无近期事件",
        events_pause: "暂停",
        events_resume: "继续",
        events_clear: "清空",
        filter_all: "全部",
        filter_pointer: "指针",
        filter_key: "键盘",
        filter_focus: "焦点",
        filter_scroll: "滚动",
        filter_action: "动作",
        inspect_target: "定位目标节点",
        stopped_at: "拦截于",
        violations: "布局违规",
        no_layout_violations: "无布局违规",
        perf_summary: "帧性能摘要",
        perf_fps: "帧率",
        perf_frame_time: "帧耗时",
        perf_p95_max: "P95 / 峰值",
        perf_layout_time: "布局耗时",
        perf_render_time: "渲染耗时",
        perf_nodes: "节点数",
        perf_primitives: "图元数",
        perf_hit_regions: "热区数",
        perf_glyphs: "字形数",
        perf_frame_chart: "实时帧耗时历史 (120帧)",
        rendering_overlays: "渲染诊断叠层",
        overlay_layout_bounds: "布局边界线框",
        overlay_hit_regions: "命中热区线框",
        overlay_health_violations: "几何体检红框",
        menu_copy_label: "复制节点名称",
        menu_copy_key: "复制节点键",
        menu_copy_semantic_id: "复制语义 ID",
        menu_copy_tree_path: "复制树路径",
        menu_copy_source_loc: "复制源码位置",
        menu_copy_summary: "复制诊断摘要",
        menu_expand_recursively: "递归展开子树",
        menu_collapse_children: "折叠子节点",
        menu_scroll_into_view: "滚动到视图中",
        menu_reveal_in_canvas: "在画布中高亮",
        menu_hide_element: "隐藏元素 (H)",
        menu_show_element: "显示元素 (H)",
        menu_copy_value: "复制值",
        menu_copy_property: "复制属性",
        menu_copy_all_properties: "复制全部属性",
        menu_copy_display_name: "复制显示名称",
        menu_select_parent: "选中父节点",
        menu_toggle_box_model: "切换盒模型高亮",
        menu_filter_by_tag: "按标签过滤",
        menu_copy_selection: "复制选中文本",
        menu_copy_tab_summary: "复制当前页签摘要",
    };

    /// 根据面板语言返回对应的静态本地化文案表引用。
    #[must_use]
    pub const fn for_locale(locale: DevToolsLocale) -> &'static Self {
        match locale {
            DevToolsLocale::EnUs => &Self::EN_US,
            DevToolsLocale::ZhCn => &Self::ZH_CN,
        }
    }
}
