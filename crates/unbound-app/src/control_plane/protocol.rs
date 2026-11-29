//! 控制面网关与自托管客户端共享的纯值协议类型。
//!
//! 所有跨线程、跨进程与 MCP 载荷均使用本模块定义的可序列化数据结构，
//! 严格遵守「禁止外部坐标契约」「禁止第二套语义」原则。

use serde::{Deserialize, Serialize};

/// 节点语义快照。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeSnapshot {
    /// 节点唯一标识。
    pub id: u64,
    /// 语义角色名称（如 `Button`、`TextInput`）。
    pub role: String,
    /// 可读名称。
    pub label: String,
    /// 补充说明。
    pub description: String,
    /// 当前值。
    pub value: String,
    /// 屏幕矩形 `[left, top, right, bottom]`（仅供诊断与只读检查）。
    pub bounds: [f32; 4],
    /// 是否禁用。
    pub disabled: bool,
    /// 是否选中。
    pub selected: bool,
    /// 展开状态。
    pub expanded: Option<bool>,
    /// 是否可聚焦。
    pub focusable: bool,
    /// 层级。
    pub level: u32,
    /// 支持的无障碍动作名列表。
    pub actions: Vec<String>,
    /// 自根节点起的语义路径。
    pub path: String,
    /// 直接子节点标识列表。
    pub children: Vec<u64>,
}

/// 语义树快照。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeSnapshot {
    /// 根节点标识。
    pub root: u64,
    /// 当前焦点节点标识（0 表示无焦点）。
    pub focus: u64,
    /// 深度优先前序排列的节点列表。
    pub nodes: Vec<NodeSnapshot>,
}

/// 语义节点查询条件。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeQuerySpec {
    /// 按角色精确匹配（忽略大小写）。
    #[serde(default)]
    pub role: Option<String>,
    /// 按名称精确匹配。
    #[serde(default)]
    pub name: Option<String>,
    /// 按名称子串匹配（忽略大小写）。
    #[serde(default)]
    pub name_contains: Option<String>,
    /// 按当前值精确匹配。
    #[serde(default)]
    pub value: Option<String>,
    /// 仅匹配当前焦点节点。
    #[serde(default)]
    pub focused_only: bool,
    /// 限定在指定祖先节点子树内查找。
    #[serde(default)]
    pub within: Option<u64>,
}

/// 语义动作（仅接受节点标识，不接受外部坐标）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SemanticActionSpec {
    /// 点击节点。
    Click {
        /// 目标节点标识。
        node: u64,
    },
    /// 聚焦节点。
    Focus {
        /// 目标节点标识。
        node: u64,
    },
    /// 切换开关或复选状态。
    Toggle {
        /// 目标节点标识。
        node: u64,
    },
    /// 设置文本内容。
    SetText {
        /// 目标节点标识。
        node: u64,
        /// 目标文本。
        text: String,
    },
    /// 选中下拉选项。
    SelectOption {
        /// 目标节点标识。
        node: u64,
        /// 选项文本。
        option: String,
    },
    /// 设置数值滑块或数值输入的值。
    SetValue {
        /// 目标节点标识。
        node: u64,
        /// 目标数值。
        value: f32,
    },
    /// 展开或收起节点。
    Expand {
        /// 目标节点标识。
        node: u64,
        /// 目标展开态。
        expanded: bool,
    },
    /// 滚动至节点可见。
    ScrollIntoView {
        /// 目标节点标识。
        node: u64,
    },
    /// 在指定节点上滚动。
    Scroll {
        /// 目标节点标识。
        node: u64,
        /// 水平滚动增量。
        dx: f32,
        /// 垂直滚动增量。
        dy: f32,
    },
}

impl SemanticActionSpec {
    /// 返回动作名称。
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Click { .. } => "click",
            Self::Focus { .. } => "focus",
            Self::Toggle { .. } => "toggle",
            Self::SetText { .. } => "setText",
            Self::SelectOption { .. } => "selectOption",
            Self::SetValue { .. } => "setValue",
            Self::Expand { .. } => "expand",
            Self::ScrollIntoView { .. } => "scrollIntoView",
            Self::Scroll { .. } => "scroll",
        }
    }
}

