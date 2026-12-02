//! 分层 UI 自动避让系统（ADR-0063）。
//!
//! 职责边界：
//! - 以正交于 [`unbound_abi::ZBand`] 的 [`AvoidanceLayerId`] 划分独立避让域：
//!   同一避让层内的浮动元素互不重叠并按优先级自动让位，不同避让层之间完全互不干扰；
//! - 空间足够时严格无重叠且保持最小间距 `gap`；仅当安全区内所有无重叠候选位均容纳不下时，
//!   才回退至安全区内重叠面积最小的落位（`overlapped = true`），绝不擅自隐藏用户界面；
//! - 求解结果仅输出临时渲染偏移 [`AvoidanceSolvedItem::offset`]，绝不覆写调用方持久化坐标；
//! - 支持 [`AvoidanceItem::keeps_footprint_when_hidden`]：处于自动隐藏态的浮动控件默认保留占位，
//!   防止淡出/淡入引发同层可见兄弟控件位移跳动。

use std::collections::HashMap;

use unbound_math::{Rect, Vec2};

/// 默认避让间距（逻辑像素）。
pub const DEFAULT_AVOIDANCE_GAP: f32 = 8.0;

/// 默认避让平滑归位阻尼速率（每秒指数衰减率）。
pub const DEFAULT_AVOIDANCE_ANIMATION_SPEED: f32 = 16.0;

/// 正交于 `ZBand` 的语义避让层标识。
///
/// 同一 [`AvoidanceLayerId`] 内的浮动元素互相避让、避免重叠；不同层之间完全互不干扰
/// （例如右键菜单、弹窗、Toast 属于另一层，不会推跑底层浮动 Chrome）。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AvoidanceLayerId(pub u32);

impl AvoidanceLayerId {
    /// 常规浮动 Chrome / HUD 避让层。
    pub const CHROME: Self = Self(0);
    /// 独立弹层 / 辅助工具条避让层。
    pub const POPUP: Self = Self(1);
    /// 全局提示 / 状态浮岛避让层。
    pub const OVERLAY: Self = Self(2);

    /// 构造自定义避让层标识。
    #[must_use]
    pub const fn custom(id: u32) -> Self {
        Self(id)
    }
}

/// 节点在同层避让中的移动角色。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum AvoidanceRole {
    /// 固定障碍物：不被低优先级节点推走，仅钳制在安全区内。
    Fixed,
    /// 可移动节点：遇到更高优先级已落位节点时按方向偏好自动滑移或镜像换边。
    #[default]
    Movable,
}

/// 避让首选位移方向。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum AvoidanceDirection {
    /// 向上滑移。
    Up,
    /// 向下滑移。
    Down,
    /// 向左滑移。
    Left,
    /// 向右滑移。
    Right,
}

/// 默认避让方向偏好顺序：优先向上，其次左右，最后向下。
pub const DEFAULT_AVOIDANCE_DIRECTIONS: [AvoidanceDirection; 4] = [
    AvoidanceDirection::Up,
    AvoidanceDirection::Left,
    AvoidanceDirection::Right,
    AvoidanceDirection::Down,
];

/// 参与分层自动避让求解的单个节点描述。
#[derive(Clone, Debug, PartialEq)]
pub struct AvoidanceItem {
    /// 稳定节点标识（用于结果查询与平滑偏移追踪）。
    pub id: u64,
    /// 所属避让层；仅同层节点之间互相避让。
    pub layer: AvoidanceLayerId,
    /// 优先级（数值越大越先落位；高优先级不动，低优先级让位）。
    pub priority: i32,
    /// 固定障碍或可移动避让角色。
    pub role: AvoidanceRole,
    /// 节点未经避让的期望矩形（逻辑像素）。
    pub desired_rect: Rect,
    /// 避让方向偏好顺序。
    pub preferred_directions: [AvoidanceDirection; 4],
    /// 与同层其他节点之间的最小间距（逻辑像素；`None` 时采用配置默认值）。
    pub min_gap: Option<f32>,
    /// 当前是否处于视觉隐藏态（如空闲自动隐藏淡出）。
    pub hidden: bool,
    /// 处于 `hidden == true` 时是否仍保留避让占位（默认 `true`，避免隐藏/显露导致兄弟控件跳动）。
    pub keeps_footprint_when_hidden: bool,
}

