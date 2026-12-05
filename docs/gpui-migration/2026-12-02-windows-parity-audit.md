# Windows 工作台迁移核查 · 2026-12-02

基点为 `feat/gpui-desktop` 的 `0dd750eb9` 加当前未提交改动，桌面版本 0.1.416。此次核对 Windows 工作台的可达入口、文件分派、操作和数据流。实窗检查使用单独的 GPUI 窗口，通过 Windows 辅助功能树识别嵌入的 Chrome 文档。外观是否相似无法证明正文使用哪种技术。

## 从哪里打开文件会影响结果

| 类型 | 会话内“工作区文件” | 回复底部“本轮成果” | 已知差异 |
| --- | --- | --- | --- |
| PDF | 原生连续页面 | 原生连续页面 | 滚动、跳页、缩放和成果全屏已有实窗记录。页面为位图，缺可选择和复制的文字层。原版预览工具栏也未发现独立搜索按钮。 |
| HTML / HTM | 浏览器绘制文档，GPUI 外框 | 同左 | 独立来源读取本地资源。打开和下载新窗口、表单及外部导航策略和原浏览器沙箱存在差别。 |
| 含 HTML 的 ZIP | 识别包内页面 | 识别包内页面 | 同一份 ACE ZIP 从底部可读，从会话“成果”列表实窗显示“无法预览此文件”。普通 ZIP、RAR、7z 没有通用压缩包浏览器，原版也没有统一的压缩包查看器。 |
| TXT、代码、JSON | 原生只读文本 | 原生只读文本 | 有 2 MiB 截断提示。已有 JSON 全文核对。工作区代码编辑、保存、差异比较属于其他入口。 |
| Markdown | 原生正文 | 原生正文 | 标题、段落和列表可读，原版的目录跳转、缩放和工作区相对图片解析仍有差距。 |
| CSV / TSV | 原生表格 | 原生表格 | 共享分隔符解析、固定表头、虚拟行和截断提示。CSV 已见实窗，TSV、跨行复制、长单元格的逐项验收待做。 |
| PNG、JPEG、GIF、WebP、SVG、BMP、ICO | 嵌入原网页的图片预览 | 基础图片展示 | 回复中的成果图片缺少原查看器的缩放、旋转、编辑和成果间导航。聊天消息图片另有原生编辑器，尚未复用到这些成果卡。 |
| DOCX、XLSX、PPTX | 通过网页调用 OfficeCLI | 无内嵌正文，仅文件操作 | 原生端缺打开、续租、异常恢复和关闭释放的完整入口。DOC、XLS、PPT 也不在原版**本地** Office 白名单。 |
| 视频、音频 | 嵌入原网页播放器 | 无内嵌播放器 | 视频含 MP4、WebM、MOV、M4V、OGV、MKV，音频含 MP3、WAV、OGG、M4A、AAC、FLAC、OPUS。 |
| GLB / GLTF | 嵌入原网页模型查看器 | 无 3D 查看器 | 原生端缺模型与关联资源加载、视角控制和动画播放入口。 |
| 目录型成果、远程 URL 成果 | 工作区目录可展开 | 缺目录浏览和按 URL 类型分派 | 原前端可在成果目录中选文件，远程 Markdown、PDF、图片、音视频、3D 和普通链接各有分支。原生下载走本地文件复制，不能据此算已支持 URL 下载。 |

另外两个常用入口是全局搜索的成果结果和会话里的“成果”按钮。搜索结果的 `.txt` 文件已走原生文本预览，其他搜索成果和会话成果列表仍挂载网页正文。实窗中同一会话的底部 PDF 是原生页面，“成果”列表含 Chrome 文档。独立传文件参数的预览工具另有 512 KiB 上限，只接受文本、Markdown、CSV/TSV 和静态 HTML。

入口依据：[工作区文件分派](../../desktop-gpui/src/conversation_directory.rs)、[底部成果分派](../../desktop-gpui/src/reply_artifact_actions.rs)、[搜索成果](../../desktop-gpui/src/artifact_dialog.rs)、[独立文件入口](../../desktop-gpui/src/preview.rs)、[原版工作区加载器](../../src/components/message/workspace-file-preview-loader.ts)、[原版成果加载器](../../src/components/layout/task-artifact-preview-loader.ts)。

## 仍使用网页的产品界面

