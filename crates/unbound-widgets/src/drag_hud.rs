//! 统一无焦点拖拽反馈胶囊（`DragFeedbackHud`）的纯渲染描述、图元发射与多屏避让定位。
//!
//! 本模块覆盖全部四类拖拽交互维度：
//! - 进程内文件/数据拖拽（含 [`HoldGate`](unbound_workspace::HoldGate) 武装进度与禁止原因）；
//! - 进程内向外拖往外部程序（目标进程名 + 禁止态）；
//! - 外部拖入（非管理员精确计数 / 管理员 `WM_DROPFILES` 通用导入提示）；
//! - 工作区标签页拖拽（意图 + 层级面包屑 + `+ Copy` 角标）。
//!
//! 严格非交互穿透（`hit = None`、`a11y = None`、`focusable = false`），绝不抢占焦点。

use unbound_math::{Rect, Vec2};
use unbound_text::GlyphQuad;
use unbound_theme::Token;
use unbound_workspace::DropEffect;

use crate::primitive::{glyphs, outlined, surface};
use crate::{AlignX, AlignY, TextCtx, WidgetOutput};

/// 反馈胶囊相对光标热点的默认避让偏移（逻辑/物理同坐标系）。
pub const DRAG_HUD_CURSOR_OFFSET: Vec2 = Vec2::new(16.0, 18.0);

/// 反馈胶囊最小宽度。
pub const DRAG_HUD_MIN_WIDTH: f32 = 136.0;

/// 反馈胶囊最大宽度。
pub const DRAG_HUD_MAX_WIDTH: f32 = 340.0;

/// 单行反馈胶囊高度。
pub const DRAG_HUD_SINGLE_LINE_HEIGHT: f32 = 32.0;

/// 双行（含次级说明、面包屑或进度条）反馈胶囊高度。
pub const DRAG_HUD_TWO_LINE_HEIGHT: f32 = 48.0;

/// 反馈胶囊圆角半径。
pub const DRAG_HUD_CORNER_RADIUS: f32 = 8.0;

/// 反馈胶囊边框宽度。
pub const DRAG_HUD_BORDER_WIDTH: f32 = 1.0;

/// 反馈胶囊水平内边距。
const DRAG_HUD_PAD_X: f32 = 12.0;

/// 左侧语义强调色条宽度。
const DRAG_HUD_ACCENT_BAR_WIDTH: f32 = 3.0;

/// 底部 `HoldGate` 进度条高度。
const DRAG_HUD_PROGRESS_HEIGHT: f32 = 3.0;

/// 外部拖入提示模式：区分非管理员精确计数与管理员提权 `WM_DROPFILES` 通用导入提示。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExternalDropHint {
    /// 非管理员 OLE 拖拽：可精确获知拖入文件数量与可选主文件名。
    ExactCount {
        /// 拖入条目总数。
        item_count: usize,
        /// 可选首个文件名（单文件时用于直观提示）。
        primary_name: Option<String>,
    },
    /// 管理员提权窗口下的 `WM_DROPFILES` 降级通道：仅展示通用导入提示。
    ElevatedGenericImport,
}

