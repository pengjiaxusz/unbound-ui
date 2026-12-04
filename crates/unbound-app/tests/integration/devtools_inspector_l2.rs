//! Chrome 风格可视化 UI DevTools L2 无头交互回归测试套件（Spec #613 / 工单 #665）。
//!
//! 仅验证外部可观测行为，覆盖全部架构红线：
//! 1. 热键解耦：`F12` / `Ctrl+Shift+I` 独占 DevTools，`F9` 独占 `PerformanceMonitor`；
//! 2. Pick 模式拾取与防穿透、零自拾取（含配对 `pointer_up` 吞噬）；
//! 3. DevTools 抽屉面板完全阻断底层按钮点击与滚轮事件穿透；
//! 4. 面板完整交互：搜索框焦点与键盘隔离、祖先路径保留与清空恢复、树折叠/展开/悬停/选中、
//!    四详情 Tab 切换、源码位置复制、违规项点击跳转、停靠切换与拖拽调宽；
//! 5. ADR-0071 零自激重绘：含几何违规节点并开启 DevTools 后，连续静置 5 帧保持 `DirtyFlags::NONE`。

use unbound_abi::{Dim, Edges, NodeFlags, RawNodeDesc};
use unbound_app::testing::{HeadlessTestHarness, InteractionDriver};
use unbound_app::{
    AppContext, AppEvent, AppKey, AppRuntime, Application, DirtyFlags, EventOutcome, Modifiers,
    ViewBuilder,
};
use unbound_input::PointerButton;
use unbound_math::{Rect, Vec2};
use unbound_widgets::{
    devtools_copy_source_key, devtools_dock_toggle_key, devtools_resize_handle_key,
    devtools_search_box_key, devtools_tab_key, devtools_tree_row_key, devtools_tree_toggle_key,
    devtools_violation_row_key, is_devtools_key, ButtonDesc, ButtonVariant, DevToolsDockSide,
    DevToolsTab, ScrollPersistence, ScrollableArea,
};

const ROOT_KEY: u64 = 1000;
const LEFT_SECTION_KEY: u64 = 1100;
const TARGET_BTN_KEY: u64 = 1101;
const SIBLING_BTN_KEY: u64 = 1102;
const TINY_VIOLATION_KEY: u64 = 1103;
const RIGHT_PANEL_AREA_KEY: u64 = 1200;
const RIGHT_BTN_KEY: u64 = 1201;
const RIGHT_SCROLL_KEY: u64 = 1202;

/// DevTools L2 回归测试共用应用状态。
#[derive(Default)]
struct DevToolsProbeState {
    left_clicks: u32,
    right_clicks: u32,
    wheel_events: u32,
    received_keys: Vec<AppKey>,
    received_texts: Vec<String>,
}

/// 构造包含左侧交互按钮、右侧可滚动区/按钮与可选几何违规节点的测试应用。
struct DevToolsProbeApp {
    include_violation: bool,
}

impl DevToolsProbeApp {
    const fn new(include_violation: bool) -> Self {
        Self { include_violation }
    }
}

impl Application for DevToolsProbeApp {
    type State = DevToolsProbeState;

    fn init(&mut self, _ctx: &mut AppContext) -> Self::State {
        DevToolsProbeState::default()
    }

    fn reduce(
        &mut self,
        state: &mut Self::State,
        event: AppEvent,
        _ctx: &mut AppContext,
    ) -> EventOutcome {
        match event {
            AppEvent::Click { node, .. } if node == TARGET_BTN_KEY => {
                state.left_clicks += 1;
                EventOutcome::new(DirtyFlags::PAINT)
            }
            AppEvent::Click { node, .. } if node == RIGHT_BTN_KEY => {
                state.right_clicks += 1;
                EventOutcome::new(DirtyFlags::PAINT)
            }
            AppEvent::Wheel { .. } => {
                state.wheel_events += 1;
                EventOutcome::new(DirtyFlags::PAINT)
            }
            AppEvent::Key { key, pressed, .. } if pressed => {
                state.received_keys.push(key);
                EventOutcome::new(DirtyFlags::NONE)
            }
            AppEvent::Text { text } => {
                state.received_texts.push(text);
                EventOutcome::new(DirtyFlags::NONE)
            }
            _ => EventOutcome::new(DirtyFlags::NONE),
        }
    }

