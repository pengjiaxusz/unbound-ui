//! 回放与最小复现。
//!
//! 录下来的动作序列若不能执行，它只是一份日志；能执行，它才是一份
//! **可复现**的程序。最小复现剪枝则把这串程序削到「刚刚好会坏」的长度——
//! 二十步的序列缩到五步，贴进 issue 时对方一眼就能看懂。

use std::fmt::Write as _;

use crate::action::SemanticAction;
use crate::gesture::{
    GesturePointerButton, SemanticAnchor, SemanticAnchorTarget, StagedGestureAction,
};
use crate::log::{ActionLog, RecordedEvent, RecordedStep};

/// 最小失败复现。
#[derive(Clone, Debug, PartialEq)]
pub struct MinimalReproduction {
    /// 最小失败子序列。
    pub steps: Vec<RecordedStep>,
    /// 可读的复现脚本。
    pub script: String,
}

impl MinimalReproduction {
    /// 步骤数量。
    #[must_use]
    pub fn len(&self) -> usize {
        self.steps.len()
    }

    /// 是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}

/// 通用 delta debugging（ddmin）引擎：在保持 `accept` 成立的前提下把序列缩减至 1-最小解。
fn ddmin_vec<T: Clone, F>(mut test: Vec<T>, mut accept: F) -> Vec<T>
where
    F: FnMut(&[T]) -> bool,
{
    let mut granularity = 2usize;
    while test.len() >= 2 {
        let chunk_size = test.len().div_ceil(granularity);
        let chunks: Vec<Vec<T>> = test.chunks(chunk_size).map(<[T]>::to_vec).collect();

        // 1) 某一份自己就能复现。
        let mut reduced = false;
        for chunk in &chunks {
            if accept(chunk) {
                test = chunk.clone();
                granularity = 2;
                reduced = true;
                break;
            }
        }
        if reduced {
            continue;
        }

        // 2) 某一份的补集能复现。
        for index in 0..chunks.len() {
            let complement: Vec<T> = chunks
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != index)
                .flat_map(|(_, chunk)| chunk.iter().cloned())
                .collect();
            if !complement.is_empty() && accept(&complement) {
                test = complement;
                granularity = granularity.saturating_sub(1).max(2);
                reduced = true;
                break;
            }
        }
        if reduced {
            continue;
        }

        // 3) 相邻两份的并集能复现。
        if granularity < test.len() && chunks.len() >= 2 {
            for index in 0..chunks.len() - 1 {
                let union: Vec<T> = chunks[index]
                    .iter()
                    .chain(chunks[index + 1].iter())
                    .cloned()
                    .collect();
                // 并集不得与原序列等长：等长意味着白跑一圈。
                if union.len() < test.len() && accept(&union) {
                    test = union;
                    granularity = granularity.saturating_sub(1).max(2);
                    reduced = true;
                    break;
                }
            }
            if reduced {
                continue;
            }
        }

        // 4) 加大粒度：拆得更细，找不到更短的解就说明当前已经够短。
        if granularity >= test.len() {
            break;
        }
        granularity = (granularity * 2).min(test.len());
    }

    test
}

/// 从动作序列里剪出最小失败子序列。
///
/// 判定交给调用方：`still_fails` 拿到一个候选子序列，回答「它还能复现
/// 问题吗」。剪枝本身只删步骤——删掉之后仍失败的才留下，绝不引入新步骤。
///
/// 算法是 delta debugging（ddmin）：把序列切成 `n` 份，依次尝试
/// 「某一份自己就能复现」「某一份的补集能复现」「相邻两份的并集能复现」，
/// 都不成立就加大粒度重来。相比逐项贪心删除，它能真正收敛到 1-最小解：
/// 贪心会因为删除顺序不同而漏掉更短的答案。
#[must_use]
pub fn minimize_failing_steps<F>(steps: &[RecordedStep], mut still_fails: F) -> Vec<RecordedStep>
where
    F: FnMut(&[RecordedStep]) -> bool,
{
    let test: Vec<RecordedStep> = steps.to_vec();
    if !still_fails(&test) {
        // 原序列都复现不了，就没什么可剪的。
        return Vec::new();
    }

    ddmin_vec(test, still_fails)
}

