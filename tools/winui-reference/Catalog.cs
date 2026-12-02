using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml.Documents;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using System.Runtime.InteropServices.WindowsRuntime;
using Microsoft.UI.Xaml.Data;
using Microsoft.UI.Xaml.Markup;
using Windows.UI;
// SettingsCard / SettingsExpander 与 WCT 8.x 社区控件的参考真源来自 Community Toolkit，而不是手写模板。
using CommunityToolkit.WinUI.Controls;
// TableView 与 DataGrid 的真机参考载体来自原生 WinUI 3 开源数据表包 WinUI.TableView。
using WinUI.TableView;

namespace WinUiReference;

/// <summary>
/// 试点控件清单、后景底板配方与用例指纹计算。
/// 控件内容全部使用确定性文案与固定尺寸，避免系统语言、默认值或窗口宽度影响截图结果。
/// </summary>
internal static class Catalog
{
    /// <summary>
    /// 采集配方版本：槽位按 controlBounds 外扩出血自适应、resize 后再等待、
    /// 截图后校验非背景像素。配方变化时必须同步提升，确保旧缓存全部失效。
    /// </summary>
    public const string CaptureRecipeVersion = "v3-slot-bleed-content-contract";

    /// <summary>
    /// 采集宿主钉死的 WinUI 11 默认 Fluent 强调色（浅色 / 深色）。
    /// 与 unbound-ui 的 win11.rs 原生蓝阶梯一致，用于元数据显式记录基准，便于诊断系统强调色泄漏。
    /// </summary>
    public const string PinnedAccentColor = "#005FB8/#60CDFF";

    /// <summary>
    /// 采集机当前系统强调色签名（Accent / AccentLight1 / AccentDark1 的 RGB 十六进制）。
    /// 宿主虽在 App.xaml 与 CaptureWindow.xaml 覆盖了全部已知强调色资源键，但 WinUI 模板仍在演进，
    /// 未知资源键会把系统个性化强调色泄漏进参考图（历史案例：红色描边、紫色 CheckBox 选中描边）。
    /// 将系统强调色纳入指纹后，切换系统强调色必然使旧缓存失效并触发重采，
    /// 既消除「换色后仍复用旧图」，也让钉死蓝的宿主重新产出稳定的蓝色基准。
    /// </summary>
    private static readonly Lazy<string> SystemAccentValue = new(ComputeSystemAccentSignature);

    /// <summary>读取并缓存当前系统强调色签名，供指纹与元数据共用。</summary>
    public static string SystemAccentSignature() => SystemAccentValue.Value;

    /// <summary>
    /// WinUI 的 NavigationView 内置 Settings 项由 MRT 按系统 UI 语言解析，PreferredUILanguages 管不住，
    /// 中文系统会渲染成「设置」，与本框架固定的英文 "Settings" 对不上。这里隐藏内置项，改用手动 Footer 项钉死英文。
    /// </summary>
    private static void AddEnglishSettingsFooter(NavigationView nav)
    {
        nav.IsSettingsVisible = false;
        nav.FooterMenuItems.Add(new NavigationViewItem
        {
            Content = "Settings",
            Icon = new SymbolIcon(Symbol.Setting),
        });
    }

    /// <summary>
    /// 为 NavigationViewOverflow 与 NavigationViewLeftClosedOverflow 填充完全一致的 10 个主菜单项，
    /// 图标码点与 apps/showcase/src/parity.rs 逐项对齐（Symbol 枚举无精确对应码点时直接使用 FontIcon 钉死），
    /// 并返回默认选中的 Home 项。
    /// </summary>
    private static NavigationViewItem AddOverflowNavigationItems(NavigationView nav)
    {
        var home = new NavigationViewItem
        {
            Content = "Home",
            Icon = new SymbolIcon(Symbol.Home),
        };
        nav.MenuItems.Add(home);
        nav.MenuItems.Add(new NavigationViewItem
        {
            Content = "Library",
            Icon = new SymbolIcon(Symbol.Library),
        });
        nav.MenuItems.Add(new NavigationViewItem
        {
            Content = "Analytics",
            Icon = new SymbolIcon(Symbol.FourBars),
        });
        nav.MenuItems.Add(new NavigationViewItem
        {
            Content = "Reports",
            Icon = new SymbolIcon(Symbol.Document),
        });
        nav.MenuItems.Add(new NavigationViewItem
        {
            Content = "Projects",
            Icon = new SymbolIcon(Symbol.Folder),
        });
        nav.MenuItems.Add(new NavigationViewItem
        {
            Content = "Tasks",
            Icon = new FontIcon { Glyph = "\uE762" },
        });
        nav.MenuItems.Add(new NavigationViewItem
        {
            Content = "Calendar",
            Icon = new SymbolIcon(Symbol.Calendar),
        });
        nav.MenuItems.Add(new NavigationViewItem
        {
            Content = "Messages",
            Icon = new SymbolIcon(Symbol.Mail),
        });
        nav.MenuItems.Add(new NavigationViewItem
        {
            Content = "Contacts",
            Icon = new SymbolIcon(Symbol.Contact),
        });
        nav.MenuItems.Add(new NavigationViewItem
        {
            Content = "Archive",
            Icon = new FontIcon { Glyph = "\uE7B8" },
        });
        return home;
    }

    private static string ComputeSystemAccentSignature()
    {
        try
        {
            var settings = new Windows.UI.ViewManagement.UISettings();
            string Hex(Windows.UI.Color color) => $"{color.R:X2}{color.G:X2}{color.B:X2}";
            return string.Join(",",
                Hex(settings.GetColorValue(Windows.UI.ViewManagement.UIColorType.Accent)),
                Hex(settings.GetColorValue(Windows.UI.ViewManagement.UIColorType.AccentLight1)),
                Hex(settings.GetColorValue(Windows.UI.ViewManagement.UIColorType.AccentDark1)));
        }
        catch
        {
            // 非打包环境或远程会话可能拒绝读取 UISettings；返回固定哨兵值，保证指纹确定性。
            return "unavailable";
        }
    }

    /// <summary>拼版槽位四周预留的阴影与焦点环出血边距（DIP）。</summary>
    public const int BleedMarginDip = 16;

    /// <summary>拼版图集单个槽位的标准宽度（DIP）。</summary>
    public const int SlotWidthDip = 260;

    /// <summary>拼版图集单个槽位的标准高度（DIP）。</summary>
    public const int SlotHeightDip = 96;

    private static readonly string[] ControlNameList =
    {
        // 首批试点（6）
        "Button", "CheckBox", "ToggleSwitch", "Slider", "ComboBox", "TextBox",
        // 第一批：基础输入与文本类（12）
        "ToggleButton", "SplitButton", "RadioButton", "RatingControl", "ColorPicker",
        "NumberBox", "AutoSuggestBox", "RichTextBlock", "ProgressBar", "ProgressRing",
        "InfoBadge", "ToolTip",
        // 第二批：导航、浮层、集合与日期类（28）
        "InfoBar", "TeachingTip", "ContentDialog", "Flyout", "MenuFlyout", "MenuBar",
        "CommandBar", "NavigationView", "TabView", "Pivot", "BreadcrumbBar", "SelectorBar",
        "PipsPager", "Expander", "SettingsCard", "SettingsExpander", "SplitView", "Border", "Card", "StackPanel", "ScrollView",
        "TreeView", "ListView", "FlipView", "CalendarView", "TimePicker", "PersonPicture",
        "Image", "FontIcon", "TitleBar",
        // 第三批：后续补齐的 WinUI 3 控件（11）
        "RichEditBox", "GridView", "ListBox", "CommandBarFlyout", "AppBarButton",
        "AppBarToggleButton", "AppBarSeparator", "SwipeControl", "RefreshContainer",
        "AnnotatedScrollBar", "ItemsView",
        // 第四批：按钮与切换类补充（4）
        "HyperlinkButton", "RepeatButton", "DropDownButton", "ToggleSplitButton",
        // 第五批：输入与日期类补充（3）
        "PasswordBox", "DatePicker", "CalendarDatePicker",
        // 第六批：NavigationView 多形态差分矩阵（8 扩展场景，含展开与折叠溢出态）
        "NavigationViewLeftClosed", "NavigationViewLeftCompact", "NavigationViewLeftMinimal",
        "NavigationViewTop", "NavigationViewHierarchical", "NavigationViewChrome",
        "NavigationViewOverflow", "NavigationViewLeftClosedOverflow",
        // 第七批：Windows Community Toolkit 8.x 基础布局与输入类社区控件（9）
        "WrapPanel", "StaggeredPanel", "TokenizingTextBox", "RangeSelector",
        "RadialGauge", "HeaderedContentControl", "GridSplitter", "Shimmer",
        "ColorPalette",
        // 第八批：社区复合控件（3：ImageCropper、TableView、DataGrid）
        "ImageCropper", "TableView", "DataGrid",
        // T1 第一批：WinUI 3 官方基础布局容器（7）
        "Grid", "Canvas", "RelativePanel", "VariableSizedWrapGrid",
        "Viewbox", "ContentPresenter", "TwoPaneView",
        // T1 第二批：WinUI 3 官方文本、输入与图标控件（8）
        "TextBlock", "RichTextBlockOverflow", "RadioButtons", "AppBarElementContainer",
        "SymbolIcon", "BitmapIcon", "PathIcon", "ImageIcon",
        // T1 第三批：WinUI 3 官方集合、滚动、导航与浮层控件（7）
        "ItemsControl", "ItemsRepeater", "SemanticZoom", "ScrollViewer",
        "ScrollPresenter", "Frame", "Popup",
        // T1 第四批：WinUI 3 官方媒体、动效与视差收官控件（5）
        "MediaTransportControls", "MediaPlayerElement", "AnimatedIcon",
        "AnimatedVisualPlayer", "ParallaxView",
        // T2 社区补齐：MarkdownTextBlock
        "MarkdownTextBlock",
        // T2 第一批：WCT 8.2 布局、带标题集合与调尺寸社区控件（8）
        "UniformGrid", "ConstrainedBox", "DockPanel", "SwitchPresenter",
        "HeaderedItemsControl", "HeaderedTreeView", "PropertySizer", "ContentSizer",
        // T2 第二批：WCT 8.2.251219 其余社区控件（8）
        "ColorPickerButton", "WrapLayout", "StaggeredLayout", "Segmented",
        "LayoutTransformControl", "MetadataControl", "TabbedCommandBar", "RichSuggestBox",
        // T2 第三批：WCT 8.2 / Labs 收官社区控件（4）
        "DataTable", "CanvasLayout", "StackedNotificationsBehavior", "Shadow",
        // 第九批：纯文本渲染对齐基准套件（隔离字号、字重、对比度、字形与符号字体）
        "TextParity",
    };

    private static readonly string[] ImplementedStateList =
    {
        "normal", "disabled", "checked", "focused",
        "multiple_selected", "blackout", "year_mode", "decade_mode",
        "caption_12", "body_14", "body_14_semibold", "body_14_bold",
        "body_14_disabled", "body_14_stems", "body_14_curves",
        "subtitle_20", "title_28", "cjk_14", "accent_14", "icon_16",
    };

    // hover / pressed 只保留枚举，尚未实现（需要模拟指针状态，暂不纳入试点）。
    private static readonly string[] ReservedStateList = { "hover", "pressed" };

    /// <summary>
    /// 支持的后景合成底板类型：
    /// solid 为当前默认激活项；mica / mica_alt / acrylic 预留确定性合成底板，待云母管线完工后全量开启。
    /// </summary>
    private static readonly string[] BackdropKindList = { "solid", "mica", "mica_alt", "acrylic" };

    public static IReadOnlyList<string> ControlNames => ControlNameList;

    public static IReadOnlyList<string> ImplementedStates => ImplementedStateList;

    public static IReadOnlyList<string> ReservedStates => ReservedStateList;

    public static IReadOnlyList<string> BackdropKinds => BackdropKindList;

    /// <summary>该控件是否支持某个状态（批量采集据此跳过无效组合）。</summary>
    public static bool SupportsState(string controlName, string state)
    {
        var canonical = CanonicalName(controlName);
        var normalized = state.ToLowerInvariant();
        if (canonical is "TextParity")
        {
            return normalized is
                "caption_12" or "body_14" or "body_14_semibold" or "body_14_bold" or
                "body_14_disabled" or "body_14_stems" or "body_14_curves" or
                "subtitle_20" or "title_28" or "cjk_14" or "accent_14" or "icon_16";
        }

        return normalized switch
        {
            "normal" or "disabled" or "focused" => true,
            "checked" => canonical is "CheckBox" or "ToggleSwitch" or "ToggleButton" or "RadioButton" or "AppBarToggleButton" or "ToggleSplitButton",
            "multiple_selected" or "blackout" or "year_mode" or "decade_mode" => canonical is "CalendarView",
            _ => false,
        };
    }

    /// <summary>把大小写不敏感的输入还原成清单里的规范名称；未知名称原样返回。</summary>
    public static string CanonicalName(string name)
    {
        foreach (var known in ControlNameList)
        {
            if (string.Equals(known, name, StringComparison.OrdinalIgnoreCase))
            {
                return known;
            }
        }

        return name;
    }

    /// <summary>该控件在拼版槽位中是否显式指定了固定宽度（供差分器判断固有宽度是否受约束）。</summary>
    public static bool HasExplicitWidth(string controlName)
    {
        return CanonicalName(controlName) is
            "Button" or "Slider" or "ComboBox" or "TextBox" or
            "ToggleButton" or "SplitButton" or "ColorPicker" or "NumberBox" or
            "AutoSuggestBox" or "RichTextBlock" or "ProgressBar" or
            "InfoBar" or "MenuBar" or "CommandBar" or "NavigationView" or
            "NavigationViewLeftClosed" or "NavigationViewLeftCompact" or "NavigationViewLeftMinimal" or
            "NavigationViewTop" or "NavigationViewHierarchical" or "NavigationViewChrome" or
            "NavigationViewOverflow" or "NavigationViewLeftClosedOverflow" or
            "TabView" or "Pivot" or "BreadcrumbBar" or "SelectorBar" or "PipsPager" or
            "Expander" or "SettingsCard" or "SettingsExpander" or "SplitView" or "Border" or "Card" or "StackPanel" or
            "ScrollView" or "TreeView" or "ListView" or "FlipView" or "CalendarView" or
            "TimePicker" or "TitleBar" or "RichEditBox" or "GridView" or "ListBox" or
            "CommandBarFlyout" or "SwipeControl" or "RefreshContainer" or
            "AnnotatedScrollBar" or "ItemsView" or
            "HyperlinkButton" or "RepeatButton" or "DropDownButton" or "ToggleSplitButton" or
            "WrapPanel" or "StaggeredPanel" or "TokenizingTextBox" or "RangeSelector" or
            "RadialGauge" or "HeaderedContentControl" or "GridSplitter" or "Shimmer" or
            "ColorPalette" or "ImageCropper" or "TableView" or "DataGrid" or
            "Grid" or "Canvas" or "RelativePanel" or "VariableSizedWrapGrid" or
            "Viewbox" or "ContentPresenter" or "TwoPaneView" or
            "TextBlock" or "RichTextBlockOverflow" or "RadioButtons" or "AppBarElementContainer" or
            "SymbolIcon" or "BitmapIcon" or "PathIcon" or "ImageIcon" or
            "ItemsControl" or "ItemsRepeater" or "SemanticZoom" or "ScrollViewer" or
            "ScrollPresenter" or "Frame" or "Popup" or
            "MediaTransportControls" or "MediaPlayerElement" or "AnimatedIcon" or
            "AnimatedVisualPlayer" or "ParallaxView" or
            "MarkdownTextBlock" or "UniformGrid" or "ConstrainedBox" or
            "DockPanel" or "SwitchPresenter" or "HeaderedItemsControl" or
            "HeaderedTreeView" or "PropertySizer" or "ContentSizer" or
            "ColorPickerButton" or "WrapLayout" or "StaggeredLayout" or "Segmented" or
            "LayoutTransformControl" or "MetadataControl" or "TabbedCommandBar" or "RichSuggestBox" or
            "DataTable" or "CanvasLayout" or "StackedNotificationsBehavior" or "Shadow" or
            "TextParity";
    }