    fn view(&mut self, _state: &Self::State, view: &mut ViewBuilder<'_>) {
        view.container(
            ROOT_KEY,
            RawNodeDesc::container()
                .row()
                .width(Dim::px(1280.0))
                .height(Dim::px(800.0)),
            |root| {
                // 左侧区域：嵌套分组 + 目标按钮 + 兄弟按钮 + 可选几何违规节点（6x6 触控目标过小）。
                root.container(
                    LEFT_SECTION_KEY,
                    RawNodeDesc::container()
                        .column()
                        .width(Dim::px(640.0))
                        .height(Dim::px(800.0))
                        .padding(Edges::all(24.0))
                        .gap(16.0),
                    |left| {
                        left.button(
                            TARGET_BTN_KEY,
                            ButtonDesc::label("TargetAction").variant(ButtonVariant::Primary),
                        );
                        left.button(
                            SIBLING_BTN_KEY,
                            ButtonDesc::label("OtherAction").variant(ButtonVariant::Secondary),
                        );
                        if self.include_violation {
                            left.container(
                                TINY_VIOLATION_KEY,
                                RawNodeDesc::container()
                                    .size(6.0, 6.0)
                                    .flags(NodeFlags::INTERACTIVE),
                                |_| {},
                            );
                        }
                    },
                );

                // 右侧区域：刻意布置在默认右侧 DevTools 抽屉（宽度 380px，x >= 900）覆盖范围内。
                root.container(
                    RIGHT_PANEL_AREA_KEY,
                    RawNodeDesc::container()
                        .column()
                        .width(Dim::px(640.0))
                        .height(Dim::px(800.0))
                        .padding(Edges::ltrb(320.0, 40.0, 40.0, 40.0))
                        .gap(20.0),
                    |right| {
                        right.button(
                            RIGHT_BTN_KEY,
                            ButtonDesc::label("CoveredRightButton").variant(ButtonVariant::Primary),
                        );
                        // 注册右侧瞬态可滚动区域（显式遵循 ADR-0062）。
                        right.register_scroll_area(ScrollableArea::vertical(
                            RIGHT_SCROLL_KEY,
                            Rect::new(920.0, 120.0, 320.0, 520.0),
                            2400.0,
                            ScrollPersistence::Ephemeral,
                        ));
                    },
                );
            },
        );
    }
}

/// 构造 `Ctrl+Shift` 修饰键组合。
const fn ctrl_shift() -> Modifiers {
    Modifiers {
        ctrl: true,
        shift: true,
        alt: false,
        meta: false,
    }
}

/// 在最近一帧 DevTools 快照中查找指定节点键对应的 `snapshot.nodes` 下标。
fn devtools_node_index<A: Application>(rt: &AppRuntime<A>, node_key: u64) -> usize {
    rt.inspector()
        .last_snapshot()
        .expect("DevTools snapshot must exist")
        .nodes
        .iter()
        .position(|n| n.key == node_key)
        .unwrap_or_else(|| panic!("expected node key {node_key} in DevTools snapshot"))
}

/// 在当前帧的命中区域表中查找指定 DevTools 热区键的可点击中心点（自动避开裁剪区外侧）。
fn devtools_hit_center<A: Application>(rt: &AppRuntime<A>, key: u64) -> Vec2 {
    let region = rt
        .router()
        .regions()
        .iter()
        .rev()
        .find(|r| r.node == key)
        .unwrap_or_else(|| panic!("expected devtools hit region for key {key:#x}"));
    if let Some(clip) = region.clip {
        let min_x = region.bounds.origin.x.max(clip.rect.origin.x);
        let min_y = region.bounds.origin.y.max(clip.rect.origin.y);
        let max_x = region.bounds.max().x.min(clip.rect.max().x);
        let max_y = region.bounds.max().y.min(clip.rect.max().y);
        assert!(
            max_x > min_x && max_y > min_y,
            "devtools hit region {key:#x} is completely clipped out: bounds={:?}, clip={:?}",
            region.bounds,
            clip.rect
        );
        Vec2::new((min_x + max_x) * 0.5, (min_y + max_y) * 0.5)
    } else {
        region.bounds.center()
    }
}

#[test]
fn devtools_hotkeys_decoupled_from_performance_monitor() {
    let mut harness = HeadlessTestHarness::new(DevToolsProbeApp::new(false), 1280, 800);
    harness.step_frames(1, 1.0 / 60.0);

    assert!(!harness.runtime().inspector().enabled());
    assert!(!harness.runtime().is_performance_monitor_active());

    // 1. F12 仅开启/关闭 DevTools，PerformanceMonitor 始终保持关闭。
    harness.key_tap(AppKey::F(12), Modifiers::default());
    harness.step_frames(1, 1.0 / 60.0);
    assert!(harness.runtime().inspector().enabled());
    assert!(!harness.runtime().is_performance_monitor_active());

    harness.key_tap(AppKey::F(12), Modifiers::default());
    harness.step_frames(1, 1.0 / 60.0);
    assert!(!harness.runtime().inspector().enabled());
    assert!(!harness.runtime().is_performance_monitor_active());

    // 2. Ctrl+Shift+I 可切换 DevTools，且同样不触发 PerformanceMonitor。
    harness.key_tap(AppKey::Character('i'), ctrl_shift());
    harness.step_frames(1, 1.0 / 60.0);
    assert!(harness.runtime().inspector().enabled());
    assert!(!harness.runtime().is_performance_monitor_active());

    harness.key_tap(AppKey::Character('I'), ctrl_shift());
    harness.step_frames(1, 1.0 / 60.0);
    assert!(!harness.runtime().inspector().enabled());
    assert!(!harness.runtime().is_performance_monitor_active());

    // 3. F9 仅开启/关闭 PerformanceMonitor，DevTools 始终保持关闭。
    harness.key_tap(AppKey::F(9), Modifiers::default());
    harness.step_frames(1, 1.0 / 60.0);
    assert!(harness.runtime().is_performance_monitor_active());
    assert!(!harness.runtime().inspector().enabled());

    harness.key_tap(AppKey::F(9), Modifiers::default());
    harness.step_frames(1, 1.0 / 60.0);
    assert!(!harness.runtime().is_performance_monitor_active());
    assert!(!harness.runtime().inspector().enabled());
}

