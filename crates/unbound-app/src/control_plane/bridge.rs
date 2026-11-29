//! UI 线程侧控制面请求桥与语义动作 / 命令 / 帧稳定化执行器。
//!
//! 严守三条不可让步的约定：
//! 1. **禁止外部坐标契约**：动作仅接受节点 ID，内部从 `Semantics` 节点矩形计算中心点；
//! 2. **禁止 OS 级输入注入**：仅向 `AppRuntime` 注入合成指针/键盘/文本事件；
//! 3. **禁止第二套语义**：树快照与节点查询直接消费 `unbound_a11y::Semantics`。

use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use rustc_hash::FxHashSet;
use unbound_a11y::{A11yNode, Semantics};
use unbound_input::{CommandId, TriggerPhase};
use unbound_math::Vec2;

use crate::{AppEvent, AppKey, AppRuntime, Application, DirtyFlags, Modifiers};

use super::protocol::{
    encode_base64, ActionOutcome, CommandInfo, NodeQuerySpec, NodeSnapshot, ReproStep,
    ScreenshotResult, SemanticActionSpec, TreeSnapshot, WaitConditionSpec,
};

/// 默认单次请求等待 UI 线程回执的超时时间。
pub const DEFAULT_BRIDGE_TIMEOUT: Duration = Duration::from_secs(10);

/// 帧稳定化最大推进帧数，避免连续动画导致无限等待。
const MAX_SETTLE_FRAMES: u32 = 8;

/// 发送至特定窗口 UI 线程的内部控制面请求。
pub(crate) enum BridgeCommand {
    /// 读取稳定化后的语义树。
    QueryTree,
    /// 按查询条件查找节点。
    FindNodes { query: NodeQuerySpec },
    /// 执行语义动作并按需等待帧稳定。
    PerformAction {
        action: SemanticActionSpec,
        settle: bool,
        include_tree: bool,
    },
    /// 等待条件满足。
    WaitCondition {
        condition: WaitConditionSpec,
        timeout_ms: u64,
    },
    /// 列举 `CommandRegistry` 命令。
    ListCommands,
    /// 执行 `CommandRegistry` 命令。
    RunCommand { id: String, settle: bool },
    /// 调用宿主自定义 `app.*` 扩展处理器。
    CallExtension {
        method: String,
        params: serde_json::Value,
        settle: bool,
    },
    /// 帧稳定后截取当前窗口画面。
    Screenshot,
}

/// 内部控制面回执。
pub(crate) enum BridgeResponse {
    Tree(TreeSnapshot),
    Nodes(Vec<NodeSnapshot>),
    Action(ActionOutcome),
    Waited {
        elapsed_ms: u64,
    },
    Commands(Vec<CommandInfo>),
    CommandRan {
        settled_frames: u32,
    },
    Extension {
        result: serde_json::Value,
        settled_frames: u32,
    },
    Screenshot(ScreenshotResult),
    Error(String),
}

pub(crate) struct PendingBridgeItem {
    pub(crate) command: BridgeCommand,
    pub(crate) reply: Sender<BridgeResponse>,
}

/// 控制面跨线程发送端（可安全跨线程克隆并由网关持有）。
#[derive(Clone)]
pub struct ControlBridge {
    tx: Sender<PendingBridgeItem>,
}

impl ControlBridge {
    /// 创建一对跨线程发送端与 UI 线程接收端。
    #[must_use]
    pub fn new() -> (Self, ControlBridgeHandle) {
        let (tx, rx) = channel();
        (Self { tx }, ControlBridgeHandle { rx })
    }

    pub(crate) fn send_and_wait(
        &self,
        command: BridgeCommand,
        timeout: Duration,
    ) -> Result<BridgeResponse, String> {
        let (reply, wait) = channel();
        if self.tx.send(PendingBridgeItem { command, reply }).is_err() {
            return Err("target window UI thread is no longer running".to_owned());
        }
        wait.recv_timeout(timeout)
            .map_err(|_| format!("control plane request timed out after {timeout:?}"))
    }
}

/// UI 线程侧控制面接收句柄。
pub struct ControlBridgeHandle {
    rx: Receiver<PendingBridgeItem>,
}

/// 宿主自定义 `app.*` 扩展处理器回调。
pub type ExtensionCallback<A> = Box<
    dyn FnMut(&mut AppRuntime<A>, &str, serde_json::Value) -> Result<serde_json::Value, String>
        + Send,
