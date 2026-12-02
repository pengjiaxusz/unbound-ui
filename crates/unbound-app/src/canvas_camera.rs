//! 通用 2D 画布相机配置与世界⇄屏幕同帧互逆投影。
//!
//! 遵循 ADR-0063 契约：支持基于 `4096 × 4096` chunk 的大世界防抖坐标、缩放、
//! 绕视口中心旋转、水平/垂直镜像与 DPI 缩放，并提供与 `unbound-gpu::Camera::canvas`
//! 对齐的 GPU 相机转换及同帧互逆投影方法 `world_to_screen` / `screen_to_world`。

use unbound_gpu::Camera;
use unbound_math::{Vec2, CHUNK_SIZE};

/// 通用 2D 无限画布相机配置。
///
/// 约定：`(chunk_id, local_pos)` 表示映射到视口**中心**的世界坐标点。
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct CanvasCamera2D {
    /// 相机中心所在的世界 chunk ID（每块 `CHUNK_SIZE = 4096.0` 逻辑单位）。
    pub chunk_id: [i32; 2],
    /// 相机中心在 `chunk_id` 内的局部世界坐标。
    pub local_pos: Vec2,
    /// 画布缩放倍率（`1.0 == 100%`）。
    pub zoom: f32,
    /// 绕视口中心的旋转角（弧度，在 2D Y-down 屏幕坐标系中顺时针为正）。
    pub rotation_rad: f32,
    /// 水平镜像翻转。
    pub flip_x: bool,
    /// 垂直镜像翻转。
    pub flip_y: bool,
    /// 操作系统 DPI × 应用缩放比。
    pub dpi_scale: f32,
}

impl Default for CanvasCamera2D {
    fn default() -> Self {
        Self {
            chunk_id: [0, 0],
            local_pos: Vec2::ZERO,
            zoom: 1.0,
            rotation_rad: 0.0,
            flip_x: false,
            flip_y: false,
            dpi_scale: 1.0,
        }
    }
}

impl CanvasCamera2D {
    /// 构造指定 chunked 焦点、缩放倍率与 DPI 缩放的画布相机。
    #[must_use]
    pub const fn new(chunk_id: [i32; 2], local_pos: Vec2, zoom: f32, dpi_scale: f32) -> Self {
        Self {
            chunk_id,
            local_pos,
            zoom,
            rotation_rad: 0.0,
            flip_x: false,
            flip_y: false,
            dpi_scale,
        }
    }

    /// 构造默认缩放与旋转的 chunked 画布相机。
    #[must_use]
    pub const fn with_chunk_local(chunk_id: [i32; 2], local_pos: Vec2) -> Self {
        Self::new(chunk_id, local_pos, 1.0, 1.0)
    }

    /// 设置缩放倍率。
    #[must_use]
    pub const fn with_zoom(mut self, zoom: f32) -> Self {
        self.zoom = zoom;
        self
    }

    /// 设置绕视口中心的旋转角（弧度）。
    #[must_use]
    pub const fn with_rotation_rad(mut self, rotation_rad: f32) -> Self {
        self.rotation_rad = rotation_rad;
        self
    }

    /// 设置水平/垂直镜像翻转。
    #[must_use]
    pub const fn with_flip(mut self, flip_x: bool, flip_y: bool) -> Self {
        self.flip_x = flip_x;
        self.flip_y = flip_y;
        self
    }

    /// 设置 DPI 缩放比。
    #[must_use]
    pub const fn with_dpi_scale(mut self, dpi_scale: f32) -> Self {
        self.dpi_scale = dpi_scale;
        self
    }

    /// 将 `(chunk_id, local_pos)` 归一化为 `local_pos ∈ [0, CHUNK_SIZE)` 的规范 chunked 坐标。
    #[must_use]
    pub fn normalize_chunked(chunk_id: [i32; 2], local_pos: Vec2) -> ([i32; 2], Vec2) {
        let chunk_f = f64::from(CHUNK_SIZE);
        let dx_chunks = (f64::from(local_pos.x) / chunk_f).floor();
        let dy_chunks = (f64::from(local_pos.y) / chunk_f).floor();

        let mut cx = i64::from(chunk_id[0]) + dx_chunks as i64;
        let mut cy = i64::from(chunk_id[1]) + dy_chunks as i64;
        let mut lx = (f64::from(local_pos.x) - dx_chunks * chunk_f) as f32;
        let mut ly = (f64::from(local_pos.y) - dy_chunks * chunk_f) as f32;

        if lx >= CHUNK_SIZE {
            cx += 1;
            lx = 0.0;
        }
        if ly >= CHUNK_SIZE {
            cy += 1;
            ly = 0.0;
        }

        (
            [
                cx.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
                cy.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            ],
            Vec2::new(lx, ly),
        )
    }