impl AvoidanceItem {
    /// 创建默认可移动避让节点。
    #[must_use]
    pub const fn movable(
        id: u64,
        layer: AvoidanceLayerId,
        priority: i32,
        desired_rect: Rect,
    ) -> Self {
        Self {
            id,
            layer,
            priority,
            role: AvoidanceRole::Movable,
            desired_rect,
            preferred_directions: DEFAULT_AVOIDANCE_DIRECTIONS,
            min_gap: None,
            hidden: false,
            keeps_footprint_when_hidden: true,
        }
    }

    /// 创建固定障碍节点（不被同层低优先级节点推走）。
    #[must_use]
    pub const fn fixed(
        id: u64,
        layer: AvoidanceLayerId,
        priority: i32,
        desired_rect: Rect,
    ) -> Self {
        Self {
            id,
            layer,
            priority,
            role: AvoidanceRole::Fixed,
            desired_rect,
            preferred_directions: DEFAULT_AVOIDANCE_DIRECTIONS,
            min_gap: None,
            hidden: false,
            keeps_footprint_when_hidden: true,
        }
    }

    /// 设置避让方向偏好顺序。
    #[must_use]
    pub const fn with_preferred_directions(
        mut self,
        preferred_directions: [AvoidanceDirection; 4],
    ) -> Self {
        self.preferred_directions = preferred_directions;
        self
    }

    /// 设置节点专属最小避让间距。
    #[must_use]
    pub const fn with_min_gap(mut self, gap: f32) -> Self {
        self.min_gap = Some(gap);
        self
    }

    /// 标记节点当前是否处于视觉隐藏态。
    #[must_use]
    pub const fn with_hidden(mut self, hidden: bool) -> Self {
        self.hidden = hidden;
        self
    }

    /// 配置节点处于隐藏态时是否保留避让占位。
    #[must_use]
    pub const fn with_keeps_footprint_when_hidden(mut self, keeps: bool) -> Self {
        self.keeps_footprint_when_hidden = keeps;
        self
    }

    /// 判断本节点是否应参与本次避让求解。
    #[must_use]
    pub fn participates(&self) -> bool {
        if self.desired_rect.is_empty() || !self.desired_rect.is_finite() {
            return false;
        }
        !self.hidden || self.keeps_footprint_when_hidden
    }
}

/// 分层自动避让全局布局配置。
#[derive(Clone, Debug, PartialEq)]
pub struct AvoidanceLayoutConfig {
    /// 视口内允许浮动 UI 落位的安全区矩形（已扣除安全边距与顶部标题栏安全区）。
    pub safe_area: Rect,
    /// 同层节点间默认最小间距（逻辑像素）。
    pub default_gap: f32,
}

impl AvoidanceLayoutConfig {
    /// 基于安全区矩形构造配置，使用默认间距。
    #[must_use]
    pub const fn new(safe_area: Rect) -> Self {
        Self {
            safe_area,
            default_gap: DEFAULT_AVOIDANCE_GAP,
        }
    }

    /// 基于视口尺寸、四周安全边距与额外顶部安全区构造配置。
    #[must_use]
    pub fn from_viewport(
        viewport_width: f32,
        viewport_height: f32,
        safe_margin: f32,
        top_safe_inset: f32,
        default_gap: f32,
    ) -> Self {
        let vw = sanitize_non_negative(viewport_width);
        let vh = sanitize_non_negative(viewport_height);
        let margin = sanitize_non_negative(safe_margin);
        let top = margin.max(sanitize_non_negative(top_safe_inset));
        let width = (vw - margin * 2.0).max(0.0);
        let height = (vh - top - margin).max(0.0);
        Self {
            safe_area: Rect::new(margin, top, width, height),
            default_gap: sanitize_non_negative(default_gap),
        }
    }
}

