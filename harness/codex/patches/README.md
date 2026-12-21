# Local Upstream Patches

## 星河恢复会话时的写锁交接

旧连接从连接表移除后，内核仍可能在写入历史。保留
`codex-thread-store/src/local/live_writer/handoff.rs`、`resume_thread` 调用点和
`codex-rollout/src/writer_lock.rs` 中的非阻塞获取与释放通知。
旧连接收尾和新连接准备可并行。恢复先订阅释放事件，再尝试取得协调锁与目标线程写锁。
每次等待前释放本地互斥锁，同进程退出会立即唤醒等待者。跨进程每 50 毫秒复查，
单次等待预算为 2 秒。只有成功取得目标写锁后才校验历史版本并打开记录器。
新建、归档、删除和迁移保持原有加锁方式。

内核升级时核对写入冲突及线程关闭的错误映射。宿主将其识别为
`session_writer_busy`，保留原会话标识。等待只发生在获取写锁时，
不重放用户输入、工具调用或已提交的模型请求。

## Gemini 网页搜索转换失败

星河在受管 HTTP Responses 会话里收到明确的 `convert_request_failed` 时，核对
HTTP 400、Gemini 搜索限制报错及唯一的托管 `web_search` 下标。下标可来自原数组
或展开命名空间后的工具列表。仅在生成前对该模型自动重发一次，同一回合沿用调整。

原请求允许实时搜索且没有域名或索引限制时，省略默认值 `external_web_access=true`。
缓存、索引或域名受限的搜索无法等价转换，重发时不提供这个可选工具。保留普通函数、
MCP、用户输入、历史记录和请求计费回执。升级内核时保留 `client_rejected_search.rs`
及其在 HTTP 发送前、错误映射前和回合状态中的接入。

## 从压缩检查点恢复轮次

模型上下文读取可以从最近的 Compacted 开始，跳过原始 TurnStarted。
历史构建器仅在首个轮次为空、由压缩产生临时标识时采用配套 TurnContext 的
轮次及根轮次标识。后续命令开始与完成仍按原轮次匹配，不能把未知事件挂入当前轮次。

## 图片下载失败后继续对话

星河通过受管模型的 HTTP Responses 接口发送回合时，保留最终输入中旧图片和工具输出图片的位置。
如果 Fusion 返回 HTTP 400，且错误明确指出某个符合条件的图片块下载失败，客户端仅在请求副本中把
该块换成“视觉内容不可用”的说明。每次采样最多恢复三个不同的失效位置，同一位置不重复重发。
当前用户附件不参与降级，图片数量或体积超限的回退仍只针对旧图。受管图片的说明附有可供
`view_image` 回读的资源 ID。相邻文字、工具调用关系、本轮附件及磁盘历史均保留。
当前模型客户端用有界指纹缓存记住拒绝的位置，重开会话后可再次尝试读取原图。
只有收到响应流之前的明确参数拒绝才触发恢复。升级内核时须保留在最终输入裁剪之后记录位置的顺序。

## 2026-11-06 图片请求准备减流与计时

星河对严格匹配进程本地网关的图片资源入口直接使用既有upload，复用网关的init查重、直传和
编码缓存，避免先lookup未命中后再由网关init的重复云端查询。远程或自定义地址仍先lookup，
保证未命中本地缓存时不会把原图Base64额外发到Fusion。原图处理、权限与返回资源完整性验证保留。

client_timing增加固定阶段名的准备耗时；图片编码、客户端装配、资源请求、历史持久化/整理、
工具上下文与最终模型请求构建分别记录。超过100ms为INFO，其余DEBUG，异常退出也计时；
嵌套阶段不能相加，日志不包含正文、图片、token、签名URL或资源ID。
本轮遵守本仓本机不编译/默认不测试约定，实际收益待CI构建后的同样本首字对照。

## 持续任务请求归属

