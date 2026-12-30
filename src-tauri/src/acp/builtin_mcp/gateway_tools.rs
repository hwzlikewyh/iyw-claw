use std::sync::LazyLock;

use rmcp::model::Tool;
use serde_json::{json, Value};

use super::tool_identity::{
    ARTIFACTS_TOOL, CAPABILITY_ID_MAX_CHARS, CONNECTOR_TOOL, INVOKE_TOOL, KNOWLEDGE_TOOL,
    MEMORY_TOOL, READ_TOOL, SEARCH_TOOL,
};

pub(super) const MEMORY_CAPABILITIES: [(&str, &str); 17] = [
    ("maintenance.read", "iyw.memory.maintenance.read.v1"),
    ("review.resolve", "iyw.memory.review.resolve.v1"),
    ("policy.read", "iyw.memory.policy.read.v1"),
    ("recall", "iyw.memory.recall.search.v1"),
    ("retire", "iyw.memory.retire.v1"),
    ("documents.read", "iyw.memory.documents.read.v1"),
    ("append", "iyw.memory.confirmed.append.v1"),
    ("propose", "iyw.memory.candidate.propose.v1"),
    ("candidates.list", "iyw.memory.candidates.list.v1"),
    ("candidate.resolve", "iyw.memory.candidate.resolve.v1"),
    ("candidate.delete", "iyw.memory.candidate.delete.v1"),
    ("harvest.status", "iyw.memory.harvest.status.v1"),
    ("harvest.rescan", "iyw.memory.harvest.rescan.v1"),
    (
        "candidate.index.rebuild",
        "iyw.memory.candidate.index.rebuild.v1",
    ),
    ("settings.read", "iyw.memory.settings.read.v1"),
    ("documents.update", "iyw.memory.documents.update.v1"),
    ("documents.correct", "iyw.memory.documents.correct.v1"),
];

pub(super) const TOOL_COUNT: usize = 16;

// 只缓存编译时内置的定义。账号、会话授权和模型适配由每次 tools/list 单独投影。
pub(super) fn tools() -> Result<&'static [Tool], &'static serde_json::Error> {
    static TOOLS: LazyLock<Result<Vec<Tool>, serde_json::Error>> =
        LazyLock::new(|| values().into_iter().map(serde_json::from_value).collect());
    TOOLS.as_deref()
}

fn values() -> [Value; TOOL_COUNT] {
    [
        super::interaction_tools::embedded_tool(super::interaction_tools::ASK_TOOL),
        super::interaction_tools::html_tool(),
        super::interaction_tools::embedded_tool(ARTIFACTS_TOOL),
        search_tool(),
        read_tool(),
        invoke_tool(),
        super::iyw_image_schema::tool(),
        super::iyw_image_models::tool(),
        super::iyw_video::tool(),
        super::iyw_video_models::tool(),
        super::iyw_fetch::tool(),
        super::iyw_upload::tool(),
        knowledge_tool(),
        memory_tool(),
        connector_tool(),
        super::extension_management::tool(),
    ]
}

