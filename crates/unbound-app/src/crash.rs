//! Opt-in 崩溃诊断报告与纯内存面包屑工具箱（ADR-0068）。
//!
//! 本模块默认不劫持进程全局 panic hook，也不执行任何隐式磁盘 I/O（遵守 ADR-0062）。
//! 宿主应用可在 `main()` 入口显式调用 [`install_panic_hook`]，以便在发生 Rust panic 时：
//!
//! 1. 强制捕获完整调用栈、panic 现场、运行环境/GPU 摘要及最近帧内存面包屑；
//! 2. 始终向 `stderr` 输出可直接粘贴至 Issue 的结构化 Markdown 诊断报告；
//! 3. 在交互桌面模式下弹出操作系统原生崩溃对话框（不依赖已可能损坏的自绘/Vulkan 管线），
//!    用户确认后一键将完整报告复制到系统剪贴板；
//! 4. 通过 [`CrashReportConfig::on_report`] 回调允许宿主应用自行决定是否落盘或上报。

use std::backtrace::Backtrace;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::panic::PanicHookInfo;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use unbound_platform::{show_native_crash_dialog, ClipboardProvider, SystemClipboard};

/// 纯内存崩溃面包屑环形缓冲区的最大条目数。
pub const MAX_CRASH_BREADCRUMBS: usize = 32;

/// 弹窗摘要中 panic 消息的最大字符数，防止超长消息撑破原生对话框。
const MAX_DIALOG_MESSAGE_CHARS: usize = 360;

/// 单条纯内存崩溃面包屑记录。
///
/// 严禁写入用户输入文本、剪贴板原文、本地文件路径或环境变量等敏感信息，
/// 仅记录帧号、运行时阶段与静态/数值诊断标签。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrashBreadcrumb {
    /// 关联的帧号。
    pub frame: u64,
    /// 运行时执行阶段标识（如 `"view"`、`"layout"`、`"paint"`、`"input"`）。
    pub phase: &'static str,
    /// 脱敏后的轻量数值或静态语义摘要（如 `"viewport=1280x720"`、`"nodes=142"`）。
    pub detail: String,
}

/// 固定容量的纯内存崩溃面包屑环形缓冲区。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CrashBreadcrumbRing {
    capacity: usize,
    entries: VecDeque<CrashBreadcrumb>,
}

impl CrashBreadcrumbRing {
    /// 创建指定容量的环形缓冲区（容量至少为 1）。
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            capacity: cap,
            entries: VecDeque::with_capacity(cap),
        }
    }

    /// 追加一条面包屑；超过容量上限时淘汰最旧记录。
    pub fn push(&mut self, entry: CrashBreadcrumb) {
        if self.entries.len() >= self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    /// 返回按时间先后顺序排列的只读快照副本。
    #[must_use]
    pub fn snapshot(&self) -> Vec<CrashBreadcrumb> {
        self.entries.iter().cloned().collect()
    }

    /// 清空全部面包屑。
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// 当前已记录的条目数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 缓冲区是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// 运行期注入的环境与图形适配器摘要（纯内存只读元数据）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuntimeMetadata {
    /// 渲染后端名称（如 `"Vulkan"`）。
    pub gpu_backend: Option<String>,
    /// 图形适配器名称（如 `"NVIDIA GeForce RTX 5070"`）。
    pub gpu_adapter: Option<String>,
    /// 宿主补充的静态运行模式或标签（严禁含用户隐私/路径）。
    pub extra: Option<String>,
}

