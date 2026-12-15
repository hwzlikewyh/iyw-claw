use std::collections::BTreeMap;

use crate::app_error::AppCommandError;
use crate::db::service::app_metadata_service;
use crate::paths::UserMemoryPathError;

use super::helpers::{
    conflict, hash_parts, normalize_agent_policy, settings_revision,
    validate_document_update_content,
};
use super::service::POLICY_KEY;
use super::settings_projection::{readable_document_snapshot, unreadable_document_snapshot};
use super::{candidate_references, candidate_store, fs};
use super::{
    UserMemoryAvailabilityDiagnostic, UserMemoryAvailabilityReason, UserMemoryCandidateDiagnostic,
    UserMemoryCandidateDiagnosticReason, UserMemoryCandidateStatus, UserMemoryDocumentId,
    UserMemoryPolicy, UserMemoryService, UserMemorySettingsSnapshot, UserMemoryUpdateRequest,
};

impl UserMemoryService {
    pub(super) async fn load_policy(&self) -> Result<UserMemoryPolicy, AppCommandError> {
        self.recover_pending_transaction().await?;
        let mut policy = self.load_policy_unrecovered().await?;
        let previous = policy.clone();
        normalize_agent_policy(&mut policy);
        if policy != previous {
            self.save_policy(&policy).await?;
        }
        Ok(policy)
    }

    pub(super) async fn load_policy_unrecovered(
        &self,
    ) -> Result<UserMemoryPolicy, AppCommandError> {
        if let Some(snapshot) = self.active_authority() {
            return Ok(snapshot.data.policy);
        }
        let raw = app_metadata_service::get_value(&self.db, &self.account_setting(POLICY_KEY))
            .await
            .map_err(AppCommandError::from)?;
        let mut policy = match raw {
            Some(value) => serde_json::from_str::<UserMemoryPolicy>(&value).map_err(|error| {
                AppCommandError::configuration_invalid("Stored user memory policy is invalid")
                    .with_detail(error.to_string())
            })?,
            None => UserMemoryPolicy::default(),
        };
        for document in UserMemoryDocumentId::ALL {
            policy.documents.entry(document).or_insert(true);
        }
        Ok(policy)
    }

    pub(super) async fn save_policy(
        &self,
        policy: &UserMemoryPolicy,
    ) -> Result<(), AppCommandError> {
        let mut normalized = policy.clone();
        normalize_agent_policy(&mut normalized);
        if let Some(snapshot) = self.active_authority() {
            let previous = super::UserMemoryGeneration {
                policy: Some(snapshot.data.policy),
                documents: BTreeMap::new(),
                candidate_state: None,
            };
            let next = super::UserMemoryGeneration {
                policy: Some(normalized),
                ..previous.clone()
            };
            return self.commit_authority_change(&previous, &next, None).await;
        }
        let value = serde_json::to_string(&normalized)
            .map_err(|error| AppCommandError::configuration_invalid(error.to_string()))?;
        app_metadata_service::upsert_value(&self.db, &self.account_setting(POLICY_KEY), &value)
            .await
            .map_err(AppCommandError::from)
    }

    pub(super) fn snapshot_locked(
        &self,
        policy: &UserMemoryPolicy,
    ) -> Result<UserMemorySettingsSnapshot, AppCommandError> {
        let resolution = self.root_resolution()?;
        let root = resolution.path.as_path();
        let mut documents = BTreeMap::new();
        for id in UserMemoryDocumentId::ALL {
            let mut snapshot = match self.read_document(id) {
                Ok(content) => readable_document_snapshot(root, policy, id, content),
                Err(error) => unreadable_document_snapshot(root, policy, id, error),
            };
            if self.active_authority().is_some() {
                snapshot.readonly = false;
            }
            documents.insert(id, snapshot);
        }
        let revision = settings_revision(policy, &documents)?;
        let (candidate_diagnostic, candidate_counts) = self.candidate_settings();
        Ok(UserMemorySettingsSnapshot {
            enabled: policy.enabled,
            agent_write_enabled: policy.agent_write_enabled,
            inherit_to_subagents: policy.inherit_to_subagents,
            per_agent: policy.per_agent.clone(),
            documents,
            revision,
            stale_running_sessions: 0,
            resolved_root: Some(root.to_path_buf()),
            root_source: Some(resolution.source),
            availability: available_diagnostic(),
            migration_report: self.migration_report(),
            candidate_diagnostic,
            candidate_counts,
            projected_capabilities: BTreeMap::new(),
            companion_health: Default::default(),
            recall_index_status: None,
        })
    }