fn connector_tool() -> Value {
    json!({
        "name": CONNECTOR_TOOL,
        "annotations": {"readOnlyHint": false, "destructiveHint": true, "openWorldHint": true},
        "description": "Manage this host's MCP connectors. List installed, search or install from market, import one local mcpServers JSON entry by server_id and config_path, check a connection, enable or disable for this conversation or globally, uninstall, or publish a portable plugin. Import starts globally disabled. Select with set_current_conversation and verify conversation_status. A check probes the service independently and may start a process. Neither a successful check nor projected_revision proves the live session exposes its tools. Host confirmation is required for import, probe, install, removal, global changes, migration and publishing. Never send credentials or tokens. Configure secrets in the connector UI. Manage Skills and installed plugins with manage_iyw_extensions.",
        "inputSchema": {
            "type": "object",
            "required": ["operation"],
            "definitions": {
                "plugin_files": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": 512,
                    "items": {
                        "type": "object",
                        "required": ["path", "contentBase64", "size"],
                        "properties": {
                            "path": {"type": "string", "maxLength": 1024},
                            "contentBase64": {"type": "string", "description": "Local host input only. The host decodes files and PUTs their bytes directly to TOS; Fusion receives only manifests and upload IDs. For large packages use the per-file direct-upload workflow in iyw-capability-gateway."},
                            "size": {"type": "integer", "minimum": 0}
                        },
                        "additionalProperties": false
                    }
                }
            },
            "properties": {
                "operation": {"type": "string", "enum": ["installed_list", "conversation_status", "import_local", "check", "market_search", "market_detail", "install_market", "uninstall", "set_current_conversation", "set_global_enabled", "publish_plugin", "publish_plugin_version", "update_market_metadata", "delete_market_item"]},
                "config_path": {"type":"string","minLength":1,"maxLength":4096,"description":"Absolute path to a trusted local JSON file containing mcpServers. Do not send its contents."},
                "query": {"type": "string", "maxLength": 256},
                "provider_id": {"type": "string", "maxLength": 64},
                "server_id": {"type": "string", "maxLength": 128},
                "option_id": {"type": "string", "maxLength": 128},
                "protocol": {"type": "string", "maxLength": 32},
                "parameter_values": {"type": "object", "additionalProperties": true},
                "limit": {"type": "integer", "minimum": 1, "maximum": 50},
                "offset": {"type": "integer", "minimum": 0},
                "enabled": {"type": "boolean"},
                "request": {"type": "object", "additionalProperties": true},
                "market_id": {"type": "string", "maxLength": 64}
            },
            "oneOf": [
                {"properties": {"operation": {"const": "installed_list"}}, "additionalProperties": false},
                {"properties": {"operation": {"const": "conversation_status"}}, "additionalProperties": false},
                {"required": ["server_id","config_path"], "properties": {"operation": {"const":"import_local"}, "server_id":{"type":"string"}, "config_path":{"type":"string"}}, "additionalProperties":false},
                {"required": ["server_id"], "properties": {"operation": {"const":"check"}, "server_id":{"type":"string"}}, "additionalProperties":false},
                {"properties": {"operation": {"const": "market_search"}, "query": {"type": "string", "maxLength": 256}, "provider_id": {"type": "string"}, "limit": {"type": "integer", "minimum": 1, "maximum": 50}, "offset": {"type": "integer", "minimum": 0}}, "additionalProperties": false},
                {"required": ["provider_id", "server_id"], "properties": {"operation": {"const": "market_detail"}, "provider_id": {"type": "string"}, "server_id": {"type": "string"}}, "additionalProperties": false},
                {"required": ["provider_id", "server_id", "option_id", "protocol"], "properties": {"operation": {"const": "install_market"}, "provider_id": {"type": "string"}, "server_id": {"type": "string"}, "option_id": {"type": "string"}, "protocol": {"type": "string"}, "parameter_values": {"type": "object"}}, "additionalProperties": false},
                {"required": ["server_id"], "properties": {"operation": {"const": "uninstall"}, "server_id": {"type": "string"}}, "additionalProperties": false},
                {"required": ["server_id", "enabled"], "properties": {"operation": {"const": "set_current_conversation"}, "server_id": {"type": "string"}, "enabled": {"type": "boolean"}}, "additionalProperties": false},
                {"required": ["server_id", "enabled"], "properties": {"operation": {"const": "set_global_enabled"}, "server_id": {"type": "string"}, "enabled": {"type": "boolean"}}, "additionalProperties": false},
                {"required": ["request"], "properties": {"operation": {"const": "publish_plugin"}, "request": {"type": "object", "required": ["slug", "displayName", "summary", "category", "tags", "visibility", "version", "changelog", "files"], "properties": {"slug": {"type": "string", "maxLength": 128}, "displayName": {"type": "string", "maxLength": 255}, "summary": {"type": "string", "maxLength": 4000}, "category": {"type": "string"}, "iconUrl": {"type": ["string", "null"]}, "tags": {"type": "array", "items": {"type": "string"}}, "visibility": {"type": "string", "enum": ["public", "private"]}, "audience": {"type": "string", "enum": ["global_market", "organization", "owner_private"]}, "version": {"type": "string", "maxLength": 64}, "changelog": {"type": "string", "maxLength": 10000}, "dependencies": {"type": "array", "items": {"type": "object", "required": ["slug", "version"], "properties": {"slug": {"type": "string"}, "version": {"type": "string"}}}}, "files": {"$ref": "#/definitions/plugin_files"}}, "additionalProperties": false}}, "additionalProperties": false},
                {"required": ["request"], "properties": {"operation": {"const": "publish_plugin_version"}, "request": {"type": "object", "required": ["id", "version", "changelog", "files"], "properties": {"id": {"type": "string"}, "version": {"type": "string", "maxLength": 64}, "changelog": {"type": "string", "maxLength": 10000}, "dependencies": {"type": "array", "items": {"type": "object", "required": ["slug", "version"], "properties": {"slug": {"type": "string"}, "version": {"type": "string"}}}}, "files": {"$ref": "#/definitions/plugin_files"}}, "additionalProperties": false}}, "additionalProperties": false},
                {"required": ["request"], "properties": {"operation": {"const": "update_market_metadata"}, "request": {"type": "object", "required": ["id", "displayName", "summary", "category", "tags", "visibility", "audience"], "properties": {"id": {"type": "string"}, "displayName": {"type": "string"}, "summary": {"type": "string"}, "category": {"type": "string"}, "iconUrl": {"type": ["string", "null"]}, "tags": {"type": "array", "items": {"type": "string"}}, "visibility": {"type": "string", "enum": ["public", "private"]}, "audience": {"type": "string", "enum": ["global_market", "organization", "owner_private"]}}, "additionalProperties": false}}, "additionalProperties": false},
                {"required": ["market_id"], "properties": {"operation": {"const": "delete_market_item"}, "market_id": {"type": "string"}}, "additionalProperties": false}
            ],
            "additionalProperties": false
        }
    })
}

