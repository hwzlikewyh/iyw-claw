use std::collections::{BTreeMap, BTreeSet};

use super::super::{entry_catalog, recall_validity, structured_file, UserMemoryService};
use super::protocol::{allowed, Item, Ledger, Snapshot};
use crate::app_error::AppCommandError;

const LEDGER: &str = ".memory-cloud-keys-v1.json";
const LEDGER_LIMIT: usize = 3 * 1024 * 1024;
pub(super) struct Selection {
    pub eligible: BTreeMap<String, Item>,
    pub ledger: Ledger,
    pub original_pending: BTreeSet<String>,
    pub excluded: usize,
    pub fingerprint: String,
    pub disabled: BTreeSet<String>,
}

impl UserMemoryService {
    pub(super) async fn selection(&self, scope: &str) -> Result<Selection, AppCommandError> {
        let (_guard, _file) = self.acquire_locks().await?;
        let policy = self.load_policy().await?;
        let mut ledger = self.read_ledger()?;
        if !ledger.scope.is_empty() && ledger.scope != scope {
            return Err(super::expired());
        }
        ledger.scope = scope.to_string();
        let settings = self.snapshot_locked(&policy)?;
        if !policy.enabled || settings.documents.values().any(|doc| !doc.readable) {
            return Err(AppCommandError::permission_denied(
                "记忆已关闭或来源不可读，未上传",
            ));
        }
        let learning = self.read_learning_state()?;
        let fingerprint = entry_catalog::catalog_revision(&settings.revision, &learning)?;
        let snapshot = entry_catalog::management_snapshot(&settings, &learning);
        let mut result = Selection {
            original_pending: ledger.pending.clone(),
            ledger,
            fingerprint,
            eligible: BTreeMap::new(),
            excluded: 0,
            disabled: BTreeSet::new(),
        };
        result.add_plain_text(&settings.documents[&super::super::UserMemoryDocumentId::Memory]);
        result.add_records(snapshot, (&learning, &policy));
        Ok(result)
    }
    pub(super) fn read_ledger(&self) -> Result<Ledger, AppCommandError> {
        Ok(
            structured_file::read_json_optional(self.resolved_root()?, LEDGER, LEDGER_LIMIT)?
                .unwrap_or_default(),
        )
    }
    pub(super) fn store_ledger(&self, ledger: &Ledger) -> Result<(), AppCommandError> {
        structured_file::write_json_atomic(self.resolved_root()?, LEDGER, ledger)
    }
}

impl Selection {
    fn add_plain_text(&mut self, memory: &super::super::UserMemoryDocumentSnapshot) {
        for line in memory
            .content
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
        {
            if super::super::index_parse::parse_memory_line(line).is_some() || !allowed(line) {
                continue;
            }
            let item = Item::new("memory", line, false);
            if memory.enabled {
                self.eligible.insert(item.key.clone(), item);
            } else {
                self.disabled.insert(item.key);
            }
        }
    }
    fn add_records(
        &mut self,
        snapshot: super::super::index_types::IndexSnapshot,
        inputs: (
            &super::super::UserMemoryLearningState,
            &super::super::UserMemoryPolicy,
        ),
    ) {
        let (learning, policy) = inputs;
        let now = chrono::Utc::now();
        for item in snapshot.items {
            let active = recall_validity::item_is_current_at(&item, &now);
            if !active
                || item.sensitive
                || item.scope_type != "global"
                || item.valid_to.is_some()
                || !allowed(&item.content)
            {
                self.excluded += 1;
                continue;
            }
            let kind = match item.kind.as_str() {
                "memory" | "profile" | "soul" => item.kind.as_str(),
                "candidate"
                    if learning.candidates.iter().any(|c| {
                        c.id == item.id
                            && super::super::preference_signals::candidate_alias(c).is_some()
                    }) =>
                {
                    "preference"
                }
                _ => {
                    self.excluded += 1;
                    continue;
                }
            };
            let record = Item::new(kind, &item.content, item.trust_class == "candidate");
            if policy.documents.get(&record.document()) == Some(&false) {
                self.disabled.insert(record.key);
            } else {
                self.eligible.insert(record.key.clone(), record);
            }
        }
    }
    pub fn plan(&mut self, remote: &Snapshot) {
        let present = remote.items.iter().map(|i| &i.key).collect::<BTreeSet<_>>();
        for key in self.ledger.uploaded.keys() {
            if !self.eligible.contains_key(key)
                && !self.disabled.contains(key)
                && present.contains(key)
            {
                self.ledger.pending.insert(key.clone());
            }
        }
        for key in &remote.removed {
            if !self.ledger.restored.contains(key) {
                self.ledger.suppressed.insert(key.clone());
            }
        }
        for key in &self.ledger.pending {
            self.ledger.suppressed.insert(key.clone());
        }
        self.ledger
            .pending
            .retain(|key| !remote.removed.contains(key));
        self.ledger
            .suppressed
            .retain(|key| self.eligible.contains_key(key) || self.disabled.contains(key));
    }

    pub fn changes<'a>(&'a self, remote: &'a Snapshot) -> super::protocol::Change<'a> {
        let known = remote
            .items
            .iter()
            .map(|i| (&i.key, i.provisional))
            .collect::<BTreeMap<_, _>>();
        let upserts = self
            .eligible
            .values()
            .filter(|i| {
                !self.ledger.suppressed.contains(&i.key)
                    && !self.ledger.pending.contains(&i.key)
                    && known.get(&i.key).is_none_or(|prev| *prev && !i.provisional)
            })
            .collect::<Vec<_>>();
        let restore = upserts
            .iter()
            .filter(|i| self.ledger.restored.contains(&i.key))
            .map(|i| &i.key)
            .collect();
        super::protocol::Change {
            scope: &remote.scope,
            version: &remote.version,
            upserts,
            remove: self.ledger.pending.iter().collect(),
            restore,
        }
    }

    pub fn accepted(&mut self, remote: &Snapshot) {
        self.ledger
            .uploaded
            .retain(|key, _| self.disabled.contains(key));
        for item in &remote.items {
            if self.eligible.contains_key(&item.key) {
                self.ledger
                    .uploaded
                    .insert(item.key.clone(), item.kind.clone());
            }
        }
        self.ledger.pending.clear();
        self.ledger.restored.clear();
        self.ledger.generation = remote.version.clone();
    }
}
