use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ActiveValue::NotSet, ColumnTrait, DatabaseConnection, EntityTrait,
    IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder, Set,
};

use crate::db::entities::bot_group::{group, member_session, profile};
use crate::db::error::DbError;
use crate::models::AgentType;

use super::{BotCapabilityCeiling, BotProfileInfo};

pub async fn list_profiles(conn: &DatabaseConnection) -> Result<Vec<BotProfileInfo>, DbError> {
    let rows = profile::Entity::find()
        .filter(profile::Column::DeletedName.is_null())
        .order_by_asc(profile::Column::Name)
        .all(conn)
        .await?;
    rows.into_iter().map(profile_info).collect()
}

const AVATAR_COUNT: i32 = 12;

fn validate_preferences(
    (model, avatar): (Option<String>, Option<i32>),
) -> Result<(Option<String>, Option<i32>), DbError> {
    let model = model.map(|id| id.trim().to_owned());
    if model
        .as_ref()
        .is_some_and(|id| id.len() > 256 || id.chars().any(char::is_control))
        || avatar.is_some_and(|index| !(0..AVATAR_COUNT).contains(&index))
    {
        return Err(DbError::Validation("Invalid Bot model or avatar".into()));
    }
    Ok((model, avatar))
}

pub async fn create_profile(
    conn: &DatabaseConnection,
    name: String,
    description: String,
    agent_type: AgentType,
    persona: String,
    preferences: (Option<String>, Option<i32>),
    capabilities: BotCapabilityCeiling,
) -> Result<BotProfileInfo, DbError> {
    let (model_id, avatar) = validate_preferences(preferences)?;
    let (name, description, persona) = validate_profile(name, description, persona)?;
    let now = Utc::now();
    let row = profile::ActiveModel {
        id: NotSet,
        name: Set(name),
        deleted_name: Set(None),
        description: Set(description),
        agent_type: Set(agent_type.as_wire().into_owned()),
        model_id: Set(model_id.filter(|id| !id.is_empty())),
        avatar: Set(
            avatar.unwrap_or_else(|| i32::from(uuid::Uuid::new_v4().as_bytes()[0]) % AVATAR_COUNT)
        ),
        persona: Set(persona),
        enabled: Set(true),
        allow_host_read: Set(capabilities.host_read),
        allow_host_write: Set(capabilities.host_write),
        allow_terminal: Set(capabilities.terminal),
        allow_mcp: Set(capabilities.mcp),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(conn)
    .await?;
    profile_info(row)
}

pub async fn update_profile(
    conn: &DatabaseConnection,
    id: i32,
    name: String,
    description: String,
    agent_type: AgentType,
    persona: String,
    preferences: (Option<String>, Option<i32>),
    enabled: bool,
    capabilities: Option<BotCapabilityCeiling>,
) -> Result<BotProfileInfo, DbError> {
    let (model_id, avatar) = validate_preferences(preferences)?;
    let (name, description, persona) = validate_profile(name, description, persona)?;
    let txn = crate::db::begin_sqlite_write(conn).await?;
    if !enabled {
        let selected_group_count = group::Entity::find()
            .filter(group::Column::SelectedBotId.eq(id))
            .filter(group::Column::ReplyMode.eq("selected"))
            .count(&txn)
            .await?;
        if selected_group_count > 0 {
            return Err(DbError::Validation(
                "Choose another selected Bot before disabling this profile".into(),
            ));
        }
    }
    let row = profile::Entity::find_by_id(id)
        .filter(profile::Column::DeletedName.is_null())
        .one(&txn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot profile {id}")))?;
    let agent_wire = agent_type.as_wire();
    let agent_changed = row.agent_type != agent_wire.as_ref();
    if agent_changed {
        let session_count = member_session::Entity::find()
            .filter(member_session::Column::BotId.eq(id))
            .count(&txn)
            .await?;
        if session_count > 0 {
            return Err(DbError::Validation(
                "Create a new Bot to change the Agent after it has joined a topic".into(),
            ));
        }
    }
    let capabilities = capabilities.unwrap_or_else(|| capability_ceiling(&row));
    if !enabled || capabilities != capability_ceiling(&row) {
        super::runs::stop_member_steps(&txn, id, None).await?;
    }
    let mut active = row.into_active_model();
    active.name = Set(name);
    active.description = Set(description);
    active.agent_type = Set(agent_wire.into_owned());
    if let Some(id) = model_id {
        active.model_id = Set((!id.is_empty()).then_some(id));
    } else if agent_changed {
        active.model_id = Set(None);
    }
    if let Some(index) = avatar {
        active.avatar = Set(index);
    }
    active.persona = Set(persona);
    active.enabled = Set(enabled);
    active.allow_host_read = Set(capabilities.host_read);
    active.allow_host_write = Set(capabilities.host_write);
    active.allow_terminal = Set(capabilities.terminal);
    active.allow_mcp = Set(capabilities.mcp);
    active.updated_at = Set(Utc::now());
    let row = active.update(&txn).await?;
    txn.commit().await?;
    crate::acp::capability_policy::notify_runtime_policy_change();
    tracing::info!(bot_id = id, enabled, "[bot-groups] Bot profile updated");
    profile_info(row)
}

pub(super) fn profile_info(row: profile::Model) -> Result<BotProfileInfo, DbError> {
    let agent_type = AgentType::from_wire(&row.agent_type)
        .ok_or_else(|| DbError::Validation("Bot uses an unknown Agent type".into()))?;
    let capabilities = capability_ceiling(&row);
    Ok(BotProfileInfo {
        id: row.id,
        name: row.deleted_name.unwrap_or(row.name),
        description: row.description,
        agent_type,
        model_id: row.model_id,
        avatar: row.avatar,
        persona: row.persona,
        enabled: row.enabled,
        capabilities,
    })
}

pub(super) fn capability_ceiling(row: &profile::Model) -> BotCapabilityCeiling {
    BotCapabilityCeiling {
        host_read: row.allow_host_read,
        host_write: row.allow_host_write,
        terminal: row.allow_terminal,
        mcp: row.allow_mcp,
    }
}

fn validate_profile(
    name: String,
    description: String,
    persona: String,
) -> Result<(String, String, String), DbError> {
    let name = name.trim().to_string();
    if name.is_empty() || name.chars().count() > 48 || name.chars().any(char::is_control) {
        return Err(DbError::Validation(
            "Bot name must contain 1 to 48 characters".into(),
        ));
    }
    if name.eq_ignore_ascii_case("everyone") || name == "所有人" || name.contains('@') {
        return Err(DbError::Validation(
            "Bot 名称不能含有 @ 或使用全体成员的称呼".into(),
        ));
    }
    if description.chars().count() > 500 || persona.chars().count() > 4000 {
        return Err(DbError::Validation("Bot profile text is too long".into()));
    }
    Ok((
        name,
        description.trim().to_string(),
        persona.trim().to_string(),
    ))
}