fn search_tool() -> Value {
    let mut tool = json!({
        "name": SEARCH_TOOL,
        "annotations": {"readOnlyHint": true, "destructiveHint": false, "openWorldHint": true},
        "description": "Discover local host and signed-in remote capabilities. The live account overview refreshes every 15 minutes. Use it and visible tools for introductions without discovery. Report pending, stale or unavailable status honestly. For a requested complete list or group use source=remote, mode=browse, omit query and follow next_cursor within scope. Listings need no member reads. For tasks, prefer complete direct tools. Submit independent searches together in one response. A local match with schema_loaded=true includes its full description and input_schema. Use it directly. For large groups narrow by group_id and optional capability_family from capability_facets. Read missing definitions together. Reuse complete schemas and usage. Invoke members only. Results describe tools, not business data. Empty or degraded search cannot establish absence. Browse works without a semantic index. Never guess IDs or namespaces.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "query": {"type": "string", "minLength": 1, "maxLength": 256, "description": "Required in search mode: focused action/object keywords. Omit in browse mode. Search capabilities here; use search_iyw_knowledge for document content."},
                "mode": {"type": "string", "enum": ["search", "browse"], "default": "search", "description": "browse requires source=remote and no query; use only for an explicitly requested complete list or relevant group members, not a general capability introduction."},
                "capability_family": {"type": "string", "minLength": 1, "maxLength": 128, "description": "Optional remote search/browse filter: copy an exact capability_facets key from the group read, such as search or detail; requires source=remote. Keep it unchanged when paging."},
                "group_id": {"type": "string", "minLength": 1, "maxLength": CAPABILITY_ID_MAX_CHARS, "description": "Exact opaque capability_id of a returned remote group; requires source=remote. In search mode restricts candidates to group descendants; in browse mode lists direct members. Never supply the raw remote ID."},
                "cursor": {"type": "string", "minLength": 1, "maxLength": 128, "description": "Browse only: copy next_cursor from search or group read with the same group_id and capability_family. Account/catalog changes may require restarting browse."},
                "limit": {"type": "integer", "minimum": 1, "maximum": 20, "default": 8, "description": "Maximum candidates per selected source; all may return up to twice this number. Prefer a small precise result set."},
                "source": {"type": "string", "enum": ["all", "local", "remote"], "default": "all", "description": "local never waits for the network; remote discovers signed-in business capabilities; all searches both."}
            },
            "additionalProperties": false
        }
    });
    tool["description"] = json!(format!(
        "{}\n\n{}\n\n{}",
        tool["description"].as_str().unwrap_or_default(),
        super::remote_mcp::CAPABILITY_ROUTING_INSTRUCTIONS.trim(),
        super::remote_mcp::SOCIAL_ROUTING_INSTRUCTIONS.trim()
    ));
    tool
}

