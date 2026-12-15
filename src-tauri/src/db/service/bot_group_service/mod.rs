mod access;
mod audience;
mod deletion;
mod groups;
mod profiles;
mod runs;
mod topics;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::models::AgentType;

pub(crate) use access::{member_access, require_workspace, resolve_session};
pub use deletion::{delete_bot_item, BotDeleteTarget};
pub(crate) use groups::conversation::stop_for_parent;
pub use groups::conversation::{add_conversation_bot, get_conversation_bot_group};
pub use groups::{add_member, create_group, get_group, list_groups, remove_member, update_group};
pub use profiles::{create_profile, list_profiles, update_profile};
pub use runs::{
    claim_step, complete_step, fail_step, get_active_runs, get_run_history, mark_step_running,
    mark_step_waiting, record_step_progress, resume_step, start_run, stop_run, StartRunInput,
};
pub(crate) use runs::{is_scheduled, pending_steps, RoundPlan};
pub use topics::{create_topic, list_messages};

pub(crate) const MAX_GROUP_MEMBERS: usize = 16;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BotGroupReplyMode {
    Selected,
    All,
    Mention,
}

impl BotGroupReplyMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Selected => "selected",
            Self::All => "all",
            Self::Mention => "mention",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BotProfileInfo {
    pub id: i32,
    pub name: String,
    pub description: String,
    pub agent_type: AgentType,
    pub model_id: Option<String>,
    pub avatar: i32,
    pub persona: String,
    pub enabled: bool,
    pub capabilities: BotCapabilityCeiling,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BotCapabilityCeiling {
    pub host_read: bool,
    pub host_write: bool,
    pub terminal: bool,
    pub mcp: bool,
}

impl BotCapabilityCeiling {
    pub const fn full_access() -> Self {
        Self {
            host_read: true,
            host_write: true,
            terminal: true,
            mcp: true,
        }
    }

    pub const fn allows(self, capability: crate::acp::capability_policy::Capability) -> bool {
        match capability {
            crate::acp::capability_policy::Capability::HostRead => self.host_read,
            crate::acp::capability_policy::Capability::HostWrite => self.host_write,
            crate::acp::capability_policy::Capability::Terminal => self.terminal,
            crate::acp::capability_policy::Capability::Mcp => self.mcp,
            crate::acp::capability_policy::Capability::HostExecution => {
                self.host_read || self.host_write || self.terminal
            }
            _ => true,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BotGroupMemberInfo {
    pub bot: BotProfileInfo,
    pub sort_order: i32,
    pub workspace: Option<BotWorkspace>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BotWorkspace {
    pub folder_id: i32,
    pub path: String,
    pub branch: Option<String>,
}

impl From<&crate::db::entities::folder::Model> for BotWorkspace {
    fn from(row: &crate::db::entities::folder::Model) -> Self {
        Self {
            folder_id: row.id,
            path: row.path.clone(),
            branch: row.git_branch.clone(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BotGroupTopicInfo {
    pub id: i32,
    pub group_id: i32,
    pub title: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BotGroupInfo {
    pub id: i32,
    pub conversation_id: Option<i32>,
    pub name: String,
    pub folder_id: i32,
    pub folder_path: String,
    pub reply_mode: BotGroupReplyMode,
    pub selected_bot_id: Option<i32>,
    pub members: Vec<BotGroupMemberInfo>,
    pub topics: Vec<BotGroupTopicInfo>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BotGroupMessageInfo {
    pub id: i32,
    pub topic_id: i32,
    pub run_id: Option<i32>,
    pub run_step_id: Option<i32>,
    pub client_message_id: Option<String>,
    pub sender_kind: String,
    pub bot_id: Option<i32>,
    pub bot_name: Option<String>,
    pub bot_avatar: Option<i32>,
    pub content: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BotGroupRunStepInfo {
    pub id: i32,
    pub run_id: i32,
    pub bot: BotProfileInfo,
    pub conversation_id: i32,
    pub workspace: Option<BotWorkspace>,
    pub parent_step_id: Option<i32>,
    pub handoff_depth: i32,
    pub status: String,
    pub baseline_turn_count: i32,
    pub connection_id: Option<String>,
    pub claimed_at: Option<DateTime<Utc>>,
    pub error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BotGroupRunInfo {
    pub rounds: Option<usize>,
    pub members_per_round: Option<usize>,
    pub id: i32,
    pub topic_id: i32,
    pub root_message_id: i32,
    pub state: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub failure: Option<String>,
    pub steps: Vec<BotGroupRunStepInfo>,
}
