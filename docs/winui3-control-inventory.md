# WinUI 3 控件对齐、缺失与自有独有控件全量清单

> 本文档由 `just gen-inventory` 基于 `crates/unbound-widgets` 编译期元数据（`WidgetCatalogId` 与 `ControlRoadmap`）自动生成，请勿手工编辑。一致性由 `just gate-check` 自动校验。

所有命名均以官方/原项目规范名为主键，按三正交维度管理：**`ControlClass`（工程对齐层级） × `ControlOrigin`（具体出处项目） × `ControlStatus`（实现状态）**。

## 一、总览统计

| 维度 | `ControlClass` | 数量 | 说明 |
| --- | --- | --- | --- |
| **已实现 · WinUI 3 官方基准对齐控件** | `Baseline` | **71** | 已实现真实发射器并纳入 `WidgetCatalogId`，直接参与 1:1 像素差分 |
| **已实现 · 社区生态扩展控件** | `Community` | **22** | 对应 Windows Community Toolkit 与主流开源社区库扩展组件（含 `SettingsCard` / `SettingsExpander`） |
| **已实现 · Unbound 自有独有控件** | `Exclusive` | **45** | WinUI 3 无对应物，面向节点图、时间轴、代码/终端与数据工作台的自有组件 |
| **已实现小计（`WidgetCatalogId`）** | — | **138** | 全部受 `Stable Shape` 探针与 100% 展台发射器覆盖率门禁约束 |
| **未实现 · 生态规划路线图（`ControlRoadmap`）** | `Baseline` / `Community` | **38** | T1: 14 / T2: 12 / T3: 12，在 `apps/showcase` 以虚线占位呈现 |
| **生态总计** | — | **176** | 已实现 (138) + 规划中 (38) |

## 二、按具体出处项目（`ControlOrigin`）汇总