#[test]
fn devtools_pick_mode_selects_without_passthrough_or_self_pick() {
    let mut harness = HeadlessTestHarness::new(DevToolsProbeApp::new(false), 1280, 800);
    harness.step_frames(1, 1.0 / 60.0);

    let btn_rect = harness
        .runtime()
        .widget_rect(TARGET_BTN_KEY)
        .expect("target button rect must be laid out");
    let btn_center = btn_rect.center();

    // Ctrl+Shift+C 自动打开 DevTools 并进入 Pick 模式。
    harness.key_tap(AppKey::Character('c'), ctrl_shift());
    harness.step_frames(1, 1.0 / 60.0);
    assert!(harness.runtime().inspector().enabled());
    assert!(harness.runtime().devtools_state().pick_mode);

    // 1. 鼠标悬停到页面左侧按钮：inspector().picked() 必须命中该按钮。
    let _ = harness.runtime_mut().pointer_move(btn_center);
    harness.step_frames(1, 1.0 / 60.0);
    let picked = harness
        .runtime()
        .inspector()
        .picked()
        .expect("pick mode hover must report target button");
    assert_eq!(picked.key, TARGET_BTN_KEY);

    // 2. 鼠标悬停到右侧 DevTools 面板：严禁自拾取（不得命中 DEVTOOLS_KEY_BASE）。
    let panel_rect = harness
        .runtime()
        .devtools_state()
        .panel_rect(Vec2::new(1280.0, 800.0));
    let _ = harness.runtime_mut().pointer_move(panel_rect.center());
    harness.step_frames(1, 1.0 / 60.0);
    if let Some(panel_picked) = harness.runtime().inspector().picked() {
        assert!(
            !is_devtools_key(panel_picked.key),
            "DevTools must never self-pick its own panel node: {:#x}",
            panel_picked.key
        );
    }

    // 3. 鼠标回到按钮并执行完整 pointer_down + pointer_up：锁定选中、退出 Pick 且底层零穿透。
    let _ = harness.runtime_mut().pointer_move(btn_center);
    let _ = harness
        .runtime_mut()
        .pointer_down(btn_center, PointerButton::Left);
    let _ = harness
        .runtime_mut()
        .pointer_up(btn_center, PointerButton::Left);
    harness.step_frames(1, 1.0 / 60.0);

    assert_eq!(
        harness.runtime().devtools_state().selected_key,
        Some(TARGET_BTN_KEY)
    );
    assert!(!harness.runtime().devtools_state().pick_mode);
    assert_eq!(
        harness.runtime().state().left_clicks,
        0,
        "Pick click must be fully consumed without triggering underlying button"
    );
}

#[test]
fn devtools_panel_blocks_click_and_wheel_passthrough() {
    let mut harness = HeadlessTestHarness::new(DevToolsProbeApp::new(false), 1280, 800);
    harness.step_frames(1, 1.0 / 60.0);

    let right_btn_rect = harness
        .runtime()
        .widget_rect(RIGHT_BTN_KEY)
        .expect("right button rect must exist");
    let right_btn_center = right_btn_rect.center();

    // 按 F12 打开右侧 DevTools 抽屉覆盖右侧按钮与可滚动容器。
    harness.key_tap(AppKey::F(12), Modifiers::default());
    harness.step_frames(1, 1.0 / 60.0);

    let panel_rect = harness
        .runtime()
        .devtools_state()
        .panel_rect(Vec2::new(1280.0, 800.0));
    assert!(
        panel_rect.contains_point(right_btn_center),
        "right button center {right_btn_center:?} must be covered by DevTools panel {panel_rect:?}"
    );

    let scroll_before = harness.runtime().context().scroll_offset(RIGHT_SCROLL_KEY);

    // 点击被面板覆盖的右侧按钮位置，并在右侧滚动区域上方滚动滚轮。
    harness.click(right_btn_center);
    let wheel_pos = Vec2::new(panel_rect.center().x, 300.0);
    harness.wheel(wheel_pos, Vec2::new(0.0, 120.0));
    harness.step_frames(1, 1.0 / 60.0);

    assert_eq!(
        harness.runtime().state().right_clicks,
        0,
        "clicks on DevTools panel must not pass through to underlying button"
    );
    assert_eq!(
        harness.runtime().state().wheel_events,
        0,
        "wheel events over DevTools panel must not pass through to underlying app"
    );
    assert_eq!(
        harness.runtime().context().scroll_offset(RIGHT_SCROLL_KEY),
        scroll_before,
        "underlying scroll container offset must remain unchanged"
    );
}

