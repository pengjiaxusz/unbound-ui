//! Showcase 228 个组件示例全面诊断修复的集成回归测试。
//!
//! 覆盖：
//! 1. 所有可编辑文本类控件点击仅获取焦点，绝不触发 `"Unbound "` 拼接或暗改文本内容。
//! 2. 多行文本框支持真实键入、回车换行、退格编辑与 Esc 失焦。
//! 3. 展示型/非按钮控件点击不盲目累加 `click_counts` 或轮播 `selected_indices`。
//! 4. `TagInput` 支持真实键入+回车新增芯片与点击关闭按钮删除芯片。
//! 5. `AddressBar` 支持面包屑跳转、历史后退/前进/上级/刷新及路径编辑态提交。
//! 6. 右侧可调参数面板高度自动满足所有旋钮行，不发生底部裁剪。

use showcase::layout_tree::ShellTree;
use showcase::pages::{DemoKind, PageId};
use showcase::shell::GalleryApp;
use showcase::state::{ComponentSandboxState, GalleryState, reduce_showcase_component};
use unbound_math::{Rect, Vec2};
use unbound_platform::{Modifiers, PlatformKey};
use unbound_widgets::WidgetCatalogId;
use unbound_widgets::address_bar::{ADDRESS_BAR_HEIGHT, AddressBarDesc, compute_layout};
use unbound_widgets::tag_input::{TagInputDesc, layout_tags};

#[test]
fn editable_controls_click_focuses_without_mutating_text() {
    let editable_ids = [
        WidgetCatalogId::TextBox,
        WidgetCatalogId::TextBoxMultiline,
        WidgetCatalogId::PasswordBox,
        WidgetCatalogId::AutoSuggestBox,
        WidgetCatalogId::ComboBoxEditable,
        WidgetCatalogId::PinInput,
        WidgetCatalogId::CodeEditor,
        WidgetCatalogId::RichEditBox,
        WidgetCatalogId::RichSuggestBox,
        WidgetCatalogId::TerminalView,
        WidgetCatalogId::NumberBox,
        WidgetCatalogId::ExpressionNumberBox,
        WidgetCatalogId::HotkeyInput,
    ];

    let stage = Rect::new(0.0, 0.0, 480.0, 260.0);
    let mut sandbox = ComponentSandboxState::default();

    for id in editable_ids {
        let default = ComponentSandboxState::default_text_for(id);
        let before = sandbox.get_text(id, default).to_owned();
        for _ in 0..3 {
            let changed =
                reduce_showcase_component(id, &mut sandbox, Some(stage.center()), Some(stage), 1);
            assert!(changed, "{id:?} click must focus editor");
            assert_eq!(
                sandbox.active_text_widget,
                Some(id),
                "{id:?} must become active_text_widget after click"
            );
            let after = sandbox.get_text(id, default);
            assert_eq!(
                after, before,
                "{id:?} click must not mutate text (before={before:?}, after={after:?})"
            );
            assert!(
                !after.contains("Unbound Unbound"),
                "{id:?} must not append repeated Unbound text"
            );
        }
    }
}

#[test]
fn display_controls_click_does_not_mutate_dummy_state() {
    let display_ids = [
        WidgetCatalogId::Skeleton,
        WidgetCatalogId::ProgressBar,
        WidgetCatalogId::ProgressRing,
        WidgetCatalogId::AnalogClock,
        WidgetCatalogId::ColorSwatch,
        WidgetCatalogId::DataGrid,
        WidgetCatalogId::TreeView,
        WidgetCatalogId::CodeBlock,
    ];
    let stage = Rect::new(0.0, 0.0, 480.0, 260.0);
    let mut sandbox = ComponentSandboxState::default();

    for id in display_ids {
        let changed =
            reduce_showcase_component(id, &mut sandbox, Some(stage.center()), Some(stage), 1);
        assert!(
            !changed,
            "display control {id:?} click must not mutate dummy state"
        );
        assert_eq!(
            sandbox.get_clicks(id),
            0,
            "{id:?} must not increment click_counts"
        );
        assert_eq!(
            sandbox.get_selected(id),
            0,
            "{id:?} must not cycle selected_indices"
        );
    }
}