>;

/// 窗口帧回读截图回调：返回 `(width, height, rgba8_bytes)`。
pub type ScreenshotCallback<A> =
    Box<dyn FnMut(&mut AppRuntime<A>) -> Result<(u32, u32, Vec<u8>), String>>;

impl ControlBridgeHandle {
    /// 在 UI 线程每帧排空控制面请求并自动完成 `settle` 帧稳定同步。
    pub fn drain<A: Application>(
        &self,
        runtime: &mut AppRuntime<A>,
        window_id: u64,
        mut extension: Option<&mut ExtensionCallback<A>>,
        mut screenshot: Option<&mut ScreenshotCallback<A>>,
        mut repro_sink: Option<&mut Vec<ReproStep>>,
    ) {
        while let Ok(item) = self.rx.try_recv() {
            let response = execute_bridge_command(
                runtime,
                window_id,
                item.command,
                extension.as_deref_mut(),
                screenshot.as_deref_mut(),
                repro_sink.as_deref_mut(),
            );
            let _ = item.reply.send(response);
        }
    }
}

fn execute_bridge_command<A: Application>(
    runtime: &mut AppRuntime<A>,
    window_id: u64,
    command: BridgeCommand,
    extension: Option<&mut ExtensionCallback<A>>,
    screenshot: Option<&mut ScreenshotCallback<A>>,
    repro_sink: Option<&mut Vec<ReproStep>>,
) -> BridgeResponse {
    match command {
        BridgeCommand::QueryTree => {
            settle_runtime(runtime, false);
            BridgeResponse::Tree(snapshot_tree(runtime.semantics()))
        }
        BridgeCommand::FindNodes { query } => {
            settle_runtime(runtime, false);
            let tree = snapshot_tree(runtime.semantics());
            let matched = filter_nodes(&tree, &query);
            BridgeResponse::Nodes(matched)
        }
        BridgeCommand::PerformAction {
            action,
            settle,
            include_tree,
        } => {
            if let Some(sink) = repro_sink {
                let idx = sink.len();
                sink.push(ReproStep {
                    index: idx,
                    kind: format!("action:{}", action.name()),
                    payload: serde_json::to_value(&action).unwrap_or(serde_json::Value::Null),
                    window_id,
                });
            }
            if let Err(err) = perform_semantic_action(runtime, &action) {
                return BridgeResponse::Error(err);
            }
            let settled_frames = if settle {
                settle_runtime(runtime, true)
            } else {
                0
            };
            let tree = include_tree.then(|| snapshot_tree(runtime.semantics()));
            BridgeResponse::Action(ActionOutcome {
                ok: true,
                settled_frames,
                tree,
            })
        }
        BridgeCommand::WaitCondition {
            condition,
            timeout_ms,
        } => {
            let start = Instant::now();
            let timeout = Duration::from_millis(timeout_ms.max(50));
            loop {
                let settled = settle_runtime(runtime, false);
                if check_wait_condition(runtime.semantics(), &condition, settled) {
                    return BridgeResponse::Waited {
                        elapsed_ms: start.elapsed().as_millis() as u64,
                    };
                }
                if start.elapsed() >= timeout {
                    return BridgeResponse::Error(format!(
                        "wait condition timed out after {timeout_ms}ms"
                    ));
                }
                std::thread::sleep(Duration::from_millis(16));
                let _ = runtime.tick(1.0 / 60.0);
                let _ = runtime.frame(0.0);
            }
        }
        BridgeCommand::ListCommands => {
            let mut list = Vec::new();
            for binding in runtime.effective_bindings() {
                list.push(CommandInfo {
                    id: binding.command_id.0,
                    title: binding.title,
                    group: binding.group,
                    shortcut: binding.sequence.map(|s| s.display_label()),
                    context: binding.context,
                    source: match binding.source {
                        unbound_input::CommandSource::Builtin => "builtin".to_owned(),
                        unbound_input::CommandSource::Host => "host".to_owned(),
                    },
                });
            }
            BridgeResponse::Commands(list)
        }
        BridgeCommand::RunCommand { id, settle } => {
            let cmd_id = CommandId::new(id.as_str());
            let Some(meta) = runtime.command_registry().get(&cmd_id).cloned() else {
                return BridgeResponse::Error(format!("unknown command `{id}`"));
            };
            if let Some(sink) = repro_sink {
                let idx = sink.len();
                sink.push(ReproStep {
                    index: idx,
                    kind: "command".to_owned(),
                    payload: serde_json::json!({ "id": id }),
                    window_id,
                });
            }
            let target = runtime
                .shortcut_context_stack
                .resolve_target_for_context(meta.context.as_deref());
            let _ = runtime.dispatch(AppEvent::Command {
                id: cmd_id,
                target,
                phase: TriggerPhase::Press,
            });
            let settled_frames = if settle {
                settle_runtime(runtime, true)
            } else {
                0
            };
            BridgeResponse::CommandRan { settled_frames }
        }
        BridgeCommand::CallExtension {
            method,
            params,
            settle,
        } => {
            if !method.starts_with("app.") {
                return BridgeResponse::Error(format!(
                    "extension method `{method}` must start with `app.`"
                ));
            }
            let Some(handler) = extension else {
                return BridgeResponse::Error(format!(
                    "no app.* extension handler registered for `{method}`"
                ));
            };
            if let Some(sink) = repro_sink {
                let idx = sink.len();
                sink.push(ReproStep {
                    index: idx,
                    kind: "ext".to_owned(),
                    payload: serde_json::json!({ "method": method, "params": params }),
                    window_id,
                });
            }
            match handler(runtime, &method, params) {
                Ok(result) => {
                    let settled_frames = if settle {
                        settle_runtime(runtime, true)
                    } else {
                        0
                    };
                    BridgeResponse::Extension {
                        result,
                        settled_frames,
                    }
                }
                Err(err) => BridgeResponse::Error(err),
            }
        }
        BridgeCommand::Screenshot => {
            settle_runtime(runtime, false);
            let Some(capture) = screenshot else {
                return BridgeResponse::Error(
                    "screenshot readback is not available on this window".to_owned(),
                );
            };
            match capture(runtime) {
                Ok((width, height, rgba)) => match encode_rgba_png(width, height, &rgba) {
                    Ok(png_bytes) => BridgeResponse::Screenshot(ScreenshotResult {
                        window_id,
                        width,
                        height,
                        format: "png".to_owned(),
                        base64: encode_base64(&png_bytes),
                    }),
                    Err(err) => BridgeResponse::Error(err),
                },
                Err(err) => BridgeResponse::Error(err),
            }
        }
    }
}

