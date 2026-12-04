//! 声明式上下文菜单贡献与装配引擎（MenuComposer）。
//!
//! 面向多视图桌面应用，允许不同视图（如树视图、地址栏、主内容视图、标签栏）
//! 共享同一组与业务解耦的菜单贡献者（[`MenuContributor`]）：
//! - 各贡献者按泛型上下文 `Ctx` 判断可见性与启用态，向指定语义分组（[`MenuSection`]）产出条目；
//! - [`MenuComposer::compose`] 按 `(section.order, section.id, item.order, insertion_order)` 确定性排序；
//! - 自动在非空相邻分组之间插入分隔符，并递归清理首尾及连续重复分隔符。

use crate::menu::{sanitize_menu_separators, MenuItem};

/// 菜单语义分组定义（决定相邻组间的自动分隔符与排序权重）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MenuSection {
    /// 稳定分组标识（用于合并来自不同贡献者的同组条目）。
    pub id: &'static str,
    /// 分组排序权重（数值越小越靠前）。
    pub order: i32,
}

impl MenuSection {
    /// 创建语义菜单分组。
    #[must_use]
    pub const fn new(id: &'static str, order: i32) -> Self {
        Self { id, order }
    }
}

/// 单条声明式菜单贡献记录。
#[derive(Clone, Debug, PartialEq)]
pub struct MenuContribution {
    /// 目标语义分组。
    pub section: MenuSection,
    /// 组内排序权重（数值越小越靠前）。
    pub order: i32,
    /// 具体菜单项（可含语义 ID、快捷键、保活开关或级联子菜单）。
    pub item: MenuItem,
}

impl MenuContribution {
    /// 构造归属于指定分组与组内权重的菜单贡献。
    #[must_use]
    pub fn new(section: MenuSection, order: i32, item: MenuItem) -> Self {
        Self {
            section,
            order,
            item,
        }
    }
}

/// 上下文菜单贡献者接口。
///
/// 实现方根据泛型上下文 `Ctx` 决定是否产出条目，框架层零业务耦合。
pub trait MenuContributor<Ctx> {
    /// 针对给定上下文向输出缓冲区追加菜单贡献。
    fn contribute(&self, ctx: &Ctx, out: &mut Vec<MenuContribution>);
}

struct FnContributor<Ctx, F> {
    func: F,
    _marker: core::marker::PhantomData<fn(&Ctx)>,
}

impl<Ctx, F> MenuContributor<Ctx> for FnContributor<Ctx, F>
where
    F: Fn(&Ctx, &mut Vec<MenuContribution>),
{
    fn contribute(&self, ctx: &Ctx, out: &mut Vec<MenuContribution>) {
        (self.func)(ctx, out);
    }
}

/// 泛型声明式上下文菜单装配引擎。
pub struct MenuComposer<Ctx> {
    contributors: Vec<Box<dyn MenuContributor<Ctx>>>,
}

impl<Ctx> Default for MenuComposer<Ctx> {
    fn default() -> Self {
        Self::new()
    }
}

impl<Ctx> MenuComposer<Ctx> {
    /// 创建空的菜单装配引擎。
    #[must_use]
    pub fn new() -> Self {
        Self {
            contributors: Vec::new(),
        }
    }

    /// 注册一个实现了 [`MenuContributor`] 的菜单贡献者。
    pub fn register<C>(&mut self, contributor: C) -> &mut Self
    where
        C: MenuContributor<Ctx> + 'static,
    {
        self.contributors.push(Box::new(contributor));
        self
    }

    /// 以闭包形式注册轻量菜单贡献者。
    pub fn register_fn<F>(&mut self, func: F) -> &mut Self
    where
        F: Fn(&Ctx, &mut Vec<MenuContribution>) + 'static,
    {
        self.contributors.push(Box::new(FnContributor {
            func,
            _marker: core::marker::PhantomData,
        }));
        self
    }

    /// 返回当前已注册的贡献者数量。
    #[must_use]
    pub fn contributor_count(&self) -> usize {
        self.contributors.len()
    }

    /// 针对给定上下文执行全部贡献者，完成排序、分组插分隔符与首尾/连续分隔符清理。
    #[must_use]
    pub fn compose(&self, ctx: &Ctx) -> Vec<MenuItem> {
        let mut raw: Vec<MenuContribution> = Vec::new();
        for contributor in &self.contributors {
            contributor.contribute(ctx, &mut raw);
        }
        compose_contributions(raw)
    }
}