    /// <summary>
    /// 计算单个用例的规格指纹（SpecFingerprint）：
    /// 绑定SDK版本、OS版本、DPI缩放、控件规格描述、主题与后景底板配方，供增量缓存判据使用。
    /// </summary>
    public static string ComputeFingerprint(
        string controlName,
        string state,
        string theme,
        string backdrop,
        double rasterizationScale,
        string sdkVersion,
        string osVersion)
    {
        var canonical = CanonicalName(controlName);
        var specSignature = canonical switch
        {
            "Button" => "Button:Content=Button,Width=120,Accent=#005FB8/#60CDFF,Bleed=16",
            "CheckBox" => "CheckBox:Content=CheckBox,AutoSize,Accent=#005FB8/#60CDFF,Bleed=16",
            "ToggleSwitch" => "ToggleSwitch:Header=ToggleSwitch,OnOffEmpty,Accent=#005FB8/#60CDFF,Bleed=16",
            "Slider" => "Slider:Min=0,Max=100,Val=50,Width=200,Accent=#005FB8/#60CDFF,Bleed=16",
            "ComboBox" => "ComboBox:Items=Item 1|Item 2|Item 3,Selected=0,Width=200,Bleed=16",
            "TextBox" => "TextBox:Text=Text,Width=200,Bleed=16",
            _ => canonical + ":DeterministicContent,Themes=light|dark,Bleed=16",
        };

        var raw = string.Join(
            "|",
            CaptureRecipeVersion,
            sdkVersion,
            osVersion,
            rasterizationScale.ToString("F2", System.Globalization.CultureInfo.InvariantCulture),
            canonical,
            state.ToLowerInvariant(),
            theme.ToLowerInvariant(),
            backdrop.ToLowerInvariant(),
            specSignature,
            SystemAccentValue.Value,
            SourceHashValue.Value);

        var hash = SHA256.HashData(Encoding.UTF8.GetBytes(raw));
        return Convert.ToHexString(hash).ToLowerInvariant()[..16];
    }

    private static readonly Lazy<string> SourceHashValue = new(ComputeSourceHash);

    /// <summary>
    /// 对采集宿主目录下的全部 .cs / .xaml 源码计算 SHA-256 前缀。
    /// 宿主二进制或采集逻辑变化时，缓存指纹随之失效，避免继续复用旧二进制产出的参考图。
    /// </summary>
    private static string ComputeSourceHash()
    {
        try
        {
            var directory = FindSourceDirectory(AppContext.BaseDirectory);
            if (directory is null)
            {
                return "unknown";
            }

            var files = Directory
                .EnumerateFiles(directory)
                .Where(path =>
                    path.EndsWith(".cs", StringComparison.OrdinalIgnoreCase) ||
                    path.EndsWith(".xaml", StringComparison.OrdinalIgnoreCase))
                .OrderBy(path => Path.GetFileName(path), StringComparer.Ordinal)
                .ToArray();

            using var buffer = new MemoryStream();
            foreach (var file in files)
            {
                var name = Encoding.UTF8.GetBytes(Path.GetFileName(file));
                buffer.Write(name, 0, name.Length);
                var bytes = File.ReadAllBytes(file);
                buffer.Write(bytes, 0, bytes.Length);
            }

            var hash = SHA256.HashData(buffer.ToArray());
            return Convert.ToHexString(hash).ToLowerInvariant()[..16];
        }
        catch
        {
            return "unknown";
        }
    }

    /// <summary>从输出目录向上查找包含 CaptureWindow.xaml.cs 的采集宿主源码目录。</summary>
    private static string? FindSourceDirectory(string start)
    {
        var directory = new DirectoryInfo(start);
        for (var depth = 0; depth < 10 && directory is not null; depth++)
        {
            if (File.Exists(Path.Combine(directory.FullName, "CaptureWindow.xaml.cs")))
            {
                return directory.FullName;
            }

            directory = directory.Parent;
        }

        return null;
    }

    /// <summary>
    /// 按主题与后景类型生成确定性合成底板画刷（与 unbound-ui 侧 parity::backdrop_color 完全一致）。
    /// </summary>
    public static Brush CreateBackdropBrush(string theme, string backdrop)
    {
        var dark = string.Equals(theme, "dark", StringComparison.OrdinalIgnoreCase);
        var color = (backdrop.ToLowerInvariant(), dark) switch
        {
            // 标准云母合成底板：带轻微冷蓝壁纸色偏的确定性基准色
            ("mica", false) => Color.FromArgb(255, 238, 242, 249),
            ("mica", true) => Color.FromArgb(255, 29, 32, 39),
            // 云母变体（Mica Alt / Tabbed）：层次更深的色调配方
            ("mica_alt", false) => Color.FromArgb(255, 229, 235, 245),
            ("mica_alt", true) => Color.FromArgb(255, 22, 25, 32),
            // 亚克力合成底板：带较高饱和度穿透的确定性底色
            ("acrylic", false) => Color.FromArgb(255, 234, 240, 250),
            ("acrylic", true) => Color.FromArgb(255, 36, 40, 48),
            // 默认纯色基准面（ApplicationPageBackgroundThemeBrush：浅色 #F3F3F3 / 深色 #202020）
            (_, false) => Color.FromArgb(255, 243, 243, 243),
            (_, true) => Color.FromArgb(255, 32, 32, 32),
        };
        return new SolidColorBrush(color);
    }

