# 0.1.368 GPUI 复原遗漏核对

2026-12-01 已接续实现 01、02、04、05、06、07、12 的一批改动。下表保留本次审计时的差异依据，最新实现与验证范围见[接续记录](2026-12-01-parity-followup.md)。12 已根据当前原前端纠正为余额提示差异，缓存余额不作为客户端发送阻断条件。

核对基点：`634a42403`，已包含 GitHub `main` 的 `28a56628d` 与 GitLab `master` 的 `3976a79f6`。用户要求继续查找未复原与遗漏项。

本轮按原前端入口、数据解析、事件处理和 GPUI 渲染调用链核对。使用 CodeGraph 定位并回到当前文件复查，不仅依赖历史待办；下表的“确认缺项”表示源码存在明确差异，不表示本轮已逐项制造真实故障或完成全部界面实测。

## 核对结果

确认存在以下 16 类缺项。排在前面的项目优先补齐：它们影响回复状态判断、已承诺的插件使用及输入操作。原生工作台仍不能标记为完整复原。

| 编号 | 遗漏与影响 | 原版依据 | 当前实现依据与验收条件 |
| --- | --- | --- | --- |
| 01 | **回复结束状态缺失。** 停止或中断的回复没有等价的原生终态展示，可能被标为“已完成”。 | [turn-completion.ts](../../src/lib/turn-completion.ts) 区分 completed、stopped、interrupted；[assistant-turn-completion.tsx](../../src/components/message/assistant-turn-completion.tsx) 有中断／停止说明及继续操作。 | [transcript_source.rs](../../desktop-gpui/src/transcript_source.rs) 的 Record 不保存这些终态；[transcript_timeline.rs](../../desktop-gpui/src/transcript_timeline.rs) 第 173、184 行统一生成完成标签／文案。应覆盖正常结束、用户停止、流断开、历史回读，不能由“没有继续输出”推断成功。 |
| 02 | **失败原因、重试倒计时和诊断未对齐。** 当前有基础失败提示及“正在重试”，但缺实际原因、次数、下一次时间、主机／网络诊断。 | [conversation-request-status.tsx](../../src/components/chat/conversation-request-status.tsx)、[model-network-status.tsx](../../src/components/chat/model-network-status.tsx)、[request-host-diagnostics.ts](../../src/lib/request-host-diagnostics.ts)。 | [chat_failure.rs](../../desktop-gpui/src/chat_failure.rs) 第 27 行仍以关键词归类，多数英文错误被简化；[working_mark.rs](../../desktop-gpui/src/working_mark.rs) 第 11 行只判断 retrying_since。验收需覆盖余额、鉴权、限流、网络、中断，读取实际 retry_attempt/retry_at，避免把非网络错误误报为网络故障。 |
| 03 | **消息内插件和专用交互内容未复原。** 右栏插件已可打开，但工具返回的插件页面、交互 HTML、目标／委托等专用内容仍没有等价的消息渲染入口。智能 UI 设置开关不等于消息内容已接入。 | [content-parts-renderer.tsx](../../src/components/message/content-parts-renderer.tsx) 分派 plugin-app、goal-run、delegation-status-group、plan，并使用 InteractiveHtmlResult／AssistantUiText。 | [live_reply.rs](../../desktop-gpui/src/live_reply.rs) 第 85 行只分派文本、思考、工具引用；[transcript_source.rs](../../desktop-gpui/src/transcript_source.rs) 第 71 行分派文本、图片与通用工具行。需验证实时／历史都能按实例渲染、交互和释放，而非只显示工具文本。 |
| 04 | **插件窄右栏适配未完成。** 默认右栏已修复，但编辑区仍可能被裁切或需要横向滚动。 | Craft 移植的[紧凑布局](../../plugins/craft-ports/storage-client/compact.mjs) 按小于 640px 的视口切换工具栏／面板。 | [plugin-panel-frame.tsx](../../src/components/layout/plugin-panel-frame.tsx) 第 198 行仍为编辑器设置 min-w-[48rem]；此前实窗宽度为 319px。需核对宿主宽度与插件紧凑模式如何配合，验证菜单、画布、保存／导出在窄栏可达；不能再次靠自动全屏处理。 |
| 05 | **插件技能引用没有同步主分支的新语义。** 原生会激活技能，但提示词仍只有插件名称，没有明确的技能引用列表。 | [plugin-prompt.ts](../../src/lib/plugin-prompt.ts) 根据 skillIds 注入 `$技能` 或 `/技能`；[use-composer-plugin-selection.ts](../../src/components/chat/use-composer-plugin-selection.ts) 和[plugin-send-preparation.ts](../../src/lib/plugin-send-preparation.ts) 保留技能 ID。 | [composer_plugin.rs](../../desktop-gpui/src/composer_plugin.rs) 的 Plugin 仅存 ID、slug、版本、名称，instruction 第 21 行仍为泛化文本；[composer_plugin_skills.rs](../../desktop-gpui/src/composer_plugin_skills.rs) 只完成激活回读。需验证首次发送、运行中追加、切智能体和技能版本变化；不应推断“已激活”必然等于“此次显式引用”。 |
| 06 | **模型展示分组仍是旧规则。** 后台指定 display_group 的分组与顺序没有进入 GPUI 模型结构。 | [gateway-model-parser.ts](../../src/lib/gateway-model-parser.ts) 解析 display_group；[model-config-groups.ts](../../src/lib/model-config-groups.ts) 优先使用显式分组。 | [selector_data.rs](../../desktop-gpui/src/selector_data.rs) 第 45 行的 Model 没有该字段；[model_picker_groups.rs](../../desktop-gpui/src/model_picker_groups.rs) 第 10 行仍按模型 ID 的斜杠前缀分组。需核对分组顺序、未分组模型、搜索和键盘定位。 |
| 07 | **新增项目入口与新会话目录继承仍是旧交互。** 在项目会话中点新建，原生仍强制切无文件夹模式。 | [use-new-project.ts](../../src/components/layout/use-new-project.ts) 统一添加项目，并在当前项目／工作树下新建会话，使用 inheritFromActive。 | [sidebar.rs](../../desktop-gpui/src/sidebar.rs) 第 19 行 begin_chat 设置 independent=true，仍分别提供“新建项目”和“选择文件夹”；[project_dialog.rs](../../desktop-gpui/src/project_dialog.rs) 还是名称＋父目录创建流程。需验当前项目、工作树、独立对话、取消选择与草稿继承。 |
| 08 | **消息队列只有投递，缺少管理界面。** 已提交但未消费的消息缺查看、删除、重排、重试和立即发送入口。 | [agent-input-queue-control.tsx](../../src/components/chat/agent-input-queue-control.tsx) 提供 onDelete/onRetry/onReorder/onForceThrough/onSendNow；[message-queue-display.tsx](../../src/components/chat/message-queue-display.tsx) 支持编辑。 | [composer_delivery.rs](../../desktop-gpui/src/composer_delivery.rs) 只保存发送策略、调用 submit_agent_input，并显示结果；sync 只读 available_commands。应从权威快照恢复队列并闭环这些动作，而非仅保留“智能／打断／排队”选项。 |
| 09 | **录音转写入口与流程未接。** 包括部分结果、自动发送、取消和麦克风错误。 | [message-input.tsx](../../src/components/chat/message-input.tsx) 挂载 RealtimeVoiceButton 和 VoiceErrorDialog。 | [composer_toolbar.rs](../../desktop-gpui/src/composer_toolbar.rs) 第 5 行没有语音控件；原生模块中未找到对应录音／转写路径。需从实际按键录入到草稿／发送完成验收。 |
| 10 | **图片粘贴和编辑态附件表现未齐。** 文件路径粘贴／上传存在，剪贴板图片字节与图片附件的缩略图、重试、预览仍缺对应路径。 | [rich-composer.tsx](../../src/components/chat/composer/rich-composer.tsx) 有 image-attachment 节点及粘贴接入；[message-input.tsx](../../src/components/chat/message-input.tsx) 管理图片上传状态。 | [composer_field.rs](../../desktop-gpui/src/composer_field.rs) 第 144 行仅提取 ClipboardEntry::ExternalPaths；[attachment_badge.rs](../../desktop-gpui/src/attachment_badge.rs) 第 9 行统一渲染文件图标和名称。不能把“复制图片文件路径”和“截图 Ctrl+V”视为同一验收。 |
| 11 | **自定义发送快捷键未接原生输入框。** 设置页能展示快捷键，不代表 GPUI 会使用该配置。 | [use-shortcut-settings.ts](../../src/hooks/use-shortcut-settings.ts) 从存储及更新事件读取设置；[message-input.tsx](../../src/components/chat/message-input.tsx) 第 4673 行传入 shortcuts.send_message。 | [composer_field.rs](../../desktop-gpui/src/composer_field.rs) 第 52 行固定普通 Enter 发送，没有读取这些设置。应验证自定义组合键、IME 选词、换行、窗口焦点与设置即时生效。 |
| 12 | **输入区余额提示未对齐。** 原生账户能显示余额，输入条尚缺原版的余额不足提示。 | [account-points-status.tsx](../../src/components/account/account-points-status.tsx)、[use-account-request-guard.ts](../../src/components/account/use-account-request-guard.ts) 明确缓存余额用于展示，消费准入由后端检查。 | [composer_toolbar.rs](../../desktop-gpui/src/composer_toolbar.rs) 无提示；[service.rs](../../desktop-gpui/src/service.rs) 的 require_account 已检查登录和空间。应补原生反馈，并遵循原版消费准入路径。 |
| 13 | **会话分享入口缺失。** 已有“共享电脑”是另一项功能，不能代替对话分享。 | [conversation-task-toolbar.tsx](../../src/components/chat/conversation-task-toolbar.tsx) 包含 ConversationShareButton；[conversation-share-panel.tsx](../../src/components/share/conversation-share-panel.tsx) 提供分享流程。 | [conversation_layout.rs](../../desktop-gpui/src/conversation_layout.rs) 第 19 行标题栏仅有标题和侧问按钮。应补会话选择／生成分享／取消／错误恢复。 |
| 14 | **会话分屏、跨组拖放与会话独立窗口缺失。** 插件独立窗口已经实现，不等于会话标签也支持分离。 | [tab-bar-split-controls.tsx](../../src/components/tabs/tab-bar-split-controls.tsx)、[tab-item.tsx](../../src/components/tabs/tab-item.tsx)。 | [workspace_tab_bar.rs](../../desktop-gpui/src/workspace_tab_bar.rs) 只覆盖同组排序和关闭；[workspace_tabs.rs](../../desktop-gpui/src/workspace_tabs.rs) 单组且固定 8 标签。需验共享会话、草稿、后台任务、跨窗口接管及关闭生命周期。 |
| 15 | **浏览器高级能力未齐。** 基础地址栏、标签和查找已有；浏览器页签独立窗口、下载列表及完整引擎切换没有对应原生入口。 | [browser-toolbar.tsx](../../src/components/browser/browser-toolbar.tsx)、[browser-downloads.tsx](../../src/components/browser/browser-downloads.tsx)、[browser-tab-strip.tsx](../../src/components/browser/browser-tab-strip.tsx)。 | [browser_panel_view.rs](../../desktop-gpui/src/browser_panel_view.rs) 仅基础控件；[browser_page.rs](../../desktop-gpui/src/browser_page.rs) 创建 WebView。不能据此断言所有原生下载都失败，但产品下载管理界面确实缺失。引擎／Agent 控制权与下载回收需单独验收。 |
| 16 | **通用设置部分桌面选项在 GPUI 中不可达。** 开机启动、保持唤醒、静默更新仍依赖 Tauri 环境判断。 | [general-settings.tsx](../../src/components/settings/general-settings.tsx) 第 241 行仍用 localDesktop 控制三个选项；[platform.ts](../../src/lib/platform.ts) 的 isLocalDesktop 依赖 Tauri 环境。 | [workspace_settings.rs](../../desktop-gpui/src/workspace_settings.rs) 的 general 分支使用嵌入 Web 页；目前仅浏览器设置加入 nativeBrowserView 例外。需要按现有宿主接口补原生可用路径，不能简单伪装成 Tauri。 |

