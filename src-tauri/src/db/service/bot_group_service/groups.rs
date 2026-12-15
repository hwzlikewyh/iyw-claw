pub(crate) mod conversation;
mod validation;

use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ActiveValue::NotSet, ColumnTrait, DatabaseConnection, EntityTrait,
    IntoActiveModel, QueryFilter, QueryOrder, Set,
};

use crate::db::entities::bot_group::{group, member, profile, topic};
use crate::db::entities::folder;
use crate::db::error::DbError;

use super::profiles::profile_info;
use super::{BotGroupInfo, BotGroupMemberInfo, BotGroupReplyMode, BotGroupTopicInfo};
use validation::{
    insert_members, parse_reply_mode, select_default_bot, validate_bot_ids, validate_folder,
    validate_members, validate_name, validate_selected_bot, validate_topic_title,
};

pub async fn list_groups(conn: &DatabaseConnection) -> Result<Vec<BotGroupInfo>, DbError> {
    let rows = group::Entity::find()
        .filter(group::Column::ConversationId.is_null())
        .order_by_desc(group::Column::UpdatedAt)
        .order_by_desc(group::Column::Id)
        .all(conn)
        .await?;
    let mut result = Vec::with_capacity(rows.len());
    for row in rows {
        result.push(get_group(conn, row.id).await?);
    }
    Ok(result)
}

pub async fn get_group(
    conn: &impl sea_orm::ConnectionTrait,
    group_id: i32,
) -> Result<BotGroupInfo, DbError> {
    let row = group::Entity::find_by_id(group_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot group {group_id}")))?;
    conversation::validate_binding(conn, &row).await?;
    let folder_path = folder::Entity::find_by_id(row.folder_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Folder {}", row.folder_id)))?
        .path;
    let members = member::Entity::find()
        .filter(member::Column::GroupId.eq(group_id))
        .order_by_asc(member::Column::SortOrder)
        .order_by_asc(member::Column::BotId)
        .all(conn)
        .await?;
    let mut member_info = Vec::with_capacity(members.len());
    for member_row in members {
        let bot = profile::Entity::find_by_id(member_row.bot_id)
            .one(conn)
            .await?
            .ok_or_else(|| DbError::NotFound(format!("Bot profile {}", member_row.bot_id)))?;
        let workspace = match member_row.workspace_folder_id {
            Some(id) => folder::Entity::find_by_id(id)
                .filter(folder::Column::Kind.eq(folder::FolderKind::BotGroup))
                .filter(folder::Column::DeletedAt.is_null())
                .one(conn)
                .await?
                .as_ref()
                .map(super::BotWorkspace::from),
            None => None,
        };
        member_info.push(BotGroupMemberInfo {
            bot: profile_info(bot)?,
            sort_order: member_row.sort_order,
            workspace,
        });
    }
    let topics = topic::Entity::find()
        .filter(topic::Column::GroupId.eq(group_id))
        .order_by_desc(topic::Column::UpdatedAt)
        .order_by_desc(topic::Column::Id)
        .all(conn)
        .await?
        .into_iter()
        .map(topic_info)
        .collect();
    Ok(BotGroupInfo {
        id: row.id,
        conversation_id: row.conversation_id,
        name: row.name,
        folder_id: row.folder_id,
        folder_path,
        reply_mode: parse_reply_mode(&row.reply_mode)?,
        selected_bot_id: row.selected_bot_id,
        members: member_info,
        topics,
    })
}

pub async fn create_group(
    conn: &DatabaseConnection,
    name: String,
    workspace: (Option<i32>, Option<String>),
    bot_ids: Vec<i32>,
    reply_mode: BotGroupReplyMode,
    selected_bot_id: Option<i32>,
    first_topic_title: String,
) -> Result<BotGroupInfo, DbError> {
    let name = validate_name(name)?;
    let first_topic_title = validate_topic_title(first_topic_title)?;
    let bot_ids = validate_bot_ids(bot_ids)?;
    let selected_bot_id = select_default_bot(reply_mode, selected_bot_id, &bot_ids)?;
    let txn = crate::db::begin_sqlite_write(conn).await?;
    let folder_id = validate_folder(&txn, workspace).await?;
    validate_members(&txn, &bot_ids).await?;
    let now = Utc::now();
    let created = group::ActiveModel {
        id: NotSet,
        conversation_id: Set(None),
        name: Set(name),
        folder_id: Set(folder_id),
        reply_mode: Set(reply_mode.as_str().into()),
        selected_bot_id: Set(selected_bot_id),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(&txn)
    .await?;
    insert_members(&txn, created.id, &bot_ids, now).await?;
    topic::ActiveModel {
        id: NotSet,
        group_id: Set(created.id),
        title: Set(first_topic_title),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(&txn)
    .await?;
    txn.commit().await?;
    get_group(conn, created.id).await
}

pub async fn update_group(
    conn: &DatabaseConnection,
    group_id: i32,
    name: String,
    reply_mode: BotGroupReplyMode,
    selected_bot_id: Option<i32>,
) -> Result<BotGroupInfo, DbError> {
    let name = validate_name(name)?;
    let txn = crate::db::begin_sqlite_write(conn).await?;
    let current = group::Entity::find_by_id(group_id)
        .filter(group::Column::ConversationId.is_null())
        .one(&txn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot group {group_id}")))?;
    let selected_bot_id = validate_selected_bot(
        &txn,
        group_id,
        reply_mode,
        selected_bot_id,
        current.selected_bot_id,
    )
    .await?;
    let mut active = current.into_active_model();
    active.name = Set(name);
    active.reply_mode = Set(reply_mode.as_str().into());
    active.selected_bot_id = Set(selected_bot_id);
    active.updated_at = Set(Utc::now());
    active.update(&txn).await?;
    txn.commit().await?;
    get_group(conn, group_id).await
}

pub(super) fn topic_info(row: topic::Model) -> BotGroupTopicInfo {
    BotGroupTopicInfo {
        id: row.id,
        group_id: row.group_id,
        title: row.title,
        updated_at: row.updated_at,
    }
}

mod members;

pub use members::{add_member, remove_member};
