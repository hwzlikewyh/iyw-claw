# Gateway Tool Usage

This is the short operational card for the live iyw-claw gateway. Load a more
detailed reference before acting when the task matches one:

| Task | Required reference |
| --- | --- |
| Known IYW website API request | [iyw-http.md](iyw-http.md) |
| 爱原物业务、产品/趋势/版权等接口检索 | [iyw-api-index.md](iyw-api-index.md)，按需读取领域资料后用 fetch |
| 上传任意类型文件，最多 1 GiB | [iyw-upload.md](iyw-upload.md) |
| 图片生成/处理的具体 type 与参数 | [iyw-image-tools.md](iyw-image-tools.md) |
| 视频生成、电商产品演绎、复刻导演、视频脚本/历史 | [iyw-api-ecommerce-video.md](iyw-api-ecommerce-video.md)，优先走本 Skill |
| 商品套图、A+、Listing、爆款复刻、版本管理 | [iyw-api-product-kits.md](iyw-api-product-kits.md) |
| Session/profile/history, interaction, or plugin capability | [capability-families.md](capability-families.md) |
| Final files/directories/URLs, current-reply delivery, HTML/Markdown image hosting | [artifact-delivery.md](artifact-delivery.md) |
| Channels, targets, message history/sending, credentials, QR authorization, diagnostics | [channel-operations.md](channel-operations.md) |
| Scheduled-task projects, cron, create/update/pause/delete | [automation.md](automation.md) |
| Delegate, wait for, collect, or cancel an independent Agent task | [delegation.md](delegation.md) |
| Required browser interaction, screenshots, page acceptance, audio, transcription, image understanding | [browser-and-media.md](browser-and-media.md)，仅相关部分 |
| Memory, self-learning, corrections, candidates, harvest, index, document maintenance | [memory-and-learning.md](memory-and-learning.md) |
| Research or platform evidence | [research-workflow.md](research-workflow.md) and, when web access is needed, [internet-routing.md](internet-routing.md) |

You must read the full tool description and input schema before first use.
Reuse a previous read in this conversation without another read. Direct tools
include these instructions in their definitions. Capabilities
with a complete local search definition marked `schema_loaded=true` or a full
member definition in a group read can reuse it directly. Request other required
definitions together via `read_iyw_capability` in a single response. Common direct
memory operations (recall, append, propose, retire, documents.read) carry complete
inline schemas and require no metadata, Skill or policy read. Other memory
operations use one read of their advertised mapping.

## Shortest Valid Call

Use a direct tool when it covers the current subgoal, even when the user did not
name it. This avoids unnecessary search/read/invoke calls. Reuse already-read
capability instructions in the same session; continue checking current business
state, returned revisions, and availability when the task requires them.

Do not load or execute retired/disabled Skills or recover them from old paths.
Use local tools for local work, dedicated tools for platform tasks, and search/
content readers for public data. Browser workflows apply only when login state,
unreadable dynamic content, UI interaction, screenshots or page acceptance need
them. Reuse available schemas, source URLs and task IDs; do not repeat discovery.

