use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_orm::{DbBackend, Statement};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for statement in CREATE_STATEMENTS {
            manager
                .get_connection()
                .execute_unprepared(statement)
                .await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let connection = manager.get_connection();
        let has_group_data = connection
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT 1 FROM bot_profile UNION ALL SELECT 1 FROM bot_group UNION ALL \
                 SELECT 1 FROM conversation WHERE kind = 'bot_group' LIMIT 1",
            ))
            .await?
            .is_some();
        if has_group_data {
            return Err(DbErr::Custom(
                "Bot group data exists; refusing to discard it during downgrade".into(),
            ));
        }
        for statement in DROP_STATEMENTS {
            connection.execute_unprepared(statement).await?;
        }
        Ok(())
    }
}

const CREATE_STATEMENTS: &[&str] = &[
    "CREATE TABLE bot_profile (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL COLLATE NOCASE UNIQUE, description TEXT NOT NULL DEFAULT '', agent_type TEXT NOT NULL, persona TEXT NOT NULL DEFAULT '', enabled INTEGER NOT NULL DEFAULT 1, allow_host_read INTEGER NOT NULL DEFAULT 1, allow_host_write INTEGER NOT NULL DEFAULT 1, allow_terminal INTEGER NOT NULL DEFAULT 1, allow_mcp INTEGER NOT NULL DEFAULT 1, created_at TEXT NOT NULL, updated_at TEXT NOT NULL)",
    "CREATE TABLE bot_group (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, folder_id INTEGER NOT NULL, reply_mode TEXT NOT NULL DEFAULT 'selected' CHECK(reply_mode IN ('selected','all','mention')), selected_bot_id INTEGER, created_at TEXT NOT NULL, updated_at TEXT NOT NULL, FOREIGN KEY(folder_id) REFERENCES folder(id) ON DELETE CASCADE, FOREIGN KEY(selected_bot_id) REFERENCES bot_profile(id))",
    "CREATE TABLE bot_group_member (group_id INTEGER NOT NULL, bot_id INTEGER NOT NULL, sort_order INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL, PRIMARY KEY(group_id,bot_id), FOREIGN KEY(group_id) REFERENCES bot_group(id) ON DELETE CASCADE, FOREIGN KEY(bot_id) REFERENCES bot_profile(id) ON DELETE RESTRICT)",
    "CREATE TABLE bot_group_topic (id INTEGER PRIMARY KEY AUTOINCREMENT, group_id INTEGER NOT NULL, title TEXT NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL, FOREIGN KEY(group_id) REFERENCES bot_group(id) ON DELETE CASCADE)",
    "CREATE TABLE bot_group_member_session (topic_id INTEGER NOT NULL, bot_id INTEGER NOT NULL, conversation_id INTEGER NOT NULL UNIQUE, created_at TEXT NOT NULL, PRIMARY KEY(topic_id,bot_id), FOREIGN KEY(topic_id) REFERENCES bot_group_topic(id) ON DELETE CASCADE, FOREIGN KEY(bot_id) REFERENCES bot_profile(id) ON DELETE RESTRICT, FOREIGN KEY(conversation_id) REFERENCES conversation(id) ON DELETE CASCADE)",
    "CREATE TABLE bot_group_run (id INTEGER PRIMARY KEY AUTOINCREMENT, topic_id INTEGER NOT NULL, root_message_id INTEGER NOT NULL, state TEXT NOT NULL CHECK(state IN ('running','waiting','completed','stopped','failed')), created_at TEXT NOT NULL, updated_at TEXT NOT NULL, completed_at TEXT, failure TEXT, UNIQUE(root_message_id), FOREIGN KEY(topic_id) REFERENCES bot_group_topic(id) ON DELETE CASCADE)",
    "CREATE TABLE bot_group_run_step (id INTEGER PRIMARY KEY AUTOINCREMENT, run_id INTEGER NOT NULL, bot_id INTEGER NOT NULL, conversation_id INTEGER NOT NULL, parent_step_id INTEGER, handoff_depth INTEGER NOT NULL DEFAULT 0, status TEXT NOT NULL CHECK(status IN ('queued','starting','running','waiting','completed','failed','stopped')), baseline_turn_count INTEGER NOT NULL DEFAULT 0, connection_id TEXT, claimed_at TEXT, error TEXT, created_at TEXT NOT NULL, updated_at TEXT NOT NULL, completed_at TEXT, FOREIGN KEY(run_id) REFERENCES bot_group_run(id) ON DELETE CASCADE, FOREIGN KEY(bot_id) REFERENCES bot_profile(id) ON DELETE RESTRICT, FOREIGN KEY(conversation_id) REFERENCES conversation(id) ON DELETE CASCADE, FOREIGN KEY(parent_step_id) REFERENCES bot_group_run_step(id) ON DELETE SET NULL)",
    "CREATE TABLE bot_group_message (id INTEGER PRIMARY KEY AUTOINCREMENT, topic_id INTEGER NOT NULL, run_id INTEGER, run_step_id INTEGER UNIQUE, client_message_id TEXT UNIQUE, sender_kind TEXT NOT NULL CHECK(sender_kind IN ('user','bot','system')), bot_id INTEGER, content TEXT NOT NULL, created_at TEXT NOT NULL, FOREIGN KEY(topic_id) REFERENCES bot_group_topic(id) ON DELETE CASCADE, FOREIGN KEY(run_id) REFERENCES bot_group_run(id) ON DELETE CASCADE, FOREIGN KEY(run_step_id) REFERENCES bot_group_run_step(id) ON DELETE SET NULL, FOREIGN KEY(bot_id) REFERENCES bot_profile(id) ON DELETE SET NULL)",
    "CREATE INDEX idx_bot_group_member_order ON bot_group_member(group_id,sort_order,bot_id)",
    "CREATE INDEX idx_bot_group_topic_recent ON bot_group_topic(group_id,updated_at DESC,id DESC)",
    "CREATE INDEX idx_bot_group_message_topic ON bot_group_message(topic_id,id)",
    "CREATE INDEX idx_bot_group_run_topic ON bot_group_run(topic_id,state,id DESC)",
    "CREATE INDEX idx_bot_group_step_state ON bot_group_run_step(run_id,status,id)",
    "CREATE INDEX idx_bot_group_step_conversation ON bot_group_run_step(conversation_id,status)",
];

const DROP_STATEMENTS: &[&str] = &[
    "DROP TABLE bot_group_message",
    "DROP TABLE bot_group_run_step",
    "DROP TABLE bot_group_run",
    "DROP TABLE bot_group_member_session",
    "DROP TABLE bot_group_topic",
    "DROP TABLE bot_group_member",
    "DROP TABLE bot_group",
    "DROP TABLE bot_profile",
];