    /// 就地归一化当前相机焦点坐标到 `[0, CHUNK_SIZE)` 区间。
    pub fn normalize(&mut self) {
        let (chunk_id, local_pos) = Self::normalize_chunked(self.chunk_id, self.local_pos);
        self.chunk_id = chunk_id;
        self.local_pos = local_pos;
    }

    /// 返回经过有限性与正值保护的有效缩放倍率。
    #[inline]
    #[must_use]
    pub fn effective_zoom(&self) -> f32 {
        if self.zoom.is_finite() && self.zoom > 0.0 {
            self.zoom
        } else {
            1.0
        }
    }

    /// 返回经过有限性与正值保护的有效 DPI 缩放比。
    #[inline]
    #[must_use]
    pub fn effective_dpi_scale(&self) -> f32 {
        if self.dpi_scale.is_finite() && self.dpi_scale > 0.0 {
            self.dpi_scale
        } else {
            1.0
        }
    }

    /// 返回经过有限性保护的旋转角（弧度）。
    #[inline]
    #[must_use]
    pub fn effective_rotation_rad(&self) -> f32 {
        if self.rotation_rad.is_finite() {
            self.rotation_rad
        } else {
            0.0
        }
    }

    /// 转换为 [`unbound_gpu::Camera::canvas`] 供 `PassLayer::Canvas` 渲染通道使用。
    #[must_use]
    pub fn to_gpu_camera(&self) -> Camera {
        Camera::canvas(
            self.chunk_id,
            [self.local_pos.x, self.local_pos.y],
            self.effective_zoom(),
            self.effective_dpi_scale(),
        )
    }

    /// 将 chunked 世界坐标投影到逻辑像素屏幕坐标（与 `viewport_logical` 中心对齐）。
    #[must_use]
    pub fn world_to_screen(
        &self,
        chunk_id: [i32; 2],
        local_pos: Vec2,
        viewport_logical: Vec2,
    ) -> Vec2 {
        let chunk_f = f64::from(CHUNK_SIZE);
        let rel_x = (i64::from(chunk_id[0]) - i64::from(self.chunk_id[0])) as f64 * chunk_f
            + (f64::from(local_pos.x) - f64::from(self.local_pos.x));
        let rel_y = (i64::from(chunk_id[1]) - i64::from(self.chunk_id[1])) as f64 * chunk_f
            + (f64::from(local_pos.y) - f64::from(self.local_pos.y));

        let fx = if self.flip_x { -rel_x } else { rel_x };
        let fy = if self.flip_y { -rel_y } else { rel_y };

        let (sin_r, cos_r) = f64::from(self.effective_rotation_rad()).sin_cos();
        let rx = fx * cos_r - fy * sin_r;
        let ry = fx * sin_r + fy * cos_r;

        let zoom = f64::from(self.effective_zoom());
        let sx = rx * zoom + f64::from(viewport_logical.x) * 0.5;
        let sy = ry * zoom + f64::from(viewport_logical.y) * 0.5;
        Vec2::new(sx as f32, sy as f32)
    }

    /// 将逻辑像素屏幕坐标反投影回归一化后的 chunked 世界坐标 `(chunk_id, local_pos)`。
    ///
    /// 与 [`Self::world_to_screen`] 在同一相机状态下互为精确逆变换。
    #[must_use]
    pub fn screen_to_world(
        &self,
        screen_logical: Vec2,
        viewport_logical: Vec2,
    ) -> ([i32; 2], Vec2) {
        let zoom = f64::from(self.effective_zoom());
        let sx = (f64::from(screen_logical.x) - f64::from(viewport_logical.x) * 0.5) / zoom;
        let sy = (f64::from(screen_logical.y) - f64::from(viewport_logical.y) * 0.5) / zoom;

        let (sin_r, cos_r) = f64::from(self.effective_rotation_rad()).sin_cos();
        let ux = sx * cos_r + sy * sin_r;
        let uy = -sx * sin_r + sy * cos_r;

        let rel_x = if self.flip_x { -ux } else { ux };
        let rel_y = if self.flip_y { -uy } else { uy };

        let chunk_f = f64::from(CHUNK_SIZE);
        let world_x = f64::from(self.local_pos.x) + rel_x;
        let world_y = f64::from(self.local_pos.y) + rel_y;
        let dx_chunks = (world_x / chunk_f).floor();
        let dy_chunks = (world_y / chunk_f).floor();

        let mut cx = i64::from(self.chunk_id[0]) + dx_chunks as i64;
        let mut cy = i64::from(self.chunk_id[1]) + dy_chunks as i64;
        let mut lx = (world_x - dx_chunks * chunk_f) as f32;
        let mut ly = (world_y - dy_chunks * chunk_f) as f32;

        if lx >= CHUNK_SIZE {
            cx += 1;
            lx = 0.0;
        }
        if ly >= CHUNK_SIZE {
            cy += 1;
            ly = 0.0;
        }

        (
            [
                cx.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
                cy.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            ],
            Vec2::new(lx, ly),
        )
    }

