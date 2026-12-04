//! 外部纹理与视频表面零拷贝 GPU 高斯模糊参数、Dual-Kawase 规划器与槽位复用跟踪器。
//!
//! 本模块复用 `unbound-gpu` 现有 Dual-Kawase 计算管线（`blur_down.comp` / `blur_up.comp`）范式，
//! 为任意外部纹理槽位与视频表面提供：
//!
//! * [`TextureBlurParams`]：模糊半径与暗化层叠加参数契约；`radius <= 0.0` 时零拷贝直通原纹理；
//! * [`TextureBlurPlan`]：按连续半径自动推导 Dual-Kawase 迭代轮数、金字塔层级尺寸与每步偏移权重；
//! * [`TextureBlurSlotTracker`]：跟踪源纹理槽位与模糊输出槽位映射，确保视频表面逐帧更新时直接复用
//!   同一份 GPU 显存纹理，避免重复分配与 CPU 回读。

use std::collections::HashMap;

use crate::data::pack_rgba8;

/// 默认允许的最大逻辑像素模糊半径上限。
pub const DEFAULT_MAX_BLUR_RADIUS: f32 = 128.0;

/// 复用现有 `blur_sets[0..12]` 描述符池的最大 Dual-Kawase 迭代轮数（每轮最多 4 步，共 12 步）。
pub const MAX_KAWASE_ROUNDS: u32 = 3;

/// 单轮启用双级金字塔（half + quarter）所需的最小源纹理边长（像素）。
pub const MIN_TWO_LEVEL_EXTENT: u32 = 8;

/// 外部纹理与视频表面的 GPU 高斯模糊及暗化叠加参数。
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct TextureBlurParams {
    /// 逻辑像素模糊半径；`<= 0.0` 时零拷贝直通原纹理（不执行降采样与模糊计算）。
    pub radius: f32,
    /// 叠加在模糊结果之上的暗化层不透明度（归一化至 `0.0..=1.0`；`<= 0.0` 表示不暗化）。
    pub darken_alpha: f32,
    /// 暗化层 RGBA8 颜色（默认纯黑 `[0, 0, 0, 255]`）。
    pub darken_color: [u8; 4],
}

impl Default for TextureBlurParams {
    fn default() -> Self {
        Self::NONE
    }
}

impl TextureBlurParams {
    /// 禁用模糊与暗化（零拷贝直通原纹理）。
    pub const NONE: Self = Self {
        radius: 0.0,
        darken_alpha: 0.0,
        darken_color: [0, 0, 0, 255],
    };

    /// 以指定模糊半径构造参数，默认无暗化叠加。
    #[must_use]
    pub const fn new(radius: f32) -> Self {
        Self {
            radius,
            darken_alpha: 0.0,
            darken_color: [0, 0, 0, 255],
        }
    }

    /// 设置暗化层不透明度与 RGBA8 颜色。
    #[must_use]
    pub const fn with_darken(mut self, alpha: f32, color: [u8; 4]) -> Self {
        self.darken_alpha = alpha;
        self.darken_color = color;
        self
    }

    /// 仅设置暗化层不透明度（保留当前暗化颜色）。
    #[must_use]
    pub const fn with_darken_alpha(mut self, alpha: f32) -> Self {
        self.darken_alpha = alpha;
        self
    }

    /// 仅设置暗化层 RGBA8 颜色（保留当前暗化不透明度）。
    #[must_use]
    pub const fn with_darken_color(mut self, color: [u8; 4]) -> Self {
        self.darken_color = color;
        self
    }

