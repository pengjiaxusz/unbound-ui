//! 内置 Win11 菜单与导航风格双色预设（ADR-0078）。
//!
//! 所有预设均由 2 层独立 `20×20` 光学矢量路径组成：
//! - Layer 0：主体轮廓（绑定 `IconLayerColor::Foreground`）
//! - Layer 1：高亮局部（绑定 `IconLayerColor::Accent`）
//!
//! 两层分别光栅化至 `u_atlas_r8[56..64]`，切换明暗主题或系统强调色时严格零 CPU 重光栅化，
//! 且 100% 跨平台、零系统专有资产版权风险。

use std::borrow::Cow;

use unbound_math::Rect;

use crate::types::{
    FillRule, IconLayer, IconLayerColor, IconLayerSource, LayeredIconSource, LineCap, LineJoin,
    PathIconSource, PathPaint,
};

const VB_20: Rect = Rect::new(0.0, 0.0, 20.0, 20.0);

fn stroke_layer(d: &'static str, width: f32) -> IconLayerSource {
    IconLayerSource::Path(PathIconSource {
        data: Cow::Borrowed(d),
        view_box: VB_20,
        paint: PathPaint::Stroke {
            width,
            cap: LineCap::Round,
            join: LineJoin::Round,
        },
    })
}

fn fill_layer(d: &'static str) -> IconLayerSource {
    IconLayerSource::Path(PathIconSource {
        data: Cow::Borrowed(d),
        view_box: VB_20,
        paint: PathPaint::Fill {
            fill_rule: FillRule::NonZero,
        },
    })
}

/// Win11 菜单/资源管理器风格内置双色图标预设。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum DuotonePreset {
    /// 导航窗格：主窗口圆角外框 + 左侧导航分栏强调色。
    NavigationPane,
    /// 预览窗格：主窗口圆角外框 + 右侧预览分栏强调色。
    PreviewPane,
    /// 详细信息窗格：主窗口外框 + 右侧属性条强调色。
    DetailsPane,
    /// 紧凑视图：三条列表横线 + 左侧上下收紧双箭头强调色。
    CompactView,
    /// 项目复选框：文件夹轮廓 + 右下角实心强调色勾选徽章。
    ItemCheckboxes,
    /// 文件扩展名：折角文档轮廓 + 左下角 `I` 型重命名/扩展名强调色标。
    FileNameExtensions,
    /// 隐藏的项目：半透明外眼弧 + 强调色瞳孔环。
    HiddenItems,
    /// 强调色文件夹：文件夹主轮廓 + 顶部标签/前盖强调色。
    FolderAccent,
}

