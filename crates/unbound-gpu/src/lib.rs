//! GPU 后端：内存协议、分配器与 Vulkan 1.3 设备层。
//!
//! 模块布局按里程碑划分：
//!
//! | 模块 | 里程碑 | 职责 |
//! | :--- | :--- | :--- |
//! | [`data`] | M1 | 64B 图元 / Push Constant 内存协议 |
//! | [`tlsf`] | M1 | O(1) 设备内存分配器 |
//! | [`quarantine`] | M1 | 面向在飞帧的 epoch 延迟释放队列 |
//! | [`ring`] | M1 | 逐帧瞬态环形缓冲区 |
//! | [`pool`] | M1 | 持久化池 + 稀疏散布更新补丁 |
//! | [`sort`] | M1 | 64 位排序键编码与 CPU 参考排序 |
//! | [`device`] | M1 | Vulkan 实例/设备/特性初始化与诊断 |
//! | [`shader`] | M1 | 已编译的 SPIR-V 模块 |
//! | [`pipeline`] | M1 | Uber 着色器与计算管线 |
//! | [`frame`] | M1 | Pass 调度与间接绘制提交 |
//! | [`video`] | M2 | 双路径视频上传、YUV/HDR 计算转换与能力画像 |
//!
//! 前六个模块为纯 CPU 实现，覆盖单元测试，可在无 GPU 的任意机器（含 CI）上运行。

#![deny(unsafe_op_in_unsafe_fn)]
#![warn(missing_debug_implementations)]

pub mod atlas;
pub mod bc7_atlas;
pub mod curve;
pub mod custom_pass;
pub mod data;
pub mod debug;
pub mod device;
pub mod frame;
pub mod inspector;
pub mod pipeline;
pub mod pool;
pub mod quarantine;
pub mod ring;
pub mod sdf;
pub mod shader;
pub mod sort;
pub mod surface;
pub mod surface_extensions;
pub mod swapchain;
pub mod texture_blur;
pub mod tile_atlas;
pub mod timing;
pub mod tlsf;
pub mod video;

pub use atlas::{AtlasKind, AtlasSet, AtlasTexture, AtlasUpload};
pub use bc7_atlas::{
    validate_bc7_subregion, BC7_BLOCK_BYTES, BC7_BLOCK_DIM, BC7_MODE6_TRANSPARENT_BLACK,
    BC7_PAGE_SIZE,
};
pub use curve::{cubic_to_draws, CurveDraw};
pub use custom_pass::{
    clamp_render_scale, compute_viewport_physical_extent, CustomViewportPass, ViewportCamera3D,
    ViewportCameraConstraints, ViewportDepthMode, ViewportId, ViewportMsaa, ViewportPassContext,
    ViewportReadback, ViewportRenderPassDesc, MAX_VIEWPORT_RENDER_SCALE, MIN_VIEWPORT_RENDER_SCALE,
};
pub use data::{
    pack_rgba8, unpack_rgba8, BlendMode, DrawIndirectCommand, FramePushConstants, GpuClipNode,
    GpuPayload, GpuPrimitiveInstance, GpuScatterPatch, GpuTransform, ImageChannelMask, PassLayer,
    PrimFlags, PrimType, PushConstants, SortedEntry, SubElement, TransformFlags, CLIP_NONE,
    GRADIENT_FLAG_DIRECT_RGBA, IMAGE_FILTER_MASK, IMAGE_FILTER_SHIFT, IMAGE_FLAG_DISABLE_ALPHA,
    IMAGE_FLAG_HALO_UV, IMAGE_FLAG_ROTATE_CCW90, PRIMITIVE_STRIDE, TRANSFORM_ANIMATED_BIT,
    TRIANGLE_EDGE_AA_0, TRIANGLE_EDGE_AA_1, TRIANGLE_EDGE_AA_2, TRIANGLE_EDGE_AA_ALL,
};
pub use debug::{
    is_device_lost, recover_with, RecoveryError, RecoveryPolicy, RenderDoc, ValidationCounter,
    VALIDATION,
};
pub use device::{
    build_gpu_vram_telemetry, create_headless_gpu, explain_vk_result, filter_instance_extensions,
    is_13_backport_device_extension, is_l3_required_from_env, is_optional_device_extension,
    is_optional_instance_extension, last_init_diagnostics, resolve_device_extensions,
    sum_device_local_heap_bytes, try_headless_gpu, Buffer, CompressedTextureBackend,
    CompressedTextureCapabilities, DeviceExtensionResolution, Gpu, GpuConfig, GpuError,
    GpuFeatures, GpuInitDiagnostics, GpuVramTelemetry, InstanceExtensionResolution, MemoryKind,
    TestGpuMode, Timeline,
};
pub use frame::{
    Camera, FrameStats, GpuMemoryWatermark, ManagedExternalTextureDesc, Renderer, SceneUpload,
};
pub use pool::{PersistentPool, PoolHandle, PoolStats, ScatterPatch};
pub use quarantine::{EpochQuarantine, QuarantinedBlock};
pub use ring::TransientRing;
pub use sdf::SdfPipeline;
pub use sort::SortKey;
pub use surface::{Surface, Swapchain};
pub use swapchain::{is_supported, PresentConfig, PresentMode, ResizeBehaviour};
pub use timing::{FrameTiming, TimestampRing, TimestampScope, TimestampSlotTracker};
pub use tlsf::{AllocError, Tlsf, TlsfStats, MIN_BLOCK};

pub use inspector::{
    ChannelMask, ExtendedExternalSlots, ExternalImageDesc, ExternalMemoryHandleKind,
    ExternalMemoryImporter, ImportedExternalTexture, TextureInspectorParams,
    EXTENDED_EXTERNAL_SLOTS,
};
pub use pipeline::{
    ExternalTextureFilter, TextureAddressMode, EXTERNAL_TEXTURE_BASE, EXTERNAL_TEXTURE_SLOTS,
    MAX_ATLAS_LAYERS, MAX_RGBA_BINDLESS_SLOTS,
};
pub use texture_blur::{
    KawasePassKind, KawasePassStep, TextureBlurParams, TextureBlurPlan, TextureBlurSlotTracker,
    TextureBlurSyncDecision, DEFAULT_MAX_BLUR_RADIUS, MAX_KAWASE_ROUNDS, MIN_TWO_LEVEL_EXTENT,
};
pub use tile_atlas::{
    compute_tile_cell_uv, validate_tile_rgba8_bytes, TileAllocOutcome, TileAtlasAllocator,
    TileAtlasConfig, TileAtlasLayout, TileAtlasManager, TileAtlasPagePreset, TileCellLocation,
    DEFAULT_CELL_PX, DEFAULT_COLD_PAGE_RETAIN_FRAMES, DEFAULT_TILE_HALO_PX, DEFAULT_TILE_PX,
    MAX_TILE_GRID_DIM, MAX_TILE_PAGE_DIM, RGBA8_BYTES_PER_PIXEL,
};
pub use video::{
    convert_video_frame_cpu, convert_yuv_pixel_cpu, convert_yuv_pixel_cpu_with_peak,
    resolve_upload_tier, StagingRingScheduler, VideoAsyncStagingRing, VideoConvertPush,
    VideoDeferredDestroyQueue, VideoFormatMask, VideoFrameUploadResult, VideoUploadCapabilities,
    VideoUploadTier, DEFAULT_HDR_PEAK_NITS, SDR_REFERENCE_WHITE_NITS,
};
