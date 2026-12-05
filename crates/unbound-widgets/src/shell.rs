//! 应用外壳与展厅通用高阶组件：矢量图标、图标按钮、侧边栏导航项、分组标题、品牌徽标、搜索触发框、特性卡片与首屏横幅。
//!
//! 本模块将原本内联在 `apps/showcase` 中的高颜值外壳与展厅视觉图元下沉为标准控件层组件，
//! 满足三大核心契约：
//! 1. **跨状态图元数量恒定**：悬停、按压、聚焦与选中仅修改图元字段（颜色槽位或透明度），绝不增删图元。
//! 2. **纯语义令牌着色**：所有表面、描边、图标与字形均引用 [`Token`]，主题切换零上传开销。
//! 3. **双模复用**：既提供面向 `Canvas` / 无头渲染器的底层 `emit_*` 函数，也实现声明式 [`UiWidget`]。

use accesskit::Role;
use unbound_a11y::A11yNode;
use unbound_gpu::data::{GpuPayload, GpuPrimitiveInstance, PrimType, SubElement};
use unbound_icons::{DuotonePreset, FluentIcon, IconRenderOptions, IconSource};
use unbound_input::{CursorKind, HitRegion};
use unbound_math::{Rect, Vec2};
use unbound_text::GlyphQuad;
use unbound_theme::Token;

use crate::badge::BadgeVariant;
use crate::button::BUTTON_LAYER;
use crate::ergonomics::{AlignX, AlignY, TextCtx, UiWidget, WidgetInputEvent};
use crate::primitive::{curve_stroke, focus_ring, glyphs, instance, outlined, surface};
use crate::switch::CONTROL_LAYER;
use crate::icon_renderer::IconDrawCommand;
use crate::{ControlState, PointerPhase, WidgetOutput};

/// 外壳与导航栏共用的几何矢量图标词汇表。
///
/// 所有图标均由解析几何图元（圆角矩形、SDF 圆环与贝塞尔线段）绘制，
/// 彻底消除对系统特定符号字体的依赖，避免缺字豆腐块或基线偏移。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum ShellIcon {
    /// 三横线汉堡菜单图标。
    #[default]
    Menu,
    /// 放大镜搜索图标。
    Search,
    /// 太阳（亮色主题）图标。
    Sun,
    /// 月亮（暗色主题）图标。
    Moon,
    /// 3x3 像素对齐网格图标。
    Snap,
    /// 三柱遥测统计图图标。
    Chart,
    /// 2x2 圆角方块网格图标。
    Grid,
    /// 三层堆叠图层图标。
    Layers,
    /// 向下展开箭头。
    ChevronDown,
    /// 向上收起箭头。
    ChevronUp,
    /// 向左返回箭头（纯 v 形，无长杆；对齐 WinUI 3 返回键的 6x10 墨迹）。
    Back,
    /// 向右折叠箭头。
    ChevronRight,
    /// 水平三点省略号（溢出菜单按钮）。
    Ellipsis,
    /// 勾选对号。
    Check,
    /// 关闭叉号。
    Close,
    /// 新建加号。
    Plus,
    /// 启动/播放三角符号。
    Play,
    /// 撤销左弯箭头。
    Undo,
    /// 重做右弯箭头。
    Redo,
    /// 树节点圆点。
    Dot,
    /// 命令行终端（`>_`）图标。
    Terminal,
    /// 代码括号（`</>`）图标。
    Code,
    /// 参数调节滑块图标。
    Sliders,
    /// 闪电/实时会话图标。
    Bolt,
    /// 芯片/硬件诊断图标。
    Cpu,
    /// 盾牌/安全与冲突诊断图标。
    Shield,
    /// 实验室/星芒图标。
    Sparkles,
    /// 视口/浮动窗预览图标。
    Eye,
    /// 文件夹目录图标。
    Folder,
    /// 向上箭头。
    ArrowUp,
    /// 向下箭头。
    ArrowDown,
    /// 向右箭头。
    ArrowRight,
    /// 火箭：启动预设与发射入口。
    Rocket,
    /// 环境变量（`$` 字形）。
    EnvVars,
    /// 链环：附加方案与外部链接。
    Link,
    /// 键盘：快捷键预设。
    Keyboard,
    /// 包裹箱：组件库与产物包。
    Package,
    /// 雷达扫描：进程发现板。
    Radar,
    /// 脉冲波形：通信通道诊断。
    Pulse,
    /// 带引脚芯片：显卡与硬件诊断。
    GpuChip,
    /// 仪表盘：显存与性能统计。
    Dashboard,
    /// 烧杯：开发实验室。
    Beaker,
    /// 窗口：浮动预览与视口。
    Window,
    /// 齿轮：设置页。
    Settings,
    /// 向左箭头（后退导航）。
    ArrowLeft,
    /// 向左折叠/滚动箭头。
    ChevronLeft,
    /// 双左箭头（面包屑溢出折叠 `«`）。
    ChevronsLeft,
    /// 环形刷新箭头。
    Refresh,
    /// 展开状态的文件夹图标。
    FolderOpen,
    /// 磁盘驱动器图标。
    Drive,
    /// 此电脑/桌面主机显示器图标。
    Computer,
    /// 桌面工作区图标。
    Desktop,
    /// 下载向下箭头与托盘图标。
    Download,
    /// 文档纸页图标。
    Documents,
    /// 图片相框图标。
    Pictures,
    /// 音乐音符图标。
    Music,
    /// 视频胶片/播放框图标。
    Videos,
    /// 图钉固定图标。
    Pin,
    /// 主页房屋图标。
    Home,
    /// 横向三点省略号（更多操作）。
    MoreHorizontal,
    /// 上下双向排序箭头图标。
    Sort,
    /// 漏斗筛选图标。
    Filter,
    /// 调色板/主题配色图标。
    Palette,
    /// 剪切（剪刀）图标。
    Cut,
    /// 复制（双页叠加）图标。
    Copy,
    /// 粘贴（剪贴板）图标。
    Paste,
    /// 重命名（编辑框与 `A|` 光标）图标。
    Rename,
    /// 共享（方框右出箭头）图标。
    Share,
    /// 删除（垃圾桶）图标。
    Delete,
    /// 圆圈加号（`⊕`）图标。
    AddCircle,
    /// 分栏预览窗格图标。
    PreviewPane,
    /// 详细信息列表视图图标。
    DetailsView,
    /// 大图标视图图标。
    LargeIconsView,
    /// 查看/视图选项（带底线窗口布局）图标。
    ViewOptions,
    /// 保存（标准软盘轮廓）图标。
    Save,
    /// 日历（圆角外框 + 顶栏线 + 双装订环 + 日期网格点）图标。
    Calendar,
    /// 粗体（粗体 `B` 矢量轮廓）图标。
    Bold,
    /// 空心五角星图标。
    Star,
    /// 实心填充五角星图标。
    StarFilled,
    /// 所有应用（四宫格应用网格，供 `FontIcon` `U+E71D` 回退）图标。
    AllApps,
    /// 隐藏/闭眼（带斜杠的眼睛轮廓）图标。
    EyeOff,
    /// 锁定（闭合挂锁）图标。
    Lock,
    /// 解锁（开启挂锁）图标。
    Unlock,
    /// 历史记录（逆时针时钟指针）图标。
    History,
    /// 编组（双叠选框与角点）图标。
    Group,
    /// 解组（分离选框）图标。
    Ungroup,
    /// 顺时针旋转箭头图标。
    RotateCw,
    /// 拖拽把手（2×3 抓取圆点）图标。
    DragHandle,
    /// 复位视口（四角定位框）图标。
    ResetView,
    /// 左侧栏/导航窗格切换图标（Win11 细线外圆角框 + 左侧分隔竖线，与 `PreviewPane` 镜像对称）。
    PanelLeft,
    /// 新建文件夹图标（细线文件夹轮廓 + 右下角小加号）。
    FolderAdd,
}

impl ShellIcon {
    /// 将既有 `ShellIcon` 映射为统一图标系统的 [`FluentIcon`] 语义枚举。
    #[must_use]
    pub const fn to_fluent(self) -> FluentIcon {
        match self {
            Self::Menu => FluentIcon::Menu,
            Self::Search => FluentIcon::Search,
            Self::Sun => FluentIcon::Sun,
            Self::Moon => FluentIcon::Moon,
            Self::Snap => FluentIcon::Snap,
            Self::Chart => FluentIcon::Chart,
            Self::Grid => FluentIcon::Grid,
            Self::Layers => FluentIcon::Layers,
            Self::ChevronDown => FluentIcon::ChevronDown,
            Self::ChevronUp => FluentIcon::ChevronUp,
            Self::Back => FluentIcon::Back,
            Self::ChevronRight => FluentIcon::ChevronRight,
            Self::Ellipsis => FluentIcon::Ellipsis,
            Self::Check => FluentIcon::Check,
            Self::Close => FluentIcon::Close,
            Self::Plus => FluentIcon::Plus,
            Self::Play => FluentIcon::Play,
            Self::Undo => FluentIcon::Undo,
            Self::Redo => FluentIcon::Redo,
            Self::Dot => FluentIcon::Dot,
            Self::Terminal => FluentIcon::Terminal,
            Self::Code => FluentIcon::Code,
            Self::Sliders => FluentIcon::Sliders,
            Self::Bolt => FluentIcon::Bolt,
            Self::Cpu => FluentIcon::Cpu,
            Self::Shield => FluentIcon::Shield,
            Self::Sparkles => FluentIcon::Sparkles,
            Self::Eye => FluentIcon::Eye,
            Self::Folder => FluentIcon::Folder,
            Self::ArrowUp => FluentIcon::ArrowUp,
            Self::ArrowDown => FluentIcon::ArrowDown,
            Self::ArrowRight => FluentIcon::ArrowRight,
            Self::Rocket => FluentIcon::Rocket,
            Self::EnvVars => FluentIcon::EnvVars,
            Self::Link => FluentIcon::Link,
            Self::Keyboard => FluentIcon::Keyboard,
            Self::Package => FluentIcon::Package,
            Self::Radar => FluentIcon::Radar,
            Self::Pulse => FluentIcon::Pulse,
            Self::GpuChip => FluentIcon::GpuChip,
            Self::Dashboard => FluentIcon::Dashboard,
            Self::Beaker => FluentIcon::Beaker,
            Self::Window => FluentIcon::Window,
            Self::Settings => FluentIcon::Settings,
            Self::ArrowLeft => FluentIcon::ArrowLeft,
            Self::ChevronLeft => FluentIcon::ChevronLeft,
            Self::ChevronsLeft => FluentIcon::ChevronsLeft,
            Self::Refresh => FluentIcon::Refresh,
            Self::FolderOpen => FluentIcon::FolderOpen,
            Self::Drive => FluentIcon::Drive,
            Self::Computer => FluentIcon::Computer,
            Self::Desktop => FluentIcon::Desktop,
            Self::Download => FluentIcon::Download,
            Self::Documents => FluentIcon::Documents,
            Self::Pictures => FluentIcon::Pictures,
            Self::Music => FluentIcon::Music,
            Self::Videos => FluentIcon::Videos,
            Self::Pin => FluentIcon::Pin,
            Self::Home => FluentIcon::Home,
            Self::MoreHorizontal => FluentIcon::MoreHorizontal,
            Self::Sort => FluentIcon::Sort,
            Self::Filter => FluentIcon::Filter,
            Self::Palette => FluentIcon::Palette,
            Self::Cut => FluentIcon::Cut,
            Self::Copy => FluentIcon::Copy,
            Self::Paste => FluentIcon::Paste,
            Self::Rename => FluentIcon::Rename,
            Self::Share => FluentIcon::Share,
            Self::Delete => FluentIcon::Delete,
            Self::AddCircle => FluentIcon::AddCircle,
            Self::PreviewPane => FluentIcon::PreviewPane,
            Self::DetailsView => FluentIcon::DetailsView,
            Self::LargeIconsView => FluentIcon::LargeIconsView,
            Self::ViewOptions => FluentIcon::ViewOptions,
            Self::Save => FluentIcon::Save,
            Self::Calendar => FluentIcon::Calendar,
            Self::Bold => FluentIcon::Bold,
            Self::Star => FluentIcon::Star,
            Self::StarFilled => FluentIcon::StarFilled,
            Self::AllApps => FluentIcon::AllApps,
            Self::EyeOff => FluentIcon::EyeOff,
            Self::Lock => FluentIcon::Lock,
            Self::Unlock => FluentIcon::Unlock,
            Self::History => FluentIcon::History,
            Self::Group => FluentIcon::Group,
            Self::Ungroup => FluentIcon::Ungroup,
            Self::RotateCw => FluentIcon::RotateCw,
            Self::DragHandle => FluentIcon::DragHandle,
            Self::ResetView => FluentIcon::ResetView,
            Self::PanelLeft => FluentIcon::PanelLeft,
            Self::FolderAdd => FluentIcon::FolderAdd,
        }
    }
}

/// 跨控件统一图标变体（支持内置单色矢量、Win11 风格双色语义预设、外部 RGBA8 纹理与任意 [`IconSource`]）。
#[derive(Clone, Debug, Default, PartialEq)]
pub enum WidgetIcon {
    /// 不渲染图标。
    #[default]
    None,
    /// 框架内置 Fluent 几何矢量图标（遵循前景色令牌）。
    Vector(ShellIcon),
    /// 框架内置双色语义预设图标（底层主前景色 + 强调层 `Token::ACCENT`，支持菜单/工具栏零额外状态渲染）。
    Duotone(DuotonePreset),
    /// 外部 RGBA8 纹理句柄 ID 或已解析的 GPU Bindless 槽位号。
    ExternalTexture(u64),
    /// 任意统一图标源（覆盖全部 8 大图标形态，ADR-0078）。
    Source(IconSource),
}

impl WidgetIcon {
    /// 以内置 [`FluentIcon`] 构造统一图标。
    #[must_use]
    pub const fn fluent(icon: FluentIcon) -> Self {
        Self::Source(IconSource::fluent(icon))
    }

    /// 以内置双色语义预设构造 [`IconSource`] 形式的统一图标。
    #[must_use]
    pub fn duotone_source(preset: DuotonePreset) -> Self {
        Self::Source(IconSource::duotone(preset))
    }

    /// 以外部 Bindless 纹理句柄或槽位号构造统一图标。
    #[must_use]
    pub const fn external_texture(slot: u64) -> Self {
        Self::ExternalTexture(slot)
    }

    /// 以任意 [`IconSource`] 构造统一图标。
    #[must_use]
    pub const fn source(source: IconSource) -> Self {
        Self::Source(source)
    }
}

/// 将 [`WidgetIcon`] 转换为延迟图标绘制指令并追加至 `icons`（ADR-0078）。
///
/// 供控件在迁移至共享 `IconAtlas` 物理像素光栅化管线时统一调用：
/// - [`WidgetIcon::None`]：不追加指令；
/// - [`WidgetIcon::Vector`]：经 [`ShellIcon::to_fluent`] 映射至统一 [`IconSource::Fluent`]；
/// - [`WidgetIcon::Duotone`]：映射至 [`IconSource::duotone`] 并附带 `Token::ACCENT` 强调色；
/// - [`WidgetIcon::ExternalTexture`]：映射至 [`IconSource::external_texture`]；
/// - [`WidgetIcon::Source`]：直接透传任意 [`IconSource`]。
pub fn push_widget_icon_command(
    icon: &WidgetIcon,
    container_rect: Rect,
    optical_size: f32,
    color: Token,
    disabled: bool,
    z: u16,
    icons: &mut Vec<IconDrawCommand>,
) {
    let source = match icon {
        WidgetIcon::None => return,
        WidgetIcon::Vector(shell_icon) => IconSource::fluent(shell_icon.to_fluent()),
        WidgetIcon::Duotone(preset) => IconSource::duotone(*preset),
        WidgetIcon::ExternalTexture(slot) => IconSource::external_texture(*slot),
        WidgetIcon::Source(src) => src.clone(),
    };
    let options = IconRenderOptions::new(color)
        .with_accent(Token::ACCENT)
        .with_disabled(disabled)
        .with_z(z);
    icons.push(IconDrawCommand::centered(
        source,
        container_rect,
        optical_size,
        options,
    ));
}

