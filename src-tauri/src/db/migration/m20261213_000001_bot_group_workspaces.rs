use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_orm::{DbBackend, Statement};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let connection = manager.get_connection();
        if !manager
            .has_column("bot_group_member", "workspace_folder_id")
            .await?
        {
            connection
                .execute_unprepared(
                    "ALTER TABLE bot_group_member ADD COLUMN workspace_folder_id INTEGER \
                 REFERENCES folder(id) ON DELETE SET NULL",
                )
                .await?;
        }
        for (column, statement) in CAPABILITY_COLUMNS {
            if !manager.has_column("bot_profile", *column).await? {
                connection.execute_unprepared(statement).await?;
            }
        }
        connection.execute_unprepared(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_bot_group_workspace ON bot_group_member(workspace_folder_id)
             WHERE workspace_folder_id IS NOT NULL"
        ).await?;
        // 已经发到旧共享目录的请求不重放。保留原文与历史，允许用户从独立工作区继续。
        connection
            .execute_unprepared(
                "UPDATE bot_group_run_step SET status='stopped', completed_at=strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
             updated_at=strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE status IN ('queued','starting','running','waiting')
             AND conversation_id IN (SELECT id FROM conversation WHERE folder_id IN
             (SELECT id FROM folder WHERE kind != 'bot_group'))",
            )
            .await?;
        connection
            .execute_unprepared(
                "UPDATE bot_group_run SET state='stopped', completed_at=strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
             updated_at=strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE state IN ('running','waiting') AND NOT EXISTS
             (SELECT 1 FROM bot_group_run_step WHERE run_id=bot_group_run.id AND
              status IN ('queued','starting','running','waiting'))",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let connection = manager.get_connection();
        let has_workspace = connection
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT 1 FROM folder WHERE kind = 'bot_group' LIMIT 1",
            ))
            .await?
            .is_some();
        if has_workspace {
            return Err(DbErr::Custom(
                "Bot workspaces exist; refusing to discard their folder bindings".into(),
            ));
        }
        connection
            .execute_unprepared("DROP INDEX IF EXISTS idx_bot_group_workspace")
            .await?;
        connection
            .execute_unprepared("ALTER TABLE bot_group_member DROP COLUMN workspace_folder_id")
            .await?;
        Ok(())
    }
}

const CAPABILITY_COLUMNS: &[(&str, &str)] = &[
    (
        "allow_host_read",
        "ALTER TABLE bot_profile ADD COLUMN allow_host_read INTEGER NOT NULL DEFAULT 1",
    ),
    (
        "allow_host_write",
        "ALTER TABLE bot_profile ADD COLUMN allow_host_write INTEGER NOT NULL DEFAULT 1",
    ),
    (
        "allow_terminal",
        "ALTER TABLE bot_profile ADD COLUMN allow_terminal INTEGER NOT NULL DEFAULT 1",
    ),
    (
        "allow_mcp",
        "ALTER TABLE bot_profile ADD COLUMN allow_mcp INTEGER NOT NULL DEFAULT 1",
    ),
];
