# Codex Harness

`iyw-codex-harness` is the ACP integration boundary for the desktop's private
星河 runtime. The pinned upstream graph is linked into `iyw-claw.exe`; the
desktop calls it through Rust APIs. The standalone server retains its external
ACP distribution.

## Built-in MCP transport

The application injects a `BuiltinMcpTransport` into the embedded runtime's
environment manager, including runtime prewarming and recovery. Only its exact
registered endpoint selects `RmcpClient::new_in_process_client`; other HTTP and
stdio servers keep their existing transports. The application validates the
session credential, owning connection, agent type and saved server namespace
before opening a bounded memory stream. No HTTP request or session DELETE is
sent for this built-in connection. The two pinned RMCP versions communicate
using MCP messages; this removes local network transport, not serialization.

The application handler, catalog notifications, cancellation and delivery
receipts are shared with the HTTP entry used by other Agent SDKs. Model requests
and real remote services retain their own transport and policy behavior.
See [`docs/xinghe-in-process-mcp.md`](../../docs/xinghe-in-process-mcp.md).

## Upstream boundary

The initial upstream pin is recorded in [`upstream.lock`](upstream.lock):

- `codex-rs/app-server`
- `codex-rs/app-server-client`
- `codex-rs/app-server-protocol`

The lock records both the annotated tag object and its peeled source commit.
Cargo dependencies use the peeled commit; synchronization verifies both values
so a rewritten release tag cannot silently change the compiled source.

The current pin is `rust-v0.179.0`. It recognizes the managed
`features.context_management.experimental_mode` configuration that
`rust-v0.152.1` rejected during session creation and recovery. The feature still
requires an eligible upstream provider and account; parsing this configuration
does not grant experimental context-management availability.

The 0.179.0 release scopes HTTP connections to the current turn and account.
The managed loopback endpoint still uses the host's direct client for model
and image requests. Resumed sessions retain writer handoff and early cancellation.

https://github.com/openai/codex/releases/tag/rust-v0.179.0

The 0.177.4 upgrade retains the host's in-process transport and patches.
Early cancellation matches the registered task ID before the first running
notification. The host waits for the previous request and persistence retries
to settle before dispatching queued input. The thread history migration adds
the optional client turn ID on the next normal runtime startup.

https://github.com/openai/codex/releases/tag/rust-v0.177.4

The 0.174.0 release was published on 2026-12-04 UTC. Its annotated tag and
source commit are recorded in `upstream.lock`. The embedded runtime uses
environment-scoped MCP identities and typed image and audio attachments.
The image sanitizer uses its upstream-pinned decoder revision.

https://github.com/openai/codex/releases/tag/rust-v0.174.0

The 0.169.0 refresh keeps the in-process host, managed credentials, image
references, MCP routing and Windows helpers while adopting the current app-server,
thread-store, sandbox and model-provider APIs. Official source:
https://github.com/openai/codex/releases/tag/rust-v0.169.0

The 0.167.1 refresh preserves the in-process host and local patches while
adopting upstream MCP connection leases, network approval cancellation and
serialization, inherited execution policies and failed-response usage boundaries.
Managed images, usage provenance and optional command/compaction descriptions
remain integrated. Official source:
https://github.com/openai/codex/releases/tag/rust-v0.167.1

The historical 0.155.0 upgrade retained the worker, native commands, automatic-turn
ownership, Windows process patches, and command-description protocol extension.
Session MCP configuration is required and checked against the thread's tool
catalog before readiness, except the host-provided remote business gateway,
which is optional so an outage cannot prevent session startup. The exception
requires its exact service name and URL; built-in MCP remains required.
Tool names retain their saved namespace across resume.

The 0.166.0 refresh preserves the in-process host and local patches while
adopting upstream thread lifecycle timestamps, runtime authentication changes,
MCP connection updates and structured terminal output. Official source:
https://github.com/openai/codex/releases/tag/rust-v0.166.0

The 0.165.0 refresh preserves the in-process host and local patches while
adopting upstream MCP cancellation and executor-scoped tool/hook environments.
Managed image reads, terminal image output and billing goal attribution retain
their existing integration. Official source:
https://github.com/openai/codex/releases/tag/rust-v0.165.0