    pub(super) fn unavailable_settings_snapshot(
        &self,
        policy: &UserMemoryPolicy,
        error: &UserMemoryPathError,
    ) -> Result<UserMemorySettingsSnapshot, AppCommandError> {
        let mut policy = policy.clone();
        normalize_agent_policy(&mut policy);
        let documents = BTreeMap::new();
        let revision = unavailable_settings_revision(&policy)?;
        Ok(UserMemorySettingsSnapshot {
            enabled: policy.enabled,
            agent_write_enabled: policy.agent_write_enabled,
            inherit_to_subagents: policy.inherit_to_subagents,
            per_agent: policy.per_agent,
            documents,
            revision,
            stale_running_sessions: 0,
            resolved_root: None,
            root_source: None,
            availability: UserMemoryAvailabilityDiagnostic {
                available: false,
                reason: Some(UserMemoryAvailabilityReason::RootUnavailable),
                detail: Some(error.to_string()),
            },
            migration_report: self.migration_report(),
            candidate_diagnostic: UserMemoryCandidateDiagnostic {
                available: false,
                reason: Some(UserMemoryCandidateDiagnosticReason::RootUnavailable),
                detail: Some(error.to_string()),
            },
            candidate_counts: empty_candidate_counts(),
            projected_capabilities: BTreeMap::new(),
            companion_health: Default::default(),
            recall_index_status: None,
        })
    }

    pub(super) fn read_document(
        &self,
        id: UserMemoryDocumentId,
    ) -> Result<String, AppCommandError> {
        if let Some(content) = self.read_document_optional(id)? {
            return Ok(content);
        }
        if self.active_authority().is_some() {
            return Ok(String::new());
        }
        fs::read_document(self.resolved_root()?, id)
    }

    pub(super) fn read_document_resource(
        &self,
        id: UserMemoryDocumentId,
    ) -> Result<super::ResourceGeneration<String>, AppCommandError> {
        Ok(match self.read_document_optional(id)? {
            Some(content) => super::transaction::document_resource(content),
            None => super::ResourceGeneration::Absent,
        })
    }

    pub(super) fn read_document_optional(
        &self,
        id: UserMemoryDocumentId,
    ) -> Result<Option<String>, AppCommandError> {
        if let Some(snapshot) = self.active_authority() {
            return Ok(snapshot
                .data
                .documents
                .get(&id)
                .and_then(|resource| match resource {
                    super::ResourceGeneration::Present { value, .. } => Some(value.clone()),
                    super::ResourceGeneration::Absent => None,
                }));
        }
        let root = self.resolved_root()?;
        if self.migration_blocks_document(id)
            && std::fs::symlink_metadata(root.join(id.file_name()))
                .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
        {
            return Err(AppCommandError::configuration_invalid(
                "User memory document is waiting for legacy migration retry",
            ));
        }
        fs::read_document_optional(root, id)
    }

    pub(super) fn validate_patches(
        &self,
        request: &UserMemoryUpdateRequest,
        current: &UserMemorySettingsSnapshot,
    ) -> Result<(), AppCommandError> {
        for (id, patch) in &request.documents {
            if let Some(content) = patch.content.as_deref() {
                if !current.documents[id].readable {
                    return Err(AppCommandError::permission_denied(
                        "Unreadable user memory documents cannot be overwritten",
                    ));
                }
                validate_document_update_content(content)?;
                let expected = patch.expected_etag.as_deref().ok_or_else(|| {
                    AppCommandError::invalid_input("expectedEtag is required for content updates")
                })?;
                if current.documents[id].etag != expected {
                    return Err(conflict(
                        "User memory document changed; reload before saving",
                    ));
                }
                if *id == UserMemoryDocumentId::Memory {
                    self.validate_memory_document_references(
                        &current.documents[id].content,
                        content,
                    )?;
                }
            }
        }
        Ok(())
    }

