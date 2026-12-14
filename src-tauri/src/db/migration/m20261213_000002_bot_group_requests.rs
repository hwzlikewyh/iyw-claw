use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // 每轮只保存一份发送快照。查询运行列表、进度和消息历史时不加载附件。
        manager
            .get_connection()
            .execute_unprepared(
                "CREATE TABLE IF NOT EXISTS bot_group_run_request (
                run_id INTEGER PRIMARY KEY REFERENCES bot_group_run(id) ON DELETE CASCADE,
                request_json TEXT NOT NULL
            )",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared("DROP TABLE IF EXISTS bot_group_run_request")
            .await?;
        Ok(())
    }
}