/// 单个节点的避让求解结果。
#[derive(Clone, Debug, PartialEq)]
pub struct AvoidanceSolvedItem {
    /// 节点标识。
    pub id: u64,
    /// 所属避让层。
    pub layer: AvoidanceLayerId,
    /// 原始期望矩形（永不被求解器修改）。
    pub desired_rect: Rect,
    /// 避让求解后的最终安全区内矩形。
    pub resolved_rect: Rect,
    /// 相对期望矩形的临时渲染偏移量（`resolved_rect.origin - desired_rect.origin`）。
    pub offset: Vec2,
    /// 本节点是否发生了位移（钳制或避让滑移）。
    pub displaced: bool,
    /// 仅当安全区内无任何无重叠候选位、回退至最小重叠方案时为 `true`。
    pub overlapped: bool,
    /// 与同层已落位节点的总重叠面积（无重叠时为 `0.0`）。
    pub overlap_area: f32,
}

/// 一次分层避让求解的完整输出。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AvoidanceSolution {
    /// 求解结果列表（按输入节点顺序保序返回）。
    pub items: Vec<AvoidanceSolvedItem>,
}

impl AvoidanceSolution {
    /// 按节点标识查找求解结果。
    #[must_use]
    pub fn get(&self, id: u64) -> Option<&AvoidanceSolvedItem> {
        self.items.iter().find(|item| item.id == id)
    }

    /// 查询指定节点求解后的矩形。
    #[must_use]
    pub fn rect_of(&self, id: u64) -> Option<Rect> {
        self.get(id).map(|item| item.resolved_rect)
    }

    /// 查询指定节点的临时渲染偏移量（未命中时返回零向量）。
    #[must_use]
    pub fn offset_of(&self, id: u64) -> Vec2 {
        self.get(id).map_or(Vec2::ZERO, |item| item.offset)
    }

    /// 是否存在任一因空间不足回退到重叠的节点。
    #[must_use]
    pub fn any_overlapped(&self) -> bool {
        self.items.iter().any(|item| item.overlapped)
    }

    /// 检查结果中同一避让层内是否存在实际几何重叠。
    #[must_use]
    pub fn has_same_layer_overlap(&self) -> bool {
        for (idx, a) in self.items.iter().enumerate() {
            for b in self.items.iter().skip(idx + 1) {
                if a.layer == b.layer && overlap_area(a.resolved_rect, b.resolved_rect) > 0.01 {
                    return true;
                }
            }
        }
        false
    }
}

/// 分层 UI 自动避让纯几何求解器。
pub struct LayeredAvoidanceSolver;