/// 检查扩展事件序列中的分阶段手势生命周期是否语法与状态机闭合合法。
///
/// 约束规则：
/// * `Begin` 不允许在已有活跃会话时嵌套重入；
/// * `Move` / `Hover` / `Modifier` / `Key` / `Wheel` / `Commit` / `Cancel` 不允许在无活跃会话时作为孤儿出现；
/// * 序列结束时不允许残留未闭合的 `Begin` 会话；
/// * 只读 `Status` 以及非手势事件（`Semantic` / `ClockAdvance` / `DndInject` / `DndInterrupt`）在会话内外均合法。
#[must_use]
fn is_gesture_lifecycle_valid(events: &[RecordedEvent]) -> bool {
    let mut active = false;
    for event in events {
        if let RecordedEvent::StagedGesture(action) = event {
            match action {
                StagedGestureAction::Begin { .. } => {
                    if active {
                        return false;
                    }
                    active = true;
                }
                StagedGestureAction::Move { .. }
                | StagedGestureAction::Hover { .. }
                | StagedGestureAction::Modifier { .. }
                | StagedGestureAction::Key { .. }
                | StagedGestureAction::Wheel { .. } => {
                    if !active {
                        return false;
                    }
                }
                StagedGestureAction::Commit | StagedGestureAction::Cancel => {
                    if !active {
                        return false;
                    }
                    active = false;
                }
                StagedGestureAction::Status => {}
            }
        }
    }
    !active
}

/// 将扩展事件序列按成对的 `Begin ... Commit/Cancel` 手势会话拆分为原子块。
///
/// 每个完整的手势会话归为一个块，会话外的独立事件各自占一个单元素块，
/// 使块级 ddmin 可以一次性整段裁剪与失败无关的手势会话而不破坏配对闭合性。
fn partition_event_blocks(events: &[RecordedEvent]) -> Vec<Vec<RecordedEvent>> {
    let mut blocks: Vec<Vec<RecordedEvent>> = Vec::new();
    let mut current_gesture: Option<Vec<RecordedEvent>> = None;

    for event in events {
        if current_gesture.is_some() {
            if let Some(group) = current_gesture.as_mut() {
                group.push(event.clone());
            }
            if matches!(
                event,
                RecordedEvent::StagedGesture(
                    StagedGestureAction::Commit | StagedGestureAction::Cancel
                )
            ) {
                if let Some(finished) = current_gesture.take() {
                    blocks.push(finished);
                }
            }
        } else if matches!(
            event,
            RecordedEvent::StagedGesture(StagedGestureAction::Begin { .. })
        ) {
            current_gesture = Some(vec![event.clone()]);
        } else {
            blocks.push(vec![event.clone()]);
        }
    }

    if let Some(unclosed) = current_gesture {
        blocks.push(unclosed);
    }

    blocks
}