/// 帧稳定化同步（`settle`）：推进运行时 `tick` 与 `frame` 直至语义与布局稳定。
pub fn settle_runtime<A: Application>(
    runtime: &mut AppRuntime<A>,
    force_at_least_one: bool,
) -> u32 {
    let mut frames = 0u32;
    let dt = 1.0 / 60.0;
    if force_at_least_one {
        let _ = runtime.tick(dt);
        let report = runtime.frame(0.0);
        frames += 1;
        if report.dirty == DirtyFlags::NONE && runtime.semantics().pending() == 0 {
            return frames;
        }
    }
    while frames < MAX_SETTLE_FRAMES {
        let dirty = runtime.tick(dt);
        let report = runtime.frame(0.0);
        frames += 1;
        if dirty == DirtyFlags::NONE
            && report.dirty == DirtyFlags::NONE
            && runtime.semantics().pending() == 0
        {
            break;
        }
    }
    frames
}

/// 将 `RGBA8` 像素缓冲编码为 PNG 字节流。
pub fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("cannot encode empty screenshot".to_owned());
    }
    let expected = (width as usize) * (height as usize) * 4;
    if rgba.len() != expected {
        return Err(format!(
            "screenshot buffer length mismatch: expected {expected}, got {}",
            rgba.len()
        ));
    }
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("png header error: {e}"))?;
        writer
            .write_image_data(rgba)
            .map_err(|e| format!("png write error: {e}"))?;
    }
    Ok(out)
}

/// 从 `unbound_a11y::Semantics` 生成只读语义树快照（深度优先前序 + 环检测）。
#[must_use]
pub fn snapshot_tree(semantics: &Semantics) -> TreeSnapshot {
    let root = semantics.root();
    let mut visited = FxHashSet::default();
    let mut order = Vec::new();
    collect_preorder(semantics, root, &mut visited, &mut order);

    let nodes = order
        .into_iter()
        .filter_map(|id| {
            let node = semantics.get(id)?;
            Some(node_to_snapshot(semantics, id, node))
        })
        .collect();

    TreeSnapshot {
        root,
        focus: semantics.focus(),
        nodes,
    }
}

