use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ActiveValue::NotSet, ColumnTrait, DatabaseConnection, EntityTrait,
    IntoActiveModel, QueryFilter, QueryOrder, Set,
};

use crate::db::entities::bot_group::{group, message, profile, topic};
use crate::db::error::DbError;

use super::groups::topic_info;
use super::profiles::profile_info;
use super::{BotGroupMessageInfo, BotGroupTopicInfo};

pub async fn create_topic(
    conn: &DatabaseConnection,
    group_id: i32,
    title: String,
) -> Result<BotGroupTopicInfo, DbError> {
    let title = title.trim().to_string();
    if title.is_empty() || title.chars().count() > 80 || title.chars().any(char::is_control) {
        return Err(DbError::Validation(
            "Topic title must contain 1 to 80 characters".into(),
        ));
    }
    let txn = crate::db::begin_sqlite_write(conn).await?;
    let group = group::Entity::find_by_id(group_id)
        .filter(group::Column::ConversationId.is_null())
        .one(&txn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot group {group_id}")))?;
    let now = Utc::now();
    let row = topic::ActiveModel {
        id: NotSet,
        group_id: Set(group_id),
        title: Set(title),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(&txn)
    .await?;
    let mut active = group.into_active_model();
    active.updated_at = Set(now);
    active.update(&txn).await?;
    txn.commit().await?;
    Ok(topic_info(row))
}

pub async fn list_messages(
    conn: &DatabaseConnection,
    topic_id: i32,
) -> Result<Vec<BotGroupMessageInfo>, DbError> {
    topic::Entity::find_by_id(topic_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot group topic {topic_id}")))?;
    let rows = message::Entity::find()
        .filter(message::Column::TopicId.eq(topic_id))
        .order_by_asc(message::Column::Id)
        .all(conn)
        .await?;
    let mut result = Vec::with_capacity(rows.len());
    for row in rows {
        let bot_name = match row.bot_id {
            Some(id) => profile::Entity::find_by_id(id)
                .one(conn)
                .await?
                .map(|bot| profile_info(bot).map(|info| info.name))
                .transpose()?,
            None => None,
        };
        result.push(message_info(row, bot_name));
    }
    Ok(result)
}

pub(super) fn message_info(row: message::Model, bot_name: Option<String>) -> BotGroupMessageInfo {
    BotGroupMessageInfo {
        id: row.id,
        topic_id: row.topic_id,
        run_id: row.run_id,
        run_step_id: row.run_step_id,
        client_message_id: row.client_message_id,
        sender_kind: row.sender_kind,
        bot_id: row.bot_id,
        bot_name,
        content: row.content,
        created_at: row.created_at,
    }
}