/// 结构化崩溃诊断报告（ADR-0068）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanicReport {
    /// 宿主应用名称。
    pub app_name: String,
    /// 宿主应用版本号。
    pub app_version: String,
    /// `unbound-ui` 框架版本号。
    pub framework_version: String,
    /// 操作系统标识。
    pub os: String,
    /// CPU 架构标识。
    pub arch: String,
    /// 发生 panic 的线程名。
    pub thread_name: String,
    /// Panic 源码位置（`file:line:col`）。
    pub location: String,
    /// Panic 负载文本。
    pub message: String,
    /// Unix 秒级 UTC 时间戳。
    pub timestamp_unix_secs: u64,
    /// 运行期元数据摘要。
    pub runtime: RuntimeMetadata,
    /// 最近记录的崩溃面包屑。
    pub breadcrumbs: Vec<CrashBreadcrumb>,
    /// 强制捕获的调用栈文本。
    pub backtrace: String,
    /// 可选的问题反馈链接（如 GitHub Issue 创建页）。
    pub issue_url: Option<String>,
}

impl PanicReport {
    /// 格式化为可直接粘贴至 GitHub Issue 的结构化 Markdown 报告。
    #[must_use]
    pub fn to_markdown(&self) -> String {
        let mut out = String::with_capacity(2048);
        let _ = writeln!(out, "# Crash Diagnostic Report");
        let _ = writeln!(out);
        let _ = writeln!(out, "- **App**: {} ({})", self.app_name, self.app_version);
        let _ = writeln!(
            out,
            "- **Framework**: unbound-ui {}",
            self.framework_version
        );
        let _ = writeln!(out, "- **Platform**: {} / {}", self.os, self.arch);
        let _ = writeln!(out, "- **Thread**: {}", self.thread_name);
        let _ = writeln!(out, "- **Location**: `{}`", self.location);
        let _ = writeln!(
            out,
            "- **Timestamp (Unix UTC)**: {}",
            self.timestamp_unix_secs
        );
        if let Some(backend) = self.runtime.gpu_backend.as_deref() {
            let _ = writeln!(out, "- **GPU Backend**: {backend}");
        }
        if let Some(adapter) = self.runtime.gpu_adapter.as_deref() {
            let _ = writeln!(out, "- **GPU Adapter**: {adapter}");
        }
        if let Some(extra) = self.runtime.extra.as_deref() {
            let _ = writeln!(out, "- **Runtime Tag**: {extra}");
        }
        if let Some(url) = self.issue_url.as_deref() {
            let _ = writeln!(out, "- **Report Issue**: {url}");
        }

        let _ = writeln!(out);
        let _ = writeln!(out, "## Panic Message");
        let _ = writeln!(out);
        let _ = writeln!(out, "```text");
        let _ = writeln!(out, "{}", self.message);
        let _ = writeln!(out, "```");

        if !self.breadcrumbs.is_empty() {
            let _ = writeln!(out);
            let _ = writeln!(out, "## Recent Breadcrumbs ({})", self.breadcrumbs.len());
            let _ = writeln!(out);
            for crumb in &self.breadcrumbs {
                let _ = writeln!(
                    out,
                    "- frame={} phase={} {}",
                    crumb.frame, crumb.phase, crumb.detail
                );
            }
        }

        let _ = writeln!(out);
        let _ = writeln!(out, "## Backtrace");
        let _ = writeln!(out);
        let _ = writeln!(out, "```text");
        let _ = writeln!(out, "{}", self.backtrace.trim_end());
        let _ = writeln!(out, "```");
        out
    }

    /// 生成适合原生崩溃对话框展示的精简摘要文本。
    #[must_use]
    pub fn dialog_summary(&self) -> String {
        let truncated_msg = truncate_chars(&self.message, MAX_DIALOG_MESSAGE_CHARS);
        let mut out = String::with_capacity(512);
        let _ = writeln!(
            out,
            "{} ({}) encountered an unexpected error and needs to close.",
            self.app_name, self.app_version
        );
        let _ = writeln!(out);
        let _ = writeln!(out, "Location: {}", self.location);
        let _ = writeln!(out, "Reason: {truncated_msg}");
        let _ = writeln!(out);
        let _ = write!(
            out,
            "Copy the full diagnostic report (including backtrace and recent UI breadcrumbs) to the clipboard so you can paste it into a bug report?"
        );
        if let Some(url) = self.issue_url.as_deref() {
            let _ = write!(out, "\n\nIssue tracker: {url}");
        }
        out
    }
}

