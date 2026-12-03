//! 高层导航视图封装（`NavigationShell`）与 `NavigationView` 常用类型重导出。
//!
//! 面向外部桌面应用提供开箱即用的 Win11 Fluent 左侧透明云母导航轨 + 右侧圆角内容卡片壳层：
//! - 自动托管 `NavigationViewDesc` 与 `NavigationViewState`；
//! - 自动随视口尺寸同步布局，输出右侧内容区矩形（`content_rect` / `content_inner_rect`）；
//! - 一键路由指针悬停、点击命中与 [`UiCanvas`] 绘制。

use unbound_math::{Rect, Vec2};
use unbound_widgets::ControlState;

pub use unbound_widgets::navigation_view::{
    emit_navigation_view, NavigationViewBackButtonVisible, NavigationViewDesc,
    NavigationViewDisplayMode, NavigationViewEvent, NavigationViewIcon, NavigationViewItem,
    NavigationViewItemHeader, NavigationViewItemSeparator, NavigationViewLayout,
    NavigationViewMenuItem, NavigationViewPaneDisplayMode, NavigationViewState,
    NAVIGATION_VIEW_SETTINGS_ID,
};

use crate::canvas::UiCanvas;

/// 默认导航壳层保留节点 ID。
const DEFAULT_NAV_SHELL_NODE_ID: u64 = 0x4E41_5653_0001;

/// 开箱即用的高层导航壳层封装，托管布局、云母透明导航轨与点击/悬停路由。
#[derive(Clone, Debug)]
pub struct NavigationShell {
    desc: NavigationViewDesc,
    state: NavigationViewState,
    node_id: u64,
    last_layout: NavigationViewLayout,
}

impl NavigationShell {
    /// 以主菜单项列表创建默认左侧导航壳层（云母透明导航轨 + 右侧圆角内容区）。
    #[must_use]
    pub fn new(menu_items: Vec<NavigationViewMenuItem>) -> Self {
        let mut desc = NavigationViewDesc::new(Rect::ZERO, menu_items);
        desc.pane_display_mode = NavigationViewPaneDisplayMode::Left;
        desc.is_pane_open = true;
        desc.is_settings_visible = false;
        desc.is_back_button_visible = NavigationViewBackButtonVisible::Collapsed;
        let state = NavigationViewState::from_desc(&desc);
        let last_layout = desc.compute_layout(&state);
        Self {
            desc,
            state,
            node_id: DEFAULT_NAV_SHELL_NODE_ID,
            last_layout,
        }
    }

    /// 设置内容区顶部页头主标题。
    #[must_use]
    pub fn with_header(mut self, header: impl Into<String>) -> Self {
        self.desc = self.desc.header(header);
        self
    }

    /// 设置导航窗格标题。
    #[must_use]
    pub fn with_pane_title(mut self, title: impl Into<String>) -> Self {
        self.desc = self.desc.pane_title(title);
        self
    }

    /// 设置底部页脚导航项列表。
    #[must_use]
    pub fn with_footer_items(mut self, items: Vec<NavigationViewMenuItem>) -> Self {
        self.desc = self.desc.footer_menu_items(items);
        self
    }

    /// 设置窗格显示模式（`Auto` / `Left` / `LeftCompact` / `LeftMinimal` / `Top`）。
    #[must_use]
    pub fn with_pane_display_mode(mut self, mode: NavigationViewPaneDisplayMode) -> Self {
        self.desc.pane_display_mode = mode;
        self
    }

    /// 设置是否显示底部内置 `Settings` 导航项。
    #[must_use]
    pub fn with_settings_visible(mut self, visible: bool) -> Self {
        self.desc.is_settings_visible = visible;
        self
    }

    /// 设置初始选中的导航项 ID。
    #[must_use]
    pub fn with_selected(mut self, item_id: u64) -> Self {
        self.desc.selected_item_id = Some(item_id);
        self.state
            .select_item(Some(item_id), item_id == NAVIGATION_VIEW_SETTINGS_ID);
        self
    }

    /// 同步容器边界矩形并求解最新布局（返回右侧内容区与导航轨几何）。
    pub fn sync_bounds(&mut self, bounds: Rect) -> &NavigationViewLayout {
        self.desc.rect = bounds;
        self.state.sync_viewport(&self.desc, bounds.size.x);
        self.last_layout = self.desc.compute_layout(&self.state);
        &self.last_layout
    }

    /// 当前选中的导航项 ID。
    #[must_use]
    pub fn selected_id(&self) -> Option<u64> {
        self.state.effective_selected_id(&self.desc)
    }

    /// 以编程方式切换当前选中导航项。
    pub fn select(&mut self, item_id: u64) {
        self.desc.selected_item_id = Some(item_id);
        self.state
            .select_item(Some(item_id), item_id == NAVIGATION_VIEW_SETTINGS_ID);
    }

    /// 最近一次布局求解得到的右侧/下方主内容区外壳矩形。
    #[must_use]
    pub const fn content_rect(&self) -> Rect {
        self.last_layout.content_rect
    }