fn collect_preorder(
    semantics: &Semantics,
    id: u64,
    visited: &mut FxHashSet<u64>,
    out: &mut Vec<u64>,
) {
    if !visited.insert(id) {
        return;
    }
    out.push(id);
    for &child in semantics.children_of(id) {
        collect_preorder(semantics, child, visited, out);
    }
}

fn node_to_snapshot(semantics: &Semantics, id: u64, node: &A11yNode) -> NodeSnapshot {
    NodeSnapshot {
        id,
        role: format!("{:?}", node.role),
        label: node.label.clone(),
        description: node.description.clone(),
        value: node.value.clone(),
        bounds: [
            node.bounds.origin.x,
            node.bounds.origin.y,
            node.bounds.origin.x + node.bounds.size.x,
            node.bounds.origin.y + node.bounds.size.y,
        ],
        disabled: node.disabled,
        selected: node.selected,
        expanded: node.expanded,
        focusable: node.focusable,
        level: node.level,
        actions: node.actions.iter().map(|a| a.name().to_owned()).collect(),
        path: semantics.path(id),
        children: semantics.children_of(id).to_vec(),
    }
}

/// 按 `NodeQuerySpec` 过滤语义树节点。
#[must_use]
pub fn filter_nodes(tree: &TreeSnapshot, query: &NodeQuerySpec) -> Vec<NodeSnapshot> {
    let allowed_set: Option<FxHashSet<u64>> = query.within.map(|ancestor| {
        let mut set = FxHashSet::default();
        collect_snapshot_descendants(tree, ancestor, &mut set);
        set
    });

    tree.nodes
        .iter()
        .filter(|node| {
            if let Some(ref set) = allowed_set {
                if !set.contains(&node.id) {
                    return false;
                }
            }
            if query.focused_only && node.id != tree.focus {
                return false;
            }
            if let Some(ref role) = query.role {
                if !node.role.eq_ignore_ascii_case(role) {
                    return false;
                }
            }
            if let Some(ref name) = query.name {
                if node.label != *name {
                    return false;
                }
            }
            if let Some(ref substr) = query.name_contains {
                if !node
                    .label
                    .to_ascii_lowercase()
                    .contains(&substr.to_ascii_lowercase())
                {
                    return false;
                }
            }
            if let Some(ref val) = query.value {
                if node.value != *val {
                    return false;
                }
            }
            true
        })
        .cloned()
        .collect()
}

fn collect_snapshot_descendants(tree: &TreeSnapshot, id: u64, set: &mut FxHashSet<u64>) {
    if !set.insert(id) {
        return;
    }
    if let Some(node) = tree.nodes.iter().find(|n| n.id == id) {
        for &child in &node.children {
            collect_snapshot_descendants(tree, child, set);
        }
    }
}

fn check_wait_condition(
    semantics: &Semantics,
    condition: &WaitConditionSpec,
    settled_frames: u32,
) -> bool {
    match condition {
        WaitConditionSpec::NodeExists { query } => {
            let tree = snapshot_tree(semantics);
            !filter_nodes(&tree, query).is_empty()
        }
        WaitConditionSpec::NodeAbsent { query } => {
            let tree = snapshot_tree(semantics);
            filter_nodes(&tree, query).is_empty()
        }
        WaitConditionSpec::NodeHasValue { node, value } => {
            semantics.get(*node).is_some_and(|n| n.value == *value)
        }
        WaitConditionSpec::NodeFocused { node } => semantics.focus() == *node,
        WaitConditionSpec::Settled => settled_frames <= 1,
    }
}