/// 统一发射 [`WidgetIcon`] 图元：
/// - [`WidgetIcon::None`]：不发射图元；
/// - [`WidgetIcon::Vector`]：委托 [`emit_shell_icon_primitives`] 渲染内置几何矢量图标；
/// - [`WidgetIcon::ExternalTexture`]：发射 [`PrimType::Image`]，固定使用 [`Token::NONE`] 作为
///   `fill`（避免片元着色器在亮色模式下与近黑前景色相乘导致彩色图标发黑），禁用态通过
///   `z_and_opacity` 降低不透明度为 [`crate::WINUI_DISABLED_OPACITY`]。
#[allow(clippy::too_many_arguments)]
pub fn emit_widget_icon_primitives(
    icon: WidgetIcon,
    rect: Rect,
    color: Token,
    background: Token,
    disabled: bool,
    z: u16,
    primitives: &mut Vec<GpuPrimitiveInstance>,
    payloads: &mut Vec<GpuPayload>,
) {
    match icon {
        WidgetIcon::None => {}
        WidgetIcon::Vector(shell_icon) => {
            emit_shell_icon_primitives(
                shell_icon, rect, color, background, z, primitives, payloads,
            );
        }
        WidgetIcon::Duotone(preset) => {
            let accent = if disabled {
                Token::TEXT_DISABLED
            } else {
                Token::ACCENT
            };
            emit_duotone_preset_primitives(preset, rect, color, accent, z, primitives, payloads);
        }
        WidgetIcon::ExternalTexture(slot) => {
            let payload_idx = payloads.len() as u32;
            let mut img = instance(
                rect,
                [0.0; 4],
                Token::NONE,
                Token::NONE,
                0.0,
                0.0,
                PrimType::Image,
                SubElement::Content,
                z,
            );
            img.border_token_or_tex = slot as u32;
            img.extra_payload_idx = payload_idx;
            if disabled {
                img.z_and_opacity =
                    GpuPrimitiveInstance::pack_z_opacity(z, crate::WINUI_DISABLED_OPACITY);
            }
            primitives.push(img);
            payloads.push(GpuPayload {
                p0: [0.0, 0.0],
                p1: [1.0, 1.0],
                p2: [0.0, 0.0],
                line_width: 0.0,
                extra: 0,
                flags: 0,
                _reserved: [0; 3],
            });
        }
        // `WidgetIcon::Source` 需经共享 `IconAtlas` 物理像素光栅化，请使用 `push_widget_icon_command`。
        WidgetIcon::Source(_) => {}
    }
}

/// 以双语义令牌（主前景色 + 强调色）发射内置 Win11 风格双色预设图标图元。
#[allow(clippy::too_many_arguments)]
pub fn emit_duotone_preset_primitives(
    preset: DuotonePreset,
    rect: Rect,
    color: Token,
    accent: Token,
    z: u16,
    primitives: &mut Vec<GpuPrimitiveInstance>,
    payloads: &mut Vec<GpuPayload>,
) {
    let side = rect.width().min(rect.height()).max(10.0);
    let s = side / 16.0;
    let c = rect.center();
    let stroke = (1.25 * s).clamp(1.0, 1.8);
    let z_accent = z.saturating_add(1);

    match preset {
        DuotonePreset::NavigationPane => {
            // 外窗口圆角框（前景色）+ 左侧导航栏高亮填充条（强调色）。
            primitives.push(outlined(
                Rect::new(c.x - 6.5 * s, c.y - 5.2 * s, 13.0 * s, 10.4 * s),
                1.8 * s,
                Token::NONE,
                color,
                stroke,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 5.2 * s, c.y - 3.9 * s, 3.4 * s, 7.8 * s),
                0.8 * s,
                accent,
                z_accent,
            ));
            // 右侧两条精简内容引导线。
            curve_stroke(
                [c.x - 0.3 * s, c.y - 2.0 * s],
                [c.x + 4.5 * s, c.y - 2.0 * s],
                stroke * 0.9,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 0.3 * s, c.y + 1.8 * s],
                [c.x + 3.4 * s, c.y + 1.8 * s],
                stroke * 0.9,
                color,
                z,
                primitives,
                payloads,
            );
        }
        DuotonePreset::CompactView => {
            // 外框 + 3 条紧凑高密度行标（强调色）。
            primitives.push(outlined(
                Rect::new(c.x - 6.2 * s, c.y - 5.4 * s, 12.4 * s, 10.8 * s),
                1.8 * s,
                Token::NONE,
                color,
                stroke,
                0.0,
                z,
            ));
            for dy in [-2.6_f32, 0.0, 2.6] {
                primitives.push(surface(
                    Rect::new(c.x - 4.2 * s, c.y + dy * s - 0.75 * s, 8.4 * s, 1.5 * s),
                    0.75 * s,
                    accent,
                    z_accent,
                ));
            }
        }
        DuotonePreset::ItemCheckboxes => {
            // 顶部高亮勾选复选框（强调色）+ 底部常规复选框与两条列表项线（前景色）。
            primitives.push(surface(
                Rect::new(c.x - 6.2 * s, c.y - 5.2 * s, 4.6 * s, 4.6 * s),
                1.1 * s,
                accent,
                z_accent,
            ));
            primitives.push(outlined(
                Rect::new(c.x - 6.2 * s, c.y + 0.8 * s, 4.6 * s, 4.6 * s),
                1.1 * s,
                Token::NONE,
                color,
                stroke,
                0.0,
                z,
            ));
            curve_stroke(
                [c.x - 0.2 * s, c.y - 2.9 * s],
                [c.x + 6.0 * s, c.y - 2.9 * s],
                stroke,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 0.2 * s, c.y + 3.1 * s],
                [c.x + 6.0 * s, c.y + 3.1 * s],
                stroke,
                color,
                z,
                primitives,
                payloads,
            );
        }
        DuotonePreset::FileNameExtensions => {
            // 文档外框（前景色）+ 右下角高亮扩展名标签胶囊（强调色）。
            primitives.push(outlined(
                Rect::new(c.x - 5.6 * s, c.y - 6.2 * s, 9.6 * s, 12.4 * s),
                1.6 * s,
                Token::NONE,
                color,
                stroke,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 1.2 * s, c.y + 0.8 * s, 7.6 * s, 4.2 * s),
                1.2 * s,
                accent,
                z_accent,
            ));
        }
        DuotonePreset::HiddenItems => {
            // 虚化感背景文件框（前景色）+ 前景居中强调色眼睛内核与高光点。
            primitives.push(outlined(
                Rect::new(c.x - 6.0 * s, c.y - 5.6 * s, 12.0 * s, 11.2 * s),
                2.0 * s,
                Token::NONE,
                color,
                stroke,
                0.0,
                z,
            ));
            primitives.push(outlined(
                Rect::new(c.x - 4.0 * s, c.y - 2.2 * s, 8.0 * s, 4.4 * s),
                2.2 * s,
                Token::NONE,
                accent,
                stroke,
                0.0,
                z_accent,
            ));
            primitives.push(surface(
                Rect::new(c.x - 1.3 * s, c.y - 1.3 * s, 2.6 * s, 2.6 * s),
                1.3 * s,
                accent,
                z_accent,
            ));
        }
        DuotonePreset::PreviewPane => {
            // 主窗口圆角外框 + 右侧预览分栏强调色
            primitives.push(outlined(
                Rect::new(c.x - 6.2 * s, c.y - 5.2 * s, 12.4 * s, 10.4 * s),
                2.0 * s,
                Token::NONE,
                color,
                stroke,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x + 1.4 * s, c.y - 3.6 * s, 3.2 * s, 7.2 * s),
                0.9 * s,
                accent,
                z_accent,
            ));
        }
        DuotonePreset::DetailsPane => {
            // 主窗口外框 + 右侧三条属性详情强调色横线
            primitives.push(outlined(
                Rect::new(c.x - 6.2 * s, c.y - 5.2 * s, 12.4 * s, 10.4 * s),
                2.0 * s,
                Token::NONE,
                color,
                stroke,
                0.0,
                z,
            ));
            for dy in [-2.0_f32, 0.0, 2.0] {
                curve_stroke(
                    [c.x + 1.0 * s, c.y + dy * s],
                    [c.x + 4.4 * s, c.y + dy * s],
                    stroke,
                    accent,
                    z_accent,
                    primitives,
                    payloads,
                );
            }
        }
        DuotonePreset::FolderAccent => {
            // 文件夹主轮廓 + 顶部标签强调色
            primitives.push(outlined(
                Rect::new(c.x - 6.2 * s, c.y - 4.0 * s, 12.4 * s, 9.0 * s),
                1.6 * s,
                Token::NONE,
                color,
                stroke,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 6.2 * s, c.y - 5.6 * s, 5.2 * s, 2.0 * s),
                0.8 * s,
                accent,
                z_accent,
            ));
        }
    }
}

/// 以二次贝塞尔曲线发射单段弧线描边（用于内凹四角星芒等非直线路径）。
#[allow(clippy::too_many_arguments)]
fn quad_curve_stroke(
    p0: [f32; 2],
    p1: [f32; 2],
    p2: [f32; 2],
    thickness: f32,
    color: Token,
    z: u16,
    primitives: &mut Vec<GpuPrimitiveInstance>,
    payloads: &mut Vec<GpuPayload>,
) {
    let pad = (thickness * 0.5 + 1.5).ceil();
    let origin_x = p0[0].min(p1[0]).min(p2[0]) - pad;
    let origin_y = p0[1].min(p1[1]).min(p2[1]) - pad;
    let w = (p0[0].max(p1[0]).max(p2[0]) - origin_x + pad).max(1.0);
    let h = (p0[1].max(p1[1]).max(p2[1]) - origin_y + pad).max(1.0);
    let payload_idx = payloads.len() as u32;
    payloads.push(GpuPayload::curve(
        [p0[0] - origin_x, p0[1] - origin_y],
        [p1[0] - origin_x, p1[1] - origin_y],
        [p2[0] - origin_x, p2[1] - origin_y],
        thickness,
    ));
    let mut prim = instance(
        Rect::new(origin_x, origin_y, w, h),
        [0.0; 4],
        color,
        Token::NONE,
        0.0,
        0.0,
        PrimType::Curve,
        SubElement::Content,
        z,
    );
    prim.extra_payload_idx = payload_idx;
    primitives.push(prim);
}