/// 将一组原始 [`MenuContribution`] 排序、按分组插入分隔符并清理多余分隔符。
#[must_use]
pub fn compose_contributions(contributions: Vec<MenuContribution>) -> Vec<MenuItem> {
    if contributions.is_empty() {
        return Vec::new();
    }

    let mut indexed: Vec<(usize, MenuContribution)> =
        contributions.into_iter().enumerate().collect();
    indexed.sort_by(|(idx_a, a), (idx_b, b)| {
        a.section
            .order
            .cmp(&b.section.order)
            .then_with(|| a.section.id.cmp(b.section.id))
            .then_with(|| a.order.cmp(&b.order))
            .then_with(|| idx_a.cmp(idx_b))
    });

    let mut assembled: Vec<MenuItem> = Vec::with_capacity(indexed.len() + 8);
    let mut last_section_id: Option<&'static str> = None;

    for (_, contrib) in indexed {
        if let Some(prev_sec) = last_section_id {
            if prev_sec != contrib.section.id
                && !assembled.last().is_some_and(|item| item.separator)
            {
                assembled.push(MenuItem::separator());
            }
        }
        last_section_id = Some(contrib.section.id);
        assembled.push(contrib.item);
    }

    sanitize_menu_separators(assembled)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEC_NAV: MenuSection = MenuSection::new("navigation", 10);
    const SEC_EDIT: MenuSection = MenuSection::new("edit", 20);
    const SEC_META: MenuSection = MenuSection::new("meta", 30);

    #[derive(Clone, Copy)]
    struct ViewCtx {
        is_tree: bool,
        allow_delete: bool,
    }

    #[test]
    fn composer_merges_shared_contributors_and_inserts_section_separators() {
        let mut composer = MenuComposer::<ViewCtx>::new();
        composer.register_fn(|_ctx, out| {
            out.push(MenuContribution::new(
                SEC_NAV,
                10,
                MenuItem::action("Open").with_id("nav.open"),
            ));
            out.push(MenuContribution::new(
                SEC_META,
                10,
                MenuItem::action("Properties").with_id("meta.props"),
            ));
        });
        composer.register_fn(|ctx, out| {
            if ctx.is_tree {
                out.push(MenuContribution::new(
                    SEC_NAV,
                    20,
                    MenuItem::action("Expand").with_id("nav.expand"),
                ));
            }
            if ctx.allow_delete {
                out.push(MenuContribution::new(
                    SEC_EDIT,
                    10,
                    MenuItem::action("Delete")
                        .with_id("edit.delete")
                        .danger(true),
                ));
            }
        });

        let tree_items = composer.compose(&ViewCtx {
            is_tree: true,
            allow_delete: false,
        });
        let ids: Vec<Option<&str>> = tree_items
            .iter()
            .map(|i| {
                if i.separator {
                    Some("---")
                } else {
                    i.id.as_ref().map(|id| id.as_str())
                }
            })
            .collect();
        assert_eq!(
            ids,
            vec![
                Some("nav.open"),
                Some("nav.expand"),
                Some("---"),
                Some("meta.props"),
            ],
            "empty middle section must not leave duplicate separators"
        );

        let full_items = composer.compose(&ViewCtx {
            is_tree: false,
            allow_delete: true,
        });
        let full_ids: Vec<Option<&str>> = full_items
            .iter()
            .map(|i| {
                if i.separator {
                    Some("---")
                } else {
                    i.id.as_ref().map(|id| id.as_str())
                }
            })
            .collect();
        assert_eq!(
            full_ids,
            vec![
                Some("nav.open"),
                Some("---"),
                Some("edit.delete"),
                Some("---"),
                Some("meta.props"),
            ]
        );
    }

    #[test]
    fn composer_sanitizes_leading_trailing_and_adjacent_separators() {
        let items = compose_contributions(vec![
            MenuContribution::new(SEC_NAV, 0, MenuItem::separator()),
            MenuContribution::new(SEC_NAV, 10, MenuItem::action("Copy").with_id("copy")),
            MenuContribution::new(SEC_NAV, 20, MenuItem::separator()),
            MenuContribution::new(SEC_EDIT, 0, MenuItem::separator()),
            MenuContribution::new(SEC_EDIT, 10, MenuItem::action("Paste").with_id("paste")),
            MenuContribution::new(SEC_META, 0, MenuItem::separator()),
        ]);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].id.as_ref().map(|id| id.as_str()), Some("copy"));
        assert!(items[1].separator);
        assert_eq!(items[2].id.as_ref().map(|id| id.as_str()), Some("paste"));
    }
}
