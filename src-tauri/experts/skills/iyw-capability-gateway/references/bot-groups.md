# 创建 Bot 和群聊

用户要求创建时，先读取当前工具目录和参数定义。只在用户指定的工作区创建群聊，不自动发送消息。

1. 调用 `list_bot_profiles` 查看可用成员。遇到重名时确认成员 ID。只使用已启用的 Bot。
2. 按需调用 `create_bot_profile`，传入 name、agentType、description、persona。后两项无内容时填空字符串。modelId 可省略以跟随智能体，avatar 可选 0 到 11，省略时随机。新 Bot 默认关闭本机操作和 MCP 权限，可在界面调整。
3. 调用 `list_scheduled_task_projects` 查找用户选择的项目，使用返回的 project_id 作为 folderId。没有可用目录时，引导用户从「新建群聊 → 添加工作区」选择目录。
4. 调用 `create_bot_group`，传入 name、folderId、botIds、firstTopicTitle 和 replyMode。全员回复用 all，点名用 mention，指定成员用 selected 并传 selectedBotId。成员数量为 1 至 16。
5. 根据返回的群组 ID、话题 ID 和成员数报告结果。请求超时时先核对界面，避免重复创建。