/// 将 [`ShellIcon`] 居中发射到 `primitives` 与 `payloads` 中。
#[allow(clippy::too_many_lines)]
pub fn emit_shell_icon_primitives(
    kind: ShellIcon,
    rect: Rect,
    color: Token,
    background: Token,
    z: u16,
    primitives: &mut Vec<GpuPrimitiveInstance>,
    payloads: &mut Vec<GpuPayload>,
) {
    let _ = background;
    let start = primitives.len();
    let c = rect.center();
    match kind {
        ShellIcon::Dot => {
            primitives.push(surface(
                Rect::new(c.x - 2.5, c.y - 2.5, 5.0, 5.0),
                2.5,
                color,
                z,
            ));
        }
        ShellIcon::Menu => {
            for i in 0..3 {
                primitives.push(surface(
                    Rect::new(c.x - 7.5, c.y - 5.5 + i as f32 * 4.5, 15.0, 1.8),
                    0.9,
                    color,
                    z,
                ));
            }
        }
        ShellIcon::Search => {
            primitives.push(outlined(
                Rect::new(c.x - 7.5, c.y - 7.5, 11.5, 11.5),
                5.75,
                Token::NONE,
                color,
                1.7,
                0.0,
                z,
            ));
            curve_stroke(
                [c.x + 2.2, c.y + 2.2],
                [c.x + 6.8, c.y + 6.8],
                1.8,
                color,
                z + 1,
                primitives,
                payloads,
            );
        }
        ShellIcon::Sun => {
            // 中心太阳描边圆 + 8 方向均匀短射线（上下左右 4 条 + 45° 对角线 4 条）。
            primitives.push(outlined(
                Rect::new(c.x - 3.4, c.y - 3.4, 6.8, 6.8),
                3.4,
                Token::NONE,
                color,
                1.5,
                0.0,
                z,
            ));
            let diag = core::f32::consts::FRAC_1_SQRT_2;
            let r_in = 5.0;
            let r_out = 7.0;
            for (dx, dy) in [
                (0.0, -1.0),
                (0.0, 1.0),
                (-1.0, 0.0),
                (1.0, 0.0),
                (-diag, -diag),
                (diag, -diag),
                (-diag, diag),
                (diag, diag),
            ] {
                curve_stroke(
                    [c.x + dx * r_in, c.y + dy * r_in],
                    [c.x + dx * r_out, c.y + dy * r_out],
                    1.5,
                    color,
                    z,
                    primitives,
                    payloads,
                );
            }
        }
        ShellIcon::Moon => {
            // 独立贝塞尔月牙轮廓：外凸双弧 + 内凹弧，不依赖可能为透明的背景遮罩圆。
            quad_curve_stroke(
                [c.x + 1.8, c.y - 5.8],
                [c.x - 5.2, c.y - 5.6],
                [c.x - 5.6, c.y],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            quad_curve_stroke(
                [c.x - 5.6, c.y],
                [c.x - 5.2, c.y + 6.2],
                [c.x + 3.4, c.y + 4.6],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            quad_curve_stroke(
                [c.x + 1.8, c.y - 5.8],
                [c.x - 2.6, c.y + 0.6],
                [c.x + 3.4, c.y + 4.6],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::Snap => {
            for row in 0..3 {
                for col in 0..3 {
                    primitives.push(surface(
                        Rect::new(
                            c.x - 6.5 + col as f32 * 5.0,
                            c.y - 6.5 + row as f32 * 5.0,
                            2.8,
                            2.8,
                        ),
                        1.0,
                        color,
                        z,
                    ));
                }
            }
        }
        ShellIcon::Chart => {
            for (i, height) in [5.5f32, 11.5, 8.5].iter().enumerate() {
                primitives.push(surface(
                    Rect::new(
                        c.x - 6.5 + i as f32 * 5.0,
                        c.y + 5.5 - *height,
                        3.4,
                        *height,
                    ),
                    1.2,
                    color,
                    z,
                ));
            }
        }
        ShellIcon::Grid => {
            for row in 0..2 {
                for col in 0..2 {
                    primitives.push(surface(
                        Rect::new(
                            c.x - 6.5 + col as f32 * 7.5,
                            c.y - 6.5 + row as f32 * 7.5,
                            5.6,
                            5.6,
                        ),
                        1.6,
                        color,
                        z,
                    ));
                }
            }
        }
        ShellIcon::Layers => {
            // Win11 Fluent 1.25px 细线堆叠图层：顶部菱形细框 + 下方两道细线折角。
            let top = [c.x, c.y - 6.0];
            let right = [c.x + 6.2, c.y - 2.6];
            let bottom = [c.x, c.y + 0.8];
            let left = [c.x - 6.2, c.y - 2.6];
            for (a, b) in [
                (top, right),
                (right, bottom),
                (bottom, left),
                (left, top),
                ([c.x - 6.2, c.y + 0.4], [c.x, c.y + 3.6]),
                ([c.x, c.y + 3.6], [c.x + 6.2, c.y + 0.4]),
                ([c.x - 6.2, c.y + 3.2], [c.x, c.y + 6.4]),
                ([c.x, c.y + 6.4], [c.x + 6.2, c.y + 3.2]),
            ] {
                curve_stroke(a, b, 1.25, color, z, primitives, payloads);
            }
        }
        ShellIcon::ChevronDown => {
            curve_stroke(
                [c.x - 4.2, c.y - 1.8],
                [c.x, c.y + 2.4],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x, c.y + 2.4],
                [c.x + 4.2, c.y - 1.8],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::ChevronUp => {
            curve_stroke(
                [c.x - 4.2, c.y + 2.4],
                [c.x, c.y - 1.8],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x, c.y - 1.8],
                [c.x + 4.2, c.y + 2.4],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::Back => {
            // 竖直 v 形：墨迹约 6x10px，与 WinUI 3 NavigationView 返回键一致。
            curve_stroke(
                [c.x + 2.2, c.y - 4.4],
                [c.x - 2.6, c.y],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 2.6, c.y],
                [c.x + 2.2, c.y + 4.4],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::Ellipsis => {
            // 三个 3px 圆点，总宽 14px，与 WinUI 顶部溢出按钮一致。
            for i in 0..3 {
                primitives.push(surface(
                    Rect::new(c.x - 7.0 + i as f32 * 5.5, c.y - 1.5, 3.0, 3.0),
                    1.5,
                    color,
                    z,
                ));
            }
        }
        ShellIcon::ChevronRight => {
            curve_stroke(
                [c.x - 1.8, c.y - 4.2],
                [c.x + 2.4, c.y],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 2.4, c.y],
                [c.x - 1.8, c.y + 4.2],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::Check => {
            curve_stroke(
                [c.x - 4.8, c.y + 0.2],
                [c.x - 1.2, c.y + 3.8],
                1.8,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 1.2, c.y + 3.8],
                [c.x + 5.2, c.y - 3.4],
                1.8,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::Close => {
            let half = 4.2;
            curve_stroke(
                [c.x - half, c.y - half],
                [c.x + half, c.y + half],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + half, c.y - half],
                [c.x - half, c.y + half],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::Plus => {
            primitives.push(surface(
                Rect::new(c.x - 5.5, c.y - 0.9, 11.0, 1.8),
                0.9,
                color,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 0.9, c.y - 5.5, 1.8, 11.0),
                0.9,
                color,
                z,
            ));
        }
        ShellIcon::Play => {
            curve_stroke(
                [c.x - 3.5, c.y - 4.8],
                [c.x + 4.5, c.y],
                1.8,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 4.5, c.y],
                [c.x - 3.5, c.y + 4.8],
                1.8,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 3.5, c.y - 4.8],
                [c.x - 3.5, c.y + 4.8],
                1.8,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::Undo => {
            // 撤销回弯箭头：上方左向箭杆 + 箭头 + 右侧 U 形回弯弧线（垂直居中于 c.y ± 5.0）。
            curve_stroke(
                [c.x - 4.6, c.y - 2.0],
                [c.x + 1.4, c.y - 2.0],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 4.6, c.y - 2.0],
                [c.x - 1.6, c.y - 5.0],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 4.6, c.y - 2.0],
                [c.x - 1.6, c.y + 1.0],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            quad_curve_stroke(
                [c.x + 1.4, c.y - 2.0],
                [c.x + 5.2, c.y - 2.0],
                [c.x + 5.2, c.y + 1.5],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            quad_curve_stroke(
                [c.x + 5.2, c.y + 1.5],
                [c.x + 5.2, c.y + 5.0],
                [c.x + 1.4, c.y + 5.0],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 1.4, c.y + 5.0],
                [c.x - 1.4, c.y + 5.0],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::Redo => {
            // 重做回弯箭头：Undo 水平镜像（垂直居中于 c.y ± 5.0）。
            curve_stroke(
                [c.x - 1.4, c.y - 2.0],
                [c.x + 4.6, c.y - 2.0],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 4.6, c.y - 2.0],
                [c.x + 1.6, c.y - 5.0],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 4.6, c.y - 2.0],
                [c.x + 1.6, c.y + 1.0],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            quad_curve_stroke(
                [c.x - 1.4, c.y - 2.0],
                [c.x - 5.2, c.y - 2.0],
                [c.x - 5.2, c.y + 1.5],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            quad_curve_stroke(
                [c.x - 5.2, c.y + 1.5],
                [c.x - 5.2, c.y + 5.0],
                [c.x - 1.4, c.y + 5.0],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 1.4, c.y + 5.0],
                [c.x + 1.4, c.y + 5.0],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::Terminal => {
            curve_stroke(
                [c.x - 6.0, c.y - 4.0],
                [c.x - 1.5, c.y],
                1.7,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 1.5, c.y],
                [c.x - 6.0, c.y + 4.0],
                1.7,
                color,
                z,
                primitives,
                payloads,
            );
            primitives.push(surface(
                Rect::new(c.x + 0.5, c.y + 3.0, 5.5, 1.8),
                0.9,
                color,
                z,
            ));
        }
        ShellIcon::Code => {
            curve_stroke(
                [c.x - 2.5, c.y - 4.0],
                [c.x - 6.2, c.y],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 6.2, c.y],
                [c.x - 2.5, c.y + 4.0],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 2.5, c.y - 4.0],
                [c.x + 6.2, c.y],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 6.2, c.y],
                [c.x + 2.5, c.y + 4.0],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::Sliders => {
            primitives.push(surface(
                Rect::new(c.x - 6.5, c.y - 4.0, 13.0, 1.6),
                0.8,
                color,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 2.5, c.y - 6.2, 3.6, 6.0),
                1.8,
                color,
                z + 1,
            ));
            primitives.push(surface(
                Rect::new(c.x - 6.5, c.y + 2.6, 13.0, 1.6),
                0.8,
                color,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x + 1.0, c.y + 0.4, 3.6, 6.0),
                1.8,
                color,
                z + 1,
            ));
        }
        ShellIcon::Bolt => {
            curve_stroke(
                [c.x + 1.2, c.y - 6.2],
                [c.x - 3.8, c.y + 0.4],
                1.8,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 3.8, c.y + 0.4],
                [c.x + 3.8, c.y - 0.4],
                1.8,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 3.8, c.y - 0.4],
                [c.x - 1.2, c.y + 6.2],
                1.8,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::Cpu => {
            primitives.push(outlined(
                Rect::new(c.x - 5.5, c.y - 5.5, 11.0, 11.0),
                2.5,
                Token::NONE,
                color,
                1.6,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 2.2, c.y - 2.2, 4.4, 4.4),
                1.0,
                color,
                z + 1,
            ));
        }
        ShellIcon::Shield => {
            primitives.push(outlined(
                Rect::new(c.x - 5.5, c.y - 6.0, 11.0, 12.0),
                4.0,
                Token::NONE,
                color,
                1.6,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 0.8, c.y - 3.2, 1.6, 6.4),
                0.8,
                color,
                z + 1,
            ));
        }
        ShellIcon::Sparkles => {
            // 主四角内凹星芒（4 条二次贝塞尔弧线 + 中心亮点）+ 右上角伴星十字星芒。
            let mx = c.x - 1.5;
            let my = c.y + 0.8;
            let r = 5.4;
            let top = [mx, my - r];
            let right = [mx + r, my];
            let bottom = [mx, my + r];
            let left = [mx - r, my];
            let center = [mx, my];
            for (p0, p2) in [(top, right), (right, bottom), (bottom, left), (left, top)] {
                quad_curve_stroke(p0, center, p2, 1.4, color, z, primitives, payloads);
            }
            primitives.push(surface(
                Rect::new(mx - 1.2, my - 1.2, 2.4, 2.4),
                1.2,
                color,
                z + 1,
            ));
            // 右上角伴星（竖横交叉星芒）。
            let sx = c.x + 4.4;
            let sy = c.y - 4.4;
            let sr = 2.4;
            curve_stroke(
                [sx, sy - sr],
                [sx, sy + sr],
                1.4,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [sx - sr, sy],
                [sx + sr, sy],
                1.4,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::Eye => {
            primitives.push(outlined(
                Rect::new(c.x - 6.5, c.y - 4.2, 13.0, 8.4),
                4.2,
                Token::NONE,
                color,
                1.5,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 2.0, c.y - 2.0, 4.0, 4.0),
                2.0,
                color,
                z + 1,
            ));
        }
        ShellIcon::Folder => {
            primitives.push(surface(
                Rect::new(c.x - 6.5, c.y - 5.5, 5.5, 2.5),
                1.2,
                color,
                z,
            ));
            primitives.push(outlined(
                Rect::new(c.x - 6.5, c.y - 3.5, 13.0, 9.0),
                2.2,
                Token::NONE,
                color,
                1.6,
                0.0,
                z + 1,
            ));
        }
        ShellIcon::ArrowUp => {
            curve_stroke(
                [c.x, c.y - 4.8],
                [c.x, c.y + 4.8],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 3.6, c.y - 1.2],
                [c.x, c.y - 4.8],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 3.6, c.y - 1.2],
                [c.x, c.y - 4.8],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::ArrowDown => {
            curve_stroke(
                [c.x, c.y - 4.8],
                [c.x, c.y + 4.8],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 3.6, c.y + 1.2],
                [c.x, c.y + 4.8],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 3.6, c.y + 1.2],
                [c.x, c.y + 4.8],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::ArrowRight => {
            curve_stroke(
                [c.x - 5.0, c.y],
                [c.x + 4.5, c.y],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 1.0, c.y - 3.6],
                [c.x + 4.5, c.y],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 1.0, c.y + 3.6],
                [c.x + 4.5, c.y],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::Rocket => {
            // 机身 + 两侧尾翼 + 尾焰。
            primitives.push(surface(
                Rect::new(c.x - 2.2, c.y - 6.4, 4.4, 11.2),
                2.2,
                color,
                z,
            ));
            curve_stroke(
                [c.x - 3.0, c.y + 1.4],
                [c.x - 5.6, c.y + 5.4],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 3.0, c.y + 1.4],
                [c.x + 5.6, c.y + 5.4],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            primitives.push(surface(
                Rect::new(c.x - 1.2, c.y + 5.6, 2.4, 2.4),
                1.2,
                color,
                z + 1,
            ));
        }
        ShellIcon::EnvVars => {
            // 完整 `$` 字形：中轴竖干 + 上中下三横笔与 S 形折段。
            primitives.push(surface(
                Rect::new(c.x - 0.8, c.y - 6.8, 1.6, 13.6),
                0.8,
                color,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 3.6, c.y - 4.8, 7.2, 1.5),
                0.75,
                color,
                z + 1,
            ));
            primitives.push(surface(
                Rect::new(c.x - 3.6, c.y - 4.8, 1.5, 4.8),
                0.75,
                color,
                z + 1,
            ));
            primitives.push(surface(
                Rect::new(c.x - 3.6, c.y - 0.75, 7.2, 1.5),
                0.75,
                color,
                z + 1,
            ));
            primitives.push(surface(
                Rect::new(c.x + 2.1, c.y - 0.75, 1.5, 4.8),
                0.75,
                color,
                z + 1,
            ));
            primitives.push(surface(
                Rect::new(c.x - 3.6, c.y + 3.3, 7.2, 1.5),
                0.75,
                color,
                z + 1,
            ));
        }
        ShellIcon::Link => {
            // 两个交叠圆环构成链环。
            primitives.push(outlined(
                Rect::new(c.x - 6.6, c.y - 3.6, 7.6, 7.2),
                3.6,
                Token::NONE,
                color,
                1.6,
                0.0,
                z,
            ));
            primitives.push(outlined(
                Rect::new(c.x - 1.0, c.y - 3.6, 7.6, 7.2),
                3.6,
                Token::NONE,
                color,
                1.6,
                0.0,
                z,
            ));
        }
        ShellIcon::Keyboard => {
            // 键帽外框 + 三个按键 + 空格条。
            primitives.push(outlined(
                Rect::new(c.x - 7.0, c.y - 4.4, 14.0, 8.8),
                2.0,
                Token::NONE,
                color,
                1.5,
                0.0,
                z,
            ));
            for i in 0..3 {
                primitives.push(surface(
                    Rect::new(c.x - 4.4 + i as f32 * 3.4, c.y - 2.0, 1.8, 1.8),
                    0.5,
                    color,
                    z + 1,
                ));
            }
            primitives.push(surface(
                Rect::new(c.x - 3.6, c.y + 1.2, 7.2, 1.6),
                0.8,
                color,
                z + 1,
            ));
        }
        ShellIcon::Package => {
            // 箱体 + 顶盖 + 中缝胶带。
            primitives.push(outlined(
                Rect::new(c.x - 6.2, c.y - 5.0, 12.4, 11.6),
                2.0,
                Token::NONE,
                color,
                1.6,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 6.2, c.y - 5.0, 12.4, 1.8),
                0.9,
                color,
                z + 1,
            ));
            primitives.push(surface(
                Rect::new(c.x - 0.9, c.y - 5.0, 1.8, 4.2),
                0.4,
                color,
                z + 1,
            ));
        }
        ShellIcon::Radar => {
            // 同心扫描环 + 中心目标点。
            primitives.push(outlined(
                Rect::new(c.x - 7.0, c.y - 7.0, 14.0, 14.0),
                7.0,
                Token::NONE,
                color,
                1.5,
                0.0,
                z,
            ));
            primitives.push(outlined(
                Rect::new(c.x - 3.6, c.y - 3.6, 7.2, 7.2),
                3.6,
                Token::NONE,
                color,
                1.4,
                0.0,
                z + 1,
            ));
            primitives.push(surface(
                Rect::new(c.x - 1.2, c.y - 1.2, 2.4, 2.4),
                1.2,
                color,
                z + 2,
            ));
        }
        ShellIcon::Pulse => {
            // 心电波形：基线 → 峰 → 谷 → 基线。
            for (start, end) in [
                ([c.x - 6.6, c.y], [c.x - 3.2, c.y]),
                ([c.x - 3.2, c.y], [c.x - 1.2, c.y - 4.6]),
                ([c.x - 1.2, c.y - 4.6], [c.x + 1.0, c.y + 4.6]),
                ([c.x + 1.0, c.y + 4.6], [c.x + 3.0, c.y]),
                ([c.x + 3.0, c.y], [c.x + 6.6, c.y]),
            ] {
                curve_stroke(start, end, 1.6, color, z, primitives, payloads);
            }
        }
        ShellIcon::GpuChip => {
            // 芯片本体 + 中心核 + 四边引脚。
            primitives.push(outlined(
                Rect::new(c.x - 5.0, c.y - 5.0, 10.0, 10.0),
                2.2,
                Token::NONE,
                color,
                1.6,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 2.0, c.y - 2.0, 4.0, 4.0),
                1.0,
                color,
                z + 1,
            ));
            for (dx, dy, w, h) in [
                (-1.4, -7.6, 2.8, 2.0),
                (-1.4, 5.6, 2.8, 2.0),
                (-7.6, -1.4, 2.0, 2.8),
                (5.6, -1.4, 2.0, 2.8),
            ] {
                primitives.push(surface(Rect::new(c.x + dx, c.y + dy, w, h), 0.6, color, z));
            }
        }
        ShellIcon::Dashboard => {
            // 表盘外环 + 指针 + 轴心。
            primitives.push(outlined(
                Rect::new(c.x - 7.0, c.y - 7.0, 14.0, 14.0),
                7.0,
                Token::NONE,
                color,
                1.6,
                0.0,
                z,
            ));
            curve_stroke(
                [c.x, c.y + 1.6],
                [c.x + 4.2, c.y - 3.4],
                1.8,
                color,
                z + 2,
                primitives,
                payloads,
            );
            primitives.push(surface(
                Rect::new(c.x - 1.4, c.y + 0.2, 2.8, 2.8),
                1.4,
                color,
                z + 2,
            ));
        }
        ShellIcon::Beaker => {
            // 对称瓶口横沿 + 瓶颈左右侧壁 + 杯体 + 液面。
            primitives.push(surface(
                Rect::new(c.x - 3.6, c.y - 6.8, 7.2, 1.4),
                0.7,
                color,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 2.6, c.y - 6.2, 1.4, 3.8),
                0.7,
                color,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x + 1.2, c.y - 6.2, 1.4, 3.8),
                0.7,
                color,
                z,
            ));
            primitives.push(outlined(
                Rect::new(c.x - 5.2, c.y - 3.0, 10.4, 9.4),
                2.4,
                Token::NONE,
                color,
                1.6,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 3.6, c.y + 1.6, 7.2, 2.0),
                0.8,
                color,
                z + 1,
            ));
        }
        ShellIcon::Window => {
            // 空心窗口外框 + 标题栏分隔线 + 空心标题栏内清晰可见的窗口控制点。
            primitives.push(outlined(
                Rect::new(c.x - 7.0, c.y - 5.6, 14.0, 11.2),
                2.0,
                Token::NONE,
                color,
                1.5,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 6.4, c.y - 1.8, 12.8, 1.2),
                0.0,
                color,
                z,
            ));
            for dx in [0.4_f32, 2.4, 4.4] {
                primitives.push(surface(
                    Rect::new(c.x + dx, c.y - 3.9, 1.2, 1.2),
                    0.6,
                    color,
                    z + 1,
                ));
            }
        }
        ShellIcon::Settings => {
            // Win11 Fluent 1.25px 细线 8 齿齿轮：纤细外环 + 8 个精致短齿 + 细内圆，留出充足负空间。
            primitives.push(outlined(
                Rect::new(c.x - 4.8, c.y - 4.8, 9.6, 9.6),
                4.8,
                Token::NONE,
                color,
                1.25,
                0.0,
                z,
            ));
            primitives.push(outlined(
                Rect::new(c.x - 2.0, c.y - 2.0, 4.0, 4.0),
                2.0,
                Token::NONE,
                color,
                1.25,
                0.0,
                z,
            ));
            for deg in [0.0f32, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0] {
                let rad = deg.to_radians();
                let (sin_a, cos_a) = rad.sin_cos();
                curve_stroke(
                    [c.x + cos_a * 4.6, c.y + sin_a * 4.6],
                    [c.x + cos_a * 6.6, c.y + sin_a * 6.6],
                    1.25,
                    color,
                    z,
                    primitives,
                    payloads,
                );
            }
        }
        ShellIcon::ArrowLeft => {
            curve_stroke(
                [c.x + 5.0, c.y],
                [c.x - 4.5, c.y],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 1.0, c.y - 3.6],
                [c.x - 4.5, c.y],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 1.0, c.y + 3.6],
                [c.x - 4.5, c.y],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::ChevronLeft => {
            curve_stroke(
                [c.x + 1.8, c.y - 4.2],
                [c.x - 2.4, c.y],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 2.4, c.y],
                [c.x + 1.8, c.y + 4.2],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::ChevronsLeft => {
            for offset_x in [-2.2f32, 2.2] {
                curve_stroke(
                    [c.x + offset_x + 1.8, c.y - 3.8],
                    [c.x + offset_x - 2.0, c.y],
                    1.5,
                    color,
                    z,
                    primitives,
                    payloads,
                );
                curve_stroke(
                    [c.x + offset_x - 2.0, c.y],
                    [c.x + offset_x + 1.8, c.y + 3.8],
                    1.5,
                    color,
                    z,
                    primitives,
                    payloads,
                );
            }
        }
        ShellIcon::Refresh => {
            // 随 rect 等比缩放的 280° 开口圆弧（4 段解析二次贝塞尔）+ 右上角利落箭头尖，
            // 光学线宽按容器尺寸收敛，消除 16px 小尺寸下三段粗线在端点堆叠成糊团的缺陷。
            let s = (rect.width().min(rect.height()).max(10.0)) / 16.0;
            let r = 5.5 * s;
            let thickness = (1.25 * s).clamp(1.1, 1.9);
            let start_deg = 36.0_f32;
            let sweep_deg = 282.0_f32;
            let seg_deg = sweep_deg / 4.0;
            let ctrl_r = r / (seg_deg * 0.5).to_radians().cos();

            let pt = |deg: f32, rad: f32| -> [f32; 2] {
                let a = deg.to_radians();
                [c.x + rad * a.cos(), c.y + rad * a.sin()]
            };

            for i in 0..4 {
                let a0 = start_deg + seg_deg * (i as f32);
                let a1 = start_deg + seg_deg * ((i + 1) as f32);
                let mid = (a0 + a1) * 0.5;
                quad_curve_stroke(
                    pt(a0, r),
                    pt(mid, ctrl_r),
                    pt(a1, r),
                    thickness,
                    color,
                    z,
                    primitives,
                    payloads,
                );
            }
            let tip = pt(start_deg + sweep_deg, r);
            let wing = 3.1 * s;
            curve_stroke(
                [tip[0], tip[1] - wing],
                tip,
                thickness,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [tip[0] - wing, tip[1]],
                tip,
                thickness,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::FolderOpen => {
            // 顶部标签耳 + 后背边框 + 前倾展开折页线。
            primitives.push(surface(
                Rect::new(c.x - 6.5, c.y - 5.6, 5.2, 2.2),
                1.0,
                color,
                z,
            ));
            primitives.push(outlined(
                Rect::new(c.x - 6.5, c.y - 3.8, 12.2, 8.8),
                2.0,
                Token::NONE,
                color,
                1.5,
                0.0,
                z,
            ));
            curve_stroke(
                [c.x - 5.6, c.y + 4.8],
                [c.x - 3.6, c.y - 0.6],
                1.5,
                color,
                z + 1,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 3.6, c.y - 0.6],
                [c.x + 6.8, c.y - 0.6],
                1.5,
                color,
                z + 1,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 6.8, c.y - 0.6],
                [c.x + 5.0, c.y + 4.8],
                1.5,
                color,
                z + 1,
                primitives,
                payloads,
            );
        }
        ShellIcon::Drive => {
            // 卧式磁盘机身 + 右侧指示灯。
            primitives.push(outlined(
                Rect::new(c.x - 6.6, c.y - 3.8, 13.2, 7.6),
                2.0,
                Token::NONE,
                color,
                1.6,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 4.4, c.y - 0.8, 4.6, 1.6),
                0.8,
                color,
                z + 1,
            ));
            primitives.push(surface(
                Rect::new(c.x + 2.8, c.y - 1.1, 2.2, 2.2),
                1.1,
                color,
                z + 1,
            ));
        }
        ShellIcon::Computer => {
            // 显示屏外框 + 支架颈 + 底座。
            primitives.push(outlined(
                Rect::new(c.x - 6.8, c.y - 5.8, 13.6, 9.0),
                1.8,
                Token::NONE,
                color,
                1.5,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 1.2, c.y + 3.2, 2.4, 2.2),
                0.6,
                color,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 4.0, c.y + 5.0, 8.0, 1.5),
                0.75,
                color,
                z,
            ));
        }
        ShellIcon::Desktop => {
            // 显示屏外框 + 任务栏底带 + 两个桌面小图标。
            primitives.push(outlined(
                Rect::new(c.x - 6.8, c.y - 5.4, 13.6, 10.8),
                1.8,
                Token::NONE,
                color,
                1.5,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 6.0, c.y + 2.4, 12.0, 2.2),
                0.6,
                color,
                z + 1,
            ));
            primitives.push(surface(
                Rect::new(c.x - 4.4, c.y - 3.2, 2.2, 2.2),
                0.6,
                color,
                z + 1,
            ));
            primitives.push(surface(
                Rect::new(c.x - 4.4, c.y - 0.2, 2.2, 2.2),
                0.6,
                color,
                z + 1,
            ));
        }
        ShellIcon::Download => {
            // 向下箭头 + 底部托盘横线。
            curve_stroke(
                [c.x, c.y - 5.4],
                [c.x, c.y + 2.4],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 3.4, c.y - 0.8],
                [c.x, c.y + 2.4],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 3.4, c.y - 0.8],
                [c.x, c.y + 2.4],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            primitives.push(surface(
                Rect::new(c.x - 5.8, c.y + 4.4, 11.6, 1.6),
                0.8,
                color,
                z,
            ));
        }
        ShellIcon::Documents => {
            // 文档外框 + 三行文字横条。
            primitives.push(outlined(
                Rect::new(c.x - 5.4, c.y - 6.6, 10.8, 13.2),
                1.8,
                Token::NONE,
                color,
                1.5,
                0.0,
                z,
            ));
            for (dy, w) in [(-2.6f32, 6.4f32), (0.2, 6.4), (3.0, 4.4)] {
                primitives.push(surface(
                    Rect::new(c.x - 3.2, c.y + dy, w, 1.4),
                    0.7,
                    color,
                    z + 1,
                ));
            }
        }
        ShellIcon::Pictures => {
            // 相框 + 太阳圆点 + 山峰折线。
            primitives.push(outlined(
                Rect::new(c.x - 6.6, c.y - 5.4, 13.2, 10.8),
                1.8,
                Token::NONE,
                color,
                1.5,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x + 1.8, c.y - 3.4, 2.4, 2.4),
                1.2,
                color,
                z + 1,
            ));
            curve_stroke(
                [c.x - 4.8, c.y + 3.6],
                [c.x - 1.2, c.y - 0.4],
                1.5,
                color,
                z + 1,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 1.2, c.y - 0.4],
                [c.x + 2.4, c.y + 2.6],
                1.5,
                color,
                z + 1,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 2.4, c.y + 2.6],
                [c.x + 4.8, c.y + 0.6],
                1.5,
                color,
                z + 1,
                primitives,
                payloads,
            );
        }
        ShellIcon::Music => {
            // 音符符头 + 符干 + 符尾。
            primitives.push(surface(
                Rect::new(c.x - 4.4, c.y + 1.6, 4.4, 3.6),
                1.8,
                color,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 1.2, c.y - 5.4, 1.6, 8.8),
                0.8,
                color,
                z,
            ));
            curve_stroke(
                [c.x - 0.4, c.y - 5.0],
                [c.x + 4.4, c.y - 3.0],
                1.8,
                color,
                z,
                primitives,
                payloads,
            );
            primitives.push(surface(
                Rect::new(c.x + 3.0, c.y - 3.6, 1.6, 5.2),
                0.8,
                color,
                z,
            ));
        }
        ShellIcon::Videos => {
            // 视频外框 + 中心播放三角。
            primitives.push(outlined(
                Rect::new(c.x - 6.6, c.y - 5.0, 13.2, 10.0),
                2.0,
                Token::NONE,
                color,
                1.5,
                0.0,
                z,
            ));
            curve_stroke(
                [c.x - 2.0, c.y - 2.6],
                [c.x + 2.8, c.y],
                1.6,
                color,
                z + 1,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 2.8, c.y],
                [c.x - 2.0, c.y + 2.6],
                1.6,
                color,
                z + 1,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 2.0, c.y - 2.6],
                [c.x - 2.0, c.y + 2.6],
                1.6,
                color,
                z + 1,
                primitives,
                payloads,
            );
        }
        ShellIcon::Pin => {
            // Win11 原生 45° 斜向图钉：右上钉帽 + 斜向钉身 + 斜向底座 + 左下斜针。
            // 1. 右上斜向钉帽
            curve_stroke(
                [c.x + 0.8, c.y - 5.6],
                [c.x + 5.6, c.y - 0.8],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            // 2. 钉身上侧斜边
            curve_stroke(
                [c.x + 1.6, c.y - 4.8],
                [c.x - 1.4, c.y - 1.8],
                1.5,
                color,
                z,
                primitives,
                payloads,
            );
            // 3. 钉身下侧斜边
            curve_stroke(
                [c.x + 4.8, c.y - 1.6],
                [c.x + 1.8, c.y + 1.4],
                1.5,
                color,
                z,
                primitives,
                payloads,
            );
            // 4. 斜向底座横杠
            curve_stroke(
                [c.x - 3.4, c.y - 2.6],
                [c.x + 2.6, c.y + 3.4],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            // 5. 左下斜针
            curve_stroke(
                [c.x - 0.4, c.y + 0.4],
                [c.x - 5.6, c.y + 5.6],
                1.5,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::Home => {
            // 屋顶人字坡 + 房屋主体。
            curve_stroke(
                [c.x - 6.2, c.y - 0.6],
                [c.x, c.y - 6.0],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x, c.y - 6.0],
                [c.x + 6.2, c.y - 0.6],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            primitives.push(outlined(
                Rect::new(c.x - 4.6, c.y - 1.2, 9.2, 7.0),
                1.4,
                Token::NONE,
                color,
                1.5,
                0.0,
                z,
            ));
        }
        ShellIcon::MoreHorizontal => {
            for offset_x in [-4.8f32, 0.0, 4.8] {
                primitives.push(surface(
                    Rect::new(c.x + offset_x - 1.2, c.y - 1.2, 2.4, 2.4),
                    1.2,
                    color,
                    z,
                ));
            }
        }
        ShellIcon::Sort => {
            // 左列向上箭头 + 右列向下箭头。
            curve_stroke(
                [c.x - 3.0, c.y + 4.6],
                [c.x - 3.0, c.y - 4.6],
                1.5,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 5.2, c.y - 2.2],
                [c.x - 3.0, c.y - 4.6],
                1.5,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 0.8, c.y - 2.2],
                [c.x - 3.0, c.y - 4.6],
                1.5,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 3.0, c.y - 4.6],
                [c.x + 3.0, c.y + 4.6],
                1.5,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 0.8, c.y + 2.2],
                [c.x + 3.0, c.y + 4.6],
                1.5,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 5.2, c.y + 2.2],
                [c.x + 3.0, c.y + 4.6],
                1.5,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::Filter => {
            // 漏斗顶边 + 左右斜壁 + 底部出流管。
            curve_stroke(
                [c.x - 6.0, c.y - 4.8],
                [c.x + 6.0, c.y - 4.8],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 6.0, c.y - 4.8],
                [c.x - 1.4, c.y + 0.6],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 6.0, c.y - 4.8],
                [c.x + 1.4, c.y + 0.6],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
            primitives.push(surface(
                Rect::new(c.x - 1.0, c.y + 0.6, 2.0, 5.2),
                0.8,
                color,
                z,
            ));
        }
        ShellIcon::Palette => {
            // 调色板非对称圆角外轮廓（右下拇指托收口）+ 4 个弧形排列色点 + 右下拇指孔。
            primitives.push(instance(
                Rect::new(c.x - 6.8, c.y - 6.8, 13.6, 13.6),
                [6.8, 6.8, 2.4, 6.8],
                Token::NONE,
                color,
                1.5,
                0.0,
                PrimType::RoundedRect,
                SubElement::Background,
                z,
            ));
            for (dx, dy) in [(-3.6, 1.2), (-2.6, -2.6), (1.2, -3.6), (3.8, -0.8)] {
                primitives.push(surface(
                    Rect::new(c.x + dx - 1.1, c.y + dy - 1.1, 2.2, 2.2),
                    1.1,
                    color,
                    z + 1,
                ));
            }
            primitives.push(outlined(
                Rect::new(c.x + 0.6, c.y + 1.2, 3.2, 3.2),
                1.6,
                Token::NONE,
                color,
                1.2,
                0.0,
                z + 1,
            ));
        }
        ShellIcon::Cut => {
            // 剪刀双指环 + 交叉刀刃。
            primitives.push(outlined(
                Rect::new(c.x - 5.6, c.y + 1.4, 4.2, 4.2),
                2.1,
                Token::NONE,
                color,
                1.4,
                0.0,
                z,
            ));
            primitives.push(outlined(
                Rect::new(c.x + 1.4, c.y + 1.4, 4.2, 4.2),
                2.1,
                Token::NONE,
                color,
                1.4,
                0.0,
                z,
            ));
            curve_stroke(
                [c.x - 2.0, c.y + 2.2],
                [c.x + 4.8, c.y - 5.6],
                1.4,
                color,
                z + 1,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 2.0, c.y + 2.2],
                [c.x - 4.8, c.y - 5.6],
                1.4,
                color,
                z + 1,
                primitives,
                payloads,
            );
        }
        ShellIcon::Copy => {
            // 前页圆角矩形 + 后页左上露出折线（不依赖不透明遮罩）。
            primitives.push(outlined(
                Rect::new(c.x - 2.4, c.y - 3.0, 8.2, 9.6),
                1.5,
                Token::NONE,
                color,
                1.4,
                0.0,
                z + 1,
            ));
            curve_stroke(
                [c.x - 5.4, c.y - 5.8],
                [c.x + 2.2, c.y - 5.8],
                1.4,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 5.4, c.y - 5.8],
                [c.x - 5.4, c.y + 3.2],
                1.4,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::Paste => {
            // 剪贴板主体 + 顶部夹扣 + 内部两条文本线。
            primitives.push(outlined(
                Rect::new(c.x - 5.2, c.y - 4.4, 10.4, 11.0),
                1.6,
                Token::NONE,
                color,
                1.4,
                0.0,
                z,
            ));
            primitives.push(outlined(
                Rect::new(c.x - 2.6, c.y - 6.4, 5.2, 2.6),
                1.0,
                Token::NONE,
                color,
                1.3,
                0.0,
                z + 1,
            ));
            primitives.push(surface(
                Rect::new(c.x - 2.6, c.y - 0.6, 5.2, 1.3),
                0.65,
                color,
                z + 1,
            ));
            primitives.push(surface(
                Rect::new(c.x - 2.6, c.y + 2.2, 3.8, 1.3),
                0.65,
                color,
                z + 1,
            ));
        }
        ShellIcon::Rename => {
            // 文本输入框轮廓 + 左侧 `A` 字形 + 右侧 `|` 文本光标。
            primitives.push(outlined(
                Rect::new(c.x - 6.6, c.y - 4.2, 13.2, 8.4),
                1.6,
                Token::NONE,
                color,
                1.3,
                0.0,
                z,
            ));
            curve_stroke(
                [c.x - 4.2, c.y + 2.2],
                [c.x - 2.4, c.y - 2.2],
                1.3,
                color,
                z + 1,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 2.4, c.y - 2.2],
                [c.x - 0.6, c.y + 2.2],
                1.3,
                color,
                z + 1,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x - 3.6, c.y + 0.8],
                [c.x - 1.2, c.y + 0.8],
                1.2,
                color,
                z + 1,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 2.8, c.y - 5.8],
                [c.x + 2.8, c.y + 5.8],
                1.4,
                color,
                z + 1,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 1.4, c.y - 5.8],
                [c.x + 4.2, c.y - 5.8],
                1.2,
                color,
                z + 1,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 1.4, c.y + 5.8],
                [c.x + 4.2, c.y + 5.8],
                1.2,
                color,
                z + 1,
                primitives,
                payloads,
            );
        }
        ShellIcon::Share => {
            // 共享托盘外框 + 右上出箭头。
            primitives.push(outlined(
                Rect::new(c.x - 6.0, c.y - 3.0, 9.2, 9.2),
                1.6,
                Token::NONE,
                color,
                1.4,
                0.0,
                z,
            ));
            curve_stroke(
                [c.x - 0.8, c.y + 1.0],
                [c.x + 5.6, c.y - 5.2],
                1.4,
                color,
                z + 1,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 1.8, c.y - 5.2],
                [c.x + 5.6, c.y - 5.2],
                1.4,
                color,
                z + 1,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 5.6, c.y - 5.2],
                [c.x + 5.6, c.y - 1.4],
                1.4,
                color,
                z + 1,
                primitives,
                payloads,
            );
        }
        ShellIcon::Delete => {
            // 垃圾桶顶盖横线 + 提手 + 桶身 + 两条竖纹。
            curve_stroke(
                [c.x - 5.8, c.y - 3.8],
                [c.x + 5.8, c.y - 3.8],
                1.4,
                color,
                z,
                primitives,
                payloads,
            );
            primitives.push(outlined(
                Rect::new(c.x - 2.2, c.y - 6.0, 4.4, 2.4),
                0.8,
                Token::NONE,
                color,
                1.3,
                0.0,
                z,
            ));
            primitives.push(outlined(
                Rect::new(c.x - 4.4, c.y - 3.8, 8.8, 10.0),
                1.4,
                Token::NONE,
                color,
                1.4,
                0.0,
                z,
            ));
            curve_stroke(
                [c.x - 1.6, c.y - 1.4],
                [c.x - 1.6, c.y + 3.8],
                1.2,
                color,
                z + 1,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 1.6, c.y - 1.4],
                [c.x + 1.6, c.y + 3.8],
                1.2,
                color,
                z + 1,
                primitives,
                payloads,
            );
        }
        ShellIcon::AddCircle => {
            // 外圆环 + 中心纤细加号。
            primitives.push(outlined(
                Rect::new(c.x - 6.4, c.y - 6.4, 12.8, 12.8),
                6.4,
                Token::NONE,
                color,
                1.4,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 3.4, c.y - 0.65, 6.8, 1.3),
                0.65,
                color,
                z + 1,
            ));
            primitives.push(surface(
                Rect::new(c.x - 0.65, c.y - 3.4, 1.3, 6.8),
                0.65,
                color,
                z + 1,
            ));
        }
        ShellIcon::PreviewPane => {
            // 窗口外框 + 右侧预览分栏竖线 + 预览窗格内两条摘要线。
            primitives.push(outlined(
                Rect::new(c.x - 6.6, c.y - 5.2, 13.2, 10.4),
                1.8,
                Token::NONE,
                color,
                1.4,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x + 1.0, c.y - 4.8, 1.3, 9.6),
                0.0,
                color,
                z + 1,
            ));
            primitives.push(surface(
                Rect::new(c.x + 3.0, c.y - 2.2, 2.4, 1.2),
                0.6,
                color,
                z + 1,
            ));
            primitives.push(surface(
                Rect::new(c.x + 3.0, c.y + 0.6, 2.0, 1.2),
                0.6,
                color,
                z + 1,
            ));
        }
        ShellIcon::DetailsView => {
            // 三行详细信息列表：左侧圆点 + 右侧水平明细线。
            for dy in [-4.0f32, 0.0, 4.0] {
                primitives.push(surface(
                    Rect::new(c.x - 6.2, c.y + dy - 0.9, 1.8, 1.8),
                    0.9,
                    color,
                    z,
                ));
                primitives.push(surface(
                    Rect::new(c.x - 3.2, c.y + dy - 0.7, 9.4, 1.4),
                    0.7,
                    color,
                    z,
                ));
            }
        }
        ShellIcon::LargeIconsView => {
            // 2x2 大图标线框方块。
            for dx in [-6.2f32, 0.8] {
                for dy in [-6.2f32, 0.8] {
                    primitives.push(outlined(
                        Rect::new(c.x + dx, c.y + dy, 5.4, 5.4),
                        1.4,
                        Token::NONE,
                        color,
                        1.4,
                        0.0,
                        z,
                    ));
                }
            }
        }
        ShellIcon::ViewOptions => {
            // Win11 命令栏「查看」图标：圆角外框矩形 + 底部独立细条。
            primitives.push(outlined(
                Rect::new(c.x - 6.2, c.y - 5.4, 12.4, 8.2),
                1.6,
                Token::NONE,
                color,
                1.5,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 6.2, c.y + 4.4, 12.4, 1.6),
                0.8,
                color,
                z,
            ));
        }
        ShellIcon::Save => {
            // 标准软盘轮廓：外框 + 顶部金属滑片框/竖槽 + 底部写入标签框。
            primitives.push(outlined(
                Rect::new(c.x - 6.0, c.y - 6.0, 12.0, 12.0),
                1.5,
                Token::NONE,
                color,
                1.4,
                0.0,
                z,
            ));
            primitives.push(outlined(
                Rect::new(c.x - 3.6, c.y - 6.0, 6.4, 4.4),
                0.6,
                Token::NONE,
                color,
                1.2,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x + 0.6, c.y - 4.8, 1.2, 2.2),
                0.4,
                color,
                z,
            ));
            primitives.push(outlined(
                Rect::new(c.x - 3.8, c.y + 0.8, 7.6, 5.2),
                0.6,
                Token::NONE,
                color,
                1.2,
                0.0,
                z,
            ));
        }
        ShellIcon::Calendar => {
            // 12x12 圆角外框 + 顶栏横线 + 顶部双装订环 + 内部 3x2 日历网格点。
            primitives.push(outlined(
                Rect::new(c.x - 6.0, c.y - 5.5, 12.0, 12.0),
                1.5,
                Token::NONE,
                color,
                1.2,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 5.0, c.y - 2.3, 10.0, 1.0),
                0.0,
                color,
                z,
            ));
            curve_stroke(
                [c.x - 3.0, c.y - 7.0],
                [c.x - 3.0, c.y - 4.8],
                1.2,
                color,
                z,
                primitives,
                payloads,
            );
            curve_stroke(
                [c.x + 3.0, c.y - 7.0],
                [c.x + 3.0, c.y - 4.8],
                1.2,
                color,
                z,
                primitives,
                payloads,
            );
            for dy in [0.4f32, 3.2] {
                for dx in [-3.4f32, -0.7, 2.0] {
                    primitives.push(surface(
                        Rect::new(c.x + dx, c.y + dy, 1.4, 1.4),
                        0.4,
                        color,
                        z,
                    ));
                }
            }
        }
        ShellIcon::Bold => {
            // 粗体 B 矢量轮廓：左侧加粗竖干 + 上窄下宽双半圆弧肚。
            primitives.push(surface(
                Rect::new(c.x - 4.2, c.y - 5.6, 2.2, 11.2),
                0.6,
                color,
                z,
            ));
            primitives.push(outlined(
                Rect::new(c.x - 3.6, c.y - 5.6, 7.0, 5.8),
                2.6,
                Token::NONE,
                color,
                2.0,
                0.0,
                z,
            ));
            primitives.push(outlined(
                Rect::new(c.x - 3.6, c.y - 0.6, 8.0, 6.2),
                2.8,
                Token::NONE,
                color,
                2.0,
                0.0,
                z,
            ));
        }
        ShellIcon::Star => {
            // 空心五角星：10 个交替外顶与内谷连成闭合折线。
            let mut pts = [[0.0f32; 2]; 10];
            for (idx, pt) in pts.iter_mut().enumerate() {
                let rad = (-90.0f32 + idx as f32 * 36.0).to_radians();
                let r = if idx % 2 == 0 { 6.8 } else { 2.9 };
                let (sin_a, cos_a) = rad.sin_cos();
                *pt = [c.x + cos_a * r, c.y + sin_a * r];
            }
            for idx in 0..10 {
                curve_stroke(
                    pts[idx],
                    pts[(idx + 1) % 10],
                    1.3,
                    color,
                    z,
                    primitives,
                    payloads,
                );
            }
        }
        ShellIcon::StarFilled => {
            // 实心五角星：10 段外轮廓 + 5 条中心至外顶星芒加粗笔画 + 中心填充圆。
            let mut pts = [[0.0f32; 2]; 10];
            for (idx, pt) in pts.iter_mut().enumerate() {
                let rad = (-90.0f32 + idx as f32 * 36.0).to_radians();
                let r = if idx % 2 == 0 { 6.8 } else { 2.9 };
                let (sin_a, cos_a) = rad.sin_cos();
                *pt = [c.x + cos_a * r, c.y + sin_a * r];
            }
            for idx in 0..10 {
                curve_stroke(
                    pts[idx],
                    pts[(idx + 1) % 10],
                    1.4,
                    color,
                    z,
                    primitives,
                    payloads,
                );
            }
            for idx in (0..10).step_by(2) {
                let rad = (-90.0f32 + idx as f32 * 36.0).to_radians();
                let (sin_a, cos_a) = rad.sin_cos();
                curve_stroke(
                    [c.x, c.y],
                    [c.x + cos_a * 5.0, c.y + sin_a * 5.0],
                    2.6,
                    color,
                    z,
                    primitives,
                    payloads,
                );
            }
            primitives.push(surface(
                Rect::new(c.x - 3.0, c.y - 3.0, 6.0, 6.0),
                3.0,
                color,
                z,
            ));
        }
        ShellIcon::AllApps => {
            // 四宫格应用网格（供 FontIcon U+E71D 矢量回退）。
            for row in 0..2 {
                for col in 0..2 {
                    primitives.push(surface(
                        Rect::new(
                            c.x - 6.2 + col as f32 * 7.4,
                            c.y - 6.2 + row as f32 * 7.4,
                            5.0,
                            5.0,
                        ),
                        1.2,
                        color,
                        z,
                    ));
                }
            }
        }
        ShellIcon::EyeOff => {
            // 眼睛外廓 + 对角隐藏斜杠。
            primitives.push(outlined(
                Rect::new(c.x - 6.2, c.y - 3.6, 12.4, 7.2),
                3.6,
                Token::NONE,
                color,
                1.4,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 1.8, c.y - 1.8, 3.6, 3.6),
                1.8,
                color,
                z,
            ));
            curve_stroke(
                [c.x - 6.2, c.y - 5.4],
                [c.x + 6.2, c.y + 5.4],
                1.6,
                color,
                z,
                primitives,
                payloads,
            );
        }
        ShellIcon::Lock => {
            // 闭合挂锁：顶部 U 形锁梁 + 底部圆角锁体。
            primitives.push(outlined(
                Rect::new(c.x - 3.4, c.y - 6.2, 6.8, 6.0),
                3.4,
                Token::NONE,
                color,
                1.4,
                0.0,
                z,
            ));
            primitives.push(outlined(
                Rect::new(c.x - 5.2, c.y - 1.2, 10.4, 7.4),
                1.8,
                Token::NONE,
                color,
                1.4,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 1.1, c.y + 1.4, 2.2, 2.4),
                1.0,
                color,
                z,
            ));
        }
        ShellIcon::Unlock => {
            // 开启挂锁：右移开启锁梁 + 底部圆角锁体。
            primitives.push(outlined(
                Rect::new(c.x - 1.2, c.y - 6.4, 6.2, 5.6),
                3.0,
                Token::NONE,
                color,
                1.4,
                0.0,
                z,
            ));
            primitives.push(outlined(
                Rect::new(c.x - 5.2, c.y - 1.2, 10.4, 7.4),
                1.8,
                Token::NONE,
                color,
                1.4,
                0.0,
                z,
            ));
        }
        ShellIcon::History => {
            // 历史时钟：圆环外廓 + 时针分针 + 左上回溯箭头。
            primitives.push(outlined(
                Rect::new(c.x - 5.8, c.y - 5.8, 11.6, 11.6),
                5.8,
                Token::NONE,
                color,
                1.4,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 0.7, c.y - 3.4, 1.4, 4.0),
                0.7,
                color,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x - 0.4, c.y - 0.4, 3.6, 1.4),
                0.7,
                color,
                z,
            ));
        }
        ShellIcon::Group => {
            // 编组：外接虚框感轮廓 + 内部两张重叠图元卡片。
            primitives.push(outlined(
                Rect::new(c.x - 6.2, c.y - 6.2, 12.4, 12.4),
                2.0,
                Token::NONE,
                color,
                1.2,
                0.0,
                z,
            ));
            primitives.push(outlined(
                Rect::new(c.x - 3.8, c.y - 3.8, 5.2, 5.2),
                1.0,
                Token::NONE,
                color,
                1.3,
                0.0,
                z,
            ));
            primitives.push(outlined(
                Rect::new(c.x - 1.2, c.y - 1.2, 5.2, 5.2),
                1.0,
                Token::NONE,
                color,
                1.3,
                0.0,
                z,
            ));
        }
        ShellIcon::Ungroup => {
            // 解组：左上与右下分离的两个独立选框。
            primitives.push(outlined(
                Rect::new(c.x - 6.0, c.y - 6.0, 6.2, 6.2),
                1.2,
                Token::NONE,
                color,
                1.4,
                0.0,
                z,
            ));
            primitives.push(outlined(
                Rect::new(c.x - 0.2, c.y - 0.2, 6.2, 6.2),
                1.2,
                Token::NONE,
                color,
                1.4,
                0.0,
                z,
            ));
        }
        ShellIcon::RotateCw => {
            // 顺时针旋转：圆环 + 右上方向箭头。
            primitives.push(outlined(
                Rect::new(c.x - 5.4, c.y - 5.4, 10.8, 10.8),
                5.4,
                Token::NONE,
                color,
                1.5,
                0.0,
                z,
            ));
            primitives.push(surface(
                Rect::new(c.x + 2.2, c.y - 6.0, 3.6, 3.6),
                0.8,
                color,
                z,
            ));
        }
        ShellIcon::DragHandle => {
            // 2×3 抓取圆点（悬浮面板拖拽把手）。
            for row in 0..3 {
                for col in 0..2 {
                    primitives.push(surface(
                        Rect::new(
                            c.x - 2.6 + col as f32 * 3.6,
                            c.y - 4.4 + row as f32 * 3.6,
                            1.8,
                            1.8,
                        ),
                        0.9,
                        color,
                        z,
                    ));
                }
            }
        }
        ShellIcon::ResetView => {
            // 四角定位框 + 中心圆点（复位视口）。
            for &(dx, dy) in &[(-5.6_f32, -5.6_f32), (2.4, -5.6), (-5.6, 2.4), (2.4, 2.4)] {
                primitives.push(outlined(
                    Rect::new(c.x + dx, c.y + dy, 3.2, 3.2),
                    0.8,
                    Token::NONE,
                    color,
                    1.3,
                    0.0,
                    z,
                ));
            }
            primitives.push(surface(
                Rect::new(c.x - 1.4, c.y - 1.4, 2.8, 2.8),
                1.4,
                color,
                z,
            ));
        }
        ShellIcon::PanelLeft => {
            // Win11 细线左侧栏图标：1.25px 外圆角框 + 左侧分隔竖线（与 PreviewPane 镜像对称）。
            primitives.push(outlined(
                Rect::new(c.x - 6.6, c.y - 5.2, 13.2, 10.4),
                1.8,
                Token::NONE,
                color,
                1.25,
                0.0,
                z,
            ));
            curve_stroke(
                [c.x - 2.2, c.y - 4.8],
                [c.x - 2.2, c.y + 4.8],
                1.25,
                color,
                z + 1,
                primitives,
                payloads,
            );
        }
        ShellIcon::FolderAdd => {
            // Win11 细线新建文件夹：1.25px 文件夹轮廓 + 右下角小加号。
            for (a, b) in [
                ([c.x - 6.2, c.y - 3.6], [c.x - 6.2, c.y - 5.2]),
                ([c.x - 6.2, c.y - 5.2], [c.x - 1.4, c.y - 5.2]),
                ([c.x - 1.4, c.y - 5.2], [c.x, c.y - 3.6]),
                ([c.x, c.y - 3.6], [c.x + 6.2, c.y - 3.6]),
                ([c.x + 6.2, c.y - 3.6], [c.x + 6.2, c.y + 0.2]),
                ([c.x - 6.2, c.y - 3.6], [c.x - 6.2, c.y + 5.0]),
                ([c.x - 6.2, c.y + 5.0], [c.x + 0.6, c.y + 5.0]),
                // 右下角小加号
                ([c.x + 2.0, c.y + 3.8], [c.x + 6.8, c.y + 3.8]),
                ([c.x + 4.4, c.y + 1.4], [c.x + 4.4, c.y + 6.2]),
            ] {
                curve_stroke(a, b, 1.25, color, z, primitives, payloads);
            }
        }
    }

    // 统一将 ShellIcon 全部矢量图元提升至 SubElement::Content，
    // 确保图标恒定位于同层背景与行高亮胶囊（SubElement::Background）之上。
    let sub_mask = 0x7u32 << 16;
    let content_bits = u32::from(SubElement::Content as u8) << 16;
    for prim in &mut primitives[start..] {
        prim.prim_type_and_flags = (prim.prim_type_and_flags & !sub_mask) | content_bits;
    }
}

