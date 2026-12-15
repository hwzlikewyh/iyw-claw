use super::super::{
    recall_types::{MAX_RECALL_ITEM_CHARS, MAX_RECALL_TOTAL_CHARS},
    UserMemoryDocumentId, UserMemoryDocumentReadResult, UserMemoryEntry, UserMemoryPolicy,
    UserMemoryRecallItem, UserMemoryRecallResult, UserMemoryRecallState, UserMemoryService,
};
use super::protocol::{access, allowed, key, Item, Snapshot};
use std::collections::BTreeSet;
use std::time::Duration;

const QUERY_BUDGET: Duration = Duration::from_millis(1400);
const MAX_TERMS: usize = 24;
const CLOUD_LANE: &str = "account";
const MAX_SOURCE_CHARS: usize = 65_536;

pub(super) fn kind(document: UserMemoryDocumentId) -> &'static str {
    match document {
        UserMemoryDocumentId::Memory => "memory",
        UserMemoryDocumentId::Profile => "profile",
        UserMemoryDocumentId::Soul => "soul",
    }
}

pub(super) fn cloud_id(record: &Item) -> String {
    format!("cloud-{}", record.key)
}

impl UserMemoryService {
    pub(in crate::user_memory) fn merge_account_entries(
        &self,
        entries: &mut Vec<UserMemoryEntry>,
        doc: UserMemoryDocumentId,
        query: &str,
    ) {
        let Some(remote) = self.account.data() else {
            return;
        };
        let mut local = BTreeSet::new();
        let Ok(ledger) = self.read_ledger() else {
            return;
        };
        if ledger.scope != remote.scope || ledger.generation != remote.version {
            return;
        }
        for entry in entries.iter_mut() {
            let k = key(kind(doc), &entry.content);
            local.insert(k.clone());
            if entry.scope_type != "global" || !entry.active {
                continue;
            }
            if remote.items.iter().any(|item| item.key == k) {
                entry.cloud_key = Some(k);
            } else if ledger.suppressed.contains(&k) {
                entry.cloud_withdrawn = true;
                entry.cloud_key = Some(k);
            }
        }
        let query = query.trim().to_lowercase();
        let extra = remote.items.iter().filter(|item| {
            item.document() == doc
                && !local.contains(&item.key)
                && item.content.to_lowercase().contains(&query)
                && !ledger.pending.contains(&item.key)
                && !ledger.uploaded.contains_key(&item.key)
        });
        for item in extra {
            entries.push(UserMemoryEntry {
                id: cloud_id(item),
                content: item.content.clone(),
                active: true,
                expires_at: None,
                source_revision: remote.version.clone(),
                sources: Vec::new(),
                scope_type: "global".into(),
                scope_key: String::new(),
                generated: item.provisional,
                cloud_key: Some(item.key.clone()),
                cloud_only: true,
                cloud_withdrawn: false,
            });
        }
    }

    pub(in crate::user_memory) fn merge_account_documents(
        &self,
        docs: &mut [UserMemoryDocumentReadResult],
    ) {
        let Some(remote) = self.account_visible() else {
            return;
        };
        for doc in docs {
            let mut remaining = MAX_SOURCE_CHARS.saturating_sub(doc.content.chars().count());
            for item in remote
                .items
                .iter()
                .filter(|i| i.document() == doc.document && !i.provisional)
            {
                let size = item.content.chars().count() + 2;
                if size > remaining || doc.content.contains(&item.content) {
                    continue;
                }
                doc.content.push_str("\n\n");
                doc.content.push_str(&item.content);
                remaining -= size;
            }
        }
    }

    pub(in crate::user_memory) async fn with_account_hits(
        &self,
        mut result: UserMemoryRecallResult,
        limit: usize,
        prefetch: bool,
    ) -> UserMemoryRecallResult {
        let Some(remote) = self.account_visible() else {
            return result;
        };
        if result.items.len() >= limit
            || result.status == "disabled"
            || !allowed(&result.query)
            || result
                .reason_codes
                .iter()
                .any(|s| s == "memory_source_unavailable")
        {
            return result;
        }
        let Ok(policy) = self.load_policy_unrecovered().await else {
            return result;
        };
        if !policy.enabled
            || !remote
                .items
                .iter()
                .any(|item| policy.documents.get(&item.document()) != Some(&false))
        {
            return result;
        }
        let temporal = super::super::recall_temporal::is_recent_inventory(&result.query);
        let hits = if prefetch || temporal {
            None
        } else {
            self.lookup_account(&remote, &result.query, limit).await
        };
        if hits
            .as_ref()
            .is_some_and(|data| data.version != remote.version)
        {
            self.account.changed.notify_one();
            return result;
        }
        let Some(visible) = self
            .account_visible()
            .filter(|now| std::sync::Arc::ptr_eq(now, &remote))
        else {
            return result;
        };
        let mut found = hits.unwrap_or_default().items;
        found.retain(|item| visible.items.iter().any(|v| v.key == item.key));
        if found.is_empty() {
            found = local_matches(&visible, &result.query, temporal, limit);
        }
        mix_hits(&mut result, found, &policy, limit, &visible);
        result
    }

