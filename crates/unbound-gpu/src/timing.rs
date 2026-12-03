//! GPU 时间戳查询。
//!
//! 设计文档中的验收表规定了 GPU 耗时预算——10 万个带阴影圆角画布节点 1.5 ms、
//! 1 万条 Bézier 连接线 0.8 ms。未经过测量的预算只是空谈，因此渲染器通过时间戳
//! 包围各阶段工作并报告真实耗时。
//!
//! 机制采用标准方式：`u64` 时间戳查询池、在目标区间前后调用 `vkCmdWriteTimestamp`，
//! 再通过 `vkGetQueryPoolResults` 读回宿主可见内存。原始值为 GPU 时钟滴答数，
//! 通过设备的 `timestampPeriod` 换算为纳秒。

use ash::vk;

use crate::device::{Gpu, GpuError};

/// 单帧按阶段拆分的 GPU 耗时。
///
/// 每个数值均为*累计值*：即从帧开始到该阶段结束经过的毫秒数。
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct FrameTiming {
    /// Scatter（增量上传）阶段结束时刻。
    pub scatter_ms: f32,
    /// 视口剔除阶段结束时刻。
    pub cull_ms: f32,
    /// 基数排序阶段结束时刻。
    pub sort_ms: f32,
    /// 间接绘制命令压缩阶段结束时刻。
    pub indirect_ms: f32,
    /// 图形渲染 Pass 结束时刻。
    pub graphics_ms: f32,
    /// 整帧结束时刻。
    pub total_ms: f32,
}

impl FrameTiming {
    /// 从原始 64 位时间戳切片与设备周期（纳秒/滴答）构建帧阶段耗时。
    ///
    /// 至少需要 6 个时间戳（起始 + 5 个阶段）；任一倒退时间戳会安全钳制为 `0.0`。
    #[must_use]
    pub fn from_ticks(raw: &[u64], period_ns: f32) -> Option<Self> {
        if raw.len() < 6 || period_ns <= 0.0 || !period_ns.is_finite() {
            return None;
        }
        let base = raw[0];
        let at = |index: usize| -> f32 {
            let tick = raw[index];
            if tick < base {
                0.0
            } else {
                (tick - base) as f32 * period_ns / 1_000_000.0
            }
        };
        let total = at(5);
        Some(Self {
            scatter_ms: at(1),
            cull_ms: at(2),
            sort_ms: at(3),
            indirect_ms: at(4),
            graphics_ms: total,
            total_ms: total,
        })
    }

    /// 返回各阶段独立增量耗时（毫秒）：`(scatter, cull, sort, indirect, graphics)`。
    #[must_use]
    pub fn stage_durations_ms(&self) -> (f32, f32, f32, f32, f32) {
        let scatter = self.scatter_ms.max(0.0);
        let cull = (self.cull_ms - self.scatter_ms).max(0.0);
        let sort = (self.sort_ms - self.cull_ms).max(0.0);
        let indirect = (self.indirect_ms - self.sort_ms).max(0.0);
        let graphics = (self.graphics_ms - self.indirect_ms).max(0.0);
        (scatter, cull, sort, indirect, graphics)
    }
}

/// 按在飞帧槽位轮转的纯状态跟踪器，用于零阻塞退役槽位时间戳管理与单元测试。
#[derive(Clone, Debug)]
pub struct TimestampSlotTracker {
    slot_count: usize,
    enabled: bool,
    recorded: Vec<bool>,
    last_timing: Option<FrameTiming>,
}

impl TimestampSlotTracker {
    /// 创建拥有 `slot_count` 个在飞帧槽位的状态跟踪器（默认关闭）。
    #[must_use]
    pub fn new(slot_count: usize) -> Self {
        let count = slot_count.max(1);
        Self {
            slot_count: count,
            enabled: false,
            recorded: vec![false; count],
            last_timing: None,
        }
    }