## 已实现但仍未完整验证

这些项目不列为“没做”：

- **插件标签重开、默认右栏、插件拖出独立窗口**已有实现及 PhotoCraft / PdfCraft 实窗记录。仍缺真实作品保存／导出、更多插件、跨屏／DPI、模型生成及网络失败的完整核验。未保存作品不会自动跨窗口恢复。
- **连接器开关**已接读取、按 revision 保存、迁移确认、重新加载和重连；真实 OAuth／CLI 登录、撤权、跨智能体和任务中切换仍需验。不能把它列为“仍是选择列表”。
- **知识库**已接目录、检索选择、引用 token 和发送块；真实 Agent 检索、大目录与账户切换仍需验证。
- **侧问、任务方式条、消息追加**已有实现和部分实窗记录；真实活动连接中的停止、继续、追加回答及队列恢复尚需覆盖。
- **分支选择**已经可搜索、选择并进入工作树切换流程；其他分支的实际检出、脏工作区和跨工作树导航未完整验收。
- **系统与性能验收**仍缺低内存设备、长时间运行和资源回收；跨 DPI、深色、键盘／读屏、减少动效、动画逐帧的记录不能由单机截图替代。

## 后续顺序与验收

1. **回复状态和诊断** → 用正常、停止、中断、限流和余额失败样本核对，不把失败写成完成，不丢草稿与旧消息。
2. **插件和消息内容** → 保持默认右栏，完成窄栏操作；覆盖消息内插件与实时／历史交互内容；同步显式技能引用。
3. **输入操作** → 队列管理、图片粘贴、自定义快捷键、余额提示，再接语音完整流程。
4. **主分支新交互** → 后台模型分组顺序、新会话目录／工作树继承与统一项目入口。
5. **多窗口与桌面设置** → 会话分享／分屏／分离、浏览器下载和宿主设置；保留同一后台会话生命周期。

## 本轮边界与检查

- 仅做源码与历史验证证据审查，并更新文档；未修改应用功能，未新增或运行测试，未发布或推送。
- 本清单覆盖本轮实际阅读的入口，不声称已穷尽每个设置页、预览格式和工具卡片。
- 最新主分支源码被合入，只表示共享后端／Web 前端已同步；GPUI 仍需逐项接入与实窗核对。