impl DuotonePreset {
    /// 全部内置双色预设清单（供 Showcase 与单测遍历）。
    pub const ALL: &'static [Self] = &[
        Self::NavigationPane,
        Self::PreviewPane,
        Self::DetailsPane,
        Self::CompactView,
        Self::ItemCheckboxes,
        Self::FileNameExtensions,
        Self::HiddenItems,
        Self::FolderAccent,
    ];

    /// 返回可读英文预设名。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::NavigationPane => "NavigationPane",
            Self::PreviewPane => "PreviewPane",
            Self::DetailsPane => "DetailsPane",
            Self::CompactView => "CompactView",
            Self::ItemCheckboxes => "ItemCheckboxes",
            Self::FileNameExtensions => "FileNameExtensions",
            Self::HiddenItems => "HiddenItems",
            Self::FolderAccent => "FolderAccent",
        }
    }

    /// 展开为两层独立的 `LayeredIconSource`。
    #[must_use]
    pub fn to_layered_source(self) -> LayeredIconSource {
        match self {
            Self::NavigationPane => LayeredIconSource::new(vec![
                // 外框右侧主体（Foreground 线框）
                IconLayer::new(
                    stroke_layer("M8 4H15.5A2 2 0 0 1 17.5 6V14A2 2 0 0 1 15.5 16H8", 1.5),
                    IconLayerColor::Foreground,
                ),
                // 左侧导航窗格高亮框（Accent 强调）
                IconLayer::new(
                    stroke_layer("M4.5 4H8V16H4.5A2 2 0 0 1 2.5 14V6A2 2 0 0 1 4.5 4Z", 1.5),
                    IconLayerColor::Accent,
                ),
            ]),
            Self::PreviewPane => LayeredIconSource::new(vec![
                IconLayer::new(
                    stroke_layer("M12 4H4.5A2 2 0 0 0 2.5 6V14A2 2 0 0 0 4.5 16H12", 1.5),
                    IconLayerColor::Foreground,
                ),
                IconLayer::new(
                    stroke_layer("M12 4H15.5A2 2 0 0 1 17.5 6V14A2 2 0 0 1 15.5 16H12Z", 1.5),
                    IconLayerColor::Accent,
                ),
            ]),
            Self::DetailsPane => LayeredIconSource::new(vec![
                IconLayer::new(
                    stroke_layer(
                        "M4.5 4H15.5A2 2 0 0 1 17.5 6V14A2 2 0 0 1 15.5 16H4.5A2 2 0 0 1 2.5 14V6A2 2 0 0 1 4.5 4ZM11.5 4V16",
                        1.5,
                    ),
                    IconLayerColor::Foreground,
                ),
                IconLayer::new(
                    stroke_layer("M13.5 7.5H15.5M13.5 10.5H15.5M13.5 13H15", 1.5),
                    IconLayerColor::Accent,
                ),
            ]),
            Self::CompactView => LayeredIconSource::new(vec![
                // 右侧三条紧凑列表线（Foreground）
                IconLayer::new(
                    stroke_layer("M10.5 6.5H17M10.5 10H17M10.5 13.5H17", 1.5),
                    IconLayerColor::Foreground,
                ),
                // 左侧上下收紧双箭头（Accent）
                IconLayer::new(
                    stroke_layer(
                        "M5.5 3V8M3.3 5.8L5.5 8L7.7 5.8M5.5 17V12M3.3 14.2L5.5 12L7.7 14.2",
                        1.5,
                    ),
                    IconLayerColor::Accent,
                ),
            ]),
            Self::ItemCheckboxes => LayeredIconSource::new(vec![
                // 文件夹外框（Foreground）
                IconLayer::new(
                    stroke_layer(
                        "M3 6.2A1.7 1.7 0 0 1 4.7 4.5H7.7L9.3 6.3H15.3A1.7 1.7 0 0 1 17 8V9.5M8.5 15.5H4.7A1.7 1.7 0 0 1 3 13.8V6.2",
                        1.5,
                    ),
                    IconLayerColor::Foreground,
                ),
                // 右下角实心复选框 + 镂空对勾（Accent）
                IconLayer::new(
                    fill_layer(
                        "M11.5 10A1.5 1.5 0 0 0 10 11.5V16.5A1.5 1.5 0 0 0 11.5 18H16.5A1.5 1.5 0 0 0 18 16.5V11.5A1.5 1.5 0 0 0 16.5 10H11.5ZM16.3 12.8L13.5 15.6L11.9 14L12.9 13L13.5 13.6L15.3 11.8L16.3 12.8Z",
                    ),
                    IconLayerColor::Accent,
                ),
            ]),
            Self::FileNameExtensions => LayeredIconSource::new(vec![
                // 折角文档外框（Foreground）
                IconLayer::new(
                    stroke_layer(
                        "M5 3.5H11.5L15.5 7.5V15.5A1.5 1.5 0 0 1 14 17H6A1.5 1.5 0 0 1 4.5 15.5V5A1.5 1.5 0 0 1 6 3.5ZM11.5 3.5V7.5H15.5",
                        1.5,
                    ),
                    IconLayerColor::Foreground,
                ),
                // 文档内左侧 I 型光标/扩展名标识（Accent）
                IconLayer::new(
                    stroke_layer("M7.2 9.5H10.2M8.7 9.5V14.5M7.2 14.5H10.2", 1.4),
                    IconLayerColor::Accent,
                ),
            ]),
            Self::HiddenItems => LayeredIconSource::new(vec![
                // 半透明眼睛外弧（Foreground + 0.55 不透明度）
                IconLayer::new(
                    stroke_layer(
                        "M2.8 10.5C4.6 6.8 7.2 5.2 10 5.2C12.8 5.2 15.4 6.8 17.2 10.5",
                        1.5,
                    ),
                    IconLayerColor::Foreground,
                )
                .with_opacity(0.65),
                // 眼睛瞳孔圆环（Accent）
                IconLayer::new(
                    stroke_layer("M10 9A2.6 2.6 0 1 0 10.01 9Z", 1.5),
                    IconLayerColor::Accent,
                ),
            ]),
            Self::FolderAccent => LayeredIconSource::new(vec![
                IconLayer::new(
                    stroke_layer(
                        "M2.8 6A1.8 1.8 0 0 1 4.6 4.2H7.8L9.5 6H15.4A1.8 1.8 0 0 1 17.2 7.8V14.2A1.8 1.8 0 0 1 15.4 16H4.6A1.8 1.8 0 0 1 2.8 14.2V6Z",
                        1.5,
                    ),
                    IconLayerColor::Foreground,
                ),
                IconLayer::new(
                    fill_layer(
                        "M3.5 8.5H16.5V14A1.2 1.2 0 0 1 15.3 15.2H4.7A1.2 1.2 0 0 1 3.5 14V8.5Z",
                    ),
                    IconLayerColor::Accent,
                )
                .with_opacity(0.35),
            ]),
        }
    }
}
