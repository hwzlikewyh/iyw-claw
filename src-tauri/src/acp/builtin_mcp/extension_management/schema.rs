use serde_json::{json, Value};

const OPERATIONS: &[(&str, &[&str], &[&str])] = &[
    ("list_skills", &[], &["query", "offset"]),
    ("list_plugins", &[], &["query", "offset"]),
    ("market_search", &[], &["query", "page"]),
    ("install_skill", &["market_id", "version"], &[]),
    ("import_skill", &["skill_id", "scope", "directory"], &[]),
    ("set_skill_enabled", &["skill_id", "scope", "enabled"], &[]),
    ("uninstall_skill", &["skill_id", "scope"], &[]),
    (
        "install_plugin",
        &["market_id", "version", "plugin_slug"],
        &[],
    ),
    ("set_plugin_enabled", &["plugin_slug", "enabled"], &[]),
    ("plugin_status", &["plugin_slug"], &[]),
    ("check_plugin", &["plugin_slug"], &[]),
    (
        "configure_plugin",
        &["plugin_slug", "connector_key", "values"],
        &[],
    ),
    ("uninstall_plugin", &["market_id", "plugin_slug"], &[]),
];

pub(in crate::acp::builtin_mcp) fn tool() -> Value {
    let names: Vec<_> = OPERATIONS.iter().map(|entry| entry.0).collect();
    let branches: Vec<_> = OPERATIONS
        .iter()
        .map(|(name, required, optional)| {
            let mut properties = json!({"operation":{"enum":[name]}});
            for key in required.iter().chain(optional.iter()) {
                properties[*key] = json!({});
            }
            let mut branch = json!({"properties":properties,"additionalProperties":false});
            if !required.is_empty() {
                branch["required"] = json!(required);
            }
            branch
        })
        .collect();
    json!({
        "name": super::super::tool_identity::EXTENSION_TOOL,
        "annotations":{"readOnlyHint":false,"destructiveHint":true,"openWorldHint":true},
        "description":"Manage installed Skills and plugins on this host. Search the signed-in market for exact IDs and versions. Install Skills, expert packs or official v2 plugins. Import a new Skill directory containing SKILL.md. Use plugin_status to inspect required parameters, configure_plugin for declared non-sensitive fields and check_plugin to verify tools. Enable or disable for the current Agent, with plugin activation scoped to this workspace. Uninstall only on explicit request. Host confirmation is required. Recheck inventory and actual capability availability. For MCP use manage_iyw_connectors.",
        "inputSchema":{
            "type":"object","required":["operation"],"additionalProperties":false,
            "properties":{
                "operation":{"type":"string","enum":names},
                "query":{"type":"string","maxLength":256},
                "offset":{"type":"integer","minimum":0,"description":"Use next_offset from local inventory."},
                "page":{"type":"integer","minimum":1},
                "market_id":{"type":"string","pattern":"^[1-9][0-9]{0,18}$"},
                "version":{"type":"string","minLength":1,"maxLength":64},
                "skill_id":{"type":"string","minLength":1,"maxLength":128},
                "scope":{"type":"string","enum":["global","project"]},
                "directory":{"type":"string","minLength":1,"maxLength":4096,"description":"Absolute path on the host to the specific Skill folder."},
                "plugin_slug":{"type":"string","minLength":1,"maxLength":128},
                "connector_key":{"type":"string","minLength":1,"maxLength":128},
                "values":{"type":"object","minProperties":1,"maxProperties":32,"additionalProperties":{"type":"string","maxLength":4096},"description":"Only declared non-sensitive parameters from plugin_status. Never submit tokens, secrets, passwords or authorization headers."},
                "enabled":{"type":"boolean"}
            },
            "oneOf":branches
        }
    })
}
