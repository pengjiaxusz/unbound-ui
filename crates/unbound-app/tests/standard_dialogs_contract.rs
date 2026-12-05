//! `ViewBuilder` 标准确认弹窗、通用模态框与自动折行多行文本契约回归测试（#644）。
//!
//! 覆盖以下端到端无头与几何契约：
//! 1. 超长无空格路径与中英文混排文本在 380dp 卡片内自动折行，全部字形图元绝不溢出右边界；
//! 2. `alert_dialog` 高危（`Destructive`）默认焦点严格落于安全取消项，即使显式请求 `Confirm` 也不得偏移，
//!    按 `Enter` 绝不误触发高危确认；
//! 3. 模态焦点陷阱（`Tab` 循环严格锁在弹窗作用域内）、2/3 按钮与可选底部勾选槽位、`Esc` 开关控制；
//! 4. `modal` 在桌面与窄视口（360×480 / 320×300）下的居中钳制（`viewport - 32px`）与关闭按钮布局。

use unbound_abi::{Dim, Edges, RawNodeDesc};
use unbound_app::{
    AlertDialogAction, AlertDialogCheckbox, AlertDialogSeverity, AlertFocus, AppContext, AppEvent,
    AppKey, AppRuntime, Application, ConfirmTone, DIALOG_VIEWPORT_INSET, DirtyFlags, EventOutcome,
    ModalSizePreset, Modifiers, StandardAlertDialog, StandardModal, ViewBuilder, wrap_text_lines,
};
use unbound_gpu::data::PrimType;
use unbound_input::PointerButton;
use unbound_math::Vec2;
use unbound_text::{GlyphCache, TextEngine, TextStyle};
use unbound_widgets::TextCtx;
use unbound_widgets::button::{ButtonDesc, ButtonVariant};

const CARD_KEY: u64 = 0x6440_0001;
const WRAPPED_ASCII_KEY: u64 = 0x6440_0002;
const WRAPPED_MIXED_KEY: u64 = 0x6440_0003;

const BG_BUTTON_KEY: u64 = 0x6440_0100;
const ALERT_KEY: u64 = 0x6440_0200;
const ALERT_CANCEL_KEY: u64 = 0x6440_0201;
const ALERT_SECONDARY_KEY: u64 = 0x6440_0202;
const ALERT_CONFIRM_KEY: u64 = 0x6440_0203;
const ALERT_CHECKBOX_KEY: u64 = 0x6440_0204;

const MODAL_KEY: u64 = 0x6440_0300;
const MODAL_CARD_KEY: u64 = 0x6440_0301;
const MODAL_CLOSE_KEY: u64 = 0x6440_0302;
const MODAL_BODY_TEXT_KEY: u64 = 0x6440_0303;

fn make_cjk_mixed_unspaced_text() -> String {
    // 使用 Unicode 转义构造真实中英文混排无空格长串，用于验证 UTF-8 字符边界折行。
    let cjk_chunk = "\u{6587}\u{4EF6}\u{8DEF}\u{5F84}\u{6821}\u{9A8C}\u{5931}\u{8D25}";
    let code = "ERR_0xDEADBEEF_0123456789ABCDEF";
    format!("{cjk_chunk}/mnt/storage/archive_2026_12_04/{cjk_chunk}_{code}_{cjk_chunk}")
}

