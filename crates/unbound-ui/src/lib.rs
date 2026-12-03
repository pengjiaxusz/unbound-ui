//! `unbound-ui` 外部桌面应用统一入口（Facade）。
//!
//! 对外隐藏内部 20 余个底层 crate 的复杂组装细节，提供：
//! - [`run_app`] + [`UnboundApp`]：默认自带无边框自绘标题栏、Vulkan 交换链、`AtlasSet`
//!   字形图集、`FramePacer` 静止零渲染节流与跨线程 [`WakeHandle`]；
//! - [`UiCanvas`] + [`TextSystem`]：开箱即用的圆角矩形、文本塑形与 `unbound-widgets` 渲染；
//! - [`unbound_headless`] / [`unbound_theme`] / [`unbound_widgets`] 重导出。

pub mod app;
pub mod canvas;
pub mod text;

pub use app::{
    hit_test_title_bar, run_app, AppConfig, AppContext, TitleBarHit, TitleBarRegions, UnboundApp,
    WakeHandle, WorkspaceConfig, DEFAULT_TITLE_BAR_HEIGHT,
};
pub use canvas::UiCanvas;
pub use text::TextSystem;

pub use unbound_headless::{Frame, FrameBuilder, Harness, NodeKind, Report};
pub use unbound_math::{Rect, Vec2};
pub use unbound_theme::{Palette, ThemeKind, ThemeLut, ThemeSet, Token};
pub use unbound_widgets::title_bar_widget::TitleBarWidgetDesc;
pub use unbound_widgets::{ControlState, PointerPhase, WidgetOutput};