/// 纯装饰性的 [`ShellIcon`] 控件描述符。
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ShellIconDesc {
    /// 图标种类。
    pub icon: ShellIcon,
    /// 尺寸（正方形边长）。
    pub size: f32,
    /// 前景颜色令牌。
    pub color: Token,
    /// 遮罩背景色令牌（仅 `ShellIcon::Moon` 使用）。
    pub background: Token,
    /// 绘制深度。
    pub z: u16,
}

impl ShellIconDesc {
    /// 创建默认 20px 的矢量图标描述符。
    #[must_use]
    pub const fn new(icon: ShellIcon) -> Self {
        Self {
            icon,
            size: 20.0,
            color: Token::TEXT_PRIMARY,
            background: Token::SURFACE_RAISED,
            z: 690,
        }
    }

    /// 设置图标正方形尺寸。
    #[must_use]
    pub const fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// 设置图标颜色令牌。
    #[must_use]
    pub const fn color(mut self, color: Token) -> Self {
        self.color = color;
        self
    }

    /// 设置图标背景色令牌。
    #[must_use]
    pub const fn background(mut self, background: Token) -> Self {
        self.background = background;
        self
    }
}

impl UiWidget for ShellIconDesc {
    type State = ();

    fn intrinsic_size(&self, _text_ctx: &mut TextCtx<'_>) -> Vec2 {
        Vec2::new(self.size.max(12.0), self.size.max(12.0))
    }