    /// 切换按需计时开关；关闭时立即清空已录制标记与缓存耗时，保证零残留与零查询开销。
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.recorded.fill(false);
            self.last_timing = None;
        }
    }

    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    #[must_use]
    pub const fn last_timing(&self) -> Option<FrameTiming> {
        self.last_timing
    }

    /// 槽位 `slot` 是否存在已录制且尚未读回的退役查询。
    #[must_use]
    pub fn has_pending_readback(&self, slot: usize) -> bool {
        self.enabled && self.recorded.get(slot).copied().unwrap_or(false)
    }

    /// 标记槽位 `slot` 已在本帧录制时间戳。
    pub fn mark_recorded(&mut self, slot: usize) {
        if self.enabled {
            if let Some(flag) = self.recorded.get_mut(slot) {
                *flag = true;
            }
        }
    }

    /// 消费槽位 `slot` 的退役读回结果；返回最新有效 [`FrameTiming`]。
    pub fn finish_readback(
        &mut self,
        slot: usize,
        timing: Option<FrameTiming>,
    ) -> Option<FrameTiming> {
        if let Some(flag) = self.recorded.get_mut(slot) {
            *flag = false;
        }
        if let Some(t) = timing {
            self.last_timing = Some(t);
        }
        self.last_timing
    }

    /// 返回槽位总数。
    #[must_use]
    pub const fn slot_count(&self) -> usize {
        self.slot_count
    }
}

/// 按 `frames_in_flight` 槽位隔离的按需非阻塞 GPU 时间戳查询环（ADR-0071）。
#[derive(Debug)]
pub struct TimestampRing {
    pool: vk::QueryPool,
    marks_per_slot: u32,
    period: f32,
    tracker: TimestampSlotTracker,
    last_raw: Vec<u64>,
}

impl TimestampRing {
    /// 创建可容纳 `slot_count` 个在飞帧、每帧 `marks_per_slot` 个标记的查询环。
    ///
    /// # Errors
    /// 查询池创建失败时返回 [`GpuError::Vulkan`]。
    pub fn new(gpu: &Gpu, slot_count: usize, marks_per_slot: u32) -> Result<Self, GpuError> {
        let slots = slot_count.max(1);
        let marks = marks_per_slot.max(1);
        let total = (slots as u32).saturating_mul(marks);
        let info = vk::QueryPoolCreateInfo::default()
            .query_type(vk::QueryType::TIMESTAMP)
            .query_count(total);
        let pool =
            unsafe { gpu.device.create_query_pool(&info, None) }.map_err(GpuError::Vulkan)?;
        Ok(Self {
            pool,
            marks_per_slot: marks,
            period: gpu.properties.limits.timestamp_period,
            tracker: TimestampSlotTracker::new(slots),
            last_raw: Vec::new(),
        })
    }

