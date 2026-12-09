# GPUI 工作台复原排查（Windows，2026-12-08）

核对范围为本地 `feat/gpui-desktop` 的 `6ee409d05` 加本次工作树。桌面产品版本 0.1.428，GPUI Kit 0.13.0。对照同一工作树的原前端，共枚举 `src/app` 的 38 个页面、`src/components` 的 830 个非测试 TSX 文件。文件数仅用于标出扫描范围。下列判断来自入口分派、实际处理函数、运行时数据或单项实窗验证。原生前端、内嵌网页和正在运行的后端分别记录。

## 完整浏览器

| 用户动作 | GPUI 现状及验收方式 | 对照源码 |
| --- | --- | --- |
| 打开网页、切标签、后退、前进、刷新、页内查找 | 已有侧栏和 WebView。实窗读到新标签、前进后退、刷新、查找、设置、关闭按钮。真实后端的浏览器宿主 WebSocket 握手成功。 | [原工具栏](../../src/components/browser/browser-toolbar.tsx) · [原生工具栏](../../desktop-gpui/src/browser_panel_view.rs) |
| 把浏览器标签弹到独立窗口、停靠回工作台 | 缺浏览器标签宿主迁移。原版独立页面以 detached 模式打开并接管标签。GPUI 对话标签的“移动到新窗口”只处理会话。验收应保留当前网页、登录态和前进后退状态。 | [独立页面](../../src/app/browser/page.tsx) · [原宿主](../../src/components/browser/browser-shell.tsx) · [GPUI 标签](../../desktop-gpui/src/browser_panel.rs) |
| 下载进度、取消、打开、定位下载文件 | 原版下载面板有上述四种操作。GPUI 工具栏没有对应的下载管理入口。系统自身的下载提示仍需按文件类型实测。 | [下载列表](../../src/components/browser/browser-downloads.tsx) · [GPUI 工具栏](../../desktop-gpui/src/browser_panel_view.rs) |
| 选择浏览器内核、启动受管浏览器、查看状态 | 原生常规设置提供显示开关，浏览器正文直接创建系统 WebView。缺原版的引擎设置与运行时状态处理入口。 | [原引擎行](../../src/components/settings/browser-engine-settings-rows.tsx) · [原生设置](../../desktop-gpui/src/settings_general_view.rs) · [实际创建页](../../desktop-gpui/src/browser_page.rs) |
| 网页发送到对话、截图加入输入框、点选元素引用 | 缺浏览器页到目标会话的选取、截图、交付操作。验收需从真实网页选取一个元素，目标会话草稿收到正确引用。 | [原网页操作](../../src/components/browser/browser-page-actions.tsx) · [元素选择](../../src/components/browser/browser-element-picker.tsx) · [原生工具栏](../../desktop-gpui/src/browser_panel_view.rs) |
| 接管、交还受管页面、智能体与用户共享同一标签 | 原版结合宿主、页面声明和标签归属。GPUI 宿主收发标签元数据，旧服务回退到本地手动标签。手动浏览通过不足以验收智能体操作同一页面，需单独验证。 | [原浏览器壳](../../src/components/browser/browser-shell.tsx) · [宿主协议](../../src-tauri/src/browser/gpui_host.rs) · [手动回退](../../desktop-gpui/src/browser_local_tabs.rs) |
| 网页弹窗、文件选择、起始页、网页原生工具 | 原版有统一提示面板、起始页和工具菜单。GPUI 空白标签显示提示文字，缺同等管理界面；系统 WebView 的默认文件选择或对话框行为须按平台再测。 | [原提示面板](../../src/components/browser/browser-prompts.tsx) · [原起始页](../../src/components/browser/browser-start-page.tsx) · [原生页面](../../desktop-gpui/src/browser_panel_view.rs) |

用户截图中的“步骤文字预览”是隔离验证实例，其 HTTP/1.0 模拟服务不能完成 WebSocket 升级。该实例已关闭。生产后台的鉴权回环握手得到 Open。两次检查都没有证明完整浏览器已经复原。

## 输入、剪贴板、工具和消息

