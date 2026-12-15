use crate::app_error::AppCommandError;
use crate::models::agent::AgentType;
use std::collections::{BTreeMap, BTreeSet};

use super::{
    CompanionHealthReason, CompanionHealthSnapshot, CompanionHealthStatus,
    UserMemoryCandidateDiagnostic, UserMemoryCandidateDiagnosticReason, UserMemoryCapabilityInputs,
    UserMemoryContextSnapshot, UserMemoryDocumentId, UserMemoryOrigin, UserMemoryPolicy,
    UserMemoryPolicyAccess, UserMemoryResourceAccess, UserMemoryService, APPEND_USER_MEMORY_TOOL,
    MEMORY_RECALL_TOOL, PROPOSE_USER_MEMORY_TOOL,
};

impl UserMemoryService {
    pub async fn context_for(
        &self,
        agent_type: AgentType,
        origin: UserMemoryOrigin,
    ) -> Result<UserMemoryContextSnapshot, AppCommandError> {
        let mut snapshot = self.launch_context_for(agent_type, origin).await?;
        snapshot.finalize_runtime(compatibility_runtime_environment());
        Ok(snapshot)
    }

    pub(crate) async fn launch_context_for(
        &self,
        agent_type: AgentType,
        origin: UserMemoryOrigin,
    ) -> Result<UserMemoryContextSnapshot, AppCommandError> {
        let login = super::login_epoch();
        account_route!(self, launch_context_for(agent_type, origin));
        if origin == UserMemoryOrigin::Probe {
            return Ok(UserMemoryContextSnapshot::pending(origin));
        }
        if self.root_resolution().is_err() {
            let policy = self.load_policy_unrecovered().await?;
            let mut snapshot = build_context(
                policy,
                agent_type,
                origin,
                unavailable_resources(),
                BTreeMap::new(),
            );
            snapshot.recall_tool_enabled = self.recall_tool_enabled;
            return Ok(snapshot);
        }
        let snapshot = {
            let (_guard, _file_guard) = self.acquire_locks().await?;
            let policy = self.load_policy().await?;
            let (resources, documents) = self.context_resources(&policy);
            build_context(policy, agent_type, origin, resources, documents)
        };
        let mut snapshot = snapshot;
        snapshot.recall_tool_enabled = self.recall_tool_enabled;
        snapshot.recall_index_generation = self.ready_recall_index_generation().await;
        if login != super::login_epoch() {
            return Ok(UserMemoryContextSnapshot::pending(origin));
        }
        self.require_current_root()?;
        Ok(snapshot)
    }

    async fn ready_recall_index_generation(&self) -> Option<i64> {
        if !self.recall_index_enabled {
            return None;
        }
        if !self.index_verified_for_process() {
            self.ensure_index_refresh();
            return None;
        }
        let status = match self.index_status().await {
            Ok(status) => status,
            Err(error) => {
                tracing::debug!(error = %error, "[memory-index] launch checkpoint unavailable");
                self.schedule_index_refresh_if_due();
                return None;
            }
        };
        if status.status == "ready_fallback" {
            self.schedule_degraded_index_refresh_if_due();
            return None;
        }
        if status.status != "ready" {
            self.schedule_index_refresh_if_due();
            return None;
        }
        let current_digest = match self.read_index_source_digest().await {
            Ok(digest) => digest,
            Err(error) => {
                tracing::debug!(error = %error, "[memory-index] launch source digest unavailable");
                self.schedule_index_refresh_if_due();
                return None;
            }
        };
        if status.source_digest.as_deref() != Some(current_digest.as_str()) {
            self.schedule_index_refresh_if_due();
            return None;
        }
        status.index_generation
    }

    fn context_resources(
        &self,
        policy: &UserMemoryPolicy,
    ) -> (
        UserMemoryResourceAccess,
        BTreeMap<UserMemoryDocumentId, String>,
    ) {
        let mut readable_documents = BTreeSet::new();
        let mut readonly_documents = BTreeSet::new();
        let mut documents = BTreeMap::new();
        for id in enabled_documents(policy) {
            match self.read_document(id) {
                Ok(content) => {
                    readable_documents.insert(id);
                    documents.insert(id, content);
                }
                Err(error) => log_document_error(id, &error),
            }
            if self.active_authority().is_none()
                && super::fs::is_document_readonly(self.resolved_root().unwrap(), id)
            {
                readonly_documents.insert(id);
            }
        }
        let (candidate_diagnostic, _) = self.candidate_settings();
        (
            UserMemoryResourceAccess {
                storage_available: true,
                readable_documents,
                readonly_documents,
                candidate_diagnostic,
            },
            documents,
        )
    }
}