/// 从扩展事件序列中剪出最小失败子序列，自动保护成对的 `Begin ... Commit/Cancel` 手势生命周期。
///
/// 采用两阶段 ddmin 策略：
/// 1. **块级缩减**：将每段 `Begin ... Commit/Cancel` 会话视为一个原子块，优先整段删除无关手势与外围噪声；
/// 2. **事件级精简**：对保留下来的序列继续做细粒度 ddmin，在每次探测前强制校验手势生命周期闭合合法，
///    绝不删除 `Begin` 留下孤儿 `Move`/`Commit`，也绝不删除 `Commit`/`Cancel` 留下未闭合会话。
#[must_use]
pub fn minimize_failing_events<F>(
    events: &[RecordedEvent],
    mut still_fails: F,
) -> Vec<RecordedEvent>
where
    F: FnMut(&[RecordedEvent]) -> bool,
{
    let original: Vec<RecordedEvent> = events.to_vec();
    if !still_fails(&original) {
        return Vec::new();
    }

    let enforce_valid = is_gesture_lifecycle_valid(&original);

    // 阶段 1：按完整手势会话分块缩减，允许一次性剔除整段无关手势。
    let blocks = partition_event_blocks(&original);
    let reduced_blocks = ddmin_vec(blocks, |candidate_blocks| {
        let flat: Vec<RecordedEvent> = candidate_blocks
            .iter()
            .flat_map(|block| block.iter().cloned())
            .collect();
        if enforce_valid && !is_gesture_lifecycle_valid(&flat) {
            return false;
        }
        still_fails(&flat)
    });

    let after_blocks: Vec<RecordedEvent> = reduced_blocks.into_iter().flatten().collect();

    // 阶段 2：在严格保护 Begin/Commit/Cancel 闭合的前提下，精简保留会话内部的冗余中间步骤。
    ddmin_vec(after_blocks, |candidate| {
        if enforce_valid && !is_gesture_lifecycle_valid(candidate) {
            return false;
        }
        still_fails(candidate)
    })
}

/// 为一段步骤生成可读脚本。
#[must_use]
pub fn script_of(steps: &[RecordedStep]) -> String {
    ActionLog::script_of(steps)
}

/// 将扩展录制事件导出为可直接执行的 `<app> ctl` 命令序列。
#[must_use]
pub fn ctl_script_of_events(events: &[RecordedEvent]) -> String {
    let mut out = String::new();
    for event in events {
        out.push_str(&format_ctl_event(event));
        out.push('\n');
    }
    out
}

/// 将扩展录制事件导出为 L2/L3 Rust 回归测试骨架代码。
#[must_use]
pub fn rust_regression_skeleton_of_events(test_name: &str, events: &[RecordedEvent]) -> String {
    let fn_name = sanitize_rust_ident(test_name);
    let mut out = String::new();
    let _ = writeln!(out, "#[test]");
    let _ = writeln!(out, "fn {fn_name}() {{");
    let _ = writeln!(out, "    let mut log = unbound_agent::ActionLog::new();");
    for (index, event) in events.iter().enumerate() {
        let _ = writeln!(out, "    // step {index}: {}", event.name());
        write_rust_event_statement(&mut out, event);
    }
    let _ = writeln!(out, "    assert_eq!(log.events().len(), {});", events.len());
    let _ = writeln!(out, "}}");
    out
}

/// 将单条扩展事件格式化为 `<app> ctl` 命令行。
fn format_ctl_event(event: &RecordedEvent) -> String {
    match event {
        RecordedEvent::Semantic(action) => format_ctl_semantic(action),
        RecordedEvent::StagedGesture(action) => format_ctl_gesture(action),
        RecordedEvent::ClockAdvance { ms } => format!("<app> ctl clock advance --ms {ms}"),
        RecordedEvent::DndInject { kind, detail } => {
            let sub = normalize_dnd_inject_subcommand(kind);
            let trimmed = detail.trim();
            if trimmed.is_empty() {
                format!("<app> ctl dnd {sub}")
            } else {
                format!("<app> ctl dnd {sub} {trimmed}")
            }
        }
        RecordedEvent::DndInterrupt { kind } => {
            let flag = normalize_dnd_interrupt_flag(kind);
            format!("<app> ctl dnd interrupt {flag}")
        }
    }
}

