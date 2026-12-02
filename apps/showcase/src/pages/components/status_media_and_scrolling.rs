//! `status_media_and_scrolling` 分类组件的真实交互示例、专属旋钮与 API 代码片段。
//! lang-allow: bilingual showcase labels and widget API snippets

use unbound_widgets::WidgetCatalogId;

use crate::pages::{DemoCtx, KnobSpec};

/// 返回该分类下各组件的专属属性旋钮；未覆盖时返回 `None` 走默认回退。
#[must_use]
pub const fn knobs_for(_id: WidgetCatalogId) -> Option<&'static [KnobSpec]> {
    None
}

/// 返回该分类下各组件的真实 API 示例代码；未覆盖时返回 `None` 走默认回退。
#[must_use]
pub const fn code_for(_id: WidgetCatalogId) -> Option<&'static str> {
    None
}

/// 渲染该分类下组件的真实交互舞台；已处理返回 `true`，否则返回 `false` 走默认回退。
pub fn render(_ctx: &mut DemoCtx<'_, '_>, _id: WidgetCatalogId) -> bool {
    false
}