    /// 返回清理非有限值与越界值后的归一化参数。
    #[must_use]
    pub fn normalized(self) -> Self {
        let radius = if self.radius.is_finite() {
            self.radius.clamp(0.0, DEFAULT_MAX_BLUR_RADIUS)
        } else {
            0.0
        };
        let darken_alpha = if self.darken_alpha.is_finite() {
            self.darken_alpha.clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self {
            radius,
            darken_alpha,
            darken_color: self.darken_color,
        }
    }

    /// 当归一化模糊半径 `<= 0.0` 时返回 `true`，表示可零拷贝直通原纹理。
    #[must_use]
    pub fn is_passthrough(self) -> bool {
        self.normalized().radius <= 0.0
    }

    /// 计算结合 `darken_alpha` 与 `darken_color[3]` 后的实际暗化不透明度（`0.0..=1.0`）。
    #[must_use]
    pub fn effective_darken_alpha(self) -> f32 {
        let norm = self.normalized();
        let color_alpha = f32::from(norm.darken_color[3]) / 255.0;
        (norm.darken_alpha * color_alpha).clamp(0.0, 1.0)
    }

    /// 是否需要叠加可见暗化层。
    #[must_use]
    pub fn has_darken(self) -> bool {
        self.effective_darken_alpha() > 1e-4
    }

    /// 将有效暗化层颜色打包为直通 RGBA8 `u32`（`0xRRGGBBAA`），供图元直接着色使用。
    #[must_use]
    pub fn effective_darken_rgba_u32(self) -> u32 {
        let norm = self.normalized();
        let alpha_u8 = (self.effective_darken_alpha() * 255.0)
            .round()
            .clamp(0.0, 255.0) as u8;
        pack_rgba8([
            norm.darken_color[0],
            norm.darken_color[1],
            norm.darken_color[2],
            alpha_u8,
        ])
    }

    /// 在 CPU 上对单个 RGBA8 像素执行源上暗化层（source-over）参考混合，供无头校验与测试使用。
    #[must_use]
    pub fn apply_darken_rgba8(self, src: [u8; 4]) -> [u8; 4] {
        let a = self.effective_darken_alpha();
        if a <= 0.0 {
            return src;
        }
        let inv = 1.0 - a;
        let blend = |dst: u8, over: u8| -> u8 {
            (f32::from(dst) * inv + f32::from(over) * a)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        [
            blend(src[0], self.darken_color[0]),
            blend(src[1], self.darken_color[1]),
            blend(src[2], self.darken_color[2]),
            src[3],
        ]
    }
}

/// Dual-Kawase 模糊链路中的单个计算阶段类型。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum KawasePassKind {
    /// 降采样阶段（对应 `blur_down.comp`）。
    Downsample,
    /// 升采样阶段（对应 `blur_up.comp`）。
    Upsample,
}

/// Dual-Kawase 模糊链路中的单步调度描述。
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct KawasePassStep {
    /// 阶段类型（降采样或升采样）。
    pub kind: KawasePassKind,
    /// 当前步骤使用的 `blur_sets` 描述符集索引（`0..12`）。
    pub descriptor_set_index: usize,
    /// 当前步骤源图像尺寸（像素）。
    pub src_size: (u32, u32),
    /// 当前步骤目标存储图像尺寸（像素）。
    pub dst_size: (u32, u32),
    /// 传给 `BlurPush.radius` 的连续缩放偏移权重。
    pub offset_radius: f32,
    /// 当前金字塔层级迭代编号（`0` 为 half 层级，`1` 为 quarter 层级）。
    pub iteration: u32,
}

/// 面向单张外部纹理或视频表面的零拷贝 Dual-Kawase 模糊执行计划。
#[derive(Clone, Debug, PartialEq)]
pub struct TextureBlurPlan {
    /// 为 `true` 时表示零拷贝直通原纹理，不分配中间显存且不调度计算着色器。
    pub passthrough: bool,
    /// 源纹理像素尺寸。
    pub source_size: (u32, u32),
    /// 半分辨率中间纹理尺寸。
    pub half_size: (u32, u32),
    /// 可选四分之一分辨率中间纹理尺寸（启用双级金字塔时为 `Some`）。
    pub quarter_size: Option<(u32, u32)>,
    /// Dual-Kawase 迭代轮数（直通时为 `0`，模糊时为 `1..=MAX_KAWASE_ROUNDS`）。
    pub rounds: u32,
    /// 是否启用 half + quarter 双级金字塔。
    pub use_two_levels: bool,
    /// 基础每步连续采样偏移权重。
    pub step_radius: f32,
    /// 按执行顺序排列的全部降采/升采步骤。
    pub steps: Vec<KawasePassStep>,
    /// 归一化后的有效暗化层不透明度。
    pub darken_alpha: f32,
    /// 暗化层 RGBA8 颜色。
    pub darken_color: [u8; 4],
}

impl TextureBlurPlan {
    /// 依据源纹理像素尺寸与 [`TextureBlurParams`] 计算确定性 Dual-Kawase 执行计划。
    #[must_use]
    pub fn compute(source_width: u32, source_height: u32, params: TextureBlurParams) -> Self {
        let norm = params.normalized();
        let darken_alpha = norm.effective_darken_alpha();
        if source_width == 0 || source_height == 0 || norm.radius <= 0.0 {
            return Self {
                passthrough: true,
                source_size: (source_width, source_height),
                half_size: (source_width.max(1), source_height.max(1)),
                quarter_size: None,
                rounds: 0,
                use_two_levels: false,
                step_radius: 0.0,
                steps: Vec::new(),
                darken_alpha,
                darken_color: norm.darken_color,
            };
        }

        let r = norm.radius;
        let can_two_levels =
            source_width >= MIN_TWO_LEVEL_EXTENT && source_height >= MIN_TWO_LEVEL_EXTENT;
        let source_size = (source_width, source_height);
        // 连续半径分段映射：
        // - 微弱模糊（<= 4.0）：保持全分辨率 1 轮轻量柔化与亚像素偏移，避免小半径一上来就因降采样而过糊；
        // - 轻中模糊（4.0..=18.0）：半分辨率 1 轮平滑过渡；
        // - 中高模糊（18.0..=48.0）：2 轮双级金字塔拉开中段层次；
        // - 重度模糊（> 48.0）：3 轮双级金字塔持续扩展大范围散焦光晕。
        let (rounds, use_two_levels, half_size, step_radius) = if r <= 4.0 {
            (1, false, source_size, (r * 0.25).clamp(0.08, 1.0))
        } else if r <= 18.0 {
            (
                1,
                false,
                ((source_width / 2).max(1), (source_height / 2).max(1)),
                0.35 + (r - 4.0) * 0.14,
            )
        } else if r <= 48.0 {
            (
                2,
                can_two_levels,
                ((source_width / 2).max(1), (source_height / 2).max(1)),
                0.75 + (r - 18.0) * 0.075,
            )
        } else {
            (
                MAX_KAWASE_ROUNDS,
                can_two_levels,
                ((source_width / 2).max(1), (source_height / 2).max(1)),
                1.6 + (r - 48.0) * 0.075,
            )
        };
        let quarter_size =
            use_two_levels.then_some(((source_width / 4).max(1), (source_height / 4).max(1)));

        let steps_per_round = if use_two_levels { 4 } else { 2 };
        let mut steps = Vec::with_capacity((rounds as usize) * steps_per_round);
        for round in 0..rounds {
            let base = (round as usize) * 4;
            // 随着轮次推进微调采样核偏移，衰减高频棋盘格伪影。
            let round_offset = step_radius * (1.0 + round as f32 * 0.15);
            steps.push(KawasePassStep {
                kind: KawasePassKind::Downsample,
                descriptor_set_index: base,
                src_size: source_size,
                dst_size: half_size,
                offset_radius: round_offset,
                iteration: 0,
            });
            if let Some(q_size) = quarter_size {
                steps.push(KawasePassStep {
                    kind: KawasePassKind::Downsample,
                    descriptor_set_index: base + 1,
                    src_size: half_size,
                    dst_size: q_size,
                    offset_radius: round_offset,
                    iteration: 1,
                });
                steps.push(KawasePassStep {
                    kind: KawasePassKind::Upsample,
                    descriptor_set_index: base + 2,
                    src_size: q_size,
                    dst_size: half_size,
                    offset_radius: round_offset,
                    iteration: 1,
                });
                steps.push(KawasePassStep {
                    kind: KawasePassKind::Upsample,
                    descriptor_set_index: base + 3,
                    src_size: half_size,
                    dst_size: source_size,
                    offset_radius: round_offset,
                    iteration: 0,
                });
            } else {
                steps.push(KawasePassStep {
                    kind: KawasePassKind::Upsample,
                    descriptor_set_index: base + 1,
                    src_size: half_size,
                    dst_size: source_size,
                    offset_radius: round_offset,
                    iteration: 0,
                });
            }
        }

        Self {
            passthrough: false,
            source_size,
            half_size,
            quarter_size,
            rounds,
            use_two_levels,
            step_radius,
            steps,
            darken_alpha,
            darken_color: norm.darken_color,
        }
    }
}

/// 零拷贝模糊目标同步决策结果。
#[derive(Clone, Debug, PartialEq)]
pub enum TextureBlurSyncDecision {
    /// `radius <= 0.0` 时零拷贝直通原纹理槽位，无需调度模糊 Pass。
    Passthrough {
        /// 直接供采样使用的源 Bindless 纹理槽位。
        source_slot: u32,
    },
    /// 源代次、尺寸与模糊参数均未变化，直接复用缓存的模糊输出槽位。
    Cached {
        /// 已同步的最新模糊输出 Bindless 纹理槽位。
        output_slot: u32,
    },
    /// 视频帧或源纹理原地更新：复用同一份 GPU 显存纹理槽位执行零拷贝模糊刷新。
    ReuseAndBlur {
        /// 原地复用的模糊输出 Bindless 纹理槽位。
        output_slot: u32,
        /// 本次需要调度的 Dual-Kawase 执行计划。
        plan: TextureBlurPlan,
    },
    /// 首次请求模糊或源尺寸发生变化：需要分配新输出纹理槽位并执行模糊。
    AllocateAndBlur {
        /// 若存在旧尺寸的输出槽位，交由调用方延迟销毁。
        stale_output_slot: Option<u32>,
        /// 本次需要调度的 Dual-Kawase 执行计划。
        plan: TextureBlurPlan,
    },
}

#[derive(Copy, Clone, Debug, PartialEq)]
struct BlurredSlotEntry {
    output_slot: u32,
    width: u32,
    height: u32,
    source_generation: u64,
    params: TextureBlurParams,
}

/// 源纹理槽位与模糊输出槽位映射跟踪器。
///
/// 当外部纹理或 `VideoSurfaceHandle` 对应的 GPU 槽位逐帧原地更新（`source_generation` 递增）时，
/// 跟踪器自动决定原地复用同一份模糊输出 GPU 显存纹理，实现零重新分配、零拷贝同步。
#[derive(Debug, Default)]
pub struct TextureBlurSlotTracker {
    entries: HashMap<u32, BlurredSlotEntry>,
}

impl TextureBlurSlotTracker {
    /// 创建空的模糊槽位跟踪器。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 评估指定源槽位在当前帧的零拷贝同步决策。
    #[must_use]
    pub fn evaluate(
        &self,
        source_slot: u32,
        width: u32,
        height: u32,
        source_generation: u64,
        params: TextureBlurParams,
    ) -> TextureBlurSyncDecision {
        let norm = params.normalized();
        let plan = TextureBlurPlan::compute(width, height, norm);
        if plan.passthrough {
            return TextureBlurSyncDecision::Passthrough { source_slot };
        }
        if let Some(entry) = self.entries.get(&source_slot) {
            if entry.width == width && entry.height == height {
                if entry.source_generation == source_generation && entry.params == norm {
                    return TextureBlurSyncDecision::Cached {
                        output_slot: entry.output_slot,
                    };
                }
                return TextureBlurSyncDecision::ReuseAndBlur {
                    output_slot: entry.output_slot,
                    plan,
                };
            }
            return TextureBlurSyncDecision::AllocateAndBlur {
                stale_output_slot: Some(entry.output_slot),
                plan,
            };
        }
        TextureBlurSyncDecision::AllocateAndBlur {
            stale_output_slot: None,
            plan,
        }
    }

