use std::sync::LazyLock;

use regex::Regex;
use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, QueryOrder};

use crate::db::entities::bot_group::{group, member, profile};
use crate::db::error::DbError;

// 引用、代码、附件路径和群聊上下文都不参与成员寻址。
static QUOTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)\[(?:\\.|[^\]\\\n])*\]\((?:iyw-claw|file)://[^)\n]*\)|<quoted_room_history>(?s:.*?)(?:</quoted_room_history>|\z)|^\s*>[^\n]*|(?:`+)[^`\n]*(?:`+|$)|"[^"\n]*"|“[^”\n]*”|「[^」\n]*」|『[^』\n]*』|‘[^’\n]*’|'[^'\n]*'|@(?:[/~\\]|[a-zA-Z]:[/\\])\S+"#)
        .expect("valid Bot group quotation pattern")
});

struct Recipient {
    name: String,
    id: i32,
    enabled: bool,
}

async fn roster(conn: &impl ConnectionTrait, group_id: i32) -> Result<Vec<Recipient>, DbError> {
    let members = member::Entity::find()
        .filter(member::Column::GroupId.eq(group_id))
        .order_by_asc(member::Column::SortOrder)
        .all(conn)
        .await?;
    let profiles = profile::Entity::find()
        .filter(profile::Column::Id.is_in(members.iter().map(|row| row.bot_id)))
        .all(conn)
        .await?;
    Ok(members
        .into_iter()
        .filter_map(|row| {
            let bot = profiles.iter().find(|bot| bot.id == row.bot_id)?;
            Some(Recipient {
                id: bot.id,
                name: bot.name.to_lowercase(),
                enabled: bot.enabled,
            })
        })
        .collect())
}

pub(super) async fn member_ids(
    conn: &impl ConnectionTrait,
    group_id: i32,
) -> Result<Vec<i32>, DbError> {
    Ok(enabled(&roster(conn, group_id).await?))
}

pub(super) async fn for_user(
    conn: &impl ConnectionTrait,
    group: &group::Model,
    text: &str,
) -> Result<Vec<i32>, DbError> {
    let members = roster(conn, group.id).await?;
    let mut targets = addresses(text, &members, true)?;
    if targets.is_empty() {
        targets = match group.reply_mode.as_str() {
            "selected" => members
                .iter()
                .filter(|bot| bot.enabled && Some(bot.id) == group.selected_bot_id)
                .map(|bot| bot.id)
                .collect(),
            "all" => enabled(&members),
            "mention" => return Err(DbError::Validation("请 @ 群内已启用的 Bot".into())),
            _ => return Err(DbError::Validation("Unknown Bot reply mode".into())),
        };
    }
    if targets.is_empty() {
        return Err(DbError::Validation("当前没有可回复的群成员".into()));
    }
    Ok(targets)
}

pub(super) async fn explicit_targets(
    conn: &impl ConnectionTrait,
    group: &group::Model,
    text: &str,
) -> Result<Vec<i32>, DbError> {
    addresses(text, &roster(conn, group.id).await?, true)
}

pub(super) async fn for_reply(
    conn: &impl ConnectionTrait,
    group: &group::Model,
    text: &str,
) -> Result<Vec<i32>, DbError> {
    if !text.contains('@') {
        return Ok(Vec::new());
    }
    addresses(text, &roster(conn, group.id).await?, false)
}

pub(super) async fn round_members(
    conn: &impl ConnectionTrait,
    group: &group::Model,
    text: &str,
) -> Result<Vec<i32>, DbError> {
    let members = roster(conn, group.id).await?;
    let selected = addresses(text, &members, true)?;
    if !selected.is_empty() {
        return Ok(selected);
    }
    if group.reply_mode != "all" {
        return Err(DbError::Validation("BOT_ROUNDS_MENTION".into()));
    }
    Ok(enabled(&members))
}

fn enabled(members: &[Recipient]) -> Vec<i32> {
    members
        .iter()
        .filter(|bot| bot.enabled)
        .map(|bot| bot.id)
        .collect()
}

fn addresses(text: &str, members: &[Recipient], user: bool) -> Result<Vec<i32>, DbError> {
    let prose = visible_prose(text);
    let mut targets = Vec::new();
    let mut end = 0;
    let mut leading = true;
    for (at, _) in prose.match_indices('@') {
        if at < end || prose[..at].chars().next_back().is_some_and(is_embedded) {
            continue;
        }
        leading &= prose[end..at]
            .chars()
            .all(|ch| ch.is_whitespace() || ",，:：、".contains(ch));
        let rest = &prose[at + 1..];
        let broadcast = ["everyone", "所有人"]
            .into_iter()
            .find(|name| matches_name(rest, name));
        let named = members
            .iter()
            .filter(|bot| matches_name(rest, &bot.name))
            .max_by_key(|bot| bot.name.len());
        if let Some(alias) =
            broadcast.filter(|alias| named.is_none_or(|bot| bot.name.len() <= alias.len()))
        {
            if user {
                targets = enabled(members);
            }
            end = at + 1 + alias.len();
            continue;
        }
        let Some(bot) = named else {
            if leading && user {
                return Err(DbError::Validation(
                    "开头的 @ 未匹配到群成员，请核对名称".into(),
                ));
            }
            continue;
        };
        end = at + 1 + bot.name.len();
        let ambiguous = members
            .iter()
            .any(|other| other.name == bot.name && other.id != bot.id);
        if !bot.enabled || ambiguous {
            if user {
                return Err(DbError::Validation("提及的 Bot 已停用或名称不唯一".into()));
            }
            continue;
        }
        if !targets.contains(&bot.id) {
            targets.push(bot.id);
        }
    }
    Ok(targets)
}

fn is_embedded(ch: char) -> bool {
    ch.is_alphanumeric() || "_.@/\\#".contains(ch)
}

fn matches_name(text: &str, name: &str) -> bool {
    text.strip_prefix(name).is_some_and(|tail| {
        !tail.starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '/' || c == '\\')
    })
}

pub(super) fn visible_prose(text: &str) -> String {
    let mut fence: Option<(char, usize)> = None;
    let mut visible = String::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        let marker = trimmed.chars().next().filter(|ch| matches!(ch, '`' | '~'));
        let count = trimmed.chars().take_while(|ch| Some(*ch) == marker).count();
        if let Some((delimiter, length)) = fence {
            if marker == Some(delimiter) && count >= length && trimmed[count..].trim().is_empty() {
                fence = None;
            }
        } else if count >= 3 {
            fence = marker.map(|ch| (ch, count));
        } else if !line.starts_with("    ") && !line.starts_with('\t') {
            visible.push_str(line);
        }
        visible.push('\n');
    }
    QUOTED.replace_all(&visible, " ").to_lowercase()
}