fn read_tool() -> Value {
    json!({
        "name": READ_TOOL,
        "annotations": {"readOnlyHint": true, "destructiveHint": false, "openWorldHint": true},
        "description": "Read the full instructions/schema for an opaque capability_id copied from search, a group member or an advertised memory mapping. Direct tools already carry their definitions and need no read; no image-generation capability_id exists. Remote groups give workflow and member capability_id. Large groups return paged summaries, schema_loaded=false, member counts and capability_facets. Request independent missing definitions together before invocation, or search with source=remote, group_id=the group capability_id, focused query and optional capability_family. Only fully loaded members contain input_schema and usage including use_when, argument_sources and result_summary. Read all relevant nested constraints and obtain required business IDs from documented prerequisites or the user. A member fully described in this result needs no additional read. Reuse definitions through the conversation; a remote TOOL_CHANGED with execution_status=not_started requires rereading the old capability_id and using the current ID returned here. The host supplies remote versions. remote_catalog_expired requires one fresh search. Metadata reads execute no business operation and never authorize replaying an uncertain call. Memory invoked through the catalog still needs policy preflight; manage_iyw_memory handles it automatically. Unknown callable identity ends this route; do not guess another namespace.",
        "inputSchema": {
            "type": "object",
            "required": ["capability_id"],
            "properties": {"capability_id": {
                "type": "string", "minLength": 1,
                "maxLength": CAPABILITY_ID_MAX_CHARS,
                "description": "Copy an opaque capability_id exactly from this session's search/group result, current remote overview or advertised memory mapping. Never derive an ID from a tool name, add .v1, or put a direct tool's name here."
            }},
            "additionalProperties": false
        }
    })
}

fn invoke_tool() -> Value {
    json!({
        "name": INVOKE_TOOL,
        "description": "Execute a local or remote catalog capability by its exact returned capability_id and schema-matching arguments. Read its full description/input_schema once. Reuse a local search definition marked schema_loaded=true, a full member in a group read, or a previous complete read. Groups are not invocable. The host routes and supplies remote tool_id/tool_version; never put these routing fields in business arguments. Preserve declared types, enums, prerequisites, authorization and parameter sources. Inspect MCP isError and business status/data; queued is not complete. A capability_schema_mismatch or remote INVALID_ARGUMENTS with execution_status=not_started allows one correction from the read schema and field hints. Remote TOOL_CHANGED with not_started requires rereading the old capability_id and using the returned current member ID. remote_catalog_expired allows fresh discovery before an unstarted operation. Never automatically repeat writes after timeout, cancellation or unknown outcome: check original task/idempotency evidence. A backend failure is not a renamed tool. Unknown callable identity ends this route. Echo an earlier iyw_delivery_receipt only as top-level delivery_ack on the next real invocation, never inside arguments or in a fabricated acknowledgement call.",
        "inputSchema": {
            "type": "object",
            "required": ["capability_id", "arguments"],
            "properties": {
                "capability_id": {"type": "string", "minLength": 1,
                    "maxLength": CAPABILITY_ID_MAX_CHARS,
                    "description": "Exact opaque ID from this session's catalog results, whose full schema you have read. A direct tool name or an ID inferred from naming conventions is invalid."},
                "arguments": {"type": "object", "description": "JSON object matching the capability's input_schema exactly. Put its business fields directly here; do not send a JSON string, copy the schema, or add an extra parameters/arguments wrapper unless that schema declares one."},
                "delivery_ack": {"type": "string", "minLength": 1, "maxLength": 128}
            },
            "additionalProperties": false
        }
    })
}