/// 条件等待描述。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WaitConditionSpec {
    /// 等待满足查询条件的节点出现。
    NodeExists {
        /// 查询条件。
        query: NodeQuerySpec,
    },
    /// 等待满足查询条件的节点消失。
    NodeAbsent {
        /// 查询条件。
        query: NodeQuerySpec,
    },
    /// 等待指定节点的值等于目标值。
    NodeHasValue {
        /// 节点标识。
        node: u64,
        /// 期望值。
        value: String,
    },
    /// 等待指定节点获得焦点。
    NodeFocused {
        /// 节点标识。
        node: u64,
    },
    /// 等待运行时帧稳定。
    Settled,
}

/// `CommandRegistry` 命令条目信息。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandInfo {
    /// 命令唯一 ID。
    pub id: String,
    /// 命令显示标题。
    pub title: String,
    /// 命令所属分组。
    pub group: String,
    /// 当前生效的快捷键文案。
    pub shortcut: Option<String>,
    /// 快捷键上下文。
    pub context: Option<String>,
    /// 命令来源（`builtin` / `host`）。
    pub source: String,
}

/// 窗口摘要信息。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowSummary {
    /// 窗口 ID。
    pub id: u64,
    /// 窗口标题。
    pub title: String,
    /// 是否为主窗口。
    pub is_main: bool,
    /// 是否当前聚焦。
    pub is_focused: bool,
    /// 物理像素宽度。
    pub width: u32,
    /// 物理像素高度。
    pub height: u32,
}

/// 窗口路由目标。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowTarget {
    /// 路由至主窗口。
    #[default]
    Main,
    /// 路由至当前聚焦窗口。
    Focused,
    /// 按显式窗口 ID 路由。
    Id(u64),
}

impl WindowTarget {
    /// 从字符串解析窗口路由目标（支持 `"main"`、`"focused"` 或十进制窗口 ID）。
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("main") {
            return Ok(Self::Main);
        }
        if trimmed.eq_ignore_ascii_case("focused") {
            return Ok(Self::Focused);
        }
        trimmed.parse::<u64>().map(Self::Id).map_err(|_| {
            format!("invalid window target `{trimmed}` (expected `main`, `focused`, or numeric id)")
        })
    }
}

/// 帧回读截图结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotResult {
    /// 截图所属窗口 ID。
    pub window_id: u64,
    /// 像素宽度。
    pub width: u32,
    /// 像素高度。
    pub height: u32,
    /// 编码格式（固定为 `png`）。
    pub format: String,
    /// Base64 编码的 PNG 字节流。
    pub base64: String,
}

/// 控制面运行状态摘要。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlStatus {
    /// 宿主进程 PID。
    pub pid: u32,
    /// 应用名称。
    pub app_name: String,
    /// 回环监听地址。
    pub addr: String,
    /// 是否以无头后台模式运行。
    pub headless: bool,
    /// 是否显式关闭了本地令牌鉴权。
    pub no_auth: bool,
    /// 当前存活窗口列表。
    pub windows: Vec<WindowSummary>,
    /// 启动以来的运行时长（毫秒）。
    pub uptime_ms: u64,
}

/// 动作执行回执。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionOutcome {
    /// 是否执行成功。
    pub ok: bool,
    /// 稳定化推进帧数。
    pub settled_frames: u32,
    /// 若请求了快照，附带稳定后的语义树。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tree: Option<TreeSnapshot>,
}

/// 最小复现步骤记录。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReproStep {
    /// 步骤序号。
    pub index: usize,
    /// 动作或命令类型。
    pub kind: String,
    /// 载荷详情。
    pub payload: serde_json::Value,
    /// 发生窗口 ID。
    pub window_id: u64,
}

/// 最小复现导出包。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReproBundle {
    /// 应用名称。
    pub app_name: String,
    /// 已录制的控制面操作序列。
    pub steps: Vec<ReproStep>,
}

/// 把二进制切片编码为标准 Base64 字符串。
#[must_use]
pub fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// 把标准 Base64 字符串解码为字节数组。
pub fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    let clean: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.len() % 4 != 0 {
        return Err("invalid base64 length".to_owned());
    }
    let decode_char = |c: u8| -> Result<u8, String> {
        match c {
            b'A'..=b'Z' => Ok(c - b'A'),
            b'a'..=b'z' => Ok(c - b'a' + 26),
            b'0'..=b'9' => Ok(c - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(format!("invalid base64 byte `{}`", c as char)),
        }
    };
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for chunk in clean.chunks_exact(4) {
        let a = decode_char(chunk[0])?;
        let b = decode_char(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = decode_char(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = decode_char(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Ok(out)
}
