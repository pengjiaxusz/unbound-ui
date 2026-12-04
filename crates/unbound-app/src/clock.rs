//! 统一时钟抽象：为无头测试与控制面提供确定性虚拟时钟，真机 GUI 保留墙钟。

use std::time::Instant;

/// 确定性虚拟时钟默认单帧步长（60 Hz，约 16.667ms）。
pub const VIRTUAL_FRAME_DT_SECS: f32 = 1.0 / 60.0;

/// 浮点时间步进收敛容差（秒），用于避免尾差产生极小微步。
const STEP_EPSILON_SECS: f64 = 1e-6;

/// 运行时时钟模式。
#[derive(
    Copy, Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "camelCase")]
pub enum ClockMode {
    /// 确定性虚拟时钟：无 `sleep`，以固定帧步长精确推进，用于 L2/L3 与 `--headless --ctl`。
    #[default]
    Virtual,
    /// 真实墙钟：基于系统单调时钟采样，用于真机 GUI 交互运行。
    Wall,
}

/// 单次时钟推进的统计回执。
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ClockAdvanceReport {
    /// 请求推进的毫秒数。
    pub requested_ms: u64,
    /// 实际拆分的帧步进次数。
    pub steps: usize,
    /// 本次使用的基准帧步长（秒）。
    pub frame_dt_secs: f32,
    /// 本次累计推进的秒数。
    pub total_secs: f64,
    /// 推进完成后的当前时钟时间戳（毫秒）。
    pub now_ms: u64,
}

/// 统一测试与运行时时钟。
///
/// 在 [`ClockMode::Virtual`] 下不调用任何线程休眠，完全按固定帧步长（默认 `1.0 / 60.0` 秒）
/// 确定性推进虚拟时间；在 [`ClockMode::Wall`] 下保留系统单调墙钟读数。
#[derive(Clone, Debug)]
pub struct TestClock {
    mode: ClockMode,
    frame_dt_secs: f32,
    virtual_elapsed_secs: f64,
    wall_origin: Instant,
    wall_last_sample: Instant,
}

impl Default for TestClock {
    fn default() -> Self {
        Self::virtual_default()
    }
}

impl TestClock {
    /// 创建默认确定性虚拟时钟（步长 `1.0 / 60.0` 秒）。
    #[must_use]
    pub fn virtual_default() -> Self {
        Self::new(ClockMode::Virtual)
    }

    /// 创建真机墙钟实例。
    #[must_use]
    pub fn wall() -> Self {
        Self::new(ClockMode::Wall)
    }

    /// 按指定模式创建时钟实例。
    #[must_use]
    pub fn new(mode: ClockMode) -> Self {
        let now = Instant::now();
        Self {
            mode,
            frame_dt_secs: VIRTUAL_FRAME_DT_SECS,
            virtual_elapsed_secs: 0.0,
            wall_origin: now,
            wall_last_sample: now,
        }
    }

    /// 配置虚拟时钟固定帧步长（秒），非正或非有限值将被忽略并保留原值。
    #[must_use]
    pub fn with_frame_dt(mut self, dt_secs: f32) -> Self {
        if dt_secs.is_finite() && dt_secs > 0.0 {
            self.frame_dt_secs = dt_secs;
        }
        self
    }

    /// 返回当前时钟模式。
    #[must_use]
    pub const fn mode(&self) -> ClockMode {
        self.mode
    }

    /// 返回当前配置的基准帧步长（秒）。
    #[must_use]
    pub const fn frame_dt_secs(&self) -> f32 {
        self.frame_dt_secs
    }

    /// 返回自时钟创建以来经过的秒数。
    #[must_use]
    pub fn now_secs(&self) -> f64 {
        match self.mode {
            ClockMode::Virtual => self.virtual_elapsed_secs,
            ClockMode::Wall => self.wall_origin.elapsed().as_secs_f64(),
        }
    }

    /// 返回自时钟创建以来经过的毫秒数（四舍五入取整）。
    #[must_use]
    pub fn now_ms(&self) -> u64 {
        (self.now_secs() * 1000.0).round().max(0.0) as u64
    }

    /// 采样自上次调用以来经过的墙钟增量（秒）。
    ///
    /// 在 [`ClockMode::Virtual`] 下返回固定帧步长 [`Self::frame_dt_secs`] 并推进一帧。
    pub fn sample_delta_secs(&mut self) -> f32 {
        match self.mode {
            ClockMode::Virtual => {
                let dt = self.frame_dt_secs;
                self.virtual_elapsed_secs += f64::from(dt);
                dt
            }
            ClockMode::Wall => {
                let now = Instant::now();
                let dt = now
                    .saturating_duration_since(self.wall_last_sample)
                    .as_secs_f32();
                self.wall_last_sample = now;
                dt
            }
        }
    }

