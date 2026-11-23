# 2026-11-23 GPUI 加载与聊天修复

本轮只处理能力市场首屏等待、发送失败布局和消息状态衔接。未将整个 GPUI 前端记为百分之百复原。

## 验收与结果

1. 语言设置请求慢或失败不阻塞首屏 → 先读取本地语言或系统语言，再后台同步服务偏好；首屏仍等待所选语言字典，保持静态导出 hydration 一致。
2. 能力市场逐批呈现 → 独立 /native-market 入口复用原版市场、账户门禁和路由 Provider；仅挂载访问过的分类。技能和连接器各按 50 条分页，已取得结果不被另一目录的失败隐藏。
3. 发送和历史衔接 → 发送时显示本轮用户消息，clientMessageId 与后台快照精确对应；回读历史过期时以 forceRefresh 刷新，完成后的新历史替换临时消息。发送前快照作为序号基线，忽略迟到的旧快照。
4. 发送错误不撑坏输入框 → 聊天区上方显示简短错误、重试、详情和忽略。重试使用原文，保留用户后来输入的草稿。
5. 真实接口可用性 → 账户、会话列表、历史读取、连接器查询已通过当前真实服务只读核对；技能市场和模型调用仍受旧后端网关配置阻塞。

## 代码核对依据

- 原版发送：src/lib/api.ts 的 acpPrompt；服务端 src-tauri/src/web/handlers/acp.rs 的 AcpPromptParams。
- 消息去重：src-tauri/src/acp/manager.rs 的 client_message_id、pending_user_message；原版 conversation-runtime-store 以完成后的权威历史替换临时消息。
- 历史刷新：src-tauri/src/web/handlers/conversations.rs 的 force_refresh，响应 history_stale / in_flight_user_turn_id。
- 市场：保留 getSkillMarketSource、mcpSearchMarketplace 和原版详情/安装组件，未新增平行接口或依赖。
- 网关：src-tauri/src/commands/skill_market/client.rs 与 src-tauri/src/acp/provider_overlay.rs；模型转发路径按 model_gateway/target.rs 核对。

## 已执行验证

- 默认 GPUI 与 gpui-fast Release 编译成功；前端 pnpm run build 静态导出成功。
- cargo fmt --check、git diff --check、git diff --cached --check 通过；启动器 PowerShell 语法解析通过。
- 按仓库 AGENTS.md 未运行测试套件、未新增测试文件。两种二进制在隔离 Windows 桌面用合成服务走通：502、保留失败草稿、重试原文、保留新草稿、旧快照、运行中用户消息、历史过期后刷新、完成后无重复消息。
- 800 × 700 外窗尺寸下发送按钮仍在边框内，保存 gpui-chat-failure-narrow.png 供目视核对。该图使用合成账户，不含真实账户信息。
- Chromium 禁用 HTTP 缓存，通过真实服务访问 /native-market；仅人为延迟语言请求 3200 ms，中文首屏外框约 385 ms、账户加载后市场约 926 ms。缓存英文、后到中文的样本约 454 / 1008 ms；切换语言未重新挂载市场。语言请求直接失败时约 417 / 962 ms，页面仍显示。
- 上述耗时是本机单次样本，包含控制条件，不代表低配机或生产冷启动指标。市场此时卡片数为 0：真实连接器目录为空，技能接口失败。不能把首屏速度当作真实目录加载成功。
- 本轮实测真实服务：语言、账户、Agent 列表、会话列表/历史、连接器目录均 HTTP 200。技能列表 HTTP 500，code 为 network_error。强制刷新历史返回 history_stale=false。

## 尚待生效的网关修正

运行中的后端 PID 24316 是 debug 构建。只读检查进程环境确认 IYW_CLAW_FUSION_API_BASE_URL 与 IYW_CLAW_MODEL_GATEWAY_BASE_URL 均未设置；源码默认均指向 127.0.0.1:6001，本机无该端口 listener。

工作台启动器已改为在新建后端时默认使用正式网关 https://gateway.iyw.cn/iyw-fusion-api，保留调用方显式配置。它不会改写或重启现有后端。真实后端当前仍有 3 个 connecting 连接，切换网关需先确认这些连接可以中断，再重启并复核技能目录、详情及真实模型回复。

默认体验快捷方式指向 target/market-chat/release/iyw-gpui-desktop.exe，Fast 对照入口指向 target/market-fast/release/iyw-gpui-desktop.exe；默认版已通过启动器连接原真实后端并打开。未执行 push、发布或后端重启。
