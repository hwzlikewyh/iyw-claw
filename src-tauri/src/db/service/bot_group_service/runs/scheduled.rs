use sea_orm::{sea_query::Expr, ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter};

use crate::db::entities::automation_run::{self, AutomationRunStatus};
use crate::db::error::DbError;

pub(crate) async fn is_scheduled(
    conn: &impl ConnectionTrait,
    run_id: i32,
) -> Result<bool, DbError> {
    Ok(automation_run::Entity::find()
        .filter(automation_run::Column::BotGroupRunId.eq(run_id))
        .one(conn)
        .await?
        .is_some())
}

// 只允许仍在运行的定时任务认领一次。同一写事务内失败时，群消息和投递步骤一起回滚。
pub(super) async fn attach(
    conn: &impl ConnectionTrait,
    task_run_id: i32,
    group_run_id: i32,
) -> Result<(), DbError> {
    use automation_run::Column;
    let updated = automation_run::Entity::update_many()
        .col_expr(Column::BotGroupRunId, Expr::value(group_run_id))
        .filter(Column::Id.eq(task_run_id))
        .filter(Column::Status.eq(AutomationRunStatus::Running))
        .filter(Column::BotTarget.is_not_null())
        .filter(Column::BotGroupRunId.is_null())
        .exec(conn)
        .await?;
    if updated.rows_affected != 1 {
        return Err(DbError::Validation("定时任务已取消或已发送".into()));
    }
    Ok(())
}