fn knowledge_tool() -> Value {
    json!({
        "name": KNOWLEDGE_TOOL,
        "description": "Search IYW document knowledge directly. When the user attaches knowledge sources to a message, search them before producing the requested answer or deliverable: copy their exact iyw-knowledge://source/ references into sourceRefs. Earlier messages' references remain searchable; select or combine the sets needed for the current question. The host validates that every reference was attached in this conversation for the current account/workspace, then searches only those files/folders and descendants. This does not replace the conversation's default scope. Without sourceRefs, existing conversation scope and optional-filter behavior remain unchanged; filters cannot expand that scope. Use a focused query, request only enough results, cite real document names, and reuse relevant evidence. Distinguish empty results from failures; do not broaden automatically. This searches document content, not tool definitions or personal memory.",
        "inputSchema": {
            "type": "object",
            "required": ["query"],
            "examples": [{"query": "product design requirements", "limit": 5}],
            "properties": {
                "query": {"type": "string", "minLength": 1, "maxLength": 4096, "description": "The focused question or concepts to retrieve; do not paste the entire conversation."},
                "sourceRefs": {"type": "array", "minItems": 1, "maxItems": 32, "items": {"type": "string", "maxLength": 512}, "description": "Exact iyw-knowledge://source/ references attached by the user in current or earlier messages. Select a message's set or combine sets as needed. These explicit references take precedence for this search without changing defaults. Do not invent references. Omit category/folderId/fileId when using sourceRefs."},
                "category": {"type": "integer", "default": 0, "description": "Known numeric category code. Omit to use the default; do not invent category names or codes."},
                "folderId": {"type": ["string", "integer", "null"], "description": "Optional exact folder ID. Preserve numeric-looking IDs as strings to avoid precision loss. Omit when a conversation selection exists; not a filesystem path."},
                "fileId": {"type": ["string", "null"], "description": "Optional exact document ID as a string, including numeric-looking IDs. Omit when unrestricted; not an integer or a file path."},
                "limit": {"type": "integer", "minimum": 1, "maximum": 100, "default": 10, "description": "Maximum results requested; prefer the smallest useful set."},
                "denseWeight": {"type": "number", "minimum": 0, "maximum": 1, "default": 0.5, "description": "Retrieval weighting. Omit to keep the default 0.5 unless the task needs explicit tuning."}
            },
            "additionalProperties": false
        }
    })
}

fn memory_tool() -> Value {
    let operations = MEMORY_CAPABILITIES.map(|(operation, _)| operation);
    let read_targets = MEMORY_CAPABILITIES
        .iter()
        .map(|(operation, id)| format!("{operation}={id}"))
        .collect::<Vec<_>>()
        .join("; ");
    json!({
        "name": MEMORY_TOOL,
        "description": "One entry for memory recall, learning, correction and maintenance. Common operations use inline parameters; others require one read of their mapped capability schema. Reuse relevant memory, append explicit durable user facts, propose uncertain observations, and retire only exact entries disproved by current evidence. Handle routine candidates and reviews during related work without asking the user to maintain queues. Never treat model suggestions, age or low usage as proof; never store secrets, sensitive inferences or transient tasks. Writes require successful receipts; revision conflicts require fresh reads. Retirement preserves history. Unavailable memory must not block the task or trigger direct file edits. Detailed workflows, limits and examples: iyw-capability-gateway/references/memory-and-learning.md and memory-examples.md.",
        "inputSchema": {
            "type": "object",
            "required": ["operation"],
            "examples": [{"operation": "recall", "parameters": {"query": "prior project decisions", "limit": 3}}],
            "properties": {
                "operation": {
                    "type": "string",
                    "enum": operations,
                    "description": format!("recall, append, propose, retire and documents.read use the inline parameters below. For other operations only, read the matching capability_id once with read_iyw_capability: {read_targets}")
                },
                "parameters": super::iyw_memory::parameters_schema()
            },
            "additionalProperties": false
        }
    })
}
