use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, IntoActiveModel, QueryFilter,
    QueryOrder, Set,
};

use crate::db::entities::bot_group::{group, member, profile};
use crate::db::error::DbError;

use super::super::BotGroupInfo;
use super::{get_group, validate_members};

pub async fn add_member(
    conn: &DatabaseConnection,
    group_id: i32,
    bot_id: i32,
) -> Result<BotGroupInfo, DbError> {
    let txn = crate::db::begin_sqlite_write(conn).await?;
    let row = require_group(&txn, group_id).await?;
    super::conversation::validate_binding(&txn, &row).await?;
    validate_members(&txn, &[bot_id]).await?;
    attach(&txn, row, bot_id).await?;
    txn.commit().await?;
    crate::acp::capability_policy::notify_runtime_policy_change();
    get_group(conn, group_id).await
}

pub(super) async fn attach(
    conn: &impl sea_orm::ConnectionTrait,
    row: group::Model,
    bot_id: i32,
) -> Result<(), DbError> {
    let group_id = row.id;
    let members = list_members(conn, group_id).await?;
    if members.iter().any(|item| item.bot_id == bot_id) {
        return Ok(());
    }
    if members.len() >= super::super::MAX_GROUP_MEMBERS {
        return Err(DbError::Validation("Bot group member limit reached".into()));
    }
    insert_member(conn, group_id, bot_id, next_order(&members)).await?;
    let selected_bot_id = if row.selected_bot_id.is_none() && row.reply_mode == "selected" {
        Some(bot_id)
    } else {
        row.selected_bot_id
    };
    update_group_state(conn, row, selected_bot_id).await
}

pub async fn remove_member(
    conn: &DatabaseConnection,
    group_id: i32,
    bot_id: i32,
) -> Result<BotGroupInfo, DbError> {
    let txn = crate::db::begin_sqlite_write(conn).await?;
    let row = require_group(&txn, group_id).await?;
    super::conversation::validate_binding(&txn, &row).await?;
    let members = list_members(&txn, group_id).await?;
    validate_removal(&members, &row, bot_id)?;
    let selected = if row.selected_bot_id == Some(bot_id) {
        replacement_bot(&txn, &members, bot_id, row.reply_mode == "selected").await?
    } else {
        row.selected_bot_id
    };
    super::super::runs::stop_member_steps(&txn, bot_id, Some(group_id)).await?;
    member::Entity::delete_many()
        .filter(member::Column::GroupId.eq(group_id))
        .filter(member::Column::BotId.eq(bot_id))
        .exec(&txn)
        .await?;
    update_group_state(&txn, row, selected).await?;
    txn.commit().await?;
    crate::acp::capability_policy::notify_runtime_policy_change();
    get_group(conn, group_id).await
}

async fn require_group<C: sea_orm::ConnectionTrait>(
    conn: &C,
    group_id: i32,
) -> Result<group::Model, DbError> {
    group::Entity::find_by_id(group_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot group {group_id}")))
}

async fn list_members<C: sea_orm::ConnectionTrait>(
    conn: &C,
    group_id: i32,
) -> Result<Vec<member::Model>, DbError> {
    Ok(member::Entity::find()
        .filter(member::Column::GroupId.eq(group_id))
        .order_by_asc(member::Column::SortOrder)
        .all(conn)
        .await?)
}

fn validate_removal(
    members: &[member::Model],
    group: &group::Model,
    bot_id: i32,
) -> Result<(), DbError> {
    let group_id = group.id;
    if members.len() <= 1 && group.conversation_id.is_none() {
        return Err(DbError::Validation(
            "A Bot group must keep at least one member".into(),
        ));
    }
    if !members.iter().any(|item| item.bot_id == bot_id) {
        return Err(DbError::NotFound(format!(
            "Bot {bot_id} is not in group {group_id}"
        )));
    }
    Ok(())
}

async fn replacement_bot<C: sea_orm::ConnectionTrait>(
    conn: &C,
    members: &[member::Model],
    removed_bot_id: i32,
    require_enabled: bool,
) -> Result<Option<i32>, DbError> {
    for member in members.iter().filter(|item| item.bot_id != removed_bot_id) {
        let bot = profile::Entity::find_by_id(member.bot_id)
            .one(conn)
            .await?
            .ok_or_else(|| DbError::NotFound(format!("Bot profile {}", member.bot_id)))?;
        if !require_enabled || bot.enabled {
            return Ok(Some(member.bot_id));
        }
    }
    if require_enabled {
        return Err(DbError::Validation(
            "A selected reply mode needs an enabled Bot".into(),
        ));
    }
    Ok(None)
}

fn next_order(members: &[member::Model]) -> i32 {
    members
        .iter()
        .map(|item| item.sort_order)
        .max()
        .unwrap_or(-1)
        + 1
}

async fn insert_member<C: sea_orm::ConnectionTrait>(
    conn: &C,
    group_id: i32,
    bot_id: i32,
    sort_order: i32,
) -> Result<(), DbError> {
    member::ActiveModel {
        group_id: Set(group_id),
        bot_id: Set(bot_id),
        sort_order: Set(sort_order),
        workspace_folder_id: Set(None),
        created_at: Set(Utc::now()),
    }
    .insert(conn)
    .await?;
    Ok(())
}

async fn update_group_state<C: sea_orm::ConnectionTrait>(
    conn: &C,
    row: group::Model,
    selected_bot_id: Option<i32>,
) -> Result<(), DbError> {
    let mut active = row.into_active_model();
    active.selected_bot_id = Set(selected_bot_id);
    active.updated_at = Set(Utc::now());
    active.update(conn).await?;
    Ok(())
}
