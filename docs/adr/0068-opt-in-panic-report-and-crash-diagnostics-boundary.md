# ADR-0068：Opt-in 崩溃诊断报告与框架边界

- **Status**: accepted

## 背景与决策

当基于 `unbound-ui` 的桌面应用在运行期触发 Rust panic（如失效 `SlotMap` 句柄、布局/状态机不变量违背）时，Windows 无控制台窗口模式下进程会直接闪退，开发者往往拿不到堆栈与现场信息。我们决定在框架层采用 **L1 分层崩溃诊断架构**，并明确划定以下不可随意突破的边界：

1. **内核诊断常驻增强（零越界）**：在 `unbound-world` 等关键不变量入口（如 `UiWorld::node` / `UiWorld::node_mut`）补齐 `#[track_caller]` 与可读节点上下文（`NodeId`、当前树规模），不把不变量违背静默吞成空值，确保 fail-fast 时第一时间指向真实调用点。
2. **Opt-in 结构化 Panic 报告工具箱（默认关闭、零隐式磁盘 I/O）**：在 `unbound-app::crash` 提供显式安装入口 `install_panic_hook(CrashReportConfig)`，默认不劫持进程全局 panic hook，由 `showcase` 或宿主应用在 `main()` 自行开启。触发 panic 时：
   - 强制采集 `Backtrace::force_capture()`、panic payload 与源码位置、线程名、UTC 时间戳、宿主/框架版本、运行环境与 GPU 摘要，以及固定容量（32 条）的纯内存 **崩溃面包屑（Crash Breadcrumb）** 环形缓冲（仅记录帧号、阶段、视口尺寸与静态语义标签，严禁采集用户输入文本、剪贴板原文、文件路径或环境变量）；
   - 始终向 `stderr` 输出完整 Markdown 诊断报告，并通过全局原子重入守卫防止二次 panic 死循环；
   - 仅在交互桌面模式下（自动跳过 `CI`、`cfg(test)` 与显式无头/smoke 模式）调用 `unbound-platform::show_native_crash_dialog` 弹出 **原生崩溃对话框（Native Crash Dialog）**（Windows 上使用 Win32 `MessageBoxW`，绝不依赖已可能损坏的自家 Vulkan/UI 渲染管线），用户确认后将完整 Markdown 报告写入系统剪贴板供直接粘贴至 Issue；
   - 严格遵守 ADR-0062 **框架层严禁隐式磁盘 I/O** 红线：框架不私自落盘崩溃文件，而是通过 `CrashReportConfig::on_report` 回调把 `&PanicReport` 交给宿主应用自行决定是否写盘或上报外部服务。
3. **Minidump 划归宿主应用层**：捕获非 Rust panic 原生崩溃（Vulkan 驱动段错误、Win32 FFI 访问违规、栈溢出等）的 `.dmp` 转储强依赖 PDB 符号归档、内存隐私脱敏与独立监控进程（out-of-process crash reporter），不属于 UI 框架内核职责，明确留给宿主应用在分发阶段按需接入。

## Considered Options

- **L0（仅增强 panic 消息，不提供统一报告工具箱）**：无法解决 Windows 桌面用户双击运行时看不到 `stderr` 导致崩溃无据可查的问题，且每个宿主应用都要重复手写 panic hook、backtrace 格式化与原生弹窗。
- **在自绘 UI 窗口中渲染崩溃页**：触发 panic 时渲染器、Vulkan 交换链或 `UiWorld` 本身可能已处于损坏状态，试图继续驱动自家 UI 管线极易引发二次崩溃或死锁；OS 原生对话框是业界最可靠的隔离呈现方式。
- **L2（框架内置 `crash-handler` + `minidumper` 自动生成 `.dmp`）**：会引入隐式磁盘写入、用户内存隐私泄漏风险与重型符号基础设施绑定，逾越 UI 框架边界。

## Consequences

- `apps/showcase` 及接入 `install_panic_hook` 的宿主应用在发生 Rust panic 时，桌面用户只需点击一次确认即可复制包含调用栈、环境与最近帧面包屑的完整 Markdown 报告，大幅缩短缺陷复现与定位周期。
- 框架保持零新增第三方依赖、零隐式写盘、零 CI/测试弹窗阻塞；若未来宿主应用需要原生驱动级崩溃转储，可在自身进程入口叠加独立的 out-of-process minidump 方案而与本机制互不冲突。
