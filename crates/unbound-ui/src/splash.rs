//! 单窗口同宿启动画面生命周期（Launch Splash）。
//!
//! 解决桌面应用冷启动首帧白屏、闪烁与异步初始化等待体验：
//! - 窗口初始隐藏，待首帧启动画面渲染提交后再显示，彻底消除白屏；
//! - 支持双阶段就绪：线程安全 [`StartupHandle::mark_ready`] 或 [`crate::UnboundApp::startup_ready`]；
//! - 内置最短防闪烁驻留（`min_duration`）、最大超时兜底（`max_timeout`）与平滑淡出（`fade_duration`）；
//! - 尊重操作系统减弱动态效果偏好（`unbound_platform::prefers_reduced_motion()`）。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::app::WakeHandle;

/// 启动画面背景呈现策略。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SplashBackground {
    /// 继承窗口当前后景（Mica 生效时透出云母材质，不支持时自动退回不透明主题底色）。
    #[default]
    InheritBackdrop,
    /// 强制使用不透明主题表面底色（`Token::SURFACE`）。
    OpaqueSurface,
}

/// 单窗口同宿启动画面配置。
#[derive(Clone, Debug, PartialEq)]
pub struct SplashConfig {
    /// 是否启用框架默认启动画面（默认开启 `true`）。
    pub enabled: bool,
    /// 默认居中应用图标的逻辑像素边长（默认 `128.0`）。
    pub icon_size: f32,
    /// 防闪烁最短展示时长（默认 `180ms`）。
    pub min_duration: Duration,
    /// 防止遗漏就绪信号导致永久卡死的最大超时兜底（默认 `5s`）。
    pub max_timeout: Duration,
    /// 启动画面向主界面切换的淡出过渡时长（默认 `180ms`）。
    pub fade_duration: Duration,
    /// 可选的底部状态副标题文本。
    pub subtitle: Option<String>,
    /// 是否在默认启动画面下方绘制轻量进度指示环。
    pub show_progress_ring: bool,
    /// 启动画面背景策略。
    pub background: SplashBackground,
}

impl Default for SplashConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            icon_size: 128.0,
            min_duration: Duration::from_millis(180),
            max_timeout: Duration::from_secs(5),
            fade_duration: Duration::from_millis(180),
            subtitle: None,
            show_progress_ring: false,
            background: SplashBackground::InheritBackdrop,
        }
    }
}

impl SplashConfig {
    /// 构造禁用启动画面的配置（窗口首帧直接渲染应用主界面）。
    #[must_use]
    pub fn disabled() -> Self {
        Self {
            enabled: false,
            ..Self::default()
        }
    }
}

/// 线程安全的启动就绪句柄，可传入后台初始化线程在完成后唤醒主窗口切入主界面。
#[derive(Clone, Debug)]
pub struct StartupHandle {
    ready: Arc<AtomicBool>,
    wake: WakeHandle,
}

impl Default for StartupHandle {
    fn default() -> Self {
        Self::new(WakeHandle::new())
    }
}

impl StartupHandle {
    /// 创建尚未就绪的启动句柄，并绑定窗口唤醒器。
    #[must_use]
    pub fn new(wake: WakeHandle) -> Self {
        Self {
            ready: Arc::new(AtomicBool::new(false)),
            wake,
        }
    }

    /// 标记应用初始化已就绪并立即唤醒事件循环推进启动画面淡出。
    pub fn mark_ready(&self) {
        if !self.ready.swap(true, Ordering::AcqRel) {
            self.wake.wake();
        }
    }

    /// 查询是否已收到就绪标记。
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::Acquire)
    }
}

/// 启动画面生命周期阶段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplashPhase {
    /// 正在展示启动画面（等待就绪与最短驻留期）。
    Showing,
    /// 正在从启动画面平滑淡出至主界面。
    FadingOut,
    /// 启动画面已结束，完全呈现主界面。
    Done,
}

/// 传递给自定义启动画面绘制回调的当前帧快照。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplashFrame {
    /// 当前生命周期阶段。
    pub phase: SplashPhase,
    /// 当前启动画面不透明度（`0.0..=1.0`）。
    pub opacity: f32,
    /// 自启动画面开始以来已经过的时长。
    pub elapsed: Duration,
    /// 已上传至 GPU 外部 Bindless 纹理槽的应用图标槽位（若有）。
    pub icon_slot: Option<u32>,
    /// 推荐的居中图标逻辑尺寸。
    pub icon_size: f32,
    /// 是否由最大超时兜底触发退出。
    pub timed_out: bool,
}

/// 单次状态推进结果。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SplashTickResult {
    /// 本次推进是否首次触发了最大超时兜底（宿主应调用 `on_startup_timeout`）。
    pub just_timed_out: bool,
    /// 启动画面阶段或淡出进度是否要求继续重绘。
    pub needs_redraw: bool,
}