/// 宿主自定义崩溃报告回调类型（用于按需落盘或接入外部遥测）。
pub type CrashReportCallback = Arc<dyn Fn(&PanicReport) + Send + Sync>;

/// Opt-in 崩溃诊断钩子配置。
#[derive(Clone)]
pub struct CrashReportConfig {
    /// 宿主应用名称。
    pub app_name: String,
    /// 宿主应用版本。
    pub app_version: String,
    /// 是否在交互桌面模式下弹出操作系统原生崩溃对话框。
    pub interactive_dialog: bool,
    /// 是否允许在用户确认（或非 Windows 交互环境）时将完整 Markdown 报告写入剪贴板。
    pub copy_to_clipboard: bool,
    /// 可选的问题反馈地址（显示在报告与弹窗摘要中）。
    pub issue_url: Option<String>,
    /// 可选的宿主回调（框架层严禁隐式写盘，由宿主自行决定是否落盘）。
    pub on_report: Option<CrashReportCallback>,
}

impl CrashReportConfig {
    /// 创建默认配置：交互弹窗与剪贴板复制均开启（在 CI / 测试 / 无头环境下仍会自动静默）。
    #[must_use]
    pub fn new(app_name: impl Into<String>, app_version: impl Into<String>) -> Self {
        Self {
            app_name: app_name.into(),
            app_version: app_version.into(),
            interactive_dialog: true,
            copy_to_clipboard: true,
            issue_url: None,
            on_report: None,
        }
    }

    /// 设置是否允许在交互桌面环境下弹出原生崩溃对话框。
    #[must_use]
    pub fn with_interactive_dialog(mut self, enabled: bool) -> Self {
        self.interactive_dialog = enabled;
        self
    }

    /// 设置是否允许将完整诊断报告写入剪贴板。
    #[must_use]
    pub fn with_copy_to_clipboard(mut self, enabled: bool) -> Self {
        self.copy_to_clipboard = enabled;
        self
    }

    /// 设置问题反馈地址。
    #[must_use]
    pub fn with_issue_url(mut self, url: impl Into<String>) -> Self {
        self.issue_url = Some(url.into());
        self
    }

    /// 挂载宿主自定义崩溃报告回调。
    #[must_use]
    pub fn with_on_report(mut self, callback: CrashReportCallback) -> Self {
        self.on_report = Some(callback);
        self
    }
}

static BREADCRUMBS: OnceLock<Mutex<CrashBreadcrumbRing>> = OnceLock::new();
static RUNTIME_META: OnceLock<Mutex<RuntimeMetadata>> = OnceLock::new();
static IN_PANIC_HOOK: AtomicBool = AtomicBool::new(false);

fn breadcrumb_store() -> &'static Mutex<CrashBreadcrumbRing> {
    BREADCRUMBS
        .get_or_init(|| Mutex::new(CrashBreadcrumbRing::with_capacity(MAX_CRASH_BREADCRUMBS)))
}

fn runtime_meta_store() -> &'static Mutex<RuntimeMetadata> {
    RUNTIME_META.get_or_init(|| Mutex::new(RuntimeMetadata::default()))
}

/// 写入一条轻量纯内存崩溃面包屑。
///
/// 若锁已被先前的 panic 污染，会安全恢复内部缓冲区继续记录，绝不触发二次 panic。
pub fn record_breadcrumb(frame: u64, phase: &'static str, detail: impl Into<String>) {
    let mut ring = breadcrumb_store()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    ring.push(CrashBreadcrumb {
        frame,
        phase,
        detail: detail.into(),
    });
}

/// 读取当前纯内存崩溃面包屑快照。
#[must_use]
pub fn recent_breadcrumbs() -> Vec<CrashBreadcrumb> {
    let ring = breadcrumb_store()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    ring.snapshot()
}