For image work, choose an applicable platform operation or model through
`generate_iyw_image` before installing image libraries or writing processing code.
A missing dedicated operation does not exclude prompt-driven editing; evaluate
the available service routes and verify technical constraints without inventing
requirements. Default to Fusion `generate` without images and `edit` with source
images; omit `parameters.model` and submit directly using backend defaults.
List models only for explicit selection or recovery. Platform custom redesign
(`variation`), series extension (`extend`), and fusion (`mix`) are alternatives
after confirmed Fusion failure or explicit platform requests. The built-in image-to-3d endpoint
is disabled, including fetch/browser fallbacks; this does not prohibit local
Three.js code-based modeling or GLB export for coding tasks.
Correct input errors, reassess alternatives after confirmed route failures, and
check original task state after uncertain submissions. Refine inadequate results
through suitable services within scope and charging authorization. Manual fallback
requires concrete limitations of both applicable platform and model routes;
redrawing or height remapping is core image work even when called post-processing.
Use only business display names in replies/progress, never currency prices, model IDs, references or backend
names, even when asked about model choice or costs. Only report platform-confirmed points; never convert prices or invent amounts. Describe only execution confirmed by results. See
[image routing and recovery](iyw-image-tools.md#能力匹配与兜底).

For video generation, default to the low-cost model (`modelChannel=4`, `videoModel=low`).
The host must obtain user confirmation before every premium submission. Stop if unapproved.
Read [the video workflow](iyw-api-ecommerce-video.md) to distinguish the
existing single-image tool from the ecommerce page contract. Documented video or
product-kit wrapper mismatches use fetch with the exact page body; do not invent
parameters to pass validation or replay uncertain submissions through another tool.

| Work | Input shape |
| --- | --- |
| Business API progress | Every new fetch_iyw_url call supplies description naming the current action, plus the exact documented URL and query/body; descriptions never enter the HTTP payload |
| Upload files | upload_iyw_file with description + readable host file path, including outside the workspace; prefer an absolute path; optional name/mime_type; <=1 GiB, returns a public URL |
| Fusion image models | Call `list_iyw_image_models` only for explicit Fusion model selection or default recovery; default requests omit `parameters.model` |
| Image generation/editing | Fusion `generate` (`images/generations`) is the default for text-only creation; Fusion `edit` (`images/edits`) is the default with source images. Omit `parameters.model` to use backend defaults without first listing models. On confirmed Fusion failure, use platform fallbacks: `micro-generate`, `variation`, `mix`, or `extend`; explicit platform types remain available. Explicit Fusion model selection uses the opaque `model_ref` from `list_iyw_image_models`. Default timeout: platform 600s, Fusion 300s; override with `wait.timeoutSeconds`, including above 600. `delivery.registerArtifact` defaults to false; set true only when the image itself is selected as a final deliverable in this conversation. No generation capability ID exists |
| Document knowledge | `search_iyw_knowledge`: `query`, optional known filters; `folderId` is an integer and `fileId` is a string |
| Known IYW website API | `fetch_iyw_url`: HTTPS `iyw.cn` and all subdomains; GET/POST/PUT/PATCH/DELETE/HEAD/OPTIONS; JSON/form/text bodies and ordinary header overrides; current login token supplied by the host; fixed output envelope |
| Memory recall / learning / retirement | Call `manage_iyw_memory` directly with `operation` and its inline `parameters`; policy preflight is automatic |
| Other host capabilities | Search/read once, then `invoke_iyw_capability` with `capability_id` and an `arguments` object |
| Questions | `ask_user_question` with `questions`; group related questions in one call |
| Final files | After completing the task and selecting the files to give the user in this conversation, call `present_task_files` once with the complete `files` array |
| Interactive HTML | `show_interactive_html` with `title` and `html`; wait only when its response blocks the next step |

Business fields go directly inside the specified JSON object. Do not stringify
it or add an extra `arguments`/`parameters` layer. Preserve the schema's spelling,
ID types, enums, and mutually exclusive fields. Omit unknown optional fields.
Existing returned IDs and prior schema reads can be reused; never fabricate IDs
or cache a business-state answer as if it were a fresh execution.

Tool identities and capability IDs are different fields. Copy a capability ID
exactly from current search results or the advertised memory mapping; do not
construct one from a tool name or add a version suffix. Reading a directly
advertised tool's definition is not a `read_iyw_capability` invocation.

When `capability_not_found` returns a direct-tool hint, inspect that tool's actual
advertised definition and stop guessed-ID attempts. The hint is guidance, not an
automatic execution or permission to resubmit earlier work. Its `not_started`
status applies only to that lookup. A backend rejection, timeout, or uncertain
creation must retain its original error/task identity; do not turn it into
discovery or repeat the operation under another name.

## Five-Step Sequence

The built-in trio discovers local and remote capabilities. Select search
`source=local` for host operations to avoid network waits, `source=remote` for
business discovery, or `all` when unsure. `limit` applies per selected source.
Remote search discovers tools, not business records or web pages. It uses the
current signed-in account; unavailable metadata does not prove absence.

For “what can you do”, answer directly from the current remote overview in the
tool definition/turn context and visible local/direct tools. Do not search, browse
or read member schemas for a general introduction. Explain pending/stale/
unavailable metadata honestly; do not wait for or exhaust the catalog. Do not
introduce capabilities from this Skill's static reference list alone.

Browse using source=remote, mode=browse and no query only for an explicitly
requested complete current list or relevant group members. Follow next_cursor
only within that requested scope; group_id accepts an exact returned group
capability_id and must stay unchanged while paging. Listing needs no member
schema reads. Browse remains available without the index.

The host fetches the remote top-level definitions at startup and every 15 minutes.
Remote tools at the same level as the directory trio remain directly callable
with their advertised complete schemas. A top_level_tools capability_id explicitly
provided in the current overview may be read/invoked when an adapter has not
loaded that direct tool yet. Never derive the ID. Hidden members are not promoted.
Account changes invalidate old identities; pending/stale metadata is not absence.

For `kind=group`, read its workflow and relevant `items`. Large groups return
paged summaries with `schema_loaded=false`; these are not callable definitions.
Search within the group using `source=remote`, its returned `capability_id` as
`group_id`, a focused query and optional `capability_family` from the facets.
Read selected summary members before invocation. Reuse members already carrying
complete `input_schema` and `usage`: inspect `use_when`, `argument_sources`,
`result_summary`, required fields and constraints, then invoke their
`capability_id` without another read. Groups cannot execute. The host forwards
the remote member and version; never add `tool_id` or `tool_version` to business
arguments. Remote instructions use remote protocol terms; this route always
uses the actual built-in trio and mapped capability IDs.

`TOOL_CHANGED` plus `execution_status=not_started` allows a fresh read of the old
capability_id; use the current ID returned after checking the revised definition.
`remote_catalog_expired` allows one fresh search. These specific recovery cases
override the generic stop rules below; they never authorize repeating an earlier
call with an unknown outcome. Check original business status or idempotency first.
Account switching invalidates the previous remote catalog.

1. Inspect the actual callable surface and choose one complete trio when the
   current host sub-goal requires gateway discovery. The roles are
   `search_iyw_capabilities`, `read_iyw_capability`, and
   `invoke_iyw_capability`; prefer the unique visible `iyw-claw-builtin-*`
   trio. If a role is missing or multiple trios are ambiguous, stop this
   gateway attempt and return to the owning direct tool, domain Skill, or
   read-only browser workflow.
2. Search with 2-5 discriminating action/object terms in Chinese or English,
   such as `读取 网页`, `会议 音频 转写`, `提交 成果`, or `send channel message`.
   Do not search greetings, trivial self-contained requests, current-turn-only
   context, or enumerate unrelated tools. An explicit complete capability-list request
   uses the browse sequence above; a general introduction uses the overview.
3. Treat results as the current catalog index. Compare the returned summary,
   aliases, `when_to_use`, status, required inputs, and schema digest. Read the
   best matching full description/schema inline or by stable ID. Read at most one
   same-result alternative.
4. Invoke an available member ID from current search/read results, the current
   overview or an advertised mapping. Reuse its complete schema, examples and fields.
   Omit unnecessary optional fields; never borrow parameters from another tool.
   Obtain required objects through documented prerequisites; ask only for
   unresolved user-owned input. Never guess IDs, paths, URLs, fields or permissions.
5. Verify the result state and business effect. Distinguish success from
   queued, preview, blocked, canceled, failed, unavailable, and effect-unknown.

When progress needs a concrete user-owned input, preference or decision, call
an advertised `ask_user_question` directly. Use concise options or free text for
requirements, scope, missing information and short feedback; wait before dependent
actions and continue independent authorized work.
Only fall back to search/read/invoke when the direct question tool is unavailable.
Do not ask routine progress confirmations or questions you can resolve yourself.

When seeing, manipulating or experimenting improves understanding or feedback,
proactively call `show_interactive_html`. Design the page and JSON result freely;
examples are not restrictions. It loads automatically, returns immediately by
default, and waits for `iyw.submit(data)` only with `wait_for_response: true`.
See [interaction-tools.md](interaction-tools.md). A direct interaction tool does
not need capability search/read/invoke or installation of a page framework.

Reading before first use is mandatory Agent behavior. The host does not record
reads or reject calls based on read history. Reuse full instructions already
read in this conversation, including on later turns; do not issue another read
for every call. Search summaries alone do not replace the full instructions.

A `capability_schema_mismatch` with `execution_status=not_started` permits one
correction using the schema already read and the error's field hints. Retry the
same intended operation once with corrected arguments. A text-only error must also
explicitly report schema rejection and `execution_status=not_started`. A parameter
error does not require another read; read only if not previously read. Use the
error's field path, allowed properties, enum choices, bounds, and hint; never replay unchanged arguments or silently
drop intended behavior. Stop this recovery if the corrected call fails.

Apply remote discovery/version recovery above before generic stop rules. After
bounded recovery, unknown IDs, malformed output, unavailable capabilities, schema
rejection without not_started evidence or two non-matching reads end this route
attempt, not the user's task. A zero-result business query is not a missing tool.
Permission failures require their documented resolution; unknown outcomes require
original status evidence before replay, including through a fallback. Do not switch
namespaces, promote nested tools or cycle guessed names. Follow the owning
workflow for an authorized alternative after failed correction.

## Memory Card

For `manage_iyw_memory`, `recall`, `append`, `propose`, `retire` and `documents.read`
have complete inline schemas: call directly without discovery, metadata, Skill
or policy reads. Other operations need one read of their advertised mapping.
Put business fields under `parameters`; this direct tool performs policy preflight
automatically. Explicit policy preflight applies only to legacy/catalog calls;
use the advertised policy capability in [memory-and-learning.md](memory-and-learning.md).
If the host returns `memory_policy_required`, follow that documented recovery
before retrying the intended operation; do not guess names or switch routes.

Reuse relevant memory already supplied. Recall once when a decision depends on
earlier preferences, workflows or failures; self-contained tasks need no recall.
Read the memory reference for maintenance or policy questions. Interpret `matched`,
`no_evidence` and `unavailable` literally; timeout does not prove an empty history.

Use current document reads only when the actual `memory`, `profile`, or `soul`
document is needed. Read the smallest set, preserve revisions/eTags, and use
transactional update/correction capabilities rather than shell edits. Candidate
resolve/delete operations require a fresh stable ID and revision; rescan and
index rebuild require `execute: false` preview first.

## Browser and Audio Card

Load `browser-and-media.md` before browser or media work. For browser tasks use
list tabs -> reuse/open -> fresh snapshot/read -> one intended action -> fresh
snapshot -> verify. Snapshot references expire after page changes. Use the
dedicated tools before `browser_command`; read `agent-browser` first for an
advanced command. Request human action only for login, MFA, CAPTCHA, device
approval, secure payment, or explicit human review.

Choose flash transcription for ordinary short audio (immediate result, up to
95 MiB/5 minutes). Choose durable async transcription for meetings, multiple
speakers, channel separation, long/oversized, or resumable work (up to
512 MiB/5 hours); query a non-terminal result by its returned `job_id`.

## Delivery, Receipts, and Safety

After all task work in this conversation turn is complete, have the agent select
the final files to give the user and register that complete set with one
`present_task_files` call before completion. Do not register drafts, candidates,
previews, tests, migrations, build output, caches, logs, temporary files or
production materials unless one is itself a requested final deliverable.

If an invocation returns `iyw_delivery_receipt`, preserve it exactly and send it
as top-level `delivery_ack` on the next real invocation. Never put it inside
business arguments or fabricate a call just to acknowledge it.

Never expose tokens, credentials, cookies, private gateway envelopes, raw
provider IDs, or arbitrary host paths. The host owns authorization, locking,
idempotency, cancellation, confirmation, persistence, and schema validation.