    /// 在 GPU 模糊 Pass 成功提交后记录源槽位与输出槽位的同步状态。
    pub fn commit(
        &mut self,
        source_slot: u32,
        output_slot: u32,
        width: u32,
        height: u32,
        source_generation: u64,
        params: TextureBlurParams,
    ) {
        self.entries.insert(
            source_slot,
            BlurredSlotEntry {
                output_slot,
                width,
                height,
                source_generation,
                params: params.normalized(),
            },
        );
    }

    /// 查询源槽位当前绑定的模糊输出槽位。
    #[must_use]
    pub fn output_slot_for(&self, source_slot: u32) -> Option<u32> {
        self.entries
            .get(&source_slot)
            .map(|entry| entry.output_slot)
    }

    /// 移除指定源槽位的映射并返回需要延迟销毁的模糊输出槽位。
    pub fn remove_source(&mut self, source_slot: u32) -> Option<u32> {
        self.entries
            .remove(&source_slot)
            .map(|entry| entry.output_slot)
    }

    /// 当前活跃的模糊输出槽位映射数量。
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 是否不存在任何模糊输出槽位映射。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_and_non_positive_radius_is_passthrough() {
        assert!(TextureBlurParams::NONE.is_passthrough());
        assert!(TextureBlurParams::new(0.0).is_passthrough());
        assert!(TextureBlurParams::new(-12.5).is_passthrough());
        assert!(TextureBlurParams::new(f32::NAN).is_passthrough());
        assert!(TextureBlurParams::new(f32::INFINITY).is_passthrough());

        let plan = TextureBlurPlan::compute(1920, 1080, TextureBlurParams::new(0.0));
        assert!(plan.passthrough);
        assert_eq!(plan.rounds, 0);
        assert!(plan.steps.is_empty());
        assert_eq!(plan.quarter_size, None);
    }