私有 app-server 的 `thread/goal/get` 快照补充可选 `goalId`，只取状态库真实实例 ID。
核心公开目标对象及数据库结构保持原样；不能以目标文本或秒级 createdAt 替代实例身份。
核心在模型/压缩请求发出前捕获 goal_id，只写入本地 billing.jsonl 回执，不投影到供应商元数据。
回执还携带 root_turn_id 和目标身份是否已确认，供宿主精确归属原生子代理和持续目标消费。
同一轮次出现多个目标时，不能凭轮次或时间推断子请求归属。

更新固定版本时保留 app-server 快照扩展、两种压缩入口的异步身份捕获和回执字段；
宿主行为及发布环境验收边界见 `docs/runtime-task-reconciliation.md`（客户端仓库根目录）。

## MCP output previews

The MCP handler preserves text results above 16 KiB in the selected environment's
`.codex/tool-results/` directory through its existing sandboxed filesystem access.
Model history receives a partial JSON preview and the full result's file path;
raw results remain available to hooks, UI events and Code Mode. Code Mode skips
this extra preview path. The capture limit is 16 MiB; denied or failed writes
retain the normal output flow. Preview omissions never imply zero or absent data.
Keep this handler integration and `McpToolOutput.model_result` together when
updating the pinned runtime.

## SQLite 启动校验预算

`codex-state` 的启动 `quick_check(1)` 按每个检查步骤调用进度回调，沿用
100 ms 预算。原来的 1000 步间隔在慢盘上可能积累几十秒 I/O 后才检查时间。
固定的 SQLite 源码在 `checkProgress(IntegrityCk *)` 中使用相同间隔检查
完整性遍历；升级时保留逐步截止判断。预算耗尽仍返回 `Incomplete`，已确认
损坏仍走原有恢复流程。单次阻塞磁盘读取和连接获取不受此回调的时间限制。

## 工具执行等待

`codex-mcp` 将明确配置的 `tool_timeout_sec = 0` 解释为不设置外层执行时限。
星河桥接层只为内置 MCP 写入该值，让工具自身的执行和等待参数生效，避免
统一的 300 秒截止时间提前截断长任务。未配置或设置正值的 MCP 保留原有预算，
初始化和用户主动取消仍独立处理。升级固定版本时须核对零值配置解析、
`PreparedMcpCall` 和 RMCP 的无截止时间分支，详见仓库的 `docs/runtime-waiting.md`。

## Managed conversation images

The core's existing attachment-store interface now prepares durable image references through
the managed Fusion provider. It looks up SHA-256 identities before uploading and persists
the resulting file reference in native thread history. Other providers and disabled routes
retain inline attachments. Ordinary and remote-v2 compaction restore native managed image
references within the existing retained-context token budget and deduplicate retained images.
Prepared compaction uses its captured input, so live suffix images are not copied into its prefix.

Direct exec, polling and MCP results attach explicitly referenced images from the current
managed chat's output directory, bounded to eight images and 16 MiB per tool result.
MCP structured text and native images remain available together; raw metadata is preserved.
The desktop gateway uploads image bytes directly to TOS; Fusion issues tickets and handles
authorization, references and model billing. Code-mode nested calls retain their existing
explicit media-forwarding behavior. `view_image` remains available for explicit inspection.
Details and validation boundaries are documented in docs/native-output-images.md.
Gateway requests use the existing scoped credential and network-policy path. Fusion resolves
its private IDs before forwarding and controls URL support per candidate, protocol and image
role. Keep resource resolution available when switching reuse off. No automatic TOS object
deletion is introduced. Configuration and rollout are documented in Fusion's
`docs/conversation-images.md`; real image-quality and GUI validation remain required.

Existing inline images are prepared only when an authorized model turn starts, without
rewriting the original rollout. The desktop's prepared attachment path carries agent/model
context so enabled Xinghe attachments reuse the same resource instead of uploading to both
the legacy public image service and Fusion. External agents keep their original upload path.

## Embedded Desktop Integration

The desktop now links the pinned 0.179.0 runtime into its executable. The local
`codex-app-server-client` production sources pass host credentials and runtime
environment to the in-process server; no process-global credential mutation is
required. The app-server reapplies tool environment on config reload and closes
its tasks when the owning event receiver is dropped. Explicit shutdown remains
bounded; router and processor tasks are aborted when their owner is dropped.

