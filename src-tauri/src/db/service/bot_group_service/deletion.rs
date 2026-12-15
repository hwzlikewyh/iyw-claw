use chrono::Utc;
use sea_orm::{
    sea_query::Expr, ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseConnection, DbBackend,
    EntityTrait, IntoActiveModel, QueryFilter, Set, Statement,
};
use serde::{Deserialize, Serialize};

use crate::db::entities::bot_group::{group, member, member_session, profile, topic};
use crate::db::entities::{automation, automation_run};
use crate::db::error::DbError;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum BotDeleteTarget {
    Profile {
        id: i32,
    },
    Group {
        id: i32,
    },
    Topic {
        id: i32,
        #[serde(rename = "groupId")]
        group_id: i32,
    },
}

impl BotDeleteTarget {
    fn ids(self) -> [Option<i32>; 3] {
        match self {
            Self::Profile { id } => [Some(id), None, None],
            Self::Group { id } => [None, Some(id), None],
            Self::Topic { id, .. } => [None, None, Some(id)],
        }
    }

    fn matches(self, value: &serde_json::Value) -> bool {
        let (key, id) = match self {
            Self::Profile { id } => ("botId", id),
            Self::Group { id } => ("groupId", id),
            Self::Topic { id, .. } => ("topicId", id),
        };
        value.get(key).and_then(|v| v.as_i64()) == Some(i64::from(id))
    }
}

pub async fn delete_bot_item(
    conn: &DatabaseConnection,
    target: BotDeleteTarget,
    expected_name: &str,
) -> Result<Vec<i32>, DbError> {
    let txn = crate::db::begin_sqlite_write(conn).await?;
    if target_name(&txn, target).await? != expected_name {
        return Err(DbError::Validation("BOT_DELETE_RENAMED".into()));
    }
    ensure_idle(&txn, target).await?;
    let paused = pause_automations(&txn, target).await?;
    retire_sessions(&txn, target).await?;
    match target {
        BotDeleteTarget::Profile { id } => delete_profile(&txn, id).await?,
        BotDeleteTarget::Group { id } => {
            group::Entity::delete_by_id(id).exec(&txn).await?;
        }
        BotDeleteTarget::Topic { id, .. } => {
            topic::Entity::delete_by_id(id).exec(&txn).await?;
        }
    }
    txn.commit().await?;
    crate::acp::capability_policy::notify_runtime_policy_change();
    tracing::info!(?target, paused = paused.len(), "[bot-groups] Deleted item");
    Ok(paused)
}

// 普通会话的隐藏群和隐藏话题只能跟随父会话处理。
async fn target_name(
    conn: &impl ConnectionTrait,
    target: BotDeleteTarget,
) -> Result<String, DbError> {
    let (id, topic_id) = match target {
        BotDeleteTarget::Profile { id } => {
            return profile::Entity::find_by_id(id)
                .filter(profile::Column::DeletedName.is_null())
                .one(conn)
                .await?
                .map(|row| row.name)
                .ok_or_else(|| DbError::NotFound("Bot profile".into()))
        }
        BotDeleteTarget::Group { id } => (id, None),
        BotDeleteTarget::Topic { id, group_id } => (group_id, Some(id)),
    };
    let group = group::Entity::find_by_id(id)
        .filter(group::Column::ConversationId.is_null())
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound("Bot group".into()))?;
    let Some(topic_id) = topic_id else {
        return Ok(group.name);
    };
    topic::Entity::find_by_id(topic_id)
        .filter(topic::Column::GroupId.eq(id))
        .one(conn)
        .await?
        .map(|row| row.title)
        .ok_or_else(|| DbError::NotFound("Bot group topic".into()))
}

