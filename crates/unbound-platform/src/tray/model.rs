//! 托管系统托盘核心领域模型、图标格式转换与无锁心跳状态机。

use std::sync::Arc;

use super::menu::TrayMenuModel;

/// 默认主线程心跳停滞判定阈值（毫秒）。
pub const DEFAULT_HEARTBEAT_TIMEOUT_MS: u64 = 3_000;

/// 无需经过 GUI 主线程即可同步执行的托盘急救回调。
pub type RescueCallback = Arc<dyn Fn() + Send + Sync + 'static>;

/// 托盘后端向宿主事件循环发送唤醒信号的跨线程回调。
pub type TrayWaker = Arc<dyn Fn() + Send + Sync + 'static>;

/// 托管系统托盘实例唯一标识。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TrayId(pub u64);

impl TrayId {
    /// 构造托盘实例标识。
    #[must_use]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// 返回底层无符号整数标识。
    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

impl From<u64> for TrayId {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

/// 托盘菜单命令项标识。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TrayMenuId(pub u32);

impl TrayMenuId {
    /// 构造托盘菜单项标识。
    #[must_use]
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// 返回底层无符号整数标识。
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }
}

impl From<u32> for TrayMenuId {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

/// 托盘图标运行态（对齐 StatusNotifierItem 状态语义）。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum TrayStatus {
    /// 常规激活可见状态。
    #[default]
    Active,
    /// 被动静默状态（宿主面板可按策略折叠隐藏）。
    Passive,
    /// 需要用户注意的高亮状态。
    NeedsAttention,
}

/// 单帧未预乘 RGBA8 托盘图标像素数据。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayRgbaFrame {
    /// 像素宽度。
    pub width: u32,
    /// 像素高度。
    pub height: u32,
    /// 行优先 RGBA8 字节序列，长度须等于 `width * height * 4`。
    pub rgba: Vec<u8>,
}

impl TrayRgbaFrame {
    /// 构造单帧 RGBA8 像素数据。
    #[must_use]
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        Self {
            width,
            height,
            rgba,
        }
    }

    /// 校验宽高非零且字节缓冲长度与像素尺寸严格匹配。
    #[must_use]
    pub fn is_valid(&self) -> bool {
        if self.width == 0 || self.height == 0 {
            return false;
        }
        let Some(expected) = (self.width as usize)
            .checked_mul(self.height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
        else {
            return false;
        };
        self.rgba.len() == expected
    }
}

/// 将 RGBA8 像素序列转换为大端序 ARGB32 字节序列（供 Linux SNI `IconPixmap` 使用）。
///
/// 若输入长度不是 4 字节的整数倍，尾部不足一个像素的残留字节会被安全忽略。
#[must_use]
pub fn rgba_to_argb32_be(rgba: &[u8]) -> Vec<u8> {
    let pixel_count = rgba.len() / 4;
    let mut out = Vec::with_capacity(pixel_count * 4);
    for px in rgba.chunks_exact(4) {
        out.push(px[3]);
        out.push(px[0]);
        out.push(px[1]);
        out.push(px[2]);
    }
    out
}

/// 从多 DPI 帧集合中为目标像素尺寸挑选最匹配的有效帧。
///
/// 优先选择最大边不小于 `target_px` 且最接近 `target_px` 的有效帧；
/// 若所有有效帧均小于 `target_px`，则退回分辨率最高的有效帧。
#[must_use]
pub fn select_best_frame(frames: &[TrayRgbaFrame], target_px: u32) -> Option<&TrayRgbaFrame> {
    let mut best_ge: Option<(&TrayRgbaFrame, u32)> = None;
    let mut best_lt: Option<(&TrayRgbaFrame, u32)> = None;

    for frame in frames.iter().filter(|f| f.is_valid()) {
        let edge = frame.width.max(frame.height);
        if edge >= target_px {
            let delta = edge - target_px;
            let replace = best_ge.is_none_or(|(_, best_delta)| delta < best_delta);
            if replace {
                best_ge = Some((frame, delta));
            }
        } else {
            let replace = best_lt.is_none_or(|(_, best_edge)| edge > best_edge);
            if replace {
                best_lt = Some((frame, edge));
            }
        }
    }

    best_ge.map(|(f, _)| f).or_else(|| best_lt.map(|(f, _)| f))
}