The model-provider patch supplies the host key to request authentication, model
catalog identity, and realtime authentication. It preserves the managed gateway
`token` header without persisting the key in Codex configuration or auth files.

`codex-windows-sandbox` adds `bundled-host`: setup and command-runner entry points
are dispatched by internal flags of the main EXE. Restricted token, sandbox user,
ACL, Job Object, ConPTY and setup protocol logic remain upstream-owned. The main
EXE uses an asInvoker manifest; release UI startup explicitly requests elevation
after internal role dispatch, preserving the existing administrator UI launch.

`qdrant-edge` 0.8.0 is copied from the published crate with only its incompatible
`parking_lot/deadlock_detection` feature disabled; see `qdrant-edge/PATCH.md`.
The 0.179.0 release moves plugin materialization into a separate crate.
Both local plugin crates pin `tar` 0.4.46 to match Qdrant. SeaORM 2.0.3 and
SQLx 0.9 share `libsqlite3-sys` 0.39.1. The new thread history migration
`0011_thread_items_revision.sql` tracks the revision and byte offset of
projected items. The app's conversation and input outbox schemas are unchanged.

The Responses transport checks the managed loopback route before consulting
the upstream HTTP cache. Keep that check aligned with the provider transport,
managed image store and connection diagnostics. See
[`docs/xinghe-upgrade-0.179.0.md`](../../../docs/xinghe-upgrade-0.179.0.md).

The older worker/helper packaging descriptions below are historical. Normal
desktop builds prepare only `runtime.json`, then validate the embedded identity
and static CRT imports in the linked executable.

The 0.169.0 refresh uses commit `d32063f96c2dff1dc96af839b3952abb6acfeda4`.
The three-way migration retains the host identity and environment, in-process
MCP, managed image flow, usage attribution and Windows process compatibility
while adopting the updated upstream interfaces. The SQLx root patches match
the locked upstream workspace graph; V8 is outside the production dependency graph.
See `docs/xinghe-upgrade-0.169.0.md` for verification and release boundaries.

The historical 0.167.1 refresh used commit `0a94398fa60c4fac0e7659e4213a0a36e613dd46`.
Three-way production-source migration retains host auth and environment,
in-process MCP, managed images, command descriptions, billing attribution and
platform patches. It adopts upstream connection leases, inherited policies and
serialized network prompts. History retains provenance checks for restored
usage while adopting the upstream boundary for failed or usage-less responses.
Both precomputed protocol exports preserve command and compaction descriptions.
See `docs/xinghe-upgrade-0.167.1.md` for its historical validation and release boundaries.

The 0.166.0 refresh uses commit `6ff1e1ca3b30fc8b914720681fcf5fe62e95f856`.
Three-way production-source migration retains host auth, managed images, command
descriptions, billing attribution, published MCP status and platform patches.
Thread items adopt upstream lifecycle timestamps; terminal output uses the
upstream captured-stream type. The combined async graph requires a compile-time
`recursion_limit` of 256 in `codex-core`. See
`docs/xinghe-upgrade-0.166.0.md` for validation.

The 0.165.0 refresh uses commit `360319d8dee62d87e2d59fc0c21805d79519cfed`.
Three-way production-source migration preserves host auth, managed images,
published MCP status, command descriptions, billing attribution and platform
patches. Tool handlers adopt upstream executor selection; remote MCP calls
adopt cancellation when response futures are dropped. Historical source
`codex-core/src/tools/catalog_parameters.rs` is retained outside the module graph.
See `docs/agent-kernel-upgrade-20261028.md` for verification boundaries.

The 0.164.0 refresh uses commit `6aaac694803004a63c6f393d153c96d22521a6b9`.
Three-way production-source migration preserves existing host and platform patches.
Published MCP inspection adopts the current auth parameters, tool-list metadata
and capability filtering while reusing the same live connections. Upstream's
shutdown fix drops the event receiver before awaiting a bounded command queue.
The former MXC `appcontainer_common` and `learning_mode_windows` overrides are
unused after upstream's move to `mxc-sdk`; their historical sources are retained.
See `docs/xinghe-upgrade-0.164.0.md` for verification and remaining CI acceptance.