#[test]
fn devtools_panel_tree_tabs_search_and_keyboard_isolation() {
    let mut harness = HeadlessTestHarness::new(DevToolsProbeApp::new(true), 1280, 800);
    harness.runtime_mut().enable_debug_sanitizers(true);
    harness.step_frames(1, 1.0 / 60.0);

    // 打开 DevTools 面板。
    harness.key_tap(AppKey::F(12), Modifiers::default());
    harness.step_frames(1, 1.0 / 60.0);
    assert!(harness.runtime().inspector().enabled());

    // 确认初始违规体检已捕获 6x6 违规节点。
    assert!(
        !harness.runtime().inspector().violations().is_empty(),
        "6x6 interactive node must produce at least one violation"
    );
    let expected_violation_node = harness.runtime().inspector().violations()[0].node;

    // 预先展开应用根节点 ROOT_KEY（其位于世界隐式根节点下方），再展开 LEFT_SECTION_KEY，
    // 便于验证搜索过滤与清空搜索词后无损恢复展开态。
    if !harness
        .runtime()
        .devtools_state()
        .expanded_keys
        .contains(&ROOT_KEY)
    {
        let root_idx = devtools_node_index(harness.runtime(), ROOT_KEY);
        let root_toggle =
            devtools_hit_center(harness.runtime(), devtools_tree_toggle_key(root_idx));
        harness.click(root_toggle);
        harness.step_frames(1, 1.0 / 60.0);
    }
    if !harness
        .runtime()
        .devtools_state()
        .expanded_keys
        .contains(&LEFT_SECTION_KEY)
    {
        let section_idx = devtools_node_index(harness.runtime(), LEFT_SECTION_KEY);
        let section_toggle =
            devtools_hit_center(harness.runtime(), devtools_tree_toggle_key(section_idx));
        harness.click(section_toggle);
        harness.step_frames(1, 1.0 / 60.0);
    }

    // 1. 搜索框聚焦、文本过滤、祖先路径保留、Backspace/Esc 与键盘隔离。
    let search_pos = devtools_hit_center(harness.runtime(), devtools_search_box_key());
    harness.click(search_pos);
    harness.step_frames(1, 1.0 / 60.0);
    assert!(harness.runtime().devtools_state().search_focused);

    let keys_before = harness.runtime().state().received_keys.len();
    let texts_before = harness.runtime().state().received_texts.len();

    harness.text_input("target");
    harness.step_frames(1, 1.0 / 60.0);
    assert_eq!(harness.runtime().devtools_state().search_query, "target");
    assert_eq!(
        harness.runtime().state().received_keys.len(),
        keys_before,
        "underlying app must receive zero key events while search box is focused"
    );
    assert_eq!(
        harness.runtime().state().received_texts.len(),
        texts_before,
        "underlying app must receive zero text events while search box is focused"
    );

    {
        let snap = harness
            .runtime()
            .inspector()
            .last_snapshot()
            .expect("DevTools snapshot must exist");
        let visible = harness
            .runtime()
            .devtools_state()
            .visible_tree_rows(&snap.nodes);
        let visible_keys: Vec<u64> = visible.iter().map(|n| n.key).collect();
        assert!(
            visible_keys.contains(&TARGET_BTN_KEY),
            "filtered rows must include matched target node: {visible_keys:?}"
        );
        assert!(
            visible_keys.contains(&LEFT_SECTION_KEY) && visible_keys.contains(&ROOT_KEY),
            "filtered rows must preserve ancestor path: {visible_keys:?}"
        );
        assert!(
            !visible_keys.contains(&SIBLING_BTN_KEY),
            "non-matching sibling node must be filtered out: {visible_keys:?}"
        );
    }

    // 连续按 Backspace 清空搜索词，验证键盘不泄漏且清空后恢复原展开态。
    for _ in 0..6 {
        harness.key_tap(AppKey::Backspace, Modifiers::default());
    }
    harness.step_frames(1, 1.0 / 60.0);
    assert!(harness.runtime().devtools_state().search_query.is_empty());
    {
        let snap = harness.runtime().inspector().last_snapshot().unwrap();
        let visible = harness
            .runtime()
            .devtools_state()
            .visible_tree_rows(&snap.nodes);
        assert!(
            visible.iter().any(|n| n.key == SIBLING_BTN_KEY),
            "clearing search query must restore expanded tree including SIBLING_BTN_KEY"
        );
    }

    // 按 Esc 退出搜索聚焦，不关闭 DevTools，也不泄漏给底层应用。
    harness.key_tap(AppKey::Escape, Modifiers::default());
    harness.step_frames(1, 1.0 / 60.0);
    assert!(!harness.runtime().devtools_state().search_focused);
    assert!(harness.runtime().inspector().enabled());
    assert_eq!(harness.runtime().state().received_keys.len(), keys_before);
    assert_eq!(harness.runtime().state().received_texts.len(), texts_before);

    // 确认清空搜索词后，先展开 LEFT_SECTION_KEY（若默认仅展开根节点），再测试折叠/展开/悬停/选中。
    let section_idx = devtools_node_index(harness.runtime(), LEFT_SECTION_KEY);
    let section_toggle =
        devtools_hit_center(harness.runtime(), devtools_tree_toggle_key(section_idx));
    let initially_expanded = harness
        .runtime()
        .devtools_state()
        .expanded_keys
        .contains(&LEFT_SECTION_KEY);
    if !initially_expanded {
        harness.click(section_toggle);
        harness.step_frames(1, 1.0 / 60.0);
    }
    assert!(
        harness
            .runtime()
            .devtools_state()
            .expanded_keys
            .contains(&LEFT_SECTION_KEY),
        "LEFT_SECTION_KEY must be expanded before collapse test"
    );

    // 2. 点击树节点折叠/展开按钮，验证子行隐藏与恢复。
    let section_idx = devtools_node_index(harness.runtime(), LEFT_SECTION_KEY);
    let toggle_pos = devtools_hit_center(harness.runtime(), devtools_tree_toggle_key(section_idx));
    harness.click(toggle_pos);
    harness.step_frames(1, 1.0 / 60.0);
    assert!(!harness
        .runtime()
        .devtools_state()
        .expanded_keys
        .contains(&LEFT_SECTION_KEY));
    {
        let snap = harness.runtime().inspector().last_snapshot().unwrap();
        let visible = harness
            .runtime()
            .devtools_state()
            .visible_tree_rows(&snap.nodes);
        assert!(
            !visible.iter().any(|n| n.key == TARGET_BTN_KEY),
            "collapsed section must hide child TARGET_BTN_KEY"
        );
    }

    // 再次点击展开按钮恢复子节点可见。
    let section_idx = devtools_node_index(harness.runtime(), LEFT_SECTION_KEY);
    let toggle_pos = devtools_hit_center(harness.runtime(), devtools_tree_toggle_key(section_idx));
    harness.click(toggle_pos);
    harness.step_frames(1, 1.0 / 60.0);
    assert!(harness
        .runtime()
        .devtools_state()
        .expanded_keys
        .contains(&LEFT_SECTION_KEY));

    // 悬停树行更新 hovered_tree_key，点击树行切换 selected_key。
    let target_idx = devtools_node_index(harness.runtime(), TARGET_BTN_KEY);
    let row_pos = devtools_hit_center(harness.runtime(), devtools_tree_row_key(target_idx));
    let _ = harness.runtime_mut().pointer_move(row_pos);
    harness.step_frames(1, 1.0 / 60.0);
    assert_eq!(
        harness.runtime().devtools_state().hovered_tree_key,
        Some(TARGET_BTN_KEY)
    );

    harness.click(row_pos);
    harness.step_frames(1, 1.0 / 60.0);
    assert_eq!(
        harness.runtime().devtools_state().selected_key,
        Some(TARGET_BTN_KEY)
    );

    // 3. 依次点击 4 个详情 Tab 验证 active_tab 切换。
    for tab in [
        DevToolsTab::A11y,
        DevToolsTab::EventsAndHealth,
        DevToolsTab::Perf,
        DevToolsTab::StylesAndLayout,
    ] {
        let tab_pos = devtools_hit_center(harness.runtime(), devtools_tab_key(tab));
        harness.click(tab_pos);
        harness.step_frames(1, 1.0 / 60.0);
        assert_eq!(harness.runtime().devtools_state().active_tab, tab);
    }

    // 4. 在 StylesAndLayout 点击 CopySourceButton 验证 last_copied_source 与剪贴板写入非空定位。
    let copy_pos = devtools_hit_center(harness.runtime(), devtools_copy_source_key());
    harness.click(copy_pos);
    harness.step_frames(1, 1.0 / 60.0);
    let copied = harness
        .runtime()
        .devtools_state()
        .last_copied_source
        .clone()
        .expect("CopySourceButton must populate last_copied_source");
    assert!(
        !copied.trim().is_empty(),
        "copied source location must not be empty"
    );
    if let Some(clip) = harness.runtime().context().clipboard_get() {
        assert_eq!(clip, copied);
    }

    // 5. 切到 EventsAndHealth 并点击违规项，验证选中节点跳转到对应违规节点。
    let events_tab_pos = devtools_hit_center(
        harness.runtime(),
        devtools_tab_key(DevToolsTab::EventsAndHealth),
    );
    harness.click(events_tab_pos);
    harness.step_frames(1, 1.0 / 60.0);
    let violation_pos = devtools_hit_center(harness.runtime(), devtools_violation_row_key(0));
    harness.click(violation_pos);
    harness.step_frames(1, 1.0 / 60.0);
    assert_eq!(
        harness.runtime().devtools_state().selected_key,
        Some(expected_violation_node)
    );

    // 6. 点击 DockToggleButton 验证 Right <-> Bottom 切换。
    assert_eq!(
        harness.runtime().devtools_state().dock,
        DevToolsDockSide::Right
    );
    let dock_pos = devtools_hit_center(harness.runtime(), devtools_dock_toggle_key());
    harness.click(dock_pos);
    harness.step_frames(1, 1.0 / 60.0);
    assert_eq!(
        harness.runtime().devtools_state().dock,
        DevToolsDockSide::Bottom
    );

    let dock_pos = devtools_hit_center(harness.runtime(), devtools_dock_toggle_key());
    harness.click(dock_pos);
    harness.step_frames(1, 1.0 / 60.0);
    assert_eq!(
        harness.runtime().devtools_state().dock,
        DevToolsDockSide::Right
    );

    // 7. 拖拽 ResizeHandle 验证 panel_size 变化。
    let size_before = harness.runtime().devtools_state().panel_size;
    let handle_pos = devtools_hit_center(harness.runtime(), devtools_resize_handle_key());
    let drag_target = Vec2::new(handle_pos.x - 64.0, handle_pos.y);
    harness.drag(handle_pos, drag_target, 6);
    harness.step_frames(1, 1.0 / 60.0);
    assert!(
        harness.runtime().devtools_state().panel_size > size_before + 20.0,
        "dragging right-dock resize handle leftward must widen panel: before={size_before}, after={}",
        harness.runtime().devtools_state().panel_size
    );
}