    fn emit_laid_out(
        &self,
        _node: u64,
        rect: Rect,
        _control: ControlState,
        _state: &Self::State,
        _text_ctx: &mut TextCtx<'_>,
    ) -> WidgetOutput {
        let mut primitives = Vec::with_capacity(10);
        let mut payloads = Vec::with_capacity(4);
        emit_shell_icon_primitives(
            self.icon,
            rect,
            self.color,
            self.background,
            self.z,
            &mut primitives,
            &mut payloads,
        );
        WidgetOutput {
            primitives,
            payloads,
            ..Default::default()
        }
    }
}

/// 可点击的矢量图标按钮描述符（与 Showcase `widgets::icon_button` 像素与跨度契约完全一致）。
#[derive(Clone, Debug, PartialEq)]
pub struct IconButtonDesc {
    /// 边界矩形（声明式模式下由布局引擎填充）。
    pub rect: Rect,
    /// 图标类型。
    pub icon: ShellIcon,
    /// 无障碍标签。
    pub label: String,
    /// 是否处于激活/选中状态。
    pub selected: bool,
    /// 按钮宽高（声明式固有尺寸）。
    pub size: f32,
    /// 圆角半径。
    pub radius: f32,
    /// 遮罩背景色令牌。
    pub background: Token,
    /// 绘制深度。
    pub z: u16,
}