#[test]
fn multiline_textbox_supports_real_typing_newline_backspace_and_escape() {
    let mut app = GalleryApp::new();
    app.navigate_to_component(WidgetCatalogId::TextBoxMultiline);

    let stage = Rect::new(0.0, 0.0, 480.0, 260.0);
    assert!(reduce_showcase_component(
        WidgetCatalogId::TextBoxMultiline,
        &mut app.state.sandbox,
        Some(stage.center()),
        Some(stage),
        1,
    ));
    assert!(
        app.ime_active(),
        "focusing TextBoxMultiline must activate IME"
    );

    let initial = app
        .state
        .sandbox
        .get_text(WidgetCatalogId::TextBoxMultiline, "")
        .to_owned();
    app.key(
        &PlatformKey::Named("Enter".to_owned()),
        Modifiers::default(),
        None,
    );
    app.type_text("Line 4: Live edit");
    let after_type = app
        .state
        .sandbox
        .get_text(WidgetCatalogId::TextBoxMultiline, "");
    assert_eq!(after_type, format!("{initial}\nLine 4: Live edit"));

    app.key(
        &PlatformKey::Named("Backspace".to_owned()),
        Modifiers::default(),
        None,
    );
    let after_bs = app
        .state
        .sandbox
        .get_text(WidgetCatalogId::TextBoxMultiline, "");
    assert_eq!(after_bs, format!("{initial}\nLine 4: Live edi"));

    app.key(
        &PlatformKey::Named("Escape".to_owned()),
        Modifiers::default(),
        None,
    );
    assert_eq!(app.state.sandbox.active_text_widget, None);
}

#[test]
fn tag_input_supports_real_commit_and_close_chip() {
    let mut app = GalleryApp::new();
    app.navigate_to_component(WidgetCatalogId::TagInput);

    let initial_len = app.state.sandbox.tag_input.tags().len();
    assert!(initial_len >= 4);

    // 聚焦并输入新标签 + 回车提交。
    app.state
        .sandbox
        .focus_text_widget(WidgetCatalogId::TagInput, "");
    app.type_text("shaders");
    app.key(
        &PlatformKey::Named("Enter".to_owned()),
        Modifiers::default(),
        None,
    );
    assert_eq!(app.state.sandbox.tag_input.tags().len(), initial_len + 1);
    assert_eq!(
        app.state
            .sandbox
            .tag_input
            .tags()
            .last()
            .map(String::as_str),
        Some("shaders")
    );

    // 点击第一个芯片的关闭按钮应精确删除该芯片。
    let rect = Rect::new(20.0, 40.0, 420.0, 40.0);
    app.state.sandbox.tag_input_stage_rect.set(Some(rect));
    let desc = TagInputDesc::new(rect);
    let layout = layout_tags(&desc, &app.state.sandbox.tag_input, |s| {
        s.chars().count() as f32 * 7.2
    });
    let close_center = layout.close[0].center();
    let removed = reduce_showcase_component(
        WidgetCatalogId::TagInput,
        &mut app.state.sandbox,
        Some(close_center),
        Some(rect),
        1,
    );
    assert!(removed);
    assert_eq!(app.state.sandbox.tag_input.tags().len(), initial_len);
    assert!(
        !app.state
            .sandbox
            .tag_input
            .tags()
            .iter()
            .any(|t| t == "rust")
    );
}