| `ControlOrigin` | 显示名称 | `ControlClass` | 已实现 | 规划中 | 合计 | 参考来源 |
| --- | --- | --- | --- | --- | --- | --- |
| `WinUi3Official` | Microsoft WinUI 3 | `Baseline` | 71 | 14 | 85 | [Link](https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/) |
| `WindowsCommunityToolkit` | Windows Community Toolkit | `Community` | 22 | 12 | 34 | [Link](https://github.com/CommunityToolkit/Windows) |
| `DevWinUI` | DevWinUI | `Community` | 0 | 7 | 7 | [Link](https://github.com/ghost1372/DevWinUI) |
| `WinUITableView` | WinUI.TableView | `Community` | 0 | 1 | 1 | [Link](https://github.com/w-ahmad/WinUI.TableView) |
| `WinUIEx` | WinUIEx | `Community` | 0 | 2 | 2 | [Link](https://github.com/dotMorten/Winuiex) |
| `LiveCharts2` | LiveCharts2 | `Community` | 0 | 1 | 1 | [Link](https://livecharts.dev/docs/winui/2.0.0-rc1/Overview.Installation) |
| `PowerToys` | PowerToys | `Community` | 0 | 1 | 1 | [Link](https://github.com/microsoft/PowerToys) |
| `UnboundNative` | Unbound Native | `Exclusive` | 45 | 0 | 45 | [Link](https://github.com/pengjiaxusz/unbound-ui) |

## 三、按功能分类（`ControlCategory`）汇总

| `ControlCategory` | 英文标签 | 已实现 | 规划中 | 合计 |
| --- | --- | --- | --- | --- |
| `BasicInput` | Basic Input | 20 | 4 | 24 |
| `TextAndForm` | Text & Form | 19 | 3 | 22 |
| `DateAndTime` | Date & Time | 5 | 1 | 6 |
| `CollectionsAndData` | Collections & Data | 16 | 7 | 23 |
| `LayoutAndContainers` | Layout & Containers | 18 | 7 | 25 |
| `Navigation` | Navigation | 7 | 2 | 9 |
| `MenusAndToolbars` | Menus & Toolbars | 12 | 2 | 14 |
| `DialogsAndOverlays` | Dialogs & Overlays | 12 | 3 | 15 |
| `StatusMediaAndScrolling` | Status, Media & Scrolling | 17 | 6 | 23 |
| `CanvasGraphAndDevTools` | Canvas, Graph & DevTools | 12 | 3 | 15 |

## 四、已实现控件清单（`WidgetCatalogId` · 共 138 项）

### 4.1 WinUI 3 官方基准对齐控件（Baseline）（71 项）

| `WidgetCatalogId` | 规范名 | `ControlCategory` | `ControlOrigin` | 源码模块 |
| --- | --- | --- | --- | --- |
| `ExpanderGroup` | Expander | `Layout & Containers` | `Microsoft WinUI 3` | `accordion.rs` |
| `InfoBar` | InfoBar | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `alert.rs` |
| `AlertDialog` | ContentDialog | `Dialogs & Overlays` | `Microsoft WinUI 3` | `alert_dialog.rs` |
| `AutoSuggestBox` | AutoSuggestBox | `Text & Form` | `Microsoft WinUI 3` | `autocomplete.rs` |
| `PersonPicture` | PersonPicture | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `avatar.rs` |
| `InfoBadge` | InfoBadge | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `badge.rs` |
| `BreadcrumbBar` | BreadcrumbBar | `Navigation` | `Microsoft WinUI 3` | `breadcrumb.rs` |
| `Button` | Button | `Basic Input` | `Microsoft WinUI 3` | `button.rs` |
| `CalendarDatePicker` | CalendarDatePicker | `Date & Time` | `Microsoft WinUI 3` | `calendar_date_picker.rs` |
| `FlipView` | FlipView | `Collections & Data` | `Microsoft WinUI 3` | `carousel.rs` |
| `CheckBox` | CheckBox | `Basic Input` | `Microsoft WinUI 3` | `checkbox.rs` |
| `Expander` | Expander | `Layout & Containers` | `Microsoft WinUI 3` | `collapsible.rs` |
| `ColorPicker` | ColorPicker | `Basic Input` | `Microsoft WinUI 3` | `color_picker.rs` |
| `ComboBoxEditable` | ComboBox | `Basic Input` | `Microsoft WinUI 3` | `combobox.rs` |
| `Containers` | Border | `Layout & Containers` | `Microsoft WinUI 3` | `containers.rs` |
| `ContextMenu` | MenuFlyout | `Menus & Toolbars` | `Microsoft WinUI 3` | `context_menu.rs` |
| `CalendarView` | CalendarView | `Date & Time` | `Microsoft WinUI 3` | `date_picker.rs` |
| `DatePicker` | DatePicker | `Date & Time` | `Microsoft WinUI 3` | `date_picker_wheel.rs` |
| `SplitView` | SplitView | `Layout & Containers` | `Microsoft WinUI 3` | `drawer.rs` |
| `DropDownButton` | DropDownButton | `Basic Input` | `Microsoft WinUI 3` | `drop_down_button.rs` |
| `HoverCard` | Flyout | `Dialogs & Overlays` | `Microsoft WinUI 3` | `hover_card.rs` |
| `HyperlinkButton` | HyperlinkButton | `Basic Input` | `Microsoft WinUI 3` | `hyperlink_button.rs` |
| `FontIcon` | FontIcon | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `image.rs` |
| `Image` | Image | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `image.rs` |
| `LoadingOverlay` | ProgressRing | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `spinner.rs` |
| `MenuFlyout` | MenuFlyout | `Menus & Toolbars` | `Microsoft WinUI 3` | `menu.rs` |
| `MenuBar` | MenuBar | `Menus & Toolbars` | `Microsoft WinUI 3` | `menubar.rs` |
| `ContentDialog` | ContentDialog | `Dialogs & Overlays` | `Microsoft WinUI 3` | `modal.rs` |
| `NumberBox` | NumberBox | `Text & Form` | `Microsoft WinUI 3` | `number_input.rs` |
| `PipsPager` | PipsPager | `Navigation` | `Microsoft WinUI 3` | `pagination.rs` |
| `PasswordBox` | PasswordBox | `Text & Form` | `Microsoft WinUI 3` | `password_box.rs` |
| `Pivot` | Pivot | `Navigation` | `Microsoft WinUI 3` | `pivot.rs` |
| `Flyout` | Flyout | `Dialogs & Overlays` | `Microsoft WinUI 3` | `popover.rs` |
| `ProgressBar` | ProgressBar | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `progress.rs` |
| `RadioButton` | RadioButton | `Basic Input` | `Microsoft WinUI 3` | `radio.rs` |
| `RatingControl` | RatingControl | `Basic Input` | `Microsoft WinUI 3` | `rating.rs` |
| `RepeatButton` | RepeatButton | `Basic Input` | `Microsoft WinUI 3` | `repeat_button.rs` |
| `RichTextBlock` | RichTextBlock | `Text & Form` | `Microsoft WinUI 3` | `rich_text.rs` |
| `RichTextLine` | RichTextLine | `Text & Form` | `Microsoft WinUI 3` | `rich_text_line.rs` |
| `ScrollView` | ScrollView | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `scroll.rs` |
| `SelectorBar` | SelectorBar | `Navigation` | `Microsoft WinUI 3` | `segmented.rs` |
| `ComboBox` | ComboBox | `Basic Input` | `Microsoft WinUI 3` | `select.rs` |
| `NavigationView` | NavigationView | `Navigation` | `Microsoft WinUI 3` | `navigation_view.rs` |
| `Slider` | Slider | `Basic Input` | `Microsoft WinUI 3` | `slider.rs` |
| `ProgressRing` | ProgressRing | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `spinner.rs` |
| `SplitButton` | SplitButton | `Basic Input` | `Microsoft WinUI 3` | `split_button.rs` |
| `StackPanel` | StackPanel | `Layout & Containers` | `Microsoft WinUI 3` | `containers.rs` |
| `ToggleSwitch` | ToggleSwitch | `Basic Input` | `Microsoft WinUI 3` | `switch.rs` |
| `TabView` | TabView | `Navigation` | `Microsoft WinUI 3` | `tabs.rs` |
| `TextBoxMultiline` | TextBox | `Text & Form` | `Microsoft WinUI 3` | `text_area.rs` |
| `TextBox` | TextBox | `Text & Form` | `Microsoft WinUI 3` | `text_input.rs` |
| `TimePicker` | TimePicker | `Date & Time` | `Microsoft WinUI 3` | `time_picker.rs` |
| `Toast` | TeachingTip | `Dialogs & Overlays` | `Microsoft WinUI 3` | `toast.rs` |
| `ToggleButton` | ToggleButton | `Basic Input` | `Microsoft WinUI 3` | `toggle_button.rs` |
| `ToggleSplitButton` | ToggleSplitButton | `Basic Input` | `Microsoft WinUI 3` | `toggle_split_button.rs` |
| `CommandBar` | CommandBar | `Menus & Toolbars` | `Microsoft WinUI 3` | `toolbar.rs` |
| `ToolTip` | ToolTip | `Dialogs & Overlays` | `Microsoft WinUI 3` | `tooltip.rs` |
| `TreeView` | TreeView | `Collections & Data` | `Microsoft WinUI 3` | `tree_view.rs` |
| `ListView` | ListView | `Collections & Data` | `Microsoft WinUI 3` | `virtual_views.rs` |
| `AnnotatedScrollBar` | AnnotatedScrollBar | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `annotated_scroll_bar.rs` |
| `AppBarButton` | AppBarButton | `Menus & Toolbars` | `Microsoft WinUI 3` | `app_bar.rs` |
| `AppBarSeparator` | AppBarSeparator | `Menus & Toolbars` | `Microsoft WinUI 3` | `app_bar.rs` |
| `AppBarToggleButton` | AppBarToggleButton | `Menus & Toolbars` | `Microsoft WinUI 3` | `app_bar.rs` |
| `CommandBarFlyout` | CommandBarFlyout | `Menus & Toolbars` | `Microsoft WinUI 3` | `command_bar_flyout.rs` |
| `GridView` | GridView | `Collections & Data` | `Microsoft WinUI 3` | `grid_view.rs` |
| `ItemsView` | ItemsView | `Collections & Data` | `Microsoft WinUI 3` | `items_view.rs` |
| `ListBox` | ListBox | `Collections & Data` | `Microsoft WinUI 3` | `list_box.rs` |
| `RefreshContainer` | RefreshContainer | `Status, Media & Scrolling` | `Microsoft WinUI 3` | `refresh_container.rs` |
| `RichEditBox` | RichEditBox | `Text & Form` | `Microsoft WinUI 3` | `rich_edit_box.rs` |
| `SwipeControl` | SwipeControl | `Basic Input` | `Microsoft WinUI 3` | `swipe_control.rs` |
| `TeachingTip` | TeachingTip | `Dialogs & Overlays` | `Microsoft WinUI 3` | `teaching_tip.rs` |

### 4.2 社区生态扩展控件（Community）（22 项）

| `WidgetCatalogId` | 规范名 | `ControlCategory` | `ControlOrigin` | 源码模块 |
| --- | --- | --- | --- | --- |
| `ColorSwatch` | ColorPalette | `Basic Input` | `Windows Community Toolkit` | `color_swatch.rs` |
| `DataGrid` | DataGrid | `Collections & Data` | `Windows Community Toolkit` | `data_grid.rs` |
| `Descriptions` | SettingsExpander | `Text & Form` | `Windows Community Toolkit` | `descriptions.rs` |
| `Form` | SettingsCard | `Text & Form` | `Windows Community Toolkit` | `form.rs` |
| `GenericDataTable` | DataGrid | `Collections & Data` | `Windows Community Toolkit` | `generic_data_table.rs` |
| `Masonry` | StaggeredPanel | `Collections & Data` | `Windows Community Toolkit` | `masonry.rs` |
| `MultiSplit` | GridSplitter | `Layout & Containers` | `Windows Community Toolkit` | `multi_split.rs` |
| `SchemaForm` | SettingsCard | `Text & Form` | `Windows Community Toolkit` | `schema_form.rs` |
| `Skeleton` | Shimmer | `Status, Media & Scrolling` | `Windows Community Toolkit` | `skeleton.rs` |
| `SplitPane` | GridSplitter | `Layout & Containers` | `Windows Community Toolkit` | `split_pane.rs` |
| `Table` | TableView | `Collections & Data` | `Windows Community Toolkit` | `table.rs` |
| `TagInput` | TokenizingTextBox | `Text & Form` | `Windows Community Toolkit` | `tag_input.rs` |
| `VirtualMasonry` | StaggeredPanel | `Collections & Data` | `Windows Community Toolkit` | `virtual_masonry.rs` |
| `Wrap` | WrapPanel | `Layout & Containers` | `Windows Community Toolkit` | `containers.rs` |
| `BladeView` | BladeView | `Layout & Containers` | `Windows Community Toolkit` | `blade_view.rs` |
| `HeaderedContentControl` | HeaderedContentControl | `Layout & Containers` | `Windows Community Toolkit` | `headered_content.rs` |
| `ImageCropper` | ImageCropper | `Status, Media & Scrolling` | `Windows Community Toolkit` | `image_cropper.rs` |
| `OrbitView` | OrbitView | `Collections & Data` | `Windows Community Toolkit` | `orbit_view.rs` |
| `RadialGauge` | RadialGauge | `Status, Media & Scrolling` | `Windows Community Toolkit` | `radial_gauge.rs` |
| `RangeSelector` | RangeSelector | `Basic Input` | `Windows Community Toolkit` | `range_selector.rs` |
| `SettingsCard` | SettingsCard | `Layout & Containers` | `Windows Community Toolkit` | `settings_card.rs` |
| `SettingsExpander` | SettingsExpander | `Layout & Containers` | `Windows Community Toolkit` | `settings_expander.rs` |

### 4.3 Unbound 自有独有控件（Exclusive）（45 项）

| `WidgetCatalogId` | 规范名 | `ControlCategory` | `ControlOrigin` | 源码模块 |
| --- | --- | --- | --- | --- |
| `AddressBar` | AddressBar | `Navigation` | `Unbound Native` | `address_bar.rs` |
| `AspectRatioBox` | AspectRatioBox | `Layout & Containers` | `Unbound Native` | `masonry.rs` |
| `AvatarGroup` | AvatarGroup | `Status, Media & Scrolling` | `Unbound Native` | `avatar.rs` |
| `Banner` | Banner | `Status, Media & Scrolling` | `Unbound Native` | `banner.rs` |
| `Callout` | Callout | `Dialogs & Overlays` | `Unbound Native` | `callout.rs` |
| `CanvasToolbar` | CanvasToolbar | `Canvas, Graph & DevTools` | `Unbound Native` | `canvas_toolbar.rs` |
| `Cascader` | Cascader | `Text & Form` | `Unbound Native` | `cascader.rs` |
| `Chart` | Chart | `Collections & Data` | `Unbound Native` | `chart.rs` |
| `Chip` | Chip | `Basic Input` | `Unbound Native` | `badge.rs` |
| `CodeBlock` | CodeBlock | `Canvas, Graph & DevTools` | `Unbound Native` | `code_block.rs` |
| `CodeEditor` | CodeEditor | `Canvas, Graph & DevTools` | `Unbound Native` | `code_editor.rs` |
| `CommandPalette` | CommandPalette | `Menus & Toolbars` | `Unbound Native` | `command_palette.rs` |
| `CurveEditor` | CurveEditor | `Canvas, Graph & DevTools` | `Unbound Native` | `curve_editor.rs` |
| `DateRangePicker` | DateRangePicker | `Date & Time` | `Unbound Native` | `date_range_picker.rs` |
| `Divider` | Divider | `Layout & Containers` | `Unbound Native` | `divider.rs` |
| `Dock` | Dock | `Layout & Containers` | `Unbound Native` | `dock.rs` |
| `EmptyState` | EmptyState | `Layout & Containers` | `Unbound Native` | `hover_card.rs` |
| `FileDrop` | FileDrop | `Text & Form` | `Unbound Native` | `file_drop.rs` |
| `Gizmo` | Gizmo | `Canvas, Graph & DevTools` | `Unbound Native` | `gizmo.rs` |
| `GradientEditor` | GradientEditor | `Canvas, Graph & DevTools` | `Unbound Native` | `curve_editor.rs` |
| `HotkeyInput` | HotkeyInput | `Text & Form` | `Unbound Native` | `hotkey_input.rs` |
| `Minimap` | Minimap | `Canvas, Graph & DevTools` | `Unbound Native` | `minimap.rs` |
| `NinePatch` | NinePatch | `Layout & Containers` | `Unbound Native` | `image.rs` |
| `NodeGraph` | NodeGraph | `Canvas, Graph & DevTools` | `Unbound Native` | `node_graph.rs` |
| `NotificationCenter` | NotificationCenter | `Dialogs & Overlays` | `Unbound Native` | `notification_center.rs` |
| `Overlay` | Overlay | `Dialogs & Overlays` | `Unbound Native` | `overlay.rs` |
| `PinInput` | PinInput | `Text & Form` | `Unbound Native` | `pin_input.rs` |
| `PipelineView` | PipelineView | `Collections & Data` | `Unbound Native` | `pipeline_view.rs` |
| `Popconfirm` | Popconfirm | `Dialogs & Overlays` | `Unbound Native` | `popconfirm.rs` |
| `PropertyGrid` | PropertyGrid | `Text & Form` | `Unbound Native` | `property_grid.rs` |
| `QueryBuilder` | QueryBuilder | `Text & Form` | `Unbound Native` | `query_builder.rs` |
| `Ruler` | Ruler | `Canvas, Graph & DevTools` | `Unbound Native` | `ruler.rs` |
| `ShortcutBar` | ShortcutBar | `Menus & Toolbars` | `Unbound Native` | `shortcut_bar.rs` |
| `ShortcutManager` | ShortcutManager | `Menus & Toolbars` | `Unbound Native` | `shortcut_manager.rs` |
| `StatusBar` | StatusBar | `Menus & Toolbars` | `Unbound Native` | `toolbar.rs` |
| `Stepper` | Stepper | `Basic Input` | `Unbound Native` | `stepper.rs` |
| `TaskHud` | TaskHud | `Status, Media & Scrolling` | `Unbound Native` | `task_hud.rs` |
| `TerminalView` | TerminalView | `Canvas, Graph & DevTools` | `Unbound Native` | `terminal_view.rs` |
| `Timeline` | Timeline | `Collections & Data` | `Unbound Native` | `timeline.rs` |
| `TimelineTrack` | TimelineTrack | `Canvas, Graph & DevTools` | `Unbound Native` | `timeline_track.rs` |
| `Tour` | Tour | `Dialogs & Overlays` | `Unbound Native` | `tour.rs` |
| `Transfer` | Transfer | `Text & Form` | `Unbound Native` | `transfer.rs` |
| `TreeTable` | TreeTable | `Collections & Data` | `Unbound Native` | `tree_table.rs` |
| `Watermark` | Watermark | `Layout & Containers` | `Unbound Native` | `watermark.rs` |
| `Viewport3D` | Viewport3D | `Canvas, Graph & DevTools` | `Unbound Native` | `viewport_3d.rs` |

## 五、未实现生态扩充路线图（`ControlRoadmap` · 共 38 项）

### 5.1 T1 · Microsoft WinUI 3 官方未覆盖 / 扩展控件（14 项）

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

### 5.2 T2 · Windows Community Toolkit 8.x & Labs（12 项）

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

### 5.3 T3 · 主流开源社区项目标杆控件（12 项）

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

