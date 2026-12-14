use std::time::Duration;

use crate::acp::account_credentials::sync_agent_credentials_for_acp;
use crate::acp::error::AcpError;
use crate::acp::startup_trace::StartupTrace;
use crate::acp::types::{ConnectionStatus, PromptInputBlock};
use crate::commands::acp::{build_session_runtime_env, verify_agent_installed};
use crate::commands::conversations::get_folder_conversation_core;
use crate::db::entities::bot_group::run_step;
use crate::db::service::bot_group_service as groups;
use crate::models::{AgentType, ContentBlock, TurnRole};

use super::runtime::{changed, BotHost};
use super::{prompt, request};

const PROGRESS_INTERVAL: Duration = Duration::from_secs(1);
const REPLY_TIMEOUT: Duration = Duration::from_secs(30 * 60);

impl BotHost {
    pub(super) async fn deliver_or_recover(&self, step: &run_step::Model) -> Result<(), String> {
        let conn = &self.db.conn;
        let output = if step.connection_id.is_some() {
            // 已登记连接的步骤可能已产生外部效果，只读取它的已完成回复。
            self.recover_output(step).await?
        } else {
            if !groups::claim_step(conn, step.run_id, step.id)
                .await
                .map_err(reason)?
            {
                return Ok(());
            }
            changed();
            self.run_member(step).await?
        };
        groups::complete_step(conn, (step.run_id, step.id), output)
            .await
            .map_err(reason)?;
        tracing::info!(
            run_id = step.run_id,
            step_id = step.id,
            "[bot-groups] Reply committed"
        );
        Ok(())
    }

    async fn run_member(&self, step: &run_step::Model) -> Result<String, String> {
        let access = groups::require_workspace(&self.db.conn, (step.conversation_id, step.bot_id))
            .await
            .map_err(reason)?;
        let agent = AgentType::from_wire(&access.bot.agent_type)
            .ok_or_else(|| "Unknown Bot agent".to_string())?;
        let request = request::load(&self.db.conn, step, &access.bot.agent_type)
            .await
            .map_err(reason)?;
        let text = prompt::render(&self.db.conn, step, &access.bot)
            .await
            .map_err(reason)?;
        let baseline = if access.external_id.is_some() {
            self.transcript(step.conversation_id).await?.0
        } else {
            0
        };
        let mut blocks = vec![PromptInputBlock::Text { text }];
        blocks.extend(request.attachments);
        let connection = self
            .connect_member(step, (agent, access.workspace.path), request.prefs)
            .await
            .map_err(reason)?;
        let result = self
            .submit_and_wait(step, (&connection, baseline), (access.workspace.id, blocks))
            .await;
        self.disconnect(&connection).await;
        result
    }

    async fn connect_member(
        &self,
        step: &run_step::Model,
        (agent, path): (AgentType, String),
        prefs: request::MemberPreferences,
    ) -> Result<String, AcpError> {
        let access = groups::require_workspace(&self.db.conn, (step.conversation_id, step.bot_id))
            .await
            .map_err(|e| AcpError::protocol(e.to_string()))?;
        let session = access.external_id;
        let trace = StartupTrace::new(agent, session.is_some(), "bot_group");
        let env =
            build_session_runtime_env(&self.db, agent, session.as_deref(), &self.data_dir).await?;
        verify_agent_installed(agent, &env)?;
        sync_agent_credentials_for_acp(&self.db.conn, agent).await?;
        self.manager
            .spawn_agent_traced(
                agent,
                Some(path),
                session,
                Some(step.conversation_id),
                env,
                format!("bot-group-{}", step.conversation_id),
                self.emitter.clone(),
                prefs.mode_id,
                prefs.config_values,
                false,
                None,
                None,
                trace,
            )
            .await
    }