| 用户动作 | 结果与复查方法 | 对照源码 |
| --- | --- | --- |
| 输入 `@` 搜文件 | 欢迎提示已有，菜单中也有工作区文件选择。草稿 Change 订阅处理预备会话、已有 token 和侧问，未发现依据光标提取 `@查询` 自动打开文件候选的处理。验收要在句中键入、筛选、选择，再确认发送引用。 | [原文件候选](../../src/components/chat/file-mention-menu.tsx) · [GPUI 草稿](../../desktop-gpui/src/workspace.rs) · [文件选择](../../desktop-gpui/src/project_reference.rs) |
| 输入 `/` 搜技能或指令 | 菜单插入技能、任务模式以及侧问命令已有各自入口。缺原版统一的输入触发候选与键盘选取流程。`#` 技能引用是本次新增入口。 | [原斜杠菜单](../../src/components/chat/slash-command-menu.tsx) · [技能插入](../../desktop-gpui/src/composer_source_menu.rs) · [输入框](../../desktop-gpui/src/composer_field.rs) |
| 粘贴普通文字、复制的文件、纯截图 | 聊天框遇到系统文件列表会调用 attach_paths，文字交给输入框的默认粘贴。应用没有在聊天框处理 ClipboardEntry::Image，因此仅含位图的截图没有与原版同等的附件入口。日志反馈面板另有图片分支。用户图片文件上传和截图粘贴须分开验收。 | [原粘贴行为](../../src/components/chat/message-input.tsx) · [聊天框](../../desktop-gpui/src/composer_field.rs) · [反馈页图片](../../desktop-gpui/src/settings_report_images.rs) |
| 智能体读取剪贴板 | 后端提供 computer_clipboard_read/write，电脑操作设置中另有 clipboardEnabled。开启电脑操作、授予窗口访问和允许读取剪贴板是不同的设置。本次没有抓取用户剪贴板内容。 | [电脑工具分派](../../src-tauri/src/computer/tool_dispatch.rs) · [原生设置](../../desktop-gpui/src/settings_computer_view.rs) |
| 标准协作的结构化提问 | 会话 94 确有两次 Default 模式检查失败和两次空答案。现场独立提问开关为 false，后台日志有两次因 ask-user 关闭而拒绝表单；智能 UI 开关为 true。已用设置接口打开提问并回读。内置 ask_user_question 的工具可见性还取决于启动时能力目录及开关。旧会话不保证热添加工具。 | [宿主能力](../../src-tauri/src/acp/connection.rs) · [表单路由](../../src-tauri/src/acp/deepseek_elicitation.rs) · [工具回执](../../harness/codex/src/acp_agent/interaction_mapping.rs) |
| 选择并提交真实问题卡 | 原生接收 pending_question 并回传 acp_answer_question。隔离实窗选择“一门外语”并提交，服务收到了对应问题 ID、选项和 declined=false。这验证了从窗口到接口的链路。启用后的真实模型完整往返须另验。原版的提问设置组件有读写 API，两端当前用户可到达的设置入口均须核实。 | [原设置组件](../../src/components/settings/ask-question-settings.tsx) · [原生问题卡](../../desktop-gpui/src/chat_question.rs) · [回传](../../desktop-gpui/src/workspace_permission.rs) |
| 回复中的交互卡、图表和控件 | 真实消息中的 iyw-ui panel/stack/button 在 GPUI 被画作代码块。原前端解析围栏，按组件渲染，ask 动作支持编辑和发送。原生历史与实时 Markdown 均缺对应协议渲染。开启提问可以解决工具通道，无法修复已归档的交互围栏。 | [原围栏解析](../../src/lib/intelligent-ui/engine/fence-1.ts) · [原交互](../../src/components/intelligent-ui/ask.tsx) · [历史正文](../../desktop-gpui/src/transcript_view.rs) · [实时正文](../../desktop-gpui/src/live_markdown.rs) |
| 模型主动提供下一句建议 | Web 有 prompt_suggestion 事件消费。原生支持首发、追问、重试和草稿，当前事件和输入框实现未找到等价的建议展示入口。 | [原建议订阅](../../src/hooks/use-native-prompt-suggestion.ts) · [GPUI 事件](../../desktop-gpui/src/workspace_stream.rs) |
| 生成中管理等待发送的消息 | GPUI 有排队策略、回执和失败重试。未找到与原版队列列表逐条编辑、移除等价的控件。 | [原队列](../../src/components/chat/message-queue-display.tsx) · [GPUI 投递](../../desktop-gpui/src/composer_delivery.rs) |
| 在分屏间拖动会话 | 已有独立会话窗口、合并和平铺。标签 drop 调用当前组 reorder_tab，跨组拖拽移动与焦点、草稿交接需补齐。 | [标签处理](../../desktop-gpui/src/workspace_tab_bar.rs) · [分屏](../../desktop-gpui/src/conversation_panes.rs) |
| 会话导出、收藏互通 | Markdown/HTML 导出已有，原版还包含结构化元信息、用量统计及长图导出，原生实现需逐项对照。Web 收藏使用带服务地址的 localStorage，原生单独持久化，旧收藏迁移或跨端同步未验证。 | [原导出](../../src/lib/export-conversation.ts) · [GPUI 导出](../../desktop-gpui/src/session_action_data.rs) · [原收藏](../../src/components/conversations/use-conversation-favorite.ts) |