fn log_document_error(id: UserMemoryDocumentId, error: &crate::app_error::AppCommandError) {
    const MAX_DETAIL_CHARS: usize = 512;
    let detail =
        crate::acp::stderr_tail::sanitize_diagnostic(error.detail.as_deref().unwrap_or_default())
            .chars()
            .take(MAX_DETAIL_CHARS)
            .collect::<String>();
    tracing::warn!(
        document = id.file_name(),
        error_code = ?error.code,
        error = %error,
        detail,
        "[user-memory] omitting unreadable document from launch context"
    );
}

fn build_context(
    policy: UserMemoryPolicy,
    agent_type: AgentType,
    origin: UserMemoryOrigin,
    resources: UserMemoryResourceAccess,
    documents: BTreeMap<UserMemoryDocumentId, String>,
) -> UserMemoryContextSnapshot {
    let capability_inputs = UserMemoryCapabilityInputs {
        agent_type,
        origin,
        service_available: true,
        policy: policy_access(&policy, agent_type),
        resources,
        companion_health: CompanionHealthSnapshot::default(),
        host_bridge_available: false,
    };
    UserMemoryContextSnapshot {
        login_epoch: super::login_epoch(),
        revision: context_revision(&policy, &documents, &capability_inputs),
        recall_index_generation: None,
        recall_tool_enabled: false,
        historical_context_generation: None,
        effective_fingerprint: String::new(),
        rendered: None,
        memory_write_enabled: false,
        capabilities: Default::default(),
        origin,
        capability_inputs,
        policy,
        documents,
    }
}

fn policy_access(policy: &UserMemoryPolicy, agent_type: AgentType) -> UserMemoryPolicyAccess {
    UserMemoryPolicyAccess {
        enabled: policy.enabled,
        agent_enabled: policy.per_agent.get(&agent_type).copied().unwrap_or(true),
        inheritance_allowed: policy.inherit_to_subagents,
        agent_write_enabled: policy.agent_write_enabled,
        enabled_documents: enabled_documents(policy),
    }
}

fn enabled_documents(policy: &UserMemoryPolicy) -> BTreeSet<UserMemoryDocumentId> {
    UserMemoryDocumentId::ALL
        .into_iter()
        .filter(|id| policy.documents.get(id).copied().unwrap_or(true))
        .collect()
}

fn unavailable_resources() -> UserMemoryResourceAccess {
    UserMemoryResourceAccess {
        storage_available: false,
        readable_documents: BTreeSet::new(),
        readonly_documents: BTreeSet::new(),
        candidate_diagnostic: UserMemoryCandidateDiagnostic {
            available: false,
            reason: Some(UserMemoryCandidateDiagnosticReason::RootUnavailable),
            detail: None,
        },
    }
}

fn compatibility_runtime_environment() -> super::UserMemoryRuntimeEnvironment {
    super::UserMemoryRuntimeEnvironment {
        companion_health: CompanionHealthSnapshot {
            status: CompanionHealthStatus::Ready,
            reason: CompanionHealthReason::Ready,
            expected_version: env!("CARGO_PKG_VERSION").to_string(),
            detected_version: Some(env!("CARGO_PKG_VERSION").to_string()),
            selected_path: None,
            advertised_tools: vec![
                APPEND_USER_MEMORY_TOOL.to_string(),
                PROPOSE_USER_MEMORY_TOOL.to_string(),
                MEMORY_RECALL_TOOL.to_string(),
                super::READ_USER_MEMORY_DOCUMENTS_TOOL.to_string(),
            ],
            detail: None,
        },
        host_bridge_available: true,
    }
}

fn context_revision(
    policy: &UserMemoryPolicy,
    documents: &BTreeMap<UserMemoryDocumentId, String>,
    inputs: &UserMemoryCapabilityInputs,
) -> String {
    let mut generations = vec![serde_json::to_vec(policy).unwrap_or_default()];
    for id in UserMemoryDocumentId::ALL {
        let marker = if inputs.resources.readable_documents.contains(&id) {
            documents.get(&id).cloned().unwrap_or_default()
        } else {
            format!("unreadable:{id:?}")
        };
        generations.push(marker.into_bytes());
    }
    let parts = generations.iter().map(Vec::as_slice).collect::<Vec<_>>();
    super::helpers::hash_parts(&parts)
}
