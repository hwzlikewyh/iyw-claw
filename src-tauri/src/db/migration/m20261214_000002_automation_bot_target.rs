use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let conn = manager.get_connection();
        if !manager.has_column("automation_run", "bot_target").await? {
            conn.execute_unprepared("ALTER TABLE automation_run ADD COLUMN bot_target TEXT")
                .await?;
        }
        if !manager
            .has_column("automation_run", "bot_group_run_id")
            .await?
        {
            conn.execute_unprepared(
                "ALTER TABLE automation_run ADD COLUMN bot_group_run_id INTEGER REFERENCES bot_group_run(id) ON DELETE SET NULL",
            ).await?;
        }
        conn.execute_unprepared(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_automation_bot_group_run ON automation_run(bot_group_run_id) WHERE bot_group_run_id IS NOT NULL",
        ).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let conn = manager.get_connection();
        conn.execute_unprepared("DROP INDEX IF EXISTS idx_automation_bot_group_run")
            .await?;
        conn.execute_unprepared("ALTER TABLE automation_run DROP COLUMN bot_group_run_id")
            .await?;
        conn.execute_unprepared("ALTER TABLE automation_run DROP COLUMN bot_target")
            .await?;
        Ok(())
    }
}
