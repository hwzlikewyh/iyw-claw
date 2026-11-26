# AGENTS.md

This file provides guidance to Code Agent when working with code in this repository.

## 项目概述

iyw-claw（Code Generation）是一个多智能体编码工作台，它将多个智能体（Claude Code、Codex CLI、OpenCode、Gemini CLI、OpenClaw、Cline 等）统一到一个工作区中，支持会话聚合和多智能体协作，支持桌面安装，服务器/Docker 部署。

## 技术栈

- **桌面运行时**: Tauri 2（Rust 后端 + webview 前端）
- **服务器运行时**: 独立 Rust 二进制（Axum HTTP + WebSocket）
- **前端**: Next.js 16（静态导出模式）+ React 19 + TypeScript（strict）
- **样式**: Tailwind CSS v4 + shadcn/ui（radix-maia 风格）
- **国际化**: next-intl
- **数据库**: SeaORM + SQLite
- **包管理器**: pnpm

## 代码交付约定

- 完成代码后默认不运行单元测试、集成测试、端到端测试、快照测试等测试命令；除非用户在当前任务中明确要求，否则也不新增、修改或生成测试文件、测试夹具及快照文件。
- 交付前由代理进行静态逻辑审查，沿调用链检查输入、输出、状态变化、关键分支、边界条件、错误路径、资源释放和并发影响，确认逻辑闭环并主动排查明显缺陷。
- 未执行测试时必须如实说明验证方式，不得声称测试已通过；无法仅靠静态审查排除的风险应在交付说明中明确列出。
- 新增或修改业务流程时，日志应尽量详细，至少覆盖必要的请求上下文、关键状态变化、分支决策、外部调用结果及完整错误原因，确保问题可定位、流程可追踪。
- 日志级别应与事件严重程度匹配，优先使用结构化字段；不得记录密码、令牌、密钥、完整个人信息等敏感数据，必要时先脱敏。

## 远程仓库与主分支

- **用户说“推送远程主分支”或“合并到远程主分支”时，默认同时交付 GitHub `main` 和内网 GitLab `master`**；只有明确限定单个平台时才只推送一边，不能将仅完成一边报告为全部完成。
- GitHub 目标：`https://github.com/hwzlikewyh/iyw-claw.git` 的 `refs/heads/main`；内网 GitLab 目标：`http://192.168.1.97:8081/python/iyw-claw.git` 的 `refs/heads/master`。
- 本机 `origin` 的 fetch 地址指向内网，push 地址可能同时包含两个仓库。推送前检查 `git remote -v` 和各目标仓库的 `git ls-remote --symref <url> HEAD`，分别获取最新主分支并集成本次提交，保留两边各自已有的提交。
- 分别使用明确的 URL 和 refspec：GitHub 为 `git push https://github.com/hwzlikewyh/iyw-claw.git <已验证提交>:refs/heads/main`，GitLab 为 `git push http://192.168.1.97:8081/python/iyw-claw.git <已验证提交>:refs/heads/master`；避免用 `git push origin` 将同名分支推到两个仓库，不因分支历史不同而强推覆盖。
- 推送后分别核对两个远程分支已包含本次改动，交付时报告两边分支及提交号；任一失败时明确说明并继续处理，不能静默遗漏。

## 架构

### 双模式运行

项目通过 Cargo feature flags 支持两种产品二进制：

- **`iyw-claw`**（`tauri-runtime`，默认）：完整桌面应用，包含 Tauri 窗口管理、系统通知、自动更新等
- **`iyw-claw-server`**（`server-runtime`）：独立服务器模式，仅编译 Axum HTTP API + WebSocket

内置 MCP 由桌面/服务器主进程提供：星河复用进程内 MCP 通道，其他 Agent SDK 使用
Streamable HTTP。两种入口共用工具处理器、会话授权和回收逻辑，不构建或分发独立 MCP 伴生可执行文件。

### 共享核心

- **`app_state.rs`** — `AppState` 共享状态结构，两种模式通过 `EventEmitter` 枚举区分事件发射方式
- **`web/event_bridge.rs`** — `EventEmitter::Tauri(AppHandle)` 或 `EventEmitter::WebOnly(Arc<WebEventBroadcaster>)`
- **`web/router.rs`** — Axum 路由，接受 `Arc<AppState>`
- **`web/handlers/`** — HTTP API 端点，全部使用 `Extension<Arc<AppState>>`

### Rust 后端（`src-tauri/src/`）

后端负责读取和解析本地文件系统上的代理会话文件：