/// 将语义动作格式化为 `<app> ctl` 命令行。
fn format_ctl_semantic(action: &SemanticAction) -> String {
    match action {
        SemanticAction::Click { node } => format!("<app> ctl click {node}"),
        SemanticAction::Focus { node } => format!("<app> ctl act focus {node}"),
        SemanticAction::Toggle { node } => format!("<app> ctl act toggle {node}"),
        SemanticAction::SetText { node, text } => {
            format!("<app> ctl type {node} {}", quote_cli_arg(text))
        }
        SemanticAction::SelectOption { node, option } => {
            format!(
                "<app> ctl act select-option {node} {}",
                quote_cli_arg(option)
            )
        }
        SemanticAction::SetValue { node, value } => {
            format!("<app> ctl act set-value {node} {value}")
        }
        SemanticAction::Expand { node, expanded } => {
            format!("<app> ctl act expand {node} {expanded}")
        }
        SemanticAction::ScrollIntoView { node } => {
            format!("<app> ctl act scroll-into-view {node}")
        }
        SemanticAction::Scroll { node, delta } => {
            format!("<app> ctl scroll {node} {} {}", delta.x, delta.y)
        }
    }
}

/// 将分阶段手势动作格式化为 `<app> ctl gesture ...` 命令行。
fn format_ctl_gesture(action: &StagedGestureAction) -> String {
    match action {
        StagedGestureAction::Begin { target, button } => {
            let mut cmd = format!(
                "<app> ctl gesture begin {}",
                format_ctl_gesture_target(target)
            );
            match button {
                GesturePointerButton::Left => {}
                GesturePointerButton::Right => cmd.push_str(" --button right"),
                GesturePointerButton::Middle => cmd.push_str(" --button middle"),
            }
            cmd
        }
        StagedGestureAction::Move { target, steps } => {
            format!(
                "<app> ctl gesture move {} --steps {steps}",
                format_ctl_gesture_target(target)
            )
        }
        StagedGestureAction::Hover { ms } => format!("<app> ctl gesture hover --ms {ms}"),
        StagedGestureAction::Modifier {
            alt,
            ctrl,
            shift,
            meta,
        } => format!(
            "<app> ctl gesture modifier --alt {alt} --ctrl {ctrl} --shift {shift} --meta {meta}"
        ),
        StagedGestureAction::Key { key, pressed } => format!(
            "<app> ctl gesture key --key {} --pressed {pressed}",
            quote_cli_arg(key)
        ),
        StagedGestureAction::Wheel { dx, dy } => {
            format!("<app> ctl gesture wheel --wheel {dx},{dy}")
        }
        StagedGestureAction::Status => "<app> ctl gesture status".to_owned(),
        StagedGestureAction::Commit => "<app> ctl gesture commit".to_owned(),
        StagedGestureAction::Cancel => "<app> ctl gesture cancel".to_owned(),
    }
}

/// 将语义锚点寻址目标格式化为 `ctl gesture` 标志串。
fn format_ctl_gesture_target(target: &SemanticAnchorTarget) -> String {
    match target {
        SemanticAnchorTarget::Node {
            node,
            anchor,
            offset_dp,
            ..
        } => {
            let mut flags = format!("--node {node} --anchor {}", anchor.name());
            if offset_dp[0] != 0.0 || offset_dp[1] != 0.0 {
                let _ = write!(flags, " --offset {},{}", offset_dp[0], offset_dp[1]);
            }
            flags
        }
        SemanticAnchorTarget::OutsideWindow { window, dx, dy } => {
            format!("--outside-window {window} --dx {dx} --dy {dy}")
        }
        SemanticAnchorTarget::RawWindowPoint { window, x, y } => {
            format!("--raw-window {window} --x {x} --y {y} --allow-raw-coords")
        }
    }
}

/// 规范化外部拖拽注入子命令名称。
fn normalize_dnd_inject_subcommand(kind: &str) -> String {
    let trimmed = kind.trim();
    if trimmed.starts_with("inject-") {
        return trimmed.to_owned();
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "enter" => "inject-enter".to_owned(),
        "move" => "inject-move".to_owned(),
        "drop" => "inject-drop".to_owned(),
        "leave" => "inject-leave".to_owned(),
        other => format!("inject-{other}"),
    }
}