| 入口 | 当前实现 |
| --- | --- |
| 左侧工作台 | 实窗打开四个一级入口。定时任务与知识库使用 GPUI，能力市场和资源区仍有 Chrome 文档。账户和输入栏的连接器、插件市场也走市场网页。 |
| 独立设置窗口 | 导航与外框原生。12 个可见栏目已逐项实窗核对。外观（含显示、侧栏和字体控制）、快捷消息、性能监控、运行环境这 4 个正文原生。常规、智能体、技能包、快捷键、用户记忆、消息渠道、用量、系统这 8 个正文使用网页。 |
| 会话工具与辅助面板 | “任务成果”的列表、筛选、分页及其中的预览仍用网页。右栏的总览、文件树、成果列表、终端与文件编辑详情也用网页。修好弹窗四角只解决裁剪问题。 |
| 浏览器、插件与 HTML 内容 | 浏览器工具栏和标签为 GPUI，浏览器页面和插件画布使用浏览器内核。HTML 文件内容也使用隔离浏览器。市场、插件列表及辅助面板的导航目前仍与插件画布共用网页，是另外的迁移工作。 |
| Git 与文件编辑 | 原生分支列表和切换、权限弹窗的差异预览已有对应代码。原版的提交、推送、暂存、三栏合并与完整文件编辑器未找到等价的 GPUI 产品入口。 |

设置按实际可见导航计数。原前端的日志、版本控制入口受关闭的开关控制，部分独立 URL 复用或预选另一个页面，不能把静态路由总数当成应出现的导航项数。

入口依据：[工作台](../../desktop-gpui/src/workspace_pages.rs)、[设置正文分派](../../desktop-gpui/src/workspace_settings.rs)、[原设置导航](../../src/components/settings/settings-shell.tsx)、[辅助面板正文](../../src/components/layout/native-conversation-tools.tsx)、[分支切换](../../desktop-gpui/src/conversation_branch_switch.rs)、[原三栏合并](../../src/components/merge/three-pane-merge-editor.tsx)。

## 已有界面中的功能缺口

| 用户操作 | 已确认的差异 | 对照 |
| --- | --- | --- |
| 添加 PDF、Office 等普通附件 | 新主线按模型和上下文调用文件准备接口，返回文件 ID 时插入 Fusion 文件引用。GPUI 普通附件走上传接口并把本地路径写入提示词，远程模型接收文件的行为不等价。 | [原附件](../../src/components/chat/use-conversation-file-upload.ts)、[原生附件](../../desktop-gpui/src/attachment.rs) |
| 查看新生成的本轮成果 | 原版可按登记消息 ID、成果 ID 和路径匹配，并显示图片生成中状态。原生回复卡按已登记 ID 或历史消息键匹配，缺少按路径兜底和等价的生成中展示。部分回执或较早历史有漏卡风险。 | [原版成果关联](../../src/components/message/current-reply-artifacts.tsx)、[原生回执](../../desktop-gpui/src/reply_artifact_registration.rs)、[卡片筛选](../../desktop-gpui/src/reply_artifact_view.rs) |
| 操作成果文件 | 原生底部预览有默认应用打开、定位、下载、复制路径及应用内全屏。原版按条件还有复制文件或名称、选择应用、在工作区打开、发到对话和系统全屏。 | [原菜单](../../src/components/layout/task-artifact-menu.tsx)、[原版标题栏](../../src/components/layout/task-artifact-preview-header.tsx)、[原生菜单](../../desktop-gpui/src/reply_artifact_menu.rs) |
| 管理等待发送的消息 | 原生已接追加、投递回执及部分重试。缺少原版队列列表的编辑、删除、重排、立即发送等完整操作。 | [原队列](../../src/components/chat/message-queue-display.tsx)、[原生投递](../../desktop-gpui/src/composer_delivery.rs) |
| 语音、粘贴截图、发送快捷键 | 原版有录音转写和错误重试，发送键读取用户设置。GPUI 未找到录音按钮，粘贴附件只处理文件路径，原生输入初始化为 Enter 提交。 | [原版输入](../../src/components/chat/message-input.tsx)、[GPUI 粘贴](../../desktop-gpui/src/composer_field.rs)、[输入初始化](../../desktop-gpui/src/workspace.rs) |
| 查看消息内特殊内容 | 历史和实时消息已按 `iyw-claw.plugin-app.instanceId` 嵌入插件画布，关联工具回执由画布消费。目标、委托状态、常规交互 HTML 和子线程仍需逐项核查。 | [原消息分派](../../src/components/message/content-parts-renderer.tsx)、[原生历史](../../desktop-gpui/src/transcript_source.rs)、[原生实时](../../desktop-gpui/src/live_reply.rs) |
| 恢复收藏、查找、分享和导出会话 | 原生收藏会显示并持久化。Web 收藏保存在带服务地址的 localStorage，GPUI 读取独立 JSON，未找到原收藏迁移或双向同步。原生查找有分页，缺命中片段高亮。Markdown/HTML 导出缺原版统计和结构化布局。会话分享未找到等价原生入口。 | [原收藏](../../src/components/conversations/use-conversation-favorite.ts)、[GPUI 收藏](../../desktop-gpui/src/sidebar_session_menu.rs)、[原生导出](../../desktop-gpui/src/session_action_data.rs)、[原导出](../../src/lib/export-conversation.ts) |
| 查看自动化运行结果、编辑任务 | 原生列表、详情、计划、运行记录和“查看会话”已接通。原版历史行可直接展示此次成果，GPUI 表格缺此栏。编辑任务提示为文本框，未见原版结构化引用编辑。真实保存、执行、补跑和通知送达仍需业务验收。 | [原历史行](../../src/components/automations/automation-history-rows.tsx)、[GPUI 历史](../../desktop-gpui/src/automation_history_table.rs)、[GPUI 编辑器](../../desktop-gpui/src/automation_editor_view.rs) |
| 在分屏间移动会话 | 原生已有分屏、平铺、合并和“移动到新窗口”。标签 drop 回调执行当前组排序，尚缺等价的跨组拖放；活动任务的窗口接管待实测。 | [窗口迁移](../../desktop-gpui/src/conversation_panes.rs)、[标签操作](../../desktop-gpui/src/workspace_tab_bar.rs) |
| 浏览器高级操作、桌面常规设置 | 浏览器已有手动标签、地址栏、页内查找。未找到原下载列表和浏览器标签独立窗口的原生入口。开机启动、保持唤醒、静默更新受网页的本地桌面条件限制。 | [原下载列表](../../src/components/browser/browser-downloads.tsx)、[原生工具栏](../../desktop-gpui/src/browser_panel_view.rs)、[常规设置](../../src/components/settings/general-settings.tsx) |