impl IconButtonDesc {
    /// 创建带图标与无障碍标签的图标按钮。
    #[must_use]
    pub fn new(icon: ShellIcon, label: impl Into<String>) -> Self {
        Self {
            rect: Rect::ZERO,
            icon,
            label: label.into(),
            selected: false,
            size: 32.0,
            radius: 4.0,
            background: Token::CARD_BG,
            z: 702,
        }
    }

    /// 设置显式矩形。
    #[must_use]
    pub const fn with_rect(mut self, rect: Rect) -> Self {
        self.rect = rect;
        self
    }

    /// 设置激活选中状态。
    #[must_use]
    pub const fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// 设置固有方形边长。
    #[must_use]
    pub const fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// 设置圆角半径。
    #[must_use]
    pub const fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }
}

/// 发射图标按钮（底色胶囊 + 矢量图标 + 焦点环，图元数量在所有状态间恒定）。
#[must_use]
pub fn emit_icon_button(node: u64, desc: &IconButtonDesc, control: ControlState) -> WidgetOutput {
    let mut primitives = Vec::with_capacity(12);
    let mut payloads = Vec::with_capacity(4);
    let active_selected = desc.selected || control.selected;
    let fill = if control.disabled {
        Token::NONE
    } else {
        match control.phase {
            PointerPhase::Hovered => Token::CONTROL_HOVER,
            PointerPhase::Pressed => Token::NAV_SELECTED,
            PointerPhase::Idle => {
                if active_selected {
                    Token::NAV_SELECTED
                } else {
                    Token::NONE
                }
            }
        }
    };
    primitives.push(surface(desc.rect, desc.radius, fill, desc.z));
    let fg = if control.disabled {
        Token::TEXT_DISABLED
    } else if active_selected {
        Token::PRIMARY
    } else {
        Token::TEXT_PRIMARY
    };
    emit_shell_icon_primitives(
        desc.icon,
        desc.rect,
        fg,
        desc.background,
        desc.z + 1,
        &mut primitives,
        &mut payloads,
    );
    primitives.push(focus_ring(
        desc.rect.inflate(1.0),
        desc.radius + 1.0,
        Token::FOCUS_RING,
        2.0,
        desc.z + 2,
        control.focused,
    ));

    let mut a11y = A11yNode::new(Role::Button, desc.label.clone(), desc.rect).clickable();
    a11y.selected = active_selected;
    a11y.disabled = control.disabled;

    WidgetOutput {
        primitives,
        payloads,
        hit: (!control.disabled).then(|| {
            HitRegion::new(node, BUTTON_LAYER, u32::from(desc.z), desc.rect)
                .with_cursor(CursorKind::Pointer)
        }),
        a11y: Some(a11y),
        focusable: !control.disabled,
        ..Default::default()
    }
}

impl UiWidget for IconButtonDesc {
    type State = ();

    fn intrinsic_size(&self, _text_ctx: &mut TextCtx<'_>) -> Vec2 {
        let s = self.size.max(self.rect.width()).max(26.0);
        Vec2::new(s, s)
    }

    fn reduce(&self, _state: &mut Self::State, _rect: Rect, event: &WidgetInputEvent) -> bool {
        // 吞掉按压事件以防止在标题栏内使用时误触发窗口拖拽。
        matches!(event, WidgetInputEvent::PointerDown { .. })
    }

    fn emit_laid_out(
        &self,
        node: u64,
        rect: Rect,
        control: ControlState,
        _state: &Self::State,
        _text_ctx: &mut TextCtx<'_>,
    ) -> WidgetOutput {
        let mut desc = self.clone();
        desc.rect = rect;
        emit_icon_button(node, &desc, control)
    }
}

/// 顶部栏品牌徽标控件（Showcase 左上角带微光阴影的圆角品牌色方块与中心字母）。
#[derive(Clone, Debug, PartialEq)]
pub struct AppBrandBadgeDesc {
    /// 边界矩形。
    pub rect: Rect,
    /// 中心单字母或简短符号（如 `"U"` 或 `"C"`）。
    pub symbol: String,
    /// 边长尺寸。
    pub size: f32,
    /// 圆角半径。
    pub radius: f32,
    /// 绘制深度。
    pub z: u16,
}

impl AppBrandBadgeDesc {
    /// 创建带 `symbol` 的品牌徽标。
    #[must_use]
    pub fn new(symbol: impl Into<String>) -> Self {
        Self {
            rect: Rect::ZERO,
            symbol: symbol.into(),
            size: 26.0,
            radius: 7.0,
            z: 702,
        }
    }

    /// 设置显式尺寸。
    #[must_use]
    pub const fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// 设置圆角半径。
    #[must_use]
    pub const fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }
}

/// 发射顶部栏品牌徽标。
#[must_use]
pub fn emit_brand_badge(desc: &AppBrandBadgeDesc, symbol_glyphs: &[GlyphQuad]) -> WidgetOutput {
    let mut primitives = Vec::with_capacity(2 + symbol_glyphs.len());
    let mut payloads = Vec::with_capacity(symbol_glyphs.len());
    primitives.push(outlined(
        desc.rect,
        desc.radius,
        Token::PRIMARY,
        Token::NONE,
        0.0,
        4.0,
        desc.z,
    ));
    glyphs(
        symbol_glyphs,
        Token::ON_PRIMARY,
        desc.z + 1,
        &mut primitives,
        &mut payloads,
    );
    WidgetOutput {
        primitives,
        payloads,
        ..Default::default()
    }
}

impl UiWidget for AppBrandBadgeDesc {
    type State = ();

    fn intrinsic_size(&self, _text_ctx: &mut TextCtx<'_>) -> Vec2 {
        let s = self.size.max(20.0);
        Vec2::new(s, s)
    }

    fn emit_laid_out(
        &self,
        _node: u64,
        rect: Rect,
        _control: ControlState,
        _state: &Self::State,
        text_ctx: &mut TextCtx<'_>,
    ) -> WidgetOutput {
        let mut desc = self.clone();
        desc.rect = rect;
        let quads = text_ctx.shape_line(
            &desc.symbol,
            rect,
            (rect.height() * 0.54).clamp(11.0, 16.0),
            700,
            AlignX::Center,
            AlignY::Middle,
        );
        emit_brand_badge(&desc, &quads)
    }
}

