# ADR-0047: 框架原生控制面网关与单二进制自托管 `<app> ctl`

Status: accepted

## 背景

`crates/unbound-agent` 已在进程内打通了与 `unbound-a11y` 恒等的语义树快照（`AgentView`）、节点查询（`NodeQuery`）、无障碍语义动作（`SemanticAction`）、条件等待（`WaitCondition`）、像素回读（`OffscreenPixelSource`）、动作录制与最小失败复现（`ActionLog` / `MinimalReproduction`）、命令发现（`discover_command_shortcuts`）以及跨线程纯值队列 `AgentBridge`。

但该能力目前仅停留在“进程内 Rust 测试/内存通道”层，缺少进程外控制宿主与通用命令行入口：每个上层应用若想支持 AI Agent、外部脚本或命令行操控，仍需自行重复实现端口监听、实例发现、JSON 协议、MCP 适配与独立的 `*-ctl` 可执行文件。

## 决策

1. **单二进制自托管控制端（`<app> ctl`）与零样板集成**：
   - `unbound-app` 启动入口原生拦截首个参数 `ctl`（如 `<app> ctl tree`、`cmd run`、`screenshot`、`mcp`）：跳过窗口创建与 GPU 初始化，直接作为轻量 CLI 客户端连接运行中的主实例并输出结果后退出；宿主无需打包分发第二个 `.exe`。
   - 框架工作区可保留可选的开发期多应用调试工具 `unbound-ctl`，但不作为宿主交付前提。

2. **运行时自动托管 `Control Plane Gateway` 与无头双模式**：
   - `unbound-app` 事件循环原生托管 `AgentBridge` 并每帧自动排空（`drain`），业务应用无需手写轮询胶水。
   - 支持连接已运行 GUI 实例（可选 `--launch` 自动拉起），以及 `<app> --headless --ctl` 无窗后台宿主模式，确保 CI、自动化测试与真机联调复用同一套协议。

3. **动态回环网关、MCP 双接入与多窗口实例发现**：
   - 控制面网关监听 `127.0.0.1:<动态空闲端口>`，同时暴露简洁 HTTP/JSON 接口与原生 `/mcp`（Model Context Protocol）端点；`<app> ctl mcp` 则提供零配置 stdio ↔ 本地实例 MCP 桥接。
   - 进程在用户私有运行时目录写入**实例发现清单**（含 PID、应用名、窗口列表、监听地址与本地令牌），支持多开进程与多窗口（主窗 / 焦点窗 / `--pid` / `--window`）无冲突寻址。
   - **陈旧清单双层自愈与连接重试**：`list_active_manifests` 同时执行平台级进程存活探测（Linux `/proc`、macOS `kill -0`、Windows `OpenProcess` + `GetExitCodeProcess == STILL_ACTIVE`）与回环端口轻量探活（`ConnectionRefused` 立即自愈剔除，免疫强杀残留与 PID 复用）；`ctl` 连接阶段若遇到 `ConnectionRefused` 且未显式指定 `--addr`，自动清理失效清单并重试筛选剩余活跃实例；同运行目录下同应用同 PID 仅允许唯一活跃网关实例；Windows CLI 入口自动尝试 `AttachConsole(ATTACH_PARENT_PROCESS)` 确保 GUI 子系统下终端输出可见。

4. **能力边界与帧稳定同步（`settle`）**：
   - 框架通用能力 100% 开箱即用：语义树查询与定位（严守禁止外部坐标契约、禁止 OS 级鼠键注入红线）、语义动作、等待条件、帧回读截图、最小复现导出，以及直接列出/触发 `CommandRegistry` 已注册命令；宿主可通过 `CommandRegistry` 或自定义 `app.*` 扩展处理器挂载业务指令。
   - 协议内置帧稳定同步（`settle`）：执行动作或命令后默认等待当前帧归约与布局/重绘稳定后再返回回执。

5. **零攻击面默认安全策略**：
   - Release 构建默认**不开启**外部监听端口，需通过应用配置、启动参数 `--ctl`、环境变量 `UNBOUND_CTL=1` 或 Debug/测试模式显式启用；开启后强制仅绑定 `127.0.0.1`、校验 `Host` 头防 DNS Rebinding，并默认启用仅当前用户可读的随机 Bearer Token（开发调试可显式关闭鉴权）。

## 权衡与备选方案

- **强制分发独立的 `unbound-ctl.exe`**：增加打包体积、版本同步与用户分发心智负担，因此选择单二进制内嵌 `<app> ctl` 为第一等入口。
- **使用固定端口与私有二进制协议**：多应用或多实例并行时极易端口冲突，且 AI Agent 与脚本难以零胶水接入，故采用动态空闲回环端口 + 发现清单 + HTTP/JSON + MCP。
- **命名 `<app> agent` 而非 `<app> ctl`**：`agent` 易被误解为程序内嵌聊天智能体，而 `ctl` 清晰表达“供人、脚本与外部 AI Agent 共用的统一控制面”。

## 影响

- 所有基于 `unbound-ui` 构建的桌面应用将原生获得 `<app> ctl` 与 AI Agent / MCP 控制能力。
- `GLOSSARY.md` 已同步新增对应术语定义。
- **增量演进（见 ADR-0052）**：寻址契约修订为“语义锚点优先 + 窗外相对坐标（全链路仍走进程内真实事件路由、严禁 OS 全局键鼠注入）”，并扩展有状态手势会话、拖拽诊断快照、虚拟桌面合成截屏、`--headless --ctl --offscreen` 与仅测试模式开放的平台拖拽/时钟注入端点。
