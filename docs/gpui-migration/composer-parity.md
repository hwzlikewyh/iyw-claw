# 对话输入区逐项复原清单

2026-12-01 已接入发送前插件显式技能引用、目录模型分组、项目及工作树继承、输入区余额提示，并修复插件宿主窄栏宽度。回复终态和失败诊断同步推进，语法解析与定向 ESLint 通过，实窗待验。当前进度见[接续记录](2026-12-01-parity-followup.md)。

2026-11-30 主分支同步到 0.1.368 后，已按当前源码完成[复原遗漏核对](2026-11-30-parity-audit.md)。该记录区分确认缺项与已有实现但待验证项，优先于下方历史条目的旧状态。

2026-11-30 输入框插件标签已接回原版打开流程，关闭后点击正文可重开，× 仍只移除引用。按用户最新要求，PhotoCraft / PdfCraft 默认在右栏显示，不自动放大。实测与范围见[标签重开记录](2026-11-30-plugin-chip-reopen.md)。

2026-11-30 已接入 GPUI 插件独立窗口：工具栏、右键及页签拖出复用既有移交流程。实测 PhotoCraft 按钮打开、PdfCraft 页签拖出、关闭取消、窄窗确认和启动中关闭后重试；未保存作品需要先保存，详见[独立窗口记录](2026-11-30-plugin-windows.md)。

用户要求完整恢复原前端，不以加号按钮、普通文本输入及模型列表可用代替完整实现。必须阅读原 CSS、JS/TS 与 HTML/JSX/TSX；设计标准文档只作为规范参考。

截至 2026-11-28，以下条目由实际入口及代码核对。整页、知识库及用量实窗结果见 [聊天页面接续](2026-11-27-chat-layout.md)。