    /// 启停按需 GPU 时间戳采集。关闭时不再录制任何查询并清空缓存结果。
    pub fn set_enabled(&mut self, enabled: bool) {
        self.tracker.set_enabled(enabled);
        if !enabled {
            self.last_raw.clear();
        }
    }

    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.tracker.is_enabled()
    }

    #[must_use]
    pub const fn last_timing(&self) -> Option<FrameTiming> {
        self.tracker.last_timing()
    }

    /// 在目标槽位围栏已完成（帧已退役）的前提下，零阻塞读回该槽位时间戳。
    ///
    /// 仅当监测已开启且该槽位曾录制过查询时才访问 Vulkan；若驱动返回 `VK_NOT_READY`
    /// 则直接沿用上一帧缓存值，绝不阻塞热路径。
    pub fn try_read_retired(&mut self, gpu: &Gpu, slot: usize) -> Option<FrameTiming> {
        if !self.tracker.has_pending_readback(slot) {
            return self.tracker.last_timing();
        }
        let first = (slot as u32).saturating_mul(self.marks_per_slot);
        let mut raw = vec![0u64; self.marks_per_slot as usize];
        let result = unsafe {
            gpu.device.get_query_pool_results(
                self.pool,
                first,
                &mut raw,
                vk::QueryResultFlags::TYPE_64,
            )
        };
        match result {
            Ok(()) => {
                let timing = FrameTiming::from_ticks(&raw, self.period);
                self.last_raw = raw;
                self.tracker.finish_readback(slot, timing)
            }
            Err(vk::Result::NOT_READY) => self.tracker.last_timing(),
            Err(_) => self.tracker.finish_readback(slot, None),
        }
    }

    /// 重置指定槽位并写入起始标记（仅在启用时执行）。
    ///
    /// # Safety
    /// 调用方须保证 `cmd` 处于录制状态、属于 `gpu`，且 `slot` 对应前序帧已退役。
    pub unsafe fn begin_slot(
        &mut self,
        gpu: &Gpu,
        cmd: vk::CommandBuffer,
        slot: usize,
    ) -> Result<(), GpuError> {
        if !self.tracker.is_enabled() {
            return Ok(());
        }
        let first = (slot as u32).saturating_mul(self.marks_per_slot);
        if gpu.features.host_query_reset {
            unsafe {
                gpu.device
                    .reset_query_pool(self.pool, first, self.marks_per_slot)
            };
        } else {
            unsafe {
                gpu.device
                    .cmd_reset_query_pool(cmd, self.pool, first, self.marks_per_slot);
            }
        }
        unsafe {
            gpu.device.cmd_write_timestamp(
                cmd,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                self.pool,
                first,
            );
        }
        self.tracker.mark_recorded(slot);
        Ok(())
    }

    /// 向指定槽位写入阶段时间戳标记（关闭时为空操作）。
    ///
    /// # Safety
    /// 调用方须保证 `cmd` 处于录制状态且属于 `gpu`。
    pub unsafe fn write_at(
        &self,
        gpu: &Gpu,
        cmd: vk::CommandBuffer,
        slot: usize,
        mark_index: u32,
        stage: vk::PipelineStageFlags,
    ) {
        if !self.tracker.is_enabled() || mark_index >= self.marks_per_slot {
            return;
        }
        let query = (slot as u32)
            .saturating_mul(self.marks_per_slot)
            .saturating_add(mark_index);
        unsafe {
            gpu.device.cmd_write_timestamp(cmd, stage, self.pool, query);
        }
    }

    /// 阻塞读回指定槽位（供离屏基准测试 `read_gpu_ms` / `read_frame_timing` 复用）。
    ///
    /// # Errors
    /// 读取查询池失败时返回 [`GpuError::Vulkan`]。
    pub fn read_slot_blocking(&mut self, gpu: &Gpu, slot: usize) -> Result<FrameTiming, GpuError> {
        let first = (slot as u32).saturating_mul(self.marks_per_slot);
        let mut raw = vec![0u64; self.marks_per_slot as usize];
        unsafe {
            gpu.device.get_query_pool_results(
                self.pool,
                first,
                &mut raw,
                vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT,
            )
        }
        .map_err(GpuError::Vulkan)?;
        let timing = FrameTiming::from_ticks(&raw, self.period).unwrap_or_default();
        self.last_raw = raw;
        self.tracker.finish_readback(slot, Some(timing));
        Ok(timing)
    }

    /// 读回最近一次原始时间戳中任意两点的差值（毫秒）。
    #[must_use]
    pub fn last_elapsed_ms(&self, from: usize, to: usize) -> Option<f32> {
        let start = self.last_raw.get(from).copied()?;
        let end = self.last_raw.get(to).copied()?;
        if end < start {
            return None;
        }
        Some((end - start) as f32 * self.period / 1_000_000.0)
    }

    /// 销毁底层查询池。
    pub fn destroy(&self, gpu: &Gpu) {
        unsafe { gpu.device.destroy_query_pool(self.pool, None) };
    }
}

/// GPU 时间戳查询池。
#[derive(Debug)]
pub struct TimestampScope {
    pool: vk::QueryPool,
    /// 查询池中的时间戳数量。
    pub count: u32,
    /// 每个时间戳滴答对应的纳秒数。
    period: f32,
    /// 最近一次读回的原始 GPU 滴答值。
    ///
    /// 原始值以 `u64` 保留：它们是 10^18 量级的绝对时间戳，若先转为 `f32` 毫秒
    /// 会把本模块旨在测量的微小时间差完全舍入丢失。
    raw: Vec<u64>,
}

impl TimestampScope {
    /// 创建包含 `count` 个时间戳的作用域。
    ///
    /// # Errors
    /// 当查询池创建失败时返回 [`GpuError::Vulkan`]。
    pub fn new(gpu: &Gpu, count: u32) -> Result<Self, GpuError> {
        let count = count.max(1);
        let info = vk::QueryPoolCreateInfo::default()
            .query_type(vk::QueryType::TIMESTAMP)
            .query_count(count);
        let pool =
            unsafe { gpu.device.create_query_pool(&info, None) }.map_err(GpuError::Vulkan)?;
        Ok(Self {
            pool,
            count,
            period: gpu.properties.limits.timestamp_period,
            raw: Vec::new(),
        })
    }

    /// 原始时钟周期（每滴答对应的纳秒数）。
    #[must_use]
    pub const fn period(&self) -> f32 {
        self.period
    }

