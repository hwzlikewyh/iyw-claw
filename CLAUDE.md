# iyw-claw

多智能体编码工作台，把 Claude Code、Codex CLI、OpenCode、Gemini CLI、OpenClaw、Cline、星河、远山等统一到一个工作区，支持会话聚合与多智能体协作。桌面安装版 + 服务器/Docker 部署。

## 技术栈

- **桌面运行时**: Tauri 2（Rust 后端 + webview 前端）
- **服务器运行时**: 独立 Rust 二进制（Axum HTTP + WebSocket）
- **前端**: Next.js 16（静态导出）+ React 19 + TypeScript（strict）
- **样式**: Tailwind CSS v4 + shadcn/ui
- **国际化**: next-intl
- **数据库**: SeaORM + SQLite
- **包管理器**: pnpm@11.9.0

## 与 AGENTS.md / AGENT.md 的关系

- `AGENTS.md`：仓库级通用规则（代码风格、提交约定、架构约束）。
- `AGENT.md`：补充专项规则（托管分发、升级保护、本地执行限制等）。
- 本文件：项目概述 + 技术栈 + 检查命令 + 架构速查。冲突时以用户当前要求 > `AGENTS.md` > `AGENT.md` > 本文件为准。

## 代码检查与测试（任务完成后进行必要的检查）

### 前端

```bash
pnpm eslint .                  # lint
pnpm test                      # vitest 全跑
pnpm test:watch                # 开发时增量重跑
pnpm test:coverage             # 覆盖率报告
pnpm build                     # 静态导出构建
```

### 后端 Rust（在 `src-tauri/` 目录下执行）

```bash
# 桌面模式（默认 feature）
cargo check
cargo test --features test-utils
cargo clippy --all-targets --features test-utils -- -D warnings

# 服务器模式
cargo check --no-default-features --features server-runtime --bin iyw-claw-server
cargo test --no-default-features --features server-runtime --bin iyw-claw-server --lib
cargo clippy --no-default-features --features server-runtime --bin iyw-claw-server --lib -- -D warnings

# 解析器快照评审
cargo insta review
INSTA_UPDATE=auto cargo test --features test-utils
```

## 架构

### 双模式运行

- **`iyw-claw`**（`tauri-runtime`，默认）：完整桌面应用，含 Tauri 窗口、通知、自动更新。
- **`iyw-claw-server`**（`server-runtime`）：独立服务器模式，仅 Axum HTTP API + WebSocket。

内置 MCP 由主进程通过 Streamable HTTP 提供，不构建独立 MCP 可执行文件。

### 共享核心

- `app_state.rs` — `AppState` 共享状态，`EventEmitter` 区分 Tauri/Web 事件。
- `web/event_bridge.rs` — `EventEmitter::Tauri(AppHandle)` 或 `EventEmitter::WebOnly(Arc<WebEventBroadcaster>)`。
- `web/router.rs` — Axum 路由，`Extension<Arc<AppState>>`。
- `web/handlers/` — HTTP API 端点。

### Rust 后端（`src-tauri/src/`）

- `app_state.rs` — db、连接管理器、终端管理器、事件广播器。
- `models/` — 共享数据结构。
- `parsers/` — 每个智能体一个解析器。
- `commands/` — 业务逻辑，`_core` 函数供两种模式共用。
- `web/` — Axum HTTP API + WebSocket + 静态文件 + 认证中间件。
- `acp/` — Agent Client Protocol 连接管理。
- `db/` — SeaORM + SQLite。

### 前端（`src/`）

- `lib/transport/` — Tauri/Web 环境自动切换 `invoke()`/`fetch()`。
- `lib/adapters/` — AI 响应到组件渲染的适配器。
- `lib/types.ts` — Rust 模型的 TypeScript 镜像。
- `lib/api.ts` / `lib/tauri.ts` — API 客户端 / Tauri 封装。

### 数据流

桌面：`invoke()` → Tauri 命令 → 业务逻辑 → 返回数据。
服务器：`fetch()` → Axum HTTP API → 同一业务逻辑 → 返回 JSON。
实时：后端事件 → `EventEmitter` → 前端。

## 关键约束

- **仅支持静态导出**：`next.config.ts` 设置 `output: "export"`，不支持动态路由 `[param]`，用查询参数替代。
- **路径别名**：`@/*` → `./src/*`。
- **服务器部署**：环境变量 `IYW_CLAW_PORT`、`IYW_CLAW_HOST`、`IYW_CLAW_TOKEN`、`IYW_CLAW_DATA_DIR`、`IYW_CLAW_STATIC_DIR`。
- **Docker**：多阶段构建（Node.js + Rust），支持 `docker-compose`。
- **记忆嵌入与重排经 Fusion 转发**：不本地加载/下载/打包嵌入模型；实现边界见 `docs/memory-lifecycle.md`。
- **内置技能随应用发布**：技能源码在 `src-tauri/experts/skills/`，构建/启动/更新不得 clone/fetch/pull 独立 `skill` 仓库补充或覆盖。

## 版本升级清单

升版本号时必须同步修改：

| 文件 | 字段 |
|------|------|
| `package.json` | `"version"` |
| `src-tauri/Cargo.toml` | `version = "..."` |
| `src-tauri/tauri.conf.json` | `"version"` |

## 提交与发布

- 默认同时交付 GitHub `main` 和内网 GitLab `master`；推送前检查 `git remote -v` 和各自最新主分支，分别推送已验证提交，禁止强推覆盖。
- 版本发布走 `.github/workflows/release-tauri.yml` 等 CI；本地构建命令见 `package.json` scripts 和 `docs/release-desktop.md`。

## 代码风格

- Prettier：无分号、尾逗号（es5）、2 空格缩进、80 字符宽度。
- ESLint：next/core-web-vitals + typescript + prettier。
- TypeScript：strict，启用 `noUnusedLocals` 和 `noUnusedParameters`。
- Rust：2021 edition，`thiserror` 定义错误类型。
- 生成 HTML/CSS 时不显式使用微软雅黑、Segoe UI 等非开源字体；优先 Noto Sans SC、Source Han Sans 等开源商用许可字体，提供 `sans-serif` 回退。