## 工作台、文件和设置

| 入口 | 差异或待验收行为 | 依据 |
| --- | --- | --- |
| Git 操作 | 分支切换已有。提交、推送、stash 和三栏合并有独立原页面，未在 GPUI 主窗口分派找到对应独立窗口。要从已打开的项目走到差异、冲突编辑和操作回执。 | [原提交](../../src/app/commit/page.tsx) · [原合并](../../src/app/merge/page.tsx) · [原生分支](../../desktop-gpui/src/conversation_branch_switch.rs) |
| 定时任务 | 列表、详情、执行记录和打开会话已有。原历史行可打开该次运行的成果；原生记录表未找到对应成果行。任务编辑仍用普通 Textarea，结构化引用编辑能力需核对。 | [原运行记录](../../src/components/automations/automation-history-rows.tsx) · [GPUI 记录](../../desktop-gpui/src/automation_history_table.rs) · [GPUI 编辑](../../desktop-gpui/src/automation_editor_view.rs) |
| 更新和任务恢复 | 下载、验签和启动安装程序已有。原版支持等任务完成、取消等待、强制更新后恢复、恢复失败重试。原生更新窗口只有检查、下载和安装入口。 | [原任务操作](../../src/components/layout/title-bar-update-tasks.tsx) · [GPUI 更新](../../desktop-gpui/src/update_dialog_view.rs) |
| 环境检测与修复 | 新桌面进页自动检测，实窗出现 Node.js、Git、uv 和就绪状态。原前端订阅 bootstrap-init 的组件、阶段和百分比，原生修复过程显示忙状态及最终结果，未接同等进度事件。 | [原状态](../../src/components/settings/runtime-environment-status.tsx) · [原生状态](../../desktop-gpui/src/runtime_environment.rs) |
| 常规与宿主设置 | 已有本地浏览器可见性、渲染、多智能体和技能偏好。原前端的本机开机自启等受宿主条件控制，GPUI 常规页缺对应入口；检查时须用真实本机宿主。 | [原常规](../../src/components/settings/general-settings.tsx) · [原自启](../../src/components/settings/autostart-settings-section.tsx) · [GPUI 常规](../../desktop-gpui/src/settings_general_view.rs) |
| 成果、文件和右侧面板 | 资源区、知识库、成果预览、工作区目录、复制文件及发送到对话均有原生路径；辅助面板/成果列表还委托内嵌网页。HTML、音视频、Office、插件画布使用网页内核属于已知内容边界。验收应从搜索、资源区、回复卡片和右侧面板分别打开同一文件。 | [回复成果](../../desktop-gpui/src/reply_artifact_view.rs) · [操作菜单](../../desktop-gpui/src/artifact_operation_menu.rs) · [会话工具](../../desktop-gpui/src/conversation_tools.rs) · [内嵌面板](../../src/components/layout/native-conversation-tools.tsx) |
| 能力市场、技能和插件 | 市场主页面复用内嵌 Web，首屏和分区有按需加载。多选插件、收起恢复和执行区行为有历史实窗记录。正式插件缺凭据、冷启动、失网恢复、版本变化后的状态须按插件实测。 | [原生入口](../../desktop-gpui/src/workspace_pages.rs) · [市场](../../src/components/skills/skill-market-page.tsx) · [历史记录](2026-12-05-workspace-checkpoint.md) |
| 电脑操作 | 实际后台已启用，本机设置开关可点击并回读 true。Windows 窗口共享、屏幕标记、紧急停止、剪贴板授权需在有授权的专用目标上分别验收。未以切换一个开关替代这些检查。 | [本机服务](../../src-tauri/src/computer/bootstrap.rs) · [原生权限入口](../../desktop-gpui/src/settings_computer_view.rs) |
| 跨平台媒体与编辑 | Windows 图片旋转、预览及导出有实现；其他平台在部分旋转/导出分支直接返回不支持。Windows 实测不能推广至 macOS/Linux。 | [图片保存](../../desktop-gpui/src/message_image_save.rs) · [编辑导出](../../desktop-gpui/src/image_edit_export.rs) |