#[test]
fn devtools_zero_self_triggered_redraw_even_with_violations() {
    let mut rt = AppRuntime::new(DevToolsProbeApp::new(true), Vec2::new(1280.0, 800.0));
    rt.enable_debug_sanitizers(true);
    let _ = rt.frame(0.0);

    // 按 F12 打开 DevTools 并渲染稳定帧。
    rt.key_tap(AppKey::F(12), Modifiers::default());
    let _ = rt.frame(1.0 / 60.0);
    let _ = rt.frame(1.0 / 60.0);

    assert!(rt.inspector().enabled());
    assert!(
        !rt.inspector().violations().is_empty(),
        "violation must be present to verify static highlight does not self-trigger redraws"
    );

    // 连续静置 5 帧，断言零自激重绘（ADR-0071）。
    for idx in 0..5 {
        let tick_dirty = rt.tick(1.0 / 60.0);
        assert_eq!(
            tick_dirty,
            DirtyFlags::NONE,
            "idle tick #{idx} with DevTools + violations must not dirty the frame"
        );
        assert_eq!(
            rt.dirty(),
            DirtyFlags::NONE,
            "runtime dirty flags must remain NONE on idle frame #{idx}"
        );
    }
}

#[test]
fn devtools_policy_gates_hotkeys_and_shift_right_click_inspect() {
    let mut rt = AppRuntime::new(DevToolsProbeApp::new(false), Vec2::new(1280.0, 800.0));
    let _ = rt.frame(0.0);

    let shift_mods = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    let ctrl_shift_mods = Modifiers {
        ctrl: true,
        shift: true,
        ..Modifiers::default()
    };

    // 默认策略为 Enabled：Shift+右键直接开启 DevTools 并锁定命中节点。
    assert_eq!(rt.devtools_policy(), unbound_app::DevToolsPolicy::Enabled);
    let btn_rect = rt.widget_rect(TARGET_BTN_KEY).expect("target button rect");
    let center = btn_rect.center();
    rt.key(AppKey::Character('\0'), false, shift_mods);
    rt.pointer_down(center, PointerButton::Right);
    let _ = rt.frame(1.0 / 60.0);
    assert!(
        rt.inspector().enabled(),
        "Shift+RightClick under Enabled policy must open DevTools"
    );
    assert_eq!(
        rt.devtools_state().selected_key,
        Some(TARGET_BTN_KEY),
        "Shift+RightClick must directly select element under cursor"
    );

    // 切换为 Disabled：自动关闭 DevTools 且 F12 / Ctrl+Shift+C / Shift+右键均失效。
    rt.set_devtools_policy(unbound_app::DevToolsPolicy::Disabled);
    assert!(!rt.inspector().enabled());
    rt.key_tap(AppKey::F(12), Modifiers::default());
    assert!(!rt.inspector().enabled());
    rt.key_tap(AppKey::Character('c'), ctrl_shift_mods);
    assert!(!rt.inspector().enabled());
    rt.key(AppKey::Character('\0'), false, shift_mods);
    rt.pointer_down(center, PointerButton::Right);
    assert!(!rt.inspector().enabled());

    // 切换为 HotkeyOnly：热键与 Shift+右键恢复，但不向普通上下文菜单注入项。
    rt.set_devtools_policy(unbound_app::DevToolsPolicy::HotkeyOnly);
    assert!(!rt.devtools_policy().injects_context_menu_item());
    rt.key_tap(AppKey::F(12), Modifiers::default());
    assert!(rt.inspector().enabled());
}

