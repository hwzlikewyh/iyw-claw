use sea_orm::{ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait, QueryFilter};

use crate::db::entities::bot_group::{group, member, member_session, profile, topic};
use crate::db::entities::conversation::{self, ConversationKind};
use crate::db::entities::folder;
use crate::db::error::DbError;
use crate::models::AgentType;

use super::profiles::capability_ceiling;
use super::runs::member_workspace;
use super::BotCapabilityCeiling;

pub(crate) struct MemberAccess {
    pub bot: profile::Model,
    pub root: folder::Model,
    pub workspace: folder::Model,
    pub external_id: Option<String>,
}

impl MemberAccess {
    pub(crate) fn capabilities(&self) -> BotCapabilityCeiling {
        capability_ceiling(&self.bot)
    }
}

fn unavailable() -> DbError {
    DbError::Validation("Bot session is no longer bound to an active member workspace".into())
}

// 只有普通会话返回 None。失效的成员绑定必须拒绝访问，不能按普通会话处理。
pub(crate) async fn member_access<C: ConnectionTrait>(
    conn: &C,
    conversation_id: i32,
) -> Result<Option<MemberAccess>, DbError> {
    let session = conversation::Entity::find_by_id(conversation_id)
        .one(conn)
        .await?
        .ok_or_else(unavailable)?;
    if session.kind != ConversationKind::BotGroup {
        return Ok(None);
    }
    let mapping = member_session::Entity::find()
        .filter(member_session::Column::ConversationId.eq(conversation_id))
        .one(conn)
        .await?
        .ok_or_else(unavailable)?;
    let bot = profile::Entity::find_by_id(mapping.bot_id)
        .one(conn)
        .await?
        .ok_or_else(unavailable)?;
    if !bot.enabled || session.agent_type != bot.agent_type || session.deleted_at.is_some() {
        return Err(unavailable());
    }
    let topic = topic::Entity::find_by_id(mapping.topic_id)
        .one(conn)
        .await?
        .ok_or_else(unavailable)?;
    let membership = member::Entity::find_by_id((topic.group_id, bot.id))
        .one(conn)
        .await?
        .ok_or_else(unavailable)?;
    if membership.workspace_folder_id != Some(session.folder_id) {
        return Err(unavailable());
    }
    let group = group::Entity::find_by_id(topic.group_id)
        .one(conn)
        .await?
        .ok_or_else(unavailable)?;
    super::groups::conversation::validate_binding(conn, &group).await?;
    let root = folder::Entity::find_by_id(group.folder_id)
        .one(conn)
        .await?
        .ok_or_else(unavailable)?;
    let workspace = folder::Entity::find_by_id(session.folder_id)
        .one(conn)
        .await?
        .ok_or_else(unavailable)?;
    member_workspace::check_binding(&root, &workspace)?;
    Ok(Some(MemberAccess {
        bot,
        root,
        workspace,
        external_id: session.external_id,
    }))
}

pub(crate) async fn require_workspace<C: ConnectionTrait>(
    conn: &C,
    identity: (i32, i32),
) -> Result<MemberAccess, DbError> {
    let (conversation_id, bot_id) = identity;
    member_access(conn, conversation_id)
        .await?
        .filter(|access| access.bot.id == bot_id)
        .ok_or_else(unavailable)
}

pub(crate) async fn resolve_session(
    conn: &DatabaseConnection,
    (requested, resolved): (Option<i32>, Option<i32>),
    (agent, external_id, working_dir): (AgentType, Option<&str>, Option<&str>),
) -> Result<Option<BotCapabilityCeiling>, DbError> {
    if let Some(id) = requested.filter(|id| *id > 0 && Some(*id) != resolved) {
        if conversation::Entity::find_by_id(id)
            .filter(conversation::Column::Kind.eq(ConversationKind::BotGroup))
            .one(conn)
            .await?
            .is_some()
        {
            return Err(unavailable());
        }
    }
    let access = match resolved {
        Some(id) => member_access(conn, id).await?,
        None => None,
    };
    let Some(access) = access else {
        return Ok(None);
    };
    if agent.as_wire().as_ref() != access.bot.agent_type
        || requested != resolved
        || external_id != access.external_id.as_deref()
        || working_dir != Some(access.workspace.path.as_str())
    {
        return Err(unavailable());
    }
    member_workspace::validate(&access).await?;
    Ok(Some(access.capabilities()))
}
