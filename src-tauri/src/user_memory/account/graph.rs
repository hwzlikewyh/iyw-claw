use super::super::{
    entry_catalog, UserMemoryDocumentId, UserMemoryEntry, UserMemoryEntryListRequest,
    UserMemoryService,
};
use crate::app_error::AppCommandError;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const NEIGHBORS: usize = 12;
const LABEL_CHARS: usize = 160;
const DIRECT: usize = 100;
const COMMON_SOURCE: usize = 80;
const MAX_TERMS: usize = 3;
struct Focus<'a> {
    entry: &'a UserMemoryEntry,
    words: BTreeSet<String>,
    edges: BTreeMap<String, &'static str>,
}

impl UserMemoryService {
    pub(super) async fn memory_graph(
        &self,
        document: UserMemoryDocumentId,
        id: &str,
    ) -> Result<Value, AppCommandError> {
        let (_guard, _file) = self.acquire_locks().await?;
        let policy = self.load_policy().await?;
        let settings = self.snapshot_locked(&policy)?;
        let learning = self.read_learning_state()?;
        let snapshot = entry_catalog::management_snapshot(&settings, &learning);
        let edges = related_edges(&snapshot, id);
        let mut entries = Vec::new();
        for doc in UserMemoryDocumentId::ALL {
            if !settings.documents[&doc].readable || !settings.documents[&doc].enabled {
                continue;
            }
            let req = UserMemoryEntryListRequest {
                document: doc,
                query: String::new(),
                offset: 0,
                include_inactive: false,
            };
            let mut set = entry_catalog::matching_entries(snapshot.clone(), &req);
            if policy.enabled && settings.documents[&doc].enabled {
                self.merge_account_entries(&mut set, doc, "");
            }
            entries.extend(set.into_iter().map(|entry| (doc, entry)));
        }
        let Some((_, current)) = entries
            .iter()
            .find(|(doc, item)| *doc == document && item.id == id)
        else {
            return Err(AppCommandError::not_found("记忆已停用或不可见"));
        };
        let focus = Focus {
            entry: current,
            words: keywords(&current.content),
            edges,
        };
        self.require_current_root()?;
        Ok(neighborhood(id, focus, &entries))
    }
}
fn neighborhood(
    id: &str,
    focus: Focus<'_>,
    entries: &[(UserMemoryDocumentId, UserMemoryEntry)],
) -> Value {
    let current = focus.entry;
    let mut links = entries
        .iter()
        .filter_map(|(doc, item)| link(&focus, item, *doc))
        .collect::<Vec<_>>();
    links.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let total = links.len();
    let nodes = links
        .into_iter()
        .take(NEIGHBORS)
        .map(|(_, _, node)| node)
        .collect::<Vec<_>>();
    json!({"id":id,"total":total,"nodes":nodes,"focus":current})
}

fn related_edges(
    snapshot: &super::super::index_types::IndexSnapshot,
    id: &str,
) -> BTreeMap<String, &'static str> {
    let mut edges = BTreeMap::new();
    for relation in &snapshot.relations {
        if relation.source_id == id {
            edges.insert(relation.target_id.clone(), "derived_from");
        }
        if relation.target_id == id {
            edges.insert(relation.source_id.clone(), "derived");
        }
    }
    edges
}

fn link(
    focus: &Focus<'_>,
    item: &UserMemoryEntry,
    doc: UserMemoryDocumentId,
) -> Option<(usize, String, Value)> {
    let current = focus.entry;
    if item.id == current.id
        || item.scope_type != current.scope_type
        || item.scope_key != current.scope_key
    {
        return None;
    }
    let shared = item
        .sources
        .iter()
        .any(|s| !s.is_empty() && current.sources.contains(s));
    let other = keywords(&item.content);
    let common = focus
        .words
        .intersection(&other)
        .take(MAX_TERMS)
        .collect::<Vec<_>>();
    let (score, kind) = if let Some(relation) = focus.edges.get(&item.id) {
        (DIRECT, *relation)
    } else if shared {
        (COMMON_SOURCE, "source")
    } else if !common.is_empty() {
        (common.len(), "topic")
    } else {
        return None;
    };
    let node = json!({
        "document":doc,
        "id":item.id,
        "content":item.content.chars().take(LABEL_CHARS).collect::<String>(),
        "relation":kind,
        "terms":common,
        "cloud":item.cloud_key.is_some()&&!item.cloud_withdrawn,
        "generated":item.generated
    });
    Some((score, item.id.clone(), node))
}

fn keywords(text: &str) -> BTreeSet<String> {
    const SUBJECTS: &[&str] = &[
        "界面",
        "卡片",
        "布局",
        "配色",
        "设计",
        "桌面",
        "工作台",
        "项目",
        "代码",
        "测试",
        "中文",
        "英文",
        "简体",
        "回复",
        "简洁",
        "报告",
        "文档",
        "偏好",
        "图谱",
        "记忆",
        "同步",
        "语气",
        "风格",
        "沟通",
        "检查",
        "分支",
        "语言",
        "周报",
        "交付",
        "验证",
        "会议",
        "阅读",
        "工具",
    ];
    let mut words = SUBJECTS
        .iter()
        .filter(|s| text.contains(**s))
        .map(|s| s.to_string())
        .collect::<BTreeSet<_>>();
    words.extend(
        text.split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|s| s.len() >= 4 && s.len() <= 32)
            .take(32)
            .map(|s| s.to_ascii_lowercase())
            .filter(|w| {
                !matches!(
                    w.as_str(),
                    "this"
                        | "that"
                        | "have"
                        | "with"
                        | "from"
                        | "when"
                        | "will"
                        | "please"
                        | "should"
                        | "prefer"
                )
            }),
    );
    // 非预设主题也能连线，匹配连续四个汉字，避免把常见双字词当成事实关系。
    const MAX_PHRASES: usize = 96;
    let mut phrase = String::new();
    for ch in text.chars().take(512) {
        if !matches!(ch, '\u{3400}'..='\u{9fff}') {
            phrase.clear();
            continue;
        }
        phrase.push(ch);
        if phrase.chars().count() < 4 {
            continue;
        }
        if words.len() >= MAX_PHRASES {
            break;
        }
        words.insert(phrase.clone());
        phrase.remove(0);
    }
    words
}