    #[test]
    fn continuous_radius_scales_rounds_and_step_weights_monotonically() {
        let gentle = TextureBlurPlan::compute(1280, 720, TextureBlurParams::new(1.0));
        assert!(!gentle.passthrough);
        assert_eq!(gentle.rounds, 1);
        assert!(!gentle.use_two_levels);
        assert_eq!(gentle.steps.len(), 2);
        assert_eq!(gentle.half_size, (1280, 720));
        assert_eq!(gentle.quarter_size, None);
        assert!(gentle.step_radius < 0.5);

        let small = TextureBlurPlan::compute(1280, 720, TextureBlurParams::new(8.0));
        assert!(!small.passthrough);
        assert_eq!(small.rounds, 1);
        assert!(!small.use_two_levels);
        assert_eq!(small.steps.len(), 2);
        assert_eq!(small.half_size, (640, 360));
        assert_eq!(small.quarter_size, None);
        assert!(small.step_radius > gentle.step_radius);

        let medium = TextureBlurPlan::compute(1280, 720, TextureBlurParams::new(28.0));
        assert!(!medium.passthrough);
        assert_eq!(medium.rounds, 2);
        assert!(medium.use_two_levels);
        assert_eq!(medium.steps.len(), 8);
        assert_eq!(medium.quarter_size, Some((320, 180)));

        let large = TextureBlurPlan::compute(1280, 720, TextureBlurParams::new(64.0));
        assert!(!large.passthrough);
        assert_eq!(large.rounds, MAX_KAWASE_ROUNDS);
        assert!(large.use_two_levels);
        assert_eq!(large.steps.len(), 12);
        assert!(large.step_radius > medium.step_radius);

        let extra_large = TextureBlurPlan::compute(1280, 720, TextureBlurParams::new(100.0));
        assert_eq!(extra_large.rounds, MAX_KAWASE_ROUNDS);
        assert!(extra_large.step_radius > large.step_radius);

        // 校验每条描述符集索引均处于 `blur_sets[0..12]` 安全范围内。
        for step in &large.steps {
            assert!(step.descriptor_set_index < 12);
            assert!(step.offset_radius > 0.0);
        }
        // 最后一步升采样必须回写至完整源分辨率。
        assert_eq!(large.steps.last().map(|s| s.dst_size), Some((1280, 720)));
    }

