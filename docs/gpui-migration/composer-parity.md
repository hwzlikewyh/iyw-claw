# 对话输入区逐项复原清单

用户要求完整恢复原前端，不以加号按钮、普通文本输入及模型列表可用代替完整实现。必须阅读原 CSS、JS/TS 与 HTML/JSX/TSX；设计标准文档只作为规范参考。

截至 2026-11-26，以下条目由实际入口及代码核对。尚未完成项不得添加空按钮冒充实现。

| 顺序 | 原前端入口／源码 | 原生状态与验收缺口 |
| --- | --- | --- |
| 1 | message-input.tsx / RichComposer：中文输入、Enter、换行、焦点 | 已接 GPUI Textarea；完整快捷键设置、富文本复制粘贴和编辑选区仍需逐项核对 |
| 2 | composer/nodes/reference-view.tsx、badges/reference-badge.tsx | 文件引用已补类型图标、18rem 宽限、截断、4px 圆角、低饱和色及原子选中；图片附件的编辑态缩略图、错误、移除和预览还需复原 |
| 3 | message-input.tsx 的添加菜单、ui/button.tsx | 加号已改为 24px 圆形图标按钮、菜单向上展开、最小宽 192px。文件、项目引用和快捷消息已有可操作入口，其它入口继续实现 |
| 4 | project-reference-dialog.tsx、project-reference-workspace.tsx、project-reference-artifacts.tsx | GPUI 原生双标签、整个工作区引用、按目录延迟读取的虚拟文件树、第二页成果、文件管理器右键菜单、原子文件／目录引用、窗口状态和请求切换保护已接。大目录滚动、键盘读屏、不同 DPI 和目录选择器最近位置记忆仍需核对 |
| 5 | 电脑共享菜单与共享控制 | 待按原状态与授权流程接通；不能用固定显示开关替代共享会话 |
| 6 | knowledge/knowledge-dialog.tsx | 待接云知识树、搜索、选择及发送上下文 |
| 7 | agent-input-queue-control.tsx、message-queue-display.tsx | 待接 smart / interrupt / queue 策略、排队编辑、取消、重排及失败恢复 |
| 8 | 快捷消息子菜单 | 已接 quick_messages_list，原选区插入；加载错误与完整快捷消息管理联动还需核对 |
| 9 | task-command-menu.tsx | 待接 goal / loop 可用性、命令优先级、任务模式条、替换及移除 |
| 10 | conversation-skills.tsx、use-agent-skills.ts | 待接 acp_list_agent_skills、按工作目录隔离、过滤禁用与只读项、搜索、指令引用 |
| 11 | conversation-connectors.tsx、connector-setup-dialog.tsx、use-connector-setup.ts | 待接会话选择、revision 冲突、SSE 迁移确认、重新应用、图标及错误重试。主分支新加入的安装后继续设置、已安装状态检查、OAuth / CLI 登录取消与恢复也需原生复原 |
| 12 | conversation-plugins.tsx、use-composer-plugin-selection.ts | 待接插件准备、指令引用、会话创建与绑定、加载失败及重试 |
| 13 | 模型和参数选择器、session-config-compat.ts | 已按快照的实际选项 ID、类别和取值约束提交；none / off 显示“不思考”，模型切换后回读能力 |
| 14 | RealtimeVoiceButton | 待接原生录音、转写、部分结果、自动发送和权限错误 |
| 15 | SessionUsageRing | 待接上下文用量、压缩信息和详情 |
| 16 | IntelligentUiChatToggle、AccountPointsNotice | 配置接口已用于外观设置；输入条上的对应控件仍待补齐 |
| 17 | 右键编辑、拖放、文件和图片粘贴 | 文件拖放／选择和上传已接；所有剪贴板格式、普通文本粘贴快捷键、选择菜单仍需对照 |
| 18 | 工具与正文展示 | 过程分段、工具中文显示、思考摘要、回复页脚、WebSocket 文本增量已接；专用工具卡片及所有输出格式仍待完成 |
| 19 | model-network-status.tsx、model-network-diagnostics.ts | 0.1.366 主分支源码已同步，GPUI 诊断横幅与详情待接。须保留网络错误／重试触发、余额和上下文错误排除、探测缓存及会话切换保护，不能把普通失败提示记为完成 |

依赖关系：先完成引用数据模型和编辑器表现，再接项目／技能／插件／知识选择；排队、语音和会话共享必须沿现有后端生命周期实现。每项完成需验证正常、空、失败、取消、切换会话及窄窗口，不另建完整 Web 工作台代替原生。