## 页面覆盖表

| 原页面或页面组 | 桌面对应入口及验证范围 |
| --- | --- |
| `/`、`/workspace`、`/workspace/panel` | 欢迎页、会话、工作台和辅助面板。主导航、深链接和嵌入页面是不同入口，完整键盘/无障碍及全部窗口宽度待验。 |
| `/browser`、`/commit`、`/push`、`/stash`、`/merge` | 完整浏览器与 Git 详情见上表。 |
| `/login`、`/share` | 有原生账户、扫码和会话分享路径。此前已验证用户扫码与业务页面；鉴权过期、会话恢复、公共分享和转发目标需独立账号验收。 |
| `/computer-indicator`、`/computer-marker` | 原生桌面连接宿主的电脑服务；待实测录屏指示、停止、标记与权限撤销。 |
| `/native-market`、`/plugin-window` | 市场与插件内容复用网页。插件独立窗使用异步开窗，需复查关闭/取消与并发打开。 |
| `/settings` 及 appearance、general、agents、skills、quick-messages、shortcuts、user-memory、chat-channels、performance、usage、system、runtime-environment | 对应可见导航的 12 个正文均已有 GPUI 分派。旧报告中“8 个设置正文都是网页”的结论已失效。真实渠道收发、多空间切换、系统备份恢复、后台更新任务中断等仍需端到端验收。 |
| settings 下的 experts、office-tools、internet-tools、codex-native、computer-use | 按原设置导航归入技能包标签。检查各标签与保存的设置，不把别名重复计为缺失页面。 |
| settings 下的 model-providers、web-service、mcp、connectors、logs、version-control | 前两条原路由分别复用常规和外观；mcp 与 connectors 指向连接器设置。独立可见性、版本控制与日志的原开关条件见设置壳。日志报告与完整日志浏览是不同操作。 |

## 实测与限制

- 在实际欢迎输入框分别键入 `@` 和 `/`，字符写入成功，未观察到文件或指令候选控件。新增的 `#` 使用当前智能体和工作区的技能目录，支持本地名称/ID 筛选和标签插入。实测 33 项技能，目录接口单次耗时约 1.49 秒；预载完成后输入 `#` 到候选出现约 39 毫秒，输入 `data` 到筛选完成约 25 毫秒。实窗验证鼠标选取、Tab 选取和移除。数字含 Windows 可访问性读取时间，冷启动仍取决于目录接口。
- 电脑操作总开关回读为开启，独立的剪贴板授权回读为关闭。未读取剪贴板内容。模拟服务上的浏览器 HTTP 版本错误不能推广到实际服务。
- 可达性附表额外从 Next 页面和 layout 遍历静态 import、export 和字符串动态 import，830 个组件中 723 个可沿这些语法找到。290 个命令中有 41 个只从本次图未到达的调用位置找到。这个口径不覆盖运行时拼接模块、构建开关和动态宿主桥。

附表从原页面、组件及 Hook 内对 `@/lib/api` 的具名函数调用反查其静态 RPC 名称，再查找 GPUI 源码中的同名字符串。共得到 290 个命令，其中 130 个能在 GPUI 找到同名字符串，160 个需要继续核对网页委托、动态分派或缺失入口。表中保留两端文件及行号。动态命令、平台 API、事件订阅、纯前端交互不在该扫描口径中。[逐命令核对表](2026-12-08-command-coverage.csv)