The 0.164.0 refresh preserves the in-process host, published MCP connections,
command descriptions, managed images, compaction budgets and Windows helpers.
Published MCP inspection now carries tool-list metadata and the current auth
context without starting discovery connections. Startup keeps the host environment
and caller's project context while adopting upstream's bounded-queue shutdown fix.
Official source: https://github.com/openai/codex/releases/tag/rust-v0.164.0

The 0.163.0 refresh preserves host auth/environment, published MCP status,
command descriptions, managed image references, bounded compaction requests
and Windows/Win7 process compatibility. It adopts upstream's replacement-context
and prepared-prefix compaction APIs. A production-only `codex-feedback` override
aligns `tar` with the existing 0.4.46 dependency required by Qdrant.
Official source: https://github.com/openai/codex/releases/tag/rust-v0.163.0

The 0.161.0 update preserves the in-process integration, gateway auth,
command-description, bounded compaction and published MCP status patches.
Embedded startup shares upstream's live network policy with the environment
manager, then attaches the host API key to a separate serving auth manager
built from the policy-resolved config. Workspace policy keeps its stored auth.
Windows setup retains the same-executable role flags while adopting upstream's
large-payload environment transport. Linux startup registers the new process
setup helper before application initialization. Official source:
https://github.com/openai/codex/releases/tag/rust-v0.161.0

Upgrade decisions and validation are recorded in
[`docs/xinghe-upgrade-0.179.0.md`](../../docs/xinghe-upgrade-0.179.0.md).

Settings commands that change confirmed values wait for a matching
`thread/settings/updated` notification;
the empty `thread/settings/update` response only acknowledges queue acceptance.
A prompt submitted while settings are pending waits for that confirmation.
Errors, timeout, cancellation and shutdown settle the waiting request without
reporting the requested model as applied. Native title configuration uses
`features.token_budget`, as required by the pinned release.

Unchanged settings return immediately only when they match an authoritative
thread snapshot. Upstream does not send an update notification for a no-op;
waiting for one used to delay the next prompt by the 15-second timeout.

Desktop launches project the application's account token and managed settings
from `CODEX_API_KEY` and `CODEX_CONFIG` into typed instance arguments. Preferences
migrate once from the active profile into the existing application settings record. The runtime skips
user-level config loading and uses ephemeral auth storage. System/project policy,
session storage, skills and model catalog resources keep their existing paths.
Live sessions retain their launch configuration. Updated settings and model
budgets apply when a reclaimed session is resumed or a new session is created;
catalog refreshes do not require reconnecting or block prompts. Explicit user
changes continue through the existing confirmed settings workflow.

Unnamed threads use Codex's isolated structured-thread title flow. Generated
names are persisted through `thread/name/set` and existing title notifications;
manual names keep precedence. The previous separate Chat Completions summary
request is no longer scheduled. Startup diagnostics and turn failures retain
bounded, redacted causes.

The upstream `in_process` API provides bounded request/event queues and
graceful shutdown. The harness will translate that protocol into the existing
ACP-facing behavior. Upstream types must not be re-exported from application
modules.

## Current status

Oversized MCP result previews preserve the full JSON under the project's
`.xinghe/tool-results/` directory, matching the private 星河 runtime name.
The preview returns the saved file's actual path. Existing `.codex/tool-results/`
files remain at their original paths for earlier conversation references.

The parent crate is dependency-free by default. The desktop `bundled-host`
feature enables the in-process app-server and same-executable Windows helper
roles. `harness/xinghe-worker` remains only as retired source for historical
ABI/cache tooling; normal desktop builds do not compile or load its DLL.

The facade routes approvals and MCP interactions through the owning application
session. Offered command and network policy decisions retain their original
values, and late replies are checked against the originating turn. MCP headers
are carried in per-thread configuration and never written to a shared profile.

The ACP initialize response advertises image input only when the runtime grants
`Images`, and session loading only for a bridge with a validated persisted
session id. The prompt mapper enforces the same image capability, so a client
cannot bypass capability negotiation by sending an image block directly.

## Existing feature compatibility

The adapter must preserve the following ownership boundaries:

| Capability | Codex App Server | Harness responsibility |
| --- | --- | --- |
| ACP initialize/session | Not ACP; uses `thread/*` | Translate requests, IDs and lifecycle events |
| Prompt/steer/cancel | `turn/start`, `turn/steer`, `turn/interrupt` | Preserve turn-generation and cancellation settlement |
| MCP | `thread/start`/`thread/resume` accept MCP configuration | Reuse iyw-claw URL, command, header and ownership validation |
| Skills | `skills/list`, extra roots and changed notifications | Keep `CODEX_HOME`, project roots and shared-skill publication consistent |
| Permissions/files/terminal | App Server events and server requests | Route through existing permission and filesystem policies |
| Images | Native input/output items | Reuse managed attachment validation and image event projection |
| Goals/subagents | Native thread goal and collaboration APIs | Map IDs, parent ownership and existing UI events |
| Persistence/queue | Codex thread store and queue APIs | Keep iyw-claw SQLite/outbox as the application source of truth |
| Auth/config | Codex config and account APIs | Reuse existing credential/config projection without duplicate writers |

“Supported upstream” is not the same as “supported by iyw-claw”. A row is only
complete after its bridge mapping and regression evidence exist. Unsupported or
experimental upstream methods must fail explicitly or stay behind the harness
feature gate; they must not silently fall back to a second live runtime.

## iyw-claw integration checkpoints

The existing `ConnectionManager` owns prompt serialization, durable input
outbox workers, conversation binding, turn generations, attach/viewer
semantics, and connection teardown. `connection.rs` owns the ACP session loop,
while `runtime_host.rs` and `runtime_host_registry.rs` share a Codex ACP host
by configuration fingerprint and route each logical session through a
`RuntimeSessionRoute`.

The harness must therefore be an alternate ACP agent endpoint, not a second
connection manager. It must preserve these existing sources of truth:

- `build_session_runtime_env` is the single launch configuration path,
  including provider overlay, credentials, `CODEX_HOME`, and Skill reconcile.
- `AgentStoragePaths::profile(AgentType::Codex)` owns the private Codex home.
- `RuntimeSessionRoute` owns per-session permission, filesystem, terminal and
  built-in MCP authority.
- `AgentInputRuntime` and the SQLite outbox own queued/steered input state.
- `SessionState` and `AcpEvent` own UI snapshots, replay, recovery and usage
  projection.

An in-process runtime cannot use per-process environment mutation as a session
configuration mechanism. The harness must construct Codex config explicitly,
key a shared runtime by the same effective configuration fingerprint, and
reject stale or cross-session server requests before forwarding them.

The crate now exposes protocol-neutral `SessionOwnership`, `SessionBinding`,
`RequestClass`, and `Capability` contracts. These are the first validation
boundary for the eventual bridge: a Codex `threadId` is not trusted until it is
bound to the application connection, conversation and generation that created
it. Removing a binding also requires the same owner and generation, which
prevents a late response from a replaced runtime affecting a new session.

The separate `upstream-probe` package provides an explicit compile boundary
around OpenAI's `codex-app-server-client` at the locked commit. It is not part
of the default build and its upstream types are not exported from application
modules. The feature-enabled harness has only a narrow child-helper dispatcher
for App Server's sandbox/filesystem/apply-patch callbacks; it does not include
Codex CLI or TUI startup.

The ACP facade also fences one session per bridge connection, requires prompt
and notification thread identity, drops stale turn completions, and settles
cancellation idempotently. These are lifecycle guards only; they do not imply
permission, MCP, terminal, Skill, or queue parity.

## Synchronization

Run `scripts/sync-upstream.ps1` to verify the locked release tag still points
at the recorded commit. Updating the pin is a separate change and must include
protocol, lifecycle, permission, MCP, image, subagent, backpressure and
shutdown verification before proposing application integration.

Do not commit generated binaries or a moving `main` reference. Keep any local
compatibility changes in `patches/` and document why each patch is required.
The locked Windows build currently uses `patches/codex-utils-pty`; compare it
with the next upstream release and remove it when the upstream crate compiles
without the two pointer-cast fixes.

## License

Codex is Apache-2.0. Preserve the upstream `LICENSE`, `NOTICE`, and applicable
third-party notices when source or binary artifacts are distributed.