- **`app_state.rs`** — 共享状态（db、连接管理器、终端管理器、事件广播器）
- **`models/`** — 共享数据结构
- **`parsers/`** — 每个智能体一个解析器
- **`commands/`** — 业务逻辑，`_core` 函数供两种模式共用，`#[tauri::command]` 函数仅桌面模式
- **`web/`** — Axum HTTP API + WebSocket + 静态文件服务 + 认证中间件
- **`acp/`** — Agent Client Protocol 连接管理
- **`db/`** — SeaORM + SQLite

### 前端（`src/`）

#### 核心库（`lib/`）

- **`transport/`** — Transport 抽象层（自动检测 Tauri/Web 环境切换 `invoke()`/`fetch()`）
- **`adapters/`** — AI 响应到组件渲染的适配器
- **`types.ts`** — Rust 模型的 TypeScript 镜像
- **`api.ts`** — 主 API 客户端
- **`tauri.ts`** — Tauri API 封装

#### 国际化（`i18n/`）

- 支持 10 种语言：英语、简体中文、繁体中文、日语、韩语、西班牙语、德语、法语、葡萄牙语、阿拉伯语
- 使用 next-intl 框架，消息文件存放在 `i18n/messages/`

### 数据流

桌面模式：前端 `invoke()` → Tauri 命令 → 业务逻辑 → 返回数据
服务器模式：前端 `fetch()` → Axum HTTP API → 同一业务逻辑 → 返回 JSON
实时通信：后端事件 → EventEmitter（Tauri 事件 / WebSocket 广播）→ 前端

### 条件编译约定

- `#[cfg(feature = "tauri-runtime")]` — 仅桌面模式编译（Tauri 窗口、通知、`tauri::State` 参数等）
- `#[cfg_attr(feature = "tauri-runtime", tauri::command)]` — 函数始终可用，仅在桌面模式标记为 Tauri 命令
- `_core` 后缀函数 — 接受普通引用参数（`&AppDatabase`、`&EventEmitter`），供 Web handlers 和 Tauri 命令共用

## 关键约束

- **记忆嵌入与重排经 Fusion 转发**：客户端保留 SQLite 权威记忆和 Qdrant 派生索引，不再加载、下载或打包本地嵌入模型。不得为记忆检索恢复 fastembed、ORT/ONNX、DirectML 依赖或平台专用运行库构建流程；实现与验证边界见 `docs/memory-lifecycle.md`。

- **内置技能随应用发布**：技能源码在 `src-tauri/experts/skills/` 中维护；开发、构建、启动、更新和修复流程均不得 clone、fetch、pull 或下载独立 `skill` 仓库来补充或覆盖内置技能。
- **旧技能目录仅做本地兼容**：`.system-repo` 只用于旧安装迁移和清理，不作为远程更新源；缺失内置技能通过当前应用内置包修复，不恢复已停用的仓库同步模块。
- **仅支持静态导出**：`next.config.ts` 设置 `output: "export"`，不支持动态路由（`[param]`），必须使用查询参数替代
- **路径别名**：`@/*` 映射到 `./src/*`，导入写法为 `@/lib/utils`、`@/components/ui/button`
- **服务器部署**：通过环境变量配置（`IYW_CLAW_PORT`、`IYW_CLAW_HOST`、`IYW_CLAW_TOKEN`、`IYW_CLAW_DATA_DIR`、`IYW_CLAW_STATIC_DIR`）
- **Docker 支持**：多阶段构建（Node.js + Rust），支持 `docker-compose` 一键部署

## 代码风格

- Prettier：无分号、尾逗号（es5）、2 空格缩进、80 字符宽度
- ESLint：next/core-web-vitals + typescript + prettier
- TypeScript：strict 模式，启用 `noUnusedLocals` 和 `noUnusedParameters`
- Rust：2021 edition，使用 `thiserror` 定义错误类型
- 生成 HTML/CSS 时不显式使用微软雅黑、Segoe UI 等非开源字体；优先使用 Noto Sans SC、Source Han Sans 等开源商用许可字体，并提供 `sans-serif` 回退。需要随文件稳定呈现字体时，只能附带许可证允许商用的字体文件及其许可信息。

## GPUI 原生前端复原与设计规范