/// 规范化系统级拖拽中断标志名称。
fn normalize_dnd_interrupt_flag(kind: &str) -> String {
    let trimmed = kind.trim();
    if trimmed.starts_with("--") {
        return trimmed.to_owned();
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "alt-tab" | "alttab" => "--alt-tab".to_owned(),
        "target-switched" | "targetswitched" => "--target-switched".to_owned(),
        "capture-lost" | "capturelost" | "capture-changed" => "--capture-lost".to_owned(),
        "right-click" | "rightclick" => "--right-click".to_owned(),
        "lock" | "session-locked" => "--lock".to_owned(),
        other => format!("--{other}"),
    }
}

/// 为 CLI 参数加双引号并转义内部反斜杠与双引号。
fn quote_cli_arg(raw: &str) -> String {
    let escaped = raw.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

/// 将任意测试名清洗为合法的 Rust `snake_case` 标识符。
fn sanitize_rust_ident(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "repro_regression".to_owned()
    } else if trimmed.as_bytes()[0].is_ascii_digit() {
        format!("test_{trimmed}")
    } else {
        trimmed.to_owned()
    }
}

/// 向回归骨架写入单条事件对应的 Rust 语句。
fn write_rust_event_statement(out: &mut String, event: &RecordedEvent) {
    match event {
        RecordedEvent::Semantic(action) => {
            let _ = writeln!(out, "    log.record({});", format_rust_semantic(action));
        }
        RecordedEvent::StagedGesture(action) => {
            let _ = writeln!(
                out,
                "    log.record_gesture({});",
                format_rust_gesture(action)
            );
        }
        RecordedEvent::ClockAdvance { ms } => {
            let _ = writeln!(out, "    log.record_clock_advance({ms});");
        }
        RecordedEvent::DndInject { kind, detail } => {
            let _ = writeln!(out, "    log.record_dnd_inject({kind:?}, {detail:?});");
        }
        RecordedEvent::DndInterrupt { kind } => {
            let _ = writeln!(out, "    log.record_dnd_interrupt({kind:?});");
        }
    }
}

/// 生成语义动作对应的 Rust 构造表达式。
fn format_rust_semantic(action: &SemanticAction) -> String {
    match action {
        SemanticAction::Click { node } => {
            format!("unbound_agent::SemanticAction::Click {{ node: {node} }}")
        }
        SemanticAction::Focus { node } => {
            format!("unbound_agent::SemanticAction::Focus {{ node: {node} }}")
        }
        SemanticAction::Toggle { node } => {
            format!("unbound_agent::SemanticAction::Toggle {{ node: {node} }}")
        }
        SemanticAction::SetText { node, text } => format!(
            "unbound_agent::SemanticAction::SetText {{ node: {node}, text: {text:?}.to_owned() }}"
        ),
        SemanticAction::SelectOption { node, option } => format!(
            "unbound_agent::SemanticAction::SelectOption {{ node: {node}, option: {option:?}.to_owned() }}"
        ),
        SemanticAction::SetValue { node, value } => {
            format!("unbound_agent::SemanticAction::SetValue {{ node: {node}, value: {value:?} }}")
        }
        SemanticAction::Expand { node, expanded } => format!(
            "unbound_agent::SemanticAction::Expand {{ node: {node}, expanded: {expanded} }}"
        ),
        SemanticAction::ScrollIntoView { node } => {
            format!("unbound_agent::SemanticAction::ScrollIntoView {{ node: {node} }}")
        }
        SemanticAction::Scroll { node, delta } => format!(
            "unbound_agent::SemanticAction::Scroll {{ node: {node}, delta: unbound_math::Vec2::new({:?}, {:?}) }}",
            delta.x, delta.y
        ),
    }
}

