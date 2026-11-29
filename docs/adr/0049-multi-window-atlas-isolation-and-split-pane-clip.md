# 多窗独立图集上传与 SplitPane 零最小宽裁剪契约

- **Status**: accepted

多窗运行时中每个窗口的 `AppRuntime` 拥有独立 `GlyphCache`，均从 `(layer=0, x=0, y=0)` 起分配字形槽位；若在帧循环中向共享的首窗图集上传，会导致副窗自身图集为空（完全无字）且覆盖主窗已缓存字形（局部花屏）。因此约定每个窗口的 `Renderer` 必须独占绑定并仅向自身的 `AtlasSet` 上传增量字形，移除跨窗共享图集上传路径，并通过 L1/L2/L3 回归测试守卫（含字符像素非空与主窗指纹防覆写）。

同时，`SplitPane` 的左右/上下子槽位必须显式设置 `min_width(0)` / `min_height(0)` 与 `NodeFlags::CLIP`，且分隔条绘制坐标必须对齐布局后实际 `spacer` 槽位而非仅按比例数学估算；否则内嵌宽内容会撑破 Taffy 弹性比例并将次窗格挤出视口，造成分隔线与真实内容边界脱节。`TitleBarChrome` 软拖拽命中区亦统一收敛为与调用方 `root_key` 对齐或支持 `DragStart` 冒泡语义，避免自定义标题栏在 `software_drag(true)` 下失去拖拽移动能力。