/// 统一无焦点拖拽反馈胶囊的完整业务规格。
#[derive(Clone, Debug, PartialEq)]
pub enum DragFeedbackHudSpec {
    /// 进程内文件/数据拖拽（含 `HoldGate` 武装进度与禁止原因）。
    InAppFileDrag {
        /// 当前协商的操作语义（复制/移动/链接/无）。
        effect: DropEffect,
        /// 本次拖拽的条目总数。
        item_count: usize,
        /// 可选目标容器名称（例如目标目录名）。
        target_label: Option<String>,
        /// `HoldGate` 长按武装进度（`0.0..=1.0`；`None` 表示无需长按门控）。
        hold_progress: Option<f32>,
        /// 禁止投放原因（非空时切换为禁止态配色并展示原因）。
        reject_reason: Option<String>,
    },
    /// 向外拖往操作系统外部程序（目标进程名 + 禁止态）。
    OutboundExternalDrag {
        /// 当前协商的操作语义。
        effect: DropEffect,
        /// 拖出的条目总数。
        item_count: usize,
        /// 光标下方外部目标进程名（例如 `"explorer.exe"`）。
        target_process: Option<String>,
        /// 目标进程是否处于禁止接收态。
        blocked: bool,
        /// 可选禁止原因说明。
        reject_reason: Option<String>,
    },
    /// 系统外部文件拖入本进程（支持非管理员精确计数与管理员 `WM_DROPFILES` 通用提示）。
    InboundExternalDrag {
        /// 外部拖入提示模式。
        hint: ExternalDropHint,
        /// 当前协商的操作语义。
        effect: DropEffect,
        /// 可选目标区域名称。
        target_label: Option<String>,
        /// 可选禁止原因说明。
        reject_reason: Option<String>,
    },
    /// 工作区标签页拖拽（停靠意图 + 层级面包屑 + `+ Copy` 角标）。
    TabDrag {
        /// 停靠或重排意图短标签（例如 `"Split Right"`、`"Merge Tab"`、`"Tear Out"`）。
        intent_label: String,
        /// 嵌套工作区层级面包屑（由外到内）。
        hierarchy_breadcrumb: Vec<String>,
        /// 是否处于复制模式（渲染 `+ Copy` 角标）。
        duplicate_copy: bool,
        /// 是否处于 `Alt` 嵌套模式（渲染次级强调色胶囊）。
        nest_mode: bool,
        /// 是否处于禁止停靠态。
        blocked: bool,
        /// 可选禁止原因说明。
        reject_reason: Option<String>,
    },
}

/// 拖拽反馈胶囊的视觉语义色调。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DragHudTone {
    /// 中性默认态。
    Neutral,
    /// 允许执行/强调态。
    Accent,
    /// 复制模式态（高亮 `+ Copy` 或复制动作）。
    Copy,
    /// 嵌套停靠态（`Alt` 嵌套工作台紫色/次级强调色语义）。
    Nest,
    /// 禁止/拒绝态。
    Blocked,
}

/// 拖拽反馈胶囊的颜色令牌表（全部基于 [`Token`] 槽位，零字面颜色）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DragHudTokens {
    /// 胶囊背景表面令牌。
    pub bg: Token,
    /// 胶囊外框描边令牌。
    pub border: Token,
    /// 主标题文案颜色令牌。
    pub primary_text: Token,
    /// 次级说明/面包屑颜色令牌。
    pub secondary_text: Token,
    /// 允许态强调色令牌。
    pub accent: Token,
    /// 复制态强调色令牌。
    pub copy_accent: Token,
    /// 嵌套态次级强调色令牌。
    pub nest_accent: Token,
    /// 禁止态强调色令牌。
    pub blocked_accent: Token,
    /// `+ Copy` 角标背景令牌。
    pub badge_bg: Token,
    /// `+ Copy` 角标前景文字令牌。
    pub badge_text: Token,
    /// `HoldGate` 进度条底槽令牌。
    pub progress_track: Token,
    /// `HoldGate` 进度条填充令牌。
    pub progress_fill: Token,
}

impl Default for DragHudTokens {
    fn default() -> Self {
        Self::standard()
    }
}

impl DragHudTokens {
    /// 返回标准主题语义令牌组合。
    #[must_use]
    pub const fn standard() -> Self {
        Self {
            bg: Token::SURFACE_RAISED,
            border: Token::OUTLINE_STRONG,
            primary_text: Token::TEXT_PRIMARY,
            secondary_text: Token::TEXT_SECONDARY,
            accent: Token::PRIMARY,
            copy_accent: Token::SUCCESS,
            nest_accent: Token::ACCENT,
            blocked_accent: Token::ERROR,
            badge_bg: Token::PRIMARY,
            badge_text: Token::ON_PRIMARY,
            progress_track: Token::CONTROL_TRACK,
            progress_fill: Token::PRIMARY,
        }
    }

    /// 根据语义色调解析强调条与边框色令牌。
    #[must_use]
    pub const fn accent_for(self, tone: DragHudTone) -> Token {
        match tone {
            DragHudTone::Neutral => self.border,
            DragHudTone::Accent => self.accent,
            DragHudTone::Copy => self.copy_accent,
            DragHudTone::Nest => self.nest_accent,
            DragHudTone::Blocked => self.blocked_accent,
        }
    }
}