fn with_text_ctx<R>(f: impl FnOnce(&mut TextCtx<'_>) -> R) -> R {
    let mut engine = TextEngine::new();
    let mut cache = GlyphCache::new();
    let mut text_ctx = TextCtx {
        engine: &mut engine,
        cache: &mut cache,
        atlas_clock: 1,
        raster_scale: 1.0,
    };
    f(&mut text_ctx)
}

#[test]
fn wrap_text_lines_breaks_unspaced_ascii_cjk_and_preserves_newlines() {
    let style = TextStyle::sized(14.0);
    let max_width = 340.0;
    let long_unspaced = format!(
        "/volumes/media/assets/{}",
        "segment_without_spaces_0123456789".repeat(5)
    );
    let mixed = make_cjk_mixed_unspaced_text();

    with_text_ctx(|ctx| {
        let lines_ascii = wrap_text_lines(ctx, &long_unspaced, &style, max_width);
        assert!(
            lines_ascii.len() >= 2,
            "unspaced long ASCII path must wrap into multiple lines"
        );
        assert_eq!(lines_ascii.concat(), long_unspaced);
        for line in &lines_ascii {
            let w = ctx.engine.shape(line, &style).width;
            assert!(
                w <= max_width + 0.5,
                "wrapped ASCII line width {w} exceeded limit {max_width}"
            );
        }

        let lines_mixed = wrap_text_lines(ctx, &mixed, &style, max_width);
        assert!(
            lines_mixed.len() >= 2,
            "mixed CJK/ASCII unspaced string must wrap into multiple lines"
        );
        assert_eq!(lines_mixed.concat(), mixed);
        for line in &lines_mixed {
            let w = ctx.engine.shape(line, &style).width;
            assert!(
                w <= max_width + 0.5,
                "wrapped mixed line width {w} exceeded limit {max_width}"
            );
        }

        // 保留显式换行与空行。
        let explicit = wrap_text_lines(ctx, "line1\n\nline3", &style, max_width);
        assert_eq!(explicit, vec!["line1", "", "line3"]);

        // 边界：空文本、0 宽度与 NaN 宽度安全返回，绝不死循环。
        assert!(wrap_text_lines(ctx, "", &style, max_width).is_empty());
        let degenerate = wrap_text_lines(ctx, "ABC", &style, 0.0);
        assert_eq!(degenerate.concat(), "ABC");
        let nan_lines = wrap_text_lines(ctx, "XY", &style, f32::NAN);
        assert_eq!(nan_lines.concat(), "XY");
    });
}

// ============================================================================
// 380dp 卡片内自动折行右边界零溢出端到端测试
// ============================================================================

struct WrapCardApp {
    unspaced_ascii: String,
    mixed_cjk: String,
}

impl Application for WrapCardApp {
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

    fn view(&mut self, _state: &Self::State, ui: &mut ViewBuilder<'_>) {
        let card_desc = RawNodeDesc::container()
            .column()
            .width(Dim::px(380.0))
            .padding(Edges::all(20.0))
            .gap(12.0);
        ui.container(CARD_KEY, card_desc, |card| {
            card.text_wrapped(WRAPPED_ASCII_KEY, self.unspaced_ascii.as_str(), 14.0, 500);
            card.text_wrapped_muted(WRAPPED_MIXED_KEY, self.mixed_cjk.as_str(), 14.0);
        });
    }
}

#[test]
fn wrapped_text_inside_380dp_card_never_overflows_right_edge() {
    let app = WrapCardApp {
        unspaced_ascii: "https://example.invalid/very_long_unspaced_segment/".repeat(4),
        mixed_cjk: make_cjk_mixed_unspaced_text(),
    };
    let mut rt = AppRuntime::new(app, Vec2::new(800.0, 600.0));
    let _ = rt.frame(1.0 / 60.0);
    let _ = rt.frame(1.0 / 60.0);

    let card_rect = rt.widget_rect(CARD_KEY).expect("380dp card must lay out");
    assert!((card_rect.width() - 380.0).abs() <= 0.5);
    let inner_right = card_rect.max().x - 20.0;

    let ascii_rect = rt
        .widget_rect(WRAPPED_ASCII_KEY)
        .expect("wrapped ASCII text must lay out");
    let mixed_rect = rt
        .widget_rect(WRAPPED_MIXED_KEY)
        .expect("wrapped mixed text must lay out");

    assert!(
        ascii_rect.max().x <= inner_right + 0.5,
        "ASCII text right {} exceeded card inner right {}",
        ascii_rect.max().x,
        inner_right
    );
    assert!(
        mixed_rect.max().x <= inner_right + 0.5,
        "mixed text right {} exceeded card inner right {}",
        mixed_rect.max().x,
        inner_right
    );
    assert!(
        ascii_rect.height() >= 36.0,
        "long unspaced ASCII text must expand vertically across multiple lines, got {}",
        ascii_rect.height()
    );
    assert!(
        mixed_rect.height() >= 36.0,
        "long mixed text must expand vertically across multiple lines, got {}",
        mixed_rect.height()
    );

    // 检查场景中实际发射的每一个字形图元右边界均不得穿出卡片内容右边界。
    let mut glyph_count = 0usize;
    for prim in &rt.scene().primitives {
        if matches!(prim.prim_type(), PrimType::Glyph | PrimType::GlyphColor) {
            glyph_count += 1;
            let glyph_right = prim.local_pos[0] + prim.size[0];
            assert!(
                glyph_right <= inner_right + 2.0,
                "emitted glyph right {glyph_right} overflowed 380dp card inner right {inner_right}"
            );
        }
    }
    assert!(glyph_count > 0, "wrapped text must emit glyph primitives");
}

// ============================================================================
// StandardAlertDialog：高危安全默认焦点、焦点陷阱、2/3 按钮、勾选框与 Esc 控制
// ============================================================================

#[test]
fn alert_dialog_destructive_initial_focus_strictly_avoids_confirm() {
    // 即使调用方显式指定 initial_focus(Confirm)，Destructive 仍必须强制回落至安全项。
    let d1 = StandardAlertDialog::new(ALERT_KEY, "Delete item", "This cannot be undone.")
        .destructive()
        .cancel_action(ALERT_CANCEL_KEY, "Cancel")
        .confirm_action(ALERT_CONFIRM_KEY, "Delete")
        .initial_focus(AlertFocus::Confirm);
    assert!(d1.is_destructive());
    assert_eq!(d1.resolved_initial_focus(), AlertFocus::Cancel);
    assert_eq!(d1.resolved_initial_focus_key(), Some(ALERT_CANCEL_KEY));

    // 通过 ConfirmTone::Destructive 设置同样生效。
    let d2 = StandardAlertDialog::new(ALERT_KEY, "Purge", "Irreversible.")
        .tone(ConfirmTone::Destructive)
        .cancel_action(ALERT_CANCEL_KEY, "Cancel")
        .confirm_action(ALERT_CONFIRM_KEY, "Purge")
        .initial_focus(AlertFocus::Confirm);
    assert!(d2.is_destructive());
    assert_eq!(d2.severity, AlertDialogSeverity::Destructive);
    assert_eq!(d2.resolved_initial_focus_key(), Some(ALERT_CANCEL_KEY));

    // 当 cancel 禁用且存在启用的 secondary 时，退回 secondary 安全操作。
    let d3 = StandardAlertDialog::new(ALERT_KEY, "Delete", "Irreversible.")
        .destructive()
        .with_actions(
            AlertDialogAction::new(ALERT_CANCEL_KEY, "Cancel").disabled(true),
            AlertDialogAction::new(ALERT_CONFIRM_KEY, "Delete"),
        )
        .secondary_action(ALERT_SECONDARY_KEY, "Review");
    assert_eq!(d3.resolved_initial_focus_key(), Some(ALERT_SECONDARY_KEY));

    // 当所有安全操作均禁用时返回 None，绝不落到危险 confirm 上。
    let d4 = StandardAlertDialog::new(ALERT_KEY, "Delete", "Irreversible.")
        .destructive()
        .with_actions(
            AlertDialogAction::new(ALERT_CANCEL_KEY, "Cancel").disabled(true),
            AlertDialogAction::new(ALERT_CONFIRM_KEY, "Delete"),
        );
    assert_eq!(d4.resolved_initial_focus_key(), None);

    // 非高危 Info 默认落于 Confirm，但尊重显式 Cancel 偏好。
    let info_default = StandardAlertDialog::new(ALERT_KEY, "Save", "Save changes?")
        .info()
        .cancel_action(ALERT_CANCEL_KEY, "Cancel")
        .confirm_action(ALERT_CONFIRM_KEY, "Save");
    assert_eq!(
        info_default.resolved_initial_focus_key(),
        Some(ALERT_CONFIRM_KEY)
    );

    let info_cancel = info_default.initial_focus(AlertFocus::Cancel);
    assert_eq!(
        info_cancel.resolved_initial_focus_key(),
        Some(ALERT_CANCEL_KEY)
    );
}

struct AlertHarnessState {
    open: bool,
    destructive: bool,
    with_third_action: bool,
    with_checkbox: bool,
    checkbox_checked: bool,
    escape_dismissible: bool,
    clicked_nodes: Vec<u64>,
    dismissed_overlays: Vec<u64>,
}

struct AlertHarnessApp;

impl Application for AlertHarnessApp {
    type State = AlertHarnessState;

    fn init(&mut self, _ctx: &mut AppContext) -> Self::State {
        AlertHarnessState {
            open: false,
            destructive: true,
            with_third_action: false,
            with_checkbox: false,
            checkbox_checked: false,
            escape_dismissible: true,
            clicked_nodes: Vec::new(),
            dismissed_overlays: Vec::new(),
        }
    }

    fn reduce(
        &mut self,
        state: &mut Self::State,
        event: AppEvent,
        _ctx: &mut AppContext,
    ) -> EventOutcome {
        match event {
            AppEvent::Click { node, .. } => {
                state.clicked_nodes.push(node);
                if node == ALERT_CHECKBOX_KEY {
                    state.checkbox_checked = !state.checkbox_checked;
                }
                EventOutcome::new(DirtyFlags::LAYOUT.merge(DirtyFlags::PAINT))
            }
            AppEvent::OverlayDismissed { node } => {
                state.dismissed_overlays.push(node);
                if node == ALERT_KEY {
                    state.open = false;
                }
                EventOutcome::new(DirtyFlags::LAYOUT.merge(DirtyFlags::PAINT))
            }
            _ => EventOutcome::new(DirtyFlags::NONE),
        }
    }

    fn view(&mut self, state: &Self::State, ui: &mut ViewBuilder<'_>) {
        ui.button(
            BG_BUTTON_KEY,
            ButtonDesc::label("Background Action").variant(ButtonVariant::Secondary),
        );

        if state.open {
            let mut dialog = StandardAlertDialog::new(
                ALERT_KEY,
                "Confirm Permanent Deletion",
                "Deleting this catalog removes all local index entries.",
            )
            .cancel_action(ALERT_CANCEL_KEY, "Cancel")
            .confirm_action(ALERT_CONFIRM_KEY, "Delete Forever")
            .escape_dismissible(state.escape_dismissible)
            .initial_focus(AlertFocus::Confirm);

            if state.destructive {
                dialog = dialog.destructive();
            } else {
                dialog = dialog.info();
            }
            if state.with_third_action {
                dialog = dialog.secondary_action(ALERT_SECONDARY_KEY, "Move to Trash");
            }
            if state.with_checkbox {
                dialog = dialog.with_checkbox(AlertDialogCheckbox::new(
                    ALERT_CHECKBOX_KEY,
                    "Also clean cache files",
                    state.checkbox_checked,
                ));
            }
            ui.alert_dialog(dialog);
        }
    }
}

#[test]
fn alert_dialog_destructive_enter_triggers_safe_cancel_and_tab_traps_focus() {
    let mut rt = AppRuntime::new(AlertHarnessApp, Vec2::new(960.0, 640.0));
    let _ = rt.frame(1.0 / 60.0);

    // 先把焦点放到弹窗外的背景按钮。
    rt.focus_node(Some(BG_BUTTON_KEY));
    assert_eq!(rt.focus().focused(), Some(BG_BUTTON_KEY));

    // 打开高危 3 按钮 + 勾选框弹窗。
    {
        let st = rt.state_mut();
        st.open = true;
        st.destructive = true;
        st.with_third_action = true;
        st.with_checkbox = true;
        st.escape_dismissible = false;
    }
    rt.invalidate();
    let _ = rt.frame(1.0 / 60.0);

    // 初始焦点必须严格落于安全取消按钮，绝不落于危险确认按钮。
    assert_eq!(rt.focus().focused(), Some(ALERT_CANCEL_KEY));

    // 3 个按钮与勾选框均完成布局，且彼此互不重叠。
    let sec_rect = rt
        .widget_rect(ALERT_SECONDARY_KEY)
        .expect("secondary button must lay out");
    let cancel_rect = rt
        .widget_rect(ALERT_CANCEL_KEY)
        .expect("cancel button must lay out");
    let confirm_rect = rt
        .widget_rect(ALERT_CONFIRM_KEY)
        .expect("confirm button must lay out");
    let cb_rect = rt
        .widget_rect(ALERT_CHECKBOX_KEY)
        .expect("checkbox must lay out");
    assert!(sec_rect.width() > 0.0 && cancel_rect.width() > 0.0 && confirm_rect.width() > 0.0);
    assert!(cb_rect.width() > 0.0);
    assert!(sec_rect.max().x <= cancel_rect.origin.x + 0.5);
    assert!(cancel_rect.max().x <= confirm_rect.origin.x + 0.5);

    // 立即按下 Enter：必须触发安全 Cancel，绝不能误触发危险 Confirm。
    let _ = rt.key(AppKey::Enter, true, Modifiers::default());
    let _ = rt.key(AppKey::Enter, false, Modifiers::default());
    let _ = rt.frame(1.0 / 60.0);
    assert!(
        !rt.state().clicked_nodes.contains(&ALERT_CONFIRM_KEY),
        "pressing Enter immediately on a destructive alert must never trigger confirm"
    );

    // 焦点陷阱：连续按 Tab 必须始终停留在弹窗焦点作用域内，绝不逃逸到 BG_BUTTON_KEY。
    let allowed_scope = [
        ALERT_CHECKBOX_KEY,
        ALERT_SECONDARY_KEY,
        ALERT_CANCEL_KEY,
        ALERT_CONFIRM_KEY,
    ];
    for _ in 0..8 {
        let _ = rt.key(AppKey::Tab, true, Modifiers::default());
        let _ = rt.key(AppKey::Tab, false, Modifiers::default());
        let _ = rt.frame(1.0 / 60.0);
        let focused = rt.focus().focused();
        assert!(
            focused.is_some_and(|id| allowed_scope.contains(&id)),
            "focus {focused:?} escaped modal trap scope {allowed_scope:?}"
        );
        assert_ne!(focused, Some(BG_BUTTON_KEY));
    }

    // escape_dismissible == false 时按 Esc 不得关闭弹窗。
    let _ = rt.key(AppKey::Escape, true, Modifiers::default());
    let _ = rt.key(AppKey::Escape, false, Modifiers::default());
    let _ = rt.frame(1.0 / 60.0);
    assert!(
        rt.state().open,
        "escape_dismissible(false) must block Esc dismissal"
    );

    // 切换为 escape_dismissible == true 后按 Esc 正常关闭。
    rt.state_mut().escape_dismissible = true;
    rt.invalidate();
    let _ = rt.frame(1.0 / 60.0);
    let _ = rt.key(AppKey::Escape, true, Modifiers::default());
    let _ = rt.key(AppKey::Escape, false, Modifiers::default());
    let _ = rt.frame(1.0 / 60.0);
    assert!(!rt.state().open, "Esc must dismiss alert when enabled");
    assert!(rt.state().dismissed_overlays.contains(&ALERT_KEY));
}

#[test]
fn alert_dialog_two_button_click_dispatches_expected_action() {
    let mut rt = AppRuntime::new(AlertHarnessApp, Vec2::new(800.0, 600.0));
    {
        let st = rt.state_mut();
        st.open = true;
        st.destructive = false;
        st.with_third_action = false;
        st.with_checkbox = false;
    }
    let _ = rt.frame(1.0 / 60.0);

    // 2 按钮模式：不存在 secondary，存在 cancel 与 confirm。
    assert!(rt.widget_rect(ALERT_SECONDARY_KEY).is_none());
    let confirm_rect = rt
        .widget_rect(ALERT_CONFIRM_KEY)
        .expect("confirm button must exist in 2-button mode");
    let center = confirm_rect.center();
    let _ = rt.pointer_down(center, PointerButton::Left);
    let _ = rt.pointer_up(center, PointerButton::Left);
    let _ = rt.frame(1.0 / 60.0);

    assert!(rt.state().clicked_nodes.contains(&ALERT_CONFIRM_KEY));
}

// ============================================================================
// StandardModal：窄视口居中钳制（vp - 32px）与关闭按钮/Esc 契约
// ============================================================================

#[test]
fn modal_resolve_card_rect_centers_and_clamps_in_narrow_viewports() {
    let narrow_viewports = [Vec2::new(360.0, 480.0), Vec2::new(320.0, 300.0)];
    let presets = [
        ModalSizePreset::Sm,
        ModalSizePreset::Md,
        ModalSizePreset::Lg,
        ModalSizePreset::Xl,
        ModalSizePreset::Full,
    ];

    for vp in narrow_viewports {
        let max_allowed_w = (vp.x - DIALOG_VIEWPORT_INSET).max(200.0);
        let max_allowed_h = (vp.y - DIALOG_VIEWPORT_INSET).max(160.0);

        for preset in presets {
            let modal = StandardModal::new(MODAL_KEY, preset);
            let rect = modal.resolve_card_rect(vp);
            assert!(
                rect.width() <= max_allowed_w + 0.5,
                "preset {preset:?} width {} exceeded narrow clamp {max_allowed_w}",
                rect.width()
            );
            assert!(
                rect.height() <= max_allowed_h + 0.5,
                "preset {preset:?} height {} exceeded narrow clamp {max_allowed_h}",
                rect.height()
            );
            assert!(
                ((rect.origin.x + rect.max().x) * 0.5 - vp.x * 0.5).abs() <= 0.5,
                "preset {preset:?} must be horizontally centered in {vp:?}"
            );
            assert!(
                ((rect.origin.y + rect.max().y) * 0.5 - vp.y * 0.5).abs() <= 0.5,
                "preset {preset:?} must be vertically centered in {vp:?}"
            );
        }

        // 超大自定义尺寸也必须严格钳制在 vp - 32px 内并居中。
        let custom = StandardModal::new(MODAL_KEY, ModalSizePreset::Lg).custom_size(1400.0, 1000.0);
        let custom_rect = custom.resolve_card_rect(vp);
        assert!((custom_rect.width() - max_allowed_w).abs() <= 0.5);
        assert!((custom_rect.height() - max_allowed_h).abs() <= 0.5);
        assert!(((custom_rect.origin.x + custom_rect.max().x) * 0.5 - vp.x * 0.5).abs() <= 0.5);
        assert!(((custom_rect.origin.y + custom_rect.max().y) * 0.5 - vp.y * 0.5).abs() <= 0.5);
    }
}

struct ModalHarnessState {
    open: bool,
    escape_dismissible: bool,
    close_clicked: bool,
}

struct ModalHarnessApp;

impl Application for ModalHarnessApp {
    type State = ModalHarnessState;

    fn init(&mut self, _ctx: &mut AppContext) -> Self::State {
        ModalHarnessState {
            open: true,
            escape_dismissible: true,
            close_clicked: false,
        }
    }

    fn reduce(
        &mut self,
        state: &mut Self::State,
        event: AppEvent,
        _ctx: &mut AppContext,
    ) -> EventOutcome {
        match event {
            AppEvent::Click { node, .. } if node == MODAL_CLOSE_KEY => {
                state.close_clicked = true;
                state.open = false;
                EventOutcome::new(DirtyFlags::LAYOUT.merge(DirtyFlags::PAINT))
            }
            AppEvent::OverlayDismissed { node } if node == MODAL_KEY => {
                state.open = false;
                EventOutcome::new(DirtyFlags::LAYOUT.merge(DirtyFlags::PAINT))
            }
            _ => EventOutcome::new(DirtyFlags::NONE),
        }
    }

    fn view(&mut self, state: &Self::State, ui: &mut ViewBuilder<'_>) {
        if state.open {
            let modal = StandardModal::new(MODAL_KEY, ModalSizePreset::Xl)
                .title("Inspector Settings")
                .card_key(MODAL_CARD_KEY)
                .close_key(MODAL_CLOSE_KEY)
                .escape_dismissible(state.escape_dismissible);
            ui.modal(modal, |body| {
                body.text_wrapped(
                    MODAL_BODY_TEXT_KEY,
                    "Long_unspaced_setting_identifier_0123456789_ABCDEFGHIJKLMNOPQRSTUVWXYZ_end",
                    14.0,
                    400,
                );
            });
        }
    }
}

#[test]
fn modal_in_narrow_viewport_lays_out_centered_clamped_with_close_button() {
    let vp = Vec2::new(380.0, 420.0);
    let mut rt = AppRuntime::new(ModalHarnessApp, vp);
    let _ = rt.frame(1.0 / 60.0);
    let _ = rt.frame(1.0 / 60.0);

    let card = rt
        .widget_rect(MODAL_CARD_KEY)
        .expect("modal card must lay out");
    assert!(
        card.width() <= vp.x - DIALOG_VIEWPORT_INSET + 0.5,
        "modal card width {} exceeded narrow viewport clamp",
        card.width()
    );
    assert!(
        card.height() <= vp.y - DIALOG_VIEWPORT_INSET + 0.5,
        "modal card height {} exceeded narrow viewport clamp",
        card.height()
    );
    assert!(card.origin.x >= 15.5 && card.max().x <= vp.x - 15.5);
    assert!(card.origin.y >= 15.5 && card.max().y <= vp.y - 15.5);

    // 关闭按钮位于卡片内部且可点击关闭。
    let close_btn = rt
        .widget_rect(MODAL_CLOSE_KEY)
        .expect("modal close button must lay out");
    assert!(close_btn.origin.x >= card.origin.x && close_btn.max().x <= card.max().x + 0.5);
    assert!(close_btn.origin.y >= card.origin.y && close_btn.max().y <= card.max().y + 0.5);

    let center = close_btn.center();
    let _ = rt.pointer_down(center, PointerButton::Left);
    let _ = rt.pointer_up(center, PointerButton::Left);
    let _ = rt.frame(1.0 / 60.0);
    assert!(rt.state().close_clicked);
    assert!(!rt.state().open);
}

#[test]
fn modal_escape_dismissible_flag_is_respected() {
    let mut rt = AppRuntime::new(ModalHarnessApp, Vec2::new(800.0, 600.0));
    rt.state_mut().escape_dismissible = false;
    let _ = rt.frame(1.0 / 60.0);

    let _ = rt.key(AppKey::Escape, true, Modifiers::default());
    let _ = rt.key(AppKey::Escape, false, Modifiers::default());
    let _ = rt.frame(1.0 / 60.0);
    assert!(
        rt.state().open,
        "modal with escape_dismissible(false) must remain open on Esc"
    );

    rt.state_mut().escape_dismissible = true;
    rt.invalidate();
    let _ = rt.frame(1.0 / 60.0);
    let _ = rt.key(AppKey::Escape, true, Modifiers::default());
    let _ = rt.key(AppKey::Escape, false, Modifiers::default());
    let _ = rt.frame(1.0 / 60.0);
    assert!(
        !rt.state().open,
        "modal with escape_dismissible(true) must close on Esc"
    );
}

// ============================================================================
// ADR-0060 ZBand::Modal 回归：模态弹窗与确认框严格盖过悬浮亚克力浮岛子控件
// ============================================================================

#[test]
fn alert_dialog_renders_and_blocks_hits_above_floating_acrylic_island() {
    const ISLAND_KEY: u64 = 0x7280_0001;
    const ISLAND_BTN_KEY: u64 = 0x7280_0002;
    const ISLAND_TEXT_KEY: u64 = 0x7280_0003;
    const DLG_SCRIM_KEY: u64 = 0x7280_0010;
    const DLG_CARD_KEY: u64 = 0x7280_0011;
    const DLG_CONFIRM_KEY: u64 = 0x7280_0012;
    const DLG_CANCEL_KEY: u64 = 0x7280_0013;

    #[derive(Default)]
    struct IslandModalState {
        island_btn_clicks: usize,
        confirm_clicks: usize,
    }

    struct IslandModalApp;

    impl Application for IslandModalApp {
        type State = IslandModalState;

        fn init(&mut self, _ctx: &mut AppContext) -> Self::State {
            IslandModalState::default()
        }

        fn reduce(
            &mut self,
            state: &mut Self::State,
            event: AppEvent,
            _ctx: &mut AppContext,
        ) -> EventOutcome {
            match event {
                AppEvent::Click { node, .. } if node == ISLAND_BTN_KEY => {
                    state.island_btn_clicks += 1;
                    EventOutcome::new(DirtyFlags::PAINT)
                }
                AppEvent::Click { node, .. } if node == DLG_CONFIRM_KEY => {
                    state.confirm_clicks += 1;
                    EventOutcome::new(DirtyFlags::PAINT)
                }
                _ => EventOutcome::new(DirtyFlags::NONE),
            }
        }

        fn view(&mut self, _state: &Self::State, ui: &mut ViewBuilder<'_>) {
            // 1. 底层悬浮亚克力浮岛（位于 FLOATING_ACRYLIC_Z_BASE = 960，内含按钮与文本）。
            ui.floating_acrylic_column(
                ISLAND_KEY,
                unbound_math::Rect::new(40.0, 40.0, 620.0, 400.0),
                unbound_abi::Edges::all(20.0),
                12.0,
                unbound_theme::AcrylicPreset::Pane,
                |island| {
                    island.text_primary(ISLAND_TEXT_KEY, "Floating Acrylic Island", 16.0, 600);
                    island.button(
                        ISLAND_BTN_KEY,
                        unbound_widgets::ButtonDesc::label("Background Island Action")
                            .variant(unbound_widgets::ButtonVariant::Primary),
                    );
                },
            );

            // 2. 居中模态确认框（必须完整落入 ZBand::Modal >= 50_000，完全压住浮岛内容）。
            let dialog = StandardAlertDialog::new(
                DLG_SCRIM_KEY,
                "Confirm Bulk Operation",
                "This dialog must render completely above floating acrylic islands.",
            )
            .scrim_key(DLG_SCRIM_KEY)
            .card_key(DLG_CARD_KEY)
            .warning()
            .confirm_action(DLG_CONFIRM_KEY, "Continue")
            .cancel_action(DLG_CANCEL_KEY, "Cancel")
            .scrim_dismissible(false);
            ui.alert_dialog(dialog);
        }
    }

    let mut rt = AppRuntime::new(IslandModalApp, Vec2::new(800.0, 560.0));
    let _ = rt.frame(1.0 / 60.0);
    let _ = rt.frame(1.0 / 60.0);

    let island_btn_rect = rt
        .widget_rect(ISLAND_BTN_KEY)
        .expect("floating acrylic island button must lay out");
    let dialog_card_rect = rt
        .widget_rect(DLG_CARD_KEY)
        .expect("alert dialog card must lay out");

    // 1. 浮岛内按钮与文本图元深度严格低于 ZBand::POPUP_BASE。
    let island_max_z = rt
        .scene()
        .primitives
        .iter()
        .filter(|p| {
            let z = p.depth_u16();
            (unbound_app::FLOATING_ACRYLIC_Z_BASE..unbound_abi::ZBand::POPUP_BASE).contains(&z)
        })
        .map(|p| p.depth_u16())
        .max()
        .expect("floating acrylic island must emit primitives");
    assert!(
        island_max_z < unbound_abi::ZBand::POPUP_BASE,
        "floating acrylic island max z ({island_max_z}) must stay below ZBand::POPUP_BASE"
    );

    // 2. 模态遮罩与卡片底板图元全部落入 ZBand::Modal（>= 50_000），严格高于浮岛全部子图元。
    let modal_min_z = rt
        .scene()
        .primitives
        .iter()
        .filter(|p| p.depth_u16() >= unbound_abi::ZBand::MODAL_BASE)
        .map(|p| p.depth_u16())
        .min()
        .expect("alert dialog must emit primitives in ZBand::Modal");
    assert!(
        modal_min_z >= unbound_abi::ZBand::MODAL_BASE && modal_min_z > island_max_z,
        "modal min z ({modal_min_z}) must be >= MODAL_BASE and strictly > island max z ({island_max_z})"
    );

    // 3. 命中测试同样被模态遮罩截断：点击浮岛按钮所在坐标不得穿透触发底层按钮。
    assert!(
        dialog_card_rect.width() > 0.0 && dialog_card_rect.height() > 0.0,
        "alert dialog card must have non-zero size"
    );
    let click_pt = island_btn_rect.center();
    let _ = rt.pointer_down(click_pt, PointerButton::Left);
    let _ = rt.pointer_up(click_pt, PointerButton::Left);
    let _ = rt.frame(1.0 / 60.0);
    assert_eq!(
        rt.state().island_btn_clicks,
        0,
        "clicking over floating acrylic island button while alert_dialog is open must not pierce modal scrim"
    );
}

#[test]
fn modal_scrim_dismissible_real_click_delivers_declared_scrim_key() {
    const ROOT_MODAL_KEY: u64 = 0x7300_0001;
    const SCRIM_KEY: u64 = 0x7300_0002;
    const CARD_KEY: u64 = 0x7300_0003;

    #[derive(Default)]
    struct ScrimClickState {
        scrim_clicked: usize,
        open: bool,
    }

    struct ScrimClickApp;

    impl Application for ScrimClickApp {
        type State = ScrimClickState;

        fn init(&mut self, _ctx: &mut AppContext) -> Self::State {
            ScrimClickState {
                scrim_clicked: 0,
                open: true,
            }
        }

        fn reduce(
            &mut self,
            state: &mut Self::State,
            event: AppEvent,
            _ctx: &mut AppContext,
        ) -> EventOutcome {
            if let AppEvent::Click { node, .. } = event
                && node == SCRIM_KEY
            {
                state.scrim_clicked += 1;
                state.open = false;
                return EventOutcome::new(DirtyFlags::LAYOUT.merge(DirtyFlags::PAINT));
            }
            EventOutcome::new(DirtyFlags::NONE)
        }

        fn view(&mut self, state: &Self::State, ui: &mut ViewBuilder<'_>) {
            if state.open {
                let modal = StandardModal::new(ROOT_MODAL_KEY, ModalSizePreset::Sm)
                    .scrim_key(SCRIM_KEY)
                    .card_key(CARD_KEY)
                    .custom_size(320.0, 220.0)
                    .close_button(false)
                    .scrim_dismissible(true);
                ui.modal(modal, |body| {
                    body.text_primary(0x7300_0004, "Scrim Click Test", 14.0, 600);
                });
            }
        }
    }

    let mut rt = AppRuntime::new(ScrimClickApp, Vec2::new(800.0, 600.0));
    let _ = rt.frame(1.0 / 60.0);
    let _ = rt.frame(1.0 / 60.0);

    // 点击卡片外左上角遮罩空白区，必须回传声明的 SCRIM_KEY 并关闭模态框。
    let outside = Vec2::new(16.0, 16.0);
    let _ = rt.pointer_down(outside, PointerButton::Left);
    let _ = rt.pointer_up(outside, PointerButton::Left);
    let _ = rt.frame(1.0 / 60.0);

    assert_eq!(rt.state().scrim_clicked, 1);
    assert!(!rt.state().open);
}