| 顺序 | 原前端入口／源码 | 原生状态与验收缺口 |
| --- | --- | --- |
| 1 | message-input.tsx / RichComposer：中文输入、Enter、换行、焦点 | 已接 GPUI Textarea；完整快捷键设置、富文本复制粘贴和编辑选区仍需逐项核对 |
| 2 | composer/nodes/reference-view.tsx、badges/reference-badge.tsx | 文件引用已补类型图标、18rem 宽限、截断、4px 圆角、低饱和色及原子选中；图片附件的编辑态缩略图、错误、移除和预览还需复原 |
| 3 | message-input.tsx 的添加菜单、ui/button.tsx | 加号已改为 24px 圆形图标按钮、菜单向上展开、最小宽 192px。文件、项目引用和快捷消息已有可操作入口，其它入口继续实现 |
| 4 | project-reference-dialog.tsx、project-reference-workspace.tsx、project-reference-artifacts.tsx | GPUI 原生双标签、整个工作区引用、按目录延迟读取的虚拟文件树、第二页成果、文件管理器右键菜单、原子文件／目录引用、窗口状态和请求切换保护已接。大目录滚动、键盘读屏、不同 DPI 和目录选择器最近位置记忆仍需核对 |
| 5 | 电脑共享菜单与共享控制 | 按服务能力和电脑工具设置决定是否显示，基础单窗口查看／控制及停止请求已接。本机预览服务两项均为关闭，未实测授权、缩略图和整应用／屏幕共享。 |
| 6 | knowledge/knowledge-dialog.tsx | 已接原生目录、搜索、选择、草稿标签与消息 resource_link；实窗验证保存、复开及移除。真实 Agent 检索、账户切换与大目录分页错误恢复仍待验 |
| 7 | agent-input-queue-control.tsx、message-queue-display.tsx | “回复时发送”的三种策略、保存偏好和回复期间的提交入口已接。已实窗展开三个选项。真实 Agent 投递、完整队列管理及恢复仍待验证。 |
| 8 | 快捷消息子菜单 | 已接 quick_messages_list，原选区插入；加载错误与完整快捷消息管理联动还需核对 |
| 9 | task-command-menu.tsx | 已根据实际命令及启用技能判断 goal / loop 可用性，并将所选指令放入草稿。当前会话没有可展示的任务。完整模式条、运行态及真实发送待核验。 |
| 10 | conversation-skills.tsx、use-agent-skills.ts | 加号主菜单实测宽 192px，每行 36px。技能面板 320 × 512px，带放大镜的固定搜索框、可滚动结果、真实市场图标及默认星形图标已接。按目录预取、重新展开时保留列表、过滤只读和隐藏技能。实窗验证名称搜索、空结果和方向键／回车插入。 |
| 11 | conversation-connectors.tsx、connector-setup-dialog.tsx、use-connector-setup.ts | 已接会话连接器读取、按 revision 保存、迁移确认、重新加载和管理入口。实窗验证真实列表和管理入口展示，未改动实际连接器或重启 Agent。配置写入与重连、安装后设置流程、OAuth / CLI 登录取消与恢复仍待实窗核对。 |
| 12 | conversation-plugins.tsx、use-composer-plugin-selection.ts | 已接本地库存、异步市场信息、搜索、管理插件与标签移除。普通发送与运行中追加共用插件版本校验、授权结果校验和技能激活回读。实窗验证见下方记录，模型生成与激活失败的真实样本待验。 |
| 13 | 模型和参数选择器、session-config-compat.ts | 已按快照的实际选项 ID、类别和取值约束提交；none / off 显示“不思考”，模型切换后回读能力 |
| 14 | RealtimeVoiceButton | 待接原生录音、转写、部分结果、自动发送和权限错误 |
| 15 | SessionUsageRing | 已接快照与历史用量、权威点数、圆环及详情；实窗验证 4.7% 与窄窗滚动。压缩信息和完整账单状态仍待补 |
| 16 | IntelligentUiChatToggle、AccountPointsNotice | 智能 UI 输入条开关已接真实配置并实窗验证读写；点数阻断提示待补 |
| 17 | 右键编辑、拖放、文件和图片粘贴 | 文件拖放／选择和上传已接；所有剪贴板格式、普通文本粘贴快捷键、选择菜单仍需对照 |
| 18 | 工具与正文展示 | 过程分段、工具中文显示、思考摘要、回复页脚、WebSocket 文本增量已接；专用工具卡片及所有输出格式仍待完成 |
| 19 | model-network-status.tsx、model-network-diagnostics.ts | 0.1.366 主分支源码已同步，GPUI 诊断横幅与详情待接。须保留网络错误／重试触发、余额和上下文错误排除、探测缓存及会话切换保护，不能把普通失败提示记为完成 |
| 20 | conversation-task-toolbar.tsx、side-question-panel.tsx、use-side-question.ts | 标题栏“顺便问”和输入框 `/btw` 共用原生侧栏及 `acp_side_question`。已验证入口、离线保留草稿、技能引用保护、收起复开和切换会话。真实回答、停止及回答追加待有活动连接时验收。 |
| 21 | conversation-context-bar.tsx 的 FolderPicker | 欢迎页和会话页共用工作目录弹层。结果显示项目名和路径，支持搜索、方向键和回车选择，底部固定保留“无文件夹模式”。只列顶层非聊天目录。工作树会话显示根项目名称，实际目录仍取自会话。 |
| 22 | conversation-context-bar.tsx 的 BranchPicker | Git 目录的输入框下方显示当前分支。弹层按本地和远程分组，支持树形浏览和搜索。已接入工作树定位与分支检出，实际切换其他分支和跨工作树导航待实窗验收。 |

2026-11-30 修复 Infinite Canvas 读取当前窗口模型失败。辅助面板按视图和会话向原生选择器读取智能体、模型 ID 和名称。新草稿另核对插件临时会话的所属标签。Windows 预览中先在旧右栏复现错误，再在新右栏分别从草稿和已有会话打开 Infinite Canvas 0.1.23，均显示“我的画布”，原错误条消失。原生选择器显示 Deepseek V4.1。画布库首页未显示模型名，未独立核对插件收到的字段值，也未执行模型生成。GPUI Release 构建、面板 TypeScript 检查及静态导出通过。实窗截图位于 `D:/projects/iyw/artifacts/gpui-canvas-model-20261130.png`。

2026-11-30 核对其他插件的真实界面入口。原前端的 `installed-plugin-tools.tsx` 合并应用目录与技能库存。应用目录中的每个页面提供“打开”，只有技能观察记录的条目提供“加入对话”。在 GPUI 预览库只查到 Infinite Canvas 的完整安装记录。根据已取得的插件包核对如下。

| 插件 | 页面与宿主 |
| --- | --- |
| PhotoCraft、PdfCraft | 两个包分别声明 `ui://iyw-image-editor/panel.html`、`ui://iyw-pdfcraft/panel.html`，提供图片与 PDF 编辑器。工具能力和编辑器都由插件包提供。 |
| Excalidraw、Cowart | Excalidraw 的绘图工具可共用 `ui://excalidraw/panel.html`。Cowart 有自己的画布资源。 |
| 文档、表格、演示文稿、PDF 预览插件 | 四个发布包各自声明面板资源；表格预览包与仅提供技能的同类插件按各自的包标识和版本区分。 |
| OpenFilm Studio | 宿主核对 Studio 前端和启动脚本，启动本地服务，在专用 iframe 中显示剪辑工作台。 |

