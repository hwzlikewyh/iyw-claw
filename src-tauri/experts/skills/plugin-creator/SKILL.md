---
name: plugin-creator
description: Create portable Codex and Claude Code plugins, or import existing native Node.js stdio MCP plugins and MCP Apps into the iyw-claw plugin market. Use for plugin scaffolding, shared skills and connectors, native plugin import, marketplace entries, and local plugin updates.
routing:
  capability: create or update portable Codex and Claude plugins
  coreTriggers: [create a plugin or add plugin skills and MCP connectors, import a native Codex or Claude plugin into iyw-claw]
  exclusions: [create only a standalone Skill]
  aliases: [plugin scaffold, portable plugin]
  invocation: Read SKILL.md and use its manifest and reinstall workflow.
---

# Plugin Creator

## Import an existing native plugin

For an existing `.codex-plugin/plugin.json` or `.claude-plugin/plugin.json`
package, read [references/native-plugin-import.md](references/native-plugin-import.md).
Use the bundled `scripts/import-native-plugin.mjs`; it captures the real MCP
contracts and creates a Plugin v2 directory for the existing iyw-claw market.
Do not use the scaffold validator or Codex marketplace commands for this mode.

When the user authorizes publication to the Fusion market, follow
[the user upload workflow](../iyw-capability-gateway/references/market-upload.md).
User v1/v2 plugin uploads use the current signed-in account: upload file bytes
directly to TOS, then submit the manifest and completion reference to Fusion.
The workflow includes a directory CLI and does not require a folder picker or
an administrator token. Creating a package alone does not authorize publication.

## 原助理工作台入口

先区分会话范围与窗口。页面需要自己的桌面窗口时，在模式后加 `window-`，例如 `workbench-single-window-inbox`、`workbench-project-window-editor`、`workbench-page-window-report`。页面、样式和业务处理随包交付，沿用 MCP App 资源、宿主会话消息与关闭前保存。Web 保留面板。参考 OpenFilm 的独立打开方式，避免复用其专用服务或硬编码业务界面到宿主。

使用 AI 前核对宿主明确提供的能力。引用用户审阅的材料可用 `ui/message` 交给原会话的 Agent SDK。就地生成走宿主受限的本地模型网关。需要模型选择时，按当前账号读取支持的模型和已启用路由组，区分跟随原会话、插件默认值与本次覆盖。路由组保留稳定 ID，由服务端选路。目录缺失或选择失效时提示重选，禁止在插件中配置凭证或套用其他插件的专属工具。

后台执行接入原助理定时任务。草稿、到点提醒和自动执行分别处理。确认前展示数据范围、频率、时区、模型或组、查询和模型用量上限。绑定宿主回读的版本与任务设置。执行时复核授权、取消、范围和预算。复制或导入不继承授权，改默认模型不改变已有计划。

生成 Plugin v2 后，只在产品确实需要固定页面时，为对应的 `components.apps[].key` 使用稳定前缀。`workbench-single-` 复用一个会话，`workbench-project-` 按项目进入独立目录和会话，`workbench-page-` 是当前标签的独立页面。保留旧包原键。用真实资源标题，核对组件引用和声明后重新校验。不要给纯技能或连接器虚构页面。

整页应用由宿主提供导航、项目切换、助手和协作群。页面保留自己的业务界面，不重复绘制工作台标签。每个项目按发起会话、工作目录和实例保存状态。切到后台继续原任务，晚到的结果仍交给发起实例。关闭时先完成本实例的保存协议。验证两个项目交替切换、退出其中一个、撤权和保存失败。

入口不赋予发布、业务数据或 Bot 权限。模型可见工具与仅页面可用的读写工具分开。需按组织开放时先私有建档，在管理台选择目标组织，不能默认面向全市场。交互插件正式上传前必须核验 `minClientVersion`。

## Quick Start

1. Run the scaffold script:

```bash
# Plugin names are normalized to lower-case hyphen-case and must be <= 64 chars.
# The generated folder and both native plugin.json names are always the same.
# Run from the skill root (the directory containing this `SKILL.md`).
# By default creates in `~/plugins/<plugin-name>`.
python3 scripts/create_basic_plugin.py <plugin-name>
```

2. Edit both native manifests and `<plugin-path>/.iyw-plugin.json` when the request gives specific
   metadata or components. Keep the native `name` and `version` values identical. The scaffold
   starts with valid defaults and must not contain `[TODO: ...]` placeholders.

3. Generate or update the personal marketplace entry when the plugin should appear in Codex UI ordering:

```bash
# Personal marketplace entries default to `~/.agents/plugins/marketplace.json`.
python3 scripts/create_basic_plugin.py my-plugin --with-marketplace
```