impl LayeredAvoidanceSolver {
    /// 对给定节点集合按 [`AvoidanceLayerId`] 独立求解避让布局。
    #[must_use]
    pub fn solve(config: &AvoidanceLayoutConfig, items: &[AvoidanceItem]) -> AvoidanceSolution {
        let safe_area = sanitize_safe_area(config.safe_area);
        let default_gap = sanitize_non_negative(config.default_gap);

        let mut layer_buckets: HashMap<AvoidanceLayerId, Vec<usize>> = HashMap::new();
        for (index, item) in items.iter().enumerate() {
            if item.participates() {
                layer_buckets.entry(item.layer).or_default().push(index);
            }
        }

        let mut solved_by_index: Vec<Option<AvoidanceSolvedItem>> = vec![None; items.len()];

        for mut indices in layer_buckets.into_values() {
            // 同层内按优先级降序、Fixed 优先于 Movable、输入顺序保序稳定排序。
            indices.sort_by(|&a, &b| {
                let ia = &items[a];
                let ib = &items[b];
                ib.priority
                    .cmp(&ia.priority)
                    .then_with(|| role_rank(ib.role).cmp(&role_rank(ia.role)))
                    .then_with(|| a.cmp(&b))
            });

            let mut placed: Vec<(Rect, f32)> = Vec::with_capacity(indices.len());

            for idx in indices {
                let item = &items[idx];
                let gap = sanitize_non_negative(item.min_gap.unwrap_or(default_gap));
                let clamped = clamp_rect_to_safe_area(item.desired_rect, safe_area);

                let (resolved_rect, overlapped, overlap) = match item.role {
                    AvoidanceRole::Fixed => {
                        let ov = total_overlap_area(clamped, &placed);
                        (clamped, ov > 0.01, ov)
                    }
                    AvoidanceRole::Movable => solve_movable_item(
                        clamped,
                        safe_area,
                        gap,
                        item.preferred_directions,
                        &placed,
                    ),
                };

                placed.push((resolved_rect, gap));

                let offset = resolved_rect.origin - item.desired_rect.origin;
                let displaced = offset.x.abs() > 0.01 || offset.y.abs() > 0.01;

                solved_by_index[idx] = Some(AvoidanceSolvedItem {
                    id: item.id,
                    layer: item.layer,
                    desired_rect: item.desired_rect,
                    resolved_rect,
                    offset,
                    displaced,
                    overlapped,
                    overlap_area: overlap,
                });
            }
        }

        let solved = solved_by_index.into_iter().flatten().collect();
        AvoidanceSolution { items: solved }
    }
}

/// 避让临时渲染偏移平滑过渡控制器。
///
/// 将 [`AvoidanceSolution`] 中的目标偏移量随帧间隔平滑插值，
/// 在障碍物出现时平滑避让、障碍物消失时平滑归位至用户原本位置，且尊重 `reduced_motion`。
#[derive(Clone, Debug)]
pub struct AvoidanceOffsetAnimator {
    offsets: HashMap<u64, Vec2>,
    speed: f32,
}

impl Default for AvoidanceOffsetAnimator {
    fn default() -> Self {
        Self::new(DEFAULT_AVOIDANCE_ANIMATION_SPEED)
    }
}

impl AvoidanceOffsetAnimator {
    /// 创建平滑偏移控制器（`speed` 为指数趋近速率，需大于 `0`）。
    #[must_use]
    pub fn new(speed: f32) -> Self {
        let clamped_speed = if speed.is_finite() && speed > 0.0 {
            speed
        } else {
            DEFAULT_AVOIDANCE_ANIMATION_SPEED
        };
        Self {
            offsets: HashMap::new(),
            speed: clamped_speed,
        }
    }

    /// 使用最新求解结果步进平滑偏移，返回是否仍有未收敛动画需要继续重绘。
    pub fn step(
        &mut self,
        solution: &AvoidanceSolution,
        dt_sec: f32,
        reduced_motion: bool,
    ) -> bool {
        let dt = if dt_sec.is_finite() && dt_sec > 0.0 {
            dt_sec.min(0.25)
        } else {
            0.0
        };

        // 清理已退出求解结果的陈旧节点偏移。
        self.offsets
            .retain(|id, _| solution.items.iter().any(|item| item.id == *id));

        let mut animating = false;
        let alpha = if reduced_motion || dt <= 0.0 {
            1.0
        } else {
            1.0 - (-dt * self.speed).exp()
        };

        for item in &solution.items {
            let target = item.offset;
            let current = self.offsets.entry(item.id).or_insert(target);
            if reduced_motion {
                *current = target;
                continue;
            }
            let next = *current + (target - *current) * alpha;
            let remaining = (target - next).length();
            if remaining <= 0.25 {
                *current = target;
            } else {
                *current = next;
                animating = true;
            }
        }

        animating
    }