本节约束 GPUI 迁移、原生界面及共享组件的后续开发。每个界面须同时通过 UI 与视觉、交互与状态、动效与动画、功能与数据四项实窗对照，才可标记为完全复原。执行细则见[迁移计划](docs/plans/2026-11-21-gpui-desktop-migration.md#完全复原的验收标准)。

- 用户体验与交付只提供一个原生工作台入口。按兼容性、显示保真、流畅度、CPU 和内存实测选用后端，Fast 对照构建仅用于内部评估。可按场景组合 GPUI Kit、GPUI Fast、NSH 的适用能力，先核实版本与事件循环兼容性，维持一套界面状态和窗口生命周期。低内存机器上的峰值、持续使用和关闭后的回收均需记录，用户无需手动比较多个版本。
- Native Shell（NSH）可按场景选用，官方中文文档 https://nsh.dev/zh-CN/docs/ ，GPUI 嵌入文档 https://nsh.dev/zh-CN/docs/gpui 。优先沿既有 GPUI / GPUI Kit 集成路径，只在有明确收益的局部使用；先核实依赖兼容、输入焦点、动画与样式差异、生命周期和内存／CPU 实测。不得因可选框架而另起一套应用外壳，不把文档中的性能数字当成本项目结果；具体约定见 AGENT.md。
- 复原前必须仔细、逐项阅读原前端对应的 CSS、JS／TS 与 HTML／JSX／TSX 源码，核对 DOM／组件结构、最终样式覆盖、间距、字号、圆角、响应式规则、动画、状态变化、事件处理、接口和数据流。不能仅凭截图、印象或相似组件推测实现；必须沿真实入口逐项恢复功能并记录验证结果与缺项。
- 以仓库当前原前端的代码、实际界面和业务流程逐项复原。范围包括聊天输入、消息、工具调用、侧栏、标签、设置独立窗口、全部相关 Dialog 与文件预览；间距、尺寸、圆角、颜色、交互和动画均需核对。简化实现、占位按钮和只接通部分接口不能称为完整复原。
- 主界面与普通产品控件使用既定的 GPUI / GPUI Kit 集成路径。场景选择必须作用于当前原生输入框，不得通过嵌入完整 Web 工作台实现，避免重复标题栏、侧栏和第二层应用外壳。
- 相同交互封装为可复用组件：欢迎页与会话页共用输入内容和工具栏；选择器共用选项、加载/失败/保存状态；附件共用引用与上传流程；Dialog 共用外框、焦点恢复、关闭与动效。复用已有组件与生命周期，不为每页另造一套状态机，也不为未出现的需求增加抽象。
- 接口、字段、默认值和错误处理必须沿原前端及 Rust 后端源码核实并接通。发送、重试、取消和状态回读保持一致；失败不得丢草稿，迟到结果不得污染切换后的会话。窗口关闭和界面资源回收不应误停后台 Agent。
- 账户检查静默进行；页面切换不弹“正在检查账户”模态。确认需要登录时再显示登录流程；检查失败应提供非阻塞反馈与重试入口。

### 设计参考与使用边界

用户提供《原生质感界面设计标准》DOCX 与 HTML，作为设计原则和验收依据。提炼后的规范与原文件位置见 [原生设计标准的应用约定](docs/gpui-migration/native-design-standard.md)。

**HTML 只读设计规范正文，不参考、复制或复用其中的 HTML、CSS、JavaScript 实现代码。** 原文件中的演示界面也不是原助理的替代设计稿。规范中的示例圆角、配色和浏览器能力不直接覆盖原前端已确定的布局与参数；实现以 GPUI 的实际能力和验证结果为准。

- 几何：检查曲率连接与裁剪；嵌套内圆角按“外圆角减内边距、至少为零”推算。不能把放大普通圆角等同于连续曲率，也不能宣称未实现的连续曲率已完成。
- 结构：先明确窄态保留的信息与操作。导航可降为图标、角标可降为圆点，必须保留可访问名称和悬停提示；阅读型详情整块收起，关键状态与开关保持可达。
- 收展：收起先隐文字再收窄；展开先给宽度再显文字。图标轴线稳定，过渡中不挤压文字换行，开关不随内容滑走。
- 动效：先确定让位、退场与进场顺序，再调整时长和曲线。反馈可打断，遵循系统减少动效设置。默认空闲状态静止，避免无目的动画和重复刷新。
- 菜单：核对鼠标斜穿多级菜单是否误切。需要意图保护时，使用上一指针位置与子菜单近侧两角形成预测锥：锥内保持、锥外及时切换，仅在锥内停留时等待约 300 ms；不得给所有切换统一加延迟，不改变键盘与触控行为。
- 光学：数值对齐之后复核字形基线、图标轮廓和视觉中心。
- 深色：近黑底、柔和白、明度分层与细边框，强调色有明确用途；统一使用主题变量，实际测量相应表面的文字对比度，次要正文与强调文字以 4.5:1 为检查基准。文档示例比值不能当作本项目实测结果。
- 验收：覆盖最窄可用窗口、键盘导航、焦点返回、减少动效、空闲刷新和关键动画首帧；必要时按 0.25 倍速检查过渡。遵守本仓库的测试执行约定，如实记录未验证项，不将局部检查表述为整体百分之百完成。