/// 展厅特性/能力卡片描述符（下沉自 Showcase `pages/home.rs::capability_grid`）。
///
/// 包含：
/// - 12px 圆角与 4px 阴影的卡片表面（悬停时高亮为 `Token::CONTROL_HOVER`）；
/// - 左上角 `36x36` 柔和语义色圆角图标底座 + 居中 [`ShellIcon`]；
/// - 标题与副标题；
/// - 右侧可选徽标或 `→` 跳转箭头。
#[derive(Clone, Debug, PartialEq)]
pub struct FeatureCardDesc {
    /// 卡片边界矩形。
    pub rect: Rect,
    /// 标题。
    pub title: String,
    /// 副标题描述。
    pub subtitle: String,
    /// 左侧矢量图标。
    pub icon: ShellIcon,
    /// 图标前景强调色令牌。
    pub accent_fg: Token,
    /// 图标底座底色令牌。
    pub accent_bg: Token,
    /// 是否处于激活选中状态。
    pub selected: bool,
    /// 卡片高度（由布局层写入，声明式挂载时作为固有高度）。
    pub height: f32,
    /// 卡片圆角半径。
    pub radius: f32,
    /// 绘制深度。
    pub z: u16,
}

impl FeatureCardDesc {
    /// 创建特性卡片描述符（默认主强调色图标底座）。
    #[must_use]
    pub fn new(title: impl Into<String>, subtitle: impl Into<String>, icon: ShellIcon) -> Self {
        Self {
            rect: Rect::ZERO,
            title: title.into(),
            subtitle: subtitle.into(),
            icon,
            accent_fg: Token::PRIMARY,
            accent_bg: Token::PRIMARY_SOFT,
            selected: false,
            height: 84.0,
            radius: 12.0,
            z: 610,
        }
    }

    /// 设置显式矩形。
    #[must_use]
    pub const fn with_rect(mut self, rect: Rect) -> Self {
        self.rect = rect;
        self
    }

    /// 设置卡片高度。
    #[must_use]
    pub const fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// 设置卡片圆角半径。
    #[must_use]
    pub const fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// 显式指定图标前景与底座色令牌。
    #[must_use]
    pub const fn accent(mut self, foreground: Token, background: Token) -> Self {
        self.accent_fg = foreground;
        self.accent_bg = background;
        self
    }

    /// 按语义色系快捷设置图标底座（底座取浅色填充，图标取饱和文本色）。
    #[must_use]
    pub fn tone(mut self, tone: BadgeVariant) -> Self {
        self.accent_fg = tone.text();
        self.accent_bg = tone.fill();
        self
    }

    /// 设置选中高亮态。
    #[must_use]
    pub const fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// 左上角 `36x36` 图标底座矩形。
    #[must_use]
    pub fn icon_box_rect(&self) -> Rect {
        Rect::new(
            self.rect.origin.x + 14.0,
            self.rect.origin.y + 14.0,
            36.0,
            36.0,
        )
    }

    /// 标题文本矩形（右侧留出 28px 箭头净空）。
    #[must_use]
    pub fn title_rect(&self) -> Rect {
        Rect::new(
            self.rect.origin.x + 60.0,
            self.rect.origin.y + 15.0,
            (self.rect.size.x - 104.0).max(0.0),
            20.0,
        )
    }

    /// 副标题文本矩形（可排版在卡片剩余高度内，右侧同样留出箭头净空）。
    #[must_use]
    pub fn subtitle_rect(&self) -> Rect {
        Rect::new(
            self.rect.origin.x + 60.0,
            self.rect.origin.y + 38.0,
            (self.rect.size.x - 104.0).max(0.0),
            (self.rect.size.y - 52.0).max(16.0),
        )
    }

    /// 右下角跳转箭头矩形。
    #[must_use]
    pub fn arrow_rect(&self) -> Rect {
        Rect::new(
            self.rect.max().x - 32.0,
            self.rect.max().y - 32.0,
            20.0,
            20.0,
        )
    }
}

/// 发射特性卡片。
#[must_use]
pub fn emit_feature_card(
    node: u64,
    desc: &FeatureCardDesc,
    control: ControlState,
    title_glyphs: &[GlyphQuad],
    subtitle_glyphs: &[GlyphQuad],
) -> WidgetOutput {
    let hovered = matches!(control.phase, PointerPhase::Hovered | PointerPhase::Pressed);
    let selected = desc.selected || control.selected;
    let fill = if hovered {
        Token::CONTROL_HOVER
    } else if selected {
        Token::PRIMARY_SOFT
    } else {
        Token::CARD_BG
    };
    let border = if selected {
        Token::PRIMARY
    } else {
        Token::CARD_BORDER
    };

    let mut primitives = Vec::with_capacity(14 + title_glyphs.len() + subtitle_glyphs.len());
    let mut payloads = Vec::with_capacity(6 + title_glyphs.len() + subtitle_glyphs.len());

    // 卡片主体表面
    primitives.push(outlined(
        desc.rect,
        desc.radius,
        fill,
        border,
        if selected { 1.5 } else { 1.0 },
        4.0,
        desc.z,
    ));

    // 左上角 36x36 圆角语义色图标底座
    let icon_box = desc.icon_box_rect();
    primitives.push(surface(icon_box, 9.0, desc.accent_bg, desc.z + 1));
    emit_shell_icon_primitives(
        desc.icon,
        icon_box,
        desc.accent_fg,
        desc.accent_bg,
        desc.z + 2,
        &mut primitives,
        &mut payloads,
    );

    // 标题与副标题字形
    glyphs(
        title_glyphs,
        Token::TEXT_PRIMARY,
        desc.z + 2,
        &mut primitives,
        &mut payloads,
    );
    glyphs(
        subtitle_glyphs,
        Token::TEXT_SECONDARY,
        desc.z + 2,
        &mut primitives,
        &mut payloads,
    );

    // 右下角导航箭头
    let arrow_box = desc.arrow_rect();
    emit_shell_icon_primitives(
        ShellIcon::ArrowRight,
        arrow_box,
        Token::PRIMARY,
        fill,
        desc.z + 2,
        &mut primitives,
        &mut payloads,
    );

    // 焦点环
    primitives.push(focus_ring(
        desc.rect,
        desc.radius,
        Token::FOCUS_RING,
        2.0,
        desc.z + 3,
        control.focused,
    ));

    let mut a11y = A11yNode::new(
        Role::Link,
        format!("{} — {}", desc.title, desc.subtitle),
        desc.rect,
    )
    .clickable();
    a11y.selected = selected;

    WidgetOutput {
        primitives,
        payloads,
        hit: (!control.disabled).then(|| {
            HitRegion::new(node, CONTROL_LAYER, u32::from(desc.z), desc.rect)
                .with_cursor(CursorKind::Pointer)
        }),
        a11y: Some(a11y),
        focusable: !control.disabled,
        ..Default::default()
    }
}

impl UiWidget for FeatureCardDesc {
    type State = ();

    fn intrinsic_size(&self, _text_ctx: &mut TextCtx<'_>) -> Vec2 {
        Vec2::new(self.rect.width().max(240.0), self.rect.height().max(84.0))
    }

    fn reduce(&self, _state: &mut Self::State, _rect: Rect, event: &WidgetInputEvent) -> bool {
        matches!(event, WidgetInputEvent::PointerDown { .. })
    }

    fn emit_laid_out(
        &self,
        node: u64,
        rect: Rect,
        control: ControlState,
        _state: &Self::State,
        text_ctx: &mut TextCtx<'_>,
    ) -> WidgetOutput {
        let mut desc = self.clone();
        desc.rect = rect;
        let title_rect = desc.title_rect();
        let subtitle_rect = desc.subtitle_rect();
        // 单行排版不换行也不裁切，超出矩形宽度的文案会直接压到右下角箭头上；
        // 这里先按可用宽度做省略号截断，保证任何语言的文案都不会溢出版面。
        let title = ellipsize(text_ctx, &desc.title, 14.0, 600, title_rect.width());
        let subtitle = ellipsize(text_ctx, &desc.subtitle, 11.5, 400, subtitle_rect.width());
        let title_glyphs =
            text_ctx.shape_line(&title, title_rect, 14.0, 600, AlignX::Left, AlignY::Middle);
        let subtitle_glyphs = text_ctx.shape_line(
            &subtitle,
            subtitle_rect,
            11.5,
            400,
            AlignX::Left,
            AlignY::Middle,
        );
        emit_feature_card(node, &desc, control, &title_glyphs, &subtitle_glyphs)
    }
}

