# 原助理 0.1.360 原生工作台动效对照

复原基准为 0.1.360 和分支基点 `07e30c1f2`。表中的时长取自该版组件、样式及实际调用位置。「实窗」指 Windows Release 程序。「样例」指同一个程序连接临时内存服务，使用合成的历史与场景。两种验收使用相同的原生渲染路径。

| 位置与触发 | 原版表现 | GPUI 结果与验证 |
| --- | --- | --- |
| 点击侧栏切换柄或使用 Ctrl+B | 宽度 180 ms，曲线 `cubic-bezier(.2,0,0,1)`。展开层和窄栏 150 ms 淡入淡出。Chromium 实际只为透明度创建过渡，展开层的 4 px 位移在切换时立即生效 | 实窗连续采样得到收起、展开的中间位置。快速反向的曲线已接入，尚缺可靠的中途反向实测。[侧栏](../../src/components/layout/sidebar.tsx) · [样式](../../src/app/globals.css) |
| 打开、关闭原生搜索、新建项目和简版设置 Dialog | 遮罩和内容 100 ms，内容从 95% 缩到或放到正常尺寸 | 实窗采到打开时关闭按钮的横坐标变化，关窗完成后内嵌网页恢复。原生按外框宽度、内距和透明度插值。字形整体缩放、背景模糊、叠层弹窗的逐帧视觉仍待核对。[原版 Dialog](../../src/components/ui/dialog.tsx) · [原生实现](../../desktop-gpui/src/motion.rs) |
| 欢迎页初次取场景和悬浮场景卡片 | 112 px 高的加载占位做 2 秒呼吸。卡片边框与阴影 150 ms 过渡，分类切换直接换内容。内容区域宽度达到 640 px 后由两列变三列 | 原生从后端状态进入加载或列表，卡片按 hover 进退插值。样例实窗在 1200 和 800 px 窗口下分别读到三列、两列。远端专属图标仍采用内置图标回退，卡片 hover 的逐帧像素尚未和原版配对。[实际入口](../../src/components/chat/quick-actions.tsx) · [卡片](../../src/components/chat/scenario-card.module.css) · [栅格](../../src/components/chat/welcome-layout.module.css) |
| 输入框运行提示和边缘光效 | 活动且输入为空时占位文字 1.8 秒流光。执行中边缘亮段沿周长按 240 px/s 移动，等待用户交互时停下 | 原生文字按字形着色，边缘按圆角轨迹绘制，窗口隐藏时停止申请动画帧。与真实长会话、不同 DPI 的逐帧对照待做。[输入框](../../src/components/chat/message-input.tsx) · [运动](../../src/components/chat/composer-border-motion.ts) |
| 生成 Markdown 普通段落 | 新段落 120 ms ease-out，从 1 px 下方出现 | 原生增量更新末块，既有段落保留状态。固定样本回放已跑到结尾。跨段落选择、复杂文档整体回退及已登录模型首字仍待验收。[样式](../../src/components/chat/conversation-presentation.css) · [实现](../../desktop-gpui/src/live_markdown.rs) |
| 侧栏运行态与工具行运行态 | 侧栏 Loader2 一圈 1 秒。工具行 LoaderCircle 一圈 1.8 秒，等待、失败或完成会切换状态 | 两处使用各自的周期。工具运行图标和权限等待的切换已静态核对，真实模型执行中的帧序列待测。[工具行](../../src/components/message/assistant-process-row.tsx) · [运行态样式](../../src/components/chat/conversation-presentation.css) |
| 运行中的工具、已完成的归档、单个工具详情 | 运行中的工具直接出现。完成后回合归档可展开，三个箭头随开关立即转向。内容展开 240 ms、收起 180 ms，透明度 140 ms | 单段工具历史支持「已完成 → 操作摘要 → 工具详情」。样例实窗走通三级，收起后辅助功能树移除了工具按钮。Chromium 加载导出的工作台和聊天 CSS 后，180 px 高的原版内容在展开 40 / 90 / 140 ms 时依次达到 107.5 / 162.1 / 176.6 px，透明度分别为 0.485 / 0.912 / 1。工具、摘要和归档箭头使用独立的 CSS `rotate` 属性，只有高度和透明度产生实际过渡。已按实测纠正原生箭头。最终原生构建的归档打开时，下一回合顶部从 244 px 移至 276 px，期间测得 247、261、270、272、273、275 px，收起后回到 244 px。原版 CSS 中的行入场类没有用在工具行上，GPUI 同步使用直接入场。[调用位置](../../src/components/message/assistant-turn-content.tsx) · [归档](../../src/components/message/assistant-turn-archive.tsx) · [分段](../../src/components/message/assistant-progress-segment.tsx) · [折叠](../../src/components/message/assistant-fold-content.tsx) |
| 能力市场、知识库、完整设置和复杂文件预览 | 使用各页面自身的过渡、加载和错误状态 | 当前按需加载同版 Web 前端。原生顶层 Dialog 覆盖网页时处理子窗可见性。不同文件类型和登录状态仍需分别验收。[面板入口](../../src/app/workspace/panel/page.tsx) |