The 0.163.0 refresh uses commit `83086188ae0614bd882818ff1aa23f3194962012`.
Three-way production-source migration retains all existing host and Windows/Win7
patches. Compaction now uses upstream replacement contexts and prepared prefixes;
request budgets cover foreground retries/model fallback and background requests,
while successful history installation stays outside cancellation by that budget.
Managed image references survive both full and prefix history installation.
Legacy command descriptions remain durable after the rollout policy was split.
The production-only `codex-feedback` override changes its `tar` requirement from
upstream's exact 0.4.45 to 0.4.46, matching Qdrant and the existing plugin override;
its runtime code matches upstream. SQLite migrations 0059-0061 and thread-history
migration 0008 are included, with filename sets and LF content checked.
See `docs/xinghe-upgrade-0.163.0.md` for the static verification and CI boundary.

The historical 0.161.0 refresh used commit `979011409de0a60b52f179721948e65531d26144`.
Production crates and dependencies are migrated from 0.156.1 using three-way
source comparison. Upstream `codex-utils-process::background_command` and
`JobObject::spawn_background` replace equivalent local hidden-window patches.
The host credential attaches to separate serving auth after upstream policy
bootstrap, preserving workspace-policy auth; config reloads
still reapply the host environment. Thread-scoped MCP status reads, including
server filtering, reuse one published runtime without discovery connections.
Both precomputed protocol exports retain the optional command description.
Upstream SQLite migrations 0056-0058 are included without changing host schema.
Windows setup keeps internal role arguments alongside environment payloads.
Linux re-exec process setup is registered before desktop or server startup.
See `docs/xinghe-upgrade-0.161.0.md` at the repository root for validation limits.

The historical 0.156.1 refresh used commit `b412ff32c417f855c2b2d1581b77058eed87c84b`.
Production source changes were merged against the prior 0.155.0 base, keeping
host auth/environment, command-description, SQLite checksum and retry patches.
New upstream child launching is centralized in `codex-utils-pty::child_command`;
its Windows constructor retains `CREATE_NO_WINDOW`. The new sandbox setup
library replaces the old embedded copy of the setup binary source. The helper
copy path uses upstream's new copy module with the statically linked host.
Protocol exports are refreshed from upstream with the optional command
description reapplied; the removed `thread/rollback` exports remain removed.

`codex-chatgpt` contains the pinned production source with a crate recursion
limit of 256. The combined desktop graph exceeds Rust's default query depth
when computing the connector-list future layout; this is a compile-time limit
adjustment with no runtime behavior change. Test sources are omitted.

The command-purpose display extension and its upgrade checklist are documented
in [COMMAND_DESCRIPTION.md](COMMAND_DESCRIPTION.md).

`codex-app-server` also forwards the canonical command start when it carries a
process ID, even if an approval placeholder already used the same item ID.
The harness merges this update and retains the original thread/turn ownership
until command exit. A verified late exit updates only process activity, so a
background command can settle after its originating turn without entering a
new turn's transcript. Recheck this path, including approval placeholders, when
upgrading the upstream protocol.

Empty `write_stdin` polls report the existing `TerminalInteraction` activity at
the start of output collection and every 30 seconds while that collection is
pending. The events keep the original command item/process identity and the
current polling turn, so the ACP turn fence and known-process checks still apply.
The timer is owned by the polling future and ends on return or cancellation;
it does not change the requested wait, consume stdin, or protect an unpolled
background process indefinitely. This prevents the host's 120-second silence
watchdog from cancelling a valid 180- or 300-second output wait. Recheck this
patch when upgrading the pinned runtime.

