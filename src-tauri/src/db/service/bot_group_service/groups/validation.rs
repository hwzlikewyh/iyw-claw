use chrono::{DateTime, Utc};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, QueryOrder, Set};

use crate::db::entities::bot_group::{member, profile};
use crate::db::entities::folder::{self, FolderKind};
use crate::db::error::DbError;

use super::super::BotGroupReplyMode;

pub(super) fn parse_reply_mode(value: &str) -> Result<BotGroupReplyMode, DbError> {
    match value {
        "selected" => Ok(BotGroupReplyMode::Selected),
        "all" => Ok(BotGroupReplyMode::All),
        "mention" => Ok(BotGroupReplyMode::Mention),
        _ => Err(DbError::Validation("Unknown Bot group reply mode".into())),
    }
}

pub(super) fn validate_name(name: String) -> Result<String, DbError> {
    let name = name.trim().to_string();
    if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
        return Err(DbError::Validation(
            "Group name must contain 1 to 80 characters".into(),
        ));
    }
    Ok(name)
}

pub(super) fn validate_topic_title(title: String) -> Result<String, DbError> {
    let title = title.trim().to_string();
    if title.is_empty() || title.chars().count() > 80 || title.chars().any(char::is_control) {
        return Err(DbError::Validation(
            "Topic title must contain 1 to 80 characters".into(),
        ));
    }
    Ok(title)
}

pub(super) fn validate_bot_ids(bot_ids: Vec<i32>) -> Result<Vec<i32>, DbError> {
    let mut ids = Vec::new();
    for id in bot_ids {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    if ids.is_empty() || ids.len() > super::super::MAX_GROUP_MEMBERS {
        return Err(DbError::Validation("Invalid Bot group member count".into()));
    }
    Ok(ids)
}

pub(super) fn select_default_bot(
    mode: BotGroupReplyMode,
    selected: Option<i32>,
    bot_ids: &[i32],
) -> Result<Option<i32>, DbError> {
    if mode != BotGroupReplyMode::Selected {
        return Ok(None);
    }
    let selected = selected.or_else(|| bot_ids.first().copied());
    if selected.is_some_and(|id| !bot_ids.contains(&id)) {
        return Err(DbError::Validation(
            "Selected Bot must be a group member".into(),
        ));
    }
    Ok(selected)
}

pub(super) async fn validate_folder<C: sea_orm::ConnectionTrait>(
    conn: &C,
    workspace: (Option<i32>, Option<String>),
) -> Result<i32, DbError> {
    let folder_id = match workspace {
        (Some(id), None) => id,
        (None, Some(path)) => register_workspace(conn, path).await?,
        _ => return Err(DbError::Validation("Choose one workspace".into())),
    };
    let folder = folder::Entity::find_by_id(folder_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Folder {folder_id}")))?;
    if folder.deleted_at.is_some() {
        return Err(DbError::Validation("The selected folder is removed".into()));
    }
    if matches!(folder.kind, FolderKind::Chat | FolderKind::BotGroup) {
        return Err(DbError::Validation(
            "Bot groups require a workspace folder".into(),
        ));
    }
    check_directory(&folder.path)?;
    Ok(folder_id)
}

fn check_directory(path: &str) -> Result<(), DbError> {
    let root = std::path::Path::new(path);
    if !root.is_absolute() || !root.is_dir() {
        return Err(DbError::Validation(
            "Bot group folder is unavailable".into(),
        ));
    }
    Ok(())
}

async fn register_workspace<C: sea_orm::ConnectionTrait>(
    conn: &C,
    path: String,
) -> Result<i32, DbError> {
    use crate::db::service::folder_service::DEFAULT_FOLDER_COLOR;
    check_directory(&path)?;
    if let Some(row) = folder::Entity::find()
        .filter(folder::Column::Path.eq(&path))
        .one(conn)
        .await?
    {
        return Ok(row.id);
    }
    let now = Utc::now();
    let name = std::path::Path::new(&path)
        .file_name()
        .and_then(|part| part.to_str())
        .unwrap_or(&path)
        .to_owned();
    // 群聊只登记目录，不打开项目页签。已有项目保持原显示状态。
    let row = folder::ActiveModel {
        name: Set(name),
        path: Set(path),
        last_opened_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
        is_open: Set(false),
        sort_order: Set(0),
        color: Set(DEFAULT_FOLDER_COLOR.to_owned()),
        kind: Set(FolderKind::Regular),
        ..Default::default()
    }
    .insert(conn)
    .await?;
    Ok(row.id)
}

pub(super) async fn validate_members<C: sea_orm::ConnectionTrait>(
    conn: &C,
    bot_ids: &[i32],
) -> Result<(), DbError> {
    let rows = profile::Entity::find()
        .filter(profile::Column::Id.is_in(bot_ids.iter().copied()))
        .all(conn)
        .await?;
    if rows.len() != bot_ids.len() || rows.iter().any(|row| !row.enabled) {
        return Err(DbError::Validation(
            "One or more Bots are unavailable".into(),
        ));
    }
    Ok(())
}

pub(super) async fn validate_selected_bot<C: sea_orm::ConnectionTrait>(
    conn: &C,
    group_id: i32,
    mode: BotGroupReplyMode,
    selected: Option<i32>,
    current: Option<i32>,
) -> Result<Option<i32>, DbError> {
    if mode != BotGroupReplyMode::Selected {
        return Ok(None);
    }
    let members = member::Entity::find()
        .filter(member::Column::GroupId.eq(group_id))
        .order_by_asc(member::Column::SortOrder)
        .all(conn)
        .await?;
    let selected = match selected.or(current) {
        Some(id) => Some(id),
        None => Some(first_enabled_member(conn, &members).await?),
    };
    if selected.is_some_and(|id| !members.iter().any(|item| item.bot_id == id)) {
        return Err(DbError::Validation(
            "Selected Bot must be a group member".into(),
        ));
    }
    validate_enabled_bot(conn, selected).await?;
    Ok(selected)
}

async fn first_enabled_member<C: sea_orm::ConnectionTrait>(
    conn: &C,
    members: &[member::Model],
) -> Result<i32, DbError> {
    for member in members {
        let bot = profile::Entity::find_by_id(member.bot_id)
            .one(conn)
            .await?
            .ok_or_else(|| DbError::NotFound(format!("Bot profile {}", member.bot_id)))?;
        if bot.enabled {
            return Ok(bot.id);
        }
    }
    Err(DbError::Validation(
        "Selected reply mode requires an enabled Bot".into(),
    ))
}

async fn validate_enabled_bot<C: sea_orm::ConnectionTrait>(
    conn: &C,
    selected: Option<i32>,
) -> Result<(), DbError> {
    let bot_id = selected
        .ok_or_else(|| DbError::Validation("Selected reply mode requires an enabled Bot".into()))?;
    let bot = profile::Entity::find_by_id(bot_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot profile {bot_id}")))?;
    if !bot.enabled {
        return Err(DbError::Validation("Selected Bot is disabled".into()));
    }
    Ok(())
}

pub(super) async fn insert_members<C: sea_orm::ConnectionTrait>(
    conn: &C,
    group_id: i32,
    bot_ids: &[i32],
    created_at: DateTime<Utc>,
) -> Result<(), DbError> {
    for (sort_order, bot_id) in bot_ids.iter().enumerate() {
        member::ActiveModel {
            group_id: Set(group_id),
            bot_id: Set(*bot_id),
            sort_order: Set(sort_order as i32),
            workspace_folder_id: Set(None),
            created_at: Set(created_at),
        }
        .insert(conn)
        .await?;
    }
    Ok(())
}
