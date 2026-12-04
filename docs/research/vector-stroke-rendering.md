# GPU 2D 矢量描边、曲线与圆弧渲染调研报告

> 调研日期：2026-12-04  
> 调研范围：现代 GPU 2D UI 渲染引擎一手源码与论文（Vello、GPUI、Skia Graphite、Flutter Impeller、`kurbo`、Inigo Quilez SDF）+ `unbound-ui` 现有 `uber.frag` / `unbound-vector` / `unbound-widgets` 全仓审计。

## 1. 核心结论与决策摘要

1. **为什么 `unbound-ui` 之前反复出现「点点点 / 珠子感」？**
   - 底层 GPU 着色器 `crates/unbound-gpu/shaders/uber.frag` **并非缺失曲线/圆弧能力**：它已原生实现解析二次贝塞尔 SDF（`PRIM_CURVE`，`common.glsl:327–371`）与解析圆弧 SDF（`PRIM_ARC`，`common.glsl:374–386`），且 `crates/unbound-vector` 已实现 `cubic_to_quads`（Wang's formula + de Casteljau 细分 + 最小二乘二次拟合 + 32 采样点误差验证）。
   - 根因有三层：
     1. 早期组件（`progress.rs`、`curve_editor.rs`、`spinner.rs`）在 `PRIM_CURVE` / `PRIM_ARC` 落地前编写，用 `for` 循环贴 `surface()` 小圆点近似圆环、三次贝塞尔与切线杆，一直未迁移；
     2. `PrimType::Line` 在 `uber.frag` 中无独立分支，实际回退为轴对齐实心矩形（仅适合 1px 水平/垂直分隔线，斜线与曲线必须走 `PRIM_CURVE`）；
     3. `crates/unbound-widgets/src/primitive.rs` 仅有单线段 `curve_stroke` 与单圆弧 `arc_stroke`，缺少 `quad_bezier_stroke`、`cubic_bezier_stroke`、`polyline_stroke`、`dashed_line_stroke` 等统一高阶描边入口，且 CI 缺少拦截「循环贴点画线」的静态门禁。
2. **短期根治方案（本次落地）**：
   - 在 `primitive.rs` 补齐统一解析描边原语族（全部基于 `PRIM_CURVE` / `PRIM_ARC` + `unbound_vector::cubic_to_quads`，0.25px 误差容限，统一 `thickness * 0.5 + 1.5` 包围盒外扩防止边缘裁切）；
   - 全仓清除 `progress.rs`、`curve_editor.rs`、`spinner.rs` 的点阵/圆点近似，并修补 `chart.rs` 曲线包围盒未外扩导致的端点/极值裁切；
   - 新增零编译静态门禁 `scripts/check_no_dot_stamping.py` 并接入 `just gate-check` 与 `.github/workflows/gate.yml`，永久封禁循环贴点画线。
3. **长期演进路线（供后续管线升级参考）**：
   - 当未来需要任意半透明折线无重叠混合（消除圆头端帽在共享顶点处的 double-blending）、非圆头端帽（Butt / Square）、Miter / Bevel 折角或原生着色器虚线时，可沿 Vello 的 GPU Compute 路径展开（Euler Spiral flattening）或 Rougier (JCGT 2013) 的顶点角平分线裁剪折线着色器演进。

## 2. 业界一手方案横向对比

### 2.1 解析二次贝塞尔 SDF vs. 三次贝塞尔分段近似