原版在右栏收起时保留插件页面。GPUI 现已在同一会话复用右栏 WebView。在 Windows 实窗从 Infinite Canvas 配置页收起并展开，原配置页仍在并可继续切换设置；收起时切换到另一会话，再展开显示该会话的插件目录。其他编辑器本轮仅核对包声明和前端入口，未在当前 GPUI 库执行编辑或导出。原版另从工具调用元数据 `iyw-claw.plugin-app.instanceId` 渲染消息内的 `PluginAppContent`，GPUI 的实时与历史工具行尚缺该实例界面。

2026-11-29 在 Windows GPUI 工作台验证了以下操作。

- 智能体栏中星河位于远山之前。连接器“智客AI · 对公(To B)营销助手”的开关在关闭、开启、重新打开菜单后保持开启、恢复关闭的全过程与可访问性状态一致。
- 聊天中可按 slug 查到 Infinite Canvas，回车加入草稿后可移除。无匹配项时按下方向键和回车可进入插件市场的插件分类。右栏打开已安装的 Infinite Canvas 0.1.23 后，“我的画布”和原生输入框里的插件引用同时可见。
- 当前会话的插件安装标识和版本与准备接口一致，面板目录返回 available。画布内的“刷新原助理模型”仍提示读取失败。独立右栏缺少普通会话页注册的窗口模型上下文，尚未验证模型调用。
- 内置浏览器在本地 WebView2 页面查找两处同词，回车前进、上一个匹配回退均能移动网页选区。Esc 可关闭查找和撤销地址编辑。新标签页清空查找栏。执行停止加载后，慢页面延迟返回的脚本未执行。

2026-11-29 在真实聊天窗口搜索 `gpui-desktop`，分别用回车和鼠标选中当前分支 `feat/gpui-desktop`。两次均正常收起菜单，窗口可继续操作。重新打开时筛选为空。680 × 620 窗口中，搜索无匹配项时搜索框与“暂无分支”均在窗内，Esc 可关闭。实窗截图位于 `D:/projects/iyw/artifacts/gpui-branch-picker-20261129.png`。

2026-11-28 在本机工作区实窗验证，按路径片段 `APPDATA` 可定位名称不含该词的项目，回车选择后保留欢迎页草稿。Esc 关闭后复开，筛选清空。680px 宽聊天窗口中，搜索无结果时的提示和无文件夹入口都在窗内。实拍位于 `D:/projects/iyw/artifacts/gpui-folder-picker-20261128.png` 和 `gpui-folder-empty-20261128.png`。工作树父子映射按后端模型与调用链核对，尚未在具有父子关系的真实样本上验证。

依赖关系：先完成引用数据模型和编辑器表现，再接项目／技能／插件／知识选择；排队、语音和会话共享必须沿现有后端生命周期实现。每项完成需验证正常、空、失败、取消、切换会话及窄窗口，不另建完整 Web 工作台代替原生。

2026-11-28 在 Windows GPUI 实窗核对了输入框上方的任务方式栏。图标、任务名称和下拉箭头靠左，状态与移除按钮靠右。通过加号菜单插入 `/goal`、替换成 Codex 技能 `$loop`、移除标记，正文均保留。680px 宽窗下两个替换选项均可点击。隔离服务返回 HTTP 409 时恢复任务标记和正文，点击重试成功后显示“指令已发送”。移除运行中标记后服务仍为 `prompting`，取消请求计数为零。切换标签时标记只在所属会话显示，回合结束后消失。截图位于 `D:/projects/iyw/artifacts/gpui-task-rail-aligned-20261128.png` 和 `gpui-task-rail-running-20261128.png`。已通过 Release 离线构建，未运行测试套件，真实 Agent 投递仍待验证。

2026-11-28 在真实 Windows GPUI 窗口中重开“加号 → 技能”，160ms 后读到缓存中的首条结果。680px 宽窗口实测主菜单 192px、右侧子菜单 247px，两者仅在内边距处重叠。桌面宽度下与用户提供的原图以原像素并排对照，保留了真实功能状态与各自的技能库存。对照图位于 `D:/projects/iyw/artifacts/gpui-composer-menu-comparison-20261128.png`。Release 离线构建及差异空白检查通过，未运行测试套件。原版系统滚动条箭头、深色／跨 DPI、出入动效和完整菜单权限流程尚未逐一验收。
