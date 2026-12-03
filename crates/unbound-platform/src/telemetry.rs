//! 宿主机硬件与进程内存轻量遥测探针。
//!
//! 零重依赖采集当前宿主机的物理内存总量、可用物理内存、当前进程常驻集（RSS）
//! 与逻辑 CPU 核心数：
//!
//! * **Windows**：复用 `windows` crate 的 `GlobalMemoryStatusEx` 与 `GetProcessMemoryInfo`；
//! * **Linux**：直接解析 `/proc/meminfo` 与 `/proc/self/status`（`VmRSS`）；
//! * **其余平台**：内存字段安全回退为 `0`，逻辑核心数通过标准库探测，绝不 panic。

/// 宿主机物理内存、当前进程常驻集（RSS）与逻辑 CPU 核心数遥测快照。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct HostMemoryTelemetry {
    /// 宿主机总物理内存（字节）；采集失败或不支持的平台返回 `0`。
    pub total_physical_bytes: u64,
    /// 宿主机当前可用物理内存（字节）；采集失败或不支持的平台返回 `0`。
    pub available_physical_bytes: u64,
    /// 当前进程常驻集大小（Resident Set Size / Working Set，字节）；采集失败或不支持的平台返回 `0`。
    pub process_rss_bytes: u64,
    /// 宿主机可用逻辑 CPU 核心数；探测失败时安全回退为 `0`。
    pub logical_cpu_cores: u32,
}

impl HostMemoryTelemetry {
    /// 同步采集一次宿主机硬件与进程内存遥测快照。
    #[must_use]
    pub fn sample() -> Self {
        query_host_memory_telemetry()
    }
}

/// 同步采集宿主机物理内存、当前进程常驻集（RSS）与逻辑 CPU 核心数。
///
/// 任何平台读取失败或权限受限时均安全回退为 `0`，绝不 panic。
#[must_use]
pub fn query_host_memory_telemetry() -> HostMemoryTelemetry {
    let logical_cpu_cores = std::thread::available_parallelism()
        .ok()
        .and_then(|count| u32::try_from(count.get()).ok())
        .unwrap_or(0);
    let (total_physical_bytes, available_physical_bytes, process_rss_bytes) =
        query_platform_memory_bytes();

    HostMemoryTelemetry {
        total_physical_bytes,
        available_physical_bytes,
        process_rss_bytes,
        logical_cpu_cores,
    }
}

/// 解析 Linux `/proc/meminfo` 文本内容，返回 `(total_physical_bytes, available_physical_bytes)`。
///
/// 优先读取 `MemAvailable`；若旧版内核未提供 `MemAvailable`，则回退使用 `MemFree`。
/// 遇到格式异常、缺失字段或空输入时安全返回 `0`，绝不 panic。
#[must_use]
pub fn parse_proc_meminfo(contents: &str) -> (u64, u64) {
    let mut total_bytes: Option<u64> = None;
    let mut available_bytes: Option<u64> = None;
    let mut free_bytes: Option<u64> = None;

    for line in contents.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_bytes = parse_proc_memory_value(rest);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            available_bytes = parse_proc_memory_value(rest);
        } else if let Some(rest) = line.strip_prefix("MemFree:") {
            free_bytes = parse_proc_memory_value(rest);
        }
        if total_bytes.is_some() && available_bytes.is_some() {
            break;
        }
    }

    (
        total_bytes.unwrap_or(0),
        available_bytes.or(free_bytes).unwrap_or(0),
    )
}

/// 解析 Linux `/proc/self/status` 文本内容中的 `VmRSS` 字段并返回字节数。
///
/// 缺失或格式非法时安全返回 `0`，绝不 panic。
#[must_use]
pub fn parse_proc_status_vm_rss(contents: &str) -> u64 {
    for line in contents.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            return parse_proc_memory_value(rest).unwrap_or(0);
        }
    }
    0
}

/// 解析 `/proc` 内存行冒号后的数值与可选单位（默认按 KiB 换算为字节）。
fn parse_proc_memory_value(raw: &str) -> Option<u64> {
    let mut parts = raw.split_whitespace();
    let value: u64 = parts.next()?.parse().ok()?;
    let multiplier = match parts.next() {
        Some("B" | "b") => 1u64,
        Some("mB" | "MB" | "MiB") => 1024u64 * 1024u64,
        Some("gB" | "GB" | "GiB") => 1024u64 * 1024u64 * 1024u64,
        // Linux `/proc/meminfo` 与 `/proc/self/status` 默认使用 `kB`（KiB = 1024 字节）。
        _ => 1024u64,
    };
    Some(value.saturating_mul(multiplier))
}

#[cfg(windows)]
fn query_platform_memory_bytes() -> (u64, u64, u64) {
    use ::windows::Win32::Foundation::HANDLE;
    use ::windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use ::windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut total_physical_bytes = 0u64;
    let mut available_physical_bytes = 0u64;
    let mut process_rss_bytes = 0u64;

    let mut mem_status = MEMORYSTATUSEX {
        dwLength: core::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `mem_status` 为栈上有效可写结构体且已正确填充 `dwLength`。
    if unsafe { GlobalMemoryStatusEx(&mut mem_status) }.is_ok() {
        total_physical_bytes = mem_status.ullTotalPhys;
        available_physical_bytes = mem_status.ullAvailPhys;
    }

    // Win32 当前进程伪句柄固定为 `(HANDLE)-1`，与 `GetCurrentProcess()` 等价且无需关闭。
    let current_process = HANDLE((-1isize) as *mut core::ffi::c_void);
    let counters_size = core::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: counters_size,
        ..Default::default()
    };
    // SAFETY: `current_process` 为当前进程伪句柄，`counters` 为栈上有效可写结构体且 `cb` 匹配其字节大小。
    if unsafe { GetProcessMemoryInfo(current_process, &mut counters, counters_size) }.is_ok() {
        process_rss_bytes = counters.WorkingSetSize as u64;
    }

    (
        total_physical_bytes,
        available_physical_bytes,
        process_rss_bytes,
    )
}

#[cfg(target_os = "linux")]
fn query_platform_memory_bytes() -> (u64, u64, u64) {
    let (total_physical_bytes, available_physical_bytes) = std::fs::read_to_string("/proc/meminfo")
        .map(|content| parse_proc_meminfo(&content))
        .unwrap_or((0, 0));
    let process_rss_bytes = std::fs::read_to_string("/proc/self/status")
        .map(|content| parse_proc_status_vm_rss(&content))
        .unwrap_or(0);
    (
        total_physical_bytes,
        available_physical_bytes,
        process_rss_bytes,
    )
}

#[cfg(not(any(windows, target_os = "linux")))]
fn query_platform_memory_bytes() -> (u64, u64, u64) {
    (0, 0, 0)
}