/// 跨平台托盘图标来源描述。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TrayIconSource {
    /// 使用当前可执行文件或平台默认应用图标。
    #[default]
    AppDefault,
    /// 使用桌面环境图标主题名称（预留 `is_template` 单色模板标记）。
    ThemeName {
        /// 主题图标名称。
        name: String,
        /// 是否按单色模板图标着重渲染（预留 macOS 等平台语义）。
        is_template: bool,
    },
    /// 使用一组多 DPI RGBA8 位图帧（预留 `is_template` 单色模板标记）。
    Rgba {
        /// 多分辨率候选帧列表。
        frames: Vec<TrayRgbaFrame>,
        /// 是否按单色模板图标渲染。
        is_template: bool,
    },
}

impl TrayIconSource {
    /// 构造默认应用图标来源。
    #[must_use]
    pub const fn app_default() -> Self {
        Self::AppDefault
    }

    /// 构造主题图标名称来源（默认非模板）。
    #[must_use]
    pub fn theme_name(name: impl Into<String>) -> Self {
        Self::ThemeName {
            name: name.into(),
            is_template: false,
        }
    }

    /// 构造多帧 RGBA8 位图图标来源（默认非模板）。
    #[must_use]
    pub fn rgba(frames: Vec<TrayRgbaFrame>) -> Self {
        Self::Rgba {
            frames,
            is_template: false,
        }
    }

    /// 构造单帧 RGBA8 位图图标来源（默认非模板）。
    #[must_use]
    pub fn single_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        Self::Rgba {
            frames: vec![TrayRgbaFrame::new(width, height, rgba)],
            is_template: false,
        }
    }

    /// 设置单色模板图标标记（对 `AppDefault` 保持不变）。
    #[must_use]
    pub fn with_template(self, is_template: bool) -> Self {
        match self {
            Self::AppDefault => Self::AppDefault,
            Self::ThemeName { name, .. } => Self::ThemeName { name, is_template },
            Self::Rgba { frames, .. } => Self::Rgba {
                frames,
                is_template,
            },
        }
    }

    /// 返回当前图标来源是否声明为单色模板图标。
    #[must_use]
    pub const fn is_template(&self) -> bool {
        match self {
            Self::AppDefault => false,
            Self::ThemeName { is_template, .. } | Self::Rgba { is_template, .. } => *is_template,
        }
    }

    /// 校验图标来源是否有效。
    #[must_use]
    pub fn is_valid(&self) -> bool {
        match self {
            Self::AppDefault => true,
            Self::ThemeName { name, .. } => !name.trim().is_empty(),
            Self::Rgba { frames, .. } => {
                !frames.is_empty() && frames.iter().all(TrayRgbaFrame::is_valid)
            }
        }
    }
}

/// 托盘左键点击触发策略。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum TrayActivationPolicy {
    /// 左键触发主激活事件、右键弹出上下文菜单（受限宿主自动降级为菜单）。
    #[default]
    LeftActivateRightMenu,
    /// 任意主点击统一弹出上下文菜单。
    MenuOnly,
}

/// 根据触发策略与宿主能力诚实解析主点击应派发的托盘事件。
///
/// 在 GNOME AppIndicator 等不支持独立左键激活的受限宿主环境下，
/// 诚实降级为 [`TrayEvent::ContextMenuRequested`]，绝不伪造双击事件。
#[must_use]
pub const fn resolve_activation_event(
    id: TrayId,
    policy: TrayActivationPolicy,
    host_supports_separate_activate: bool,
) -> TrayEvent {
    match (policy, host_supports_separate_activate) {
        (TrayActivationPolicy::LeftActivateRightMenu, true) => TrayEvent::Activated { id },
        (TrayActivationPolicy::MenuOnly, _)
        | (TrayActivationPolicy::LeftActivateRightMenu, false) => {
            TrayEvent::ContextMenuRequested { id }
        }
    }
}