Only specify `--marketplace-name <name>` when the default `personal` marketplace name is already
taken or installed and you need to seed a different new marketplace file:

```bash
python3 scripts/create_basic_plugin.py my-plugin \
  --with-marketplace \
  --marketplace-name team-local
```

Only use a repo/team marketplace when the user specifically asks for that destination:

```bash
python3 scripts/create_basic_plugin.py my-plugin \
  --path <repo-root>/plugins \
  --marketplace-path <repo-root>/.agents/plugins/marketplace.json \
  --with-marketplace
```

When the user specifies a marketplace path, make sure that marketplace is actually installed before
telling the user to reinstall from it. The default personal marketplace file at
`~/.agents/plugins/marketplace.json` is discovered implicitly, but other marketplace paths are not.
On Windows, use the equivalent path under the user profile.

4. Generate/adjust optional companion folders as needed:

```bash
python3 scripts/create_basic_plugin.py my-plugin \
  --path <parent-plugin-directory> \
  --marketplace-path <marketplace-json-path> \
  --with-skills --with-hooks --with-scripts --with-assets --with-mcp --with-apps --with-marketplace
```

`<parent-plugin-directory>` is the directory where the plugin folder `<plugin-name>` will be
created (for example `~/plugins`).

5. Before handing back a generated plugin, run:

```bash
python3 scripts/validate_plugin.py <plugin-path>
```

For updates to an existing local plugin during development, keep the scaffold flow as-is and use the
reference instead of hand-editing marketplace files:

```bash
python3 scripts/update_plugin_cachebuster.py <plugin-path>
```

Prefer the helper default cachebuster unless the user explicitly asks for a specific override.
See `references/installing-and-updating.md` for the expected cachebuster and reinstall flow while iterating on an existing local plugin.

## What this skill creates

- Default marketplace-backed scaffolds use the personal marketplace file at
  `~/.agents/plugins/marketplace.json`, with plugins generally being stored in
  `~/plugins/<plugin-name>/`.
- Creates plugin root at `/<parent-plugin-directory>/<plugin-name>/`.
- Always creates `/<parent-plugin-directory>/<plugin-name>/.codex-plugin/plugin.json`.
- Always creates `/<parent-plugin-directory>/<plugin-name>/.claude-plugin/plugin.json`.
- Always creates `/<parent-plugin-directory>/<plugin-name>/.iyw-plugin.json` with both runtime targets.
- Fills the manifest with the validated schema shape that the ingestion path accepts.
- Creates or updates `~/.agents/plugins/marketplace.json` when `--with-marketplace` is set.
  - If the marketplace file does not exist yet, seed a personal marketplace root before adding the first plugin entry.
- `<plugin-name>` is normalized using skill-creator naming rules:
  - `My Plugin` → `my-plugin`
  - `My--Plugin` → `my-plugin`
  - underscores, spaces, and punctuation are converted to `-`
  - result is lower-case hyphen-delimited with consecutive hyphens collapsed
- Supports optional creation of:
  - `skills/`
  - `hooks/`
  - `scripts/`
  - `assets/`
  - `.mcp.json`
  - `.app.json`

## Marketplace workflow

- Personal-marketplace creation defaults to `~/.agents/plugins/marketplace.json`. Here,
  "personal marketplace" means the marketplace whose file is at that path.
- Repo/team marketplace creation is opt-in through both `--path` and `--marketplace-path`, only
  when the user specifically requests it.
- `--marketplace-name` is an exception path. Use it only when the default `personal` marketplace
  name is already taken and you need to seed a different new marketplace file.
- Do not use `--marketplace-name` to rename an existing marketplace file in place. If the file
  already exists, its top-level `name` must already match.
- If the user specifies a different marketplace path, treat that marketplace as needing explicit installation via `codex plugin marketplace add`.
- Prefer `scripts/read_marketplace_name.py` when you need the marketplace name from any
  `marketplace.json` file. With no argument it reads the default personal marketplace; with an
  explicit path it works for repo/team marketplaces too.
- In either location, the generated source path remains `./plugins/<plugin-name>`.
- Marketplace root metadata supports top-level `name` plus optional `interface.displayName`.
- Treat plugin order in `plugins[]` as render order in Codex. Append new entries unless a user explicitly asks to reorder the list.
- `displayName` belongs inside the marketplace `interface` object, not individual `plugins[]` entries.
- Each generated marketplace entry must include all of:
  - `policy.installation`
  - `policy.authentication`
  - `category`
- Default new entries to:
  - `policy.installation: "AVAILABLE"`
  - `policy.authentication: "ON_INSTALL"`
- Override defaults only when the user explicitly specifies another allowed value.
- Allowed `policy.installation` values:
  - `NOT_AVAILABLE`
  - `AVAILABLE`
  - `INSTALLED_BY_DEFAULT`