#[test]
fn address_bar_supports_breadcrumb_history_up_refresh_and_edit_commit() {
    let mut app = GalleryApp::new();
    app.navigate_to_component(WidgetCatalogId::AddressBar);

    let stage = Rect::new(20.0, 20.0, 620.0, 260.0);
    let ab_r = Rect::new(stage.origin.x, stage.origin.y, 620.0, ADDRESS_BAR_HEIGHT);
    let desc = AddressBarDesc::new(ab_r, app.state.sandbox.address_bar_segments.clone());
    let layout = compute_layout(&desc);

    // 1. 点击上级按钮：Workspace/Assets/Shaders/PBR -> Workspace/Assets/Shaders
    let up_pos = layout.up_rect.expect("up rect").center();
    assert!(reduce_showcase_component(
        WidgetCatalogId::AddressBar,
        &mut app.state.sandbox,
        Some(up_pos),
        Some(stage),
        1,
    ));
    assert_eq!(
        app.state.sandbox.address_bar_segments,
        vec!["Workspace", "Assets", "Shaders"]
    );

    // 2. 点击后退按钮：回到 4 层
    let back_pos = layout.back_rect.expect("back rect").center();
    assert!(reduce_showcase_component(
        WidgetCatalogId::AddressBar,
        &mut app.state.sandbox,
        Some(back_pos),
        Some(stage),
        1,
    ));
    assert_eq!(app.state.sandbox.address_bar_segments.len(), 4);

    // 3. 点击刷新按钮：刷新计数递增
    let refresh_pos = layout.refresh_rect.expect("refresh rect").center();
    assert!(reduce_showcase_component(
        WidgetCatalogId::AddressBar,
        &mut app.state.sandbox,
        Some(refresh_pos),
        Some(stage),
        1,
    ));
    assert_eq!(app.state.sandbox.address_bar_refresh_count, 1);

    // 4. 点击路径空白区进入编辑态，输入新路径并回车提交
    let blank_pos = Vec2::new(
        layout.address_rect.max().x - 16.0,
        layout.address_rect.center().y,
    );
    assert!(reduce_showcase_component(
        WidgetCatalogId::AddressBar,
        &mut app.state.sandbox,
        Some(blank_pos),
        Some(stage),
        1,
    ));
    assert!(app.state.sandbox.address_bar_editing);
    app.type_text("Projects/Unbound/Docs");
    app.key(
        &PlatformKey::Named("Enter".to_owned()),
        Modifiers::default(),
        None,
    );
    assert!(!app.state.sandbox.address_bar_editing);
    assert_eq!(
        app.state.sandbox.address_bar_segments,
        vec!["Projects", "Unbound", "Docs"]
    );
}

#[test]
fn component_knob_panels_never_clip_bottom_controls() {
    let checked_ids = [
        WidgetCatalogId::AddressBar,
        WidgetCatalogId::CalendarView,
        WidgetCatalogId::DateRangePicker,
        WidgetCatalogId::CalendarDatePicker,
        WidgetCatalogId::DatePicker,
        WidgetCatalogId::TimePicker,
        WidgetCatalogId::TextBoxMultiline,
        WidgetCatalogId::TagInput,
    ];

    let mut tree = ShellTree::new();
    for id in checked_ids {
        let mut state = GalleryState::default();
        state.navigate_to_component(id);
        let _shell = tree.solve(&state, Rect::new(0.0, 0.0, 1440.0, 900.0), 240.0);
        let page = tree.page_layout(&state, 0.0);
        let card = page
            .cards
            .iter()
            .find(|c| {
                matches!(
                    PageId::Components.examples().get(c.index).map(|e| e.demo),
                    Some(DemoKind::Component { id: cid }) if cid == id
                )
            })
            .expect("target component card layout");
        if let Some(last_row) = card.knob_rows.last() {
            assert!(
                last_row.control.max().y <= card.knobs.max().y + 1.0,
                "{id:?} last knob row bottom ({}) must not overflow knob panel bottom ({})",
                last_row.control.max().y,
                card.knobs.max().y
            );
        }
    }
}