    /// 获取指定节点当前平滑后的渲染偏移量。
    #[must_use]
    pub fn offset_of(&self, id: u64) -> Vec2 {
        self.offsets.get(&id).copied().unwrap_or(Vec2::ZERO)
    }

    /// 将指定节点的期望矩形叠加当前平滑偏移，返回本帧实际渲染矩形。
    #[must_use]
    pub fn animated_rect_of(&self, item: &AvoidanceSolvedItem) -> Rect {
        item.desired_rect.translate(self.offset_of(item.id))
    }

    /// 清空所有缓存偏移（如切换页面或重置视图时调用）。
    pub fn clear(&mut self) {
        self.offsets.clear();
    }
}

const fn role_rank(role: AvoidanceRole) -> u8 {
    match role {
        AvoidanceRole::Fixed => 1,
        AvoidanceRole::Movable => 0,
    }
}

fn sanitize_non_negative(v: f32) -> f32 {
    if v.is_finite() {
        v.max(0.0)
    } else {
        0.0
    }
}

fn sanitize_safe_area(rect: Rect) -> Rect {
    if !rect.is_finite() {
        return Rect::ZERO;
    }
    Rect::new(
        rect.origin.x,
        rect.origin.y,
        rect.size.x.max(0.0),
        rect.size.y.max(0.0),
    )
}

fn clamp_rect_to_safe_area(rect: Rect, safe: Rect) -> Rect {
    let w = rect.width().max(0.0);
    let h = rect.height().max(0.0);
    let min_x = safe.origin.x;
    let min_y = safe.origin.y;
    let max_x = (safe.origin.x + safe.width() - w).max(min_x);
    let max_y = (safe.origin.y + safe.height() - h).max(min_y);
    Rect::new(
        rect.origin.x.clamp(min_x, max_x),
        rect.origin.y.clamp(min_y, max_y),
        w,
        h,
    )
}

fn fits_inside_safe_area(rect: Rect, safe: Rect) -> bool {
    const EPS: f32 = 0.01;
    let min = rect.min();
    let max = rect.max();
    let smin = safe.min();
    let smax = safe.max();
    min.x >= smin.x - EPS && min.y >= smin.y - EPS && max.x <= smax.x + EPS && max.y <= smax.y + EPS
}

fn overlap_area(a: Rect, b: Rect) -> f32 {
    let inter = a.intersect(&b);
    if inter.is_empty() {
        0.0
    } else {
        inter.area()
    }
}

fn conflicts_with_gap(a: Rect, b: Rect, gap: f32) -> bool {
    let a_min = a.min();
    let a_max = a.max();
    let b_min = b.min();
    let b_max = b.max();
    let separated_x = a_max.x + gap <= b_min.x || b_max.x + gap <= a_min.x;
    let separated_y = a_max.y + gap <= b_min.y || b_max.y + gap <= a_min.y;
    !(separated_x || separated_y)
}

fn has_any_conflict(rect: Rect, gap: f32, placed: &[(Rect, f32)]) -> bool {
    placed
        .iter()
        .any(|&(obs, obs_gap)| conflicts_with_gap(rect, obs, gap.max(obs_gap)))
}

fn total_overlap_area(rect: Rect, placed: &[(Rect, f32)]) -> f32 {
    placed.iter().map(|&(obs, _)| overlap_area(rect, obs)).sum()
}

fn distance_sq(a: Rect, b: Rect) -> f32 {
    let dx = a.origin.x - b.origin.x;
    let dy = a.origin.y - b.origin.y;
    dx * dx + dy * dy
}

fn push_in_direction(rect: Rect, obstacle: Rect, gap: f32, dir: AvoidanceDirection) -> Rect {
    let w = rect.width();
    let h = rect.height();
    match dir {
        AvoidanceDirection::Up => Rect::new(rect.origin.x, obstacle.origin.y - h - gap, w, h),
        AvoidanceDirection::Down => Rect::new(rect.origin.x, obstacle.max().y + gap, w, h),
        AvoidanceDirection::Left => Rect::new(obstacle.origin.x - w - gap, rect.origin.y, w, h),
        AvoidanceDirection::Right => Rect::new(obstacle.max().x + gap, rect.origin.y, w, h),
    }
}