    /// 重置查询池中的所有时间戳。
    ///
    /// 当 `hostQueryReset` 可用时在宿主端执行重置：录制在命令缓冲区内的重置
    /// 可能与随后的写入发生竞态，驱动有权对两者重排序。
    ///
    /// 若设备不支持该特性，则必须将重置命令录制到命令缓冲区中以保证顺序先于
    /// 后续时间戳写入，此时请调用 [`Self::reset_in_command_buffer`]。
    ///
    /// # Errors
    /// 当宿主端无法重置查询池时返回 [`GpuError::UnsupportedFeatures`]。
    pub fn reset(&self, gpu: &Gpu) -> Result<(), GpuError> {
        if gpu.features.host_query_reset {
            // SAFETY: 查询池当前未被使用：使用过它的帧已退役。
            unsafe { gpu.device.reset_query_pool(self.pool, 0, self.count) };
            Ok(())
        } else {
            Err(GpuError::UnsupportedFeatures(vec!["hostQueryReset"]))
        }
    }

    /// 在命令缓冲区内录制查询池重置命令。
    ///
    /// 这是不支持 `hostQueryReset` 设备上的回退方案：重置必须先于后续时间戳写入，
    /// 唯有录制进命令缓冲区才能保证该顺序。
    ///
    /// # Safety
    /// 命令缓冲区必须处于录制状态、属于 `gpu`，且尚未包含针对本查询池的时间戳。
    pub unsafe fn reset_in_command_buffer(&self, gpu: &Gpu, cmd: vk::CommandBuffer) {
        // SAFETY: 调用方保证命令缓冲区处于录制状态且属于 `gpu`。
        unsafe {
            gpu.device
                .cmd_reset_query_pool(cmd, self.pool, 0, self.count);
        }
    }

    /// 向命令缓冲区写入一个时间戳。
    ///
    /// 管线阶段决定时间戳的采样时机。此处刻意避免使用 `ALL_COMMANDS`：
    /// 它会强制排空整条命令缓冲区，使标记失去定位慢速阶段的作用。
    ///
    /// # Safety
    /// 命令缓冲区必须处于录制状态且属于 `gpu`。
    pub unsafe fn write_at(
        &self,
        gpu: &Gpu,
        command_buffer: vk::CommandBuffer,
        index: u32,
        stage: vk::PipelineStageFlags,
    ) {
        // SAFETY: 调用方保证命令缓冲区处于录制状态且属于 `gpu`。
        unsafe {
            gpu.device
                .cmd_write_timestamp(command_buffer, stage, self.pool, index);
        }
    }

    /// 向命令缓冲区写入一个时间戳。
    ///
    /// # Safety
    /// 命令缓冲区必须处于录制状态且属于 `gpu`。
    pub unsafe fn write(&self, gpu: &Gpu, command_buffer: vk::CommandBuffer, index: u32) {
        // SAFETY: 调用方保证命令缓冲区处于录制状态。
        unsafe {
            self.write_at(
                gpu,
                command_buffer,
                index,
                vk::PipelineStageFlags::ALL_COMMANDS,
            )
        };
    }

    /// 读回所有时间戳。
    ///
    /// 返回以任意零点为基准的毫秒时间戳。
    ///
    /// # Errors
    /// 当无法获取查询结果时返回 [`GpuError::Vulkan`]。
    pub fn read(&mut self, gpu: &Gpu) -> Result<Vec<f32>, GpuError> {
        let mut raw = vec![0u64; self.count as usize];
        let result = unsafe {
            gpu.device.get_query_pool_results(
                self.pool,
                0,
                &mut raw,
                vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT,
            )
        };
        result.map_err(GpuError::Vulkan)?;
        self.raw = raw;
        Ok(self.values())
    }

    /// 计算两个时间戳之间经过的毫秒数。
    ///
    /// 差值在原始 64 位滴答上完成，仅将*差值*转换为浮点数。
    ///
    /// 若该对时间戳未测量或结果不可用则返回 `None`。
    #[must_use]
    pub fn elapsed_ms(&self, from: usize, to: usize) -> Option<f32> {
        let start = self.raw.get(from).copied()?;
        let end = self.raw.get(to).copied()?;
        if end < start {
            return None;
        }
        Some((end - start) as f32 * self.period / 1_000_000.0)
    }

    /// 实际读回的时间戳数量。
    #[must_use]
    pub fn raw_len(&self) -> usize {
        self.raw.len()
    }