## 验证范围

本次实际打开了四个工作台入口、全部可见设置栏目以及同一会话中的两种成果入口，并复查了 ACE 报告。源码结论以当前前端和 Rust 分派为依据。逐项动效、跨平台表现、真实队列投递、写入和后台任务不在此次实测范围。OpenFilm 的后端入口已实现，运行中的旧后端缺 appKey，正式数据上的 Studio 启动仍待验收。

## 插件草稿与消息画布

欢迎页按后端目录的 appKey 打开应用。独立草稿的面板和首发消息共用后端申请的工作目录，绑定后保留原面板与标签 ID。市场名和图标用于会话标签，应用名用于面板标题。助手行与输入区读取同一活动状态。智能 UI 悬浮提示显示开关作用范围。

隔离服务的 GPUI 实窗读到选择后正式会话与发送均为 0。对当前静态产物另用受控宿主回放，Studio 先取得负草稿 ID，绑定 811 后仍为同一个 iframe，输入值保留，Studio 文档只加载一次。消息插件验证了打开、全屏与退出后 iframe 身份保持。正式服务的 CADCraft、真实视频剪辑以及生成图片的调用未执行。

## 知识库与市场报错

正式服务只读返回 12 个知识库顶层目录、6 个客户库顶层目录和 1 个定时任务。此前 QA 窗口的 automation_list 模拟值是对象，原角标组件直接 reduce 引发整页异常。客户端现在校验返回类型并保留上次列表。市场版本缺失时跳过版本比较，空连接器来源返回空目录。

知识库两类目录、文件搜索、分页和文件操作使用原生控件。Windows 实窗验证了目录行高 36 px、独立展开按钮和缩进、选中图标、滚动条、文件区顶部工具及底部分页。该页面辅助功能树中的浏览器文档数为 0。原版同宽文件操作菜单实测宽 192 px，操作行高 36 px。原生菜单用 GPUI Popover 贴近触发按钮右侧展开，使用相同的菜单尺寸、图标、分组与危险色，并支持方向键、Esc 和点击外部收起。

知识库文件操作已按原版逐项打开后的界面继续补齐。详情、目录下拉、切片卡片及表单、删除确认和上传队列均为 GPUI。隔离服务验证了写入、失败保留与重试、取消释放，正式企业数据仅用于只读展示。预览外框为原生，PDF、图片和文本用原生内容，Office 在线预览、HTML 与音视频内容仍用浏览器内核。完整验证记录与剩余限制见 [文件操作复原](2026-12-02-library-actions.md)。
