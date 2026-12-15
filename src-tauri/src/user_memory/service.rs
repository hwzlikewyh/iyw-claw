use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use sea_orm::DatabaseConnection;

use crate::app_error::AppCommandError;
use crate::paths::{ResolvedUserMemoryRoot, UserMemoryPathError, UserMemoryRootSource};

use super::fs;
use super::harvest::HarvestQueue;
use super::helpers::{apply_policy_patch, conflict, hash_parts};
use super::recall_config::{configured_recall_index_enabled, configured_recall_tool_enabled};
use super::transaction::document_resource;
use super::{
    UserMemoryDocumentId, UserMemoryGeneration, UserMemoryMigrationReport,
    UserMemorySettingsSnapshot, UserMemoryUpdateRequest,
};

#[derive(Debug, Default)]
pub(super) struct IndexRefreshState {
    pub requested: bool,
    pub running: bool,
    pub retry_not_before: Option<Instant>,
}

pub(super) const POLICY_KEY: &str = "user_memory.settings";

#[derive(Clone)]
pub struct UserMemoryService {
    pub(super) account: Arc<super::account::Runtime>,
    pub(super) db: DatabaseConnection,
    pub(super) root: Result<ResolvedUserMemoryRoot, UserMemoryPathError>,
    pub(super) io_lock: Arc<tokio::sync::Mutex<()>>,
    pub(super) index_refresh_lock: Arc<tokio::sync::Mutex<()>>,
    pub(super) index_refresh_state: Arc<Mutex<IndexRefreshState>>,
    pub(super) index_verified: Arc<AtomicBool>,
    pub(super) recall_index_enabled: bool,
    pub(super) recall_tool_enabled: bool,
    pub(super) migration_blocked_documents: Arc<RwLock<BTreeSet<UserMemoryDocumentId>>>,
    pub(super) migration_report: Arc<RwLock<Option<UserMemoryMigrationReport>>>,
    pub(super) memory_format_checked: Arc<AtomicBool>,
    pub(super) harvest: HarvestQueue,
    pub(super) managed_chat_root: Option<String>,
    pub(super) semantic: Arc<super::semantic::SemanticRuntime>,
    pub(super) foreground: tokio::sync::watch::Sender<usize>,
    pub(super) maintenance: Arc<super::maintenance::MaintenanceRuntime>,
    pub(super) authority: Arc<RwLock<Option<super::authority_types::AuthoritySnapshot>>>,
    pub(super) source_digest_cache: super::source_digest_cache::SourceDigestCache,
}

pub(crate) struct UserMemoryBackupGuard {
    _io_guard: tokio::sync::OwnedMutexGuard<()>,
    file_guard: File,
}

impl UserMemoryBackupGuard {
    pub(crate) fn file(&self) -> &File {
        &self.file_guard
    }
}

impl UserMemoryService {
    pub fn new(db: DatabaseConnection, root: PathBuf) -> Self {
        Self::from_resolution(
            db,
            Ok(ResolvedUserMemoryRoot {
                path: root,
                source: UserMemoryRootSource::Override,
            }),
        )
    }

    pub fn from_resolution(
        db: DatabaseConnection,
        root: Result<ResolvedUserMemoryRoot, UserMemoryPathError>,
    ) -> Self {
        Self {
            account: Default::default(),
            db,
            root,
            io_lock: Arc::new(tokio::sync::Mutex::new(())),
            index_refresh_lock: Arc::new(tokio::sync::Mutex::new(())),
            index_refresh_state: Arc::new(Mutex::new(IndexRefreshState::default())),
            index_verified: Arc::new(AtomicBool::new(false)),
            recall_index_enabled: configured_recall_index_enabled(),
            recall_tool_enabled: configured_recall_tool_enabled(),
            migration_blocked_documents: Arc::new(RwLock::new(BTreeSet::new())),
            migration_report: Arc::new(RwLock::new(None)),
            memory_format_checked: Arc::new(AtomicBool::new(false)),
            harvest: HarvestQueue::default(),
            managed_chat_root: None,
            semantic: Arc::new(super::semantic::SemanticRuntime::default()),
            foreground: tokio::sync::watch::channel(0).0,
            maintenance: Arc::new(super::maintenance::MaintenanceRuntime::default()),
            authority: Arc::new(RwLock::new(None)),
            source_digest_cache: Default::default(),
        }
    }