    async fn lookup_account(
        &self,
        remote: &Snapshot,
        query: &str,
        limit: usize,
    ) -> Option<Snapshot> {
        let auth = access()?;
        if self.account_scope().ok()?.as_str() != remote.scope {
            return None;
        }
        let mut req = serde_json::json!({"scope":remote.scope,"query":query,"limit":limit});
        self.add_query_vector(query, &mut req);
        match tokio::time::timeout(QUERY_BUDGET, auth.request("query", &req, &remote.scope))
            .await
            .ok()?
        {
            Ok(data) => Some(data),
            Err(error)
                if error.code == crate::app_error::AppErrorCode::AuthenticationFailed
                    && auth.current() =>
            {
                self.account.reset();
                self.account.changed.notify_one();
                None
            }
            _ => None,
        }
    }
}

fn local_matches(snapshot: &Snapshot, query: &str, temporal: bool, limit: usize) -> Vec<Item> {
    let text = query.to_lowercase();
    let terms = terms(&text);
    let range = temporal
        .then(|| {
            super::super::recall_temporal::recent_range(query, &chrono::Utc::now().to_rfc3339())
        })
        .flatten();
    let mut ranked = snapshot
        .items
        .iter()
        .filter_map(|item| {
            let value = item.content.to_lowercase();
            let score = if temporal {
                usize::from(
                    range
                        .as_ref()
                        .is_some_and(|r| r.start <= item.updated_at && item.updated_at < r.end),
                )
            } else {
                terms.iter().filter(|t| value.contains(t.as_str())).count()
            };
            (score > 0).then_some((score, item))
        })
        .collect::<Vec<_>>();
    ranked.sort_by(|(a, x), (b, y)| {
        b.cmp(a)
            .then(x.provisional.cmp(&y.provisional))
            .then(y.updated_at.cmp(&x.updated_at))
    });
    ranked
        .into_iter()
        .take(limit)
        .map(|(_, item)| item.clone())
        .collect()
}

fn terms(text: &str) -> BTreeSet<String> {
    let mut terms = BTreeSet::new();
    for word in text.split(|ch: char| !ch.is_alphanumeric()).take(MAX_TERMS) {
        let chars = word.chars().collect::<Vec<_>>();
        if chars.len() >= 2 {
            terms.insert(word.to_string());
        }
        for pair in chars
            .windows(2)
            .filter(|p| p.iter().all(|ch| matches!(*ch, '\u{3400}'..='\u{9fff}')))
        {
            if terms.len() >= MAX_TERMS {
                break;
            }
            terms.insert(pair.iter().collect());
        }
    }
    terms
}

fn mix_hits(
    result: &mut UserMemoryRecallResult,
    items: Vec<Item>,
    policy: &UserMemoryPolicy,
    limit: usize,
    remote: &Snapshot,
) {
    let mut remaining = MAX_RECALL_TOTAL_CHARS
        .saturating_sub(result.items.iter().map(|i| i.content.chars().count()).sum());
    for item in items {
        if result.items.len() >= limit || remaining == 0 {
            break;
        }
        if policy.documents.get(&item.document()) == Some(&false)
            || !remote.items.iter().any(|v| v.key == item.key)
            || result
                .items
                .iter()
                .any(|v| item.content.starts_with(&v.content))
        {
            continue;
        }
        let content = item
            .content
            .chars()
            .take(remaining.min(MAX_RECALL_ITEM_CHARS))
            .collect::<String>();
        remaining -= content.chars().count();
        result.items.push(UserMemoryRecallItem {
            id: cloud_id(&item),
            kind: if item.provisional {
                "candidate".into()
            } else {
                item.kind
            },
            content,
            confidence: if item.provisional { 60 } else { 100 },
            importance: 0.6,
            source_revision: remote.version.clone(),
            score: 0.0,
            lanes: vec![CLOUD_LANE.into()],
        });
        result.reason_codes.clear();
        result.result_state = UserMemoryRecallState::Matched;
        result.abstained = false;
        result.status = "matched".into();
    }
}