    fn validate_memory_document_references(
        &self,
        current: &str,
        next: &str,
    ) -> Result<(), AppCommandError> {
        if current == next {
            return Ok(());
        }
        let Some(state) = self.read_learning_optional()? else {
            return Ok(());
        };
        if candidate_references::preserves_referenced_memory_entries(&state, current, next) {
            Ok(())
        } else {
            Err(AppCommandError::invalid_input(
                "Candidate-backed memory entries must be corrected through the dedicated API",
            ))
        }
    }
}

impl UserMemoryService {
    pub(super) fn candidate_settings(
        &self,
    ) -> (
        UserMemoryCandidateDiagnostic,
        BTreeMap<UserMemoryCandidateStatus, u32>,
    ) {
        if let Some(snapshot) = self.active_authority() {
            let mut counts = empty_candidate_counts();
            if let super::ResourceGeneration::Present { value, .. } = snapshot.data.learning {
                for candidate in value.candidates {
                    *counts.entry(candidate.status).or_default() += 1;
                }
            }
            return (
                UserMemoryCandidateDiagnostic {
                    available: true,
                    reason: None,
                    detail: None,
                },
                counts,
            );
        }
        candidate_settings(self.resolved_root().expect("resolved root"))
    }
}

fn available_diagnostic() -> UserMemoryAvailabilityDiagnostic {
    UserMemoryAvailabilityDiagnostic {
        available: true,
        reason: None,
        detail: None,
    }
}

pub(super) fn candidate_settings(
    root: &std::path::Path,
) -> (
    UserMemoryCandidateDiagnostic,
    BTreeMap<UserMemoryCandidateStatus, u32>,
) {
    let mut counts = empty_candidate_counts();
    match candidate_store::read_state(root) {
        Ok(state) => {
            for candidate in state.candidates {
                *counts.entry(candidate.status).or_insert(0) += 1;
            }
            if candidate_state_readonly(root) {
                return (
                    UserMemoryCandidateDiagnostic {
                        available: false,
                        reason: Some(UserMemoryCandidateDiagnosticReason::ReadOnly),
                        detail: Some("Candidate state is read-only".into()),
                    },
                    counts,
                );
            }
            (
                UserMemoryCandidateDiagnostic {
                    available: true,
                    reason: None,
                    detail: None,
                },
                counts,
            )
        }
        Err(error) => (
            UserMemoryCandidateDiagnostic {
                available: false,
                reason: Some(UserMemoryCandidateDiagnosticReason::InvalidState),
                detail: Some(error.detail.unwrap_or(error.message)),
            },
            counts,
        ),
    }
}

fn candidate_state_readonly(root: &std::path::Path) -> bool {
    std::fs::symlink_metadata(root.join(super::USER_MEMORY_CANDIDATE_FILE))
        .map(|metadata| metadata.permissions().readonly())
        .unwrap_or(false)
}

fn empty_candidate_counts() -> BTreeMap<UserMemoryCandidateStatus, u32> {
    [
        UserMemoryCandidateStatus::Tentative,
        UserMemoryCandidateStatus::Emerging,
        UserMemoryCandidateStatus::PendingConfirmation,
        UserMemoryCandidateStatus::Confirmed,
        UserMemoryCandidateStatus::Rejected,
        UserMemoryCandidateStatus::Superseded,
    ]
    .into_iter()
    .map(|status| (status, 0))
    .collect()
}

fn unavailable_settings_revision(policy: &UserMemoryPolicy) -> Result<String, AppCommandError> {
    let policy = serde_json::to_vec(policy)
        .map_err(|error| AppCommandError::configuration_invalid(error.to_string()))?;
    Ok(hash_parts(&[&policy]))
}