    /// 帧耗时明细（累计毫秒数）。
    #[must_use]
    pub fn frame_timing(&self) -> FrameTiming {
        let at = |index: usize| self.elapsed_ms(0, index).unwrap_or(0.0);
        FrameTiming {
            scatter_ms: at(1),
            cull_ms: at(2),
            sort_ms: at(3),
            indirect_ms: at(4),
            graphics_ms: at(5),
            total_ms: at(5),
        }
    }

    /// 最近一次读回的时间戳值（毫秒）。
    ///
    /// 该值为绝对值且数值很大，仅作调试参考；测量时间段请使用 [`Self::elapsed_ms`]。
    #[must_use]
    pub fn values(&self) -> Vec<f32> {
        self.raw
            .iter()
            .map(|value| *value as f32 * self.period / 1_000_000.0)
            .collect()
    }

    /// 销毁查询池。
    pub fn destroy(&self, gpu: &Gpu) {
        unsafe { gpu.device.destroy_query_pool(self.pool, None) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope(raw: Vec<u64>) -> TimestampScope {
        TimestampScope {
            pool: vk::QueryPool::null(),
            count: 4,
            period: 1.0,
            raw,
        }
    }

    #[test]
    fn an_unmeasured_pair_has_no_duration() {
        assert_eq!(scope(Vec::new()).elapsed_ms(0, 1), None);
    }

    #[test]
    fn the_duration_is_the_difference_between_two_ticks() {
        let scope = scope(vec![10, 2_500_010, 10_000_010, 10_000_010]);
        assert_eq!(scope.elapsed_ms(0, 1), Some(2.5));
        assert_eq!(scope.elapsed_ms(1, 2), Some(7.5));
        assert_eq!(scope.elapsed_ms(2, 3), Some(0.0));
    }

    #[test]
    fn a_backwards_pair_is_rejected() {
        assert_eq!(scope(vec![12, 10]).elapsed_ms(0, 1), None);
    }

    #[test]
    fn a_large_absolute_timestamp_does_not_swallow_the_difference() {
        // 绝对 GPU 时间戳约为 10^18 滴答；直接用 `f32` 会把 2 毫秒的差值完全舍入掉。
        let base = 1_794_370_484_994_390_592u64;
        let scope = scope(vec![base, base + 2_000_000, base + 4_000_000]);
        assert_eq!(scope.elapsed_ms(0, 1), Some(2.0));
        assert_eq!(scope.elapsed_ms(0, 2), Some(4.0));
    }

    #[test]
    fn frame_timing_from_ticks_and_stage_deltas() {
        let ticks = [
            1_000u64, 1_500_000, 2_500_000, 4_000_000, 4_500_000, 8_000_000,
        ];
        let timing = FrameTiming::from_ticks(&ticks, 1.0).expect("valid ticks");
        assert!((timing.total_ms - 7.999).abs() < 0.01);
        let (scatter, cull, sort, indirect, graphics) = timing.stage_durations_ms();
        assert!((scatter - 1.499).abs() < 0.01);
        assert!((cull - 1.0).abs() < 0.01);
        assert!((sort - 1.5).abs() < 0.01);
        assert!((indirect - 0.5).abs() < 0.01);
        assert!((graphics - 3.5).abs() < 0.01);
        assert!(FrameTiming::from_ticks(&[0, 1], 1.0).is_none());
        assert!(FrameTiming::from_ticks(&ticks, 0.0).is_none());
    }

    #[test]
    fn slot_tracker_respects_on_demand_enable_and_retired_readback() {
        let mut tracker = TimestampSlotTracker::new(2);
        assert!(!tracker.is_enabled());
        assert_eq!(tracker.last_timing(), None);
        tracker.mark_recorded(0);
        assert!(!tracker.has_pending_readback(0));

        tracker.set_enabled(true);
        assert!(tracker.is_enabled());
        tracker.mark_recorded(0);
        assert!(tracker.has_pending_readback(0));
        assert!(!tracker.has_pending_readback(1));

        let sample = FrameTiming {
            total_ms: 3.2,
            graphics_ms: 3.2,
            ..FrameTiming::default()
        };
        assert_eq!(tracker.finish_readback(0, Some(sample)), Some(sample));
        assert!(!tracker.has_pending_readback(0));
        assert_eq!(tracker.last_timing(), Some(sample));

        tracker.set_enabled(false);
        assert!(!tracker.is_enabled());
        assert_eq!(tracker.last_timing(), None);
    }
}
