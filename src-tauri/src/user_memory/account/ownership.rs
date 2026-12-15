use super::super::{authority_sql as sql, UserMemoryService};
use crate::app_error::AppCommandError;
use crate::db::service::app_metadata_service;

fn key(conversation: &str) -> Result<String, AppCommandError> {
    let id = conversation
        .parse::<i32>()
        .map_err(|_| AppCommandError::invalid_input("Invalid conversation id"))?;
    Ok(format!("account-memory.owner.{id}"))
}

impl UserMemoryService {
    pub(super) async fn recent_memory_tasks(&self) -> Result<serde_json::Value, AppCommandError> {
        let scope = self.account_scope()?;
        let page =
            crate::db::service::conversation_service::recent_memory_tasks(&self.db, &scope).await?;
        if self.account_scope()? != scope {
            return Err(super::expired());
        }
        let items=page.items.into_iter().filter(|r|r.title.as_ref().is_some_and(|v|super::protocol::allowed(v))).map(|r|
            serde_json::json!({"id":r.id,"title":r.title,"folder_id":r.folder_id,"agent_type":r.agent_type,"status":r.status,"updated_at":r.updated_at})
        ).collect::<Vec<_>>();
        Ok(serde_json::Value::Array(items))
    }

    pub(in crate::user_memory) async fn owns_memory_conversation(
        &self,
        conversation: &str,
    ) -> Result<bool, AppCommandError> {
        let owner = app_metadata_service::get_value(&self.db, &key(conversation)?)
            .await
            .map_err(AppCommandError::from)?;
        let scope = self.account_scope()?;
        Ok(owner.unwrap_or_default() == scope)
    }

    pub(in crate::user_memory) async fn bind_memory_conversation(
        &self,
        conversation: &str,
    ) -> Result<(), AppCommandError> {
        let scope = self.account_scope()?;
        if scope.is_empty() {
            return Ok(());
        }
        let name = key(conversation)?;
        sql::execute(
            &self.db,
            "INSERT OR IGNORE INTO app_metadata (key,value,created_at,updated_at) VALUES (?,?,?,?)",
            vec![
                name.into(),
                scope.into(),
                chrono::Utc::now().to_rfc3339().into(),
                chrono::Utc::now().to_rfc3339().into(),
            ],
        )
        .await?;
        if !self.owns_memory_conversation(conversation).await? {
            return Err(super::expired());
        }
        Ok(())
    }

    pub(in crate::user_memory) async fn verify_memory_source(
        &self,
        conversation: &str,
    ) -> Result<bool, AppCommandError> {
        if !self.is_user_conversation(conversation).await? {
            return Ok(false);
        }
        self.owns_memory_conversation(conversation).await
    }
}
