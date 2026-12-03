# `unbound-ui` 应用默认栈与单窗口同宿启动画面

**Status**: accepted

我们为 `unbound-ui` 高层入口确立了开箱即用的 **应用默认栈（App Default Stack）** 与 **单窗口同宿启动画面（Launch Splash）** 架构：外部桌面应用只需通过 `AppConfig::default()` 启动，即可自动获得 Win11 正式无边框自绘标题栏（`TitleBarChrome` + 46×32 贴边三键 + 独立语义关闭按钮色 `CAPTION_CLOSE_HOVER`/`CAPTION_CLOSE_PRESSED`/`ON_CAPTION_CLOSE` + 16px 左侧应用图标）、默认 Mica 云母后景（支持透明预乘合成，不支持环境无感回退不透明底色与不透明标题栏）、跟随系统深浅色主题（`ThemePreference::System` + `PlatformEvent::ThemeChanged`）、统一多分辨率 `AppIcon` 图标管线、零白屏首帧同宿启动画面，以及高层 `NavigationShell` 导航视图壳层。

## Considered Options

1. **要求业务应用在启动代码中手动拼装标题栏、云母、主题监听与图标上传**：样板代码超过数百行，极易出现非客户区热区偏移、失焦对比度缺失、深色模式关闭按钮底色失真或冷启动白屏闪烁。
2. **使用独立的第二启动窗口（Splash Window）承载启动画面**：跨窗口切换会产生任务栏图标闪烁、焦点抢占、窗口几何跳变与双 Vulkan Surface 创建开销，违背单窗口流畅过渡目标。
3. **仅在高层 `unbound-ui` 内提供单窗口默认栈，底层平台与控件保持无状态组合原语**：由 `unbound-platform` 提供跨平台多分辨率 `WindowIcon` 与 Win32 `WM_SETICON` 支持，`unbound-theme` 固化独立的关闭按钮语义令牌，`unbound-widgets` 为 `TitleBarChrome` 增加透明背景开关，`unbound-ui` 负责编排零白屏建窗、Mica 能力探测与优雅回退、单窗口启动画面状态机及 `NavigationShell` 封装。

## Consequences

- **零样板默认体验**：`AppConfig::default()` 默认启用 `custom_title_bar: true`、`backdrop: BackdropPreference::Mica`、`theme_preference: ThemePreference::System`、`show_title_bar_icon: true` 与 `splash: SplashConfig::default()`；当运行在无 DWM 云母能力的环境时，自动将清屏 alpha 恢复为 `1.0` 并切换为不透明标题栏，避免黑窗或透明空壳。
- **零白屏冷启动与确定性生命周期**：窗口以 `visible: false` 创建，在完成 DWM 暗色/云母属性下发、图标纹理上传与首帧启动画面呈现后再调用 `window.set_visible(true)`；`SplashController` 状态机完全纯 CPU 可测，统一治理双阶段就绪（`StartupHandle::mark_ready` / `UnboundApp::startup_ready`）、最短防闪烁驻留（`180ms`）、最大超时兜底（`5s`）与减弱动态效果尊重。
- **统一图标资产管线**：同一份 `AppIcon`（默认兜底内置 256×256 + 32×32 PNG）同时驱动任务栏/Alt+Tab 图标、标题栏左侧 16px 图标与启动画面居中大图标，消除多套图标资源不一致。
- **高层导航壳层开箱即用**：`NavigationShell` 封装 `NavigationViewDesc` 与 `NavigationViewState`，提供云母透明导航轨、右侧圆角内容区矩形计算、悬停/点击路由与 `UiCanvas` 一键绘制，同时保留底层描述符逃生舱。

## 2026-12-04 演进修订：浅/深双态默认图标与启动画面下沉至 `unbound-app`

- **浅/深双态应用图标（Theme-Adaptive App Icon）**：`WindowConfig` 新增可选 `dark_window_icon` 与 `resolved_window_icon(dark)`；`AppIcon::framework_default()` 内置浅色与深色两套多分辨率（256×256 + 32×32）默认图标资产。无论是 `unbound-ui` 还是 `unbound-app`（`MultiWindowRunner` / `WindowedRunner`），均在建窗与运行期深浅主题切换时自动热更新任务栏/Alt+Tab 窗口图标（`WM_SETICON`）及启动画面居中大图标。
- **启动画面生命周期下沉至 `unbound-app`**：`SplashConfig`、`SplashController`、`StartupHandle` 与 `compose_splash_overlay` 已在 `unbound-app::splash` 提供，使多窗与单窗桌面运行器通过 `MultiWindowConfig::with_splash(...)` 原生获得零白屏冷启动（`visible: false` → 首帧提交后 `set_visible(true)` → 平滑淡出）与框架默认双态图标，同时保持高层 `unbound-ui` 零破坏兼容。