#[test]
fn devtools_breadcrumb_and_copy_summary_work_end_to_end() {
    let mut rt = AppRuntime::new(DevToolsProbeApp::new(false), Vec2::new(1280.0, 800.0));
    let _ = rt.frame(0.0);

    let btn_rect = rt.widget_rect(TARGET_BTN_KEY).expect("target button rect");
    let picked = rt.inspect_at(btn_rect.center());
    assert_eq!(picked, Some(TARGET_BTN_KEY));
    let _ = rt.frame(1.0 / 60.0);

    // 点击 CopySummaryButton：写入紧凑诊断摘要并回填 last_copied_summary。
    let summary_hit = devtools_hit_center(&rt, unbound_widgets::devtools_copy_summary_key());
    rt.pointer_down(summary_hit, PointerButton::Left);
    rt.pointer_up(summary_hit, PointerButton::Left);
    let _ = rt.frame(1.0 / 60.0);
    let summary = rt
        .devtools_state()
        .last_copied_summary
        .as_deref()
        .expect("last_copied_summary must be populated");
    assert!(summary.contains("rect="));
    assert!(summary.contains("primitives="));

    // 底栏必须产出祖先面包屑热区，点击根面包屑可将选中切换到根节点。
    let root_crumb = devtools_hit_center(&rt, unbound_widgets::devtools_breadcrumb_node_key(0));
    rt.pointer_down(root_crumb, PointerButton::Left);
    rt.pointer_up(root_crumb, PointerButton::Left);
    let _ = rt.frame(1.0 / 60.0);
    let root_key = rt.inspector().last_snapshot().expect("snapshot").nodes[0].key;
    assert_eq!(rt.devtools_state().selected_key, Some(root_key));
}

