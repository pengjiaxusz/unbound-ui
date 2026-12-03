//! 高层场景绘图画布（`UiCanvas`）。
//!
//! 为外部应用提供直观的圆角矩形、边框、文本与 `unbound-widgets` 组件绘制入口，
//! 自动维护裁剪栈、深度递增与文本图元转换，无需手写 `GpuPrimitiveInstance`。

use unbound_gpu::data::{GpuClipNode, GpuPayload, GpuPrimitiveInstance, GpuTransform, CLIP_NONE};
use unbound_math::{Rect, Vec2};
use unbound_theme::Token;
use unbound_widgets::primitive::{glyphs as emit_glyphs, outlined, surface};
use unbound_widgets::WidgetOutput;

use crate::text::TextSystem;

/// 单个应用帧的场景收集器。
#[derive(Debug)]
pub struct UiCanvas<'a> {
    pub(crate) primitives: Vec<GpuPrimitiveInstance>,
    pub(crate) transforms: Vec<GpuTransform>,
    pub(crate) clips: Vec<GpuClipNode>,
    pub(crate) payloads: Vec<GpuPayload>,
    clip_stack: Vec<u32>,
    next_depth: u16,
    scale: f32,
    text: &'a mut TextSystem,
}

impl<'a> UiCanvas<'a> {
    /// 创建一帧的绘图画布。
    pub fn new(text: &'a mut TextSystem, scale: f32) -> Self {
        Self {
            primitives: Vec::with_capacity(128),
            transforms: vec![GpuTransform::IDENTITY],
            clips: Vec::new(),
            payloads: Vec::new(),
            clip_stack: Vec::new(),
            next_depth: 10,
            scale: if scale > 0.0 { scale } else { 1.0 },
            text,
        }
    }

    fn alloc_depth(&mut self) -> u16 {
        let z = self.next_depth;
        self.next_depth = self.next_depth.saturating_add(1);
        z
    }

    fn current_clip(&self) -> u32 {
        self.clip_stack.last().copied().unwrap_or(CLIP_NONE)
    }

    /// 压入逻辑像素裁剪矩形；后续绘制都会被限制在该矩形内。
    pub fn push_clip(&mut self, rect: Rect) {
        let idx = self.clips.len() as u32;
        self.clips.push(GpuClipNode::from_aabb([
            rect.origin.x,
            rect.origin.y,
            rect.origin.x + rect.size.x,
            rect.origin.y + rect.size.y,
        ]));
        self.clip_stack.push(idx);
    }

    /// 弹出最近一次压入的裁剪矩形。
    pub fn pop_clip(&mut self) {
        let _ = self.clip_stack.pop();
    }

    /// 绘制实心圆角矩形。
    pub fn rect(&mut self, rect: Rect, radius: f32, fill: Token) {
        let z = self.alloc_depth();
        let mut prim = surface(rect, radius, fill, z);
        prim.clip_idx = self.current_clip();
        self.primitives.push(prim);
    }

    /// 绘制带边框的圆角矩形。
    pub fn outlined(
        &mut self,
        rect: Rect,
        radius: f32,
        fill: Token,
        border: Token,
        border_width: f32,
    ) {
        let z = self.alloc_depth();
        let mut prim = outlined(rect, radius, fill, border, border_width, 0.0, z);
        prim.clip_idx = self.current_clip();
        self.primitives.push(prim);
    }

    /// 在指定起点绘制单行文本。
    pub fn text(&mut self, origin: Vec2, content: &str, font_size: f32, color: Token) {
        let quads = self.text.shape_line(content, origin, font_size, self.scale);
        if quads.is_empty() {
            return;
        }
        let z = self.alloc_depth();
        let clip = self.current_clip();
        let start = self.primitives.len();
        emit_glyphs(&quads, color, z, &mut self.primitives, &mut self.payloads);
        for prim in &mut self.primitives[start..] {
            prim.clip_idx = clip;
        }
    }

    /// 在给定矩形内绘制垂直居中、超宽自动尾省略的单行文本。
    pub fn text_elided(&mut self, rect: Rect, content: &str, font_size: f32, color: Token) {
        let quads = self.text.shape_elided(content, rect, font_size, self.scale);
        if quads.is_empty() {
            return;
        }
        let z = self.alloc_depth();
        let clip = self.current_clip();
        let start = self.primitives.len();
        emit_glyphs(&quads, color, z, &mut self.primitives, &mut self.payloads);
        for prim in &mut self.primitives[start..] {
            prim.clip_idx = clip;
        }
    }

    /// 直接提交任意 `unbound-widgets` 控件产出的 `WidgetOutput`（自动重映射 payload 与深度）。
    pub fn widget(&mut self, output: WidgetOutput) {
        let payload_offset = self.payloads.len() as u32;
        self.payloads.extend(output.payloads);
        let base_z = self.alloc_depth();
        let clip = self.current_clip();
        let mut max_z = base_z;
        for mut prim in output.primitives {
            if WidgetOutput::primitive_uses_payload(&prim) {
                prim.extra_payload_idx = prim.extra_payload_idx.saturating_add(payload_offset);
            }
            if prim.clip_idx == CLIP_NONE {
                prim.clip_idx = clip;
            }
            let z = base_z.saturating_add(prim.depth_u16().min(100));
            max_z = max_z.max(z);
            prim.z_and_opacity = GpuPrimitiveInstance::pack_z_opacity(z, prim.opacity());
            self.primitives.push(prim);
        }
        self.next_depth = max_z.saturating_add(1);
    }

    /// 访问底层文本塑形器，便于传给 `unbound_widgets::*_with_shaper` 回调。
    pub fn text_system_mut(&mut self) -> &mut TextSystem {
        self.text
    }

    /// 当前 DPI 逻辑缩放因子。
    #[must_use]
    pub const fn scale(&self) -> f32 {
        self.scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unbound_widgets::title_bar_widget::{
        emit_title_bar_widget_with_shaper, TitleBarWidgetDesc,
    };
    use unbound_widgets::ControlState;

    #[test]
    fn canvas_renders_text_clips_and_title_bar_widget_without_gpu() {
        let mut text = TextSystem::new();
        let mut canvas = UiCanvas::new(&mut text, 1.0);
        canvas.rect(Rect::new(0.0, 0.0, 800.0, 600.0), 0.0, Token::SURFACE);
        canvas.push_clip(Rect::new(10.0, 40.0, 780.0, 540.0));
        canvas.text(
            Vec2::new(20.0, 50.0),
            "Hello Unbound",
            14.0,
            Token::TEXT_PRIMARY,
        );
        canvas.pop_clip();

        let title_desc = TitleBarWidgetDesc::new(Rect::new(0.0, 0.0, 800.0, 36.0), "App", "Sub");
        let output = emit_title_bar_widget_with_shaper(
            1,
            &title_desc,
            ControlState::default(),
            |s, pos, sz| canvas.text_system_mut().shape_line(s, pos, sz, 1.0),
        );
        canvas.widget(output);

        assert!(!canvas.primitives.is_empty());
        assert_eq!(canvas.clips.len(), 1);
        assert!(!text.take_updates().is_empty());
    }
}
