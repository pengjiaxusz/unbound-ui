# WinUI 3 控件对齐、缺失与自有独有控件全量清单

> 本文档由 `just gen-inventory` 基于 `crates/unbound-widgets` 编译期元数据（`WidgetCatalogId` 与 `ControlRoadmap`）自动生成，请勿手工编辑。一致性由 `just gate-check` 自动校验。

所有命名均以官方/原项目规范名为主键，按四正交维度管理：**`ControlClass`（工程对齐层级） × `ControlOrigin`（具体出处项目） × `ControlStatus`（实现状态） × `ParityCoverage`（真机像素对照边界）**。

## 一、总览统计

| 维度 | `ControlClass` | 数量 | 说明 |
| --- | --- | --- | --- |
| **已实现 · WinUI 3 官方基准对齐控件** | `Baseline` | **71** | 已实现真实发射器并纳入 `WidgetCatalogId`，直接参与 1:1 像素差分（含 1 项内部原语） |
| **已实现 · 社区生态扩展控件** | `Community` | **22** | 对应 Windows Community Toolkit 与主流开源社区库扩展组件（含 `SettingsCard` / `SettingsExpander`） |
| **已实现 · Unbound 自有独有控件** | `Exclusive` | **45** | WinUI 3 无对应物，面向节点图、时间轴、代码/终端与数据工作台的自有组件 |
| **已实现小计（`WidgetCatalogId`）** | — | **138** | 全部受 `Stable Shape` 探针与 100% 展台发射器覆盖率门禁约束 |
| **未实现 · 生态规划路线图（`ControlRoadmap`）** | `Baseline` / `Community` | **90** | T1: 40 / T2: 38 / T3: 12，在 `apps/showcase` 以虚线占位呈现 |
| **生态总计** | — | **228** | 已实现 (138) + 规划中 (90) |

## 二、按真机对照覆盖边界（`ParityCoverage`）汇总

| `ParityCoverage` | 显示标签 | Baseline | Community | Exclusive | 合计 | 真机对照资格 | 说明 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `ReferenceBacked` | Reference-Backed | 70 | 20 | 0 | **90** | 纳入 1:1 真机差分 | 具备真实 WinUI 3 / 社区 8.x NuGet 真机参考宿主配方 |
| `NoUpstreamWinUi3Package` | No Upstream WinUI 3 Package | 0 | 2 | 0 | **2** | 不纳入 1:1 差分 | 停留在 UWP 7.x 或无原生 WinUI 3 对应包，严禁手写假人凑对照 |
| `InternalPrimitive` | Internal Primitive | 1 | 0 | 0 | **1** | 不纳入 1:1 差分 | 行级或内部合成原语，由上层完整控件承担真机对照 |
| `HostOrHardwareDependent` | Host or Hardware Dependent | 0 | 0 | 0 | **0** | 不纳入 1:1 差分 | 依赖外部进程、硬件流或顶层 OS 窗口宿主，无法静态离屏截图，走契约与结构单测 |
| `ExclusiveNative` | Exclusive Native | 0 | 0 | 45 | **45** | 不纳入 1:1 差分 | Unbound 自有独有控件，WinUI 3 无对应物，走 Fluent 规律巡检 |

## 三、按具体出处项目（`ControlOrigin`）汇总