运行中的回复标题使用原版三条波形，周期 1.15 秒，分别延迟 0、170、340 ms。测试窗口连接合成的运行中会话，最小化前共读取 3 次快照，最小化后的 1.8 秒内仍为 3 次，恢复后达到 6 次。停止观察只释放桌面任务，恢复窗口立即从后端取当前状态。[原版波形](../../src/components/chat/conversation-timeline.css) · [原生绘制](../../desktop-gpui/src/working_mark.rs)

## 侧栏持续转动时的 CPU

本机独立工作区中有六条标为「进行中」的会话，首页停留时也要显示其旋转标记。旧原生实现由各图标按显示器刷新率驱动整窗重绘。现按图标的物理周长合并唤醒，可见图标共用时钟，每秒仍转一圈，离开裁剪区的图标不申请刷新。在 96 DPI 上 14 px 图标每圈约 44 次唤醒，高 DPI 上限为 60 次。样例窗口静止时从同一行截取九帧得到九种不同像素图像。

同一台 Windows 机器、同一开发后台、1200 × 760 窗口、首页和会话列表，每次重新启动并等待约 5 秒后采主进程 5 秒。顺序为旧、新、新、旧。旧版 CPU 时间为 1.25、1.42 秒，新版为 0.44、0.50 秒，均值约降低 65%。四次主进程私有提交的结束值在 128.8 至 130.5 MiB 之间。这组短采样只覆盖带旋转标记的欢迎页。默认后端与 Fast 版本均可编译，性能数据使用默认后端。

## 验收边界

- 高优先级差异是聊天数据的到达节奏。Web 首个可见增量立即呈现，其后约 33 ms 合并，后台间隔 250 ms。当前工作台每轮取快照后等待 450 ms。流式段落有渐显时，用户仍可能一次看到一批字。[原版合并逻辑](../../src/contexts/acp-connections-context.tsx) · [工作台订阅入口](../../desktop-gpui/src/workspace_turn.rs)
- 原版按事件顺序组织思考、工具、中间正文和最终结果。阅读选区、焦点和滚动位置影响 650 ms 自动归档，较长的工具流还会按四项分组。原生版当前按回合合并工具与正文。复杂交错记录、用户正在阅读时的自动收起、摘要内容及 8 项以上长工具流仍有差异。[时间线](../../src/components/message/assistant-turn-timeline.ts) · [阅读状态](../../src/components/message/use-content-reading.ts) · [长工具流](../../src/components/message/assistant-process-history.tsx)
- Windows「减少动画」已接入，本次保持了机器原有的系统偏好。离屏回收、低配真机的输入延迟与帧间隔、真实长任务关闭重开后的连续性需要在对应条件下采样。回放的 CPU 与内存样本只覆盖回放窗口。[既有测量条件](../../desktop-gpui/README.md)