/// 把单行文案截断到 `max_width` 以内，超出时以省略号收尾。
///
/// [`TextCtx::shape_line`] 只负责按矩形原点排版，不做换行与裁剪；控件需要这层
/// 宽度约束才能保证长文案不会覆盖同一行右侧的装饰图元。
fn ellipsize(
    text_ctx: &mut TextCtx<'_>,
    text: &str,
    size: f32,
    weight: u16,
    max_width: f32,
) -> String {
    if max_width <= 0.0 || text.is_empty() {
        return String::new();
    }
    if text_ctx.measure_line(text, size, weight).x <= max_width {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut low = 0usize;
    let mut high = chars.len();
    while low < high {
        let mid = (low + high).div_ceil(2);
        let mut candidate: String = chars[..mid].iter().collect();
        candidate.push('…');
        if text_ctx.measure_line(&candidate, size, weight).x <= max_width {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    let mut out: String = chars[..low].iter().collect();
    out.push('…');
    out
}

/// 首屏渐变光斑与贝塞尔丝带装饰背景控件（下沉自 Showcase `pages/home.rs::hero`）。
///
/// 挂载为绝对定位背景层时，可在上方自由组合声明式标题、胶囊徽标与 `OnHero` 按钮。
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct HeroBackdropDesc {
    /// 圆角半径。
    pub radius: f32,
    /// 绘制深度。
    pub z: u16,
}

impl Default for HeroBackdropDesc {
    fn default() -> Self {
        Self::new(16.0)
    }
}

impl HeroBackdropDesc {
    /// 创建首屏横幅装饰背景描述符。
    #[must_use]
    pub const fn new(radius: f32) -> Self {
        Self { radius, z: 120 }
    }
}

/// 在 `rect` 内发射 Showcase 首屏渐变光斑与 4 条装饰贝塞尔丝带。
#[must_use]
pub fn emit_hero_backdrop(rect: Rect, desc: &HeroBackdropDesc) -> WidgetOutput {
    let mut primitives = Vec::with_capacity(8);
    let mut payloads = Vec::with_capacity(4);
    let z = desc.z;

    // 1. 品牌渐变主底色表面
    primitives.push(outlined(
        rect,
        desc.radius,
        Token::HERO_START,
        Token::NONE,
        0.0,
        18.0,
        z,
    ));

    // 2. 右侧柔和大光斑（控制在 rect 内部或柔和贴边）
    let blob1_w = (rect.size.x * 0.46).max(80.0);
    let blob1_h = (rect.size.y * 0.88).max(40.0);
    let blob1 = Rect::new(
        rect.max().x - blob1_w - 6.0,
        rect.origin.y + 6.0,
        blob1_w,
        blob1_h,
    );
    primitives.push(surface(blob1, blob1_h * 0.48, Token::HERO_END, z + 1));

    let blob2_w = (rect.size.x * 0.24).max(48.0);
    let blob2_h = (rect.size.y * 0.44).max(24.0);
    let blob2 = Rect::new(
        rect.max().x - blob2_w - 18.0,
        rect.max().y - blob2_h - 6.0,
        blob2_w,
        blob2_h,
    );
    primitives.push(surface(blob2, blob2_h * 0.5, Token::SECONDARY, z + 2));

    // 3. 右下角 4 条解析贝塞尔装饰丝带
    for index in 0..4 {
        let f = index as f32;
        let p0 = [
            rect.origin.x + rect.size.x * (0.58 + f * 0.03),
            rect.max().y - 4.0,
        ];
        let p1 = [
            rect.origin.x + rect.size.x * 0.82,
            rect.origin.y + rect.size.y * 0.42 + f * 10.0,
        ];
        let p2 = [
            rect.max().x - 8.0,
            rect.origin.y + rect.size.y * 0.78 - f * 9.0,
        ];
        let min_x = p0[0].min(p1[0]).min(p2[0]) - 3.0;
        let min_y = p0[1].min(p1[1]).min(p2[1]) - 3.0;
        let max_x = p0[0].max(p1[0]).max(p2[0]) + 3.0;
        let max_y = p0[1].max(p1[1]).max(p2[1]) + 3.0;
        let bounds = Rect::new(
            min_x,
            min_y,
            (max_x - min_x).max(1.0),
            (max_y - min_y).max(1.0),
        );
        let payload_idx = payloads.len() as u32;
        payloads.push(GpuPayload::curve(
            [p0[0] - bounds.origin.x, p0[1] - bounds.origin.y],
            [p1[0] - bounds.origin.x, p1[1] - bounds.origin.y],
            [p2[0] - bounds.origin.x, p2[1] - bounds.origin.y],
            1.75,
        ));
        let mut prim = instance(
            bounds,
            [0.0; 4],
            Token::ON_HERO,
            Token::NONE,
            0.0,
            0.0,
            PrimType::Curve,
            SubElement::Content,
            z + 3,
        );
        prim.extra_payload_idx = payload_idx;
        primitives.push(prim);
    }

    WidgetOutput {
        primitives,
        payloads,
        ..Default::default()
    }
}

impl UiWidget for HeroBackdropDesc {
    type State = ();

    fn intrinsic_size(&self, _text_ctx: &mut TextCtx<'_>) -> Vec2 {
        Vec2::new(1.0, 1.0)
    }

    fn emit_laid_out(
        &self,
        _node: u64,
        rect: Rect,
        _control: ControlState,
        _state: &Self::State,
        _text_ctx: &mut TextCtx<'_>,
    ) -> WidgetOutput {
        emit_hero_backdrop(rect, self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_button_keeps_constant_primitive_count_across_states() {
        let desc = IconButtonDesc::new(ShellIcon::Menu, "Toggle navigation")
            .with_rect(Rect::new(0.0, 0.0, 32.0, 32.0));
        let idle = emit_icon_button(1, &desc, ControlState::default());
        let hovered = emit_icon_button(
            1,
            &desc,
            ControlState {
                phase: PointerPhase::Hovered,
                ..ControlState::default()
            },
        );
        let focused = emit_icon_button(
            1,
            &desc,
            ControlState {
                focused: true,
                ..ControlState::default()
            },
        );
        assert_eq!(idle.primitives.len(), hovered.primitives.len());
        assert_eq!(idle.primitives.len(), focused.primitives.len());
    }

    #[test]
    fn file_navigation_shell_icons_emit_non_empty_constant_primitives() {
        let icons = [
            ShellIcon::ArrowLeft,
            ShellIcon::ChevronLeft,
            ShellIcon::ChevronsLeft,
            ShellIcon::Refresh,
            ShellIcon::FolderOpen,
            ShellIcon::Drive,
            ShellIcon::Computer,
            ShellIcon::Desktop,
            ShellIcon::Download,
            ShellIcon::Documents,
            ShellIcon::Pictures,
            ShellIcon::Music,
            ShellIcon::Videos,
            ShellIcon::Pin,
            ShellIcon::Home,
            ShellIcon::MoreHorizontal,
            ShellIcon::Sort,
            ShellIcon::Filter,
        ];
        let small = Rect::new(0.0, 0.0, 16.0, 16.0);
        let large = Rect::new(10.0, 12.0, 24.0, 24.0);
        for icon in icons {
            let mut prims_small = Vec::new();
            let mut payloads_small = Vec::new();
            emit_shell_icon_primitives(
                icon,
                small,
                Token::TEXT_PRIMARY,
                Token::SURFACE_RAISED,
                620,
                &mut prims_small,
                &mut payloads_small,
            );
            let mut prims_large = Vec::new();
            let mut payloads_large = Vec::new();
            emit_shell_icon_primitives(
                icon,
                large,
                Token::TEXT_SECONDARY,
                Token::SURFACE,
                620,
                &mut prims_large,
                &mut payloads_large,
            );
            assert!(
                !prims_small.is_empty(),
                "ShellIcon::{icon:?} must emit at least one primitive"
            );
            assert_eq!(
                prims_small.len(),
                prims_large.len(),
                "ShellIcon::{icon:?} must keep constant primitive count across sizes"
            );
            assert_eq!(
                payloads_small.len(),
                payloads_large.len(),
                "ShellIcon::{icon:?} must keep constant payload count across sizes"
            );
        }
    }

    #[test]
    fn widget_icon_external_texture_preserves_color_and_disabled_opacity() {
        let rect = Rect::new(8.0, 8.0, 16.0, 16.0);

        let mut none_prims = Vec::new();
        let mut none_payloads = Vec::new();
        emit_widget_icon_primitives(
            WidgetIcon::None,
            rect,
            Token::ON_SURFACE,
            Token::SURFACE,
            false,
            600,
            &mut none_prims,
            &mut none_payloads,
        );
        assert!(none_prims.is_empty());
        assert!(none_payloads.is_empty());

        let mut vec_prims = Vec::new();
        let mut vec_payloads = Vec::new();
        emit_widget_icon_primitives(
            WidgetIcon::Vector(ShellIcon::Folder),
            rect,
            Token::ON_SURFACE,
            Token::SURFACE,
            false,
            600,
            &mut vec_prims,
            &mut vec_payloads,
        );
        assert!(!vec_prims.is_empty());

        let mut enabled_prims = Vec::new();
        let mut enabled_payloads = Vec::new();
        emit_widget_icon_primitives(
            WidgetIcon::ExternalTexture(77),
            rect,
            Token::ON_SURFACE,
            Token::SURFACE,
            false,
            600,
            &mut enabled_prims,
            &mut enabled_payloads,
        );
        assert_eq!(enabled_prims.len(), 1);
        assert_eq!(enabled_payloads.len(), 1);
        let img = enabled_prims[0];
        assert_eq!(img.prim_type(), PrimType::Image);
        assert_eq!(img.fill_token_or_uv, u32::from(Token::NONE.raw()));
        assert_eq!(img.border_token_or_tex, 77);
        assert_eq!(img.extra_payload_idx, 0);
        assert!((img.opacity() - 1.0).abs() < 0.01);
        assert_eq!(enabled_payloads[0].p0, [0.0, 0.0]);
        assert_eq!(enabled_payloads[0].p1, [1.0, 1.0]);

        let mut disabled_prims = Vec::new();
        let mut disabled_payloads = Vec::new();
        emit_widget_icon_primitives(
            WidgetIcon::ExternalTexture(77),
            rect,
            Token::TEXT_DISABLED,
            Token::SURFACE,
            true,
            600,
            &mut disabled_prims,
            &mut disabled_payloads,
        );
        assert_eq!(disabled_prims.len(), 1);
        assert_eq!(disabled_payloads.len(), 1);
        let disabled_img = disabled_prims[0];
        assert_eq!(disabled_img.prim_type(), PrimType::Image);
        assert_eq!(disabled_img.fill_token_or_uv, u32::from(Token::NONE.raw()));
        assert_eq!(disabled_img.border_token_or_tex, 77);
        assert!((disabled_img.opacity() - crate::WINUI_DISABLED_OPACITY).abs() < 0.02);
    }

    #[test]
    fn win11_shell_action_and_view_icons_emit_non_empty_constant_geometry() {
        let icons = [
            ShellIcon::Cut,
            ShellIcon::Copy,
            ShellIcon::Paste,
            ShellIcon::Rename,
            ShellIcon::Share,
            ShellIcon::Delete,
            ShellIcon::AddCircle,
            ShellIcon::PreviewPane,
            ShellIcon::DetailsView,
            ShellIcon::LargeIconsView,
            ShellIcon::ViewOptions,
            ShellIcon::Pin,
        ];
        let small = Rect::new(0.0, 0.0, 16.0, 16.0);
        let large = Rect::new(10.0, 6.0, 24.0, 24.0);
        for icon in icons {
            let mut prims_small = Vec::new();
            let mut payloads_small = Vec::new();
            emit_shell_icon_primitives(
                icon,
                small,
                Token::TEXT_PRIMARY,
                Token::SURFACE_RAISED,
                620,
                &mut prims_small,
                &mut payloads_small,
            );
            let mut prims_large = Vec::new();
            let mut payloads_large = Vec::new();
            emit_shell_icon_primitives(
                icon,
                large,
                Token::TEXT_SECONDARY,
                Token::SURFACE,
                620,
                &mut prims_large,
                &mut payloads_large,
            );
            assert!(
                !prims_small.is_empty(),
                "ShellIcon::{icon:?} must emit non-empty geometry"
            );
            assert_eq!(
                prims_small.len(),
                prims_large.len(),
                "ShellIcon::{icon:?} must keep constant primitive count across sizes"
            );
            assert_eq!(
                payloads_small.len(),
                payloads_large.len(),
                "ShellIcon::{icon:?} must keep constant payload count across sizes"
            );
        }
    }

    #[test]
    fn sparkles_sun_palette_emit_non_empty_constant_geometry() {
        let cases = [
            (ShellIcon::Sparkles, 7usize, 6usize),
            (ShellIcon::Sun, 9usize, 8usize),
            (ShellIcon::Palette, 6usize, 0usize),
        ];
        let small = Rect::new(0.0, 0.0, 16.0, 16.0);
        let large = Rect::new(12.0, 8.0, 24.0, 24.0);
        for (icon, expected_prims, expected_payloads) in cases {
            let mut prims_small = Vec::new();
            let mut payloads_small = Vec::new();
            emit_shell_icon_primitives(
                icon,
                small,
                Token::TEXT_PRIMARY,
                Token::SURFACE_RAISED,
                620,
                &mut prims_small,
                &mut payloads_small,
            );
            let mut prims_large = Vec::new();
            let mut payloads_large = Vec::new();
            emit_shell_icon_primitives(
                icon,
                large,
                Token::TEXT_SECONDARY,
                Token::SURFACE,
                620,
                &mut prims_large,
                &mut payloads_large,
            );
            assert!(
                !prims_small.is_empty(),
                "ShellIcon::{icon:?} must emit at least one primitive"
            );
            assert_eq!(
                prims_small.len(),
                expected_prims,
                "ShellIcon::{icon:?} unexpected primitive count"
            );
            assert_eq!(
                payloads_small.len(),
                expected_payloads,
                "ShellIcon::{icon:?} unexpected payload count"
            );
            assert_eq!(
                prims_small.len(),
                prims_large.len(),
                "ShellIcon::{icon:?} must keep constant primitive count across sizes"
            );
            assert_eq!(
                payloads_small.len(),
                payloads_large.len(),
                "ShellIcon::{icon:?} must keep constant payload count across sizes"
            );
        }
    }

    #[test]
    fn sparkles_sun_palette_keep_constant_primitives_and_tokens_across_24_states() {
        let icons = [ShellIcon::Sparkles, ShellIcon::Sun, ShellIcon::Palette];
        let rect = Rect::new(0.0, 0.0, 32.0, 32.0);
        let disabled_raw = u32::from(Token::TEXT_DISABLED.raw());
        let primary_raw = u32::from(Token::TEXT_PRIMARY.raw());
        let hover_raw = u32::from(Token::CONTROL_HOVER.raw());
        let none_raw = u32::from(Token::NONE.raw());

        for icon in icons {
            let desc = IconButtonDesc::new(icon, "Theme action").with_rect(rect);
            let mut prim_counts = Vec::with_capacity(24);
            let mut payload_counts = Vec::with_capacity(24);

            for phase in [
                PointerPhase::Idle,
                PointerPhase::Hovered,
                PointerPhase::Pressed,
            ] {
                for focused in [false, true] {
                    for disabled in [false, true] {
                        for selected in [false, true] {
                            let control = ControlState {
                                phase,
                                focused,
                                disabled,
                                selected,
                            };
                            let out = emit_icon_button(1, &desc, control);
                            prim_counts.push(out.primitives.len());
                            payload_counts.push(out.payloads.len());
                        }
                    }
                }
            }

            assert_eq!(prim_counts.len(), 24);
            assert!(
                prim_counts.windows(2).all(|w| w[0] == w[1]),
                "ShellIcon::{icon:?} primitive count drifted across 24 states: {prim_counts:?}"
            );
            assert!(
                payload_counts.windows(2).all(|w| w[0] == w[1]),
                "ShellIcon::{icon:?} payload count drifted across 24 states: {payload_counts:?}"
            );

            let idle = emit_icon_button(1, &desc, ControlState::default());
            let hovered = emit_icon_button(
                1,
                &desc,
                ControlState {
                    phase: PointerPhase::Hovered,
                    ..ControlState::default()
                },
            );
            let disabled = emit_icon_button(
                1,
                &desc,
                ControlState {
                    phase: PointerPhase::Hovered,
                    disabled: true,
                    ..ControlState::default()
                },
            );

            // 悬停态底色胶囊切换为 CONTROL_HOVER，禁用态抑制底色为 NONE。
            assert_eq!(idle.primitives[0].fill_token_or_uv, none_raw);
            assert_eq!(hovered.primitives[0].fill_token_or_uv, hover_raw);
            assert_eq!(disabled.primitives[0].fill_token_or_uv, none_raw);
            assert!(disabled.hit.is_none());
            assert!(!disabled.focusable);

            // 图标内部所有图元在默认态使用 TEXT_PRIMARY，在禁用态切换为 TEXT_DISABLED。
            let idle_icon_slice = &idle.primitives[1..idle.primitives.len() - 1];
            let disabled_icon_slice = &disabled.primitives[1..disabled.primitives.len() - 1];
            assert!(!idle_icon_slice.is_empty());
            assert!(
                idle_icon_slice.iter().all(|p| {
                    p.fill_token_or_uv == primary_raw || p.border_token_or_tex == primary_raw
                }),
                "ShellIcon::{icon:?} idle primitives must use TEXT_PRIMARY"
            );
            assert!(
                disabled_icon_slice.iter().all(|p| {
                    p.fill_token_or_uv == disabled_raw || p.border_token_or_tex == disabled_raw
                }),
                "ShellIcon::{icon:?} disabled primitives must use TEXT_DISABLED"
            );
        }
    }

    #[test]
    fn shell_icon_vector_primitives_are_all_promoted_to_content_subelement() {
        let icons = [
            ShellIcon::Dot,
            ShellIcon::Menu,
            ShellIcon::Search,
            ShellIcon::Settings,
            ShellIcon::Refresh,
            ShellIcon::FolderOpen,
            ShellIcon::Drive,
            ShellIcon::Pin,
            ShellIcon::Check,
            ShellIcon::ChevronRight,
        ];
        let rect = Rect::new(0.0, 0.0, 16.0, 16.0);
        for icon in icons {
            let mut primitives = Vec::new();
            let mut payloads = Vec::new();
            emit_shell_icon_primitives(
                icon,
                rect,
                Token::TEXT_PRIMARY,
                Token::OVERLAY_BG,
                500,
                &mut primitives,
                &mut payloads,
            );
            assert!(
                !primitives.is_empty(),
                "ShellIcon::{icon:?} emitted no primitives"
            );
            for prim in &primitives {
                let sub = (prim.prim_type_and_flags >> 16) & 0x7;
                assert_eq!(
                    sub,
                    u32::from(SubElement::Content as u8),
                    "ShellIcon::{icon:?} must emit only SubElement::Content primitives"
                );
            }
        }
    }

    #[test]
    fn refresh_icon_uses_open_arc_curves_instead_of_closed_ring() {
        let mut primitives = Vec::new();
        let mut payloads = Vec::new();
        emit_shell_icon_primitives(
            ShellIcon::Refresh,
            Rect::new(0.0, 0.0, 16.0, 16.0),
            Token::TEXT_PRIMARY,
            Token::SURFACE,
            500,
            &mut primitives,
            &mut payloads,
        );
        assert_eq!(
            primitives.len(),
            6,
            "4 open-arc curves + 2 arrowhead strokes"
        );
        assert!(
            primitives.iter().all(|p| p.prim_type() == PrimType::Curve),
            "Refresh icon must use open curve strokes without a closed RoundedRect ring"
        );
        assert_eq!(payloads.len(), 6);
    }

    #[test]
    fn runtime_widgets_contain_no_segoe_fluent_icons_hardcoding() {
        let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let entries = std::fs::read_dir(&src_dir).expect("read unbound-widgets/src");
        let mut offenders = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            let content = std::fs::read_to_string(&path).expect("read widget source");
            for (idx, line) in content.lines().enumerate() {
                let trimmed = line.trim();
                if trimmed.starts_with("//") {
                    continue;
                }
                if trimmed.contains("Some(\"Segoe Fluent Icons\")") {
                    offenders.push(format!("{}:{}", path.display(), idx + 1));
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "runtime widgets must not hardcode Segoe Fluent Icons: {offenders:?}"
        );
    }

    #[test]
    fn settings_gear_emits_eight_teeth_and_inner_hub() {
        let mut primitives = Vec::new();
        let mut payloads = Vec::new();
        emit_shell_icon_primitives(
            ShellIcon::Settings,
            Rect::new(0.0, 0.0, 16.0, 16.0),
            Token::TEXT_PRIMARY,
            Token::SURFACE,
            500,
            &mut primitives,
            &mut payloads,
        );
        // 2 个圆环（外环 + 中心轴孔）+ 8 条方向短齿曲线。
        assert_eq!(primitives.len(), 10);
        assert_eq!(payloads.len(), 8);
        let curve_count = primitives
            .iter()
            .filter(|p| p.prim_type() == PrimType::Curve)
            .count();
        assert_eq!(curve_count, 8);
    }

    #[test]
    fn fluent_fallback_shell_icons_emit_constant_non_empty_geometry() {
        let icons = [
            ShellIcon::Save,
            ShellIcon::Calendar,
            ShellIcon::Bold,
            ShellIcon::Star,
            ShellIcon::StarFilled,
            ShellIcon::AllApps,
            ShellIcon::EyeOff,
            ShellIcon::Lock,
            ShellIcon::Unlock,
            ShellIcon::History,
            ShellIcon::Group,
            ShellIcon::Ungroup,
            ShellIcon::RotateCw,
            ShellIcon::DragHandle,
            ShellIcon::ResetView,
            ShellIcon::PanelLeft,
            ShellIcon::FolderAdd,
            ShellIcon::Layers,
        ];
        let small = Rect::new(0.0, 0.0, 16.0, 16.0);
        let large = Rect::new(4.0, 4.0, 32.0, 32.0);
        for icon in icons {
            let mut p1 = Vec::new();
            let mut pl1 = Vec::new();
            emit_shell_icon_primitives(
                icon,
                small,
                Token::TEXT_PRIMARY,
                Token::SURFACE,
                600,
                &mut p1,
                &mut pl1,
            );
            let mut p2 = Vec::new();
            let mut pl2 = Vec::new();
            emit_shell_icon_primitives(
                icon,
                large,
                Token::TEXT_DISABLED,
                Token::SURFACE,
                600,
                &mut p2,
                &mut pl2,
            );
            assert!(!p1.is_empty(), "ShellIcon::{icon:?} must emit primitives");
            assert_eq!(
                p1.len(),
                p2.len(),
                "ShellIcon::{icon:?} primitive count must stay constant across states"
            );
            assert_eq!(pl1.len(), pl2.len());
        }
    }
}