    /// 将 chunked 世界坐标投影到物理像素屏幕坐标（按 `dpi_scale` 缩放）。
    #[must_use]
    pub fn world_to_screen_physical(
        &self,
        chunk_id: [i32; 2],
        local_pos: Vec2,
        viewport_physical: Vec2,
    ) -> Vec2 {
        let dpi = self.effective_dpi_scale();
        let viewport_logical = Vec2::new(viewport_physical.x / dpi, viewport_physical.y / dpi);
        let logical = self.world_to_screen(chunk_id, local_pos, viewport_logical);
        Vec2::new(logical.x * dpi, logical.y * dpi)
    }

    /// 将物理像素屏幕坐标反投影回归一化后的 chunked 世界坐标。
    #[must_use]
    pub fn screen_to_world_physical(
        &self,
        screen_physical: Vec2,
        viewport_physical: Vec2,
    ) -> ([i32; 2], Vec2) {
        let dpi = self.effective_dpi_scale();
        let screen_logical = Vec2::new(screen_physical.x / dpi, screen_physical.y / dpi);
        let viewport_logical = Vec2::new(viewport_physical.x / dpi, viewport_physical.y / dpi);
        self.screen_to_world(screen_logical, viewport_logical)
    }

    /// 便捷方法：将 `[0, 0]` chunk 下的平面世界坐标投影到逻辑像素屏幕坐标。
    #[must_use]
    pub fn world_point_to_screen(&self, world_pos: Vec2, viewport_logical: Vec2) -> Vec2 {
        self.world_to_screen([0, 0], world_pos, viewport_logical)
    }

    /// 便捷方法：将逻辑像素屏幕坐标反投影为 `[0, 0]` chunk 下的平面世界坐标。
    #[must_use]
    pub fn screen_to_world_point(&self, screen_logical: Vec2, viewport_logical: Vec2) -> Vec2 {
        let (chunk_id, local_pos) = self.screen_to_world(screen_logical, viewport_logical);
        Vec2::new(
            chunk_id[0] as f32 * CHUNK_SIZE + local_pos.x,
            chunk_id[1] as f32 * CHUNK_SIZE + local_pos.y,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_and_screen_roundtrip_across_chunks_rotation_and_flips() {
        let cam = CanvasCamera2D::new([3, -2], Vec2::new(1250.5, 3100.25), 1.75, 2.0)
            .with_rotation_rad(0.42)
            .with_flip(true, false);
        let viewport = Vec2::new(1280.0, 720.0);

        let target_chunk = [4, -1];
        let target_local = Vec2::new(512.0, 128.0);
        let screen = cam.world_to_screen(target_chunk, target_local, viewport);
        let (back_chunk, back_local) = cam.screen_to_world(screen, viewport);

        assert_eq!(back_chunk, target_chunk);
        assert!((back_local.x - target_local.x).abs() < 1e-2);
        assert!((back_local.y - target_local.y).abs() < 1e-2);

        let phys_vp = Vec2::new(2560.0, 1440.0);
        let screen_phys = cam.world_to_screen_physical(target_chunk, target_local, phys_vp);
        assert!((screen_phys.x - screen.x * 2.0).abs() < 1e-2);
        assert!((screen_phys.y - screen.y * 2.0).abs() < 1e-2);
        let (back_phys_chunk, back_phys_local) = cam.screen_to_world_physical(screen_phys, phys_vp);
        assert_eq!(back_phys_chunk, target_chunk);
        assert!((back_phys_local.x - target_local.x).abs() < 1e-2);
        assert!((back_phys_local.y - target_local.y).abs() < 1e-2);
    }

    #[test]
    fn to_gpu_camera_matches_canvas_constructor_and_sanitizes_invalid_values() {
        let cam = CanvasCamera2D::new([-1, 2], Vec2::new(100.0, 200.0), 2.5, 1.5);
        let gpu = cam.to_gpu_camera();
        assert_eq!(gpu, Camera::canvas([-1, 2], [100.0, 200.0], 2.5, 1.5));

        let invalid = CanvasCamera2D::new([0, 0], Vec2::ZERO, -3.0, 0.0);
        let gpu_safe = invalid.to_gpu_camera();
        assert_eq!(gpu_safe, Camera::canvas([0, 0], [0.0, 0.0], 1.0, 1.0));
    }
}