fn iterative_slide(
    start: Rect,
    safe: Rect,
    gap: f32,
    dir: AvoidanceDirection,
    placed: &[(Rect, f32)],
) -> Rect {
    let mut cur = start;
    for _ in 0..4 {
        let Some(&(obs, obs_gap)) = placed
            .iter()
            .find(|&&(obs, obs_gap)| conflicts_with_gap(cur, obs, gap.max(obs_gap)))
        else {
            break;
        };
        cur = push_in_direction(cur, obs, gap.max(obs_gap), dir);
        if !fits_inside_safe_area(cur, safe) {
            break;
        }
    }
    cur
}

fn solve_movable_item(
    base: Rect,
    safe: Rect,
    gap: f32,
    directions: [AvoidanceDirection; 4],
    placed: &[(Rect, f32)],
) -> (Rect, bool, f32) {
    // 1. 首选位无冲突直接落位。
    if !has_any_conflict(base, gap, placed) {
        return (base, false, 0.0);
    }

    let mut candidates: Vec<(Rect, usize)> = Vec::new();
    let w = base.width();
    let h = base.height();

    // 2. 按偏好方向生成迭代滑移与针对每个障碍物的轴向紧贴候选位。
    for (dir_rank, &dir) in directions.iter().enumerate() {
        let slid = iterative_slide(base, safe, gap, dir, placed);
        candidates.push((slid, dir_rank));

        for &(obs, obs_gap) in placed {
            let eff_gap = gap.max(obs_gap);
            let direct = push_in_direction(base, obs, eff_gap, dir);
            candidates.push((direct, dir_rank));
            let clamped_direct = clamp_rect_to_safe_area(direct, safe);
            candidates.push((clamped_direct, dir_rank));
        }
    }

    // 3. 生成安全区内镜像换边候选位（水平镜像、垂直镜像、对角镜像）与四角锚点。
    let mirror_x = safe.origin.x + safe.width() - (base.origin.x - safe.origin.x) - w;
    let mirror_y = safe.origin.y + safe.height() - (base.origin.y - safe.origin.y) - h;
    let extra_candidates = [
        Rect::new(mirror_x, base.origin.y, w, h),
        Rect::new(base.origin.x, mirror_y, w, h),
        Rect::new(mirror_x, mirror_y, w, h),
        Rect::new(safe.origin.x, safe.origin.y, w, h),
        Rect::new(safe.max().x - w, safe.origin.y, w, h),
        Rect::new(safe.origin.x, safe.max().y - h, w, h),
        Rect::new(safe.max().x - w, safe.max().y - h, w, h),
    ];
    for rect in extra_candidates {
        candidates.push((clamp_rect_to_safe_area(rect, safe), 4));
    }

    // 4. 优先选择安全区内完全无冲突且移动距离最小的候选位。
    let mut best_clean: Option<(Rect, f32, usize)> = None;
    for &(cand, dir_rank) in &candidates {
        if !fits_inside_safe_area(cand, safe) {
            continue;
        }
        if has_any_conflict(cand, gap, placed) {
            continue;
        }
        let dist = distance_sq(cand, base);
        let better = match best_clean {
            None => true,
            Some((_, best_dist, best_rank)) => {
                dist < best_dist - 0.01
                    || ((dist - best_dist).abs() <= 0.01 && dir_rank < best_rank)
            }
        };
        if better {
            best_clean = Some((cand, dist, dir_rank));
        }
    }

    if let Some((rect, _, _)) = best_clean {
        return (rect, false, 0.0);
    }

    // 5. 所有无重叠候选位均容纳不下：回退至安全区内总重叠面积最小的落位，绝不丢弃节点。
    let mut best_fallback = (base, total_overlap_area(base, placed), 0.0_f32);
    for &(cand, _) in &candidates {
        let clamped = clamp_rect_to_safe_area(cand, safe);
        let ov = total_overlap_area(clamped, placed);
        let dist = distance_sq(clamped, base);
        let better = ov < best_fallback.1 - 0.01
            || ((ov - best_fallback.1).abs() <= 0.01 && dist < best_fallback.2 - 0.01);
        if better {
            best_fallback = (clamped, ov, dist);
        }
    }

    let (fallback_rect, ov, _) = best_fallback;
    (fallback_rect, ov > 0.01, ov)
}