值得优先复查的操作包括排队输入的改写、删除、重排及强制投递，自动化已读标记，渠道事件 Webhook 和过滤器，自定义模型提供商的管理，以及提交、远程和合并命令。终端输入和辅助面板文件操作有网页委托，应沿宿主消息继续验证。可从附表中的原入口定位到各项，不宜按命令差额直接统计缺失功能数。

| 附表中容易误判的功能组 | 复查结果及验收入口 |
| --- | --- |
| 项目命令与工作树 | 原命令菜单可从 package.json 导入、添加、删除、排序项目命令。原生实现能发起项目终端请求；对应命令管理入口、远程仓库 URL 管理、新增工作树及冲突继续/中止需分别补或验证。[原项目命令](../../src/components/layout/command-dropdown.tsx) · [原生终端入口](../../desktop-gpui/src/project_terminal.rs) |
| 智能体安装与高级配置 | 原生已有注册表、安装、版本选择与自检。设备码登录、提供商增删改、部分智能体专属配置、迁移存储目录与 reconcile 诊断使用另一组原前端接口。应分别在支持这些操作的智能体上检查；不能据已安装列表推断其配置页也完整。[原设置](../../src/components/settings/acp-agent-settings.tsx) · [原生设置](../../desktop-gpui/src/settings_agents.rs) |
| 自动化角标 | 原列表进入时有 automation_mark_seen。原生页面读取任务、文件夹、渠道和运行历史，未找到清除同类已读标记的调用。[原工作区](../../src/components/automations/use-automation-workspace.ts) · [原生查询](../../desktop-gpui/src/automation_page.rs) |
| 工作区文件树、终端和编辑器 | 文件预览和编辑是两个入口。原辅助面板包含新建、改名、删除、终端写入和窗口大小同步。独立的“工作区文件”弹窗以选择/预览为主；辅助网页能接到宿主打开终端的消息，终端进程端到端仍需实际 PTY 验收。[辅助面板](../../src/components/layout/native-conversation-tools.tsx) · [原生目录](../../desktop-gpui/src/conversation_directory_view.rs) |
| 渠道的设置边界 | 原仓库还有命令前缀、自然语言路由、事件过滤、Webhook 和消息语言的组件。这版原设置首页直接渲染 ChannelListTab；这些旧组件是否有可达产品入口应先验证。未把孤立的旧组件列为已确认遗漏。[原入口](../../src/components/settings/chat-channel-settings.tsx) · [原生渠道](../../desktop-gpui/src/settings_channels.rs) |
| 账户、日志和服务入口 | 原日志有按文件读取和日志等级设置，账户集成有 token 校验、更新和移除。部分路由有本机条件或导航开关。须按入口及权限验证，不能用“可提交日志报告”替代“可以查看完整日志”。[原日志设置](../../src/app/settings/logs/page.tsx) · [设置分派](../../desktop-gpui/src/settings_content.rs) |
| 技能定义与市场 | 市场下载和技能启用、编辑定义、读取内容、删除、接管库存是不同操作。附表列出原设置的 acp_read/save/delete_agent_skill、skill_take_over 等来源，原生侧还需按已安装技能及其权限逐项核对。[原技能设置](../../src/components/settings/skills-settings.tsx) · [库存 Hook](../../src/hooks/use-skill-inventory.ts) |

- 工作台主程序和实际接入的后台各自有版本。具备后端命令但找不到前端触发控件，或仅有一个同名控件，均不足以通过端到端验收。当前报告没有对 830 个组件逐个实窗验收。
- 之前已核实第 87 号会话的三份报告登记和实窗卡片、整轮收纳、设置抽屉、返回箭头及已完成状态。资源区、分享和多个设置正文已有后续改动，未将 12 月 2 日的旧缺项原样计入。
- 生产后台连接及提问开关实测过。隔离实例的选项回传和真实模型对话是两种证据。涉及删除、支付、更新安装、真实消息发送、宿主屏幕输入、用户剪贴板内容的操作未作为批量审计探针执行。
- 像素级全量对照、低配机长期峰值、动态缩放、断网、授权撤回、安装版重启恢复仍需单独验收；没有据此给出产品复原百分比。

页面分派依据见 [原设置导航](../../src/components/settings/settings-shell.tsx)、[原生设置分派](../../desktop-gpui/src/workspace_settings.rs)、[窗口入口](../../desktop-gpui/src/main.rs) 和 [历史迁移记录](screen-parity.md)。