- Allowed `policy.authentication` values:
  - `ON_INSTALL`
  - `ON_USE`
- Treat `policy.products` as an override. Omit it unless the user explicitly requests product gating.
- The generated plugin entry shape is:

```json
{
  "name": "plugin-name",
  "source": {
    "source": "local",
    "path": "./plugins/plugin-name"
  },
  "policy": {
    "installation": "AVAILABLE",
    "authentication": "ON_INSTALL"
  },
  "category": "Productivity"
}
```

- Use `--force` only when intentionally replacing an existing marketplace entry for the same plugin name.
- If the target marketplace file does not exist yet, create it with top-level `"name"`, an `"interface"` object containing `"displayName"`, and a `plugins` array, then add the new entry.

- For a brand-new marketplace file, the root object should look like:

```json
{
  "name": "personal",
  "interface": {
    "displayName": "Personal"
  },
  "plugins": [
    {
      "name": "plugin-name",
      "source": {
        "source": "local",
        "path": "./plugins/plugin-name"
      },
      "policy": {
        "installation": "AVAILABLE",
        "authentication": "ON_INSTALL"
      },
      "category": "Productivity"
    }
  ]
}
```

## Required behavior

- Outer folder name and `plugin.json` `"name"` are always the same normalized plugin name.
- Do not remove required structure; keep both native manifests and `.iyw-plugin.json` present.
- Keep the native and IYW manifest `name` and `version` values identical.
- Declare every direct child of `skills/` in `components.skills` and every `.mcp.json` server in
  `components.connectors`. Connector requirements use connector keys, not MCP server keys.
- Treat connector activation as a host-owned global setting. Creating or installing a plugin must
  not imply that any bundled connector is enabled.
- Do not leave `[TODO: ...]` placeholders in plugin manifests.
- Keep `apps` and `mcpServers` out of `plugin.json` unless their companion files are actually created.
- Omit unsupported plugin manifest fields that validation rejects, including `hooks`.
- If creating files inside an existing plugin path, use `--force` only when overwrite is intentional.
- Preserve any existing marketplace `interface.displayName`.
- When generating marketplace entries, always write `policy.installation`, `policy.authentication`, and `category` even if their values are defaults.
- Add `policy.products` only when the user explicitly asks for that override.
- Keep marketplace `source.path` relative to the selected marketplace root as `./plugins/<plugin-name>`.
- Only use `--marketplace-name` when creating a new marketplace file whose name should not be
  `personal` because that name is already taken or installed elsewhere.
- If Codex would need approval to write the marketplace file, ask for that approval before
  proceeding. If the user prefers to run the write themselves, provide the exact scaffold command
  and then continue from validation or subsequent plugin edits instead of leaving the workflow
  vague.
- For updates to an existing local plugin during development, do not hand-edit marketplace config
  or `marketplace.json`. Use the update flow documented in
  `references/installing-and-updating.md` and `scripts/update_plugin_cachebuster.py`.
- Do not tell the user to run `codex plugin marketplace add` for the default personal-marketplace
  flow. That command is for explicit non-default marketplace configuration, not for the standard
  `~/.agents/plugins/marketplace.json` path.
- If the user provided a non-default `--marketplace-path`, make sure that marketplace is installed
  before giving reinstall instructions. Use `codex plugin marketplace add <path-to-marketplace-root>`
  when that explicit marketplace has not been configured yet.
- When the workflow created or updated a marketplace-backed plugin, end the final user-facing
  response with a short Codex app handoff. Say `To view this in the Codex app:` and write
  `View <normalized plugin name>` and `Share <normalized plugin name>` as Markdown links, not raw
  URLs or code spans.
- The View deeplink uses `codex://plugins/<normalized plugin name>?marketplacePath=<absolute marketplace.json path>`.
  The Share deeplink uses the same URL with `&mode=share`.
- Replace the placeholders with the real normalized plugin name and absolute `marketplace.json`
  path from the scaffolded plugin. URL-encode the path segment and query value when needed.
- Do not add `pluginName` or `hostId` query parameters to these deeplinks. Codex derives both after
  the user clicks the link.
- Do not emit the `View <normalized plugin name>` or `Share <normalized plugin name>` links when no marketplace entry was
  created or updated.

## Reference to exact spec sample

For the exact canonical sample JSON for the portable manifests and marketplace entries, use:

- `references/plugin-json-spec.md`
- `references/installing-and-updating.md` for update/reinstall guidance while
  iterating on an existing local plugin, plus the new-thread pickup behavior after reinstall

## Validation

After editing `SKILL.md`, run:

```bash
python3 ../skill-creator/scripts/quick_validate.py .
```

Before handing back a generated plugin, run:

```bash
python3 scripts/validate_plugin.py <plugin-path>
```