    #[test]
    fn tiny_textures_fallback_to_single_level_pyramid() {
        let plan = TextureBlurPlan::compute(4, 4, TextureBlurParams::new(64.0));
        assert!(!plan.passthrough);
        assert!(!plan.use_two_levels);
        assert_eq!(plan.quarter_size, None);
        assert_eq!(plan.rounds, MAX_KAWASE_ROUNDS);
        assert_eq!(plan.steps.len(), (MAX_KAWASE_ROUNDS as usize) * 2);
        assert_eq!(plan.steps.last().map(|s| s.dst_size), Some((4, 4)));
    }

    #[test]
    fn darken_params_normalize_pack_and_blend_accurately() {
        let params = TextureBlurParams::new(24.0).with_darken(1.5, [10, 20, 30, 128]);
        let norm = params.normalized();
        assert!((norm.darken_alpha - 1.0).abs() < 1e-6);
        assert!(params.has_darken());
        let expected_alpha = 128.0 / 255.0;
        assert!((params.effective_darken_alpha() - expected_alpha).abs() < 1e-5);

        let packed = params.effective_darken_rgba_u32();
        assert_eq!(packed, pack_rgba8([10, 20, 30, 128]));

        let half_black = TextureBlurParams::new(0.0).with_darken(0.5, [0, 0, 0, 255]);
        assert!(half_black.is_passthrough());
        assert!(half_black.has_darken());
        let darkened = half_black.apply_darken_rgba8([200, 100, 50, 255]);
        assert_eq!(darkened, [100, 50, 25, 255]);

        let invalid = TextureBlurParams::new(10.0).with_darken(f32::NAN, [0, 0, 0, 255]);
        assert!(!invalid.has_darken());
        assert_eq!(
            invalid.apply_darken_rgba8([120, 80, 40, 255]),
            [120, 80, 40, 255]
        );
    }