    /// 以固定帧步长推进 `ms` 毫秒，绝不调用 `sleep`。
    pub fn advance_ms(&mut self, ms: u64) -> ClockAdvanceReport {
        self.advance_ms_with(ms, |_| {})
    }

    /// 以固定帧步长推进 `ms` 毫秒，并在每一帧步进时回调 `on_step(dt_secs)`。
    ///
    /// 若 `ms` 为 `0`，则不执行任何步进；若 `ms` 不是单帧步长的整数倍，
    /// 前若干步严格使用 `frame_dt_secs`，最后一步补齐精确尾差，使累计时间与 `ms` 精确一致。
    pub fn advance_ms_with<F>(&mut self, ms: u64, mut on_step: F) -> ClockAdvanceReport
    where
        F: FnMut(f32),
    {
        if ms == 0 {
            return ClockAdvanceReport {
                requested_ms: 0,
                steps: 0,
                frame_dt_secs: self.frame_dt_secs,
                total_secs: 0.0,
                now_ms: self.now_ms(),
            };
        }

        let target_secs = (ms as f64) / 1000.0;
        let step_secs = f64::from(self.frame_dt_secs);
        let mut remaining = target_secs;
        let mut steps = 0usize;
        let mut advanced = 0.0f64;

        while remaining > STEP_EPSILON_SECS {
            let dt_f64 = if remaining + STEP_EPSILON_SECS >= step_secs {
                step_secs
            } else {
                remaining
            };
            let dt = dt_f64 as f32;
            if self.mode == ClockMode::Virtual {
                self.virtual_elapsed_secs += dt_f64;
            }
            on_step(dt);
            advanced += dt_f64;
            remaining = (remaining - dt_f64).max(0.0);
            steps += 1;
        }

        ClockAdvanceReport {
            requested_ms: ms,
            steps,
            frame_dt_secs: self.frame_dt_secs,
            total_secs: advanced,
            now_ms: self.now_ms(),
        }
    }

    /// 连续推进 `count` 个完整固定帧步长，并在每帧回调 `on_step(dt_secs)`。
    pub fn advance_frames_with<F>(&mut self, count: usize, mut on_step: F) -> ClockAdvanceReport
    where
        F: FnMut(f32),
    {
        let dt = self.frame_dt_secs;
        let dt_f64 = f64::from(dt);
        for _ in 0..count {
            if self.mode == ClockMode::Virtual {
                self.virtual_elapsed_secs += dt_f64;
            }
            on_step(dt);
        }
        let total_secs = dt_f64 * (count as f64);
        ClockAdvanceReport {
            requested_ms: (total_secs * 1000.0).round().max(0.0) as u64,
            steps: count,
            frame_dt_secs: dt,
            total_secs,
            now_ms: self.now_ms(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_clock_advances_500ms_in_30_fixed_steps() {
        let mut clock = TestClock::virtual_default();
        let mut seen = Vec::new();
        let report = clock.advance_ms_with(500, |dt| seen.push(dt));
        assert_eq!(report.requested_ms, 500);
        assert_eq!(report.steps, 30);
        assert_eq!(seen.len(), 30);
        assert!(
            seen.iter()
                .all(|&dt| (dt - VIRTUAL_FRAME_DT_SECS).abs() < 1e-6)
        );
        assert_eq!(clock.now_ms(), 500);
        assert_eq!(report.now_ms, 500);
    }

    #[test]
    fn virtual_clock_handles_zero_and_fractional_ms() {
        let mut clock = TestClock::virtual_default();
        let zero = clock.advance_ms(0);
        assert_eq!(zero.steps, 0);
        assert_eq!(clock.now_ms(), 0);

        let mut dts = Vec::new();
        let report = clock.advance_ms_with(25, |dt| dts.push(dt));
        assert_eq!(report.steps, 2);
        assert!((dts[0] - VIRTUAL_FRAME_DT_SECS).abs() < 1e-6);
        assert!((dts[1] - (0.025 - VIRTUAL_FRAME_DT_SECS)).abs() < 1e-5);
        assert_eq!(clock.now_ms(), 25);
    }

    #[test]
    fn wall_clock_reports_wall_mode() {
        let clock = TestClock::wall();
        assert_eq!(clock.mode(), ClockMode::Wall);
        assert!((clock.frame_dt_secs() - VIRTUAL_FRAME_DT_SECS).abs() < 1e-6);
    }
}
