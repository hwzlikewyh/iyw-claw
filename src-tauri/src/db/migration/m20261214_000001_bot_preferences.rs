use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let conn = manager.get_connection();
        if !manager.has_column("bot_profile", "model_id").await? {
            conn.execute_unprepared("ALTER TABLE bot_profile ADD COLUMN model_id TEXT")
                .await?;
        }
        if !manager.has_column("bot_profile", "avatar").await? {
            conn.execute_unprepared(
                "ALTER TABLE bot_profile ADD COLUMN avatar INTEGER NOT NULL DEFAULT 0",
            )
            .await?;
            conn.execute_unprepared("UPDATE bot_profile SET avatar = abs(random() % 12)")
                .await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let conn = manager.get_connection();
        conn.execute_unprepared("ALTER TABLE bot_profile DROP COLUMN avatar")
            .await?;
        conn.execute_unprepared("ALTER TABLE bot_profile DROP COLUMN model_id")
            .await?;
        Ok(())
    }
}