#[cfg(test)]
mod tests {
    use super::{
        fits_inside_safe_area, AvoidanceItem, AvoidanceLayerId, AvoidanceLayoutConfig,
        AvoidanceOffsetAnimator, LayeredAvoidanceSolver,
    };
    use unbound_math::{Rect, Vec2};

    #[test]
    fn same_layer_movable_item_avoids_higher_priority_fixed_obstacle() {
        let cfg = AvoidanceLayoutConfig::from_viewport(1280.0, 800.0, 12.0, 44.0, 8.0);
        let items = [
            AvoidanceItem::fixed(
                1,
                AvoidanceLayerId::CHROME,
                100,
                Rect::new(400.0, 720.0, 480.0, 60.0),
            ),
            AvoidanceItem::movable(
                2,
                AvoidanceLayerId::CHROME,
                50,
                Rect::new(460.0, 730.0, 360.0, 52.0),
            ),
        ];

        let sol = LayeredAvoidanceSolver::solve(&cfg, &items);
        assert!(!sol.any_overlapped());
        assert!(!sol.has_same_layer_overlap());

        let fixed = sol.get(1).expect("fixed item present");
        let movable = sol.get(2).expect("movable item present");
        assert!(!fixed.displaced);
        assert!(movable.displaced);
        // Movable bar shifts upward above the fixed bar with >= 8px gap.
        assert!(movable.resolved_rect.max().y <= fixed.resolved_rect.origin.y - 8.0 + 0.01);
        // Original desired_rect is preserved untouched.
        assert_eq!(movable.desired_rect, Rect::new(460.0, 730.0, 360.0, 52.0));
    }

    #[test]
    fn different_layers_never_displace_each_other() {
        let cfg = AvoidanceLayoutConfig::from_viewport(1280.0, 800.0, 12.0, 44.0, 8.0);
        let shared = Rect::new(500.0, 300.0, 260.0, 180.0);
        let items = [
            AvoidanceItem::movable(1, AvoidanceLayerId::CHROME, 10, shared),
            AvoidanceItem::fixed(2, AvoidanceLayerId::POPUP, 100, shared),
        ];

        let sol = LayeredAvoidanceSolver::solve(&cfg, &items);
        assert!(!sol.any_overlapped());
        assert_eq!(sol.rect_of(1), Some(shared));
        assert_eq!(sol.rect_of(2), Some(shared));
    }

    #[test]
    fn narrow_viewport_falls_back_to_minimum_overlap_without_hiding_items() {
        // Safe area is only 220x120; two 200x100 panels cannot fit without overlap.
        let cfg = AvoidanceLayoutConfig::new(Rect::new(0.0, 0.0, 220.0, 120.0));
        let items = [
            AvoidanceItem::fixed(
                1,
                AvoidanceLayerId::CHROME,
                100,
                Rect::new(0.0, 0.0, 200.0, 100.0),
            ),
            AvoidanceItem::movable(
                2,
                AvoidanceLayerId::CHROME,
                50,
                Rect::new(0.0, 0.0, 200.0, 100.0),
            ),
        ];

        let sol = LayeredAvoidanceSolver::solve(&cfg, &items);
        // Both items remain present (never silently hidden), and the movable item falls back.
        assert_eq!(sol.items.len(), 2);
        let moved = sol.get(2).expect("second item preserved");
        assert!(moved.overlapped);
        assert!(moved.overlap_area > 0.0);
        // Clamped to safe area and shifted to minimize overlap compared to full 200*100 = 20000.
        assert!(moved.overlap_area < 20_000.0);
        assert!(fits_inside_safe_area(moved.resolved_rect, cfg.safe_area));
    }