/// 清空全局纯内存崩溃面包屑（主要用于测试隔离）。
pub fn clear_breadcrumbs() {
    let mut ring = breadcrumb_store()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    ring.clear();
}

/// 更新运行期环境与 GPU 元数据摘要。
pub fn set_runtime_metadata(metadata: RuntimeMetadata) {
    let mut guard = runtime_meta_store()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *guard = metadata;
}

/// 读取当前运行期元数据摘要。
#[must_use]
pub fn runtime_metadata() -> RuntimeMetadata {
    runtime_meta_store()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// 检测当前进程是否处于 CI、测试或显式无头环境中。
#[must_use]
pub fn is_headless_or_ci_env() -> bool {
    if cfg!(test) {
        return true;
    }
    env_flag_set("CI") || env_flag_set("UNBOUND_HEADLESS") || env_flag_set("NEXTEST")
}

/// 判断是否应展示原生崩溃对话框（纯逻辑函数，便于单测覆盖）。
#[must_use]
pub const fn should_show_dialog(interactive_dialog: bool, headless_or_ci: bool) -> bool {
    interactive_dialog && !headless_or_ci
}

fn env_flag_set(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|val| !val.is_empty() && val != "0" && val != "false")
}

/// 安装 Opt-in 结构化崩溃诊断 panic hook（ADR-0068）。
///
/// 仅在宿主应用显式调用时生效；默认状态下框架不会修改进程全局 panic hook。
pub fn install_panic_hook(config: CrashReportConfig) {
    let config = Arc::new(config);
    std::panic::set_hook(Box::new(move |info| {
        handle_panic_with_guard(info, &config);
    }));
}

struct ReentrancyReset<'a>(&'a AtomicBool);

impl Drop for ReentrancyReset<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn handle_panic_with_guard(info: &PanicHookInfo<'_>, config: &CrashReportConfig) {
    if IN_PANIC_HOOK
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        eprintln!("nested panic detected inside crash reporter; aborting secondary handling");
        return;
    }
    let _reset = ReentrancyReset(&IN_PANIC_HOOK);

    let report = build_report(info, config);
    let markdown = report.to_markdown();
    eprintln!("{markdown}");

    if let Some(callback) = config.on_report.as_ref() {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            callback(&report);
        }));
    }

    let headless_or_ci = is_headless_or_ci_env();
    if should_show_dialog(config.interactive_dialog, headless_or_ci) {
        let title = format!("{} - Unexpected Error", config.app_name);
        let summary = report.dialog_summary();
        let accepted = show_native_crash_dialog(&title, &summary);
        if accepted && config.copy_to_clipboard {
            let mut clipboard = SystemClipboard::default();
            let _ = clipboard.write_text(&markdown);
        }
    } else if !headless_or_ci && config.copy_to_clipboard {
        let mut clipboard = SystemClipboard::default();
        let _ = clipboard.write_text(&markdown);
    }
}

fn build_report(info: &PanicHookInfo<'_>, config: &CrashReportConfig) -> PanicReport {
    let message = extract_panic_message(info);
    let location = info.location().map_or_else(
        || "unknown location".to_string(),
        |loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()),
    );
    let thread_name = std::thread::current()
        .name()
        .unwrap_or("unnamed")
        .to_string();
    let timestamp_unix_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |dur| dur.as_secs());
    let backtrace = Backtrace::force_capture().to_string();

    PanicReport {
        app_name: config.app_name.clone(),
        app_version: config.app_version.clone(),
        framework_version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        thread_name,
        location,
        message,
        timestamp_unix_secs,
        runtime: runtime_metadata(),
        breadcrumbs: recent_breadcrumbs(),
        backtrace,
        issue_url: config.issue_url.clone(),
    }
}