    #[test]
    fn slot_tracker_reuses_gpu_texture_across_video_frame_updates() {
        let mut tracker = TextureBlurSlotTracker::new();
        let params = TextureBlurParams::new(18.0).with_darken_alpha(0.35);

        // 1. 半径为 0 时零拷贝直通。
        assert_eq!(
            tracker.evaluate(48, 1920, 1080, 1, TextureBlurParams::NONE),
            TextureBlurSyncDecision::Passthrough { source_slot: 48 }
        );

        // 2. 首次模糊需分配新输出槽位。
        match tracker.evaluate(48, 1920, 1080, 1, params) {
            TextureBlurSyncDecision::AllocateAndBlur {
                stale_output_slot: None,
                plan,
            } => assert!(!plan.passthrough),
            other => panic!("expected AllocateAndBlur, got {other:?}"),
        }
        tracker.commit(48, 49, 1920, 1080, 1, params);

        // 3. 同帧代次与参数不变时直接命中缓存。
        assert_eq!(
            tracker.evaluate(48, 1920, 1080, 1, params),
            TextureBlurSyncDecision::Cached { output_slot: 49 }
        );

        // 4. 视频表面逐帧更新（代次递增，尺寸不变）时原地复用同一 GPU 槽位 49。
        match tracker.evaluate(48, 1920, 1080, 2, params) {
            TextureBlurSyncDecision::ReuseAndBlur { output_slot, plan } => {
                assert_eq!(output_slot, 49);
                assert!(!plan.passthrough);
            }
            other => panic!("expected ReuseAndBlur, got {other:?}"),
        }
        tracker.commit(48, 49, 1920, 1080, 2, params);

        // 5. 分辨率变化时回收旧输出槽位并分配新槽位。
        match tracker.evaluate(48, 1280, 720, 3, params) {
            TextureBlurSyncDecision::AllocateAndBlur {
                stale_output_slot: Some(49),
                plan,
            } => assert_eq!(plan.source_size, (1280, 720)),
            other => panic!("expected AllocateAndBlur with stale slot, got {other:?}"),
        }

        // 6. 释放源槽位时返回对应模糊输出槽位。
        assert_eq!(tracker.remove_source(48), Some(49));
        assert!(tracker.is_empty());
    }
}