/// 生成分阶段手势动作对应的 Rust 构造表达式。
fn format_rust_gesture(action: &StagedGestureAction) -> String {
    match action {
        StagedGestureAction::Begin { target, button } => format!(
            "unbound_agent::StagedGestureAction::Begin {{ target: {}, button: {} }}",
            format_rust_target(target),
            format_rust_button(*button)
        ),
        StagedGestureAction::Move { target, steps } => format!(
            "unbound_agent::StagedGestureAction::Move {{ target: {}, steps: {steps} }}",
            format_rust_target(target)
        ),
        StagedGestureAction::Hover { ms } => {
            format!("unbound_agent::StagedGestureAction::Hover {{ ms: {ms} }}")
        }
        StagedGestureAction::Modifier {
            alt,
            ctrl,
            shift,
            meta,
        } => format!(
            "unbound_agent::StagedGestureAction::Modifier {{ alt: {alt}, ctrl: {ctrl}, shift: {shift}, meta: {meta} }}"
        ),
        StagedGestureAction::Key { key, pressed } => format!(
            "unbound_agent::StagedGestureAction::Key {{ key: {key:?}.to_owned(), pressed: {pressed} }}"
        ),
        StagedGestureAction::Wheel { dx, dy } => {
            format!("unbound_agent::StagedGestureAction::Wheel {{ dx: {dx:?}, dy: {dy:?} }}")
        }
        StagedGestureAction::Status => "unbound_agent::StagedGestureAction::Status".to_owned(),
        StagedGestureAction::Commit => "unbound_agent::StagedGestureAction::Commit".to_owned(),
        StagedGestureAction::Cancel => "unbound_agent::StagedGestureAction::Cancel".to_owned(),
    }
}

/// 生成语义锚点寻址目标对应的 Rust 构造表达式。
fn format_rust_target(target: &SemanticAnchorTarget) -> String {
    match target {
        SemanticAnchorTarget::Node {
            node,
            anchor,
            offset_dp,
            window,
        } => format!(
            "unbound_agent::SemanticAnchorTarget::Node {{ node: {node}, anchor: {}, offset_dp: [{:?}, {:?}], window: {window:?} }}",
            format_rust_anchor(*anchor),
            offset_dp[0],
            offset_dp[1]
        ),
        SemanticAnchorTarget::OutsideWindow { window, dx, dy } => format!(
            "unbound_agent::SemanticAnchorTarget::OutsideWindow {{ window: {window}, dx: {dx:?}, dy: {dy:?} }}"
        ),
        SemanticAnchorTarget::RawWindowPoint { window, x, y } => format!(
            "unbound_agent::SemanticAnchorTarget::RawWindowPoint {{ window: {window}, x: {x:?}, y: {y:?} }}"
        ),
    }
}

/// 生成语义锚点枚举对应的 Rust 路径。
fn format_rust_anchor(anchor: SemanticAnchor) -> &'static str {
    match anchor {
        SemanticAnchor::Center => "unbound_agent::SemanticAnchor::Center",
        SemanticAnchor::LeftEdge => "unbound_agent::SemanticAnchor::LeftEdge",
        SemanticAnchor::RightEdge => "unbound_agent::SemanticAnchor::RightEdge",
        SemanticAnchor::TopEdge => "unbound_agent::SemanticAnchor::TopEdge",
        SemanticAnchor::BottomEdge => "unbound_agent::SemanticAnchor::BottomEdge",
        SemanticAnchor::TabBar => "unbound_agent::SemanticAnchor::TabBar",
        SemanticAnchor::Gutter => "unbound_agent::SemanticAnchor::Gutter",
    }
}

/// 生成手势鼠标按键枚举对应的 Rust 路径。
fn format_rust_button(button: GesturePointerButton) -> &'static str {
    match button {
        GesturePointerButton::Left => "unbound_agent::GesturePointerButton::Left",
        GesturePointerButton::Right => "unbound_agent::GesturePointerButton::Right",
        GesturePointerButton::Middle => "unbound_agent::GesturePointerButton::Middle",
    }
}
