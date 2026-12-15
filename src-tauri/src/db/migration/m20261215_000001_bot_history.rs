use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let conn = manager.get_connection();
        if !manager.has_column("bot_profile", "deleted_name").await? {
            conn.execute_unprepared("ALTER TABLE bot_profile ADD COLUMN deleted_name TEXT")
                .await?;
        }
        if !manager.has_column("bot_group_run", "round_plan").await? {
            conn.execute_unprepared("ALTER TABLE bot_group_run ADD COLUMN round_plan TEXT")
                .await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let conn = manager.get_connection();
        let used = conn
            .query_one_raw(sea_orm_migration::sea_orm::Statement::from_string(
                sea_orm_migration::sea_orm::DbBackend::Sqlite,
                "SELECT 1 FROM bot_profile WHERE deleted_name IS NOT NULL
             UNION ALL SELECT 1 FROM bot_group_run WHERE round_plan IS NOT NULL LIMIT 1",
            ))
            .await?;
        if used.is_some() {
            return Err(DbErr::Custom(
                "Bot history requires the current schema".into(),
            ));
        }
        conn.execute_unprepared("ALTER TABLE bot_group_run DROP COLUMN round_plan")
            .await?;
        conn.execute_unprepared("ALTER TABLE bot_profile DROP COLUMN deleted_name")
            .await?;
        Ok(())
    }
}