/// 拖拽反馈胶囊的纯渲染描述（供无头测试断言、幽灵窗标题同步与图元发射共用）。
#[derive(Clone, Debug, PartialEq)]
pub struct DragFeedbackHudLayout {
    /// 主文案行（英文）。
    pub primary_label: String,
    /// 次级说明、禁止原因或层级面包屑（英文，可选）。
    pub secondary_label: Option<String>,
    /// 可选角标（例如 `"+ Copy"`）。
    pub badge_label: Option<String>,
    /// 可选 `HoldGate` 武装进度（已钳制到 `0.0..=1.0`）。
    pub hold_progress: Option<f32>,
    /// 语义色调。
    pub tone: DragHudTone,
    /// 推荐胶囊逻辑尺寸。
    pub preferred_size: Vec2,
}

fn format_item_count(count: usize, singular: &str, plural: &str) -> String {
    let n = count.max(1);
    if n == 1 {
        format!("1 {singular}")
    } else {
        format!("{n} {plural}")
    }
}

fn clean_optional_text(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// 将 [`DragFeedbackHudSpec`] 编译为确定性的纯渲染描述 [`DragFeedbackHudLayout`]。
#[must_use]
pub fn build_drag_hud_layout(spec: &DragFeedbackHudSpec) -> DragFeedbackHudLayout {
    let (primary_label, secondary_label, badge_label, hold_progress, tone) = match spec {
        DragFeedbackHudSpec::InAppFileDrag {
            effect,
            item_count,
            target_label,
            hold_progress,
            reject_reason,
        } => {
            if let Some(reason) = clean_optional_text(reject_reason.as_deref()) {
                (
                    "Drop Blocked".to_owned(),
                    Some(reason),
                    None,
                    None,
                    DragHudTone::Blocked,
                )
            } else {
                let verb = match effect {
                    DropEffect::None => "Drag",
                    DropEffect::Copy => "Copy",
                    DropEffect::Move => "Move",
                    DropEffect::Link => "Link",
                };
                let items = format_item_count(*item_count, "item", "items");
                let primary = match clean_optional_text(target_label.as_deref()) {
                    Some(target) => format!("{verb} {items} to {target}"),
                    None => format!("{verb} {items}"),
                };
                let clamped_progress = hold_progress.map(|p| {
                    if p.is_finite() {
                        p.clamp(0.0, 1.0)
                    } else {
                        0.0
                    }
                });
                let secondary = clamped_progress.map(|p| {
                    if p >= 1.0 {
                        "Ready to drop".to_owned()
                    } else {
                        "Hold to confirm".to_owned()
                    }
                });
                let tone = match effect {
                    DropEffect::Copy => DragHudTone::Copy,
                    DropEffect::None => DragHudTone::Neutral,
                    DropEffect::Move | DropEffect::Link => DragHudTone::Accent,
                };
                (primary, secondary, None, clamped_progress, tone)
            }
        }
        DragFeedbackHudSpec::OutboundExternalDrag {
            effect,
            item_count,
            target_process,
            blocked,
            reject_reason,
        } => {
            let proc_name = clean_optional_text(target_process.as_deref());
            let reason = clean_optional_text(reject_reason.as_deref());
            if *blocked || reason.is_some() || *effect == DropEffect::None {
                let primary = match proc_name {
                    Some(proc_label) => format!("Blocked by {proc_label}"),
                    None => "External Drop Blocked".to_owned(),
                };
                (primary, reason, None, None, DragHudTone::Blocked)
            } else {
                let verb = effect.label();
                let items = format_item_count(*item_count, "item", "items");
                let primary = match proc_name {
                    Some(proc_label) => format!("{verb} {items} -> {proc_label}"),
                    None => format!("{verb} {items}"),
                };
                let tone = if *effect == DropEffect::Copy {
                    DragHudTone::Copy
                } else {
                    DragHudTone::Accent
                };
                (primary, None, None, None, tone)
            }
        }
        DragFeedbackHudSpec::InboundExternalDrag {
            hint,
            effect,
            target_label,
            reject_reason,
        } => {
            if let Some(reason) = clean_optional_text(reject_reason.as_deref()) {
                (
                    "Import Blocked".to_owned(),
                    Some(reason),
                    None,
                    None,
                    DragHudTone::Blocked,
                )
            } else {
                let target = clean_optional_text(target_label.as_deref());
                match hint {
                    ExternalDropHint::ExactCount {
                        item_count,
                        primary_name,
                    } => {
                        let primary = if *item_count <= 1 {
                            match clean_optional_text(primary_name.as_deref()) {
                                Some(name) => format!("Import {name}"),
                                None => "Import 1 file".to_owned(),
                            }
                        } else {
                            let files = format_item_count(*item_count, "file", "files");
                            format!("Import {files}")
                        };
                        let tone = if *effect == DropEffect::Copy {
                            DragHudTone::Copy
                        } else {
                            DragHudTone::Accent
                        };
                        (primary, target, None, None, tone)
                    }
                    ExternalDropHint::ElevatedGenericImport => {
                        let secondary =
                            target.or_else(|| Some("Elevated mode (WM_DROPFILES)".to_owned()));
                        (
                            "Drop files to import".to_owned(),
                            secondary,
                            None,
                            None,
                            DragHudTone::Accent,
                        )
                    }
                }
            }
        }
        DragFeedbackHudSpec::TabDrag {
            intent_label,
            hierarchy_breadcrumb,
            duplicate_copy,
            nest_mode,
            blocked,
            reject_reason,
        } => {
            let trimmed_intent = intent_label.trim();
            let base_intent = if trimmed_intent.is_empty() {
                "Move Tab"
            } else {
                trimmed_intent
            };
            let reason = clean_optional_text(reject_reason.as_deref());
            let is_blocked = *blocked || reason.is_some();
            let primary = if is_blocked {
                format!("Blocked: {base_intent}")
            } else {
                base_intent.to_owned()
            };
            let breadcrumb_text = {
                let parts: Vec<&str> = hierarchy_breadcrumb
                    .iter()
                    .map(String::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect();
                if parts.is_empty() {
                    None
                } else {
                    Some(parts.join(" > "))
                }
            };
            let secondary = reason.or(breadcrumb_text);
            let badge = if *duplicate_copy {
                Some("+ Copy".to_owned())
            } else {
                None
            };
            let tone = if is_blocked {
                DragHudTone::Blocked
            } else if *nest_mode {
                DragHudTone::Nest
            } else if *duplicate_copy {
                DragHudTone::Copy
            } else {
                DragHudTone::Accent
            };
            (primary, secondary, badge, None, tone)
        }
    };

    let primary_chars = primary_label.chars().count() as f32;
    let secondary_chars = secondary_label
        .as_ref()
        .map_or(0.0, |s| s.chars().count() as f32);
    let badge_extra = badge_label
        .as_ref()
        .map_or(0.0, |b| b.chars().count() as f32 * 6.8 + 20.0);
    let est_primary_w = primary_chars * 7.2 + badge_extra;
    let est_secondary_w = secondary_chars * 6.2;
    let width = (est_primary_w.max(est_secondary_w) + DRAG_HUD_PAD_X * 2.0 + 10.0)
        .clamp(DRAG_HUD_MIN_WIDTH, DRAG_HUD_MAX_WIDTH);
    let height = if secondary_label.is_some() || hold_progress.is_some() {
        DRAG_HUD_TWO_LINE_HEIGHT
    } else {
        DRAG_HUD_SINGLE_LINE_HEIGHT
    };

    DragFeedbackHudLayout {
        primary_label,
        secondary_label,
        badge_label,
        hold_progress,
        tone,
        preferred_size: Vec2::new(width, height),
    }
}

/// 计算点 `p` 到矩形 `rect` 的平方距离（点在矩形内时返回 `0.0`）。
fn squared_distance_to_rect(p: Vec2, rect: Rect) -> f32 {
    let min_x = rect.origin.x;
    let max_x = rect.max().x;
    let min_y = rect.origin.y;
    let max_y = rect.max().y;
    let dx = if p.x < min_x {
        min_x - p.x
    } else if p.x > max_x {
        p.x - max_x
    } else {
        0.0
    };
    let dy = if p.y < min_y {
        min_y - p.y
    } else if p.y > max_y {
        p.y - max_y
    } else {
        0.0
    };
    dx * dx + dy * dy
}

/// 从多显示器工作区列表中选取包含光标或距离光标最近的有效工作区。
fn select_monitor_bounds(cursor: Vec2, monitor_bounds: &[Rect]) -> Option<Rect> {
    let mut best: Option<(f32, Rect)> = None;
    for &bounds in monitor_bounds {
        if bounds.size.x <= 0.0 || bounds.size.y <= 0.0 {
            continue;
        }
        let dist2 = squared_distance_to_rect(cursor, bounds);
        if dist2 == 0.0 {
            return Some(bounds);
        }
        match best {
            Some((best_dist, _)) if dist2 >= best_dist => {}
            _ => best = Some((dist2, bounds)),
        }
    }
    best.map(|(_, rect)| rect)
}

/// 计算拖拽反馈胶囊在多屏边界内的安全定位矩形，自动避让光标并在触碰右/下边界时向对侧翻转。
///
/// - `cursor`：光标位置（与 `monitor_bounds` 处于同一坐标系）；
/// - `hud_size`：胶囊期望宽高；
/// - `monitor_bounds`：多显示器工作区矩形集合（为空时仅按偏移放置不裁剪）；
/// - `cursor_offset`：默认相对光标的避让偏移（通常为正值，放置在光标右下方）。
#[must_use]
pub fn position_drag_hud_rect(
    cursor: Vec2,
    hud_size: Vec2,
    monitor_bounds: &[Rect],
    cursor_offset: Vec2,
) -> Rect {
    let ox = cursor_offset.x.abs().max(4.0);
    let oy = cursor_offset.y.abs().max(4.0);
    let raw_w = hud_size.x.max(1.0);
    let raw_h = hud_size.y.max(1.0);

    let Some(bounds) = select_monitor_bounds(cursor, monitor_bounds) else {
        return Rect::new(cursor.x + ox, cursor.y + oy, raw_w, raw_h);
    };

    let w = raw_w.min(bounds.size.x.max(1.0));
    let h = raw_h.min(bounds.size.y.max(1.0));
    let max_x = (bounds.max().x - w).max(bounds.origin.x);
    let max_y = (bounds.max().y - h).max(bounds.origin.y);

    // 默认放在光标右下方；触碰右/下边缘时翻转到光标左/上方，保证绝不遮挡光标热点且绝不越界。
    let mut x = cursor.x + ox;
    if x + w > bounds.max().x {
        x = cursor.x - ox - w;
    }
    let mut y = cursor.y + oy;
    if y + h > bounds.max().y {
        y = cursor.y - oy - h;
    }

    Rect::new(
        x.clamp(bounds.origin.x, max_x),
        y.clamp(bounds.origin.y, max_y),
        w,
        h,
    )
}

/// 发射统一拖拽反馈胶囊图元（使用可选预塑形字形，严格非交互穿透）。
#[must_use]
pub fn emit_drag_feedback_hud(
    spec: &DragFeedbackHudSpec,
    rect: Rect,
    tokens: DragHudTokens,
    primary_glyphs: &[GlyphQuad],
    secondary_glyphs: &[GlyphQuad],
    z: u16,
) -> WidgetOutput {
    emit_drag_feedback_hud_with_text(
        spec,
        rect,
        tokens,
        primary_glyphs,
        secondary_glyphs,
        None,
        z,
    )
}

/// 发射统一拖拽反馈胶囊图元，并在未提供预塑形字形时使用 [`TextCtx`] 自动塑形主/次文案与角标。
#[must_use]
pub fn emit_drag_feedback_hud_with_text(
    spec: &DragFeedbackHudSpec,
    rect: Rect,
    tokens: DragHudTokens,
    primary_glyphs: &[GlyphQuad],
    secondary_glyphs: &[GlyphQuad],
    mut text_ctx: Option<&mut TextCtx<'_>>,
    z: u16,
) -> WidgetOutput {
    if rect.size.x <= 0.0 || rect.size.y <= 0.0 {
        return WidgetOutput::default();
    }

    let layout = build_drag_hud_layout(spec);
    let accent = tokens.accent_for(layout.tone);
    let mut primitives = Vec::with_capacity(8 + primary_glyphs.len() + secondary_glyphs.len());
    let mut payloads = Vec::with_capacity(primary_glyphs.len() + secondary_glyphs.len());

    // 1. 胶囊底板与边框。
    primitives.push(outlined(
        rect,
        DRAG_HUD_CORNER_RADIUS,
        tokens.bg,
        accent,
        DRAG_HUD_BORDER_WIDTH,
        10.0,
        z,
    ));

    // 2. 左侧 3px 语义色条。
    let bar_rect = Rect::new(
        rect.origin.x + 2.0,
        rect.origin.y + 6.0,
        DRAG_HUD_ACCENT_BAR_WIDTH,
        (rect.size.y - 12.0).max(2.0),
    );
    primitives.push(surface(bar_rect, 1.5, accent, z));

    // 3. 可选 `+ Copy` 角标。
    let mut badge_reserved_w = 0.0_f32;
    if let Some(badge) = &layout.badge_label {
        let badge_w = (badge.chars().count() as f32 * 6.8 + 12.0).clamp(44.0, 84.0);
        let badge_h = 18.0_f32.min((rect.size.y - 8.0).max(12.0));
        if rect.size.x > badge_w + DRAG_HUD_PAD_X * 2.0 + 24.0 {
            let badge_rect = Rect::new(
                rect.max().x - DRAG_HUD_PAD_X - badge_w,
                rect.origin.y + 6.0,
                badge_w,
                badge_h,
            );
            primitives.push(surface(badge_rect, badge_h * 0.5, tokens.badge_bg, z));
            if let Some(ctx) = text_ctx.as_mut() {
                let shaped = ctx.shape_line_ellipsized(
                    badge,
                    badge_rect,
                    10.5,
                    600,
                    AlignX::Center,
                    AlignY::Middle,
                );
                glyphs(
                    &shaped,
                    tokens.badge_text,
                    z,
                    &mut primitives,
                    &mut payloads,
                );
            }
            badge_reserved_w = badge_w + 8.0;
        }
    }

    // 4. 可选底部 `HoldGate` 进度条。
    let mut progress_reserved_h = 0.0_f32;
    if let Some(progress) = layout.hold_progress {
        let track_w = (rect.size.x - DRAG_HUD_PAD_X * 2.0).max(0.0);
        if track_w > 4.0 {
            let track_rect = Rect::new(
                rect.origin.x + DRAG_HUD_PAD_X,
                rect.max().y - DRAG_HUD_PROGRESS_HEIGHT - 4.0,
                track_w,
                DRAG_HUD_PROGRESS_HEIGHT,
            );
            primitives.push(surface(track_rect, 1.5, tokens.progress_track, z));
            let fill_w = (track_w * progress.clamp(0.0, 1.0)).max(0.0);
            if fill_w > 0.5 {
                let fill_rect = Rect::new(
                    track_rect.origin.x,
                    track_rect.origin.y,
                    fill_w,
                    DRAG_HUD_PROGRESS_HEIGHT,
                );
                primitives.push(surface(fill_rect, 1.5, tokens.progress_fill, z));
            }
            progress_reserved_h = DRAG_HUD_PROGRESS_HEIGHT + 6.0;
        }
    }

    // 5. 主/次文案字形层。
    let text_x = rect.origin.x + DRAG_HUD_PAD_X + 2.0;
    let primary_w = (rect.size.x - DRAG_HUD_PAD_X * 2.0 - 2.0 - badge_reserved_w).max(0.0);
    let secondary_w = (rect.size.x - DRAG_HUD_PAD_X * 2.0 - 2.0).max(0.0);
    let content_h = (rect.size.y - progress_reserved_h).max(12.0);

    if !primary_glyphs.is_empty() {
        glyphs(
            primary_glyphs,
            tokens.primary_text,
            z,
            &mut primitives,
            &mut payloads,
        );
    } else if let Some(ctx) = text_ctx.as_mut() {
        if primary_w > 4.0 {
            let primary_h = if layout.secondary_label.is_some() {
                (content_h * 0.55).max(14.0)
            } else {
                content_h
            };
            let primary_rect = Rect::new(text_x, rect.origin.y + 2.0, primary_w, primary_h);
            let shaped = ctx.shape_line_ellipsized(
                &layout.primary_label,
                primary_rect,
                12.0,
                500,
                AlignX::Left,
                AlignY::Middle,
            );
            glyphs(
                &shaped,
                tokens.primary_text,
                z,
                &mut primitives,
                &mut payloads,
            );
        }
    }

    if !secondary_glyphs.is_empty() {
        glyphs(
            secondary_glyphs,
            tokens.secondary_text,
            z,
            &mut primitives,
            &mut payloads,
        );
    } else if let (Some(secondary), Some(ctx)) =
        (layout.secondary_label.as_deref(), text_ctx.as_mut())
    {
        if secondary_w > 4.0 {
            let secondary_y = rect.origin.y + (content_h * 0.52).max(16.0);
            let secondary_h = (content_h - (secondary_y - rect.origin.y)).max(12.0);
            let secondary_rect = Rect::new(text_x, secondary_y, secondary_w, secondary_h);
            let shaped = ctx.shape_line_ellipsized(
                secondary,
                secondary_rect,
                10.5,
                400,
                AlignX::Left,
                AlignY::Middle,
            );
            glyphs(
                &shaped,
                tokens.secondary_text,
                z,
                &mut primitives,
                &mut payloads,
            );
        }
    }

    WidgetOutput {
        primitives,
        payloads,
        hit: None,
        a11y: None,
        focusable: false,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_layout_covers_all_four_drag_hud_dimensions() {
        // 1. 进程内文件拖拽（含 HoldGate 进度与禁止态）。
        let in_app_hold = build_drag_hud_layout(&DragFeedbackHudSpec::InAppFileDrag {
            effect: DropEffect::Move,
            item_count: 3,
            target_label: Some("Archive".to_owned()),
            hold_progress: Some(0.45),
            reject_reason: None,
        });
        assert_eq!(in_app_hold.primary_label, "Move 3 items to Archive");
        assert_eq!(
            in_app_hold.secondary_label.as_deref(),
            Some("Hold to confirm")
        );
        assert_eq!(in_app_hold.hold_progress, Some(0.45));
        assert_eq!(in_app_hold.tone, DragHudTone::Accent);

        let in_app_blocked = build_drag_hud_layout(&DragFeedbackHudSpec::InAppFileDrag {
            effect: DropEffect::Move,
            item_count: 1,
            target_label: Some("System".to_owned()),
            hold_progress: Some(0.2),
            reject_reason: Some("Read-only directory".to_owned()),
        });
        assert_eq!(in_app_blocked.primary_label, "Drop Blocked");
        assert_eq!(
            in_app_blocked.secondary_label.as_deref(),
            Some("Read-only directory")
        );
        assert_eq!(in_app_blocked.tone, DragHudTone::Blocked);

        // 2. 外拖外部程序（目标进程名 + 禁止态）。
        let outbound_ok = build_drag_hud_layout(&DragFeedbackHudSpec::OutboundExternalDrag {
            effect: DropEffect::Copy,
            item_count: 2,
            target_process: Some("explorer.exe".to_owned()),
            blocked: false,
            reject_reason: None,
        });
        assert_eq!(outbound_ok.primary_label, "Copy 2 items -> explorer.exe");
        assert_eq!(outbound_ok.tone, DragHudTone::Copy);

        let outbound_blocked = build_drag_hud_layout(&DragFeedbackHudSpec::OutboundExternalDrag {
            effect: DropEffect::None,
            item_count: 2,
            target_process: Some("notepad.exe".to_owned()),
            blocked: true,
            reject_reason: Some("Target does not accept files".to_owned()),
        });
        assert_eq!(outbound_blocked.primary_label, "Blocked by notepad.exe");
        assert_eq!(outbound_blocked.tone, DragHudTone::Blocked);

        // 3. 外部拖入（非管理员精确计数 & 管理员 WM_DROPFILES 通用导入提示）。
        let inbound_exact = build_drag_hud_layout(&DragFeedbackHudSpec::InboundExternalDrag {
            hint: ExternalDropHint::ExactCount {
                item_count: 4,
                primary_name: None,
            },
            effect: DropEffect::Copy,
            target_label: Some("Inbox".to_owned()),
            reject_reason: None,
        });
        assert_eq!(inbound_exact.primary_label, "Import 4 files");
        assert_eq!(inbound_exact.secondary_label.as_deref(), Some("Inbox"));
        assert_eq!(inbound_exact.tone, DragHudTone::Copy);

        let inbound_elevated = build_drag_hud_layout(&DragFeedbackHudSpec::InboundExternalDrag {
            hint: ExternalDropHint::ElevatedGenericImport,
            effect: DropEffect::Copy,
            target_label: None,
            reject_reason: None,
        });
        assert_eq!(inbound_elevated.primary_label, "Drop files to import");
        assert_eq!(
            inbound_elevated.secondary_label.as_deref(),
            Some("Elevated mode (WM_DROPFILES)")
        );

        // 4. Tab 拖拽（意图 + 层级面包屑 + `+ Copy` 角标）。
        let tab_copy = build_drag_hud_layout(&DragFeedbackHudSpec::TabDrag {
            intent_label: "Split Right".to_owned(),
            hierarchy_breadcrumb: vec![
                "Workspace".to_owned(),
                "Editor".to_owned(),
                "Pane 2".to_owned(),
            ],
            duplicate_copy: true,
            nest_mode: false,
            blocked: false,
            reject_reason: None,
        });
        assert_eq!(tab_copy.primary_label, "Split Right");
        assert_eq!(
            tab_copy.secondary_label.as_deref(),
            Some("Workspace > Editor > Pane 2")
        );
        assert_eq!(tab_copy.badge_label.as_deref(), Some("+ Copy"));
        assert_eq!(tab_copy.tone, DragHudTone::Copy);
    }

    #[test]
    fn position_drag_hud_rect_avoids_cursor_and_flips_inside_multi_monitor_bounds() {
        let monitors = [
            Rect::new(0.0, 0.0, 1920.0, 1080.0),
            Rect::new(1920.0, 0.0, 2560.0, 1440.0),
        ];
        let hud_size = Vec2::new(200.0, 48.0);

        // 主屏中间：默认置于光标右下方，不遮挡光标点。
        let cursor_mid = Vec2::new(500.0, 400.0);
        let r_mid = position_drag_hud_rect(cursor_mid, hud_size, &monitors, DRAG_HUD_CURSOR_OFFSET);
        assert_eq!(r_mid.origin.x, cursor_mid.x + DRAG_HUD_CURSOR_OFFSET.x);
        assert_eq!(r_mid.origin.y, cursor_mid.y + DRAG_HUD_CURSOR_OFFSET.y);

        // 主屏右下角：必须自动翻转到光标左上方并严格留在主屏边界内。
        let cursor_corner = Vec2::new(1910.0, 1070.0);
        let r_corner =
            position_drag_hud_rect(cursor_corner, hud_size, &monitors, DRAG_HUD_CURSOR_OFFSET);
        assert!(r_corner.origin.x >= 0.0);
        assert!(r_corner.max().x <= 1920.0);
        assert!(r_corner.origin.y >= 0.0);
        assert!(r_corner.max().y <= 1080.0);
        assert!(r_corner.max().x <= cursor_corner.x);
        assert!(r_corner.max().y <= cursor_corner.y);

        // 副屏右下角：应选择副屏边界并安全翻转，不会跨屏截断。
        let cursor_secondary = Vec2::new(4470.0, 1430.0);
        let r_sec = position_drag_hud_rect(
            cursor_secondary,
            hud_size,
            &monitors,
            DRAG_HUD_CURSOR_OFFSET,
        );
        assert!(r_sec.origin.x >= 1920.0);
        assert!(r_sec.max().x <= 4480.0);
        assert!(r_sec.origin.y >= 0.0);
        assert!(r_sec.max().y <= 1440.0);
        assert!(r_sec.max().x <= cursor_secondary.x);
        assert!(r_sec.max().y <= cursor_secondary.y);
    }

    #[test]
    fn emit_drag_feedback_hud_is_non_interactive_and_emits_progress_and_badge() {
        let spec = DragFeedbackHudSpec::InAppFileDrag {
            effect: DropEffect::Move,
            item_count: 2,
            target_label: Some("Docs".to_owned()),
            hold_progress: Some(0.6),
            reject_reason: None,
        };
        let rect = Rect::new(40.0, 40.0, 220.0, 48.0);
        let out = emit_drag_feedback_hud(&spec, rect, DragHudTokens::standard(), &[], &[], 900);
        assert!(out.hit.is_none());
        assert!(out.a11y.is_none());
        assert!(!out.focusable);
        // 底板 + 左侧色条 + 进度条底槽 + 进度条填充 = 至少 4 个图元。
        assert!(out.primitives.len() >= 4);

        let tab_spec = DragFeedbackHudSpec::TabDrag {
            intent_label: "Merge Tab".to_owned(),
            hierarchy_breadcrumb: vec!["Root".to_owned(), "Pane A".to_owned()],
            duplicate_copy: true,
            nest_mode: false,
            blocked: false,
            reject_reason: None,
        };
        let tab_out =
            emit_drag_feedback_hud(&tab_spec, rect, DragHudTokens::standard(), &[], &[], 900);
        // 底板 + 左侧色条 + `+ Copy` 角标底板 = 至少 3 个图元。
        assert!(tab_out.primitives.len() >= 3);
    }
}