    async fn submit_and_wait(
        &self,
        step: &run_step::Model,
        (connection, baseline): (&str, i32),
        (folder, blocks): (i32, Vec<PromptInputBlock>),
    ) -> Result<String, String> {
        let conn = &self.db.conn;
        let id = (step.run_id, step.id);
        groups::record_step_progress(conn, step.id, baseline, connection.into())
            .await
            .map_err(reason)?;
        groups::mark_step_running(conn, id).await.map_err(reason)?;
        changed();
        self.manager
            .send_prompt_linked_with_message_id(
                &self.db,
                connection,
                blocks,
                Some(folder),
                Some(step.conversation_id),
                None,
                Some(format!("bot-group-{}-{}", step.run_id, step.id)),
            )
            .await
            .map_err(reason)?;
        tracing::info!(
            run_id = step.run_id,
            step_id = step.id,
            bot_id = step.bot_id,
            folder_id = folder,
            "[bot-groups] Member accepted request"
        );
        let response = tokio::time::timeout(REPLY_TIMEOUT, self.wait_for_reply(step, connection))
            .await
            .map_err(|_| "Bot task timed out".to_string())??;
        match response {
            Some(text) => Ok(text),
            None => self.saved_reply(step.conversation_id, baseline).await,
        }
    }

    async fn wait_for_reply(
        &self,
        step: &run_step::Model,
        connection: &str,
    ) -> Result<Option<String>, String> {
        let mut waiting = false;
        loop {
            let state = self
                .manager
                .get_state(connection)
                .await
                .ok_or("Bot session disconnected")?;
            let state = state.read().await;
            if state.conversation_id != Some(step.conversation_id)
                || state.bot_capabilities.is_none()
            {
                return Err("Bot session identity changed".into());
            }
            if matches!(
                state.status,
                ConnectionStatus::Error | ConnectionStatus::Disconnected
            ) || (!state.turn_in_flight && state.last_turn_ended_abnormally)
            {
                return Err(state
                    .last_error
                    .as_ref()
                    .map(|error| error.message.clone())
                    .unwrap_or_else(|| "Bot session stopped before replying".into()));
            }
            let pending = state.pending_permission.is_some()
                || state.pending_question.is_some()
                || state.pending_channel_confirmation.is_some();
            if !pending
                && !state.turn_in_flight
                && !state.turn_completion_pending
                && state.background_outstanding == 0
            {
                return Ok(state.last_assistant_text.clone());
            }
            drop(state);
            if pending != waiting {
                self.update_pending(step, pending).await?;
                waiting = pending;
            }
            tokio::time::sleep(PROGRESS_INTERVAL).await;
        }
    }

    async fn update_pending(&self, step: &run_step::Model, waiting: bool) -> Result<(), String> {
        let id = (step.run_id, step.id);
        if waiting {
            groups::mark_step_waiting(&self.db.conn, id)
                .await
                .map_err(reason)?;
        } else {
            groups::resume_step(&self.db.conn, id)
                .await
                .map_err(reason)?;
        }
        changed();
        Ok(())
    }

    async fn recover_output(&self, step: &run_step::Model) -> Result<String, String> {
        let session = crate::db::service::conversation_service::get_by_id(
            &self.db.conn,
            step.conversation_id,
        )
        .await
        .map_err(reason)?;
        if !matches!(session.status.as_str(), "pending_review" | "completed") {
            return Err("上次运行中断，未重复发送。请核对工作区后重试。".into());
        }
        self.saved_reply(step.conversation_id, step.baseline_turn_count)
            .await
    }

    async fn saved_reply(&self, conversation_id: i32, baseline: i32) -> Result<String, String> {
        let (count, output) = self.transcript(conversation_id).await?;
        if count <= baseline || output.trim().is_empty() {
            return Err("Bot completed without a saved response".into());
        }
        Ok(output)
    }

    async fn transcript(&self, conversation_id: i32) -> Result<(i32, String), String> {
        let (detail, _) = get_folder_conversation_core(&self.db.conn, conversation_id)
            .await
            .map_err(reason)?;
        let mut count = 0;
        let mut output = String::new();
        for turn in detail.turns {
            if matches!(turn.role, TurnRole::Assistant) {
                count += 1;
                output = turn
                    .blocks
                    .into_iter()
                    .filter_map(|block| match block {
                        ContentBlock::Text { text } => Some(text),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
            }
        }
        Ok((count, output))
    }
}

fn reason(error: impl std::fmt::Display) -> String {
    error.to_string()
}