/// 纯 CPU 启动画面状态机（无窗口/GPU 依赖，支持确定性单元测试）。
#[derive(Clone, Debug)]
pub struct SplashController {
    config: SplashConfig,
    start: Instant,
    fade_start: Option<Instant>,
    phase: SplashPhase,
    reduced_motion: bool,
    timed_out: bool,
}

impl SplashController {
    /// 按显式 `reduced_motion` 构造启动画面状态机（便于纯 CPU 确定性测试）。
    #[must_use]
    pub fn new(config: SplashConfig, start: Instant, reduced_motion: bool) -> Self {
        let phase = if config.enabled {
            SplashPhase::Showing
        } else {
            SplashPhase::Done
        };
        Self {
            config,
            start,
            fade_start: None,
            phase,
            reduced_motion,
            timed_out: false,
        }
    }

    /// 自动读取操作系统减弱动态效果设置并构造状态机。
    #[must_use]
    pub fn with_system_motion(config: SplashConfig, start: Instant) -> Self {
        Self::new(config, start, unbound_platform::prefers_reduced_motion())
    }

    /// 返回当前配置只读引用。
    #[must_use]
    pub const fn config(&self) -> &SplashConfig {
        &self.config
    }

    /// 返回当前阶段。
    #[must_use]
    pub const fn phase(&self) -> SplashPhase {
        self.phase
    }

    /// 启动画面是否仍处于活跃态（`Showing` 或 `FadingOut`）。
    #[must_use]
    pub const fn is_active(&self) -> bool {
        !matches!(self.phase, SplashPhase::Done)
    }

    /// 是否处于纯启动等待阶段（此时隐藏标题栏主副标题文本）。
    #[must_use]
    pub const fn is_showing(&self) -> bool {
        matches!(self.phase, SplashPhase::Showing)
    }

    /// 是否已触发最大超时兜底。
    #[must_use]
    pub const fn timed_out(&self) -> bool {
        self.timed_out
    }

    /// 计算给定时刻下启动画面的不透明度（`0.0..=1.0`）。
    #[must_use]
    pub fn opacity(&self, now: Instant) -> f32 {
        match self.phase {
            SplashPhase::Showing => 1.0,
            SplashPhase::Done => 0.0,
            SplashPhase::FadingOut => {
                if self.reduced_motion || self.config.fade_duration.is_zero() {
                    return 0.0;
                }
                let fade_start = self.fade_start.unwrap_or(now);
                let elapsed = now.saturating_duration_since(fade_start);
                let t = (elapsed.as_secs_f32() / self.config.fade_duration.as_secs_f32())
                    .clamp(0.0, 1.0);
                // 三次平滑缓出，避免末端生硬跳变。
                let eased = 1.0 - (1.0 - t).powi(3);
                (1.0 - eased).clamp(0.0, 1.0)
            }
        }
    }

    /// 构造当前帧的 [`SplashFrame`] 快照。
    #[must_use]
    pub fn frame(&self, now: Instant, icon_slot: Option<u32>) -> SplashFrame {
        SplashFrame {
            phase: self.phase,
            opacity: self.opacity(now),
            elapsed: now.saturating_duration_since(self.start),
            icon_slot,
            icon_size: self.config.icon_size.max(32.0),
            timed_out: self.timed_out,
        }
    }

    /// 根据当前时刻与双阶段就绪信号推进状态机。
    pub fn tick(&mut self, now: Instant, handle_ready: bool, app_ready: bool) -> SplashTickResult {
        match self.phase {
            SplashPhase::Done => SplashTickResult::default(),
            SplashPhase::Showing => {
                let elapsed = now.saturating_duration_since(self.start);
                let ready = handle_ready || app_ready;
                let min_met = elapsed >= self.config.min_duration;
                let reached_timeout =
                    !self.config.max_timeout.is_zero() && elapsed >= self.config.max_timeout;

                let mut just_timed_out = false;
                if (ready && min_met) || reached_timeout {
                    if reached_timeout && !ready {
                        self.timed_out = true;
                        just_timed_out = true;
                    }
                    if self.reduced_motion || self.config.fade_duration.is_zero() {
                        self.phase = SplashPhase::Done;
                    } else {
                        self.phase = SplashPhase::FadingOut;
                        self.fade_start = Some(now);
                    }
                    return SplashTickResult {
                        just_timed_out,
                        needs_redraw: true,
                    };
                }

                SplashTickResult {
                    just_timed_out: false,
                    needs_redraw: self.config.show_progress_ring,
                }
            }
            SplashPhase::FadingOut => {
                let fade_start = self.fade_start.unwrap_or(now);
                let elapsed = now.saturating_duration_since(fade_start);
                if self.reduced_motion
                    || self.config.fade_duration.is_zero()
                    || elapsed >= self.config.fade_duration
                {
                    self.phase = SplashPhase::Done;
                }
                SplashTickResult {
                    just_timed_out: false,
                    needs_redraw: true,
                }
            }
        }
    }