/// 托盘原生菜单与图标外观主题模式。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum TrayThemeMode {
    /// 跟随操作系统明暗主题。
    #[default]
    System,
    /// 强制浅色外观。
    Light,
    /// 强制深色外观。
    Dark,
}

/// 跨平台系统托盘交互与生命周期事件。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum TrayEvent {
    /// 用户主点击激活托盘图标（如左键单击切换主窗显隐）。
    Activated {
        /// 触发事件的托盘实例标识。
        id: TrayId,
    },
    /// 用户辅助点击激活托盘图标（如中键单击）。
    SecondaryActivated {
        /// 触发事件的托盘实例标识。
        id: TrayId,
    },
    /// 用户双击托盘图标（仅在原生支持双击语义的平台上触发）。
    DoubleClicked {
        /// 触发事件的托盘实例标识。
        id: TrayId,
    },
    /// 用户请求弹出上下文菜单，或在受限宿主环境下主点击诚实降级为菜单请求。
    ContextMenuRequested {
        /// 触发事件的托盘实例标识。
        id: TrayId,
    },
    /// 用户选中了常规托盘菜单项（未命中同步急救回调）。
    MenuCommand {
        /// 触发事件的托盘实例标识。
        id: TrayId,
        /// 被选中的菜单命令标识。
        menu_id: TrayMenuId,
    },
    /// 桌面面板或任务栏重启后托盘图标已自动重新挂载。
    Reattached {
        /// 重新挂载成功的托盘实例标识。
        id: TrayId,
    },
}

impl TrayEvent {
    /// 返回产生该事件的托盘实例标识。
    #[must_use]
    pub const fn tray_id(&self) -> TrayId {
        match *self {
            Self::Activated { id }
            | Self::SecondaryActivated { id }
            | Self::DoubleClicked { id }
            | Self::ContextMenuRequested { id }
            | Self::MenuCommand { id, .. }
            | Self::Reattached { id } => id,
        }
    }
}

/// 创建托管系统托盘实例的完整初始配置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayConfig {
    /// 鼠标悬停提示文案。
    pub tooltip: String,
    /// 托盘图标来源。
    pub icon: TrayIconSource,
    /// 初始托盘状态。
    pub status: TrayStatus,
    /// 初始可见性。
    pub visible: bool,
    /// 常规声明式菜单树。
    pub menu: TrayMenuModel,
    /// 主线程心跳停滞时切换展示的急救菜单树。
    pub rescue_menu: TrayMenuModel,
    /// 左键触发策略。
    pub activation_policy: TrayActivationPolicy,
    /// 托盘外观主题模式。
    pub theme: TrayThemeMode,
    /// 心跳停滞判定超时时间（毫秒）。
    pub heartbeat_timeout_ms: u64,
}

impl Default for TrayConfig {
    fn default() -> Self {
        Self {
            tooltip: String::new(),
            icon: TrayIconSource::AppDefault,
            status: TrayStatus::Active,
            visible: true,
            menu: TrayMenuModel::default(),
            rescue_menu: TrayMenuModel::default(),
            activation_policy: TrayActivationPolicy::LeftActivateRightMenu,
            theme: TrayThemeMode::System,
            heartbeat_timeout_ms: DEFAULT_HEARTBEAT_TIMEOUT_MS,
        }
    }
}

impl TrayConfig {
    /// 按给定悬停提示文案创建默认托盘配置。
    #[must_use]
    pub fn new(tooltip: impl Into<String>) -> Self {
        Self {
            tooltip: tooltip.into(),
            ..Self::default()
        }
    }

