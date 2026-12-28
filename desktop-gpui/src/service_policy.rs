use super::{Duration, Value, MAX_RESPONSE};

pub(super) const DEFAULT_TIMEOUT: Duration = Duration::from_secs(45);

pub(super) fn timeout(command: &str, data: &Value) -> Duration {
    let seconds = match command {
        "acp_prompt" | "acp_fork" => 60,
        "send_artifact_to_channels" => 300,
        "mcp_connector_check" => 80,
        "health" => 4,
        "inspect_request_host" => 10,
        "acp_side_question" if data["request"]["action"] == "ask" => 210,
        "acp_side_question" => 20,
        "acp_prepare_session" | "acp_reserve_prepared_workspace" | "acp_cancel_prepared_session" => 3,
        "bootstrap_init_status" | "poll_chat_channel_qr" => 120,
        "backup_create_ticket" | "backup_inspect" | "backup_restore_stage"
        | "backup_scan_external_conflicts" => 3600,
        "submit_log_report" => 780,
        "update_chat_channel" | "connect_chat_channel" | "wecom_start_auth" => 420,
        "full_loop_chat_channel" => 180,
        "acp_download_agent_binary" | "acp_prepare_npx_agent" | "acp_install_uv_tool"
        | "officecli_install" | "internet_tool_install" | "internet_tools_install_channels" => 630,
        "internet_tools_agent_reach_doctor" | "internet_tools_opencli_doctor"
        | "internet_tools_import_browser" => 150,
        "agent_version_center_install_agent" | "agent_version_center_install_tool"
        | "acp_uninstall_agent" => 900,
        "browser_install_full_engine" => 31 * 60,
        "bootstrap_initialize" | "skill_market_install" => 1800,
        _ => return DEFAULT_TIMEOUT,
    };
    Duration::from_secs(seconds)
}

pub(super) fn response_limit(command: &str) -> u64 {
    match command {
        "prepare_chat_image" | "read_file_base64" => {
            crate::attachment::MAX_IMAGE_BYTES.div_ceil(3) * 4 + 65_536
        }
        "read_display_asset" => 20 * 1024 * 1024,
        _ => MAX_RESPONSE,
    }
}