#[test]
fn devtools_fallback_projected_tree_populates_non_world_views() {
    struct RawSceneOnlyApp;

    impl Application for RawSceneOnlyApp {
        type State = ();

        fn init(&mut self, _ctx: &mut AppContext) -> Self::State {}

        fn reduce(
            &mut self,
            _state: &mut Self::State,
            _event: AppEvent,
            _ctx: &mut AppContext,
        ) -> EventOutcome {
            EventOutcome::new(DirtyFlags::NONE)
        }

        fn view(&mut self, _state: &Self::State, view: &mut ViewBuilder<'_>) {
            let collector = view.collector();
            collector.regions.push(unbound_input::HitRegion::new(
                0xABCD_0001,
                0,
                10,
                Rect::new(40.0, 60.0, 120.0, 36.0),
            ));
            collector.semantics.reset(1);
            collector.semantics.upsert(
                1,
                unbound_a11y::A11yNode::new(
                    accesskit::Role::Window,
                    "RawWindow",
                    Rect::new(0.0, 0.0, 800.0, 600.0),
                ),
            );
            collector.semantics.upsert(
                0xABCD_0001,
                unbound_a11y::A11yNode::new(
                    accesskit::Role::Button,
                    "ProjectedButton",
                    Rect::new(40.0, 60.0, 120.0, 36.0),
                ),
            );
            collector.semantics.set_children(1, &[0xABCD_0001]);
        }
    }

    let mut rt = AppRuntime::new(RawSceneOnlyApp, Vec2::new(800.0, 600.0));
    let _ = rt.frame(0.0);
    let picked = rt.inspect_at(Vec2::new(80.0, 75.0));
    assert_eq!(picked, Some(0xABCD_0001));
    let _ = rt.frame(1.0 / 60.0);

    let snap = rt.inspector().last_snapshot().expect("fallback snapshot");
    assert!(
        snap.nodes.len() >= 2,
        "fallback projected tree must expose semantics/region nodes, got {}",
        snap.nodes.len()
    );
    let detail = snap.selected.as_ref().expect("projected selected detail");
    assert_eq!(detail.key, 0xABCD_0001);
    assert_eq!(detail.label, "ProjectedButton");
}

#[test]
fn devtools_resize_and_splitter_cursors_stay_stable_across_redraw_frames() {
    use unbound_input::CursorKind;
    use unbound_widgets::{
        compute_panel_layout, devtools_pick_button_key, devtools_splitter_handle_key,
    };

    let viewport = Vec2::new(1280.0, 800.0);
    let mut rt = AppRuntime::new(DevToolsProbeApp::new(false), viewport);
    let _ = rt.frame(0.0);

    // 1. 先将鼠标移至带 `CursorKind::Pointer` 的宿主交互按钮，模拟用户从宿主区进入面板前状态。
    let btn_rect = rt
        .widget_rect(TARGET_BTN_KEY)
        .expect("TARGET_BTN_KEY must have a layout rect");
    let btn_center = btn_rect.center();
    rt.pointer_move(btn_center);
    let _ = rt.frame(1.0 / 60.0);
    assert_eq!(
        rt.cursor(),
        CursorKind::Pointer,
        "hovering host interactive button must resolve to Pointer"
    );

    // 2. 开启 DevTools（默认右侧停靠），渲染一帧以生成面板全部热区。
    rt.set_inspector_enabled(true);
    let _ = rt.frame(1.0 / 60.0);

    // 3. 移入外边缘调宽手柄，连续执行多轮重绘帧（每帧触发 router.set_regions + sync_router_context），
    //    断言每帧前后光标均稳定为 ResizeEastWest，绝不闪回宿主按钮的 Pointer。
    let resize_pos = devtools_hit_center(&rt, devtools_resize_handle_key());
    rt.pointer_move(resize_pos);
    assert_eq!(rt.cursor(), CursorKind::ResizeEastWest);
    for step in 0..5 {
        let _ = rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.cursor(),
            CursorKind::ResizeEastWest,
            "resize handle cursor flickered on frame {step}"
        );
        // 模拟在手柄上微动 0.5px 触发下一轮移动与重绘。
        rt.pointer_move(Vec2::new(resize_pos.x, resize_pos.y + (step as f32) * 0.5));
        assert_eq!(rt.cursor(), CursorKind::ResizeEastWest);
    }

    // 4. 移入内部树/详情分隔条，连续多轮重绘断言始终稳定为 ResizeNorthSouth。
    let splitter_pos = devtools_hit_center(&rt, devtools_splitter_handle_key());
    rt.pointer_move(splitter_pos);
    assert_eq!(rt.cursor(), CursorKind::ResizeNorthSouth);
    for step in 0..5 {
        let _ = rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.cursor(),
            CursorKind::ResizeNorthSouth,
            "splitter handle cursor flickered on frame {step}"
        );
    }

    // 5. 移入面板空白区（底层右侧按钮在其正下方），连续重绘断言稳定为 Default，不被底层 Pointer 穿透。
    let layout = compute_panel_layout(rt.devtools_state(), viewport);
    let blank_pos = Vec2::new(
        layout.detail_rect.origin.x + layout.detail_rect.size.x - 12.0,
        layout.detail_rect.origin.y + layout.detail_rect.size.y - 12.0,
    );
    rt.pointer_move(blank_pos);
    assert_eq!(rt.cursor(), CursorKind::Default);
    for step in 0..3 {
        let _ = rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.cursor(),
            CursorKind::Default,
            "panel blank area cursor leaked lower-layer cursor on frame {step}"
        );
    }

    // 6. 开启 Pick 模式并将鼠标移到画布按钮上，连续多帧断言稳定为 Crosshair。
    let pick_btn = devtools_hit_center(&rt, devtools_pick_button_key());
    rt.pointer_down(pick_btn, PointerButton::Left);
    rt.pointer_up(pick_btn, PointerButton::Left);
    let _ = rt.frame(1.0 / 60.0);
    assert!(rt.devtools_state().pick_mode);

    rt.pointer_move(btn_center);
    assert_eq!(rt.cursor(), CursorKind::Crosshair);
    for step in 0..3 {
        let _ = rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.cursor(),
            CursorKind::Crosshair,
            "pick mode canvas cursor must stay Crosshair on frame {step}"
        );
    }
}