| `ControlOrigin` | 显示名称 | `ControlClass` | 已实现 | 规划中 | 合计 | 参考来源 |
| --- | --- | --- | --- | --- | --- | --- |
| `WinUi3Official` | Microsoft WinUI 3 | `Baseline` | 71 | 40 | 111 | [Link](https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/) |
| `WindowsCommunityToolkit` | Windows Community Toolkit | `Community` | 22 | 38 | 60 | [Link](https://github.com/CommunityToolkit/Windows) |
| `DevWinUI` | DevWinUI | `Community` | 0 | 7 | 7 | [Link](https://github.com/ghost1372/DevWinUI) |
| `WinUITableView` | WinUI.TableView | `Community` | 0 | 1 | 1 | [Link](https://github.com/w-ahmad/WinUI.TableView) |
| `WinUIEx` | WinUIEx | `Community` | 0 | 2 | 2 | [Link](https://github.com/dotMorten/Winuiex) |
| `LiveCharts2` | LiveCharts2 | `Community` | 0 | 1 | 1 | [Link](https://livecharts.dev/docs/winui/2.0.0-rc1/Overview.Installation) |
| `PowerToys` | PowerToys | `Community` | 0 | 1 | 1 | [Link](https://github.com/microsoft/PowerToys) |
| `UnboundNative` | Unbound Native | `Exclusive` | 45 | 0 | 45 | [Link](https://github.com/pengjiaxusz/unbound-ui) |

## 四、按功能分类（`ControlCategory`）汇总

| `ControlCategory` | 英文标签 | 已实现 | 规划中 | 合计 |
| --- | --- | --- | --- | --- |
| `BasicInput` | Basic Input | 20 | 8 | 28 |
| `TextAndForm` | Text & Form | 19 | 6 | 25 |
| `DateAndTime` | Date & Time | 5 | 1 | 6 |
| `CollectionsAndData` | Collections & Data | 16 | 12 | 28 |
| `LayoutAndContainers` | Layout & Containers | 18 | 24 | 42 |
| `Navigation` | Navigation | 7 | 3 | 10 |
| `MenusAndToolbars` | Menus & Toolbars | 12 | 3 | 15 |
| `DialogsAndOverlays` | Dialogs & Overlays | 12 | 5 | 17 |
| `StatusMediaAndScrolling` | Status, Media & Scrolling | 17 | 22 | 39 |
| `CanvasGraphAndDevTools` | Canvas, Graph & DevTools | 12 | 6 | 18 |

## 五、已实现控件清单（`WidgetCatalogId` · 共 138 项）

### 5.1 WinUI 3 官方基准对齐控件（Baseline）（71 项）

| `WidgetCatalogId` | 规范名 | `ControlCategory` | `ControlOrigin` | `ParityCoverage` | 源码模块 |
| --- | --- | --- | --- | --- | --- |
| `ExpanderGroup` | Expander | `Layout & Containers` | `Microsoft WinUI 3` | `ReferenceBacked` | `accordion.rs` |
| `InfoBar` | InfoBar | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `ReferenceBacked` | `alert.rs` |
| `AlertDialog` | ContentDialog | `Dialogs & Overlays` | `Microsoft WinUI 3` | `ReferenceBacked` | `alert_dialog.rs` |
| `AutoSuggestBox` | AutoSuggestBox | `Text & Form` | `Microsoft WinUI 3` | `ReferenceBacked` | `autocomplete.rs` |
| `PersonPicture` | PersonPicture | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `ReferenceBacked` | `avatar.rs` |
| `InfoBadge` | InfoBadge | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `ReferenceBacked` | `badge.rs` |
| `BreadcrumbBar` | BreadcrumbBar | `Navigation` | `Microsoft WinUI 3` | `ReferenceBacked` | `breadcrumb.rs` |
| `Button` | Button | `Basic Input` | `Microsoft WinUI 3` | `ReferenceBacked` | `button.rs` |
| `CalendarDatePicker` | CalendarDatePicker | `Date & Time` | `Microsoft WinUI 3` | `ReferenceBacked` | `calendar_date_picker.rs` |
| `FlipView` | FlipView | `Collections & Data` | `Microsoft WinUI 3` | `ReferenceBacked` | `carousel.rs` |
| `CheckBox` | CheckBox | `Basic Input` | `Microsoft WinUI 3` | `ReferenceBacked` | `checkbox.rs` |
| `Expander` | Expander | `Layout & Containers` | `Microsoft WinUI 3` | `ReferenceBacked` | `collapsible.rs` |
| `ColorPicker` | ColorPicker | `Basic Input` | `Microsoft WinUI 3` | `ReferenceBacked` | `color_picker.rs` |
| `ComboBoxEditable` | ComboBox | `Basic Input` | `Microsoft WinUI 3` | `ReferenceBacked` | `combobox.rs` |
| `Containers` | Border | `Layout & Containers` | `Microsoft WinUI 3` | `ReferenceBacked` | `containers.rs` |
| `ContextMenu` | MenuFlyout | `Menus & Toolbars` | `Microsoft WinUI 3` | `ReferenceBacked` | `context_menu.rs` |
| `CalendarView` | CalendarView | `Date & Time` | `Microsoft WinUI 3` | `ReferenceBacked` | `date_picker.rs` |
| `DatePicker` | DatePicker | `Date & Time` | `Microsoft WinUI 3` | `ReferenceBacked` | `date_picker_wheel.rs` |
| `SplitView` | SplitView | `Layout & Containers` | `Microsoft WinUI 3` | `ReferenceBacked` | `drawer.rs` |
| `DropDownButton` | DropDownButton | `Basic Input` | `Microsoft WinUI 3` | `ReferenceBacked` | `drop_down_button.rs` |
| `HoverCard` | Flyout | `Dialogs & Overlays` | `Microsoft WinUI 3` | `ReferenceBacked` | `hover_card.rs` |
| `HyperlinkButton` | HyperlinkButton | `Basic Input` | `Microsoft WinUI 3` | `ReferenceBacked` | `hyperlink_button.rs` |
| `FontIcon` | FontIcon | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `ReferenceBacked` | `image.rs` |
| `Image` | Image | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `ReferenceBacked` | `image.rs` |
| `LoadingOverlay` | ProgressRing | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `ReferenceBacked` | `spinner.rs` |
| `MenuFlyout` | MenuFlyout | `Menus & Toolbars` | `Microsoft WinUI 3` | `ReferenceBacked` | `menu.rs` |
| `MenuBar` | MenuBar | `Menus & Toolbars` | `Microsoft WinUI 3` | `ReferenceBacked` | `menubar.rs` |
| `ContentDialog` | ContentDialog | `Dialogs & Overlays` | `Microsoft WinUI 3` | `ReferenceBacked` | `modal.rs` |
| `NumberBox` | NumberBox | `Text & Form` | `Microsoft WinUI 3` | `ReferenceBacked` | `number_input.rs` |
| `PipsPager` | PipsPager | `Navigation` | `Microsoft WinUI 3` | `ReferenceBacked` | `pagination.rs` |
| `PasswordBox` | PasswordBox | `Text & Form` | `Microsoft WinUI 3` | `ReferenceBacked` | `password_box.rs` |
| `Pivot` | Pivot | `Navigation` | `Microsoft WinUI 3` | `ReferenceBacked` | `pivot.rs` |
| `Flyout` | Flyout | `Dialogs & Overlays` | `Microsoft WinUI 3` | `ReferenceBacked` | `popover.rs` |
| `ProgressBar` | ProgressBar | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `ReferenceBacked` | `progress.rs` |
| `RadioButton` | RadioButton | `Basic Input` | `Microsoft WinUI 3` | `ReferenceBacked` | `radio.rs` |
| `RatingControl` | RatingControl | `Basic Input` | `Microsoft WinUI 3` | `ReferenceBacked` | `rating.rs` |
| `RepeatButton` | RepeatButton | `Basic Input` | `Microsoft WinUI 3` | `ReferenceBacked` | `repeat_button.rs` |
| `RichTextBlock` | RichTextBlock | `Text & Form` | `Microsoft WinUI 3` | `ReferenceBacked` | `rich_text.rs` |
| `RichTextLine` | RichTextLine | `Text & Form` | `Microsoft WinUI 3` | `InternalPrimitive` | `rich_text_line.rs` |
| `ScrollView` | ScrollView | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `ReferenceBacked` | `scroll.rs` |
| `SelectorBar` | SelectorBar | `Navigation` | `Microsoft WinUI 3` | `ReferenceBacked` | `segmented.rs` |
| `ComboBox` | ComboBox | `Basic Input` | `Microsoft WinUI 3` | `ReferenceBacked` | `select.rs` |
| `NavigationView` | NavigationView | `Navigation` | `Microsoft WinUI 3` | `ReferenceBacked` | `navigation_view.rs` |
| `Slider` | Slider | `Basic Input` | `Microsoft WinUI 3` | `ReferenceBacked` | `slider.rs` |
| `ProgressRing` | ProgressRing | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `ReferenceBacked` | `spinner.rs` |
| `SplitButton` | SplitButton | `Basic Input` | `Microsoft WinUI 3` | `ReferenceBacked` | `split_button.rs` |
| `StackPanel` | StackPanel | `Layout & Containers` | `Microsoft WinUI 3` | `ReferenceBacked` | `containers.rs` |
| `ToggleSwitch` | ToggleSwitch | `Basic Input` | `Microsoft WinUI 3` | `ReferenceBacked` | `switch.rs` |
| `TabView` | TabView | `Navigation` | `Microsoft WinUI 3` | `ReferenceBacked` | `tabs.rs` |
| `TextBoxMultiline` | TextBox | `Text & Form` | `Microsoft WinUI 3` | `ReferenceBacked` | `text_area.rs` |
| `TextBox` | TextBox | `Text & Form` | `Microsoft WinUI 3` | `ReferenceBacked` | `text_input.rs` |
| `TimePicker` | TimePicker | `Date & Time` | `Microsoft WinUI 3` | `ReferenceBacked` | `time_picker.rs` |
| `Toast` | TeachingTip | `Dialogs & Overlays` | `Microsoft WinUI 3` | `ReferenceBacked` | `toast.rs` |
| `ToggleButton` | ToggleButton | `Basic Input` | `Microsoft WinUI 3` | `ReferenceBacked` | `toggle_button.rs` |
| `ToggleSplitButton` | ToggleSplitButton | `Basic Input` | `Microsoft WinUI 3` | `ReferenceBacked` | `toggle_split_button.rs` |
| `CommandBar` | CommandBar | `Menus & Toolbars` | `Microsoft WinUI 3` | `ReferenceBacked` | `toolbar.rs` |
| `ToolTip` | ToolTip | `Dialogs & Overlays` | `Microsoft WinUI 3` | `ReferenceBacked` | `tooltip.rs` |
| `TreeView` | TreeView | `Collections & Data` | `Microsoft WinUI 3` | `ReferenceBacked` | `tree_view.rs` |
| `ListView` | ListView | `Collections & Data` | `Microsoft WinUI 3` | `ReferenceBacked` | `virtual_views.rs` |
| `AnnotatedScrollBar` | AnnotatedScrollBar | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `ReferenceBacked` | `annotated_scroll_bar.rs` |
| `AppBarButton` | AppBarButton | `Menus & Toolbars` | `Microsoft WinUI 3` | `ReferenceBacked` | `app_bar.rs` |
| `AppBarSeparator` | AppBarSeparator | `Menus & Toolbars` | `Microsoft WinUI 3` | `ReferenceBacked` | `app_bar.rs` |
| `AppBarToggleButton` | AppBarToggleButton | `Menus & Toolbars` | `Microsoft WinUI 3` | `ReferenceBacked` | `app_bar.rs` |
| `CommandBarFlyout` | CommandBarFlyout | `Menus & Toolbars` | `Microsoft WinUI 3` | `ReferenceBacked` | `command_bar_flyout.rs` |
| `GridView` | GridView | `Collections & Data` | `Microsoft WinUI 3` | `ReferenceBacked` | `grid_view.rs` |
| `ItemsView` | ItemsView | `Collections & Data` | `Microsoft WinUI 3` | `ReferenceBacked` | `items_view.rs` |
| `ListBox` | ListBox | `Collections & Data` | `Microsoft WinUI 3` | `ReferenceBacked` | `list_box.rs` |
| `RefreshContainer` | RefreshContainer | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `ReferenceBacked` | `refresh_container.rs` |
| `RichEditBox` | RichEditBox | `Text & Form` | `Microsoft WinUI 3` | `ReferenceBacked` | `rich_edit_box.rs` |
| `SwipeControl` | SwipeControl | `Basic Input` | `Microsoft WinUI 3` | `ReferenceBacked` | `swipe_control.rs` |
| `TeachingTip` | TeachingTip | `Dialogs & Overlays` | `Microsoft WinUI 3` | `ReferenceBacked` | `teaching_tip.rs` |

### 5.2 社区生态扩展控件（Community）（22 项）

| `WidgetCatalogId` | 规范名 | `ControlCategory` | `ControlOrigin` | `ParityCoverage` | 源码模块 |
| --- | --- | --- | --- | --- | --- |
| `ColorSwatch` | ColorPalette | `Basic Input` | `Windows Community Toolkit` | `ReferenceBacked` | `color_swatch.rs` |
| `DataGrid` | DataGrid | `Collections & Data` | `Windows Community Toolkit` | `ReferenceBacked` | `data_grid.rs` |
| `Descriptions` | SettingsExpander | `Text & Form` | `Windows Community Toolkit` | `ReferenceBacked` | `descriptions.rs` |
| `Form` | SettingsCard | `Text & Form` | `Windows Community Toolkit` | `ReferenceBacked` | `form.rs` |
| `GenericDataTable` | DataGrid | `Collections & Data` | `Windows Community Toolkit` | `ReferenceBacked` | `generic_data_table.rs` |
| `Masonry` | StaggeredPanel | `Collections & Data` | `Windows Community Toolkit` | `ReferenceBacked` | `masonry.rs` |
| `MultiSplit` | GridSplitter | `Layout & Containers` | `Windows Community Toolkit` | `ReferenceBacked` | `multi_split.rs` |
| `SchemaForm` | SettingsCard | `Text & Form` | `Windows Community Toolkit` | `ReferenceBacked` | `schema_form.rs` |
| `Skeleton` | Shimmer | `Status, Media & Scrolling` | `Windows Community Toolkit` | `ReferenceBacked` | `skeleton.rs` |
| `SplitPane` | GridSplitter | `Layout & Containers` | `Windows Community Toolkit` | `ReferenceBacked` | `split_pane.rs` |
| `Table` | TableView | `Collections & Data` | `Windows Community Toolkit` | `ReferenceBacked` | `table.rs` |
| `TagInput` | TokenizingTextBox | `Text & Form` | `Windows Community Toolkit` | `ReferenceBacked` | `tag_input.rs` |
| `VirtualMasonry` | StaggeredPanel | `Collections & Data` | `Windows Community Toolkit` | `ReferenceBacked` | `virtual_masonry.rs` |
| `Wrap` | WrapPanel | `Layout & Containers` | `Windows Community Toolkit` | `ReferenceBacked` | `containers.rs` |
| `BladeView` | BladeView | `Layout & Containers` | `Windows Community Toolkit` | `NoUpstreamWinUi3Package` | `blade_view.rs` |
| `HeaderedContentControl` | HeaderedContentControl | `Layout & Containers` | `Windows Community Toolkit` | `ReferenceBacked` | `headered_content.rs` |
| `ImageCropper` | ImageCropper | `Status, Media & Scrolling` | `Windows Community Toolkit` | `ReferenceBacked` | `image_cropper.rs` |
| `OrbitView` | OrbitView | `Collections & Data` | `Windows Community Toolkit` | `NoUpstreamWinUi3Package` | `orbit_view.rs` |
| `RadialGauge` | RadialGauge | `Status, Media & Scrolling` | `Windows Community Toolkit` | `ReferenceBacked` | `radial_gauge.rs` |
| `RangeSelector` | RangeSelector | `Basic Input` | `Windows Community Toolkit` | `ReferenceBacked` | `range_selector.rs` |
| `SettingsCard` | SettingsCard | `Layout & Containers` | `Windows Community Toolkit` | `ReferenceBacked` | `settings_card.rs` |
| `SettingsExpander` | SettingsExpander | `Layout & Containers` | `Windows Community Toolkit` | `ReferenceBacked` | `settings_expander.rs` |

### 5.3 Unbound 自有独有控件（Exclusive）（45 项）

| `WidgetCatalogId` | 规范名 | `ControlCategory` | `ControlOrigin` | `ParityCoverage` | 源码模块 |
| --- | --- | --- | --- | --- | --- |
| `AddressBar` | AddressBar | `Navigation` | `Unbound Native` | `ExclusiveNative` | `address_bar.rs` |
| `AspectRatioBox` | AspectRatioBox | `Layout & Containers` | `Unbound Native` | `ExclusiveNative` | `masonry.rs` |
| `AvatarGroup` | AvatarGroup | `Status, Media & Scrolling` | `Unbound Native` | `ExclusiveNative` | `avatar.rs` |
| `Banner` | Banner | `Status, Media & Scrolling` | `Unbound Native` | `ExclusiveNative` | `banner.rs` |
| `Callout` | Callout | `Dialogs & Overlays` | `Unbound Native` | `ExclusiveNative` | `callout.rs` |
| `CanvasToolbar` | CanvasToolbar | `Canvas, Graph & DevTools` | `Unbound Native` | `ExclusiveNative` | `canvas_toolbar.rs` |
| `Cascader` | Cascader | `Text & Form` | `Unbound Native` | `ExclusiveNative` | `cascader.rs` |
| `Chart` | Chart | `Collections & Data` | `Unbound Native` | `ExclusiveNative` | `chart.rs` |
| `Chip` | Chip | `Basic Input` | `Unbound Native` | `ExclusiveNative` | `badge.rs` |
| `CodeBlock` | CodeBlock | `Canvas, Graph & DevTools` | `Unbound Native` | `ExclusiveNative` | `code_block.rs` |
| `CodeEditor` | CodeEditor | `Canvas, Graph & DevTools` | `Unbound Native` | `ExclusiveNative` | `code_editor.rs` |
| `CommandPalette` | CommandPalette | `Menus & Toolbars` | `Unbound Native` | `ExclusiveNative` | `command_palette.rs` |
| `CurveEditor` | CurveEditor | `Canvas, Graph & DevTools` | `Unbound Native` | `ExclusiveNative` | `curve_editor.rs` |
| `DateRangePicker` | DateRangePicker | `Date & Time` | `Unbound Native` | `ExclusiveNative` | `date_range_picker.rs` |
| `Divider` | Divider | `Layout & Containers` | `Unbound Native` | `ExclusiveNative` | `divider.rs` |
| `Dock` | Dock | `Layout & Containers` | `Unbound Native` | `ExclusiveNative` | `dock.rs` |
| `EmptyState` | EmptyState | `Layout & Containers` | `Unbound Native` | `ExclusiveNative` | `hover_card.rs` |
| `FileDrop` | FileDrop | `Text & Form` | `Unbound Native` | `ExclusiveNative` | `file_drop.rs` |
| `Gizmo` | Gizmo | `Canvas, Graph & DevTools` | `Unbound Native` | `ExclusiveNative` | `gizmo.rs` |
| `GradientEditor` | GradientEditor | `Canvas, Graph & DevTools` | `Unbound Native` | `ExclusiveNative` | `curve_editor.rs` |
| `HotkeyInput` | HotkeyInput | `Text & Form` | `Unbound Native` | `ExclusiveNative` | `hotkey_input.rs` |
| `Minimap` | Minimap | `Canvas, Graph & DevTools` | `Unbound Native` | `ExclusiveNative` | `minimap.rs` |
| `NinePatch` | NinePatch | `Layout & Containers` | `Unbound Native` | `ExclusiveNative` | `image.rs` |
| `NodeGraph` | NodeGraph | `Canvas, Graph & DevTools` | `Unbound Native` | `ExclusiveNative` | `node_graph.rs` |
| `NotificationCenter` | NotificationCenter | `Dialogs & Overlays` | `Unbound Native` | `ExclusiveNative` | `notification_center.rs` |
| `Overlay` | Overlay | `Dialogs & Overlays` | `Unbound Native` | `ExclusiveNative` | `overlay.rs` |
| `PinInput` | PinInput | `Text & Form` | `Unbound Native` | `ExclusiveNative` | `pin_input.rs` |
| `PipelineView` | PipelineView | `Collections & Data` | `Unbound Native` | `ExclusiveNative` | `pipeline_view.rs` |
| `Popconfirm` | Popconfirm | `Dialogs & Overlays` | `Unbound Native` | `ExclusiveNative` | `popconfirm.rs` |
| `PropertyGrid` | PropertyGrid | `Text & Form` | `Unbound Native` | `ExclusiveNative` | `property_grid.rs` |
| `QueryBuilder` | QueryBuilder | `Text & Form` | `Unbound Native` | `ExclusiveNative` | `query_builder.rs` |
| `Ruler` | Ruler | `Canvas, Graph & DevTools` | `Unbound Native` | `ExclusiveNative` | `ruler.rs` |
| `ShortcutBar` | ShortcutBar | `Menus & Toolbars` | `Unbound Native` | `ExclusiveNative` | `shortcut_bar.rs` |
| `ShortcutManager` | ShortcutManager | `Menus & Toolbars` | `Unbound Native` | `ExclusiveNative` | `shortcut_manager.rs` |
| `StatusBar` | StatusBar | `Menus & Toolbars` | `Unbound Native` | `ExclusiveNative` | `toolbar.rs` |
| `Stepper` | Stepper | `Basic Input` | `Unbound Native` | `ExclusiveNative` | `stepper.rs` |
| `TaskHud` | TaskHud | `Status, Media & Scrolling` | `Unbound Native` | `ExclusiveNative` | `task_hud.rs` |
| `TerminalView` | TerminalView | `Canvas, Graph & DevTools` | `Unbound Native` | `ExclusiveNative` | `terminal_view.rs` |
| `Timeline` | Timeline | `Collections & Data` | `Unbound Native` | `ExclusiveNative` | `timeline.rs` |
| `TimelineTrack` | TimelineTrack | `Canvas, Graph & DevTools` | `Unbound Native` | `ExclusiveNative` | `timeline_track.rs` |
| `Tour` | Tour | `Dialogs & Overlays` | `Unbound Native` | `ExclusiveNative` | `tour.rs` |
| `Transfer` | Transfer | `Text & Form` | `Unbound Native` | `ExclusiveNative` | `transfer.rs` |
| `TreeTable` | TreeTable | `Collections & Data` | `Unbound Native` | `ExclusiveNative` | `tree_table.rs` |
| `Watermark` | Watermark | `Layout & Containers` | `Unbound Native` | `ExclusiveNative` | `watermark.rs` |
| `Viewport3D` | Viewport3D | `Canvas, Graph & DevTools` | `Unbound Native` | `ExclusiveNative` | `viewport_3d.rs` |

## 六、未实现生态扩充路线图（`ControlRoadmap` · 共 90 项）

### 6.1 T1 · Microsoft WinUI 3 官方未覆盖 / 扩展控件（40 项）

| ID | 规范名 | `ControlOrigin` | `ControlCategory` | 梯队 | 目标定位 |
| --- | --- | --- | --- | --- | --- |
| `title-bar-catalog` | **TitleBar** | `Microsoft WinUI 3` | `Navigation` | `T1` | WinAppSDK shell-fused title bar control with drag region and caption buttons. |
| `two-pane-view` | **TwoPaneView** | `Microsoft WinUI 3` | `Layout & Containers` | `T1` | Adaptive dual-pane container switching between side-by-side and stacked layouts. |
| `semantic-zoom` | **SemanticZoom** | `Microsoft WinUI 3` | `Collections & Data` | `T1` | Dual-view container toggling smoothly between zoomed-in detail and group index views. |
| `items-repeater` | **ItemsRepeater** | `Microsoft WinUI 3` | `Collections & Data` | `T1` | High-performance virtualized data repeater primitive driven by custom layouts. |
| `animated-icon` | **AnimatedIcon** | `Microsoft WinUI 3` | `Status, Media & Scrolling` | `T1` | Vector animated icon interpolating keyframes on hover, press, and expand states. |
| `media-player-element` | **MediaPlayerElement** | `Microsoft WinUI 3` | `Status, Media & Scrolling` | `T1` | Audio and video playback surface with built-in transport controls and fullscreen toggle. |
| `parallax-view` | **ParallaxView** | `Microsoft WinUI 3` | `Status, Media & Scrolling` | `T1` | Scroll-linked container driving depth parallax motion between foreground and background. |
| `ink-canvas` | **InkCanvas / InkToolbar** | `Microsoft WinUI 3` | `Canvas, Graph & DevTools` | `T1` | Pressure-sensitive digital ink canvas paired with brush, eraser, and ruler toolbar. |
| `split-menu-flyout-item` | **SplitMenuFlyoutItem** | `Microsoft WinUI 3` | `Menus & Toolbars` | `T1` | Windows App SDK 2.0 menu item separating primary action from submenu chevron trigger. |
| `popup-primitive` | **Popup** | `Microsoft WinUI 3` | `Dialogs & Overlays` | `T1` | General-purpose unanchored overlay primitive distinct from Flyout and TeachingTip. |
| `map-control` | **MapControl** | `Microsoft WinUI 3` | `Status, Media & Scrolling` | `T1` | Interactive map tile viewport with geographic pin markers and camera controls. |
| `table-view-wasdk` | **TableView (WASDK Experimental)** | `Microsoft WinUI 3` | `Collections & Data` | `T1` | Windows App SDK experimental editable and sortable tabular data view alignment. |
| `chart-wasdk` | **Chart (WASDK Experimental)** | `Microsoft WinUI 3` | `Collections & Data` | `T1` | Windows App SDK experimental Cartesian line, area, and bar chart alignment. |
| `dropdown-button-parity` | **DropDownButton (Standalone Parity)** | `Microsoft WinUI 3` | `Basic Input` | `T1` | Standalone visual and reference-screenshot parity completion for pure dropdown button. |
| `app-window` | **AppWindow** | `Microsoft WinUI 3` | `Layout & Containers` | `T1` | Top-level WinAppSDK window host managing presenters, title bar, and display bounds. |
| `frame` | **Frame** | `Microsoft WinUI 3` | `Navigation` | `T1` | Page navigation container maintaining back/forward stack and page transition animations. |
| `web-view-2` | **WebView2** | `Microsoft WinUI 3` | `Status, Media & Scrolling` | `T1` | Chromium-based embedded web content host supporting bidirectional host-script messaging. |
| `media-transport-controls` | **MediaTransportControls** | `Microsoft WinUI 3` | `Status, Media & Scrolling` | `T1` | Media playback transport bar with play/pause, timeline scrub, volume, and caption controls. |
| `scroll-presenter` | **ScrollPresenter** | `Microsoft WinUI 3` | `Status, Media & Scrolling` | `T1` | Low-level scrollable viewport primitive powering ScrollView pan, zoom, and snap points. |
| `scroll-viewer` | **ScrollViewer** | `Microsoft WinUI 3` | `Status, Media & Scrolling` | `T1` | Classic XAML scrolling and zooming container hosting ScrollContentPresenter and scrollbars. |
| `swap-chain-panel` | **SwapChainPanel** | `Microsoft WinUI 3` | `Canvas, Graph & DevTools` | `T1` | High-performance DirectX swap-chain composition surface embedded in XAML visual trees. |
| `ink-presenter` | **InkPresenter** | `Microsoft WinUI 3` | `Canvas, Graph & DevTools` | `T1` | Low-latency digital ink input processing and wet-to-dry stroke rendering surface. |
| `grid-panel` | **Grid** | `Microsoft WinUI 3` | `Layout & Containers` | `T1` | Row-and-column star, auto, and fixed tabular layout panel with row and column spans. |
| `canvas-panel` | **Canvas** | `Microsoft WinUI 3` | `Layout & Containers` | `T1` | Absolute coordinate positioning layout panel placing children by explicit left and top offsets. |
| `relative-panel` | **RelativePanel** | `Microsoft WinUI 3` | `Layout & Containers` | `T1` | Constraint-based layout panel positioning siblings relative to panel edges or peer elements. |
| `variable-sized-wrap-grid` | **VariableSizedWrapGrid** | `Microsoft WinUI 3` | `Layout & Containers` | `T1` | Grid layout panel wrapping variable-span tiles across sequential rows or columns. |
| `viewbox` | **Viewbox** | `Microsoft WinUI 3` | `Layout & Containers` | `T1` | Scaling decorator stretching or uniformly fitting a single child element to available bounds. |
| `content-presenter` | **ContentPresenter** | `Microsoft WinUI 3` | `Layout & Containers` | `T1` | Templated content host displaying arbitrary data via DataTemplate or direct UIElement children. |
| `items-control` | **ItemsControl** | `Microsoft WinUI 3` | `Collections & Data` | `T1` | Non-selectable base collection presenter rendering bound items with custom panels and templates. |
| `capture-element` | **CaptureElement** | `Microsoft WinUI 3` | `Status, Media & Scrolling` | `T1` | Live camera preview rendering surface bound to a Windows MediaCapture stream. |
| `rich-text-block-overflow` | **RichTextBlockOverflow** | `Microsoft WinUI 3` | `Text & Form` | `T1` | Linked text flow container receiving overflow columns from a primary RichTextBlock. |
| `text-block` | **TextBlock** | `Microsoft WinUI 3` | `Text & Form` | `T1` | Lightweight read-only typography element with inline runs, wrapping, and trimming. |
| `radio-buttons` | **RadioButtons** | `Microsoft WinUI 3` | `Basic Input` | `T1` | Grouped mutually exclusive radio option container with automatic multi-column keyboard navigation. |
| `app-bar-element-container` | **AppBarElementContainer** | `Microsoft WinUI 3` | `Menus & Toolbars` | `T1` | Host wrapper embedding arbitrary non-command controls inside a CommandBar. |
| `symbol-icon` | **SymbolIcon** | `Microsoft WinUI 3` | `Status, Media & Scrolling` | `T1` | Standard Segoe Fluent icon element addressed by built-in Symbol enumeration values. |
| `bitmap-icon` | **BitmapIcon** | `Microsoft WinUI 3` | `Status, Media & Scrolling` | `T1` | Raster image icon element supporting monochrome foreground tinting and URI sources. |
| `path-icon` | **PathIcon** | `Microsoft WinUI 3` | `Status, Media & Scrolling` | `T1` | Vector path geometry icon element rendered with theme-aware foreground brushes. |
| `image-icon` | **ImageIcon** | `Microsoft WinUI 3` | `Status, Media & Scrolling` | `T1` | Full-color image source icon element preserving original bitmap colors in icon slots. |
| `animated-visual-player` | **AnimatedVisualPlayer** | `Microsoft WinUI 3` | `Status, Media & Scrolling` | `T1` | Hardware-accelerated Lottie and vector composition playback control with progress scrubbing. |
| `lottie-visual-source` | **LottieVisualSource** | `Microsoft WinUI 3` | `Status, Media & Scrolling` | `T1` | JSON-backed Lottie animation source driving AnimatedVisualPlayer and AnimatedIcon visuals. |

### 6.2 T2 · Windows Community Toolkit 8.x & Labs（38 项）

| ID | 规范名 | `ControlOrigin` | `ControlCategory` | 梯队 | 目标定位 |
| --- | --- | --- | --- | --- | --- |
| `markdown-text-block` | **MarkdownTextBlock** | `Windows Community Toolkit` | `Text & Form` | `T2` | Native rich text block rendering Markdown headings, code blocks, quotes, and links. |
| `rich-suggest-box` | **RichSuggestBox** | `Windows Community Toolkit` | `Text & Form` | `T2` | Prefix-triggered mention and tag suggestion input with inline token embedding. |
| `uniform-grid` | **UniformGrid** | `Windows Community Toolkit` | `Layout & Containers` | `T2` | Equal-width, equal-height automatic row and column grid layout container. |
| `constrained-box` | **ConstrainedBox** | `Windows Community Toolkit` | `Layout & Containers` | `T2` | Layout container enforcing aspect ratio, maximum bounds, and scale alignment. |
| `dock-panel` | **DockPanel** | `Windows Community Toolkit` | `Layout & Containers` | `T2` | Edge-docking layout panel supporting top, bottom, left, right, and fill regions. |
| `switch-presenter` | **SwitchPresenter** | `Windows Community Toolkit` | `Layout & Containers` | `T2` | Declarative conditional presenter switching child views by enum or state value. |
| `marquee-text` | **MarqueeText** | `Windows Community Toolkit` | `Status, Media & Scrolling` | `T2` | Smooth horizontal scrolling marquee banner for overflowing status text. |
| `eyedropper` | **Eyedropper** | `Windows Community Toolkit` | `Basic Input` | `T2` | Screen and window pixel color sampler with magnified loupe preview. |
| `tabbed-command-bar` | **TabbedCommandBar** | `Windows Community Toolkit` | `Menus & Toolbars` | `T2` | Multi-tabbed command bar providing a lightweight Ribbon-style action surface. |
| `adaptive-grid-view` | **AdaptiveGridView** | `Windows Community Toolkit` | `Collections & Data` | `T2` | Responsive grid view computing column counts and item widths from container size. |
| `drop-shadow-panel` | **DropShadowPanel** | `Windows Community Toolkit` | `Layout & Containers` | `T2` | Configurable elevation shadow wrapper around any child element. |
| `metadata-alignment-grid` | **MetadataControl / AlignmentGrid** | `Windows Community Toolkit` | `Canvas, Graph & DevTools` | `T2` | Dot-separated key-value metadata strip and developer pixel alignment grid overlay. |
| `wct-segmented` | **Segmented** | `Windows Community Toolkit` | `Basic Input` | `T2` | Multi-option segmented pill selector supporting single and multiple selection modes. |
| `camera-preview` | **CameraPreview** | `Windows Community Toolkit` | `Status, Media & Scrolling` | `T2` | Ready-to-use webcam preview control wrapping MediaCapture initialization and device selection. |
| `color-picker-button` | **ColorPickerButton** | `Windows Community Toolkit` | `Basic Input` | `T2` | Compact color swatch button opening a flyout ColorPicker for inline palette selection. |
| `data-table-panel` | **DataTable** | `Windows Community Toolkit` | `Collections & Data` | `T2` | Lightweight headered column layout panel aligning tabular list items with resizable columns. |
| `headered-items-control` | **HeaderedItemsControl** | `Windows Community Toolkit` | `Collections & Data` | `T2` | ItemsControl paired with a themed header region for titled item collections. |
| `headered-tree-view` | **HeaderedTreeView** | `Windows Community Toolkit` | `Collections & Data` | `T2` | TreeView wrapper adding a styled header band above hierarchical tree nodes. |
| `headered-text-block` | **HeaderedTextBlock** | `Windows Community Toolkit` | `Text & Form` | `T2` | Read-only text display pairing a muted label header with selectable value text. |
| `layout-transform-control` | **LayoutTransformControl** | `Windows Community Toolkit` | `Layout & Containers` | `T2` | Container applying rotate, scale, or skew transforms during the layout measure and arrange pass. |
| `opacity-mask-view` | **OpacityMaskView** | `Windows Community Toolkit` | `Layout & Containers` | `T2` | Composition wrapper applying an alpha opacity mask element over arbitrary child visuals. |
| `pipeline-visual` | **PipelineVisual** | `Windows Community Toolkit` | `Canvas, Graph & DevTools` | `T2` | Declarative Win2D and Composition shader effect pipeline visual host. |
| `property-sizer` | **PropertySizer** | `Windows Community Toolkit` | `Layout & Containers` | `T2` | Interactive drag handle resizing a bound numeric property such as pane width or height. |
| `content-sizer` | **ContentSizer** | `Windows Community Toolkit` | `Layout & Containers` | `T2` | Drag handle resizing an adjacent target FrameworkElement directly within a layout. |
| `rive-player` | **RivePlayer** | `Windows Community Toolkit` | `Status, Media & Scrolling` | `T2` | Interactive vector state-machine animation player powered by the Rive runtime. |
| `radial-gradient-brush` | **RadialGradientBrush** | `Windows Community Toolkit` | `Status, Media & Scrolling` | `T2` | Composition radial gradient brush supporting focal origin, radius, and spread modes. |
| `attached-shadow` | **Shadow** | `Windows Community Toolkit` | `Layout & Containers` | `T2` | Attached drop-shadow and card-shadow system rendering elevation shadows without wrapper panels. |
| `staggered-layout` | **StaggeredLayout** | `Windows Community Toolkit` | `Collections & Data` | `T2` | Virtualized masonry ItemsRepeater layout arranging variable-height cards into balanced columns. |
| `transition-helper` | **TransitionHelper** | `Windows Community Toolkit` | `Dialogs & Overlays` | `T2` | Coordinated element morph and shared-axis transition helper across visual states. |
| `wrap-layout` | **WrapLayout** | `Windows Community Toolkit` | `Layout & Containers` | `T2` | Virtualized wrapping ItemsRepeater layout flowing items across sequential rows or columns. |
| `canvas-layout` | **CanvasLayout** | `Windows Community Toolkit` | `Layout & Containers` | `T2` | Virtualized ItemsRepeater layout positioning realized elements at explicit coordinates. |
| `dock-layout` | **DockLayout** | `Windows Community Toolkit` | `Layout & Containers` | `T2` | Virtualized edge-docking layout for ItemsRepeater panels. |
| `uniform-grid-layout` | **UniformGridLayout** | `Windows Community Toolkit` | `Layout & Containers` | `T2` | Equal-cell virtualized grid layout for ItemsRepeater collections. |
| `canvas-view` | **CanvasView** | `Windows Community Toolkit` | `Layout & Containers` | `T2` | ItemsControl variant hosting bound items on an absolute-positioned Canvas panel. |
| `token-view` | **TokenView** | `Windows Community Toolkit` | `Basic Input` | `T2` | Selectable token and filter chip collection control with keyboard navigation and removal. |
| `stacked-notifications-behavior` | **StackedNotificationsBehavior** | `Windows Community Toolkit` | `Dialogs & Overlays` | `T2` | Queued notification banner manager stacking sequential InfoBar or toast alerts. |
| `image-ex` | **ImageEx** | `Windows Community Toolkit` | `Status, Media & Scrolling` | `T2` | Enhanced image control with async download caching, placeholder visual, and fade-in transition. |
| `tile-control` | **TileControl** | `Windows Community Toolkit` | `Status, Media & Scrolling` | `T2` | Seamless repeating background image tile surface with scroll parallax synchronization. |

### 6.3 T3 · 主流开源社区项目标杆控件（12 项）

| ID | 规范名 | `ControlOrigin` | `ControlCategory` | 梯队 | 目标定位 |
| --- | --- | --- | --- | --- | --- |
| `growl` | **Growl** | `DevWinUI` | `Dialogs & Overlays` | `T3` | Stackable corner notification cards with auto-dismiss timers and inline actions. |
| `shield` | **Shield** | `DevWinUI` | `Status, Media & Scrolling` | `T3` | Two-segment Shields.io-style status badge with label and semantic value. |
| `step-bar-wizard` | **StepBar / MorphingWizard** | `DevWinUI` | `Navigation` | `T3` | Horizontal or vertical step indicator paired with animated multi-step wizard container. |
| `checkbox-with-description` | **CheckBoxWithDescription** | `DevWinUI` | `Basic Input` | `T3` | CheckBox pairing primary label with secondary descriptive text for settings pages. |
| `flip-side` | **FlipSide** | `DevWinUI` | `Layout & Containers` | `T3` | Two-sided card container with smooth front-to-back 3D flip transition. |
| `analog-clock` | **AnalogClock** | `DevWinUI` | `Date & Time` | `T3` | Fluent-styled analog clock face with hour, minute, and second hands. |
| `magnifier` | **Magnifier** | `DevWinUI` | `Canvas, Graph & DevTools` | `T3` | Local pixel zoom loupe inspector for design and debugging workflows. |
| `excel-column-filter-table` | **ExcelColumnFilterTable** | `WinUI.TableView` | `Collections & Data` | `T3` | Data table with Excel-like column header multi-select filters, tri-state sort, and export. |
| `splash-screen` | **SplashScreen** | `WinUIEx` | `Dialogs & Overlays` | `T3` | Smooth startup splash window host transitioning into the main application shell. |
| `expression-number-box` | **ExpressionNumberBox** | `WinUIEx` | `Text & Form` | `T3` | Enhanced numeric input evaluating inline arithmetic expressions with typed bounds. |
| `livecharts-suite` | **Cartesian / Polar / Pie Chart Suite** | `LiveCharts2` | `Collections & Data` | `T3` | Area, scatter, pie, donut, and radar chart suite with interactive crosshair tooltips. |
| `shortcut-control-key-visual` | **ShortcutControl / KeyVisual** | `PowerToys` | `Basic Input` | `T3` | Win11 PowerToys-style keycap visual display distinct from recording HotkeyInput. |

