# ADR-0065: Showcase 控件示例真实交互与专属旋钮契约

- **状态**: 已采纳 (Accepted)
- **日期**: 2026-12-03
- **关联 Issue**: #576

## 背景

此前 `apps/showcase` 组件展厅中，134+ 个 `WidgetCatalogId` 控件共享 8 组泛化旋钮（`KNOBS_ACTION`、`KNOBS_NUMERIC` 等），而 `unbound_widgets::catalog` 对 `CatalogParams` 的读取极为有限，导致大量开关、分段器与滑块在舞台上毫无实际效果，示例仅停留在“占位演示”层面，无法真实反映组件 API 的完整用法。

## 决策

1. **按 `ControlCategory` 拆分模块化示例**：将 `apps/showcase/src/pages/components` 拆分为 `mod.rs` 与 10 个 `ControlCategory` 子模块，每个控件独立定义专属旋钮（`knobs_for`）、真实 API 代码片段（`code_for`）与交互渲染逻辑（`render`）。
2. **零摆设旋钮原则（Zero Dead-Knob Rule）**：控件声明的每一个 `KnobSpec` 必须在 `render` 中被实际读取，并直接驱动真实控件 `Desc` 构建器、状态机或发射器输出；禁止为凑数添加未接线的开关或分段器。
3. **直连真实控件 API 与多态展示**：优先直接构造控件真实 `Desc` 并调用对应 `emit_*` 发射器（通过 `ctx.canvas.widget_output` 注册覆盖率与语义/命中树），在单卡舞台内展示核心变体、交互状态与真实用法；`code_for` 必须与当前仓库真实公开类型及方法签名一致。

## 后果

- 新增或修改 `WidgetCatalogId` 时，必须在对应分类子模块中补齐真实有效的专属旋钮与 `Desc` 示例，不得复用无意义占位旋钮。
- 展厅 100% 覆盖率门禁（`Canvas::emitted_widgets`）与 `showcase` 集成测试继续保持编译期与运行期约束。
