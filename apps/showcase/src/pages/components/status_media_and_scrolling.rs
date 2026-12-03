//! `status_media_and_scrolling` 分类组件的真实交互示例、专属旋钮与 API 代码片段。
//! lang-allow: bilingual showcase labels and widget API snippets

use unbound_gpu::data::GpuPrimitiveInstance;
use unbound_math::{Rect, Vec2};
use unbound_theme::Token;
use unbound_widgets::primitive::{curve_stroke, glyphs as push_glyphs, outlined, surface};
use unbound_widgets::{
    emit_alert, emit_animated_icon, emit_animated_visual_player_with_shaper,
    emit_annotated_scroll_bar, emit_avatar, emit_avatar_group, emit_badge, emit_banner,
    emit_bitmap_icon, emit_camera_preview_with_shaper, emit_capture_element_with_shaper, emit_icon,
    emit_image, emit_image_cropper, emit_image_ex_with_shaper, emit_image_icon,
    emit_loading_overlay, emit_lottie_visual_source_with_shaper, emit_map_control_with_shaper,
    emit_marquee_text_with_shaper, emit_media_player_element_with_shaper,
    emit_media_transport_controls, emit_parallax_view_with_shaper, emit_path_icon, emit_progress,
    emit_radial_gauge, emit_radial_gradient_brush_with_shaper, emit_refresh_container,
    emit_rive_player_with_shaper, emit_scroll_presenter_with_shaper, emit_scroll_view,
    emit_scroll_viewer_with_shaper, emit_shield_with_shaper, emit_skeleton, emit_spinner,
    emit_symbol_icon_with_shaper, emit_task_hud, emit_tile_control_with_shaper,
    emit_web_view_2_with_shaper, AlertDesc, AnimatedIconDesc, AnimatedVisualPlayerDesc,
    AnnotatedScrollBarDesc, AvatarDesc, AvatarGroupDesc, BadgeDesc, BadgeVariant, BannerDesc,
    BitmapIconDesc, CameraPreviewDesc, CaptureElementDesc, IconDesc, ImageCropperDesc, ImageDesc,
    ImageExDesc, ImageIconDesc, LoadingOverlayDesc, LottieVisualSourceDesc, MapControlDesc,
    MarqueeTextDesc, MediaPlayerElementDesc, MediaTransportControlsDesc,
    MediaTransportControlsState, MediaTransportLayout, ObjectFit, ParallaxViewDesc, PathIconDesc,
    Presence, ProgressDesc, ProgressState, RadialGaugeDesc, RadialGradientBrushDesc,
    RefreshContainerDesc, RivePlayerDesc, ScrollBarVisibility, ScrollPresenterDesc, ScrollState,
    ScrollViewDesc, ScrollViewerDesc, Severity, ShieldDesc, SkeletonDesc, SkeletonState,
    SpinnerDesc, SymbolIconDesc, TaskActivityItem, TaskHudDesc, TaskStatus, TileControlDesc,
    WebView2Desc, WidgetCatalogId, WidgetOutput,
};

use crate::canvas::{AlignX, AlignY};
use crate::pages::{DemoCtx, KnobSpec};

// ---------------------------------------------------------------------------
// 各组件专属属性旋钮定义（每个旋钮均在 `render` 中 100% 接线生效）
// ---------------------------------------------------------------------------

const KNOBS_PROGRESS_BAR: &[KnobSpec] = &[
    KnobSpec::slider("Value", 0.0, 100.0, 5.0, 65.0, "%"),
    KnobSpec::toggle("Indeterminate", false),
];

