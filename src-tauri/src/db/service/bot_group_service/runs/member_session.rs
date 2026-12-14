use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, IntoActiveModel, QueryFilter, Set,
};

use crate::db::entities::bot_group::{group, member, member_session, profile, topic};
use crate::db::entities::conversation::{self, ConversationKind};
use crate::db::entities::folder::{self, FolderKind};
use crate::db::error::DbError;
use crate::db::service::conversation_service;
use crate::models::AgentType;

use super::member_workspace;

pub(super) async fn ensure_member_session<C: ConnectionTrait>(
    conn: &C,
    group: &group::Model,
    topic: &topic::Model,
    bot_id: i32,
) -> Result<i32, DbError> {
    let bot = require_enabled_bot(conn, bot_id).await?;
    let membership = member::Entity::find_by_id((group.id, bot_id))
        .one(conn)
        .await?
        .ok_or_else(|| DbError::Validation("Bot is not a member of this group".into()))?;
    let root = folder::Entity::find_by_id(group.folder_id)
        .filter(folder::Column::Kind.is_in([FolderKind::Regular, FolderKind::Chat]))
        .filter(folder::Column::DeletedAt.is_null())
        .one(conn)
        .await?
        .ok_or_else(|| DbError::Validation("Group folder is unavailable".into()))?;
    if root.kind == FolderKind::Chat && group.conversation_id.is_none() {
        return Err(DbError::Validation("Missing parent chat".into()));
    }
    let workspace = member_workspace::reserve(conn, membership, (&root, &bot)).await?;
    let existing = find_member_session(conn, topic.id, bot_id).await?;
    if let Some((mapping, prior)) = &existing {
        // 旧版共享目录的聊天和重新入群前的会话只保留历史，不能恢复到新目录。
        if prior.deleted_at.is_none()
            && prior.agent_type == bot.agent_type
            && prior.folder_id == workspace.id
        {
            return Ok(mapping.conversation_id);
        }
    }
    let conversation = create_conversation(conn, group, topic, &bot, workspace.id).await?;
    persist_member_mapping(
        conn,
        existing.map(|item| item.0),
        topic.id,
        bot_id,
        conversation,
    )
    .await
}

async fn find_member_session<C: ConnectionTrait>(
    conn: &C,
    topic_id: i32,
    bot_id: i32,
) -> Result<Option<(member_session::Model, conversation::Model)>, DbError> {
    let Some(session) = member_session::Entity::find()
        .filter(member_session::Column::TopicId.eq(topic_id))
        .filter(member_session::Column::BotId.eq(bot_id))
        .one(conn)
        .await?
    else {
        return Ok(None);
    };
    let conversation = conversation::Entity::find_by_id(session.conversation_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound("Bot member conversation".into()))?;
    if conversation.kind != ConversationKind::BotGroup {
        return Err(DbError::Validation(
            "Bot member conversation no longer matches its group".into(),
        ));
    }
    Ok(Some((session, conversation)))
}

async fn require_enabled_bot<C: ConnectionTrait>(
    conn: &C,
    bot_id: i32,
) -> Result<profile::Model, DbError> {
    let bot = profile::Entity::find_by_id(bot_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot profile {bot_id}")))?;
    if !bot.enabled {
        return Err(DbError::Validation(format!("Bot {} is disabled", bot.name)));
    }
    Ok(bot)
}

async fn create_conversation<C: ConnectionTrait>(
    conn: &C,
    group: &group::Model,
    topic: &topic::Model,
    bot: &profile::Model,
    workspace_folder_id: i32,
) -> Result<i32, DbError> {
    let agent_type = AgentType::from_wire(&bot.agent_type)
        .ok_or_else(|| DbError::Validation("Bot uses an unknown Agent type".into()))?;
    let title = Some(format!("{} / {} / {}", group.name, topic.title, bot.name));
    let conversation = conversation_service::create_bot_group_session(
        conn,
        workspace_folder_id,
        agent_type,
        title,
    )
    .await?;
    Ok(conversation.id)
}

async fn persist_member_mapping<C: ConnectionTrait>(
    conn: &C,
    existing: Option<member_session::Model>,
    topic_id: i32,
    bot_id: i32,
    conversation_id: i32,
) -> Result<i32, DbError> {
    if let Some(mapping) = existing {
        let mut active = mapping.into_active_model();
        active.conversation_id = Set(conversation_id);
        active.created_at = Set(Utc::now());
        active.update(conn).await?;
    } else {
        member_session::ActiveModel {
            topic_id: Set(topic_id),
            bot_id: Set(bot_id),
            conversation_id: Set(conversation_id),
            created_at: Set(Utc::now()),
        }
        .insert(conn)
        .await?;
    }
    Ok(conversation_id)
}