    /// <summary>
    /// 使用 XamlReader.Load 构造绑定官方 Card 主题资源的圆角卡片 Border，
    /// 确保采集宿主切换浅/深色主题时背景与描边随 ThemeResource 动态解析。
    /// </summary>
    private static Border CreateThemedCardTile(
        string label,
        double? width = null,
        double? height = null,
        string? padding = null,
        int fontSize = 12)
    {
        var attrs = new StringBuilder();
        if (width.HasValue)
        {
            attrs.Append($@" Width=""{width.Value.ToString(System.Globalization.CultureInfo.InvariantCulture)}""");
        }
        if (height.HasValue)
        {
            attrs.Append($@" Height=""{height.Value.ToString(System.Globalization.CultureInfo.InvariantCulture)}""");
        }
        if (!string.IsNullOrEmpty(padding))
        {
            attrs.Append($@" Padding=""{padding}""");
        }

        return (Border)XamlReader.Load(
            $@"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""{attrs}
                      CornerRadius=""4"" BorderThickness=""1""
                      Background=""{{ThemeResource CardBackgroundFillColorDefaultBrush}}""
                      BorderBrush=""{{ThemeResource CardStrokeColorDefaultBrush}}"">
                  <TextBlock Text=""{label}"" FontSize=""{fontSize}""
                             HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>
              </Border>");
    }

    /// <summary>
    /// 社区设置卡片的折行阈值必须在控件自身资源里覆盖：模板通过 ThemeResource 查找，
    /// 应用级字典会被控件默认样式的字典遮蔽。默认 476/286px 会把 420px 卡片折成纵向布局。
    /// </summary>
    private static ResourceDictionary SettingsLayoutResources()
    {
        var resources = new ResourceDictionary();
        foreach (var theme in new[] { "Light", "Dark" })
        {
            var themeResources = new ResourceDictionary
            {
                ["SettingsCardWrapThreshold"] = 300.0,
                ["SettingsCardWrapNoIconThreshold"] = 200.0,
            };
            resources.ThemeDictionaries[theme] = themeResources;
        }
        return resources;
    }

    public static bool TryCreate(string name, out FrameworkElement element)
    {
        element = null!;

        switch (CanonicalName(name))
        {
            case "Button":
                element = new Button
                {
                    Content = "Button",
                    Width = 120,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "CheckBox":
                element = new CheckBox
                {
                    Content = "CheckBox",
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "ToggleSwitch":
                // Header 即 WinUI 模板的「标题在上、开关在左下」布局。
                // 显式清空 On/OffContent，避免默认本地化文案（中文系统为「开/关」）
                // 混进基线，让比较聚焦于控件几何与颜色。
                element = new ToggleSwitch
                {
                    Header = "ToggleSwitch",
                    OnContent = "",
                    OffContent = "",
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "Slider":
                element = new Slider
                {
                    Minimum = 0,
                    Maximum = 100,
                    Value = 50,
                    Width = 200,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "ComboBox":
                var comboBox = new ComboBox
                {
                    Width = 200,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                comboBox.Items.Add("Item 1");
                comboBox.Items.Add("Item 2");
                comboBox.Items.Add("Item 3");
                // 只截静态控件本体，不展开弹层。
                comboBox.SelectedIndex = 0;
                element = comboBox;
                return true;

            case "TextBox":
                element = new TextBox
                {
                    Text = "Text",
                    Width = 200,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            // ------------------------------------------------------------------
            // 第一批：基础输入与文本类
            // ------------------------------------------------------------------

            case "ToggleButton":
                element = new ToggleButton
                {
                    Content = "ToggleButton",
                    Width = 120,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "SplitButton":
                element = new SplitButton
                {
                    Content = "SplitButton",
                    Width = 120,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "RadioButton":
                element = new RadioButton
                {
                    Content = "RadioButton",
                    GroupName = "ReferenceGroup",
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "RatingControl":
                element = new RatingControl
                {
                    Value = 3,
                    MaxRating = 5,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "ColorPicker":
                element = new Microsoft.UI.Xaml.Controls.ColorPicker
                {
                    Width = 240,
                    // 通道标签（红/绿/蓝）跟随元素 Language 取本地化资源；钉死 en-US
                    // 让基线不随截图机器的系统区域设置变化。
                    Language = "en-US",
                    Color = Colors.DodgerBlue,
                    IsAlphaEnabled = false,
                    IsColorSliderVisible = true,
                    IsColorChannelTextInputVisible = true,
                    IsHexInputVisible = true,
                    IsAlphaSliderVisible = false,
                    IsAlphaTextInputVisible = false,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "NumberBox":
                element = new NumberBox
                {
                    Value = 50,
                    Width = 140,
                    SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Compact,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "AutoSuggestBox":
                element = new AutoSuggestBox
                {
                    Text = "Text",
                    Width = 200,
                    QueryIcon = new SymbolIcon(Symbol.Find),
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "RichTextBlock":
                {
                    var rich = new RichTextBlock
                    {
                        Width = 240,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    var paragraph = new Paragraph();
                    paragraph.Inlines.Add(new Run { Text = "RichTextBlock" });
                    rich.Blocks.Add(paragraph);
                    element = rich;
                    return true;
                }

            case "ProgressBar":
                element = new ProgressBar
                {
                    Value = 40,
                    Width = 200,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "ProgressRing":
                element = new ProgressRing
                {
                    IsActive = true,
                    Width = 32,
                    Height = 32,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "InfoBadge":
                element = new InfoBadge
                {
                    Value = 3,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "ToolTip":
                // ToolTip 是浮层控件；静态采集只测量其内容盒，不主动打开弹层。
                element = new ToolTip { Content = "ToolTip" };
                return true;

            // ------------------------------------------------------------------
            // 第二批：导航、浮层、集合与日期类
            // ------------------------------------------------------------------

            case "InfoBar":
                element = new InfoBar
                {
                    Title = "InfoBar",
                    Message = "Message",
                    Severity = InfoBarSeverity.Informational,
                    IsOpen = true,
                    Width = 320,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "TeachingTip":
                // TeachingTip 弹出层挂在 Popup 根，RenderTargetBitmap 无法直接截取；
                // 使用官方 TeachingTip 主题资源在槽位内构造等值静态呈现表面。
                element = (FrameworkElement)XamlReader.Load(
                    @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                             Width=""280"" Height=""96"" CornerRadius=""8"" BorderThickness=""1""
                             Background=""{ThemeResource TeachingTipTransientBackground}""
                             BorderBrush=""{ThemeResource TeachingTipBorderBrush}""
                             Padding=""14,12,14,12"" HorizontalAlignment=""Center"" VerticalAlignment=""Center"">
                         <StackPanel Spacing=""4"">
                             <TextBlock Text=""TeachingTip"" FontSize=""14"" FontWeight=""SemiBold""
                                        Foreground=""{ThemeResource TextFillColorPrimaryBrush}""/>
                             <TextBlock Text=""Message"" FontSize=""12""
                                        Foreground=""{ThemeResource TextFillColorSecondaryBrush}""/>
                         </StackPanel>
                     </Border>");
                return true;

            case "ContentDialog":
                // ContentDialog 未调用 ShowAsync 时处于 Collapsed 状态且 ShowAsync 会打开独立模态 Popup；
                // 使用官方 ContentDialog 主题资源在槽位内构造等值静态呈现表面。
                element = (FrameworkElement)XamlReader.Load(
                    @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                             Width=""320"" Height=""180"" CornerRadius=""8"" BorderThickness=""1""
                             Background=""{ThemeResource ContentDialogBackground}""
                             BorderBrush=""{ThemeResource ContentDialogBorderBrush}""
                             HorizontalAlignment=""Center"" VerticalAlignment=""Center"">
                         <Grid>
                             <Grid.RowDefinitions>
                                 <RowDefinition Height=""*""/>
                                 <RowDefinition Height=""Auto""/>
                             </Grid.RowDefinitions>
                             <StackPanel Grid.Row=""0"" Padding=""24,20,24,16"" Spacing=""8"">
                                 <TextBlock Text=""ContentDialog"" FontSize=""20"" FontWeight=""SemiBold""
                                            Foreground=""{ThemeResource TextFillColorPrimaryBrush}""/>
                                 <TextBlock Text=""Message"" FontSize=""14""
                                            Foreground=""{ThemeResource TextFillColorPrimaryBrush}""/>
                             </StackPanel>
                             <Border Grid.Row=""1"" Padding=""24,16,24,16"" BorderThickness=""0,1,0,0""
                                     BorderBrush=""{ThemeResource ContentDialogSeparatorBorderBrush}"">
                                 <Button Content=""OK"" Style=""{StaticResource AccentButtonStyle}""
                                         HorizontalAlignment=""Right"" MinWidth=""120""/>
                             </Border>
                         </Grid>
                     </Border>");
                return true;

            case "Flyout":
                // Flyout 本身不是 FrameworkElement；静态采集以其呈现器为表面。
                element = new FlyoutPresenter
                {
                    Content = new TextBlock { Text = "Flyout" },
                    Width = 200,
                };
                return true;

            case "MenuFlyout":
                {
                    var presenter = new MenuFlyoutPresenter { Width = 200 };
                    presenter.Items.Add(new MenuFlyoutItem { Text = "Item 1" });
                    presenter.Items.Add(new MenuFlyoutItem { Text = "Item 2" });
                    element = presenter;
                    return true;
                }

            case "MenuBar":
                {
                    var bar = new MenuBar { Width = 320 };
                    var fileMenu = new MenuBarItem { Title = "File" };
                    fileMenu.Items.Add(new MenuFlyoutItem { Text = "New" });
                    fileMenu.Items.Add(new MenuFlyoutItem { Text = "Open" });
                    bar.Items.Add(fileMenu);
                    bar.Items.Add(new MenuBarItem { Title = "Edit" });
                    element = bar;
                    return true;
                }

            case "CommandBar":
                {
                    var bar = new CommandBar
                    {
                        Width = 320,
                        DefaultLabelPosition = CommandBarDefaultLabelPosition.Bottom,
                    };
                    bar.PrimaryCommands.Add(new AppBarButton
                    {
                        Label = "Save",
                        Icon = new SymbolIcon(Symbol.Save),
                    });
                    bar.PrimaryCommands.Add(new AppBarButton
                    {
                        Label = "Open",
                        Icon = new SymbolIcon(Symbol.OpenFile),
                    });
                    bar.PrimaryCommands.Add(new AppBarSeparator());
                    element = bar;
                    return true;
                }

            case "NavigationView":
                {
                    var home = new NavigationViewItem
                    {
                        Content = "Home",
                        Icon = new SymbolIcon(Symbol.Home),
                    };
                    var nav = new NavigationView
                    {
                        Width = 360,
                        Height = 360,
                        PaneDisplayMode = NavigationViewPaneDisplayMode.Left,
                        OpenPaneLength = 220,
                        IsPaneOpen = true,
                        IsSettingsVisible = false,
                        IsBackButtonVisible = NavigationViewBackButtonVisible.Collapsed,
                    };
                    nav.MenuItems.Add(new NavigationViewItemHeader { Content = "Workspace" });
                    nav.MenuItems.Add(home);
                    nav.MenuItems.Add(new NavigationViewItem
                    {
                        Content = "Library",
                        Icon = new SymbolIcon(Symbol.Library),
                    });
                    nav.MenuItems.Add(new NavigationViewItemSeparator());
                    nav.MenuItems.Add(new NavigationViewItem
                    {
                        Content = "Analytics",
                        Icon = new SymbolIcon(Symbol.FourBars),
                    });
                    nav.FooterMenuItems.Add(new NavigationViewItem
                    {
                        Content = "Account",
                        Icon = new SymbolIcon(Symbol.Contact),
                    });
                    nav.SelectedItem = home;
                    AddEnglishSettingsFooter(nav);
                    element = nav;
                    return true;
                }

            case "NavigationViewLeftClosed":
                {
                    var home = new NavigationViewItem
                    {
                        Content = "Home",
                        Icon = new SymbolIcon(Symbol.Home),
                    };
                    var nav = new NavigationView
                    {
                        Width = 360,
                        Height = 280,
                        PaneDisplayMode = NavigationViewPaneDisplayMode.Left,
                        IsPaneOpen = false,
                        IsSettingsVisible = false,
                        IsBackButtonVisible = NavigationViewBackButtonVisible.Collapsed,
                    };
                    nav.MenuItems.Add(home);
                    nav.MenuItems.Add(new NavigationViewItem
                    {
                        Content = "Library",
                        Icon = new SymbolIcon(Symbol.Library),
                    });
                    nav.SelectedItem = home;
                    AddEnglishSettingsFooter(nav);
                    element = nav;
                    return true;
                }

            case "NavigationViewLeftCompact":
                {
                    var home = new NavigationViewItem
                    {
                        Content = "Home",
                        Icon = new SymbolIcon(Symbol.Home),
                    };
                    var nav = new NavigationView
                    {
                        Width = 360,
                        Height = 280,
                        PaneDisplayMode = NavigationViewPaneDisplayMode.LeftCompact,
                        OpenPaneLength = 220,
                        IsPaneOpen = true,
                        IsSettingsVisible = false,
                        IsBackButtonVisible = NavigationViewBackButtonVisible.Collapsed,
                    };
                    nav.MenuItems.Add(home);
                    nav.MenuItems.Add(new NavigationViewItem
                    {
                        Content = "Library",
                        Icon = new SymbolIcon(Symbol.Library),
                    });
                    nav.SelectedItem = home;
                    AddEnglishSettingsFooter(nav);
                    // `LeftCompact` 会在 `UpdatePaneVisibility` 里强制把 `IsPaneOpen` 收回 false，
                    // 构造期设 true 无效；本场景要的是「紧凑模式展开」这一形态，故在进入可视树后重设。
                    // 展开动作会把键盘焦点送进首个菜单项并画出 2px 焦点框，这里再把焦点收回控件本身，
                    // 只保留纯选中态（焦点框由 focused 用例单独覆盖）。
                    //
                    // 仅靠 `Loaded` 还不够稳：采集宿主切换主题会再触发一轮布局，`UpdatePaneVisibility`
                    // 会以「窗口宽度 < CompactModeThresholdWidth」为由把窗格重新收回（曾导致浅色图被
                    // 截成折叠态）。故补一道布局钩子，在窗格被收回时重新撑开。
                    var reopenGuard = 0;
                    nav.Loaded += (_, _) =>
                    {
                        nav.IsPaneOpen = true;
                        nav.IsTabStop = true;
                        nav.Focus(FocusState.Programmatic);
                    };
                    nav.LayoutUpdated += (_, _) =>
                    {
                        if (!nav.IsPaneOpen && reopenGuard++ < 8)
                        {
                            nav.IsPaneOpen = true;
                            // 每次重新撑开都会把键盘焦点送进首个菜单项并画出 2px 焦点框，
                            // 这里同步把焦点收回控件本体，只保留纯选中态。
                            nav.Focus(FocusState.Programmatic);
                        }
                    };
                    element = nav;
                    return true;
                }

            case "NavigationViewLeftMinimal":
                {
                    var home = new NavigationViewItem
                    {
                        Content = "Home",
                        Icon = new SymbolIcon(Symbol.Home),
                    };
                    var nav = new NavigationView
                    {
                        Width = 360,
                        Height = 280,
                        PaneDisplayMode = NavigationViewPaneDisplayMode.LeftMinimal,
                        IsPaneOpen = false,
                        IsSettingsVisible = false,
                        IsBackButtonVisible = NavigationViewBackButtonVisible.Collapsed,
                    };
                    nav.MenuItems.Add(home);
                    nav.MenuItems.Add(new NavigationViewItem
                    {
                        Content = "Library",
                        Icon = new SymbolIcon(Symbol.Library),
                    });
                    nav.SelectedItem = home;
                    AddEnglishSettingsFooter(nav);
                    element = nav;
                    return true;
                }

            case "NavigationViewTop":
                {
                    var home = new NavigationViewItem
                    {
                        Content = "Home",
                        Icon = new SymbolIcon(Symbol.Home),
                    };
                    var nav = new NavigationView
                    {
                        Width = 360,
                        Height = 200,
                        PaneDisplayMode = NavigationViewPaneDisplayMode.Top,
                        IsSettingsVisible = false,
                        IsBackButtonVisible = NavigationViewBackButtonVisible.Collapsed,
                    };
                    nav.MenuItems.Add(home);
                    nav.MenuItems.Add(new NavigationViewItem
                    {
                        Content = "Library",
                        Icon = new SymbolIcon(Symbol.Library),
                    });
                    nav.MenuItems.Add(new NavigationViewItem
                    {
                        Content = "Analytics",
                        Icon = new SymbolIcon(Symbol.FourBars),
                    });
                    nav.MenuItems.Add(new NavigationViewItem
                    {
                        Content = "Reports",
                        Icon = new SymbolIcon(Symbol.Document),
                    });
                    nav.SelectedItem = home;
                    AddEnglishSettingsFooter(nav);
                    element = nav;
                    return true;
                }

            case "NavigationViewHierarchical":
                {
                    var mail = new NavigationViewItem
                    {
                        Content = "Mail",
                        Icon = new SymbolIcon(Symbol.Mail),
                    };
                    var collections = new NavigationViewItem
                    {
                        Content = "Collections",
                        Icon = new SymbolIcon(Symbol.Folder),
                        IsExpanded = true,
                        SelectsOnInvoked = false,
                    };
                    collections.MenuItems.Add(new NavigationViewItem
                    {
                        Content = "Notes",
                        Icon = new SymbolIcon(Symbol.Page),
                    });
                    collections.MenuItems.Add(mail);
                    var nav = new NavigationView
                    {
                        Width = 360,
                        Height = 280,
                        PaneDisplayMode = NavigationViewPaneDisplayMode.Left,
                        OpenPaneLength = 220,
                        IsPaneOpen = true,
                        IsSettingsVisible = false,
                        IsBackButtonVisible = NavigationViewBackButtonVisible.Collapsed,
                    };
                    nav.MenuItems.Add(new NavigationViewItem
                    {
                        Content = "Home",
                        Icon = new SymbolIcon(Symbol.Home),
                    });
                    nav.MenuItems.Add(collections);
                    nav.SelectedItem = mail;
                    AddEnglishSettingsFooter(nav);
                    element = nav;
                    return true;
                }

            case "NavigationViewChrome":
                {
                    var home = new NavigationViewItem
                    {
                        Content = "Home",
                        Icon = new SymbolIcon(Symbol.Home),
                    };
                    var nav = new NavigationView
                    {
                        Width = 420,
                        Height = 280,
                        PaneDisplayMode = NavigationViewPaneDisplayMode.Left,
                        OpenPaneLength = 220,
                        IsPaneOpen = true,
                        IsSettingsVisible = false,
                        IsBackButtonVisible = NavigationViewBackButtonVisible.Visible,
                        IsBackEnabled = true,
                        PaneTitle = "Menu",
                        Header = "Home",
                        AutoSuggestBox = new AutoSuggestBox { PlaceholderText = "Search" },
                    };
                    nav.MenuItems.Add(home);
                    nav.MenuItems.Add(new NavigationViewItem
                    {
                        Content = "Library",
                        Icon = new SymbolIcon(Symbol.Library),
                    });
                    nav.SelectedItem = home;
                    AddEnglishSettingsFooter(nav);
                    element = nav;
                    return true;
                }

            case "NavigationViewOverflow":
                {
                    var nav = new NavigationView
                    {
                        Width = 360,
                        Height = 280,
                        PaneDisplayMode = NavigationViewPaneDisplayMode.Left,
                        OpenPaneLength = 220,
                        IsPaneOpen = true,
                        IsSettingsVisible = false,
                        IsBackButtonVisible = NavigationViewBackButtonVisible.Collapsed,
                    };
                    var home = AddOverflowNavigationItems(nav);
                    nav.SelectedItem = home;
                    AddEnglishSettingsFooter(nav);
                    element = nav;
                    return true;
                }

            case "NavigationViewLeftClosedOverflow":
                {
                    var nav = new NavigationView
                    {
                        Width = 360,
                        Height = 280,
                        PaneDisplayMode = NavigationViewPaneDisplayMode.Left,
                        IsPaneOpen = false,
                        IsSettingsVisible = false,
                        IsBackButtonVisible = NavigationViewBackButtonVisible.Collapsed,
                    };
                    var home = AddOverflowNavigationItems(nav);
                    nav.SelectedItem = home;
                    AddEnglishSettingsFooter(nav);
                    element = nav;
                    return true;
                }

            case "TabView":
                {
                    var tabs = new TabView
                    {
                        Width = 360,
                        Height = 120,
                        IsAddTabButtonVisible = false,
                    };
                    tabs.TabItems.Add(new TabViewItem
                    {
                        Header = "Tab 1",
                        Content = new TextBlock { Text = "Content" },
                    });
                    tabs.TabItems.Add(new TabViewItem { Header = "Tab 2" });
                    tabs.SelectedIndex = 0;
                    element = tabs;
                    return true;
                }

            case "Pivot":
                {
                    var pivot = new Pivot
                    {
                        Width = 320,
                        Height = 120,
                        SelectedIndex = 0,
                    };
                    pivot.Items.Add(new PivotItem
                    {
                        Header = "One",
                        Content = new TextBlock { Text = "One" },
                    });
                    pivot.Items.Add(new PivotItem { Header = "Two" });
                    element = pivot;
                    return true;
                }

            case "BreadcrumbBar":
                element = new BreadcrumbBar
                {
                    Width = 320,
                    ItemsSource = new[] { "Root", "Folder", "File.txt" },
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "SelectorBar":
                {
                    var selector = new SelectorBar { Width = 320 };
                    selector.Items.Add(new SelectorBarItem { Text = "Day" });
                    selector.Items.Add(new SelectorBarItem { Text = "Week" });
                    selector.Items.Add(new SelectorBarItem { Text = "Month" });
                    selector.SelectedItem = selector.Items[0];
                    element = selector;
                    return true;
                }

            case "PipsPager":
                element = new PipsPager
                {
                    NumberOfPages = 5,
                    SelectedPageIndex = 1,
                    MaxVisiblePips = 5,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "Expander":
                element = new Expander
                {
                    Header = "Expander",
                    Content = new TextBlock { Text = "Body" },
                    IsExpanded = true,
                    Width = 320,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "SettingsCard":
            {
                // 真源必须是社区工具包控件：手写 Grid 会让 TextFillColorSecondaryBrush
                // 落在错误的命名作用域上，禁用态副标题变成纯白不可见。
                element = new SettingsCard
                {
                    Resources = SettingsLayoutResources(),
                    Width = 420,
                    Height = 68,
                    Header = "SettingsCard",
                    Description = "Configure application behavior and preferences",
                    Content = new TextBlock
                    {
                        Text = "Enabled",
                        VerticalAlignment = VerticalAlignment.Center,
                    },
                    // 社区模板的根 Grid 绑定 HorizontalAlignment：Center 会让它按内容
                    // 收缩到 ~285px，只有 Stretch 才能让 420px 的参考边界完整填充。
                    HorizontalAlignment = HorizontalAlignment.Stretch,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;
            }
            case "SettingsExpander":
            {
                // 子项同样使用社区工具包的 SettingsCard，保证 Action 内容与分隔线
                // 都来自真实模板，而不是缺失右侧文字的裸 Border。
                var exp = new SettingsExpander
                {
                    Resources = SettingsLayoutResources(),
                    Width = 420,
                    IsExpanded = true,
                    Header = "SettingsExpander",
                    Description = "Expandable group with nested setting rows",
                    HorizontalAlignment = HorizontalAlignment.Stretch,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                exp.Items.Add(new SettingsCard
                {
                    Header = "First option",
                    Content = new TextBlock { Text = "On", VerticalAlignment = VerticalAlignment.Center },
                });
                exp.Items.Add(new SettingsCard
                {
                    Header = "Second option",
                    Content = new TextBlock { Text = "Auto", VerticalAlignment = VerticalAlignment.Center },
                });
                element = exp;
                return true;
            }
            case "SplitView":
                element = new SplitView
                {
                    Width = 320,
                    Height = 120,
                    DisplayMode = SplitViewDisplayMode.CompactInline,
                    IsPaneOpen = true,
                    OpenPaneLength = 120,
                    Pane = new TextBlock { Text = "Pane" },
                    Content = new TextBlock { Text = "Content" },
                };
                return true;

            case "Border":
                element = (FrameworkElement)XamlReader.Load(
                    @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                             Width=""200"" Height=""64"" CornerRadius=""8"" BorderThickness=""1""
                             Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                             BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}""
                             Padding=""12"" HorizontalAlignment=""Center"" VerticalAlignment=""Center"">
                         <TextBlock Text=""Border"" HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>
                     </Border>");
                return true;

            case "Card":
                element = (FrameworkElement)XamlReader.Load(
                    @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                             Width=""240"" Height=""88"" CornerRadius=""8"" BorderThickness=""1""
                             Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                             BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}""
                             Padding=""12"" HorizontalAlignment=""Center"" VerticalAlignment=""Center"">
                         <TextBlock Text=""Card"" HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>
                     </Border>");
                return true;

            case "StackPanel":
                {
                    var stack = new StackPanel
                    {
                        Width = 200,
                        Spacing = 8,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    stack.Children.Add(new TextBlock { Text = "Row 1" });
                    stack.Children.Add(new TextBlock { Text = "Row 2" });
                    stack.Children.Add(new TextBlock { Text = "Row 3" });
                    element = stack;
                    return true;
                }

            case "ScrollView":
                {
                    var scroll = new ScrollView
                    {
                        Width = 220,
                        Height = 80,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    var inner = new StackPanel { Spacing = 6 };
                    inner.Children.Add(new TextBlock { Text = "Row 1" });
                    inner.Children.Add(new TextBlock { Text = "Row 2" });
                    inner.Children.Add(new TextBlock { Text = "Row 3" });
                    scroll.Content = inner;
                    element = scroll;
                    return true;
                }

            case "TreeView":
                {
                    var tree = new TreeView
                    {
                        Width = 220,
                        Height = 140,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    var root = new TreeViewNode { Content = "Root", IsExpanded = true };
                    root.Children.Add(new TreeViewNode { Content = "Child" });
                    tree.RootNodes.Add(root);
                    tree.SelectedNodes.Add(root);
                    element = tree;
                    return true;
                }

            case "ListView":
                {
                    var list = new ListView
                    {
                        Width = 220,
                        Height = 120,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    list.Items.Add("Item 1");
                    list.Items.Add("Item 2");
                    list.Items.Add("Item 3");
                    list.SelectedIndex = 0;
                    element = list;
                    return true;
                }

            case "FlipView":
                {
                    var flip = new FlipView
                    {
                        Width = 220,
                        Height = 120,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    flip.Items.Add(new TextBlock { Text = "Page 1" });
                    flip.Items.Add(new TextBlock { Text = "Page 2" });
                    element = flip;
                    return true;
                }

            case "CalendarView":
                {
                    // 静态参考采集关闭 IsTodayHighlighted，避免依赖宿主机系统时钟跨天漂移引入假阴性；
                    // today_highlighted 视觉与状态契约由 Rust 侧无头集成测试以固定 today 全覆盖。
                    var fixedDate = new DateTimeOffset(new DateTime(2026, 1, 15, 0, 0, 0, DateTimeKind.Utc));
                    var cal = new CalendarView
                    {
                        Width = 300,
                        Height = 260,
                        Language = "en-US",
                        CalendarIdentifier = "GregorianCalendar",
                        FirstDayOfWeek = Windows.Globalization.DayOfWeek.Sunday,
                        SelectionMode = CalendarViewSelectionMode.Single,
                        IsTodayHighlighted = false,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    cal.SetDisplayDate(fixedDate);
                    cal.SelectedDates.Add(fixedDate);
                    element = cal;
                    return true;
                }

            case "TimePicker":
                element = new TimePicker
                {
                    Width = 200,
                    Language = "en-US",
                    ClockIdentifier = "24HourClock",
                    SelectedTime = new TimeSpan(13, 30, 0),
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "PersonPicture":
                element = new PersonPicture
                {
                    Initials = "AB",
                    Width = 48,
                    Height = 48,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "Image":
                // 生成确定性 64×64 BGRA 位图作为参考图像，避免空 Source 导致无非背景像素。
                element = new Image
                {
                    Width = 64,
                    Height = 64,
                    Source = CreateDeterministicImageSource(64, 64),
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "FontIcon":
                element = new FontIcon
                {
                    Glyph = "\uE71D",
                    FontSize = 24,
                    Width = 32,
                    Height = 32,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "TitleBar":
                element = new TitleBar
                {
                    Title = "Document",
                    Subtitle = "WinUiReference",
                    Width = 420,
                };
                return true;

            // ------------------------------------------------------------------
            // 第三批：后续补齐的 WinUI 3 控件
            // ------------------------------------------------------------------

            case "RichEditBox":
                {
                    var rich = new RichEditBox
                    {
                        Width = 240,
                        Height = 96,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    rich.Document.SetText(TextSetOptions.None, "RichEditBox");
                    element = rich;
                    return true;
                }

            case "GridView":
                {
                    var grid = new GridView
                    {
                        Width = 260,
                        Height = 140,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    grid.Items.Add("Item 1");
                    grid.Items.Add("Item 2");
                    grid.Items.Add("Item 3");
                    grid.Items.Add("Item 4");
                    grid.SelectedIndex = 0;
                    element = grid;
                    return true;
                }

            case "ListBox":
                {
                    var list = new ListBox
                    {
                        Width = 220,
                        Height = 120,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    list.Items.Add("Item 1");
                    list.Items.Add("Item 2");
                    list.Items.Add("Item 3");
                    list.SelectedIndex = 0;
                    element = list;
                    return true;
                }

            case "CommandBarFlyout":
                {
                    // CommandBarFlyout 是 FlyoutBase，IsOpen=true 会把内容移入 Popup 根；
                    // 静态采集用带浮层边框的容器包裹闭合态 CommandBar，确保直接落入槽位可视树。
                    var bar = new CommandBar
                    {
                        IsOpen = false,
                        DefaultLabelPosition = CommandBarDefaultLabelPosition.Collapsed,
                        HorizontalAlignment = HorizontalAlignment.Stretch,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    bar.PrimaryCommands.Add(new AppBarButton
                    {
                        Label = "Copy",
                        Icon = new SymbolIcon(Symbol.Copy),
                    });
                    bar.PrimaryCommands.Add(new AppBarButton
                    {
                        Label = "Cut",
                        Icon = new SymbolIcon(Symbol.Cut),
                    });
                    bar.PrimaryCommands.Add(new AppBarSeparator());
                    bar.PrimaryCommands.Add(new AppBarButton
                    {
                        Label = "More",
                        Icon = new SymbolIcon(Symbol.More),
                    });
                    var surface = (Border)XamlReader.Load(
                        @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                 Width=""280"" Height=""48"" CornerRadius=""8"" BorderThickness=""1""
                                 Background=""{ThemeResource FlyoutPresenterBackground}""
                                 BorderBrush=""{ThemeResource FlyoutBorderThemeBrush}""
                                 HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>");
                    surface.Child = bar;
                    element = surface;
                    return true;
                }

            case "AppBarButton":
                element = new AppBarButton
                {
                    Label = "Save",
                    Icon = new SymbolIcon(Symbol.Save),
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "AppBarToggleButton":
                element = new AppBarToggleButton
                {
                    Label = "Bold",
                    Icon = new SymbolIcon(Symbol.Bold),
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "AppBarSeparator":
                element = new AppBarSeparator
                {
                    Height = 40,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "SwipeControl":
                {
                    var swipe = new SwipeControl
                    {
                        Width = 260,
                        Content = (FrameworkElement)XamlReader.Load(
                            @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                     Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                     Padding=""12"">
                                 <TextBlock Text=""Swipe me""/>
                             </Border>"),
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    var leftItems = new SwipeItems();
                    leftItems.Add(new SwipeItem
                    {
                        Text = "Delete",
                        IconSource = new SymbolIconSource { Symbol = Symbol.Delete },
                        BehaviorOnInvoked = SwipeBehaviorOnInvoked.Close,
                    });
                    swipe.LeftItems = leftItems;
                    element = swipe;
                    return true;
                }

            case "RefreshContainer":
                element = new RefreshContainer
                {
                    Width = 260,
                    Height = 160,
                    Content = new TextBlock { Text = "Pull to refresh" },
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "AnnotatedScrollBar":
                element = new AnnotatedScrollBar
                {
                    Width = 16,
                    Height = 160,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "ItemsView":
                element = new ItemsView
                {
                    Width = 260,
                    Height = 160,
                    ItemsSource = new[] { "Item 1", "Item 2", "Item 3", "Item 4" },
                    SelectionMode = ItemsViewSelectionMode.Single,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            // ------------------------------------------------------------------
            // 第四批：按钮与切换类补充（4）
            // ------------------------------------------------------------------

            case "HyperlinkButton":
                element = new HyperlinkButton
                {
                    Content = "HyperlinkButton",
                    Width = 120,
                    Height = 32,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "RepeatButton":
                element = new RepeatButton
                {
                    Content = "RepeatButton",
                    Width = 120,
                    Height = 32,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "DropDownButton":
                element = new DropDownButton
                {
                    Content = "DropDownButton",
                    Width = 120,
                    Height = 32,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "ToggleSplitButton":
                element = new ToggleSplitButton
                {
                    Content = "ToggleSplitButton",
                    Width = 120,
                    Height = 32,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            // ------------------------------------------------------------------
            // 第五批：输入与日期类补充（3）
            // ------------------------------------------------------------------

            case "PasswordBox":
                element = new PasswordBox
                {
                    Password = "Password",
                    Width = 200,
                    Height = 32,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "DatePicker":
                // 非打包宿主上 `DatePicker.Language` 对列序与格式化语言**无效**（实测 en-US / fr-FR
                // 均渲染成宿主的 zh-CN：列序年-月-日、`{month.full}` 输出「4月」），因此这里：
                // 1) 显式声明 zh-CN，与宿主实际渲染保持一致；
                // 2) 月/日改用数字格式，把文案钉死为与语言无关的 `2024 / 04 / 15`；
                // 3) 宽度取 360：240 时 zh-CN 列宽会把「日」列压到 24px，文字被裁成空白列，
                //    参考图会退化成一个无意义的形态（旧图即如此）。
                element = new DatePicker
                {
                    Language = "zh-CN",
                    CalendarIdentifier = "GregorianCalendar",
                    MonthFormat = "{month.integer(2)}",
                    DayFormat = "{day.integer(2)}",
                    YearFormat = "{year.full}",
                    SelectedDate = new DateTimeOffset(new DateTime(2024, 4, 15)),
                    Width = 360,
                    Height = 32,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "CalendarDatePicker":
                element = new CalendarDatePicker
                {
                    Date = new DateTimeOffset(new DateTime(2024, 4, 15)),
                    DateFormat = "{year.full}-{month.integer(2)}-{day.integer(2)}",
                    PlaceholderText = "Select a date",
                    Width = 200,
                    Height = 32,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            // ------------------------------------------------------------------
            // 第七批：Windows Community Toolkit 8.x 基础布局与输入类社区控件（9）
            // ------------------------------------------------------------------

            case "WrapPanel":
                {
                    var wrap = new WrapPanel
                    {
                        Width = 240,
                        HorizontalSpacing = 8,
                        VerticalSpacing = 8,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    foreach (var label in new[] { "Alpha", "Beta", "Gamma", "Delta" })
                    {
                        var chip = (Border)XamlReader.Load(
                            $@"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                      Width=""72"" Height=""28"" CornerRadius=""4"" BorderThickness=""1""
                                      Background=""{{ThemeResource CardBackgroundFillColorDefaultBrush}}""
                                      BorderBrush=""{{ThemeResource CardStrokeColorDefaultBrush}}"">
                                  <TextBlock Text=""{label}"" FontSize=""13""
                                             HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>
                              </Border>");
                        wrap.Children.Add(chip);
                    }
                    element = wrap;
                    return true;
                }

            case "StaggeredPanel":
                {
                    var panel = new StaggeredPanel
                    {
                        Width = 240,
                        Height = 140,
                        DesiredColumnWidth = 108,
                        ColumnSpacing = 8,
                        RowSpacing = 8,
                        Padding = new Thickness(8),
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    foreach (var h in new[] { 48, 32, 40, 52 })
                    {
                        var tile = (Border)XamlReader.Load(
                            $@"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                      Height=""{h}"" CornerRadius=""4"" BorderThickness=""1""
                                      Background=""{{ThemeResource CardBackgroundFillColorDefaultBrush}}""
                                      BorderBrush=""{{ThemeResource CardStrokeColorDefaultBrush}}""/>");
                        panel.Children.Add(tile);
                    }
                    element = panel;
                    return true;
                }

            case "TokenizingTextBox":
                {
                    var tokenBox = new TokenizingTextBox
                    {
                        Width = 260,
                        PlaceholderText = "Add tag",
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    tokenBox.AddTokenItem("Rust", true);
                    tokenBox.AddTokenItem("WinUI", true);
                    element = tokenBox;
                    return true;
                }

            case "RangeSelector":
                element = new RangeSelector
                {
                    Minimum = 0,
                    Maximum = 100,
                    RangeStart = 25,
                    RangeEnd = 75,
                    Width = 200,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "RadialGauge":
                element = new RadialGauge
                {
                    Minimum = 0,
                    Maximum = 100,
                    Value = 65,
                    Unit = "%",
                    IsInteractive = false,
                    Width = 160,
                    Height = 160,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "HeaderedContentControl":
                element = new HeaderedContentControl
                {
                    Header = "Header",
                    Content = new TextBlock { Text = "Content" },
                    Width = 220,
                    Height = 100,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "GridSplitter":
                {
                    var grid = new Grid
                    {
                        Width = 240,
                        Height = 120,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                    grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(12) });
                    grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });

                    var leftPane = (Border)XamlReader.Load(
                        @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                  CornerRadius=""4"" BorderThickness=""1""
                                  Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                  BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}"">
                              <TextBlock Text=""Left"" HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>
                          </Border>");
                    Grid.SetColumn(leftPane, 0);
                    grid.Children.Add(leftPane);

                    var splitter = new GridSplitter
                    {
                        Width = 12,
                        ResizeBehavior = GridSplitter.GridResizeBehavior.BasedOnAlignment,
                        ResizeDirection = GridSplitter.GridResizeDirection.Columns,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Stretch,
                    };
                    Grid.SetColumn(splitter, 1);
                    grid.Children.Add(splitter);

                    var rightPane = (Border)XamlReader.Load(
                        @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                  CornerRadius=""4"" BorderThickness=""1""
                                  Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                  BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}"">
                              <TextBlock Text=""Right"" HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>
                          </Border>");
                    Grid.SetColumn(rightPane, 2);
                    grid.Children.Add(rightPane);

                    element = grid;
                    return true;
                }

            case "Shimmer":
                // 静态采集关闭扫光动画（IsActive = false），确保每次截屏得到确定性底面像素。
                element = new Shimmer
                {
                    Width = 220,
                    Height = 32,
                    CornerRadius = new CornerRadius(4),
                    IsActive = false,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "ColorPalette":
                {
                    // 使用 WCT 8.x ColorPicker 的调色板模式作为 ColorSwatch / ColorPalette 真源，
                    // 仅展示 5×2 固定色板网格，关闭光谱与文本通道输入以保持视图聚焦。
                    var palettePicker = new CommunityToolkit.WinUI.Controls.ColorPicker
                    {
                        Width = 260,
                        Language = "en-US",
                        Color = Color.FromArgb(255, 0, 95, 184),
                        IsColorPaletteVisible = true,
                        CustomPaletteColumnCount = 5,
                        ShowAccentColors = false,
                        IsColorSpectrumVisible = false,
                        IsColorSliderVisible = false,
                        IsColorChannelTextInputVisible = false,
                        IsHexInputVisible = false,
                        IsAlphaEnabled = false,
                        IsAlphaSliderVisible = false,
                        IsAlphaTextInputVisible = false,
                        IsMoreButtonVisible = false,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    foreach (var swatch in new[]
                    {
                        Color.FromArgb(255, 0, 95, 184),
                        Color.FromArgb(255, 79, 70, 229),
                        Color.FromArgb(255, 124, 58, 237),
                        Color.FromArgb(255, 16, 124, 16),
                        Color.FromArgb(255, 0, 130, 114),
                        Color.FromArgb(255, 202, 80, 16),
                        Color.FromArgb(255, 196, 43, 28),
                        Color.FromArgb(255, 195, 0, 82),
                        Color.FromArgb(255, 0, 120, 212),
                        Color.FromArgb(255, 92, 107, 192),
                    })
                    {
                        palettePicker.CustomPaletteColors.Add(swatch);
                    }
                    element = palettePicker;
                    return true;
                }

            // ------------------------------------------------------------------
            // 第八批：社区复合控件（3）
            // ------------------------------------------------------------------

            case "ImageCropper":
                // 使用纯内存生成的确定性 280x180 WriteableBitmap，避免任何外部文件或网络依赖。
                element = new ImageCropper
                {
                    Width = 280,
                    Height = 180,
                    CropShape = CropShape.Rectangular,
                    ThumbPlacement = ThumbPlacement.All,
                    Source = CreateDeterministicImageSource(280, 180),
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "TableView":
                // 使用 WinUI.TableView 行选区 + 水平网格线模式，与 Rust 侧 emit_table 配方 1:1 对齐。
                element = CreateTableViewReference(
                    TableViewGridLinesVisibility.Horizontal,
                    TableViewSelectionUnit.Row);
                return true;

            case "DataGrid":
                // CommunityToolkit.WinUI.UI.Controls.DataGrid 仅停留在 WCT 7.1.2（net5.0 / WindowsAppSDK 1.0），
                // WCT 8.x 未发布兼容 .NET 8 / WindowsAppSDK 1.8 的 DataGrid 包；
                // 因此使用原生 WinUI 3 数据表控件 WinUI.TableView（单元格选区 + 全网格线模式）作为真机参考载体。
                element = CreateTableViewReference(
                    TableViewGridLinesVisibility.All,
                    TableViewSelectionUnit.Cell);
                return true;

            // ------------------------------------------------------------------
            // T1 第一批：WinUI 3 官方基础布局容器（7）
            // ------------------------------------------------------------------

            case "Grid":
                {
                    // Mirror: Grid 220x88, RowSpacing=4, ColumnSpacing=4, Rows=[Auto,*], Cols=[48,*,Auto],
                    // 4 Card tiles (CornerRadius=4, BorderThickness=1, 12px centered): (0,0) "A", (0,1,ColSpan=2) "Span 2", (1,0,ColSpan=2) "Main", (1,2) "End"
                    var grid = new Grid
                    {
                        Width = 220,
                        Height = 88,
                        RowSpacing = 4,
                        ColumnSpacing = 4,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
                    grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
                    grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(48) });
                    grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                    grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

                    var cellA = CreateThemedCardTile("A");
                    Grid.SetRow(cellA, 0);
                    Grid.SetColumn(cellA, 0);
                    grid.Children.Add(cellA);

                    var cellSpan2 = CreateThemedCardTile("Span 2");
                    Grid.SetRow(cellSpan2, 0);
                    Grid.SetColumn(cellSpan2, 1);
                    Grid.SetColumnSpan(cellSpan2, 2);
                    grid.Children.Add(cellSpan2);

                    var cellMain = CreateThemedCardTile("Main");
                    Grid.SetRow(cellMain, 1);
                    Grid.SetColumn(cellMain, 0);
                    Grid.SetColumnSpan(cellMain, 2);
                    grid.Children.Add(cellMain);

                    var cellEnd = CreateThemedCardTile("End");
                    Grid.SetRow(cellEnd, 1);
                    Grid.SetColumn(cellEnd, 2);
                    grid.Children.Add(cellEnd);

                    element = grid;
                    return true;
                }

            case "Canvas":
                {
                    // Mirror: Canvas inside 220x88 Card Border (CornerRadius=4, BorderThickness=1),
                    // 3 positioned Card tiles (68x28, 12px centered): TopLeft(8,8), Center(80,30), Bottom(144,52)
                    var canvas = new Canvas();

                    var topLeft = CreateThemedCardTile("TopLeft", width: 68, height: 28);
                    Canvas.SetLeft(topLeft, 8);
                    Canvas.SetTop(topLeft, 8);
                    canvas.Children.Add(topLeft);

                    var center = CreateThemedCardTile("Center", width: 68, height: 28);
                    Canvas.SetLeft(center, 80);
                    Canvas.SetTop(center, 30);
                    canvas.Children.Add(center);

                    var bottom = CreateThemedCardTile("Bottom", width: 68, height: 28);
                    Canvas.SetLeft(bottom, 144);
                    Canvas.SetTop(bottom, 52);
                    canvas.Children.Add(bottom);

                    var frame = (Border)XamlReader.Load(
                        @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                 Width=""220"" Height=""88"" CornerRadius=""4"" BorderThickness=""1""
                                 Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                 BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}""
                                 HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>");
                    frame.Child = canvas;
                    element = frame;
                    return true;
                }

            case "RelativePanel":
                {
                    // Mirror: RelativePanel 220x88, Padding=6, Card Surface (CornerRadius=4, BorderThickness=1),
                    // 3 Card tiles: Anchor(64x28), RightOf(72x28, Margin=6,0,0,0), Below(142x28, Margin=0,6,0,0)
                    var panel = (RelativePanel)XamlReader.Load(
                        @"<RelativePanel xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                         Width=""220"" Height=""88"" Padding=""6""
                                         CornerRadius=""4"" BorderThickness=""1""
                                         Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                         BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}""
                                         HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>");

                    var anchor = CreateThemedCardTile("Anchor", width: 64, height: 28);
                    panel.Children.Add(anchor);

                    var rightOf = CreateThemedCardTile("RightOf", width: 72, height: 28);
                    rightOf.Margin = new Thickness(6, 0, 0, 0);
                    RelativePanel.SetRightOf(rightOf, anchor);
                    panel.Children.Add(rightOf);

                    var below = CreateThemedCardTile("Below", width: 142, height: 28);
                    below.Margin = new Thickness(0, 6, 0, 0);
                    RelativePanel.SetBelow(below, anchor);
                    panel.Children.Add(below);

                    element = panel;
                    return true;
                }

            case "VariableSizedWrapGrid":
                {
                    // Mirror: VariableSizedWrapGrid 220x88, ItemWidth=52, ItemHeight=40, Orientation=Horizontal, MaximumRowsOrColumns=4,
                    // 4 Margin(1) Card tiles (12px centered): Wide(2x1), Tall(1x2), 1x1(1x1), Span(2x1)
                    var wrapGrid = new VariableSizedWrapGrid
                    {
                        Width = 220,
                        Height = 88,
                        ItemWidth = 52,
                        ItemHeight = 40,
                        Orientation = Orientation.Horizontal,
                        MaximumRowsOrColumns = 4,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };

                    var wide = CreateThemedCardTile("Wide");
                    wide.Margin = new Thickness(1);
                    VariableSizedWrapGrid.SetColumnSpan(wide, 2);
                    VariableSizedWrapGrid.SetRowSpan(wide, 1);
                    wrapGrid.Children.Add(wide);

                    var tall = CreateThemedCardTile("Tall");
                    tall.Margin = new Thickness(1);
                    VariableSizedWrapGrid.SetColumnSpan(tall, 1);
                    VariableSizedWrapGrid.SetRowSpan(tall, 2);
                    wrapGrid.Children.Add(tall);

                    var single = CreateThemedCardTile("1x1");
                    single.Margin = new Thickness(1);
                    VariableSizedWrapGrid.SetColumnSpan(single, 1);
                    VariableSizedWrapGrid.SetRowSpan(single, 1);
                    wrapGrid.Children.Add(single);

                    var span = CreateThemedCardTile("Span");
                    span.Margin = new Thickness(1);
                    VariableSizedWrapGrid.SetColumnSpan(span, 2);
                    VariableSizedWrapGrid.SetRowSpan(span, 1);
                    wrapGrid.Children.Add(span);

                    element = wrapGrid;
                    return true;
                }

            case "Viewbox":
                {
                    // Mirror: 180x72 Card Border (CornerRadius=4, BorderThickness=1) containing Viewbox (Stretch=Uniform)
                    // with 90x36 Card Border child displaying centered "Scaled" (12px)
                    var frame = (Border)XamlReader.Load(
                        @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                 Width=""180"" Height=""72"" CornerRadius=""4"" BorderThickness=""1""
                                 Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                 BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}""
                                 HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>");
                    frame.Child = new Viewbox
                    {
                        Stretch = Stretch.Uniform,
                        Child = CreateThemedCardTile("Scaled", width: 90, height: 36),
                    };
                    element = frame;
                    return true;
                }

            case "ContentPresenter":
                // Mirror: ContentPresenter 200x44, Padding=12,8,12,8, CornerRadius=4, BorderThickness=1,
                // CardBackground/CardStroke, Left/Center alignment, Content=TextBlock "Presented Content" (14px)
                element = (FrameworkElement)XamlReader.Load(
                    @"<ContentPresenter xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                        Width=""200"" Height=""44"" Padding=""12,8,12,8""
                                        CornerRadius=""4"" BorderThickness=""1""
                                        Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                        BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}""
                                        HorizontalAlignment=""Center"" VerticalAlignment=""Center""
                                        HorizontalContentAlignment=""Left"" VerticalContentAlignment=""Center"">
                          <TextBlock Text=""Presented Content"" FontSize=""14""/>
                      </ContentPresenter>");
                return true;

            case "TwoPaneView":
                // Mirror: TwoPaneView 240x88, WideModeConfiguration=LeftRight, MinWideModeWidth=160,
                // Pane1Length=116, Pane2Length=*, Pane1="Pane 1" & Pane2="Pane 2" (Card Border, CornerRadius=4, Padding=8)
                element = new TwoPaneView
                {
                    Width = 240,
                    Height = 88,
                    WideModeConfiguration = TwoPaneViewWideModeConfiguration.LeftRight,
                    MinWideModeWidth = 160,
                    Pane1Length = new GridLength(116),
                    Pane2Length = new GridLength(1, GridUnitType.Star),
                    Pane1 = CreateThemedCardTile("Pane 1", padding: "8"),
                    Pane2 = CreateThemedCardTile("Pane 2", padding: "8"),
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            // ------------------------------------------------------------------
            // T1 第二批：WinUI 3 官方文本、输入与图标控件（8）
            // ------------------------------------------------------------------

            case "TextBlock":
                // Mirror: TextBlock 180x28, Text="Fluent TextBlock sample", FontSize=14, VerticalAlignment=Center
                element = new TextBlock
                {
                    Width = 180,
                    Height = 28,
                    Text = "Fluent TextBlock sample",
                    FontSize = 14,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "RichTextBlockOverflow":
                {
                    // Mirror: Grid 220x56, ColumnSpacing=8, 2 equal Star columns;
                    // Col 0 RichTextBlock (FontSize=14, Wrap) -> OverflowContentTarget = Col 1 RichTextBlockOverflow,
                    // Text="Column 1 flow continues cleanly into the linked overflow column for parity."
                    var grid = new Grid
                    {
                        Width = 220,
                        Height = 56,
                        ColumnSpacing = 8,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                    grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });

                    var overflow = new RichTextBlockOverflow();
                    var primary = new RichTextBlock
                    {
                        FontSize = 14,
                        TextWrapping = TextWrapping.Wrap,
                        OverflowContentTarget = overflow,
                    };
                    var paragraph = new Paragraph();
                    paragraph.Inlines.Add(new Run
                    {
                        Text = "Column 1 flow continues cleanly into the linked overflow column for parity.",
                    });
                    primary.Blocks.Add(paragraph);

                    Grid.SetColumn(primary, 0);
                    Grid.SetColumn(overflow, 1);
                    grid.Children.Add(primary);
                    grid.Children.Add(overflow);

                    element = grid;
                    return true;
                }

            case "RadioButtons":
                {
                    // Mirror: RadioButtons Width=180, Header="Options", Items=["Option A", "Option B", "Option C"], SelectedIndex=0
                    var radioButtons = new RadioButtons
                    {
                        Width = 180,
                        Header = "Options",
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    radioButtons.Items.Add("Option A");
                    radioButtons.Items.Add("Option B");
                    radioButtons.Items.Add("Option C");
                    radioButtons.SelectedIndex = 0;
                    element = radioButtons;
                    return true;
                }

            case "AppBarElementContainer":
                // Mirror: AppBarElementContainer 160x40, Content=Card Border (CornerRadius=4, BorderThickness=1, Padding=10,6) + TextBlock "Status: Ready" (12px)
                element = new AppBarElementContainer
                {
                    Width = 160,
                    Height = 40,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                    HorizontalContentAlignment = HorizontalAlignment.Stretch,
                    VerticalContentAlignment = VerticalAlignment.Stretch,
                    Content = CreateThemedCardTile("Status: Ready", padding: "10,6", fontSize: 12),
                };
                return true;

            case "SymbolIcon":
                // Mirror: SymbolIcon 32x32, Symbol=Symbol.Setting
                element = new SymbolIcon
                {
                    Symbol = Symbol.Setting,
                    Width = 32,
                    Height = 32,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "BitmapIcon":
                // Mirror: BitmapIcon 32x32, ShowAsMonochrome=true, UriSource=deterministic 32x32 PNG in temp path
                element = new BitmapIcon
                {
                    Width = 32,
                    Height = 32,
                    ShowAsMonochrome = true,
                    UriSource = EnsureDeterministicBitmapIconPng(32, 32),
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "PathIcon":
                // Mirror: PathIcon 32x32, Data="M 16,3 L 29,16 L 16,29 L 3,16 Z" (diamond PathGeometry)
                element = (PathIcon)XamlReader.Load(
                    @"<PathIcon xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                Width=""32"" Height=""32""
                                Data=""M 16,3 L 29,16 L 16,29 L 3,16 Z""
                                HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>");
                return true;

            case "ImageIcon":
                // Mirror: ImageIcon 32x32, Source=CreateDeterministicImageSource(32, 32)
                element = new ImageIcon
                {
                    Width = 32,
                    Height = 32,
                    Source = CreateDeterministicImageSource(32, 32),
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            // ------------------------------------------------------------------
            // T1 第三批：WinUI 3 官方集合、滚动、导航与浮层控件（7）
            // ------------------------------------------------------------------

            case "ItemsControl":
                {
                    // Mirror: Border 200x88 (CardBackground/CardBorder, CornerRadius=4, BorderThickness=1, Padding=8,4)
                    // wrapping ItemsControl with ItemsSource=["Item 1", "Item 2", "Item 3"]
                    var itemsControl = new ItemsControl
                    {
                        ItemsSource = new[] { "Item 1", "Item 2", "Item 3" },
                    };
                    var surface = (Border)XamlReader.Load(
                        @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                  Width=""200"" Height=""88"" CornerRadius=""4"" BorderThickness=""1""
                                  Padding=""8,4""
                                  Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                  BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}""
                                  HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>");
                    surface.Child = itemsControl;
                    element = surface;
                    return true;
                }

            case "ItemsRepeater":
                {
                    // Mirror: Container 200x92 hosting ItemsRepeater (StackLayout Spacing=4,
                    // ItemsSource=["Repeater 1", "Repeater 2", "Repeater 3"],
                    // ItemTemplate=Card Border CornerRadius=4 BorderThickness=1 Padding=8,4 + TextBlock)
                    var itemTemplate = (DataTemplate)XamlReader.Load(
                        @"<DataTemplate xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation"">
                              <Border CornerRadius=""4"" BorderThickness=""1"" Padding=""8,4""
                                      Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                      BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}"">
                                  <TextBlock Text=""{Binding}"" FontSize=""12""/>
                              </Border>
                          </DataTemplate>");
                    var repeater = new ItemsRepeater
                    {
                        Layout = new StackLayout { Spacing = 4 },
                        ItemsSource = new[] { "Repeater 1", "Repeater 2", "Repeater 3" },
                        ItemTemplate = itemTemplate,
                    };
                    element = new Border
                    {
                        Width = 200,
                        Height = 92,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                        Child = repeater,
                    };
                    return true;
                }

            case "SemanticZoom":
                {
                    // Mirror: SemanticZoom 200x92, IsZoomedInViewActive=true,
                    // ZoomedInView=ListView (Header="Group A", ItemsSource=["Alpha", "Beta"]),
                    // ZoomedOutView=ListView (ItemsSource=["Group A"])
                    element = new SemanticZoom
                    {
                        Width = 200,
                        Height = 92,
                        IsZoomedInViewActive = true,
                        ZoomedInView = new ListView
                        {
                            Header = "Group A",
                            ItemsSource = new[] { "Alpha", "Beta" },
                        },
                        ZoomedOutView = new ListView
                        {
                            ItemsSource = new[] { "Group A" },
                        },
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    return true;
                }

            case "ScrollViewer":
                {
                    // Mirror: ScrollViewer 200x88, VerticalScrollBarVisibility=Visible,
                    // CardBackground/CardBorder, CornerRadius=4, BorderThickness=1, Padding=8,4,
                    // Content=StackPanel with 4 TextBlocks ("Row 1".."Row 4", FontSize=14)
                    var scrollViewer = (ScrollViewer)XamlReader.Load(
                        @"<ScrollViewer xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                        Width=""200"" Height=""88""
                                        VerticalScrollBarVisibility=""Visible""
                                        CornerRadius=""4"" BorderThickness=""1"" Padding=""8,4""
                                        Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                        BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}""
                                        HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>");
                    var inner = new StackPanel { Spacing = 4 };
                    inner.Children.Add(new TextBlock { Text = "Row 1", FontSize = 14 });
                    inner.Children.Add(new TextBlock { Text = "Row 2", FontSize = 14 });
                    inner.Children.Add(new TextBlock { Text = "Row 3", FontSize = 14 });
                    inner.Children.Add(new TextBlock { Text = "Row 4", FontSize = 14 });
                    scrollViewer.Content = inner;
                    element = scrollViewer;
                    return true;
                }

            case "ScrollPresenter":
                {
                    // Mirror: Border 200x84 (CardBackground/CardBorder, CornerRadius=4, BorderThickness=1, Padding=8,4)
                    // wrapping ScrollPresenter with StackPanel ("Viewport Row 1", "Viewport Row 2", "Viewport Row 3")
                    var inner = new StackPanel { Spacing = 4 };
                    inner.Children.Add(new TextBlock { Text = "Viewport Row 1", FontSize = 14 });
                    inner.Children.Add(new TextBlock { Text = "Viewport Row 2", FontSize = 14 });
                    inner.Children.Add(new TextBlock { Text = "Viewport Row 3", FontSize = 14 });
                    var presenter = new Microsoft.UI.Xaml.Controls.Primitives.ScrollPresenter
                    {
                        Content = inner,
                    };
                    var surface = (Border)XamlReader.Load(
                        @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                  Width=""200"" Height=""84"" CornerRadius=""4"" BorderThickness=""1""
                                  Padding=""8,4""
                                  Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                  BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}""
                                  HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>");
                    surface.Child = presenter;
                    element = surface;
                    return true;
                }

            case "Frame":
                {
                    // Mirror: Frame 220x88, Content=Card Border (CornerRadius=4, BorderThickness=1, Padding=10,8)
                    // with StackPanel ("Home Page" 14px SemiBold + "Navigation Frame Content" 12px)
                    var pageContent = (Border)XamlReader.Load(
                        @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                  CornerRadius=""4"" BorderThickness=""1"" Padding=""10,8""
                                  Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                  BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}"">
                              <StackPanel Spacing=""4"">
                                  <TextBlock Text=""Home Page"" FontSize=""14"" FontWeight=""SemiBold""
                                             Foreground=""{ThemeResource TextFillColorPrimaryBrush}""/>
                                  <TextBlock Text=""Navigation Frame Content"" FontSize=""12""
                                             Foreground=""{ThemeResource TextFillColorSecondaryBrush}""/>
                              </StackPanel>
                          </Border>");
                    element = new Frame
                    {
                        Width = 220,
                        Height = 88,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                        HorizontalContentAlignment = HorizontalAlignment.Stretch,
                        VerticalContentAlignment = VerticalAlignment.Stretch,
                        Content = pageContent,
                    };
                    return true;
                }

            case "Popup":
                // Mirror: Popup 200x68 static surface (CornerRadius=8, BorderThickness=1, Padding=12,10,
                // FlyoutPresenterBackground/FlyoutBorderThemeBrush),
                // StackPanel ("Popup Surface" 14px SemiBold + "Unanchored overlay" 12px)
                // Microsoft.UI.Xaml.Controls.Primitives.Popup 弹出层挂在顶层 Popup 根，RenderTargetBitmap 无法直接截取；
                // 遵循 TeachingTip / ContentDialog / Flyout 惯例，使用官方 Flyout 主题资源构造等值静态呈现表面。
                element = (FrameworkElement)XamlReader.Load(
                    @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                             Width=""200"" Height=""68"" CornerRadius=""8"" BorderThickness=""1""
                             Background=""{ThemeResource FlyoutPresenterBackground}""
                             BorderBrush=""{ThemeResource FlyoutBorderThemeBrush}""
                             Padding=""12,10"" HorizontalAlignment=""Center"" VerticalAlignment=""Center"">
                         <StackPanel Spacing=""4"">
                             <TextBlock Text=""Popup Surface"" FontSize=""14"" FontWeight=""SemiBold""
                                        Foreground=""{ThemeResource TextFillColorPrimaryBrush}""/>
                             <TextBlock Text=""Unanchored overlay"" FontSize=""12""
                                        Foreground=""{ThemeResource TextFillColorSecondaryBrush}""/>
                         </StackPanel>
                     </Border>");
                return true;

            // ------------------------------------------------------------------
            // T1 第四批：WinUI 3 官方媒体、动效与视差收官控件（5）
            // ------------------------------------------------------------------

            case "MediaTransportControls":
                {
                    // Mirror: Border 240x80 (CardBackground/CardBorder, CornerRadius=4, BorderThickness=1)
                    // wrapping MediaTransportControls (IsCompact=true, IsVolumeButtonVisible=true, IsFullWindowButtonVisible=true)
                    var transport = new MediaTransportControls
                    {
                        IsCompact = true,
                        IsVolumeButtonVisible = true,
                            HorizontalAlignment = HorizontalAlignment.Stretch,
                        VerticalAlignment = VerticalAlignment.Stretch,
                    };
                    var surface = (Border)XamlReader.Load(
                        @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                  Width=""240"" Height=""80"" CornerRadius=""4"" BorderThickness=""1""
                                  Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                  BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}""
                                  HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>");
                    surface.Child = transport;
                    element = surface;
                    return true;
                }

            case "MediaPlayerElement":
                // Mirror: MediaPlayerElement 240x112, AreTransportControlsEnabled=true,
                // PosterSource=CreateDeterministicImageSource(240, 112)
                element = new MediaPlayerElement
                {
                    Width = 240,
                    Height = 112,
                    AreTransportControlsEnabled = true,
                    PosterSource = CreateDeterministicImageSource(240, 112),
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "AnimatedIcon":
                // Mirror: AnimatedIcon 32x32, Source=AnimatedGlobalNavigationButtonVisualSource,
                // FallbackIconSource=SymbolIconSource(Symbol.GlobalNavigationButton)
                element = new AnimatedIcon
                {
                    Width = 32,
                    Height = 32,
                    Source = new Microsoft.UI.Xaml.Controls.AnimatedVisuals.AnimatedGlobalNavigationButtonVisualSource(),
                    FallbackIconSource = new SymbolIconSource { Symbol = Symbol.GlobalNavigationButton },
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "AnimatedVisualPlayer":
                {
                    // Mirror: Border 160x72 (CardBackground/CardBorder, CornerRadius=4, BorderThickness=1)
                    // wrapping AnimatedVisualPlayer (AutoPlay=false, Source=AnimatedSettingsVisualSource)
                    var player = new AnimatedVisualPlayer
                    {
                        Width = 40,
                        Height = 40,
                        AutoPlay = false,
                        Source = new Microsoft.UI.Xaml.Controls.AnimatedVisuals.AnimatedSettingsVisualSource(),
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    var surface = (Border)XamlReader.Load(
                        @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                  Width=""160"" Height=""72"" CornerRadius=""4"" BorderThickness=""1""
                                  Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                  BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}""
                                  HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>");
                    surface.Child = player;
                    element = surface;
                    return true;
                }

            case "ParallaxView":
                {
                    // Mirror: ParallaxView 200x84, VerticalShift=16,
                    // Child=Card Border (CornerRadius=4, BorderThickness=1, Padding=10,8) + TextBlock "Parallax Layer" (14px)
                    var layer = (Border)XamlReader.Load(
                        @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                  CornerRadius=""4"" BorderThickness=""1"" Padding=""10,8""
                                  Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                  BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}"">
                              <TextBlock Text=""Parallax Layer"" FontSize=""14""
                                         Foreground=""{ThemeResource TextFillColorPrimaryBrush}""
                                         HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>
                          </Border>");
                    element = new ParallaxView
                    {
                        Width = 200,
                        Height = 84,
                        VerticalShift = 16,
                        Child = layer,
                        HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    return true;
                }

            case "TextParity":
                // 纯文本对齐基准载体：固定 260x48 DIP 容器，由 TryApplyState 注入具体文本样本。
                element = new Border
                {
                    Width = 260,
                    Height = 48,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;

            case "MarkdownTextBlock":
            {
                // Mirror: 240x88, Markdown "# Heading\n\nBody text with **bold**."
                var md = new CommunityToolkit.WinUI.Controls.MarkdownTextBlock
                {
                    Width = 240,
                    Height = 88,
                    Text = "# Heading\n\nBody text with **bold**.",
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                element = md;
                return true;
            }
            case "UniformGrid":
            {
                // Mirror: 200x84, 2x2 UniformGrid, RowSpacing=6, ColumnSpacing=6, cells A..D.
                var ug = new CommunityToolkit.WinUI.Controls.UniformGrid
                {
                    Width = 200,
                    Height = 84,
                    Rows = 2,
                    Columns = 2,
                    RowSpacing = 6,
                    ColumnSpacing = 6,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                foreach (var lbl in new[] { "A", "B", "C", "D" })
                {
                    var cell = (Border)XamlReader.Load(
                        $@"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                  CornerRadius=""4"" BorderThickness=""1""
                                  Background=""{{ThemeResource CardBackgroundFillColorDefaultBrush}}""
                                  BorderBrush=""{{ThemeResource CardStrokeColorDefaultBrush}}"">
                              <TextBlock Text=""{lbl}"" FontSize=""12""
                                         HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>
                          </Border>");
                    ug.Children.Add(cell);
                }
                element = ug;
                return true;
            }
            case "ConstrainedBox":
            {
                // Mirror: 180x90 container with 16:9 AspectRatio constrained inner card ("16:9").
                var cb = new CommunityToolkit.WinUI.Controls.ConstrainedBox
                {
                    Width = 180,
                    Height = 90,
                    AspectRatio = new CommunityToolkit.WinUI.Controls.AspectRatio(16, 9),
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                    Content = (Border)XamlReader.Load(
                        @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                  CornerRadius=""4"" BorderThickness=""1""
                                  Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                  BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}"">
                              <TextBlock Text=""16:9"" FontSize=""12""
                                         HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>
                          </Border>"),
                };
                element = cb;
                return true;
            }
            case "DockPanel":
            {
                // Mirror: 220x92 DockPanel, HorizontalSpacing=4, VerticalSpacing=4, Top(24)+Left(64)+Fill.
                var dp = new CommunityToolkit.WinUI.Controls.DockPanel
                {
                    Width = 220,
                    Height = 92,
                    HorizontalSpacing = 4,
                    VerticalSpacing = 4,
                    LastChildFill = true,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                var topCard = (Border)XamlReader.Load(
                    @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                              Height=""24"" CornerRadius=""4"" BorderThickness=""1""
                              Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                              BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}"">
                          <TextBlock Text=""Top"" FontSize=""12""
                                     HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>
                      </Border>");
                CommunityToolkit.WinUI.Controls.DockPanel.SetDock(topCard, CommunityToolkit.WinUI.Controls.Dock.Top);
                var leftCard = (Border)XamlReader.Load(
                    @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                              Width=""64"" CornerRadius=""4"" BorderThickness=""1""
                              Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                              BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}"">
                          <TextBlock Text=""Left"" FontSize=""12""
                                     HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>
                      </Border>");
                CommunityToolkit.WinUI.Controls.DockPanel.SetDock(leftCard, CommunityToolkit.WinUI.Controls.Dock.Left);
                var fillCard = (Border)XamlReader.Load(
                    @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                              CornerRadius=""4"" BorderThickness=""1""
                              Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                              BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}"">
                          <TextBlock Text=""Fill"" FontSize=""12""
                                     HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>
                      </Border>");
                dp.Children.Add(topCard);
                dp.Children.Add(leftCard);
                dp.Children.Add(fillCard);
                element = dp;
                return true;
            }
            case "SwitchPresenter":
            {
                // Mirror: 180x48 SwitchPresenter with Value="Ready" matching "Case: Ready" card.
                var sp = new CommunityToolkit.WinUI.Controls.SwitchPresenter
                {
                    Width = 180,
                    Height = 48,
                    Value = "Ready",
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                sp.SwitchCases = new CommunityToolkit.WinUI.Controls.CaseCollection
                {
                    new CommunityToolkit.WinUI.Controls.Case
                    {
                        Value = "Loading",
                        Content = new TextBlock { Text = "Loading..." },
                    },
                    new CommunityToolkit.WinUI.Controls.Case
                    {
                        Value = "Ready",
                        Content = (Border)XamlReader.Load(
                            @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                      Width=""180"" Height=""48"" CornerRadius=""6"" BorderThickness=""1""
                                      Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                      BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}"">
                                  <TextBlock Text=""Case: Ready"" FontSize=""13""
                                             HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>
                              </Border>"),
                    },
                };
                element = sp;
                return true;
            }
            case "HeaderedItemsControl":
            {
                // Mirror: 200x96 HeaderedItemsControl with Header="Section" and 3 items.
                var hic = new CommunityToolkit.WinUI.Controls.HeaderedItemsControl
                {
                    Width = 200,
                    Height = 96,
                    Header = "Section",
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                hic.Items.Add("Item 1");
                hic.Items.Add("Item 2");
                hic.Items.Add("Item 3");
                element = hic;
                return true;
            }
            case "HeaderedTreeView":
            {
                // Mirror: 200x108 HeaderedTreeView with Header="Explorer" and Root -> Child A/B.
                var htv = new CommunityToolkit.WinUI.Controls.HeaderedTreeView
                {
                    Width = 200,
                    Height = 108,
                    Header = "Explorer",
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                var rootNode = new TreeViewNode { Content = "Root", IsExpanded = true };
                rootNode.Children.Add(new TreeViewNode { Content = "Child A" });
                rootNode.Children.Add(new TreeViewNode { Content = "Child B" });
                htv.RootNodes.Add(rootNode);
                element = htv;
                return true;
            }
            case "PropertySizer":
            {
                // Mirror: 12x96 vertical PropertySizer with visible thumb.
                var ps = new CommunityToolkit.WinUI.Controls.PropertySizer
                {
                    Width = 12,
                    Height = 96,
                    Orientation = Orientation.Vertical,
                    Minimum = 120,
                    Maximum = 480,
                    Binding = 240,
                    IsThumbVisible = true,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                element = ps;
                return true;
            }
            case "ContentSizer":
            {
                // Mirror: 12x96 vertical ContentSizer with visible thumb.
                var cs = new CommunityToolkit.WinUI.Controls.ContentSizer
                {
                    Width = 12,
                    Height = 96,
                    Orientation = Orientation.Vertical,
                    IsThumbVisible = true,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                element = cs;
                return true;
            }
            case "ColorPickerButton":
            {
                // Mirror: 72x32 ColorPickerButton with SelectedColor=#FF0078D4.
                var cpb = new CommunityToolkit.WinUI.Controls.ColorPickerButton
                {
                    Width = 72,
                    Height = 32,
                    SelectedColor = Windows.UI.Color.FromArgb(255, 0, 120, 212),
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                element = cpb;
                return true;
            }
            case "WrapLayout":
            {
                // Mirror: 200x76 ItemsRepeater with WrapLayout (HorizontalSpacing=6, VerticalSpacing=6),
                // ItemsSource=["One", "Two", "Three", "Four"], 60x28 rounded card items.
                var itemTemplate = (DataTemplate)XamlReader.Load(
                    @"<DataTemplate xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation"">
                          <Border Width=""60"" Height=""28"" CornerRadius=""4"" BorderThickness=""1""
                                  Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                  BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}"">
                              <TextBlock Text=""{Binding}"" FontSize=""12""
                                         HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>
                          </Border>
                      </DataTemplate>");
                element = new ItemsRepeater
                {
                    Width = 200,
                    Height = 76,
                    Layout = new CommunityToolkit.WinUI.Controls.WrapLayout
                    {
                        HorizontalSpacing = 6,
                        VerticalSpacing = 6,
                    },
                    ItemsSource = new[] { "One", "Two", "Three", "Four" },
                    ItemTemplate = itemTemplate,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;
            }
            case "StaggeredLayout":
            {
                // Mirror: 200x96 ItemsRepeater with StaggeredLayout (DesiredColumnWidth=90,
                // ColumnSpacing=6, RowSpacing=6), ItemsSource=["Card 1".."Card 4"], rounded card items.
                var itemTemplate = (DataTemplate)XamlReader.Load(
                    @"<DataTemplate xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation"">
                          <Border CornerRadius=""4"" BorderThickness=""1"" Padding=""8,6""
                                  Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                  BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}"">
                              <TextBlock Text=""{Binding}"" FontSize=""12""
                                         HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>
                          </Border>
                      </DataTemplate>");
                element = new ItemsRepeater
                {
                    Width = 200,
                    Height = 96,
                    Layout = new CommunityToolkit.WinUI.Controls.StaggeredLayout
                    {
                        DesiredColumnWidth = 90,
                        ColumnSpacing = 6,
                        RowSpacing = 6,
                    },
                    ItemsSource = new[] { "Card 1", "Card 2", "Card 3", "Card 4" },
                    ItemTemplate = itemTemplate,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;
            }
            case "Segmented":
            {
                // Mirror: 216x34 Segmented (SelectedIndex=0) with 3 SegmentedItem ("Day", "Week", "Month").
                var seg = new CommunityToolkit.WinUI.Controls.Segmented
                {
                    Width = 216,
                    Height = 34,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                seg.Items.Add(new CommunityToolkit.WinUI.Controls.SegmentedItem { Content = "Day" });
                seg.Items.Add(new CommunityToolkit.WinUI.Controls.SegmentedItem { Content = "Week" });
                seg.Items.Add(new CommunityToolkit.WinUI.Controls.SegmentedItem { Content = "Month" });
                seg.SelectedIndex = 0;
                element = seg;
                return true;
            }
            case "LayoutTransformControl":
            {
                // Mirror: 160x64 LayoutTransformControl with RotateTransform(Angle=0) wrapping card "Transform".
                var ltc = new CommunityToolkit.WinUI.Controls.LayoutTransformControl
                {
                    Width = 160,
                    Height = 64,
                    Transform = new Microsoft.UI.Xaml.Media.RotateTransform { Angle = 0 },
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                    Child = (Border)XamlReader.Load(
                        @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                                  Width=""160"" Height=""64"" CornerRadius=""4"" BorderThickness=""1""
                                  Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                  BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}"">
                              <TextBlock Text=""Transform"" FontSize=""13""
                                         HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>
                          </Border>"),
                };
                element = ltc;
                return true;
            }
            case "MetadataControl":
            {
                // Mirror: 220x28 MetadataControl with Items=["WinUI 3", "WCT 8.2", "MIT"].
                var mc = new CommunityToolkit.WinUI.Controls.MetadataControl
                {
                    Width = 220,
                    Height = 28,
                    Items = new[]
                    {
                        new CommunityToolkit.WinUI.Controls.MetadataItem { Label = "WinUI 3" },
                        new CommunityToolkit.WinUI.Controls.MetadataItem { Label = "WCT 8.2" },
                        new CommunityToolkit.WinUI.Controls.MetadataItem { Label = "MIT" },
                    },
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                element = mc;
                return true;
            }
            case "TabbedCommandBar":
            {
                // Mirror: 240x76 TabbedCommandBar (Home selected) with Home (Copy/Paste) and Insert (Image).
                var tcb = new CommunityToolkit.WinUI.Controls.TabbedCommandBar
                {
                    Width = 240,
                    Height = 76,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                var homeTab = new CommunityToolkit.WinUI.Controls.TabbedCommandBarItem { Header = "Home" };
                homeTab.PrimaryCommands.Add(new AppBarButton
                {
                    Label = "Copy",
                    Icon = new SymbolIcon(Symbol.Copy),
                });
                homeTab.PrimaryCommands.Add(new AppBarButton
                {
                    Label = "Paste",
                    Icon = new SymbolIcon(Symbol.Paste),
                });
                var insertTab = new CommunityToolkit.WinUI.Controls.TabbedCommandBarItem { Header = "Insert" };
                insertTab.PrimaryCommands.Add(new AppBarButton
                {
                    Label = "Image",
                    Icon = new SymbolIcon(Symbol.Pictures),
                });
                tcb.MenuItems.Add(homeTab);
                tcb.MenuItems.Add(insertTab);
                tcb.SelectedItem = homeTab;
                element = tcb;
                return true;
            }
            case "RichSuggestBox":
            {
                // Mirror: 220x36 RichSuggestBox with PlaceholderText="Type @ to mention...".
                var rsb = new CommunityToolkit.WinUI.Controls.RichSuggestBox
                {
                    Width = 220,
                    Height = 36,
                    PlaceholderText = "Type @ to mention...",
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                element = rsb;
                return true;
            }
            case "DataTable":
            {
                // Mirror: 240x88 DataTable with columns Name/Role and 2 DataRows (Alice/Admin, Bob/Editor).
                element = (FrameworkElement)XamlReader.Load(
                    @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                              xmlns:controls=""using:CommunityToolkit.WinUI.Controls""
                              Width=""240"" Height=""88"" CornerRadius=""4"" BorderThickness=""1""
                              Padding=""8,4""
                              Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                              BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}""
                              HorizontalAlignment=""Center"" VerticalAlignment=""Center"">
                          <Grid RowSpacing=""4"">
                              <Grid.RowDefinitions>
                                  <RowDefinition Height=""Auto""/>
                                  <RowDefinition Height=""Auto""/>
                                  <RowDefinition Height=""Auto""/>
                              </Grid.RowDefinitions>
                              <controls:DataTable Grid.Row=""0"" ColumnSpacing=""8"">
                                  <controls:DataColumn Content=""Name"" DesiredWidth=""*""/>
                                  <controls:DataColumn Content=""Role"" DesiredWidth=""*""/>
                              </controls:DataTable>
                              <controls:DataRow Grid.Row=""1"">
                                  <TextBlock Text=""Alice"" FontSize=""12""/>
                                  <TextBlock Text=""Admin"" FontSize=""12""/>
                              </controls:DataRow>
                              <controls:DataRow Grid.Row=""2"">
                                  <TextBlock Text=""Bob"" FontSize=""12""/>
                                  <TextBlock Text=""Editor"" FontSize=""12""/>
                              </controls:DataRow>
                          </Grid>
                      </Border>");
                return true;
            }
            case "CanvasLayout":
            {
                // Mirror: 200x88 ItemsRepeater with CanvasLayout, ItemsSource=["Node A", "Node B"], rounded card items.
                var itemTemplate = (DataTemplate)XamlReader.Load(
                    @"<DataTemplate xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation"">
                          <Border CornerRadius=""4"" BorderThickness=""1"" Padding=""8,4""
                                  Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                                  BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}"">
                              <TextBlock Text=""{Binding}"" FontSize=""12""
                                         HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>
                          </Border>
                      </DataTemplate>");
                element = new ItemsRepeater
                {
                    Width = 200,
                    Height = 88,
                    Layout = new CommunityToolkit.WinUI.Controls.CanvasLayout(),
                    ItemsSource = new[] { "Node A", "Node B" },
                    ItemTemplate = itemTemplate,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                return true;
            }
            case "StackedNotificationsBehavior":
            {
                // Mirror: 240x56 InfoBar (IsOpen=true, Title="Saved", Message="2 queued") with StackedNotificationsBehavior.
                var infoBar = new InfoBar
                {
                    Width = 240,
                    Height = 56,
                    IsOpen = true,
                    Title = "Saved",
                    Message = "2 queued",
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                Microsoft.Xaml.Interactivity.Interaction.GetBehaviors(infoBar).Add(
                    new CommunityToolkit.WinUI.Behaviors.StackedNotificationsBehavior());
                element = infoBar;
                return true;
            }
            case "Shadow":
            {
                // Mirror: 180x72 Border (CornerRadius=8, "Elevated Card") with AttachedCardShadow (BlurRadius=12, CornerRadius=8).
                var card = (Border)XamlReader.Load(
                    @"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                              Width=""180"" Height=""72"" CornerRadius=""8"" BorderThickness=""1""
                              Background=""{ThemeResource CardBackgroundFillColorDefaultBrush}""
                              BorderBrush=""{ThemeResource CardStrokeColorDefaultBrush}""
                              HorizontalAlignment=""Center"" VerticalAlignment=""Center"">
                          <TextBlock Text=""Elevated Card"" FontSize=""13""
                                     HorizontalAlignment=""Center"" VerticalAlignment=""Center""/>
                      </Border>");
                CommunityToolkit.WinUI.Effects.SetShadow(
                    card,
                    new CommunityToolkit.WinUI.Media.AttachedCardShadow
                    {
                        BlurRadius = 12,
                        CornerRadius = 8,
                    });
                element = card;
                return true;
            }
            default:
                return false;
        }
    }

    /// <summary>
    /// 应用非焦点状态。focused 在这里不做事，必须等 Loaded 之后由 <see cref="ApplyFocus"/> 申请焦点。
    /// </summary>
    public static bool TryApplyState(FrameworkElement element, string state, out string error)
    {
        error = string.Empty;

        switch (state.ToLowerInvariant())
        {
            case "normal":
                return true;

            case "disabled":
                // FrameworkElement 没有 IsEnabled，只有 Control 才有。
                if (element is Control control)
                {
                    control.IsEnabled = false;
                    return true;
                }

                // 纯展示型 FrameworkElement（如 RichTextBlock / FlyoutPresenter）
                // 没有禁用态模板，用统一透明度模拟禁用并禁止命中。
                element.Opacity = 0.4;
                element.IsHitTestVisible = false;
                return true;

            case "checked":
                if (element is CheckBox checkBox)
                {
                    checkBox.IsChecked = true;
                    return true;
                }

                if (element is ToggleSwitch toggleSwitch)
                {
                    toggleSwitch.IsOn = true;
                    return true;
                }

                if (element is ToggleButton toggleButton)
                {
                    toggleButton.IsChecked = true;
                    return true;
                }

                if (element is RadioButton radioButton)
                {
                    radioButton.IsChecked = true;
                    return true;
                }

                if (element is AppBarToggleButton appBarToggle)
                {
                    appBarToggle.IsChecked = true;
                    return true;
                }

                if (element is ToggleSplitButton toggleSplit)
                {
                    toggleSplit.IsChecked = true;
                    return true;
                }

                error = $"Control {element.GetType().Name} does not support checked state";
                return false;

            case "focused":
                return true;

            case "multiple_selected":
                if (element is CalendarView multiCalendar)
                {
                    multiCalendar.SelectionMode = CalendarViewSelectionMode.Multiple;
                    multiCalendar.SelectedDates.Clear();
                    multiCalendar.SelectedDates.Add(new DateTimeOffset(new DateTime(2026, 1, 10, 0, 0, 0, DateTimeKind.Utc)));
                    multiCalendar.SelectedDates.Add(new DateTimeOffset(new DateTime(2026, 1, 15, 0, 0, 0, DateTimeKind.Utc)));
                    multiCalendar.SelectedDates.Add(new DateTimeOffset(new DateTime(2026, 1, 20, 0, 0, 0, DateTimeKind.Utc)));
                    return true;
                }

                error = $"Control {element.GetType().Name} does not support multiple_selected state";
                return false;

            case "blackout":
                if (element is CalendarView blackoutCalendar)
                {
                    // 通过 CalendarViewDayItemChanging 为确定性日期（2026-01-18、2026-01-19）设置禁选态。
                    blackoutCalendar.CalendarViewDayItemChanging += (_, args) =>
                    {
                        if (args.Item is null)
                        {
                            return;
                        }

                        var date = args.Item.Date;
                        if (date.Year == 2026 && date.Month == 1 && (date.Day == 18 || date.Day == 19))
                        {
                            args.Item.IsBlackout = true;
                        }
                    };
                    return true;
                }

                error = $"Control {element.GetType().Name} does not support blackout state";
                return false;

            case "year_mode":
                if (element is CalendarView yearCalendar)
                {
                    yearCalendar.DisplayMode = CalendarViewDisplayMode.Year;
                    return true;
                }

                error = $"Control {element.GetType().Name} does not support year_mode state";
                return false;

            case "decade_mode":
                if (element is CalendarView decadeCalendar)
                {
                    decadeCalendar.DisplayMode = CalendarViewDisplayMode.Decade;
                    return true;
                }

                error = $"Control {element.GetType().Name} does not support decade_mode state";
                return false;

            case "caption_12":
            case "body_14":
            case "body_14_semibold":
            case "body_14_bold":
            case "body_14_disabled":
            case "body_14_stems":
            case "body_14_curves":
            case "subtitle_20":
            case "title_28":
            case "cjk_14":
            case "accent_14":
            case "icon_16":
                if (element is Border textHost)
                {
                    ConfigureTextParityHost(textHost, state.ToLowerInvariant());
                    return true;
                }

                error = $"Control {element.GetType().Name} does not support text parity state {state}";
                return false;

            default:
                error = $"Unknown state: {state}";
                return false;
        }
    }

    public static void ApplyFocus(FrameworkElement element, string state)
    {
        if (string.Equals(state, "focused", StringComparison.OrdinalIgnoreCase))
        {
            // 窗口未激活时可能失败，实际结果记录在用例 JSON 的 controlFocusState 中。
            element.Focus(FocusState.Programmatic);
        }
    }

    /// <summary>按状态名配置纯文本对齐基准样本（使用 ThemeResource 保证浅/深色主题精确解析）。</summary>
    private static void ConfigureTextParityHost(Border host, string state)
    {
        var (text, fontSize, fontWeight, fontFamily, foregroundResource, isAccent) = state switch
        {
            "caption_12" => ("Caption 12px 0123456789", 12, "Normal", "Segoe UI Variable Text", "TextFillColorPrimaryBrush", false),
            "body_14" => ("Button Settings OK Cancel", 14, "Normal", "Segoe UI Variable Text", "TextFillColorPrimaryBrush", false),
            "body_14_semibold" => ("Button Settings OK Cancel", 14, "SemiBold", "Segoe UI Variable Text", "TextFillColorPrimaryBrush", false),
            "body_14_bold" => ("Button Settings OK Cancel", 14, "Bold", "Segoe UI Variable Text", "TextFillColorPrimaryBrush", false),
            "body_14_disabled" => ("Button Settings OK Cancel", 14, "Normal", "Segoe UI Variable Text", "TextFillColorDisabledBrush", false),
            "body_14_stems" => ("Illl111 ||| HHH", 14, "Normal", "Segoe UI Variable Text", "TextFillColorPrimaryBrush", false),
            "body_14_curves" => ("OQeSWAoqe80", 14, "Normal", "Segoe UI Variable Text", "TextFillColorPrimaryBrush", false),
            "subtitle_20" => ("Subtitle 20px", 20, "SemiBold", "Segoe UI Variable Text", "TextFillColorPrimaryBrush", false),
            "title_28" => ("Title 28px", 28, "SemiBold", "Segoe UI Variable Text", "TextFillColorPrimaryBrush", false),
            "cjk_14" => ("确定 取消 设置 0123", 14, "Normal", "Segoe UI Variable Text", "TextFillColorPrimaryBrush", false), // lang-ok: CJK text parity sample
            "accent_14" => ("Accent Label", 14, "Normal", "Segoe UI Variable Text", "TextOnAccentFillColorPrimaryBrush", true),
            "icon_16" => ("&#xE713;", 16, "Normal", "Segoe Fluent Icons", "TextFillColorPrimaryBrush", false),
            _ => ("Button Settings OK Cancel", 14, "Normal", "Segoe UI Variable Text", "TextFillColorPrimaryBrush", false),
        };

        var xaml = isAccent
            ? $@"<Border xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                         Width=""260"" Height=""48"" CornerRadius=""4"" Padding=""12,0,0,0""
                         Background=""{{ThemeResource AccentFillColorDefaultBrush}}"">
                     <TextBlock Text=""{text}"" FontSize=""{fontSize}"" FontWeight=""{fontWeight}""
                                FontFamily=""{fontFamily}""
                                Foreground=""{{ThemeResource {foregroundResource}}}""
                                HorizontalAlignment=""Left"" VerticalAlignment=""Center""
                                TextWrapping=""NoWrap"" TextTrimming=""None""/>
                 </Border>"
            : $@"<TextBlock xmlns=""http://schemas.microsoft.com/winfx/2006/xaml/presentation""
                            Text=""{text}"" FontSize=""{fontSize}"" FontWeight=""{fontWeight}""
                            FontFamily=""{fontFamily}""
                            Foreground=""{{ThemeResource {foregroundResource}}}""
                            HorizontalAlignment=""Left"" VerticalAlignment=""Center""
                            TextWrapping=""NoWrap"" TextTrimming=""None""/>";

        host.Child = (UIElement)Microsoft.UI.Xaml.Markup.XamlReader.Load(xaml);
    }

    /// <summary>生成确定性纯色带 1px 边框的 64×64 BGRA8 位图供 Image 控件像素对齐使用。</summary>
    private static WriteableBitmap CreateDeterministicImageSource(int width, int height)
    {
        var bmp = new WriteableBitmap(width, height);
        var pixels = new byte[width * height * 4];
        for (var y = 0; y < height; y++)
        {
            for (var x = 0; x < width; x++)
            {
                var idx = (y * width + x) * 4;
                var border = x == 0 || y == 0 || x == width - 1 || y == height - 1;
                // 确定性灰蓝占位块（与 unbound-widgets Image 占位图元一致）
                pixels[idx + 0] = border ? (byte)0xB0 : (byte)0xE8; // B
                pixels[idx + 1] = border ? (byte)0x90 : (byte)0xD8; // G
                pixels[idx + 2] = border ? (byte)0x78 : (byte)0xC8; // R
                pixels[idx + 3] = 0xFF;                             // A
            }
        }
        using var stream = bmp.PixelBuffer.AsStream();
        stream.Write(pixels, 0, pixels.Length);
        return bmp;
    }

    /// <summary>
    /// 将与 <see cref="CreateDeterministicImageSource"/> 同配方的确定性位图编码为标准 PNG 并写入临时目录，
    /// 供 <see cref="BitmapIcon.UriSource"/> 稳定加载，避免无文件时出现空白帧。
    /// </summary>
    private static Uri EnsureDeterministicBitmapIconPng(int width, int height)
    {
        var filePath = Path.Combine(
            Path.GetTempPath(),
            $"winui-reference-bitmap-icon-{width}x{height}.png");

        if (!File.Exists(filePath))
        {
            var pngBytes = EncodeDeterministicPng(width, height);
            var tempPath = $"{filePath}.{Guid.NewGuid():N}.tmp";
            try
            {
                File.WriteAllBytes(tempPath, pngBytes);
                File.Move(tempPath, filePath, overwrite: true);
            }
            catch (IOException) when (File.Exists(filePath))
            {
                // 并发采集进程已写入同一确定性文件，直接复用。
            }
            finally
            {
                if (File.Exists(tempPath))
                {
                    try
                    {
                        File.Delete(tempPath);
                    }
                    catch
                    {
                        // 忽略临时文件清理异常。
                    }
                }
            }
        }

        return new Uri(filePath);
    }

    private static byte[] EncodeDeterministicPng(int width, int height)
    {
        // 每行 1 字节 FilterType (0=None) + width * 4 字节 RGBA
        var raw = new byte[height * (1 + width * 4)];
        for (var y = 0; y < height; y++)
        {
            var rowOffset = y * (1 + width * 4);
            raw[rowOffset] = 0;
            for (var x = 0; x < width; x++)
            {
                var idx = rowOffset + 1 + x * 4;
                var border = x == 0 || y == 0 || x == width - 1 || y == height - 1;
                raw[idx + 0] = border ? (byte)0x78 : (byte)0xC8; // R
                raw[idx + 1] = border ? (byte)0x90 : (byte)0xD8; // G
                raw[idx + 2] = border ? (byte)0xB0 : (byte)0xE8; // B
                raw[idx + 3] = 0xFF;                             // A
            }
        }

        byte[] compressed;
        using (var zlibBuffer = new MemoryStream())
        {
            using (var zlib = new ZLibStream(zlibBuffer, CompressionLevel.Optimal, leaveOpen: true))
            {
                zlib.Write(raw, 0, raw.Length);
            }
            compressed = zlibBuffer.ToArray();
        }

        using var png = new MemoryStream();
        png.Write(new byte[] { 0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A });

        var ihdr = new byte[13];
        WriteBigEndianUInt32(ihdr, 0, (uint)width);
        WriteBigEndianUInt32(ihdr, 4, (uint)height);
        ihdr[8] = 8; // Bit depth
        ihdr[9] = 6; // Color type: RGBA
        ihdr[10] = 0; // Compression
        ihdr[11] = 0; // Filter
        ihdr[12] = 0; // Interlace
        WritePngChunk(png, "IHDR", ihdr);
        WritePngChunk(png, "IDAT", compressed);
        WritePngChunk(png, "IEND", Array.Empty<byte>());
        return png.ToArray();
    }

    private static void WritePngChunk(Stream stream, string type, byte[] data)
    {
        var lenBytes = new byte[4];
        WriteBigEndianUInt32(lenBytes, 0, (uint)data.Length);
        stream.Write(lenBytes);

        var typeBytes = Encoding.ASCII.GetBytes(type);
        stream.Write(typeBytes);
        stream.Write(data);

        var crc = ComputeCrc32(typeBytes, data);
        var crcBytes = new byte[4];
        WriteBigEndianUInt32(crcBytes, 0, crc);
        stream.Write(crcBytes);
    }

    private static void WriteBigEndianUInt32(byte[] buffer, int offset, uint value)
    {
        buffer[offset + 0] = (byte)(value >> 24);
        buffer[offset + 1] = (byte)(value >> 16);
        buffer[offset + 2] = (byte)(value >> 8);
        buffer[offset + 3] = (byte)value;
    }

    private static uint ComputeCrc32(byte[] typeBytes, byte[] data)
    {
        uint crc = 0xFFFFFFFFu;
        foreach (var b in typeBytes)
        {
            crc = UpdateCrc32(crc, b);
        }
        foreach (var b in data)
        {
            crc = UpdateCrc32(crc, b);
        }
        return crc ^ 0xFFFFFFFFu;
    }

    private static uint UpdateCrc32(uint crc, byte b)
    {
        crc ^= b;
        for (var i = 0; i < 8; i++)
        {
            crc = (crc & 1u) != 0 ? (crc >> 1) ^ 0xEDB88320u : (crc >> 1);
        }
        return crc;
    }

    /// <summary>
    /// 构造确定性的 WinUI.TableView 参考实例（360×140、3 列 × 3 行、首行选中），
    /// 供 TableView 与 DataGrid 配方共享，确保无外部数据源依赖且尺寸/文案与 Rust 侧一致。
    /// </summary>
    private static TableView CreateTableViewReference(
        TableViewGridLinesVisibility gridLines,
        TableViewSelectionUnit selectionUnit)
    {
        var table = new TableView
        {
            Width = 360,
            Height = 140,
            AutoGenerateColumns = false,
            IsReadOnly = true,
            CanSortColumns = false,
            CanFilterColumns = false,
            ShowExportOptions = false,
            CornerButtonMode = TableViewCornerButtonMode.None,
            SelectionMode = ListViewSelectionMode.Single,
            SelectionUnit = selectionUnit,
            GridLinesVisibility = gridLines,
            HeaderRowHeight = 32,
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
        };
        table.Columns.Add(new TableViewTextColumn
        {
            Header = "Name",
            Width = new GridLength(120),
            Binding = new Binding { Path = new PropertyPath(nameof(ParityTableRow.Name)) },
        });
        table.Columns.Add(new TableViewTextColumn
        {
            Header = "Role",
            Width = new GridLength(120),
            Binding = new Binding { Path = new PropertyPath(nameof(ParityTableRow.Role)) },
        });
        table.Columns.Add(new TableViewTextColumn
        {
            Header = "Status",
            Width = new GridLength(120),
            Binding = new Binding { Path = new PropertyPath(nameof(ParityTableRow.Status)) },
        });
        table.ItemsSource = new[]
        {
            new ParityTableRow("Alice", "Designer", "Active"),
            new ParityTableRow("Bob", "Engineer", "Review"),
            new ParityTableRow("Carol", "Manager", "Ready"),
        };
        table.SelectedIndex = 0;
        return table;
    }
}

/// <summary>供 WinUI.TableView XAML 反射绑定使用的公开确定性行数据模型。</summary>
public sealed class ParityTableRow
{
    public ParityTableRow(string name, string role, string status)
    {
        Name = name;
        Role = role;
        Status = status;
    }

    public string Name { get; }

    public string Role { get; }

    public string Status { get; }
}