`codex-mcp` retains the production sources of pinned 0.166.0 (`6ff1e1c`), with
test-only modules omitted and standalone dependency metadata. Its status inspection
reads one published runtime generation without starting/reconnecting clients.
Thread-scoped `mcpServerStatus/list` uses that view through `codex-core`; global
status requests retain upstream discovery. Resource lists still use ready clients,
and tool filters, schemas, startup errors, authentication and pagination remain intact.
Review this patch on upstream upgrades: status probes must not create a second
initialize request against the host's single-principal MCP session binding.

This directory contains minimal source-level compatibility patches required to
compile the locked Codex release. It is part of the harness source and must not
depend on a developer-machine path.

`codex-state` contains the production sources and migrations from pinned
0.166.0, with test-only items omitted. Migration SQL is stored with LF endings.
Before migration, the runtime accepts an applied checksum only when it matches
the exact embedded SQL or its LF/CRLF variant. It adjusts the in-memory migrator,
preserving database migration records, locking and rejection of other changes.
The `codex-core` state bridge also exposes the upstream fallible initializer so
the desktop worker reports initialization errors before accepting sessions;
it must not advertise a working runtime with no state DB. Review these patches
on upgrades and preserve all production dependencies and migrations.

The state patch's build script tracks all six migration directories so adding
an upstream migration also invalidates incremental compilation. The 0.161.0
thread-history migration set includes `0007_thread_item_lifecycle_timestamps.sql`;
omitting it leaves history readers and writers without the item timing columns.
Compare migration filenames as well as SQL content against the locked source
when upgrading.

`codex-core` treats HTTP 413 as a request-size rejection, not a reconnectable
stream failure. A sampling turn attempts its existing configured compaction
once before continuing; a repeated rejection or failed compaction surfaces the
original error. Local and remote-v2 compaction do not retry an unchanged 413
request. No history is truncated outside the upstream compaction lifecycle.

Response retries also reject terminal HTTP client errors, including 402 payment
failures; 408, 409 and 429 retain retry behavior. Authentication and payment
failures do not trigger previous-model compaction fallback. The original error
continues through the existing turn error lifecycle and UI balance handling.

Local and remote-v2 compaction requests share one 600-second wall-clock budget
across retries and existing transport/model fallbacks. This budget does not
interrupt the history commit after a successful compaction response. It does not
change normal sampling timeouts, model selection, or compaction thresholds.
Review these boundaries when upgrading the pinned runtime.

`codex-core` also classifies explicitly plaintext collaboration messages using
the configured tool namespace, including iyw-claw's `agents` namespace and flat
tool exposure. Previously the check recognized only `collaboration`, allowing a
plaintext task to enter the encrypted-message path. The explicit
`encrypted_function_args: []` marker selects plaintext; encrypted or unspecified
markers keep upstream behavior. This applies to `spawn_agent`, `followup_task`,
and `send_message`, independently of `fork_turns`. Collaboration guidance keeps
the parent working after dispatch and bounds missing-task recovery to one resend.
Review this classification and guidance on upstream upgrades.

`codex-utils-pty` is copied from the locked `rust-v0.166.0` source tree. Local
source deltas retain explicit pointer casts in `src/win/conpty.rs` and
`src/win/procthreadattr.rs`, plus hidden-window creation flags in
`src/win/mod.rs`, and `src/win/psuedocon.rs`. Its `Cargo.toml` is standalone
because Cargo path patches cannot inherit upstream workspace manifest values.

`src/win/job.rs` also retains `CREATE_NO_WINDOW` alongside `CREATE_SUSPENDED`
when starting internal Git and MCP subprocesses. Assigning the process to a job
must not undo the hidden-window setting.

`codex-shell-command` contains the production sources from the same locked
`rust-v0.166.0` commit. Its runtime changes include setting `CREATE_NO_WINDOW`
on the two PowerShell detection commands in `src/powershell.rs`. Detection calls
`pwsh` directly instead of adding an intermediate `cmd /C` process. The standalone
manifest resolves the original workspace dependencies at the same pin. Upstream
test modules, test-only PowerShell parser, and fixtures are omitted from this
runtime patch; no new tests are added. Review both overrides on each upgrade.

