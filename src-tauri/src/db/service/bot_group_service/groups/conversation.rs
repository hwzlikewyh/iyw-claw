use chrono::Utc;
use sea_orm::{
    sea_query::Expr, ActiveModelTrait, ActiveValue::NotSet, ColumnTrait, ConnectionTrait,
    DatabaseConnection, EntityTrait, QueryFilter, Set,
};

use crate::db::entities::bot_group::{group, member, topic};
use crate::db::entities::conversation::{self, ConversationKind};
use crate::db::entities::folder::{self, FolderKind};
use crate::db::error::DbError;
use crate::db::service::conversation_query;

use super::{get_group, validate_members, BotGroupInfo};

pub(crate) async fn require_parent(
    conn: &impl ConnectionTrait,
    conversation_id: i32,
) -> Result<conversation::Model, DbError> {
    conversation::Entity::find_by_id(conversation_id)
        .filter(
            conversation::Column::Kind.is_in([ConversationKind::Regular, ConversationKind::Chat]),
        )
        .filter(conversation::Column::ParentId.is_null())
        .filter(conversation::Column::DeletedAt.is_null())
        .filter(conversation_query::live_folder())
        .filter(conversation_query::non_automation())
        .one(conn)
        .await?
        .ok_or_else(|| DbError::Validation("只能在可用的项目会话或独立对话中加入 Bot".into()))
}

pub(crate) async fn validate_binding(
    conn: &impl ConnectionTrait,
    room: &group::Model,
) -> Result<(), DbError> {
    let Some(id) = room.conversation_id else {
        return Ok(());
    };
    let parent = require_parent(conn, id).await?;
    if parent.folder_id != room.folder_id {
        return Err(DbError::Validation(
            "对话的项目已更改，无法继续使用原 Bot 工作区".into(),
        ));
    }
    Ok(())
}

async fn find(
    conn: &impl ConnectionTrait,
    conversation_id: i32,
) -> Result<Option<group::Model>, DbError> {
    Ok(group::Entity::find()
        .filter(group::Column::ConversationId.eq(conversation_id))
        .one(conn)
        .await?)
}

pub async fn get_conversation_bot_group(
    conn: &DatabaseConnection,
    conversation_id: i32,
) -> Result<Option<BotGroupInfo>, DbError> {
    let Some(room) = find(conn, conversation_id).await? else {
        return Ok(None);
    };
    validate_binding(conn, &room).await?;
    Ok(Some(get_group(conn, room.id).await?))
}

pub async fn add_conversation_bot(
    conn: &DatabaseConnection,
    conversation_id: i32,
    bot_id: i32,
) -> Result<BotGroupInfo, DbError> {
    let txn = crate::db::begin_sqlite_write(conn).await?;
    let parent = require_parent(&txn, conversation_id).await?;
    validate_members(&txn, &[bot_id]).await?;
    let room = match find(&txn, conversation_id).await? {
        Some(room) => {
            validate_binding(&txn, &room).await?;
            room
        }
        None => create_room(&txn, &parent).await?,
    };
    let id = room.id;
    super::members::attach(&txn, room, bot_id).await?;
    txn.commit().await?;
    crate::acp::capability_policy::notify_runtime_policy_change();
    tracing::info!(
        conversation_id,
        group_id = id,
        bot_id,
        "[bot-groups] Joined conversation"
    );
    get_group(conn, id).await
}

async fn create_room(
    conn: &impl ConnectionTrait,
    parent: &conversation::Model,
) -> Result<group::Model, DbError> {
    let root = folder::Entity::find_by_id(parent.folder_id)
        .filter(folder::Column::DeletedAt.is_null())
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound("Conversation folder".into()))?;
    if !matches!(
        (&parent.kind, &root.kind),
        (ConversationKind::Chat, FolderKind::Chat)
            | (ConversationKind::Regular, FolderKind::Regular)
    ) {
        return Err(DbError::Validation("当前目录不支持加入 Bot".into()));
    }
    let now = Utc::now();
    // 不把原会话标题（常包含首条消息）或旧对话内容带入成员提示。
    let room = group::ActiveModel {
        id: NotSet,
        conversation_id: Set(Some(parent.id)),
        name: Set("Conversation".into()),
        folder_id: Set(parent.folder_id),
        reply_mode: Set("mention".into()),
        selected_bot_id: Set(None),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(conn)
    .await?;
    topic::ActiveModel {
        id: NotSet,
        group_id: Set(room.id),
        title: Set("Bot replies".into()),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(conn)
    .await?;
    Ok(room)
}

pub(crate) async fn touch_parent(
    conn: &impl ConnectionTrait,
    room: &group::Model,
) -> Result<(), DbError> {
    if let Some(id) = room.conversation_id {
        conversation::Entity::update_many()
            .col_expr(conversation::Column::UpdatedAt, Expr::value(Utc::now()))
            .filter(conversation::Column::Id.eq(id))
            .filter(conversation::Column::DeletedAt.is_null())
            .exec(conn)
            .await?;
    }
    Ok(())
}

pub(crate) async fn stop_for_parent(conn: &impl ConnectionTrait, id: i32) -> Result<(), DbError> {
    let Some(room) = find(conn, id).await? else {
        return Ok(());
    };
    let members = member::Entity::find()
        .filter(member::Column::GroupId.eq(room.id))
        .all(conn)
        .await?;
    for item in members {
        super::super::runs::stop_member_steps(conn, item.bot_id, Some(room.id)).await?;
    }
    Ok(())
}