fn extract_panic_message(info: &PanicHookInfo<'_>) -> String {
    if let Some(s) = info.payload().downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = info.payload().downcast_ref::<String>() {
        s.clone()
    } else {
        "non-string panic payload".to_string()
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut iter = text.chars();
    let prefix: String = iter.by_ref().take(max_chars).collect();
    if iter.next().is_some() {
        format!("{prefix}...")
    } else {
        prefix
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breadcrumb_ring_caps_at_capacity_and_evicts_oldest() {
        let mut ring = CrashBreadcrumbRing::with_capacity(3);
        for frame in 1..=5 {
            ring.push(CrashBreadcrumb {
                frame,
                phase: "view",
                detail: format!("step={frame}"),
            });
        }
        let snap = ring.snapshot();
        assert_eq!(snap.len(), 3);
        assert_eq!(snap[0].frame, 3);
        assert_eq!(snap[1].frame, 4);
        assert_eq!(snap[2].frame, 5);
    }

    #[test]
    fn panic_report_markdown_contains_all_structured_sections() {
        let report = PanicReport {
            app_name: "unbound-showcase".to_string(),
            app_version: "0.1.0".to_string(),
            framework_version: "0.1.0".to_string(),
            os: "windows".to_string(),
            arch: "x86_64".to_string(),
            thread_name: "main".to_string(),
            location: "apps/showcase/src/layout_tree.rs:970:24".to_string(),
            message: "invalid NodeId".to_string(),
            timestamp_unix_secs: 1_700_000_000,
            runtime: RuntimeMetadata {
                gpu_backend: Some("Vulkan".to_string()),
                gpu_adapter: Some("Test GPU".to_string()),
                extra: Some("mode=gallery".to_string()),
            },
            breadcrumbs: vec![CrashBreadcrumb {
                frame: 42,
                phase: "layout",
                detail: "nodes=128".to_string(),
            }],
            backtrace: "0: test_frame\n1: main".to_string(),
            issue_url: Some("https://github.com/pengjiaxusz/unbound-ui/issues/new".to_string()),
        };

        let md = report.to_markdown();
        assert!(md.contains("# Crash Diagnostic Report"));
        assert!(md.contains("unbound-showcase (0.1.0)"));
        assert!(md.contains("`apps/showcase/src/layout_tree.rs:970:24`"));
        assert!(md.contains("GPU Backend**: Vulkan"));
        assert!(md.contains("GPU Adapter**: Test GPU"));
        assert!(md.contains("frame=42 phase=layout nodes=128"));
        assert!(md.contains("## Backtrace"));
        assert!(md.contains("0: test_frame"));
        assert!(md.contains("https://github.com/pengjiaxusz/unbound-ui/issues/new"));
    }

    #[test]
    fn dialog_summary_truncates_overlong_messages() {
        let long_msg = "x".repeat(MAX_DIALOG_MESSAGE_CHARS + 50);
        let report = PanicReport {
            app_name: "demo".to_string(),
            app_version: "1.0.0".to_string(),
            framework_version: "0.1.0".to_string(),
            os: "windows".to_string(),
            arch: "x86_64".to_string(),
            thread_name: "main".to_string(),
            location: "src/main.rs:10:5".to_string(),
            message: long_msg,
            timestamp_unix_secs: 0,
            runtime: RuntimeMetadata::default(),
            breadcrumbs: Vec::new(),
            backtrace: String::new(),
            issue_url: None,
        };
        let summary = report.dialog_summary();
        assert!(summary.contains("src/main.rs:10:5"));
        assert!(summary.contains("..."));
    }

    #[test]
    fn dialog_guard_disables_native_popup_when_headless_or_disabled() {
        assert!(should_show_dialog(true, false));
        assert!(!should_show_dialog(false, false));
        assert!(!should_show_dialog(true, true));
        assert!(!should_show_dialog(false, true));
    }

    #[test]
    fn reentrancy_guard_blocks_nested_entry_and_restores_on_drop() {
        let flag = AtomicBool::new(false);
        assert!(flag
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok());
        {
            let _guard = ReentrancyReset(&flag);
            assert!(flag
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err());
        }
        assert!(!flag.load(Ordering::SeqCst));
    }
}