/// 在 `AppRuntime` 上执行语义动作（由节点矩形算出内部中心点并注入合成事件）。
fn perform_semantic_action<A: Application>(
    runtime: &mut AppRuntime<A>,
    action: &SemanticActionSpec,
) -> Result<(), String> {
    match action {
        SemanticActionSpec::Click { node } => {
            let center = require_enabled_center(runtime.semantics(), *node)?;
            click_point(runtime, center);
            Ok(())
        }
        SemanticActionSpec::Focus { node } => {
            let n = runtime
                .semantics()
                .get(*node)
                .ok_or_else(|| format!("node {node} not found in semantic tree"))?;
            if n.disabled {
                return Err(format!("node {node} is disabled"));
            }
            runtime.focus_node(Some(*node));
            Ok(())
        }
        SemanticActionSpec::Toggle { node } => {
            let center = require_enabled_center(runtime.semantics(), *node)?;
            click_point(runtime, center);
            Ok(())
        }
        SemanticActionSpec::SetText { node, text } => {
            let center = require_enabled_center(runtime.semantics(), *node)?;
            click_point(runtime, center);
            runtime.focus_node(Some(*node));
            let select_all = Modifiers {
                ctrl: true,
                ..Modifiers::default()
            };
            let _ = runtime.key(AppKey::Character('a'), true, select_all);
            let _ = runtime.key(AppKey::Character('a'), false, select_all);
            let _ = runtime.key(AppKey::Backspace, true, Modifiers::default());
            let _ = runtime.key(AppKey::Backspace, false, Modifiers::default());
            if !text.is_empty() {
                let _ = runtime.text(text.clone());
            }
            Ok(())
        }
        SemanticActionSpec::SelectOption { node, option } => {
            let tree = snapshot_tree(runtime.semantics());
            if let Some(opt_node) = tree
                .nodes
                .iter()
                .find(|n| n.label == *option && !n.disabled)
            {
                let center = Vec2::new(
                    (opt_node.bounds[0] + opt_node.bounds[2]) * 0.5,
                    (opt_node.bounds[1] + opt_node.bounds[3]) * 0.5,
                );
                click_point(runtime, center);
                return Ok(());
            }
            let center = require_enabled_center(runtime.semantics(), *node)?;
            click_point(runtime, center);
            let _ = runtime.tick(1.0 / 60.0);
            let _ = runtime.frame(0.0);
            let tree = snapshot_tree(runtime.semantics());
            let opt_node = tree
                .nodes
                .iter()
                .find(|n| n.label == *option && !n.disabled)
                .ok_or_else(|| format!("option `{option}` not found after opening node {node}"))?;
            let opt_center = Vec2::new(
                (opt_node.bounds[0] + opt_node.bounds[2]) * 0.5,
                (opt_node.bounds[1] + opt_node.bounds[3]) * 0.5,
            );
            click_point(runtime, opt_center);
            Ok(())
        }
        SemanticActionSpec::SetValue { node, value } => {
            let n = runtime
                .semantics()
                .get(*node)
                .ok_or_else(|| format!("node {node} not found in semantic tree"))?
                .clone();
            if n.disabled {
                return Err(format!("node {node} is disabled"));
            }
            let center = n.bounds.center();
            click_point(runtime, center);
            let _ = runtime.text(format!("{value}"));
            Ok(())
        }
        SemanticActionSpec::Expand { node, expanded } => {
            let n = runtime
                .semantics()
                .get(*node)
                .ok_or_else(|| format!("node {node} not found in semantic tree"))?
                .clone();
            if n.disabled {
                return Err(format!("node {node} is disabled"));
            }
            if n.expanded != Some(*expanded) {
                click_point(runtime, n.bounds.center());
            }
            Ok(())
        }
        SemanticActionSpec::ScrollIntoView { node } => {
            let n = runtime
                .semantics()
                .get(*node)
                .ok_or_else(|| format!("node {node} not found in semantic tree"))?;
            if n.disabled {
                return Err(format!("node {node} is disabled"));
            }
            runtime.focus_node(Some(*node));
            Ok(())
        }
        SemanticActionSpec::Scroll { node, dx, dy } => {
            let center = require_enabled_center(runtime.semantics(), *node)?;
            let _ = runtime.pointer_move(center);
            let _ = runtime.wheel(center, Vec2::new(*dx, *dy));
            Ok(())
        }
    }
}

fn require_enabled_center(semantics: &Semantics, node_id: u64) -> Result<Vec2, String> {
    let node = semantics
        .get(node_id)
        .ok_or_else(|| format!("node {node_id} not found in semantic tree"))?;
    if node.disabled {
        return Err(format!("node {node_id} is disabled"));
    }
    if node.bounds.width() <= 0.0 || node.bounds.height() <= 0.0 {
        return Err(format!("node {node_id} has zero-area bounds"));
    }
    Ok(node.bounds.center())
}

fn click_point<A: Application>(runtime: &mut AppRuntime<A>, pos: Vec2) {
    let _ = runtime.pointer_move(pos);
    let _ = runtime.pointer_down(pos, unbound_input::PointerButton::Left);
    let _ = runtime.pointer_up(pos, unbound_input::PointerButton::Left);
}