    /// 设置图标来源。
    #[must_use]
    pub fn with_icon(mut self, icon: TrayIconSource) -> Self {
        self.icon = icon;
        self
    }

    /// 设置托盘状态。
    #[must_use]
    pub const fn with_status(mut self, status: TrayStatus) -> Self {
        self.status = status;
        self
    }

    /// 设置初始可见性。
    #[must_use]
    pub const fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// 设置常规声明式菜单树。
    #[must_use]
    pub fn with_menu(mut self, menu: TrayMenuModel) -> Self {
        self.menu = menu;
        self
    }

    /// 设置心跳停滞急救菜单树。
    #[must_use]
    pub fn with_rescue_menu(mut self, rescue_menu: TrayMenuModel) -> Self {
        self.rescue_menu = rescue_menu;
        self
    }

    /// 设置左键点击触发策略。
    #[must_use]
    pub const fn with_activation_policy(mut self, policy: TrayActivationPolicy) -> Self {
        self.activation_policy = policy;
        self
    }

    /// 设置托盘主题模式。
    #[must_use]
    pub const fn with_theme(mut self, theme: TrayThemeMode) -> Self {
        self.theme = theme;
        self
    }

    /// 设置心跳停滞判定阈值（毫秒）。
    #[must_use]
    pub const fn with_heartbeat_timeout_ms(mut self, timeout_ms: u64) -> Self {
        self.heartbeat_timeout_ms = timeout_ms;
        self
    }
}

/// 每实例独立的主线程心跳停滞判定状态机（零全局静态状态）。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct TrayHeartbeatState {
    timeout_ms: u64,
    last_heartbeat_ms: Option<u64>,
    forced_stalled: Option<bool>,
}

impl Default for TrayHeartbeatState {
    fn default() -> Self {
        Self::new(DEFAULT_HEARTBEAT_TIMEOUT_MS)
    }
}

impl TrayHeartbeatState {
    /// 使用指定超时阈值（毫秒）创建心跳状态机。
    #[must_use]
    pub const fn new(timeout_ms: u64) -> Self {
        Self {
            timeout_ms,
            last_heartbeat_ms: None,
            forced_stalled: None,
        }
    }

    /// 返回当前心跳停滞阈值（毫秒）。
    #[must_use]
    pub const fn timeout_ms(&self) -> u64 {
        self.timeout_ms
    }

    /// 更新心跳停滞阈值（毫秒）。
    pub fn set_timeout_ms(&mut self, timeout_ms: u64) {
        self.timeout_ms = timeout_ms;
    }

    /// 记录一次主线程心跳时间戳（毫秒）。
    pub fn record_heartbeat(&mut self, now_ms: u64) {
        self.last_heartbeat_ms = Some(now_ms);
    }

    /// 返回最近一次记录的心跳时间戳（毫秒）。
    #[must_use]
    pub const fn last_heartbeat_ms(&self) -> Option<u64> {
        self.last_heartbeat_ms
    }

    /// 设置或清除每实例独立的停滞状态覆写（传 `None` 恢复时钟判定）。
    pub fn set_forced_stalled(&mut self, forced: Option<bool>) {
        self.forced_stalled = forced;
    }

    /// 返回当前停滞覆写状态。
    #[must_use]
    pub const fn forced_stalled(&self) -> Option<bool> {
        self.forced_stalled
    }

    /// 判定在给定单调时钟时间戳（毫秒）下主线程心跳是否已停滞。
    ///
    /// 若未记录过任何心跳且未设置强制覆写，返回 `false`。
    #[must_use]
    pub fn is_stalled(&self, now_ms: u64) -> bool {
        if let Some(forced) = self.forced_stalled {
            return forced;
        }
        self.last_heartbeat_ms
            .is_some_and(|last| now_ms.saturating_sub(last) >= self.timeout_ms)
    }
}