#[test]
fn devtools_semantic_meta_bilingual_i18n_tree_path_and_track_caller_source_loc() {
    use unbound_app::{DevToolsLocale, NodeDebugMeta};

    const WIN_ROOT_KEY: u64 = 9001;
    const BROWSER_KEY: u64 = 9002;
    const GRID_KEY: u64 = 9003;

    struct SemanticI18nApp;

    impl Application for SemanticI18nApp {
        type State = ();

        fn init(&mut self, ctx: &mut AppContext) -> Self::State {
            ctx.i18n_mut().register_bilingual(&[
                ("node.window_root", "Window Root", "窗口根容器"), // lang-ok: zh-CN i18n test fixture
                ("node.file_browser", "File Browser", "文件浏览器"), // lang-ok: zh-CN i18n test fixture
                ("node.content_grid", "Content Grid", "内容网格"), // lang-ok: zh-CN i18n test fixture
            ]);
            ctx.set_locale("en-US");
        }

        fn reduce(
            &mut self,
            _state: &mut Self::State,
            _event: AppEvent,
            _ctx: &mut AppContext,
        ) -> EventOutcome {
            EventOutcome::new(DirtyFlags::NONE)
        }

        fn view(&mut self, _state: &Self::State, view: &mut ViewBuilder<'_>) {
            view.named_container(
                WIN_ROOT_KEY,
                NodeDebugMeta::new("WindowRoot")
                    .with_i18n_key("node.window_root")
                    .with_role_name("Window"),
                RawNodeDesc::container()
                    .column()
                    .width(Dim::px(1280.0))
                    .height(Dim::px(800.0)),
                |root| {
                    root.named_container(
                        BROWSER_KEY,
                        NodeDebugMeta::new("FileBrowser")
                            .with_i18n_key("node.file_browser")
                            .with_role_name("Region"),
                        RawNodeDesc::container()
                            .column()
                            .width(Dim::px(800.0))
                            .height(Dim::px(600.0)),
                        |browser| {
                            browser.container(
                                GRID_KEY,
                                RawNodeDesc::container()
                                    .row()
                                    .width(Dim::px(600.0))
                                    .height(Dim::px(400.0)),
                                |grid| {
                                    grid.annotate_current_node(
                                        NodeDebugMeta::new("ContentGrid")
                                            .with_i18n_key("node.content_grid")
                                            .with_role_name("Grid"),
                                    );
                                },
                            );
                        },
                    );
                },
            );
        }
    }

    let mut rt = AppRuntime::new(SemanticI18nApp, Vec2::new(1280.0, 800.0));
    rt.set_inspector_enabled(true);
    rt.devtools_state_mut().selected_key = Some(GRID_KEY);
    let _ = rt.frame(0.0);

    // 1. 英文环境下校验 DevToolsLocale、本地化 display_name、tree_path 与 #[track_caller] 源码位置。
    assert_eq!(rt.devtools_state().locale, DevToolsLocale::EnUs);
    let snap_en = rt.inspector().last_snapshot().expect("en-US snapshot");
    let grid_en = snap_en
        .nodes
        .iter()
        .find(|n| n.key == GRID_KEY)
        .expect("ContentGrid node in en-US snapshot");
    assert_eq!(grid_en.tag, "Grid");
    assert_eq!(grid_en.semantic_id.as_deref(), Some("ContentGrid"));
    assert_eq!(grid_en.display_name.as_deref(), Some("Content Grid"));
    assert!(
        grid_en
            .tree_path
            .ends_with("WindowRoot > FileBrowser > ContentGrid"),
        "unexpected tree_path: {}",
        grid_en.tree_path
    );

    let detail_en = snap_en.selected.as_ref().expect("selected detail");
    assert_eq!(detail_en.semantic_id.as_deref(), Some("ContentGrid"));
    assert_eq!(detail_en.i18n_key.as_deref(), Some("node.content_grid"));
    assert_eq!(detail_en.display_name.as_deref(), Some("Content Grid"));
    assert!(
        detail_en.source_loc.contains("devtools_inspector_l2.rs"),
        "source_loc must point to caller test file, got: {}",
        detail_en.source_loc
    );
    assert!(
        !detail_en.source_loc.contains("unbound-app/src/lib.rs"),
        "source_loc must not point to framework internal lib.rs, got: {}",
        detail_en.source_loc
    );

    // 2. 热切换至 zh-CN 后，DevToolsState::locale 与 Elements 树节点名立即中文化。
    let _ = rt.set_locale("zh-CN");
    let _ = rt.frame(1.0 / 60.0);
    assert_eq!(rt.devtools_state().locale, DevToolsLocale::ZhCn);
    let snap_zh = rt.inspector().last_snapshot().expect("zh-CN snapshot");
    let browser_zh = snap_zh
        .nodes
        .iter()
        .find(|n| n.key == BROWSER_KEY)
        .expect("FileBrowser node in zh-CN snapshot");
    assert_eq!(
        browser_zh.display_name.as_deref(),
        Some("文件浏览器") // lang-ok: zh-CN i18n test fixture
    );
    let grid_zh = snap_zh
        .nodes
        .iter()
        .find(|n| n.key == GRID_KEY)
        .expect("ContentGrid node in zh-CN snapshot");
    assert_eq!(
        grid_zh.display_name.as_deref(),
        Some("内容网格") // lang-ok: zh-CN i18n test fixture
    );
}