`codex-windows-sandbox` contains the pinned production library and its two
helper targets. Package lookup uses `xinghe-resources`,
`xinghe-command-runner.exe` and `xinghe-windows-sandbox-setup.exe` so the runtime
resolves the renamed bundle. Cargo target names and the setup manifest name
match those files. Existing sandbox account, service, config and protocol
identifiers are retained for compatibility. Hidden-window flags also cover
non-elevated setup refresh, the working-directory junction helper and the
read-deny ripgrep probe. Test modules, files and fixtures are omitted; the standalone manifest
keeps the upstream dependency versions and commit pin.

`codex-git-utils` contains the pinned production sources with hidden-window
flags on synchronous Git commands and on the asynchronous Job Object fallback.
The fallback clears `CREATE_SUSPENDED` while retaining `CREATE_NO_WINDOW`.
Timeouts, process-tree termination and Git arguments remain unchanged. Its
manifest resolves the original workspace dependencies at the same versions and
commit; upstream test modules and fixtures are omitted.

The `0.153.4` upgrade compared both patched Windows files and the upstream
crate manifest with `0.152.1`; they are unchanged. The pointer casts remain
necessary. The upgrade also adopts upstream's `AsRef<OsStr>` pipe-spawn API
while preserving the existing hidden-window flags, and updates the package version.

`codex-core-plugins` contains the pinned production sources. Plugin startup sync
creates its own synchronous Git commands, bypassing `codex-git-utils`.
`PluginGitMode::command` now sets `CREATE_NO_WINDOW` on Windows; marketplace
installation uses the same factory in Manual mode with unchanged Git arguments
and environment. This covers remote HEAD lookup, local rev-parse, clone, fetch,
checkout and submodule operations without changing plugin configuration.
The separate npm package materialization command receives the same Windows flag.
Upstream test modules and fixtures are omitted; dependencies retain the pinned
workspace versions. Review this override together with `codex-git-utils` on upgrade.

The Windows process audit also requires pinned production copies of `codex-core`,
`codex-exec-server`, `codex-hooks`, `codex-rmcp-client`, `codex-rollout`,
`codex-login`, `codex-model-provider`, and `codex-code-mode`. Their runtime deltas
set `CREATE_NO_WINDOW` at background command creation, hook Job fallback and
taskkill cleanup. The original arguments, environment, timeout, cancellation and
sandbox policy are retained. Standalone manifests preserve every production
dependency's version, features, optional flag, target and default-feature setting.
Bundled production assets are copied byte-for-byte. Test modules and fixtures
are omitted; small routing/instruction helpers still referenced by library
constructors retain their upstream module aliases. The upstream internal sync
handler remains compiled under its original identifiers using `internal_sync*`
source files, without its test module.

All three private Windows helper targets use the Windows GUI subsystem with
inherited pipes. Bundle verification rejects console-subsystem helpers. This
also covers helper launches outside the patched factories. See
`WINDOWS_PROCESS_AUDIT.md` for call paths, exclusions and verification limits.

The sandbox's three non-PTY execution paths explicitly use
`ConsoleMode::NoWindow`: legacy captured execution, legacy unified execution,
and the elevated command runner. Their parent is a GUI process with no console
to inherit; pipes must not cause Windows to allocate a new visible console.
PTY branches, restricted tokens, desktops and pipe handling are unchanged.

`aws-config` copies production sources and the Apache license from locked
crates.io version 1.11.0. Its sole runtime delta sets `CREATE_NO_WINDOW` on the
Windows `credential_process` shell. The archive SHA-256 is
`a767267da9e2c2e189b2f9df8b5657e850ecf5352644734ba130d4a57095cf1b`.
All 29 production dependency declarations and all feature definitions match the
published manifest; test items and fixtures are omitted. This is independent of
the upstream model provider's explicit AWS refresh command.

