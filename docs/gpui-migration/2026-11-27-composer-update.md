# 2026-11-27 输入框、更新弹窗与设置窗口

## 本轮目标与实现

1. 更新弹窗对照 `title-bar-update-dialog.tsx`、`title-bar-update-release-details.tsx` 和 `ui/dialog.tsx`，沿现有 NativeDialog 恢复 512 px 宽度、24 px 留白、标题说明、版本分区、Markdown 发布说明、进度和操作入口。保留关闭、焦点恢复及 100 ms 动效。检查、下载、签名验证复用上轮的正式 Fusion 更新代码。
2. 加号菜单对照 `message-input.tsx`、`conversation-skills.tsx`、`conversation-plugins.tsx`，新增技能和插件搜索。技能仅显示 `acp_list_agent_skills` 返回的已启用项。插件合并 `plugin_app_catalog` 与 `skill_inventory_list`，由市场补充名称，兼容旧后台未返回无独立页面插件的情况。
3. 选中内容对照 `composer-source-chip.tsx` 和 `reference-badge.tsx`。技能及插件使用顶部 28 px 高来源标签、名称截断、提示和移除按钮；文件保持正文内引用。沿用一个草稿 token 模型，移除同步修改发送内容；菜单选择检查会话代际，技能前缀依据发送时的智能体生成。
4. 主窗口关闭回调和工作台释放回调先解除设置窗口归属，再延后关闭设置窗口，防止释放回调反向激活主窗口。后台服务生命周期未改动。

## 验证

- Windows release 构建及 `git diff --check` 通过；未运行仓库测试套件。
- 正式更新接口返回 v0.1.367；实窗确认版本、稳定版标记、Markdown 发布说明和下载校验后的安装向导入口。未执行安装程序或系统升级。
- 隔离 Windows 桌面验证技能查询、搜索 `officecli-xlsx`、无匹配结果及选中标签。
- 插件列表实际显示 Excalidraw、Infinite Canvas、PhotoCraft、PdfCraft 等 8 项；验证选中 PhotoCraft。
- 验证技能、插件及 README.md 同时显示。文件经系统选择器添加，可访问名称为 `file: README.md`。
- 验证技能／插件移除后草稿同步清空。发送序列化、失败恢复与会话代际完成静态审查；未向真实 Agent 提交验证消息。
- 旧构建复现关闭主窗口仍残留设置页；新构建两次关闭主窗口后前端进程退出，后台 PID 45832 继续运行。
- 隔离桌面未观察到设置 WebView 子进程，不能据此声称完成 WebView 内存回收测量。
- 截图：`D:/projects/iyw/artifacts/gpui-update-parity-20261127.png`、`D:/projects/iyw/artifacts/gpui-composer-sources-20261127.png`。

## Rake 评估

已查阅官方 alpha.7 文档：

- [Kit 集成](https://github.com/1bye/rake/blob/main/docs/gpui-kit.md)固定 Kit/Base 0.9.0 和 gpui-pre 0.3.11；本项目使用 Kit 0.11.0 和 gpui-pre 0.3.14，不能直接混用类型及根节点。Rake 的 Kit 仍仅支持原生目标。
- [支持范围](https://github.com/1bye/rake/blob/main/docs/support.md)将 Windows/Linux 标为尚未完成资格验证；已运行的原生环境为 macOS。
- [DevTools](https://github.com/1bye/rake/blob/main/docs/devtools.md)说明原生 IPC 当前要求 Unix，Kit 私有子节点、内部样式及未注册控件值不会自动暴露。

其命令 schema、检查边界和 CDP 调试思路有参考价值；本轮不引入依赖或替换窗口生命周期，继续使用现有 GPUI、Windows UI Automation 和实窗检查。

## 仍待复原

- 加号中的共享电脑、云知识库、发送行为、任务命令和连接器。
- 完整版 Chromix 的安装、切换、独立窗口、下载面板和 Agent 控制权；相关代码仍依赖 Tauri 运行时，当前原生宿主为 server-runtime + WebView。
- 更新等待任务、重启事务、强制更新策略和跨平台安装；当前功能为下载后打开原安装向导。
- 市场自定义图标、全部键盘操作、跨 DPI、暗色及完整动效对照。

本轮为局部复原，不标记整个页面或工作台已完全复原。