async fn ensure_idle(conn: &impl ConnectionTrait, target: BotDeleteTarget) -> Result<(), DbError> {
    let sql = "SELECT 1 FROM bot_group_run r JOIN bot_group_topic t ON t.id = r.topic_id
        WHERE r.state IN ('running','waiting') AND
        (t.group_id = ?2 OR t.id = ?3 OR EXISTS
          (SELECT 1 FROM bot_group_run_step s
           WHERE s.run_id = r.id AND s.bot_id = ?1
             AND s.status IN ('queued','starting','running','waiting')) OR EXISTS
          (SELECT 1 FROM json_each(r.round_plan, '$.members') j WHERE j.value = ?1))
        LIMIT 1";
    let query = Statement::from_sql_and_values(
        DbBackend::Sqlite,
        sql,
        target.ids().map(sea_orm::Value::from),
    );
    if conn.query_one_raw(query).await?.is_some() {
        return Err(busy());
    }
    let pending = automation_run::Entity::find()
        .filter(automation_run::Column::Status.eq(automation_run::AutomationRunStatus::Running))
        .filter(automation_run::Column::BotTarget.is_not_null())
        .all(conn)
        .await?;
    for run in pending {
        let snapshot =
            serde_json::from_str(run.bot_target.as_deref().unwrap_or("")).unwrap_or_default();
        if target.matches(&snapshot) {
            return Err(busy());
        }
    }
    Ok(())
}

fn busy() -> DbError {
    DbError::Validation("BOT_DELETE_BUSY".into())
}

async fn pause_automations(
    conn: &impl ConnectionTrait,
    target: BotDeleteTarget,
) -> Result<Vec<i32>, DbError> {
    let tasks = automation::Entity::find()
        .filter(automation::Column::Enabled.eq(true))
        .filter(automation::Column::DeletedAt.is_null())
        .filter(automation::Column::Config.contains("\"bot_target\""))
        .all(conn)
        .await?;
    let mut ids = Vec::new();
    for task in tasks {
        let config: serde_json::Value = serde_json::from_str(&task.config).unwrap_or_default();
        if !target.matches(&config["bot_target"]) {
            continue;
        }
        ids.push(task.id);
        let mut active = task.into_active_model();
        active.enabled = Set(false);
        active.next_run_at = Set(None);
        active.updated_at = Set(Utc::now());
        active.update(conn).await?;
    }
    Ok(ids)
}

// 隐藏会话沿用普通会话的软删除。目录及用户在工作区生成的文件不动。
async fn retire_sessions(
    conn: &impl ConnectionTrait,
    target: BotDeleteTarget,
) -> Result<(), DbError> {
    let sql = "UPDATE conversation SET deleted_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
        WHERE kind = 'bot_group' AND deleted_at IS NULL AND id IN (
          SELECT s.conversation_id FROM bot_group_member_session s
          JOIN bot_group_topic t ON t.id = s.topic_id
          WHERE s.bot_id = ?1 OR t.group_id = ?2 OR t.id = ?3
          UNION SELECT s.conversation_id FROM bot_group_run_step s
          JOIN bot_group_run r ON r.id = s.run_id JOIN bot_group_topic t ON t.id = r.topic_id
          WHERE s.bot_id = ?1 OR t.group_id = ?2 OR t.id = ?3
        )";
    conn.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        sql,
        target.ids().map(sea_orm::Value::from),
    ))
    .await?;
    Ok(())
}

async fn delete_profile(conn: &impl ConnectionTrait, id: i32) -> Result<(), DbError> {
    let bot = profile::Entity::find_by_id(id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound("Bot profile".into()))?;
    // 删除指定回复人后改成仅点名，不能把后续消息转交给其他成员。
    group::Entity::update_many()
        .col_expr(
            group::Column::SelectedBotId,
            Expr::value(Option::<i32>::None),
        )
        .col_expr(group::Column::ReplyMode, Expr::value("mention"))
        .col_expr(group::Column::UpdatedAt, Expr::value(Utc::now()))
        .filter(group::Column::SelectedBotId.eq(id))
        .exec(conn)
        .await?;
    member_session::Entity::delete_many()
        .filter(member_session::Column::BotId.eq(id))
        .exec(conn)
        .await?;
    member::Entity::delete_many()
        .filter(member::Column::BotId.eq(id))
        .exec(conn)
        .await?;
    // 旧执行记录有 RESTRICT 外键。仅留下消息署名和头像，并释放可重新注册的名称。
    let name = bot.name.clone();
    let mut active = bot.into_active_model();
    active.deleted_name = Set(Some(name));
    active.name = Set(format!("@deleted-{id}"));
    active.enabled = Set(false);
    active.model_id = Set(None);
    active.persona = Set(String::new());
    active.description = Set(String::new());
    active.allow_host_read = Set(false);
    active.allow_host_write = Set(false);
    active.allow_terminal = Set(false);
    active.allow_mcp = Set(false);
    active.updated_at = Set(Utc::now());
    active.update(conn).await?;
    Ok(())
}