const KNOBS_PROGRESS_RING: &[KnobSpec] = &[
    KnobSpec::slider("Phase", 0.0, 100.0, 5.0, 25.0, "%"),
    KnobSpec::slider("Size", 20.0, 64.0, 4.0, 36.0, "px"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_LOADING_OVERLAY: &[KnobSpec] = &[
    KnobSpec::toggle("Active", true),
    KnobSpec::slider("Phase", 0.0, 100.0, 5.0, 35.0, "%"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_INFO_BAR: &[KnobSpec] = &[
    KnobSpec::segmented("Severity", &["Info", "Success", "Warning", "Error"], 0),
    KnobSpec::toggle("Dismissible", true),
    KnobSpec::toggle("Show Icon", true),
];

const KNOBS_BANNER: &[KnobSpec] = &[
    KnobSpec::segmented("Severity", &["Info", "Success", "Warning", "Error"], 0),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_INFO_BADGE: &[KnobSpec] = &[
    KnobSpec::segmented(
        "Variant",
        &["Neutral", "Primary", "Success", "Warning", "Error"],
        1,
    ),
    KnobSpec::toggle("Show Dot", true),
    KnobSpec::toggle("Dot Only", false),
];

const KNOBS_SKELETON: &[KnobSpec] = &[
    KnobSpec::toggle("Animated", true),
    KnobSpec::slider("Shimmer Phase", 0.0, 100.0, 5.0, 30.0, "%"),
];

const KNOBS_RADIAL_GAUGE: &[KnobSpec] = &[
    KnobSpec::slider("Value", 0.0, 100.0, 5.0, 65.0, "%"),
    KnobSpec::slider("Segments", 4.0, 24.0, 2.0, 12.0, ""),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_TASK_HUD: &[KnobSpec] = &[
    KnobSpec::slider("Progress", 0.0, 100.0, 5.0, 60.0, "%"),
    KnobSpec::toggle("Collapsed", false),
    KnobSpec::segmented("Status", &["Running", "Warning", "Completed", "Failed"], 0),
];

const KNOBS_PERSON_PICTURE: &[KnobSpec] = &[
    KnobSpec::segmented(
        "Presence",
        &["None", "Online", "Away", "Busy", "Offline"],
        1,
    ),
    KnobSpec::slider("Size", 32.0, 72.0, 4.0, 48.0, "px"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_AVATAR_GROUP: &[KnobSpec] = &[
    KnobSpec::slider("Max Visible", 1.0, 5.0, 1.0, 3.0, ""),
    KnobSpec::slider("Overlap", 16.0, 36.0, 2.0, 24.0, "px"),
];

const KNOBS_IMAGE: &[KnobSpec] = &[
    KnobSpec::segmented("ObjectFit", &["Fill", "Contain", "Cover", "None"], 2),
    KnobSpec::slider("Radius", 0.0, 24.0, 2.0, 8.0, "px"),
    KnobSpec::toggle("Border", true),
];

const KNOBS_FONT_ICON: &[KnobSpec] = &[
    KnobSpec::slider("Size", 20.0, 56.0, 4.0, 32.0, "px"),
    KnobSpec::segmented("Tint", &["Primary", "Success", "Warning", "Error"], 0),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_IMAGE_CROPPER: &[KnobSpec] = &[
    KnobSpec::slider("Inset", 8.0, 48.0, 4.0, 24.0, "px"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_SCROLL_VIEW: &[KnobSpec] = &[
    KnobSpec::slider("Scroll Offset", 0.0, 100.0, 5.0, 25.0, "%"),
    KnobSpec::segmented("Visibility", &["Auto", "Expanded", "Hidden"], 1),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_REFRESH_CONTAINER: &[KnobSpec] = &[
    KnobSpec::slider("Pull", 0.0, 100.0, 5.0, 60.0, "%"),
    KnobSpec::toggle("Refreshing", false),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_ANNOTATED_SCROLL_BAR: &[KnobSpec] = &[
    KnobSpec::slider("Thumb", 0.0, 100.0, 5.0, 45.0, "%"),
    KnobSpec::toggle("Show Preview", true),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_SYMBOL_ICON: &[KnobSpec] = &[
    KnobSpec::segmented("Symbol", &["Settings", "Search", "Home", "Favorite"], 0),
    KnobSpec::slider("Font Size", 14.0, 36.0, 2.0, 20.0, "px"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_BITMAP_ICON: &[KnobSpec] = &[
    KnobSpec::toggle("Monochrome", true),
    KnobSpec::slider("Size", 20.0, 56.0, 4.0, 32.0, "px"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_ICON_SELECTABLE: &[KnobSpec] = &[
    KnobSpec::slider("Size", 20.0, 56.0, 4.0, 32.0, "px"),
    KnobSpec::toggle("Selected", false),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_SCROLL_VIEWER: &[KnobSpec] = &[
    KnobSpec::slider("Scroll Ratio", 0.0, 100.0, 5.0, 25.0, "%"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_SCROLL_PRESENTER: &[KnobSpec] = &[
    KnobSpec::slider("Zoom", 0.5, 2.0, 0.25, 1.0, "x"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_MEDIA_TRANSPORT: &[KnobSpec] = &[
    KnobSpec::segmented("Layout", &["Full", "Compact"], 0),
    KnobSpec::toggle("Playing", false),
    KnobSpec::slider("Buffered", 0.0, 100.0, 5.0, 65.0, "%"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_MEDIA_PLAYER: &[KnobSpec] = &[
    KnobSpec::slider("Progress", 0.0, 100.0, 5.0, 30.0, "%"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_ANIMATED_ICON: &[KnobSpec] = &[
    KnobSpec::slider("Progress", 0.0, 100.0, 5.0, 35.0, "%"),
    KnobSpec::slider("Size", 24.0, 64.0, 4.0, 40.0, "px"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_ANIMATED_VISUAL_PLAYER: &[KnobSpec] = &[
    KnobSpec::slider("Progress", 0.0, 100.0, 5.0, 25.0, "%"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_PARALLAX_VIEW: &[KnobSpec] = &[
    KnobSpec::slider("Shift X", -24.0, 24.0, 2.0, 12.0, "px"),
    KnobSpec::slider("Shift Y", -16.0, 16.0, 2.0, 8.0, "px"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_WEB_VIEW2: &[KnobSpec] = &[
    KnobSpec::segmented("Target", &["Docs", "Localhost", "Offline"], 0),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_CAPTURE_ELEMENT: &[KnobSpec] = &[
    KnobSpec::segmented("Device", &["Front Cam", "USB 4K", "Virtual"], 0),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_MAP_CONTROL: &[KnobSpec] = &[
    KnobSpec::slider("Pin X", 10.0, 90.0, 5.0, 50.0, "%"),
    KnobSpec::slider("Pin Y", 10.0, 90.0, 5.0, 50.0, "%"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_LOTTIE_VISUAL_SOURCE: &[KnobSpec] = &[
    KnobSpec::segmented(
        "Source",
        &["spinner.json", "check.json", "confetti.json"],
        0,
    ),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_RADIAL_GRADIENT_BRUSH: &[KnobSpec] = &[
    KnobSpec::slider("Center X", 10.0, 90.0, 5.0, 50.0, "%"),
    KnobSpec::slider("Center Y", 10.0, 90.0, 5.0, 50.0, "%"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_CAMERA_PREVIEW: &[KnobSpec] = &[
    KnobSpec::segmented("Resolution", &["720p", "1080p", "4K"], 1),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_RIVE_PLAYER: &[KnobSpec] = &[
    KnobSpec::toggle("Playing", true),
    KnobSpec::segmented("State Machine", &["Idle", "Hover", "Action"], 0),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_MARQUEE_TEXT: &[KnobSpec] = &[
    KnobSpec::slider("Offset", 0.0, 120.0, 5.0, 0.0, "px"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_IMAGE_EX: &[KnobSpec] = &[
    KnobSpec::slider("Progress", 0.0, 100.0, 5.0, 65.0, "%"),
    KnobSpec::toggle("Cached", true),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_TILE_CONTROL: &[KnobSpec] = &[
    KnobSpec::slider("Tile Size", 12.0, 48.0, 4.0, 24.0, "px"),
    KnobSpec::slider("Offset X", 0.0, 32.0, 2.0, 0.0, "px"),
    KnobSpec::toggle("Disabled", false),
];

const KNOBS_SHIELD: &[KnobSpec] = &[
    KnobSpec::slider("Split Ratio", 25.0, 75.0, 5.0, 45.0, "%"),
    KnobSpec::segmented("Status", &["passing", "warning", "failing"], 0),
    KnobSpec::toggle("Disabled", false),
];

/// 返回该分类下各组件的专属属性旋钮；未覆盖时返回 `None` 走默认回退。
#[must_use]
pub const fn knobs_for(id: WidgetCatalogId) -> Option<&'static [KnobSpec]> {
    match id {
        WidgetCatalogId::ProgressBar => Some(KNOBS_PROGRESS_BAR),
        WidgetCatalogId::ProgressRing => Some(KNOBS_PROGRESS_RING),
        WidgetCatalogId::LoadingOverlay => Some(KNOBS_LOADING_OVERLAY),
        WidgetCatalogId::InfoBar => Some(KNOBS_INFO_BAR),
        WidgetCatalogId::Banner => Some(KNOBS_BANNER),
        WidgetCatalogId::InfoBadge => Some(KNOBS_INFO_BADGE),
        WidgetCatalogId::Skeleton => Some(KNOBS_SKELETON),
        WidgetCatalogId::RadialGauge => Some(KNOBS_RADIAL_GAUGE),
        WidgetCatalogId::TaskHud => Some(KNOBS_TASK_HUD),
        WidgetCatalogId::PersonPicture => Some(KNOBS_PERSON_PICTURE),
        WidgetCatalogId::AvatarGroup => Some(KNOBS_AVATAR_GROUP),
        WidgetCatalogId::Image => Some(KNOBS_IMAGE),
        WidgetCatalogId::FontIcon => Some(KNOBS_FONT_ICON),
        WidgetCatalogId::ImageCropper => Some(KNOBS_IMAGE_CROPPER),
        WidgetCatalogId::ScrollView => Some(KNOBS_SCROLL_VIEW),
        WidgetCatalogId::RefreshContainer => Some(KNOBS_REFRESH_CONTAINER),
        WidgetCatalogId::AnnotatedScrollBar => Some(KNOBS_ANNOTATED_SCROLL_BAR),
        WidgetCatalogId::SymbolIcon => Some(KNOBS_SYMBOL_ICON),
        WidgetCatalogId::BitmapIcon => Some(KNOBS_BITMAP_ICON),
        WidgetCatalogId::PathIcon | WidgetCatalogId::ImageIcon => Some(KNOBS_ICON_SELECTABLE),
        WidgetCatalogId::ScrollViewer => Some(KNOBS_SCROLL_VIEWER),
        WidgetCatalogId::ScrollPresenter => Some(KNOBS_SCROLL_PRESENTER),
        WidgetCatalogId::MediaTransportControls => Some(KNOBS_MEDIA_TRANSPORT),
        WidgetCatalogId::MediaPlayerElement => Some(KNOBS_MEDIA_PLAYER),
        WidgetCatalogId::AnimatedIcon => Some(KNOBS_ANIMATED_ICON),
        WidgetCatalogId::AnimatedVisualPlayer => Some(KNOBS_ANIMATED_VISUAL_PLAYER),
        WidgetCatalogId::ParallaxView => Some(KNOBS_PARALLAX_VIEW),
        WidgetCatalogId::WebView2 => Some(KNOBS_WEB_VIEW2),
        WidgetCatalogId::CaptureElement => Some(KNOBS_CAPTURE_ELEMENT),
        WidgetCatalogId::MapControl => Some(KNOBS_MAP_CONTROL),
        WidgetCatalogId::LottieVisualSource => Some(KNOBS_LOTTIE_VISUAL_SOURCE),
        WidgetCatalogId::RadialGradientBrush => Some(KNOBS_RADIAL_GRADIENT_BRUSH),
        WidgetCatalogId::CameraPreview => Some(KNOBS_CAMERA_PREVIEW),
        WidgetCatalogId::RivePlayer => Some(KNOBS_RIVE_PLAYER),
        WidgetCatalogId::MarqueeText => Some(KNOBS_MARQUEE_TEXT),
        WidgetCatalogId::ImageEx => Some(KNOBS_IMAGE_EX),
        WidgetCatalogId::TileControl => Some(KNOBS_TILE_CONTROL),
        WidgetCatalogId::Shield => Some(KNOBS_SHIELD),
        _ => None,
    }
}

/// 返回该分类下各组件的真实 API 示例代码；未覆盖时返回 `None` 走默认回退。
#[must_use]
pub const fn code_for(id: WidgetCatalogId) -> Option<&'static str> {
    match id {
        WidgetCatalogId::ProgressBar => Some(
            "let desc = ProgressDesc::new(rect).value(0.65).with_label(\"Download\");\n\
             let mut state = ProgressState::new();\n\
             state.jump_to(0.65);\n\
             let output = emit_progress(&desc, &state);",
        ),
        WidgetCatalogId::ProgressRing => Some(
            "let desc = SpinnerDesc::new(rect, 0.25);\n\
             let output = emit_spinner(&desc, state);",
        ),
        WidgetCatalogId::LoadingOverlay => Some(
            "let desc = LoadingOverlayDesc {\n\
             \x20   rect, active: true, phase: 0.35, label: \"Loading...\".into(), z: 100,\n\
             };\n\
             let output = emit_loading_overlay(&desc, state);",
        ),
        WidgetCatalogId::InfoBar => Some(
            "let desc = AlertDesc::new(rect, Severity::Info, \"System update\")\n\
             \x20   .with_message(\"Version 2.4 is ready.\")\n\
             \x20   .dismissible();\n\
             let output = emit_alert(node, &desc, &glyphs, state);",
        ),
        WidgetCatalogId::Banner => Some(
            "let desc = BannerDesc::new(rect, \"Hot reload ready\", Severity::Info);\n\
             let output = emit_banner(node, &desc, state, &glyphs);",
        ),
        WidgetCatalogId::InfoBadge => Some(
            "let desc = BadgeDesc::new(rect, \"Active\")\n\
             \x20   .variant(BadgeVariant::Primary)\n\
             \x20   .with_dot();\n\
             let output = emit_badge(&desc, &glyphs);",
        ),
        WidgetCatalogId::Skeleton => Some(
            "let desc = SkeletonDesc::new(rect).with_radius(4.0).animated();\n\
             let mut sk_state = SkeletonState::new();\n\
             sk_state.set_phase(0.3);\n\
             let output = emit_skeleton(&desc, &sk_state);",
        ),
        WidgetCatalogId::RadialGauge => Some(
            "let desc = RadialGaugeDesc::new(rect).value_norm(0.65).with_segments(12);\n\
             let output = emit_radial_gauge(node, &desc, state, &mut glyphs);",
        ),
        WidgetCatalogId::TaskHud => Some(
            "let tasks = vec![TaskActivityItem::new(1, \"Baking mipmaps\", 0.6)];\n\
             let desc = TaskHudDesc::new(rect, tasks).with_collapsed(false);\n\
             let output = emit_task_hud(node, &desc, state, &glyphs);",
        ),
        WidgetCatalogId::PersonPicture => Some(
            "let desc = AvatarDesc::new(rect, \"Ada Lovelace\").presence(Presence::Online);\n\
             let output = emit_avatar(node, &desc, &glyphs, state);",
        ),
        WidgetCatalogId::AvatarGroup => Some(
            "let mut desc = AvatarGroupDesc::new(rect, avatars);\n\
             desc.max_visible = 3;\n\
             let output = emit_avatar_group(&desc, &member_glyphs, &overflow_glyphs);",
        ),
        WidgetCatalogId::Image => Some(
            "let desc = ImageDesc::new(rect, Vec2::new(100.0, 100.0), 7)\n\
             \x20   .with_fit(ObjectFit::Cover)\n\
             \x20   .with_radius(8.0)\n\
             \x20   .with_border(1.0, Token::OUTLINE);\n\
             let output = emit_image(node, &desc, state);",
        ),
        WidgetCatalogId::FontIcon => Some(
            "let desc = IconDesc::new(rect, 1, Token::PRIMARY);\n\
             let output = emit_icon(node, &desc, state);",
        ),
        WidgetCatalogId::ImageCropper => Some(
            "let desc = ImageCropperDesc::new(rect).with_inset(24.0);\n\
             let output = emit_image_cropper(node, &desc, state, &mut glyphs);",
        ),
        WidgetCatalogId::ScrollView => Some(
            "let desc = ScrollViewDesc::new(rect, Vec2::new(rect.size.x, 1200.0))\n\
             \x20   .with_scrollbar_visibility(ScrollBarVisibility::AlwaysExpanded);\n\
             let mut scroll = ScrollState::new();\n\
             scroll.jump_to(&desc, Vec2::new(0.0, 240.0));\n\
             let output = emit_scroll_view(node, &desc, &scroll, state).output;",
        ),
        WidgetCatalogId::RefreshContainer => Some(
            "let desc = RefreshContainerDesc::new(rect).pull(0.6).refreshing(false);\n\
             let output = emit_refresh_container(node, &desc, state, &mut glyphs);",
        ),
        WidgetCatalogId::AnnotatedScrollBar => Some(
            "let desc = AnnotatedScrollBarDesc::new(rect).thumb(0.45).preview(0.45);\n\
             let output = emit_annotated_scroll_bar(node, &desc, state, &mut glyphs);",
        ),
        WidgetCatalogId::SymbolIcon => Some(
            "let desc = SymbolIconDesc::new(rect, \"\\u{E713}\").with_font_size(20.0);\n\
             let output = emit_symbol_icon_with_shaper(node, &desc, state, shape);",
        ),
        WidgetCatalogId::BitmapIcon => Some(
            "let desc = BitmapIconDesc::new(rect).with_monochrome(true);\n\
             let output = emit_bitmap_icon(node, &desc, state);",
        ),
        WidgetCatalogId::PathIcon => Some(
            "let desc = PathIconDesc::new(rect);\n\
             let output = emit_path_icon(node, &desc, state);",
        ),
        WidgetCatalogId::ImageIcon => Some(
            "let desc = ImageIconDesc::new(rect);\n\
             let output = emit_image_icon(node, &desc, state);",
        ),
        WidgetCatalogId::ScrollViewer => Some(
            "let desc = ScrollViewerDesc::default_parity(rect).with_scroll_ratio(0.25);\n\
             let output = emit_scroll_viewer_with_shaper(node, &desc, state, shape);",
        ),
        WidgetCatalogId::ScrollPresenter => Some(
            "let desc = ScrollPresenterDesc::default_parity(rect).with_zoom_factor(1.0);\n\
             let output = emit_scroll_presenter_with_shaper(node, &desc, state, shape);",
        ),
        WidgetCatalogId::MediaTransportControls => Some(
            "let desc = MediaTransportControlsDesc::new(rect)\n\
             \x20   .with_layout(MediaTransportLayout::Full)\n\
             \x20   .with_buffered_ratio(0.65);\n\
             let mtc_state = MediaTransportControlsState::new(120.0);\n\
             let output = emit_media_transport_controls(node, &desc, &mtc_state, state, &[]);",
        ),
        WidgetCatalogId::MediaPlayerElement => Some(
            "let desc = MediaPlayerElementDesc::new(rect, \"Media Preview\").with_progress(0.3);\n\
             let output = emit_media_player_element_with_shaper(node, &desc, state, shape);",
        ),
        WidgetCatalogId::AnimatedIcon => Some(
            "let desc = AnimatedIconDesc::new(rect).with_progress(0.35);\n\
             let output = emit_animated_icon(node, &desc, state);",
        ),
        WidgetCatalogId::AnimatedVisualPlayer => Some(
            "let desc = AnimatedVisualPlayerDesc::new(rect, \"Lottie Frame\").with_progress(0.25);\n\
             let output = emit_animated_visual_player_with_shaper(node, &desc, state, shape);",
        ),
        WidgetCatalogId::ParallaxView => Some(
            "let desc = ParallaxViewDesc::new(rect, \"Parallax Foreground\").with_shift(12.0, 8.0);\n\
             let output = emit_parallax_view_with_shaper(node, &desc, state, shape);",
        ),
        WidgetCatalogId::WebView2 => Some(
            "let desc = WebView2Desc::new(rect, \"https://example.invalid\", \"WebView2 Host Surface\");\n\
             let output = emit_web_view_2_with_shaper(node, &desc, state, shape);",
        ),
        WidgetCatalogId::CaptureElement => Some(
            "let desc = CaptureElementDesc::new(rect, \"Front Camera\");\n\
             let output = emit_capture_element_with_shaper(node, &desc, state, shape);",
        ),
        WidgetCatalogId::MapControl => Some(
            "let desc = MapControlDesc::new(rect, \"Map Viewport\").with_pin(0.5, 0.5);\n\
             let output = emit_map_control_with_shaper(node, &desc, state, shape);",
        ),
        WidgetCatalogId::LottieVisualSource => Some(
            "let desc = LottieVisualSourceDesc::new(rect, \"spinner.json\", 60);\n\
             let output = emit_lottie_visual_source_with_shaper(node, &desc, state, shape);",
        ),
        WidgetCatalogId::RadialGradientBrush => Some(
            "let desc = RadialGradientBrushDesc::default_parity(rect).with_center(0.5, 0.5);\n\
             let output = emit_radial_gradient_brush_with_shaper(node, &desc, state, shape);",
        ),
        WidgetCatalogId::CameraPreview => Some(
            "let desc = CameraPreviewDesc::new(rect, \"1080p\");\n\
             let output = emit_camera_preview_with_shaper(node, &desc, state, shape);",
        ),
        WidgetCatalogId::RivePlayer => Some(
            "let desc = RivePlayerDesc::new(rect, \"StateMachine\").with_playing(true);\n\
             let output = emit_rive_player_with_shaper(node, &desc, state, shape);",
        ),
        WidgetCatalogId::MarqueeText => Some(
            "let desc = MarqueeTextDesc::new(rect, \"Now Playing — Unbound UI\").with_offset_px(0.0);\n\
             let output = emit_marquee_text_with_shaper(node, &desc, state, shape);",
        ),
        WidgetCatalogId::ImageEx => Some(
            "let desc = ImageExDesc::new(rect, \"cover.png\").with_progress(0.65).with_cached(true);\n\
             let output = emit_image_ex_with_shaper(node, &desc, state, shape);",
        ),
        WidgetCatalogId::TileControl => Some(
            "let desc = TileControlDesc::new(rect, \"Tiled Surface\").with_tile_size(24.0);\n\
             let output = emit_tile_control_with_shaper(node, &desc, state, shape);",
        ),
        WidgetCatalogId::Shield => Some(
            "let desc = ShieldDesc::new(rect, \"build\", \"passing\").with_split_ratio(0.45);\n\
             let output = emit_shield_with_shaper(node, &desc, state, shape);",
        ),
        _ => None,
    }
}

/// 在卡片内绘制标准标题并返回主舞台矩形，同时向沙盒同步舞台几何。
fn begin_stage(ctx: &mut DemoCtx<'_, '_>, id: WidgetCatalogId) -> Rect {
    let rect = ctx.rect;
    let palette = *ctx.canvas.palette;
    let clicks = ctx.state.sandbox.get_clicks(id);
    let title_text = if clicks > 0 {
        format!(
            "{} • {} {}",
            id.module_name(),
            clicks,
            ctx.state.locale.pick("clicks", "次点击")
        )
    } else {
        id.module_name().to_owned()
    };

    ctx.canvas.text(
        &title_text,
        Rect::new(
            rect.origin.x + 16.0,
            rect.origin.y + 12.0,
            rect.size.x - 32.0,
            18.0,
        ),
        11.0,
        palette.text_muted,
        AlignX::Start,
        AlignY::Top,
    );

    let stage = Rect::new(
        rect.origin.x + 24.0,
        rect.origin.y + 42.0,
        (rect.size.x - 48.0).max(40.0),
        (rect.size.y - 66.0).max(40.0),
    );
    ctx.state.sandbox.set_stage_rect(id, stage);
    stage
}

/// 将滑块旋钮索引解析为整数选项索引。
fn seg_idx(ctx: &DemoCtx<'_, '_>, index: usize) -> usize {
    ctx.knob(index).round().max(0.0) as usize
}

/// 渲染该分类下组件的真实交互舞台；已处理返回 `true`，否则返回 `false` 走默认回退。
#[expect(clippy::too_many_lines)]
pub fn render(ctx: &mut DemoCtx<'_, '_>, id: WidgetCatalogId) -> bool {
    if knobs_for(id).is_none() {
        return false;
    }

    let stage = begin_stage(ctx, id);
    let node = ctx.part(1);
    let checked = ctx.state.sandbox.get_toggle(id);
    let selected_idx = ctx.state.sandbox.get_selected(id);
    let base_selected = checked || selected_idx > 0;
    let o = stage.origin;

    let output: WidgetOutput = match id {
        WidgetCatalogId::ProgressBar => {
            let value_norm = (ctx.knob(0) / 100.0).clamp(0.0, 1.0);
            let indeterminate = ctx.knob_on(1);
            let bar_r = Rect::new(o.x, o.y + 16.0, stage.size.x, 10.0);
            let desc = if indeterminate {
                ProgressDesc::new(bar_r)
                    .indeterminate()
                    .with_label("Progress")
            } else {
                ProgressDesc::new(bar_r)
                    .value(value_norm)
                    .with_label("Progress")
            };
            let mut progress_state = ProgressState::new();
            if indeterminate {
                progress_state.tick(value_norm * 1.5, None, true);
            } else {
                progress_state.jump_to(value_norm);
            }
            let mut out = emit_progress(&desc, &progress_state);
            let label = if indeterminate {
                "Indeterminate".to_owned()
            } else {
                format!("{:.0}%", value_norm * 100.0)
            };
            let g = ctx.canvas.shape(&label, Vec2::new(o.x, o.y + 36.0), 12.0);
            push_glyphs(
                &g,
                Token::TEXT_SECONDARY,
                desc.z + 1,
                &mut out.primitives,
                &mut out.payloads,
            );
            out
        }
        WidgetCatalogId::ProgressRing => {
            let phase = (ctx.knob(0) / 100.0).clamp(0.0, 1.0);
            let size = ctx
                .knob(1)
                .clamp(20.0, stage.size.x.min(stage.size.y).max(20.0));
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let ring_r = Rect::new(
                o.x + (stage.size.x - size) * 0.5,
                o.y + (stage.size.y - size) * 0.5,
                size,
                size,
            );
            let desc = SpinnerDesc::new(ring_r, phase);
            emit_spinner(&desc, state)
        }
        WidgetCatalogId::LoadingOverlay => {
            let active = ctx.knob_on(0);
            let phase = (ctx.knob(1) / 100.0).clamp(0.0, 1.0);
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let desc = LoadingOverlayDesc {
                rect: stage,
                active,
                phase,
                label: "Loading...".to_owned(),
                z: 100,
            };
            let mut out = emit_loading_overlay(&desc, state);
            if active {
                let lbl_r = Rect::new(o.x, o.y + stage.size.y * 0.5 + 26.0, stage.size.x, 20.0);
                let (g, _) = ctx.canvas.layout_text(
                    "Loading...",
                    lbl_r,
                    12.5,
                    AlignX::Center,
                    AlignY::Center,
                );
                push_glyphs(
                    &g,
                    Token::TEXT_SECONDARY,
                    desc.z + 2,
                    &mut out.primitives,
                    &mut out.payloads,
                );
            }
            out
        }
        WidgetCatalogId::InfoBar => {
            let (severity, title, msg) = match seg_idx(ctx, 0) % 4 {
                0 => (
                    Severity::Info,
                    "System update available",
                    "Version 2.4 includes Vulkan frame pacing fixes.",
                ),
                1 => (
                    Severity::Success,
                    "Build succeeded",
                    "All components compiled with zero warnings.",
                ),
                2 => (
                    Severity::Warning,
                    "Low disk space",
                    "Less than 2 GB remaining on the asset cache volume.",
                ),
                _ => (
                    Severity::Error,
                    "Connection lost",
                    "Unable to reach the remote telemetry endpoint.",
                ),
            };
            let dismissible = ctx.knob_on(1);
            let show_icon = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, false, base_selected);
            let mut desc = AlertDesc::new(Rect::new(o.x, o.y, stage.size.x, 68.0), severity, title)
                .with_message(msg);
            if dismissible {
                desc = desc.dismissible();
            }
            let content = desc.content_rect();
            let text_x = if show_icon {
                content.origin.x
            } else {
                desc.rect.origin.x
                    + unbound_widgets::ALERT_ACCENT_WIDTH
                    + unbound_widgets::ALERT_PADDING
            };
            let mut alert_glyphs =
                ctx.canvas
                    .shape(title, Vec2::new(text_x, content.origin.y), 13.0);
            alert_glyphs.extend(ctx.canvas.shape(
                msg,
                Vec2::new(text_x, content.origin.y + 20.0),
                11.5,
            ));
            let mut out = emit_alert(node, &desc, &alert_glyphs, state);
            if !show_icon && out.primitives.len() >= 5 {
                for p in out.primitives.iter_mut().skip(2).take(3) {
                    p.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(p.depth_u16(), 0.0);
                }
            }
            out
        }
        WidgetCatalogId::Banner => {
            let (severity, msg) = match seg_idx(ctx, 0) % 4 {
                0 => (Severity::Info, "Hot reload ready"),
                1 => (Severity::Success, "Connected to asset daemon"),
                2 => (Severity::Warning, "Shader cache rebuilding"),
                _ => (Severity::Error, "GPU device lost — recovering"),
            };
            let disabled = ctx.knob_on(1);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let bnr_r = Rect::new(o.x, o.y + 8.0, stage.size.x, 44.0);
            let desc = BannerDesc::new(bnr_r, msg, severity);
            let glyphs = ctx.canvas.shape(
                msg,
                Vec2::new(bnr_r.origin.x + 16.0, bnr_r.origin.y + 15.0),
                13.0,
            );
            emit_banner(node, &desc, state, &glyphs)
        }
        WidgetCatalogId::InfoBadge => {
            let (variant, text) = match seg_idx(ctx, 0) % 5 {
                0 => (BadgeVariant::Neutral, "Draft"),
                1 => (BadgeVariant::Primary, "Active"),
                2 => (BadgeVariant::Success, "Ready"),
                3 => (BadgeVariant::Warning, "Pending"),
                _ => (BadgeVariant::Error, "Failed"),
            };
            let show_dot = ctx.knob_on(1);
            let dot_only = ctx.knob_on(2);
            if dot_only {
                let dot_r = Rect::new(o.x, o.y + 8.0, 14.0, 14.0);
                let desc = BadgeDesc::status_dot(dot_r, variant);
                emit_badge(&desc, &[])
            } else {
                let badge_r = Rect::new(o.x, o.y + 4.0, 108.0, 26.0);
                let mut desc = BadgeDesc::new(badge_r, text).variant(variant);
                if show_dot {
                    desc = desc.with_dot();
                }
                let text_x = if show_dot { o.x + 22.0 } else { o.x + 12.0 };
                let (glyphs, _) = ctx.canvas.layout_text(
                    text,
                    Rect::new(
                        text_x,
                        badge_r.origin.y,
                        badge_r.size.x - 24.0,
                        badge_r.size.y,
                    ),
                    12.5,
                    AlignX::Start,
                    AlignY::Center,
                );
                emit_badge(&desc, &glyphs)
            }
        }
        WidgetCatalogId::Skeleton => {
            let animated = ctx.knob_on(0);
            let phase = (ctx.knob(1) / 100.0).clamp(0.0, 1.0);
            let mut sk_state = SkeletonState::new();
            sk_state.set_phase(phase);
            let mut avatar_s = SkeletonDesc::new(Rect::new(o.x, o.y, 40.0, 40.0)).with_radius(20.0);
            let mut line1_s = SkeletonDesc::new(Rect::new(
                o.x + 52.0,
                o.y + 4.0,
                (stage.size.x - 52.0).max(40.0) * 0.55,
                14.0,
            ));
            let mut line2_s = SkeletonDesc::new(Rect::new(
                o.x + 52.0,
                o.y + 24.0,
                (stage.size.x - 52.0).max(40.0) * 0.85,
                12.0,
            ));
            if animated {
                avatar_s = avatar_s.animated();
                line1_s = line1_s.animated();
                line2_s = line2_s.animated();
            }
            let mut out = emit_skeleton(&avatar_s, &sk_state);
            let l1 = emit_skeleton(&line1_s, &sk_state);
            let l2 = emit_skeleton(&line2_s, &sk_state);
            out.primitives.extend(l1.primitives);
            out.primitives.extend(l2.primitives);
            out
        }
        WidgetCatalogId::RadialGauge => {
            let value_norm = (ctx.knob(0) / 100.0).clamp(0.0, 1.0);
            let segments = (ctx.knob(1).round().max(4.0)) as usize;
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let side = stage.size.x.min(stage.size.y).min(170.0);
            let rg_r = Rect::new(
                o.x + (stage.size.x - side) * 0.5,
                o.y + (stage.size.y - side) * 0.5,
                side,
                side,
            );
            let desc = RadialGaugeDesc::new(rg_r)
                .value_norm(value_norm)
                .with_segments(segments)
                .disabled(disabled);
            let pct = format!("{:.0}%", value_norm * 100.0);
            let (mut glyphs, _) = ctx.canvas.layout_text(
                &pct,
                Rect::new(rg_r.center().x - 40.0, rg_r.center().y + 16.0, 80.0, 18.0),
                12.0,
                AlignX::Center,
                AlignY::Center,
            );
            emit_radial_gauge(node, &desc, state, &mut glyphs)
        }
        WidgetCatalogId::TaskHud => {
            let progress = (ctx.knob(0) / 100.0).clamp(0.0, 1.0);
            let collapsed = ctx.knob_on(1);
            let status = match seg_idx(ctx, 2) % 4 {
                0 => TaskStatus::Running,
                1 => TaskStatus::Warning,
                2 => TaskStatus::Completed,
                _ => TaskStatus::Failed,
            };
            let state = ctx.canvas.control_state(node, false, base_selected);
            let hud_h = if collapsed { 48.0 } else { 96.0 };
            let hud_r = Rect::new(o.x, o.y, stage.size.x.min(340.0), hud_h);
            let tasks = if collapsed {
                vec![TaskActivityItem::new(1, "Baking KTX2 mipmaps", progress)
                    .with_status(status, None)]
            } else {
                vec![
                    TaskActivityItem::new(1, "Baking KTX2 mipmaps", progress)
                        .with_status(status, None),
                    TaskActivityItem::new(2, "Indexing CJK Pinyin", 1.0)
                        .with_status(TaskStatus::Completed, None),
                ]
            };
            let desc = TaskHudDesc::new(hud_r, tasks).with_collapsed(collapsed);
            let mut glyphs = Vec::new();
            for (idx, task) in desc.tasks.iter().enumerate() {
                let y = hud_r.origin.y + 10.0 + idx as f32 * 40.0;
                let row_r = Rect::new(hud_r.origin.x + 12.0, y, hud_r.size.x - 44.0, 18.0);
                let txt = format!("{} ({:.0}%)", task.title, task.progress * 100.0);
                let (g, _) =
                    ctx.canvas
                        .layout_text(&txt, row_r, 11.5, AlignX::Start, AlignY::Center);
                glyphs.extend(g);
            }
            emit_task_hud(node, &desc, state, &glyphs)
        }
        WidgetCatalogId::PersonPicture => {
            let presence = match seg_idx(ctx, 0) % 5 {
                0 => None,
                1 => Some(Presence::Online),
                2 => Some(Presence::Away),
                3 => Some(Presence::Busy),
                _ => Some(Presence::Offline),
            };
            let side = ctx
                .knob(1)
                .clamp(28.0, stage.size.x.min(stage.size.y).max(28.0));
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let ava_r = Rect::new(
                o.x + (stage.size.x - side) * 0.5,
                o.y + (stage.size.y - side) * 0.5,
                side,
                side,
            );
            let mut desc = AvatarDesc::new(ava_r, "Ada Lovelace");
            if let Some(p) = presence {
                desc = desc.presence(p);
            }
            let initials = desc.initials();
            let (glyphs, _) = ctx.canvas.layout_text(
                &initials,
                desc.image_rect(),
                desc.font_size(),
                AlignX::Center,
                AlignY::Center,
            );
            emit_avatar(node, &desc, &glyphs, state)
        }
        WidgetCatalogId::AvatarGroup => {
            let max_visible = (ctx.knob(0).round().clamp(1.0, 5.0)) as usize;
            let overlap = ctx.knob(1).clamp(16.0, 36.0);
            let names = ["Alice", "Bob", "Carol", "Dave", "Eve", "Frank"];
            let avatars: Vec<AvatarDesc> = names
                .iter()
                .enumerate()
                .map(|(i, name)| {
                    AvatarDesc::new(Rect::new(o.x + i as f32 * overlap, o.y, 40.0, 40.0), *name)
                })
                .collect();
            let mut desc =
                AvatarGroupDesc::new(Rect::new(o.x, o.y + 8.0, stage.size.x, 40.0), avatars);
            desc.max_visible = max_visible;
            desc.overlap = overlap;
            let mut member_glyphs = Vec::with_capacity(desc.visible_count());
            for i in 0..desc.visible_count() {
                if let (Some(av), Some(r)) = (desc.avatars.get(i), desc.avatar_rect(i)) {
                    let (g, _) = ctx.canvas.layout_text(
                        &av.initials(),
                        r,
                        14.0,
                        AlignX::Center,
                        AlignY::Center,
                    );
                    member_glyphs.push(g);
                }
            }
            let overflow_glyphs =
                if let (Some(ov_r), ov_count) = (desc.overflow_rect(), desc.overflow()) {
                    let ov_label = format!("+{ov_count}");
                    ctx.canvas
                        .layout_text(&ov_label, ov_r, 13.0, AlignX::Center, AlignY::Center)
                        .0
                } else {
                    Vec::new()
                };
            emit_avatar_group(&desc, &member_glyphs, &overflow_glyphs)
        }
        WidgetCatalogId::Image => {
            let (fit, fit_label) = match seg_idx(ctx, 0) % 4 {
                0 => (ObjectFit::Fill, "Fill"),
                1 => (ObjectFit::Contain, "Contain"),
                2 => (ObjectFit::Cover, "Cover"),
                _ => (ObjectFit::None, "None"),
            };
            let radius = ctx.knob(1).clamp(0.0, 24.0);
            let has_border = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, false, base_selected);
            let img_r = Rect::new(o.x, o.y, stage.size.x.min(240.0), stage.size.y.min(140.0));
            let mut desc = ImageDesc::new(img_r, Vec2::new(100.0, 100.0), 7)
                .with_fit(fit)
                .with_radius(radius)
                .with_alt("Sample image");
            if has_border {
                desc = desc.with_border(1.5, Token::OUTLINE);
            }
            let mut out = emit_image(node, &desc, state);
            // 无外部 GPU 纹理绑定时，绘制矢量预览占位以直观反映圆角与边框旋钮变化
            out.primitives.push(outlined(
                img_r,
                radius,
                Token::SURFACE_SUNKEN,
                if has_border {
                    Token::CARD_BORDER
                } else {
                    Token::NONE
                },
                if has_border { 1.5 } else { 0.0 },
                0.0,
                desc.z,
            ));
            let sun_r = Rect::new(img_r.origin.x + 24.0, img_r.origin.y + 20.0, 22.0, 22.0);
            out.primitives
                .push(surface(sun_r, 11.0, Token::WARNING, desc.z + 1));
            let lbl = format!("Image (100x100 · {fit_label})");
            let (g, _) = ctx
                .canvas
                .layout_text(&lbl, img_r, 12.0, AlignX::Center, AlignY::Center);
            push_glyphs(
                &g,
                Token::TEXT_SECONDARY,
                desc.z + 2,
                &mut out.primitives,
                &mut out.payloads,
            );
            out
        }
        WidgetCatalogId::FontIcon => {
            let size = ctx.knob(0).clamp(20.0, 56.0);
            let tint = match seg_idx(ctx, 1) % 4 {
                0 => Token::PRIMARY,
                1 => Token::SUCCESS,
                2 => Token::WARNING,
                _ => Token::ERROR,
            };
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let icon_r = Rect::new(
                o.x + (stage.size.x - size) * 0.5,
                o.y + (stage.size.y - size) * 0.5,
                size,
                size,
            );
            let desc = IconDesc::new(icon_r, 1, tint);
            let mut out = emit_icon(node, &desc, state);
            let fg = if disabled { Token::TEXT_DISABLED } else { tint };
            out.primitives.push(outlined(
                icon_r,
                8.0,
                Token::SURFACE_SUNKEN,
                fg,
                1.0,
                0.0,
                desc.z,
            ));
            let cx = icon_r.center().x;
            let cy = icon_r.center().y;
            let s = size / 32.0;
            curve_stroke(
                [cx - 6.0 * s, cy],
                [cx - 1.5 * s, cy + 5.0 * s],
                2.0,
                fg,
                desc.z + 1,
                &mut out.primitives,
                &mut out.payloads,
            );
            curve_stroke(
                [cx - 1.5 * s, cy + 5.0 * s],
                [cx + 6.5 * s, cy - 4.5 * s],
                2.0,
                fg,
                desc.z + 1,
                &mut out.primitives,
                &mut out.payloads,
            );
            out
        }
        WidgetCatalogId::ImageCropper => {
            let inset = ctx.knob(0).clamp(8.0, 48.0);
            let disabled = ctx.knob_on(1);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let ic_r = Rect::new(o.x, o.y, stage.size.x.min(320.0), stage.size.y.max(120.0));
            let desc = ImageCropperDesc::new(ic_r)
                .with_inset(inset)
                .disabled(disabled);
            let (mut glyphs, _) = ctx.canvas.layout_text(
                "Crop",
                desc.crop_rect(),
                11.0,
                AlignX::Center,
                AlignY::Center,
            );
            emit_image_cropper(node, &desc, state, &mut glyphs)
        }
        WidgetCatalogId::ScrollView => {
            let offset_norm = (ctx.knob(0) / 100.0).clamp(0.0, 1.0);
            let vis = match seg_idx(ctx, 1) % 3 {
                0 => ScrollBarVisibility::Auto,
                1 => ScrollBarVisibility::AlwaysExpanded,
                _ => ScrollBarVisibility::Hidden,
            };
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let desc = ScrollViewDesc::new(stage, Vec2::new(stage.size.x, 1200.0))
                .with_scrollbar_visibility(vis);
            let mut scroll_state = ScrollState::new();
            scroll_state.jump_to(&desc, Vec2::new(0.0, offset_norm * desc.max_offset().y));
            let scroll_y = scroll_state.offset().y;
            let mut out = emit_scroll_view(node, &desc, &scroll_state, state).output;
            // 在视口内渲染随滚动偏移平移的真实示例行，便于直观验收鼠标拖拽与滚轮效果。
            let row_stride = 30.0_f32;
            let first_row = (scroll_y / row_stride).floor().max(0.0) as usize;
            let visible_rows = (stage.size.y / row_stride).ceil() as usize + 1;
            for idx in first_row..(first_row + visible_rows).min(40) {
                let row_y = o.y + idx as f32 * row_stride - scroll_y;
                if row_y < o.y + 22.0 || row_y + 18.0 > stage.max().y - 4.0 {
                    continue;
                }
                let line = format!(
                    "Item {:02}  -  y = {:.0} px",
                    idx + 1,
                    idx as f32 * row_stride
                );
                let g = ctx.canvas.shape(&line, Vec2::new(o.x + 14.0, row_y), 11.5);
                push_glyphs(
                    &g,
                    Token::TEXT_PRIMARY,
                    desc.z.saturating_sub(2),
                    &mut out.primitives,
                    &mut out.payloads,
                );
            }
            let txt = format!(
                "ScrollView offset: {:.0} / {:.0} px",
                scroll_y,
                desc.max_offset().y
            );
            let g = ctx
                .canvas
                .shape(&txt, Vec2::new(o.x + 12.0, o.y + 6.0), 12.0);
            push_glyphs(
                &g,
                Token::TEXT_SECONDARY,
                desc.z + 1,
                &mut out.primitives,
                &mut out.payloads,
            );
            out
        }
        WidgetCatalogId::RefreshContainer => {
            let pull = (ctx.knob(0) / 100.0).clamp(0.0, 1.0);
            let refreshing = ctx.knob_on(1);
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let rf_r = Rect::new(o.x, o.y, stage.size.x.min(280.0), stage.size.y.max(120.0));
            let desc = RefreshContainerDesc::new(rf_r)
                .pull(pull)
                .refreshing(refreshing)
                .disabled(disabled);
            let label = if refreshing {
                "Refreshing..."
            } else {
                "Pull to refresh"
            };
            let (mut glyphs, _) = ctx.canvas.layout_text(
                label,
                desc.content_rect(),
                13.5,
                AlignX::Center,
                AlignY::Center,
            );
            emit_refresh_container(node, &desc, state, &mut glyphs)
        }
        WidgetCatalogId::AnnotatedScrollBar => {
            let thumb = (ctx.knob(0) / 100.0).clamp(0.0, 1.0);
            let show_preview = ctx.knob_on(1);
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let bar_x = o.x + (stage.size.x - 16.0).max(0.0) * 0.72;
            let as_r = Rect::new(bar_x, o.y, 16.0, stage.size.y.max(100.0));
            let mut desc = AnnotatedScrollBarDesc::new(as_r)
                .thumb(thumb)
                .disabled(disabled);
            if show_preview {
                desc = desc.preview(thumb);
            }
            let mut glyphs = Vec::new();
            for (index, label) in desc.labels.iter().enumerate() {
                let tick = desc.tick_rect(index);
                glyphs.extend(ctx.canvas.shape(
                    label,
                    Vec2::new(tick.origin.x + 12.0, tick.origin.y - 6.0),
                    9.5,
                ));
            }
            if show_preview {
                let pct = format!("{:.0}%", thumb * 100.0);
                let (pv, _) = ctx.canvas.layout_text(
                    &pct,
                    desc.preview_rect(),
                    10.5,
                    AlignX::Center,
                    AlignY::Center,
                );
                glyphs.extend(pv);
            }
            emit_annotated_scroll_bar(node, &desc, state, &mut glyphs)
        }
        WidgetCatalogId::SymbolIcon => {
            let glyph = match seg_idx(ctx, 0) % 4 {
                0 => "\u{E713}",
                1 => "\u{E721}",
                2 => "\u{E80F}",
                _ => "\u{E734}",
            };
            let font_size = ctx.knob(1).clamp(14.0, 36.0);
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let side = (font_size + 16.0).clamp(32.0, 56.0);
            let icon_r = Rect::new(
                o.x + (stage.size.x - side) * 0.5,
                o.y + (stage.size.y - side) * 0.5,
                side,
                side,
            );
            let desc = SymbolIconDesc::new(icon_r, glyph).with_font_size(font_size);
            emit_symbol_icon_with_shaper(node, &desc, state, |t, p, s| ctx.canvas.shape(t, p, s))
        }
        WidgetCatalogId::BitmapIcon => {
            let monochrome = ctx.knob_on(0);
            let size = ctx.knob(1).clamp(20.0, 56.0);
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let icon_r = Rect::new(
                o.x + (stage.size.x - size) * 0.5,
                o.y + (stage.size.y - size) * 0.5,
                size,
                size,
            );
            let desc = BitmapIconDesc::new(icon_r).with_monochrome(monochrome);
            emit_bitmap_icon(node, &desc, state)
        }
        WidgetCatalogId::PathIcon => {
            let size = ctx.knob(0).clamp(20.0, 56.0);
            let selected = ctx.knob_on(1) || base_selected;
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, selected);
            let icon_r = Rect::new(
                o.x + (stage.size.x - size) * 0.5,
                o.y + (stage.size.y - size) * 0.5,
                size,
                size,
            );
            let desc = PathIconDesc::new(icon_r);
            emit_path_icon(node, &desc, state)
        }
        WidgetCatalogId::ImageIcon => {
            let size = ctx.knob(0).clamp(20.0, 56.0);
            let selected = ctx.knob_on(1) || base_selected;
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, selected);
            let icon_r = Rect::new(
                o.x + (stage.size.x - size) * 0.5,
                o.y + (stage.size.y - size) * 0.5,
                size,
                size,
            );
            let desc = ImageIconDesc::new(icon_r);
            emit_image_icon(node, &desc, state)
        }
        WidgetCatalogId::ScrollViewer => {
            let ratio = (ctx.knob(0) / 100.0).clamp(0.0, 1.0);
            let disabled = ctx.knob_on(1);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let desc = ScrollViewerDesc::default_parity(stage).with_scroll_ratio(ratio);
            emit_scroll_viewer_with_shaper(node, &desc, state, |t, p, s| ctx.canvas.shape(t, p, s))
        }
        WidgetCatalogId::ScrollPresenter => {
            let zoom = ctx.knob(0).clamp(0.5, 2.0);
            let disabled = ctx.knob_on(1);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let desc = ScrollPresenterDesc::default_parity(stage).with_zoom_factor(zoom);
            emit_scroll_presenter_with_shaper(node, &desc, state, |t, p, s| {
                ctx.canvas.shape(t, p, s)
            })
        }
        WidgetCatalogId::MediaTransportControls => {
            let layout = if seg_idx(ctx, 0) % 2 == 0 {
                MediaTransportLayout::Full
            } else {
                MediaTransportLayout::Compact
            };
            let playing = ctx.knob_on(1);
            let buffered = (ctx.knob(2) / 100.0).clamp(0.0, 1.0);
            let disabled = ctx.knob_on(3);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let height: f32 = match layout {
                MediaTransportLayout::Full => 88.0,
                MediaTransportLayout::Compact => 44.0,
            };
            let mtc_r = Rect::new(o.x, o.y, stage.size.x, height.min(stage.size.y));
            let desc = MediaTransportControlsDesc::new(mtc_r)
                .with_layout(layout)
                .with_buffered_ratio(buffered);
            let mut mtc_state = MediaTransportControlsState::new(120.0);
            mtc_state.playing = playing;
            mtc_state.progress.set_position_seconds(36.0);
            emit_media_transport_controls(node, &desc, &mtc_state, state, &[])
        }
        WidgetCatalogId::MediaPlayerElement => {
            let progress = (ctx.knob(0) / 100.0).clamp(0.0, 1.0);
            let disabled = ctx.knob_on(1);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let desc = MediaPlayerElementDesc::new(stage, "Media Preview").with_progress(progress);
            emit_media_player_element_with_shaper(node, &desc, state, |t, p, s| {
                ctx.canvas.shape(t, p, s)
            })
        }
        WidgetCatalogId::AnimatedIcon => {
            let progress = (ctx.knob(0) / 100.0).clamp(0.0, 1.0);
            let size = ctx.knob(1).clamp(24.0, 64.0);
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let icon_r = Rect::new(
                o.x + (stage.size.x - size) * 0.5,
                o.y + (stage.size.y - size) * 0.5,
                size,
                size,
            );
            let desc = AnimatedIconDesc::new(icon_r).with_progress(progress);
            emit_animated_icon(node, &desc, state)
        }
        WidgetCatalogId::AnimatedVisualPlayer => {
            let progress = (ctx.knob(0) / 100.0).clamp(0.0, 1.0);
            let disabled = ctx.knob_on(1);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let desc = AnimatedVisualPlayerDesc::new(stage, "Lottie Frame").with_progress(progress);
            emit_animated_visual_player_with_shaper(node, &desc, state, |t, p, s| {
                ctx.canvas.shape(t, p, s)
            })
        }
        WidgetCatalogId::ParallaxView => {
            let shift_x = ctx.knob(0);
            let shift_y = ctx.knob(1);
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let desc =
                ParallaxViewDesc::new(stage, "Parallax Foreground").with_shift(shift_x, shift_y);
            emit_parallax_view_with_shaper(node, &desc, state, |t, p, s| ctx.canvas.shape(t, p, s))
        }
        WidgetCatalogId::WebView2 => {
            let (url, status) = match seg_idx(ctx, 0) % 3 {
                0 => ("https://docs.unbound-ui.dev", "WebView2 Ready"),
                1 => ("http://127.0.0.1:8080/preview", "Dev Server Attached"),
                _ => ("about:blank", "Offline Fallback"),
            };
            let disabled = ctx.knob_on(1);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let desc = WebView2Desc::new(stage, url, status);
            emit_web_view_2_with_shaper(node, &desc, state, |t, p, s| ctx.canvas.shape(t, p, s))
        }
        WidgetCatalogId::CaptureElement => {
            let device = match seg_idx(ctx, 0) % 3 {
                0 => "Front Camera (1080p)",
                1 => "USB 4K Capture",
                _ => "Virtual Feed",
            };
            let disabled = ctx.knob_on(1);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let desc = CaptureElementDesc::new(stage, device);
            emit_capture_element_with_shaper(node, &desc, state, |t, p, s| {
                ctx.canvas.shape(t, p, s)
            })
        }
        WidgetCatalogId::MapControl => {
            let pin_x = (ctx.knob(0) / 100.0).clamp(0.0, 1.0);
            let pin_y = (ctx.knob(1) / 100.0).clamp(0.0, 1.0);
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let desc = MapControlDesc::new(stage, "Map Viewport").with_pin(pin_x, pin_y);
            emit_map_control_with_shaper(node, &desc, state, |t, p, s| ctx.canvas.shape(t, p, s))
        }
        WidgetCatalogId::LottieVisualSource => {
            let (name, frames) = match seg_idx(ctx, 0) % 3 {
                0 => ("spinner.json", 60),
                1 => ("check.json", 45),
                _ => ("confetti.json", 90),
            };
            let disabled = ctx.knob_on(1);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let desc = LottieVisualSourceDesc::new(stage, name, frames);
            emit_lottie_visual_source_with_shaper(node, &desc, state, |t, p, s| {
                ctx.canvas.shape(t, p, s)
            })
        }
        WidgetCatalogId::RadialGradientBrush => {
            let cx = (ctx.knob(0) / 100.0).clamp(0.0, 1.0);
            let cy = (ctx.knob(1) / 100.0).clamp(0.0, 1.0);
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let desc = RadialGradientBrushDesc::default_parity(stage).with_center(cx, cy);
            emit_radial_gradient_brush_with_shaper(node, &desc, state, |t, p, s| {
                ctx.canvas.shape(t, p, s)
            })
        }
        WidgetCatalogId::CameraPreview => {
            let badge = match seg_idx(ctx, 0) % 3 {
                0 => "720p",
                1 => "1080p",
                _ => "4K",
            };
            let disabled = ctx.knob_on(1);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let desc = CameraPreviewDesc::new(stage, badge);
            emit_camera_preview_with_shaper(node, &desc, state, |t, p, s| ctx.canvas.shape(t, p, s))
        }
        WidgetCatalogId::RivePlayer => {
            let is_playing = ctx.knob_on(0);
            let machine = match seg_idx(ctx, 1) % 3 {
                0 => "Idle",
                1 => "Hover",
                _ => "Action",
            };
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let desc = RivePlayerDesc::new(stage, machine).with_playing(is_playing);
            emit_rive_player_with_shaper(node, &desc, state, |t, p, s| ctx.canvas.shape(t, p, s))
        }
        WidgetCatalogId::MarqueeText => {
            let offset_px = ctx.knob(0).max(0.0);
            let disabled = ctx.knob_on(1);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let bar_r = Rect::new(o.x, o.y + 12.0, stage.size.x, 36.0);
            let desc =
                MarqueeTextDesc::new(bar_r, "Now Playing — Unbound UI GPU-Native Marquee Text")
                    .with_offset_px(offset_px);
            emit_marquee_text_with_shaper(node, &desc, state, |t, p, s| ctx.canvas.shape(t, p, s))
        }
        WidgetCatalogId::ImageEx => {
            let progress = (ctx.knob(0) / 100.0).clamp(0.0, 1.0);
            let cached = ctx.knob_on(1);
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let desc = ImageExDesc::new(stage, "cover.png")
                .with_progress(progress)
                .with_cached(cached);
            emit_image_ex_with_shaper(node, &desc, state, |t, p, s| ctx.canvas.shape(t, p, s))
        }
        WidgetCatalogId::TileControl => {
            let tile_size = ctx.knob(0).clamp(12.0, 48.0);
            let offset_x = ctx.knob(1);
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let desc = TileControlDesc::new(stage, "Tiled Surface")
                .with_tile_size(tile_size)
                .with_offset(offset_x, 0.0);
            emit_tile_control_with_shaper(node, &desc, state, |t, p, s| ctx.canvas.shape(t, p, s))
        }
        WidgetCatalogId::Shield => {
            let split_ratio = (ctx.knob(0) / 100.0).clamp(0.2, 0.8);
            let status = match seg_idx(ctx, 1) % 3 {
                0 => "passing",
                1 => "warning",
                _ => "failing",
            };
            let disabled = ctx.knob_on(2);
            let state = ctx.canvas.control_state(node, disabled, base_selected);
            let sh_r = Rect::new(
                o.x + (stage.size.x - 160.0).max(0.0) * 0.5,
                o.y + (stage.size.y - 28.0).max(0.0) * 0.5,
                stage.size.x.min(160.0),
                28.0,
            );
            let desc = ShieldDesc::new(sh_r, "build", status).with_split_ratio(split_ratio);
            emit_shield_with_shaper(node, &desc, state, |t, p, s| ctx.canvas.shape(t, p, s))
        }
        _ => return false,
    };

    ctx.canvas.widget_output(id, node, &output);
    true
}