    /// 返回下一次需要唤醒状态机的剩余时长；进入 [`SplashPhase::Done`] 后返回 `None`。
    #[must_use]
    pub fn next_wake_delay(&self, now: Instant) -> Option<Duration> {
        match self.phase {
            SplashPhase::Done => None,
            SplashPhase::FadingOut => Some(Duration::from_millis(8)),
            SplashPhase::Showing => {
                if self.config.show_progress_ring {
                    return Some(Duration::from_millis(16));
                }
                let elapsed = now.saturating_duration_since(self.start);
                if elapsed < self.config.min_duration {
                    Some(self.config.min_duration.saturating_sub(elapsed))
                } else if !self.config.max_timeout.is_zero() && elapsed < self.config.max_timeout {
                    Some(self.config.max_timeout.saturating_sub(elapsed))
                } else {
                    Some(Duration::ZERO)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splash_respects_min_duration_and_fades_out() {
        let t0 = Instant::now();
        let cfg = SplashConfig {
            min_duration: Duration::from_millis(180),
            max_timeout: Duration::from_secs(5),
            fade_duration: Duration::from_millis(180),
            ..SplashConfig::default()
        };
        let mut ctrl = SplashController::new(cfg, t0, false);
        assert_eq!(ctrl.phase(), SplashPhase::Showing);
        assert!((ctrl.opacity(t0) - 1.0).abs() < f32::EPSILON);

        // 即使应用立即就绪，未满 min_duration 时仍维持 Showing 防止闪烁。
        let r1 = ctrl.tick(t0 + Duration::from_millis(100), true, true);
        assert_eq!(ctrl.phase(), SplashPhase::Showing);
        assert!(!r1.just_timed_out);

        // 满 180ms 后进入淡出阶段。
        let t_fade = t0 + Duration::from_millis(180);
        let r2 = ctrl.tick(t_fade, true, false);
        assert_eq!(ctrl.phase(), SplashPhase::FadingOut);
        assert!(r2.needs_redraw);
        assert!(!r2.just_timed_out);

        // 淡出中段不透明度严格落在 (0, 1)。
        let mid = ctrl.opacity(t_fade + Duration::from_millis(90));
        assert!(mid > 0.0 && mid < 1.0, "mid opacity was {mid}");

        // 淡出结束后进入 Done，彻底释放重绘需求。
        let _ = ctrl.tick(t_fade + Duration::from_millis(180), true, false);
        assert_eq!(ctrl.phase(), SplashPhase::Done);
        assert_eq!(ctrl.opacity(t_fade + Duration::from_millis(180)), 0.0);
        assert!(
            ctrl.next_wake_delay(t_fade + Duration::from_millis(200))
                .is_none()
        );
    }

    #[test]
    fn splash_triggers_timeout_when_never_ready() {
        let t0 = Instant::now();
        let cfg = SplashConfig {
            min_duration: Duration::from_millis(180),
            max_timeout: Duration::from_secs(2),
            fade_duration: Duration::from_millis(100),
            ..SplashConfig::default()
        };
        let mut ctrl = SplashController::new(cfg, t0, false);

        // 1 秒后仍未就绪，停留在 Showing。
        let _ = ctrl.tick(t0 + Duration::from_secs(1), false, false);
        assert_eq!(ctrl.phase(), SplashPhase::Showing);
        assert!(!ctrl.timed_out());

        // 2 秒超时兜底触发并开始淡出。
        let r = ctrl.tick(t0 + Duration::from_secs(2), false, false);
        assert!(r.just_timed_out);
        assert!(ctrl.timed_out());
        assert_eq!(ctrl.phase(), SplashPhase::FadingOut);
    }

    #[test]
    fn splash_skips_fade_when_reduced_motion_enabled() {
        let t0 = Instant::now();
        let cfg = SplashConfig::default();
        let mut ctrl = SplashController::new(cfg, t0, true);
        let _ = ctrl.tick(t0 + Duration::from_millis(200), true, true);
        assert_eq!(ctrl.phase(), SplashPhase::Done);
    }

    #[test]
    fn startup_handle_marks_ready_and_wakes() {
        let woken = Arc::new(AtomicBool::new(false));
        let woken_flag = Arc::clone(&woken);
        let wake = WakeHandle::new();
        wake.set(Arc::new(move || {
            woken_flag.store(true, Ordering::Release);
        }));
        let handle = StartupHandle::new(wake);
        assert!(!handle.is_ready());
        handle.mark_ready();
        assert!(handle.is_ready());
        assert!(woken.load(Ordering::Acquire));
    }
}
