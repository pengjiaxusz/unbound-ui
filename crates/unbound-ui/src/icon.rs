//! 高层应用图标管线（`AppIcon`）。
//!
//! 统一封装多分辨率 RGBA8 应用图标，同一份资产可同时用于：
//! - 平台原生窗口图标（任务栏 / Alt+Tab / 系统小图标，经 [`AppIcon::to_window_icon`]）；
//! - 自绘标题栏左侧 16px 应用图标与启动画面居中大图标（经外部 Bindless 纹理槽绘制）。

use std::io::Cursor;

use unbound_platform::{WindowIcon, WindowIconFrame};

/// 框架内置默认 256×256 PNG 图标资产。
const FRAMEWORK_ICON_256_PNG: &[u8] = include_bytes!("../assets/unbound-ui-256.png");
/// 框架内置默认 32×32 PNG 图标资产。
const FRAMEWORK_ICON_32_PNG: &[u8] = include_bytes!("../assets/unbound-ui-32.png");

/// 多分辨率应用图标集合。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppIcon {
    frames: Vec<WindowIconFrame>,
}

impl AppIcon {
    /// 返回框架内置默认图标（包含 256×256 与 32×32 两档分辨率）。
    #[must_use]
    pub fn framework_default() -> Self {
        let mut frames = Vec::with_capacity(2);
        if let Ok(frame) = decode_png_frame(FRAMEWORK_ICON_256_PNG) {
            frames.push(frame);
        }
        if let Ok(frame) = decode_png_frame(FRAMEWORK_ICON_32_PNG) {
            frames.push(frame);
        }
        if frames.is_empty() {
            // 极端兜底：生成 32×32 纯色占位帧，确保绝不 panic。
            let fallback = vec![0x3B, 0x82, 0xF6, 0xFF].repeat(32 * 32);
            if let Some(frame) = WindowIconFrame::new(32, 32, fallback) {
                frames.push(frame);
            }
        }
        Self { frames }
    }

    /// 从单份 PNG 字节流解码构造应用图标。
    ///
    /// # Errors
    /// 当 PNG 字节流损坏、格式不受支持或尺寸无效时返回可读错误说明。
    pub fn from_png_bytes(bytes: &[u8]) -> Result<Self, String> {
        let frame = decode_png_frame(bytes)?;
        Ok(Self {
            frames: vec![frame],
        })
    }

    /// 从多份不同分辨率的 PNG 字节流解码构造多分辨率应用图标。
    ///
    /// # Errors
    /// 当输入列表为空或任一 PNG 解码失败时返回可读错误说明。
    pub fn from_png_frames(slices: &[&[u8]]) -> Result<Self, String> {
        if slices.is_empty() {
            return Err(String::from("icon PNG frame list cannot be empty"));
        }
        let mut frames = Vec::with_capacity(slices.len());
        for bytes in slices {
            frames.push(decode_png_frame(bytes)?);
        }
        Ok(Self { frames })
    }

    /// 从直通 RGBA8 像素数据构造单分辨率应用图标。
    ///
    /// # Errors
    /// 当宽高为零或像素字节数不等于 `width * height * 4` 时返回错误说明。
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, String> {
        let frame = WindowIconFrame::new(width, height, rgba)
            .ok_or_else(|| format!("invalid RGBA icon buffer for dimensions {width}x{height}"))?;
        Ok(Self {
            frames: vec![frame],
        })
    }

    /// 转换为平台层 [`WindowIcon`] 以设置任务栏与系统窗口图标。
    #[must_use]
    pub fn to_window_icon(&self) -> WindowIcon {
        WindowIcon::from_frames(self.frames.clone())
    }

    /// 按目标边长（像素）选择最合适的图标帧：优先选不小于 `target_size` 的最小帧，
    /// 若所有帧均小于 `target_size` 则回退至最大可用帧。
    #[must_use]
    pub fn best_frame(&self, target_size: u32) -> Option<&WindowIconFrame> {
        let mut best_ge: Option<&WindowIconFrame> = None;
        let mut largest: Option<&WindowIconFrame> = None;
        for frame in self.frames.iter().filter(|f| f.is_valid()) {
            let side = frame.width.min(frame.height);
            if side >= target_size && best_ge.is_none_or(|cur| side < cur.width.min(cur.height)) {
                best_ge = Some(frame);
            }
            if largest.is_none_or(|cur| side > cur.width.min(cur.height)) {
                largest = Some(frame);
            }
        }
        best_ge.or(largest)
    }

    /// 返回包含的全部图标帧切片。
    #[must_use]
    pub fn frames(&self) -> &[WindowIconFrame] {
        &self.frames
    }

    /// 图标是否不包含任何有效帧。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }
}

/// 将 PNG 字节流解码为直通 RGBA8 图标帧。
fn decode_png_frame(bytes: &[u8]) -> Result<WindowIconFrame, String> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|err| format!("failed to read PNG header: {err}"))?;
    let buf_size = reader
        .output_buffer_size()
        .ok_or_else(|| String::from("PNG output buffer size overflow"))?;
    let mut buf = vec![0u8; buf_size];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|err| format!("failed to decode PNG frame: {err}"))?;
    let src = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => src.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((info.width as usize) * (info.height as usize) * 4);
            for px in src.chunks_exact(3) {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity((info.width as usize) * (info.height as usize) * 4);
            for px in src.chunks_exact(2) {
                out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity((info.width as usize) * (info.height as usize) * 4);
            for &g in src {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        other => {
            return Err(format!("unsupported PNG color type: {other:?}"));
        }
    };
    WindowIconFrame::new(info.width, info.height, rgba).ok_or_else(|| {
        format!(
            "invalid decoded PNG dimensions {}x{}",
            info.width, info.height
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framework_default_decodes_multi_resolution_frames() {
        let icon = AppIcon::framework_default();
        assert!(!icon.is_empty());
        assert_eq!(icon.frames().len(), 2);
        assert_eq!(
            icon.best_frame(16).map(|f| (f.width, f.height)),
            Some((32, 32))
        );
        assert_eq!(
            icon.best_frame(32).map(|f| (f.width, f.height)),
            Some((32, 32))
        );
        assert_eq!(
            icon.best_frame(128).map(|f| (f.width, f.height)),
            Some((256, 256))
        );

        let win_icon = icon.to_window_icon();
        assert_eq!(win_icon.frames.len(), 2);
    }

    #[test]
    fn from_rgba_validates_buffer_size() {
        assert!(AppIcon::from_rgba(0, 16, Vec::new()).is_err());
        assert!(AppIcon::from_rgba(4, 4, vec![0; 12]).is_err());
        let ok = AppIcon::from_rgba(4, 4, vec![255; 64]).expect("valid 4x4 rgba");
        assert_eq!(ok.best_frame(4).map(|f| f.width), Some(4));
    }

    #[test]
    fn from_png_bytes_rejects_corrupt_input() {
        assert!(AppIcon::from_png_bytes(b"not a png").is_err());
    }
}