| 方案 | 核心机制 | 精度与段数 | 权衡与适用场景 | 一手来源 |
| :--- | :--- | :--- | :--- | :--- |
| **解析二次贝塞尔 SDF (`sdBezier`)** | 求解 $\text{dot}(B'(t), p - B(t)) = 0$（约化三次方程），按判别式走 Cardano（1 实根）或 Viète 三角解（3 实根），夹紧到 $t \in [0, 1]$ | 精确欧氏距离（零几何误差） | 无需曲线细分，避免 6/10 阶解析偏移曲线；需严格做共线奇点保护（`dot(b,b) < 1e-8` 回退 `sd_segment`）及外扩包围盒 | [Inigo Quilez 2D Distance Functions](https://iquilezles.org/articles/distfunctions2d/), [Vlad Jukov — Rendering Bézier Strokes with SDFs](https://vladjuckov.github.io/beziers-sdf/) |
| **三次转分段二次 (`kurbo::CubicBez::to_quads` / `cu2qu`)** | 由三次导数范数 $d_3$ 直接闭式求段数，生成 $G^1$ 连续二次贝塞尔样条 | `tol = 0.5px` 平均 **2.84** 段/条；`tol = 0.1px` 平均 **4.80** 段/条（359 万条字体曲线实测） | 极少量图元即可将任意三次贝塞尔无缝喂给 `PRIM_CURVE` 着色器，兼顾精度与零新着色器成本 | [Behdad Esfahbod — How Many Quadratics Does a Cubic Take? (2026)](https://behdad.org/doc/cu2qu) |
| **折线展平 / Euler 螺线 (`kurbo::flatten` / Vello)** | 自适应细分或 GPU Compute 阶段将三次曲线转为 Euler 螺线并闭式求并行偏移曲线 | **0.25 px** Hausdorff 容差为抗锯齿 2D 渲染行业标准 | 极易在 GPU Compute 中并行展开为无重叠填充轮廓，天然支持所有 Join/Cap | [`kurbo::flatten`](https://docs.rs/kurbo/latest/kurbo/fn.flatten.html), [Vello `flatten.wgsl`](https://github.com/linebender/vello/blob/main/vello_shaders/shader/flatten.wgsl), [arXiv:2405.00127v2](https://arxiv.org/html/2405.00127v2) |

### 2.2 解析圆弧 SDF (`sdArc`) vs. 分段近似

- **Inigo Quilez `sdArc`**：将像素坐标沿角平分线折叠 `q.x = abs(q.x)`，在张角外取到端点的欧氏距离 `length(q - sc * radius)`（天然生成圆头端帽），在张角内取径向距离 `abs(length(q) - radius)`。
- **360° 完整圆环**：当 `half_aperture >= PI` 时退化为单行 `abs(length(p) - radius)`，零接缝、$O(1)$ 片元开销、缩放任意倍率无多边形棱角。
- **0° 退化保护**：当 `sweep_angle == 0` 时，`sdArc` 会在起点处渲染一个半径为 `w` 的圆帽点；因此 `progress.rs` 等组件在 `sweep <= 1e-4` 时必须跳过发射或将不透明度置零（与 `radial_gauge.rs` 一致）。

### 2.3 折线折角（Join）、虚线（Dash）与细线抗锯齿注意事项

- **半透明折线重叠混合（Double-Blending）**：逐段发射带圆头端帽的 `PRIM_CURVE` 时，共享顶点处的圆帽区域会被着色两次，不透明度 `< 1.0` 时会在拐点出现深色圆斑（[Vlad Jukov — Is It Easy to Draw a Line](https://vladjuckov.github.io/hqlines/)）。实心不透明曲线（`opacity == 1.0`）视觉无异常；若未来需要半透明复杂折线，需采用离屏图层统一合成或 Rougier JCGT 2013 角平分线裁剪方案（[Rougier 2013](https://jcgt.org/published/0002/02/08/paper.pdf)）。
- **虚线（Dash）**：贝塞尔弧长无闭式逆函数，因此 Vello 在 CPU 编码阶段通过 `kurbo::dash` 拆分虚线段再送 GPU（[`kurbo::dash`](https://docs.rs/kurbo/latest/kurbo/fn.dash.html)）；直线虚线可直接按真实欧氏长度等距切分并复用 `curve_stroke`。
- **亚像素细线与缩放抗锯齿**：Flutter Impeller 的 `UberSDF` 曾因将细线硬夹紧至 `1.0px` 而不衰减 alpha 导致 `< 1px` 线条过粗过黑（[flutter/flutter#188590](https://github.com/flutter/flutter/issues/188590)）。`unbound-ui` 的 `uber.frag` 当前已采用屏幕空间导数 `aa = max(fwidth(p.x), fwidth(p.y))`，后续若放开 `< 1px` 细线需同步引入 `alpha *= line_width` 覆盖率衰减。

## 3. `unbound-ui` 现有实现审计要点

- `crates/unbound-gpu/shaders/uber.frag:416–432`：`PRIM_CURVE` 与 `PRIM_ARC` 完整可用，均采用 `1px` 屏幕空间解析抗锯齿与圆头端帽。
- `crates/unbound-gpu/shaders/common.glsl:34`：`PRIM_LINE` 在 `uber.frag` 中无专用分支，走默认 `sd_rounded_box`，仅应用作轴对齐 1px 分隔线（Hairline Divider）。
- `crates/unbound-vector/src/lib.rs:210–230`：`cubic_to_quads(p0, p1, p2, p3, tolerance)` 已就绪且被 `unbound-widgets` 直接依赖。
- `crates/unbound-widgets/src/chart.rs:472–477`：曲线 AABB 未外扩 `line_width * 0.5 + 1.5`，在极值与端点处会裁掉半个线宽与抗锯齿过渡带（本次同步修复）。
- 全仓点阵画线残留确认：`progress.rs`（48 点拼圆环 + 实心灰圆底）、`curve_editor.rs`（41 点拼贝塞尔 + 18 点拼切线杆）、`spinner.rs`（单圆点绕圈）。