    #[test]
    fn hidden_item_keeps_footprint_by_default_so_siblings_do_not_jump() {
        let cfg = AvoidanceLayoutConfig::from_viewport(1280.0, 800.0, 12.0, 44.0, 8.0);
        let obstacle = Rect::new(400.0, 720.0, 480.0, 60.0);
        let sibling = Rect::new(460.0, 730.0, 360.0, 52.0);

        let visible_sol = LayeredAvoidanceSolver::solve(
            &cfg,
            &[
                AvoidanceItem::fixed(1, AvoidanceLayerId::CHROME, 100, obstacle),
                AvoidanceItem::movable(2, AvoidanceLayerId::CHROME, 50, sibling),
            ],
        );

        let hidden_keep_sol = LayeredAvoidanceSolver::solve(
            &cfg,
            &[
                AvoidanceItem::fixed(1, AvoidanceLayerId::CHROME, 100, obstacle).with_hidden(true),
                AvoidanceItem::movable(2, AvoidanceLayerId::CHROME, 50, sibling),
            ],
        );

        assert_eq!(visible_sol.rect_of(2), hidden_keep_sol.rect_of(2));

        // When explicitly opting out of footprint retention, sibling returns to desired_rect.
        let hidden_release_sol = LayeredAvoidanceSolver::solve(
            &cfg,
            &[
                AvoidanceItem::fixed(1, AvoidanceLayerId::CHROME, 100, obstacle)
                    .with_hidden(true)
                    .with_keeps_footprint_when_hidden(false),
                AvoidanceItem::movable(2, AvoidanceLayerId::CHROME, 50, sibling),
            ],
        );
        assert_eq!(hidden_release_sol.rect_of(2), Some(sibling));
    }

    #[test]
    fn offset_animator_smoothly_interpolates_and_snaps_on_reduced_motion() {
        let cfg = AvoidanceLayoutConfig::from_viewport(1280.0, 800.0, 12.0, 44.0, 8.0);
        let desired = Rect::new(460.0, 730.0, 360.0, 52.0);
        let base_sol = LayeredAvoidanceSolver::solve(
            &cfg,
            &[AvoidanceItem::movable(
                2,
                AvoidanceLayerId::CHROME,
                50,
                desired,
            )],
        );
        let shifted_sol = LayeredAvoidanceSolver::solve(
            &cfg,
            &[
                AvoidanceItem::fixed(
                    1,
                    AvoidanceLayerId::CHROME,
                    100,
                    Rect::new(400.0, 720.0, 480.0, 60.0),
                ),
                AvoidanceItem::movable(2, AvoidanceLayerId::CHROME, 50, desired),
            ],
        );

        let mut anim = AvoidanceOffsetAnimator::default();
        // Initialize at zero offset.
        assert!(!anim.step(&base_sol, 0.016, false));
        assert_eq!(anim.offset_of(2), Vec2::ZERO);

        // Obstacle appears -> intermediate frame moves partially toward target.
        let still_animating = anim.step(&shifted_sol, 0.016, false);
        assert!(still_animating);
        let mid = anim.offset_of(2);
        let target = shifted_sol.offset_of(2);
        assert!(mid.y < 0.0 && mid.y > target.y);

        // With reduced_motion, snap immediately.
        let after_snap = anim.step(&base_sol, 0.016, true);
        assert!(!after_snap);
        assert_eq!(anim.offset_of(2), Vec2::ZERO);
    }
}
