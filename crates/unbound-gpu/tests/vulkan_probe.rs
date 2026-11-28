//! 环境探测：通过统一无头设备工厂检查本机 Vulkan 1.3 设备与特性。
//!
//! 接入 `try_headless_gpu` 与 `UNBOUND_TEST_GPU` / `UNBOUND_L3_REQUIRED` 门控：
//! 无可用设备时本地显式跳过，设置 `UNBOUND_L3_REQUIRED=1` 时立即失败。

use unbound_gpu::device::{gpu_test_guard, try_headless_gpu};

#[test]
fn report_vulkan_capabilities() {
    let _guard = gpu_test_guard();
    let Some(gpu) = try_headless_gpu(8 << 20, 1 << 20) else {
        return;
    };
    let (major, minor, patch) = gpu.api_version();
    println!(
        "selected device: {} (type={:?}, api={}.{}.{}, software={})",
        gpu.device_name(),
        gpu.device_type(),
        major,
        minor,
        patch,
        gpu.is_software_rasterizer()
    );
    assert!(
        gpu.features.missing_required().is_empty(),
        "missing required features: {:?}",
        gpu.features.missing_required()
    );
    gpu.destroy();
}
