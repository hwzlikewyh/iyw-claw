use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_orm::{DbBackend, Statement};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let conn = manager.get_connection();
        if !manager.has_column("bot_group", "conversation_id").await? {
            conn.execute_unprepared(
                "ALTER TABLE bot_group ADD COLUMN conversation_id INTEGER REFERENCES conversation(id) ON DELETE CASCADE",
            ).await?;
        }
        conn.execute_unprepared(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_bot_group_conversation
             ON bot_group(conversation_id) WHERE conversation_id IS NOT NULL",
        )
        .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let conn = manager.get_connection();
        let bound = conn
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT 1 FROM bot_group WHERE conversation_id IS NOT NULL LIMIT 1",
            ))
            .await?;
        if bound.is_some() {
            return Err(DbErr::Custom(
                "Cannot discard conversation Bot bindings".into(),
            ));
        }
        conn.execute_unprepared("DROP INDEX IF EXISTS idx_bot_group_conversation")
            .await?;
        conn.execute_unprepared("ALTER TABLE bot_group DROP COLUMN conversation_id")
            .await?;
        Ok(())
    }
}