`appcontainer-common` copies the production sources and MIT license of
Microsoft's `appcontainer_common` 0.8.0 at
`6cd3d58f05d3447e67109cfb75e042803b843ca4`. On Windows x86,
`SHELLEXECUTEINFOW` is packed: calling a method directly on `hProcess` creates
an unaligned reference. `proxy_coordinator` copies that field to a local value
before checking it and transferring it to the existing owned-handle wrapper.
All dependency and feature declarations are retained; test modules and their
orphaned documentation are omitted. Review this override when updating MXC.

Before updating `upstream.lock`, compare this directory with the new upstream
crate. Drop the local override when the new release compiles without it; do not
carry it forward by default.

The 0.154.0 upgrade refreshes all vendored Codex production crates from commit
`6b9826e3aa83b1a5947db50f4332cb9c65f1b340`. Three-way source migration preserves
the Windows launch flags, renamed helper paths, command descriptions, and
legacy thread-history adapter. Production dependency changes and precomputed
protocol exports are synchronized; test-only source additions are omitted.
The unchanged PTY source still needs the existing pointer-cast patch.
The 0.155.0 upgrade refreshes production sources and dependencies from
`f0a1b8f0849d90960bc406b848f32e5a129b0457`. It preserves the local Windows,
command-description, MCP status, SQLite checksum and HTTP 413 patches through
three-way source migration. Both compressed protocol exports retain the optional
command description in JSON schemas and TypeScript. The new model-provider AWS
credential export subprocess also uses `CREATE_NO_WINDOW`. Upstream production
migrations are included; new test-only sources are omitted. The existing PTY
pointer casts are still required.

## Windows 工具、连接清理和网关重试

升级内核时复核以下本地补丁及其调用方。

- `shell_snapshot.rs` 跳过不支持的 Windows shell 快照。保留
  `shell_spec.rs` 和 `apply_patch.rs` 的命令及补丁纠错提示。
  `view_image.rs` 仅对暂时缺失的本地文件补读一次。
- `tools/context.rs` 保留实际命令退出状态和原有工具钩子。
  `tools/router.rs` 记录错误类别，避免输出完整命令或补丁。
- `codex-mcp/src/rmcp_client.rs` 关闭时避免再次驱动已取消的初始化任务。
- `responses_retry.rs` 对受管本机网关返回的 502、503 和明确耗尽图片准备预算的 504 停止外层重试。
  保留 `responses_retry/empty_stream.rs`、采样事件观察和 ACP 倒计时映射。仅首次 HTTP 采样已建立流且没有输出时，
  允许在明确的内容等待超时后补试一次。输出项、工具、推理、计费终态、取消和新输入均须阻止这次重试。
  保留传输故障恢复、普通 504 处理和其他提供方的重试路径。原图补发结果未确认时不再采样。
  流内明确拒绝加密上下文时，终止相同请求并提示新建会话，保留原始历史。

## MCP Tool Identity Diagnostics

The Codex 0.154.0 registry patch classifies a namespace-only invocation, a
missing namespace, and an unregistered identity before execution. It preserves
the official structured tool routing and does not add alias guessing. This
allows the host to distinguish a provider/relay namespace compatibility error
from an unavailable business capability. See `docs/runtime-repairs-20260911.md`
at the repository root for the observed production routing configuration.

## Compaction budgets and consumption correlation

The history patch falls back to a cached estimate of effective history when
restored token usage has no trustworthy coverage anchor. Pending input and
resolved context/skills are checked before input is recorded; the first sampling
gate rejects any remaining overflow without compacting away new text or media.
The host freezes the current Agent's model directory with each model's own budget.
Existing connections require the existing reconnect workflow after directory changes.

HTTP Responses headers and retry errors produce a minimal `.billing.jsonl` index
beside the rollout, linking request IDs to thread, turn and generation/compaction
purpose. Cancellation makes a bounded best-effort append of IDs already observed.
No response payload, credentials or local price estimate enters this index.
Upstream event contracts remain unchanged. Remote stores, Responses WebSockets,
remote compact endpoints and independently billed tools are outside this index.
Review both patches on upgrades; desktop compilation and product validation must
run in the permitted release environment, not on this workstation.
