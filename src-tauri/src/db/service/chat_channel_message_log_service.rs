use chrono::Utc;
use sea_orm::prelude::DateTimeUtc;
use sea_orm::{
    ActiveModelTrait, ActiveValue::NotSet, ColumnTrait, Condition, ConnectionTrait, DatabaseConnection, EntityTrait,
    QueryFilter, QueryOrder, QuerySelect, Set,
};

pub(crate) use super::maintenance::ROUND_LIMIT as CLEANUP_ROUND_LIMIT;
use crate::chat_channel::types::IncomingCommand;
use crate::db::entities::{chat_channel, chat_channel_message_log};
use crate::db::error::DbError;

#[allow(clippy::too_many_arguments)]
pub async fn create_log(
    conn: &DatabaseConnection,
    channel_id: i32,
    direction: &str,
    message_type: &str,
    content_preview: &str,
    status: &str,
    error_detail: Option<String>,
) -> Result<(), DbError> {
    create_log_full(
        conn,
        channel_id,
        direction,
        message_type,
        content_preview,
        status,
        error_detail,
        None,
        None,
    )
    .await
}

/// Like `create_log` but also stamps the end-to-end `trace_id` and the
/// provider's `provider_message_id` when known.
#[allow(clippy::too_many_arguments)]
pub async fn create_log_full(
    conn: &DatabaseConnection,
    channel_id: i32,
    direction: &str,
    message_type: &str,
    content_preview: &str,
    status: &str,
    error_detail: Option<String>,
    trace_id: Option<String>,
    provider_message_id: Option<String>,
) -> Result<(), DbError> {
    create_log_for_target(
        conn,
        channel_id,
        direction,
        message_type,
        content_preview,
        status,
        error_detail,
        trace_id,
        provider_message_id,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn create_log_for_target(
    conn: &DatabaseConnection,
    channel_id: i32,
    direction: &str,
    message_type: &str,
    content_preview: &str,
    status: &str,
    error_detail: Option<String>,
    trace_id: Option<String>,
    provider_message_id: Option<String>,
    target_id: Option<String>,
) -> Result<(), DbError> {
    create_log_for_target_returning(
        conn,
        channel_id,
        direction,
        message_type,
        content_preview,
        status,
        error_detail,
        trace_id,
        provider_message_id,
        target_id,
    )
    .await
    .map(|_| ())
}

#[allow(clippy::too_many_arguments)]
pub async fn create_log_for_target_returning(
    conn: &DatabaseConnection,
    channel_id: i32,
    direction: &str,
    message_type: &str,
    content_preview: &str,
    status: &str,
    error_detail: Option<String>,
    trace_id: Option<String>,
    provider_message_id: Option<String>,
    target_id: Option<String>,
) -> Result<chat_channel_message_log::Model, DbError> {
    insert_log(
        conn,
        channel_id,
        direction,
        message_type,
        LogText::Preview(content_preview),
        status,
        error_detail,
        trace_id,
        provider_message_id,
        target_id,
    )
    .await
}

enum LogText<'a> {
    Preview(&'a str),
    WecomGroup(&'a str),
}

pub(crate) async fn log_inbound(
    conn: &DatabaseConnection,
    cmd: &IncomingCommand,
    target_id: Option<String>,
) -> Result<bool, DbError> {
    let full = crate::chat_channel::group_replies::applies(cmd);
    let Some(provider_id) = cmd.provider_message_id.as_deref().filter(|_| full) else {
        insert_inbound(conn, cmd, target_id).await?;
        return Ok(true);
    };
    let tx = crate::db::begin_sqlite_write(conn).await?;
    // 接收队列满时由 WebSocket 直接记账，与分发器共用同一个去重事务。
    let seen = chat_channel_message_log::Entity::find()
            .select_only()
            .column(chat_channel_message_log::Column::Id)
            .filter(chat_channel_message_log::Column::ChannelId.eq(cmd.channel_id))
            .filter(chat_channel_message_log::Column::Direction.eq("inbound"))
            .filter(chat_channel_message_log::Column::ProviderMessageId.eq(provider_id))
            .into_tuple::<i32>()
            .one(&tx).await?;
    if seen.is_none() {
        insert_inbound(&tx, cmd, target_id).await?;
    }
    tx.commit().await?;
    Ok(seen.is_none())
}

async fn insert_inbound(
    conn: &impl ConnectionTrait,
    cmd: &IncomingCommand,
    target_id: Option<String>,
) -> Result<(), DbError> {
    let text = if crate::chat_channel::group_replies::applies(cmd) {
        LogText::WecomGroup(&cmd.command_text)
    } else {
        LogText::Preview(cmd.command_text.trim())
    };
    let kind = if cmd.attachments.is_empty() { "command_query" } else { "attachment" };
    insert_log(
        conn,
        cmd.channel_id,
        "inbound",
        kind,
        text,
        "sent",
        None,
        Some(cmd.message_trace_id.clone()),
        cmd.provider_message_id.clone(),
        target_id,
    )
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn insert_log(
    conn: &impl ConnectionTrait,
    channel_id: i32,
    direction: &str,
    message_type: &str,
    text: LogText<'_>,
    status: &str,
    error_detail: Option<String>,
    trace_id: Option<String>,
    provider_message_id: Option<String>,
    target_id: Option<String>,
) -> Result<chat_channel_message_log::Model, DbError> {
    let (content_preview, error_detail) =
        protected_log_fields(conn, channel_id, text, error_detail).await?;
    let active = chat_channel_message_log::ActiveModel {
        id: NotSet,
        channel_id: Set(channel_id),
        direction: Set(direction.to_string()),
        message_type: Set(message_type.to_string()),
        content_preview: Set(content_preview),
        status: Set(status.to_string()),
        error_detail: Set(error_detail),
        trace_id: Set(trace_id),
        provider_message_id: Set(provider_message_id),
        target_id: Set(target_id),
        created_at: Set(Utc::now()),
    };
    Ok(active.insert(conn).await?)
}

async fn protected_log_fields(
    conn: &impl ConnectionTrait,
    channel_id: i32,
    text: LogText<'_>,
    error_detail: Option<String>,
) -> Result<(String, Option<String>), DbError> {
    let channel = chat_channel::Entity::find_by_id(channel_id)
        .one(conn)
        .await?;
    let channel_type = channel.as_ref().map(|model| model.channel_type.as_str());
    let content = match text {
        LogText::WecomGroup(raw) if channel_type == Some("wecom_ai_bot") => {
            return Ok((raw.to_owned(), error_detail));
        }
        LogText::Preview(raw) | LogText::WecomGroup(raw) => raw,
    };
    if !matches!(channel_type, Some("wecom_agent") | None) {
        return Ok((truncate_preview(content), error_detail));
    }
    Ok((
        format!("[content redacted; chars={}]", content.chars().count()),
        stable_error_detail(error_detail),
    ))
}

fn stable_error_detail(detail: Option<String>) -> Option<String> {
    detail.map(|value| {
        if value.len() <= 64
            && !value.is_empty()
            && value
                .bytes()
                .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
        {
            value
        } else {
            "CHANNEL_MESSAGE_FAILED".to_string()
        }
    })
}

pub async fn list_filtered(
    conn: &DatabaseConnection,
    channel_id: i32,
    target_id: Option<&str>,
    direction: Option<&str>,
    status: Option<&str>,
    since: Option<DateTimeUtc>,
    until: Option<DateTimeUtc>,
    before: Option<(DateTimeUtc, i32)>,
    limit: u64,
) -> Result<Vec<chat_channel_message_log::Model>, DbError> {
    let limit = limit.max(1);
    let mut query = chat_channel_message_log::Entity::find()
        .filter(chat_channel_message_log::Column::ChannelId.eq(channel_id));
    if let Some(target_id) = target_id {
        query = query.filter(chat_channel_message_log::Column::TargetId.eq(target_id));
    }
    if let Some(direction) = direction {
        query = query.filter(chat_channel_message_log::Column::Direction.eq(direction));
    }
    if let Some(status) = status {
        query = query.filter(chat_channel_message_log::Column::Status.eq(status));
    }
    if let Some(since) = since {
        query = query.filter(chat_channel_message_log::Column::CreatedAt.gte(since));
    }
    if let Some(until) = until {
        query = query.filter(chat_channel_message_log::Column::CreatedAt.lte(until));
    }
    if let Some((created_at, id)) = before {
        query = query.filter(
            Condition::any()
                .add(chat_channel_message_log::Column::CreatedAt.lt(created_at))
                .add(
                    Condition::all()
                        .add(chat_channel_message_log::Column::CreatedAt.eq(created_at))
                        .add(chat_channel_message_log::Column::Id.lt(id)),
                ),
        );
    }
    Ok(query
        .order_by_desc(chat_channel_message_log::Column::CreatedAt)
        .order_by_desc(chat_channel_message_log::Column::Id)
        .limit(limit)
        .all(conn)
        .await?)
}

pub async fn list_by_channel(
    conn: &DatabaseConnection,
    channel_id: i32,
    limit: u64,
    offset: u64,
) -> Result<Vec<chat_channel_message_log::Model>, DbError> {
    use sea_orm::PaginatorTrait;
    Ok(chat_channel_message_log::Entity::find()
        .filter(chat_channel_message_log::Column::ChannelId.eq(channel_id))
        .order_by_desc(chat_channel_message_log::Column::CreatedAt)
        .paginate(conn, limit)
        .fetch_page(offset / limit)
        .await?)
}

/// Look up outbound rows matching a trace id (used by the full-loop
/// diagnostic to verify a probe made it all the way to an outbound reply).
pub async fn list_by_trace(
    conn: &DatabaseConnection,
    trace_id: &str,
    limit: u64,
) -> Result<Vec<chat_channel_message_log::Model>, DbError> {
    Ok(chat_channel_message_log::Entity::find()
        .filter(chat_channel_message_log::Column::TraceId.eq(trace_id))
        .order_by_asc(chat_channel_message_log::Column::CreatedAt)
        .limit(limit)
        .all(conn)
        .await?)
}

pub async fn cleanup_old_logs(
    conn: &DatabaseConnection,
    older_than: DateTimeUtc,
) -> Result<u64, DbError> {
    super::maintenance::cleanup_logs(conn, older_than).await
}

fn truncate_preview(s: &str) -> String {
    if s.len() <= 200 {
        s.to_string()
    } else {
        let mut end = 200;
        while !s.is_char_boundary(end) && end > 0 {
            end -= 1;
        }
        format!("{}...", &s[..end])
    }
}