    /// 最近一次布局求解得到的内容区内部留白矩形。
    #[must_use]
    pub const fn content_inner_rect(&self) -> Rect {
        self.last_layout.content_inner_rect
    }

    /// 最近一次布局求解得到的避让顶部页头后的内容体矩形。
    #[must_use]
    pub fn content_body_rect(&self) -> Rect {
        self.last_layout.content_body_rect()
    }

    /// 最近一次布局求解得到的导航轨矩形。
    #[must_use]
    pub const fn pane_rect(&self) -> Rect {
        self.last_layout.pane_rect
    }

    /// 访问最近一次布局求解结果。
    #[must_use]
    pub const fn layout(&self) -> &NavigationViewLayout {
        &self.last_layout
    }

    /// 访问底层 `NavigationViewDesc` 只读引用。
    #[must_use]
    pub const fn desc(&self) -> &NavigationViewDesc {
        &self.desc
    }

    /// 访问底层 `NavigationViewDesc` 可变引用（用于进阶定制）。
    pub fn desc_mut(&mut self) -> &mut NavigationViewDesc {
        &mut self.desc
    }

    /// 访问底层 `NavigationViewState` 只读引用。
    #[must_use]
    pub const fn state(&self) -> &NavigationViewState {
        &self.state
    }

    /// 访问底层 `NavigationViewState` 可变引用。
    pub fn state_mut(&mut self) -> &mut NavigationViewState {
        &mut self.state
    }

    /// 路由指针移动事件并更新导航项悬停态；若视觉状态发生变化则返回 `true`。
    pub fn on_pointer_move(&mut self, bounds: Rect, pos: Vec2) -> bool {
        self.desc.rect = bounds;
        self.state.sync_viewport(&self.desc, bounds.size.x);
        let layout = self.desc.compute_layout(&self.state);
        let mut changed = self.state.handle_pointer_move(&self.desc, &layout, pos);

        let hovered = layout
            .rows
            .iter()
            .find(|row| row.is_enabled() && row.rect.contains_point(pos))
            .and_then(|row| row.item_id());
        if self.state.hovered_item_id != hovered {
            self.state.hovered_item_id = hovered;
            changed = true;
        }
        self.last_layout = layout;
        changed
    }

    /// 路由鼠标左键点击事件并返回本轮产生的 [`NavigationViewEvent`] 列表。
    pub fn on_click(&mut self, bounds: Rect, pos: Vec2) -> Vec<NavigationViewEvent> {
        self.desc.rect = bounds;
        self.state.sync_viewport(&self.desc, bounds.size.x);
        let layout = self.desc.compute_layout(&self.state);
        let _ = self.state.handle_pointer_down(&self.desc, &layout, pos);
        let _ = self.state.handle_pointer_up(pos);
        self.last_layout = self.desc.compute_layout(&self.state);
        self.state.drain_events()
    }

    /// 在给定边界矩形内将导航壳层一键绘制到 [`UiCanvas`]，并返回最新布局结果。
    pub fn draw(&mut self, bounds: Rect, canvas: &mut UiCanvas<'_>) -> NavigationViewLayout {
        self.desc.rect = bounds;
        self.state.sync_viewport(&self.desc, bounds.size.x);
        let nav_out = {
            let mut text_ctx = canvas.text_ctx();
            emit_navigation_view(
                self.node_id,
                &self.desc,
                ControlState::default(),
                &self.state,
                &mut text_ctx,
            )
        };
        self.last_layout = nav_out.layout.clone();
        canvas.widget(nav_out.output);
        nav_out.layout
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::TextSystem;

    #[test]
    fn navigation_shell_layouts_clicks_and_draws_without_gpu() {
        let items = vec![
            NavigationViewMenuItem::Item(NavigationViewItem::new(1, "Home").with_glyph("H")),
            NavigationViewMenuItem::Item(NavigationViewItem::new(2, "Library").with_glyph("L")),
        ];
        let mut shell = NavigationShell::new(items)
            .with_header("Overview")
            .with_selected(1);

        let bounds = Rect::new(0.0, 32.0, 1080.0, 688.0);
        let layout = shell.sync_bounds(bounds).clone();
        assert!(layout.pane_rect.size.x > 0.0);
        assert!(layout.content_rect.size.x > 0.0);
        assert!(layout.content_inner_rect.size.x > 0.0);
        assert_eq!(shell.selected_id(), Some(1));

        // 模拟点击第二项。
        let second_row = layout
            .rows
            .iter()
            .find(|row| row.item_id() == Some(2))
            .expect("second nav row");
        let events = shell.on_click(bounds, second_row.rect.center());
        assert!(!events.is_empty());
        assert_eq!(shell.selected_id(), Some(2));

        let mut text = TextSystem::new();
        let mut canvas = UiCanvas::new(&mut text, 1.0);
        let drawn_layout = shell.draw(bounds, &mut canvas);
        assert_eq!(drawn_layout.content_rect, shell.content_rect());
    }
}
