//! Agent 原生的界面视图：感知、寻址、操作、验证、复现。
//!
//! 这个 crate **不创造第二套语义**。它看到的就是
//! [`unbound_a11y::Semantics`] 那棵树——同一棵被屏幕阅读器、被 UI Automation
//! 消费的树。差别只在于**怎么用**它：
//!
//! * 屏幕阅读器把它念给人听；
//! * UI Automation 把它交给桌面自动化栈；
//! * 这里把它交给 Agent —— 按角色与名称定位、按语义动作操作、按断言验证。
//!
//! 因此本 crate 里不会出现任何业务词汇（「设置」「缩放」之类）：框架层只知道
//! 角色、名称、状态与几何。业务语义由应用在构建视图时通过
//! [`unbound_app::ViewBuilder::declare_semantics`] 注入。
//!
//! 三条不可让步的约定：
//!
//! * **语义优先、禁止外部绝对坐标契约**：常规动作仅接受节点标识；连续交互支持
//!   语义锚点寻址与窗外相对落点（见 ADR-0052），原始窗口坐标仅保留显式调试开关。
//! * **禁止操作系统级输入注入**：只走框架自身的事件管线，不碰系统光标，
//!   因此 Agent 操作时用户仍可正常使用电脑。
//! * **禁止第二套语义**：Agent 视图与无障碍视图恒等。

pub mod action;
pub mod assert;
pub mod bridge;
pub mod gesture;
pub mod log;
pub mod pixel;
pub mod query;
pub mod replay;
pub mod session;
pub mod snapshot;
pub mod view;
pub mod wait;

pub use action::SemanticAction;
pub use assert::{Assertion, AssertionFailure, BoundsExpect};
pub use bridge::{srgb8, AgentBridge, AgentBridgeHandle, AgentReply, AgentRequest};
pub use gesture::{
    resolve_anchor_point, resolve_outside_window_point, resolve_target_in_view,
    DockCandidateSnapshot, DragDiagnosticsSnapshot, DragModifiersSnapshot, DragWindowSummary,
    DropNegotiationSnapshot, GestureCancelReason, GestureLeaseState, GestureLeaseVerdict,
    GesturePointerButton, SemanticAnchor, SemanticAnchorTarget, StagedGestureAction,
    DEFAULT_GESTURE_LEASE_TIMEOUT_MS,
};
pub use log::{ActionLog, RecordedEvent, RecordedStep};
pub use pixel::{CapturedFrame, OffscreenPixelSource, PixelSource};
pub use query::{
    discover_command_shortcuts, AgentCommandBinding, NodePredicate, NodeQuery, SpatialRelation,
};
pub use replay::{
    ctl_script_of_events, minimize_failing_events, minimize_failing_steps,
    rust_regression_skeleton_of_events, script_of, MinimalReproduction,
};
pub use session::{ActionError, AgentSession};
pub use snapshot::{SemanticsEntry, SessionSnapshot, SnapshotError};
pub use view::{AgentView, NodeSnapshot, TreeSnapshot};
pub use wait::{WaitCondition, WaitTimeout};

pub use accesskit::Role;
pub use unbound_a11y::{A11yAction, A11yNode, Semantics};