    /// Compatibility accessor for callers that construct an available service.

    pub fn resolved_root(&self) -> Result<&Path, AppCommandError> {
        self.root
            .as_ref()
            .map(|root| root.path.as_path())
            .map_err(user_memory_root_unavailable)
    }

    pub fn root_resolution(&self) -> Result<&ResolvedUserMemoryRoot, AppCommandError> {
        self.root.as_ref().map_err(user_memory_root_unavailable)
    }

    pub(super) fn set_migration_blocked_documents(
        &self,
        documents: BTreeSet<UserMemoryDocumentId>,
    ) {
        let mut blocked = self
            .migration_blocked_documents
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *blocked = documents;
    }

    pub(super) fn migration_blocks_document(&self, id: UserMemoryDocumentId) -> bool {
        self.migration_blocked_documents
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .contains(&id)
    }

    pub(super) fn set_migration_report(&self, report: Option<UserMemoryMigrationReport>) {
        let mut current = self
            .migration_report
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *current = report;
    }

    pub(super) fn migration_report(&self) -> Option<UserMemoryMigrationReport> {
        self.migration_report
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub(crate) async fn lock_for_backup_snapshot(
        &self,
    ) -> Result<UserMemoryBackupGuard, AppCommandError> {
        let (io_guard, file_guard) = self.acquire_locks().await?;
        let policy = self.load_policy().await?;
        self.snapshot_locked(&policy)?;
        Ok(UserMemoryBackupGuard {
            _io_guard: io_guard,
            file_guard,
        })
    }

    pub(crate) async fn lock_for_restore_staging(
        &self,
    ) -> Result<UserMemoryBackupGuard, AppCommandError> {
        let (io_guard, file_guard) = self.acquire_locks().await?;
        self.recover_pending_transaction().await?;
        Ok(UserMemoryBackupGuard {
            _io_guard: io_guard,
            file_guard,
        })
    }

    pub async fn snapshot(&self) -> Result<UserMemorySettingsSnapshot, AppCommandError> {
        account_route!(self, snapshot());
        let (_guard, _file_guard) = self.acquire_locks().await?;
        let policy = self.load_policy().await?;
        self.require_current_root()?;
        self.snapshot_locked(&policy)
    }

    pub async fn settings_snapshot(&self) -> Result<UserMemorySettingsSnapshot, AppCommandError> {
        let snapshot = match self.root.as_ref() {
            Ok(_) => self.snapshot().await,
            Err(error) => {
                let policy = self.load_policy_unrecovered().await?;
                self.unavailable_settings_snapshot(&policy, error)
            }
        }?;
        Ok(snapshot)
    }

    pub async fn read_documents_for_agent(
        &self,
        ids: &[UserMemoryDocumentId],
    ) -> Result<super::UserMemoryDocumentsReadResult, AppCommandError> {
        account_route!(self, read_documents_for_agent(ids));
        if ids.is_empty() || ids.len() > UserMemoryDocumentId::ALL.len() {
            return Err(AppCommandError::invalid_input(
                "At least one and at most three user memory documents are required",
            ));
        }
        let unique = ids.iter().copied().collect::<BTreeSet<_>>();
        if unique.len() != ids.len() {
            return Err(AppCommandError::invalid_input(
                "User memory documents must be unique",
            ));
        }
        let (_guard, _file_guard) = self.acquire_locks().await?;
        let policy = self.load_policy().await?;
        if !policy.enabled {
            return Err(AppCommandError::permission_denied(
                "User memory is disabled",
            ));
        }
        let learning = self.read_learning_optional()?;
        let mut documents = Vec::with_capacity(ids.len());
        for id in ids {
            if !policy.documents.get(id).copied().unwrap_or(true) {
                return Err(AppCommandError::permission_denied(
                    "This user memory document is disabled",
                ));
            }
            let content = self.read_document(*id)?;
            documents.push(super::UserMemoryDocumentReadResult {
                document: *id,
                file_name: id.file_name().to_string(),
                revision: hash_parts(&[content.as_bytes()]),
                content: super::retention_view::active_document_content(
                    *id,
                    &content,
                    learning.as_ref(),
                ),
            });
        }
        let snapshot = self.snapshot_locked(&policy)?;
        let view = super::index_parse::build_index_snapshot(&snapshot, learning.as_ref());
        for document in &mut documents {
            let kind = match document.document {
                UserMemoryDocumentId::Profile => "profile",
                UserMemoryDocumentId::Soul => "soul",
                _ => continue,
            };
            for item in view.items.iter().filter(|item| {
                item.kind == kind
                    && item
                        .evidence
                        .iter()
                        .any(|source| source.source_kind == "generated_view")
                    && super::recall_validity::item_is_current_at(item, &chrono::Utc::now())
            }) {
                document
                    .content
                    .push_str("\n\n[Generated from active memory evidence; provisional]\n");
                document.content.push_str(&item.content);
            }
        }
        self.merge_account_documents(&mut documents);
        for document in &mut documents {
            document.revision = hash_parts(&[document.content.as_bytes()]);
        }
        let inactive_entry_ids =
            super::retention::inactive_document_entries(&snapshot, learning.as_ref());
        self.require_current_root()?;
        Ok(super::UserMemoryDocumentsReadResult {
            documents,
            revision: snapshot.revision,
            inactive_entry_ids,
        })
    }

    pub async fn update(
        &self,
        request: UserMemoryUpdateRequest,
    ) -> Result<UserMemorySettingsSnapshot, AppCommandError> {
        account_route!(self, update(request));
        let (_guard, _file_guard) = self.acquire_locks().await?;
        let mut policy = self.load_policy().await?;
        let previous_policy = policy.clone();
        let current = self.snapshot_locked(&policy)?;
        if request.expected_revision != current.revision {
            return Err(conflict(
                "User memory settings changed; reload before saving",
            ));
        }
        self.validate_patches(&request, &current)?;
        apply_policy_patch(&mut policy, &request);
        let writes = request
            .documents
            .iter()
            .filter_map(|(id, patch)| patch.content.clone().map(|content| (*id, content)))
            .collect::<BTreeMap<_, _>>();
        let previous_documents = writes
            .keys()
            .map(|id| {
                (
                    *id,
                    document_resource(current.documents[id].content.clone()),
                )
            })
            .collect();
        let next_documents = writes
            .into_iter()
            .map(|(id, content)| (id, document_resource(content)))
            .collect();
        self.execute_transaction(
            UserMemoryGeneration {
                policy: Some(previous_policy),
                documents: previous_documents,
                candidate_state: None,
            },
            UserMemoryGeneration {
                policy: Some(policy.clone()),
                documents: next_documents,
                candidate_state: None,
            },
        )
        .await?;
        let snapshot = self.snapshot_locked(&policy)?;
        drop(_file_guard);
        drop(_guard);
        Ok(snapshot)
    }

    pub(super) async fn acquire_locks(
        &self,
    ) -> Result<(tokio::sync::OwnedMutexGuard<()>, File), AppCommandError> {
        let guards = self.acquire_reconciliation_locks().await?;
        self.load_authority_locked().await?;
        self.reconcile_memory_format_once_locked().await;
        Ok(guards)
    }

    pub(super) async fn acquire_reconciliation_locks(
        &self,
    ) -> Result<(tokio::sync::OwnedMutexGuard<()>, File), AppCommandError> {
        self.require_current_root()?;
        let io_guard = self.io_lock.clone().lock_owned().await;
        self.require_current_root()?;
        let root = self.resolved_root()?.to_path_buf();
        let guards = tokio::task::spawn_blocking(move || {
            fs::acquire_file_lock(&root).map(|file_guard| (io_guard, file_guard))
        })
        .await
        .map_err(|error| {
            AppCommandError::task_execution_failed("User memory lock task failed")
                .with_detail(error.to_string())
        })??;
        self.require_current_root()?;
        Ok(guards)
    }
}

fn user_memory_root_unavailable(error: &UserMemoryPathError) -> AppCommandError {
    AppCommandError::configuration_missing("user memory root is unavailable")
        .with_detail(error.to_string())
}
