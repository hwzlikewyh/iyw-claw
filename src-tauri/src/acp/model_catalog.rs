//! Runtime model catalog with complete and Agent-scoped layers.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, RwLock};

use crate::acp::provider_overlay_formats::MANAGED_MODEL_IDS;
use crate::acp::registry;
use crate::models::agent::AgentType;

pub use super::model_catalog_types::{
    ImageInputMode, ModelCapabilities, ModelCapabilitySnapshot, ModelLimits, ModelOption,
};
use super::model_catalog_types::{
    ModelCatalogLayer, PersistedCatalog, PersistedCatalogV4, PersistedModel, RuntimeCatalog,
};

const PERSIST_FILE_NAME: &str = "model-catalog.json";
const PERSIST_VERSION: u32 = 5;
const PREVIOUS_PERSIST_VERSIONS: [u32; 2] = [2, 3];
const PREVIOUS_SCOPED_PERSIST_VERSION: u32 = 4;

fn interner() -> &'static Mutex<HashSet<&'static str>> {
    static INTERNER: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    INTERNER.get_or_init(|| Mutex::new(HashSet::new()))
}

fn intern(value: &str) -> &'static str {
    let mut set = interner().lock().expect("interner poisoned");
    if let Some(existing) = set.get(value) {
        return existing;
    }
    let leaked: &'static str = Box::leak(value.to_string().into_boxed_str());
    set.insert(leaked);
    leaked
}

fn catalog() -> &'static RwLock<RuntimeCatalog> {
    static CATALOG: OnceLock<RwLock<RuntimeCatalog>> = OnceLock::new();
    CATALOG.get_or_init(|| RwLock::new(initial_catalog()))
}

fn initial_catalog() -> RuntimeCatalog {
    load_persisted().unwrap_or_else(|| RuntimeCatalog {
        complete: layer_from_models(
            MANAGED_MODEL_IDS
                .iter()
                .map(|id| legacy_model((*id).to_string()))
                .collect(),
        ),
        scoped: HashMap::new(),
        agent_platform_ids: HashMap::new(),
    })
}

fn persist_path() -> Option<PathBuf> {
    let data_dir = std::env::var_os("IYW_CLAW_DATA_DIR")?;
    (!data_dir.is_empty()).then(|| PathBuf::from(data_dir).join(PERSIST_FILE_NAME))
}

fn load_persisted() -> Option<RuntimeCatalog> {
    let raw = std::fs::read_to_string(persist_path()?).ok()?;
    let persisted: PersistedCatalog = serde_json::from_str(&raw).ok()?;
    match persisted {
        PersistedCatalog::Legacy(ids) => Some(RuntimeCatalog {
            complete: layer_from_models(ids.into_iter().map(legacy_model).collect()),
            scoped: HashMap::new(),
            agent_platform_ids: HashMap::new(),
        }),
        PersistedCatalog::Current(value) if PREVIOUS_PERSIST_VERSIONS.contains(&value.version) => {
            Some(RuntimeCatalog {
                complete: layer_from_models(value.models),
                scoped: HashMap::new(),
                agent_platform_ids: HashMap::new(),
            })
        }
        PersistedCatalog::Scoped(value)
            if matches!(
                value.version,
                PREVIOUS_SCOPED_PERSIST_VERSION | PERSIST_VERSION
            ) =>
        {
            let scoped = value
                .scoped
                .into_iter()
                .map(|(platform_id, models)| (platform_id, layer_from_models(models)))
                .collect();
            Some(RuntimeCatalog {
                complete: layer_from_models(value.models),
                scoped,
                agent_platform_ids: value.agent_platform_ids,
            })
        }
        _ => None,
    }
}

fn legacy_model(id: String) -> PersistedModel {
    PersistedModel {
        id,
        display_name: String::new(),
        capabilities: ModelCapabilities::default(),
        supports_reasoning_summary_parameter: true,
        supports_search_tool: false,
        image_input_mode: ImageInputMode::None,
        limits: ModelLimits::default(),
        context_window_tiers: Vec::new(),
        compaction_threshold_percents: Vec::new(),
    }
}

pub(super) fn layer_from_models(models: Vec<PersistedModel>) -> ModelCatalogLayer {
    let mut ids = Vec::new();
    let mut display_names = HashMap::new();
    let mut capabilities = HashMap::new();
    let mut context_window_tiers = HashMap::new();
    let mut compaction_threshold_percents = HashMap::new();
    let mut seen = HashSet::new();
    for model in models {
        let id = model.id.trim();
        if id.is_empty() || !seen.insert(id.to_string()) {
            continue;
        }
        let id = intern(id);
        context_window_tiers.insert(id, model.context_window_tiers);
        compaction_threshold_percents.insert(id, model.compaction_threshold_percents);
        ids.push(id);
        let display_name = model.display_name.trim();
        if !display_name.is_empty() {
            display_names.insert(id, intern(display_name));
        }
        capabilities.insert(
            id,
            ModelCapabilitySnapshot {
                capabilities: model.capabilities,
                supports_reasoning_summary_parameter: model.supports_reasoning_summary_parameter,
                supports_search_tool: model.supports_search_tool,
                image_input_mode: model.image_input_mode,
                limits: model.limits,
            },
        );
    }
    ModelCatalogLayer {
        ids,
        display_names,
        capabilities,
        context_window_tiers,
        compaction_threshold_percents,
    }
}

fn persisted_models(layer: &ModelCatalogLayer) -> Vec<PersistedModel> {
    layer
        .ids
        .iter()
        .map(|id| {
            let snapshot = layer.capabilities.get(id).copied().unwrap_or_default();
            PersistedModel {
                id: (*id).to_string(),
                display_name: layer
                    .display_names
                    .get(id)
                    .copied()
                    .unwrap_or_default()
                    .to_string(),
                capabilities: snapshot.capabilities,
                supports_reasoning_summary_parameter: snapshot.supports_reasoning_summary_parameter,
                supports_search_tool: snapshot.supports_search_tool,
                image_input_mode: snapshot.image_input_mode,
                limits: snapshot.limits,
                context_window_tiers: layer.context_window_tiers.get(id).cloned().unwrap_or_default(),
                compaction_threshold_percents: layer.compaction_threshold_percents.get(id).cloned().unwrap_or_default(),
            }
        })
        .collect()
}

fn persist(value: &RuntimeCatalog) {
    let Some(path) = persist_path() else { return };
    let payload = PersistedCatalogV4 {
        version: PERSIST_VERSION,
        models: persisted_models(&value.complete),
        scoped: value
            .scoped
            .iter()
            .map(|(platform_id, layer)| (platform_id.clone(), persisted_models(layer)))
            .collect(),
        agent_platform_ids: value.agent_platform_ids.clone(),
    };
    let Ok(json) = serde_json::to_string(&payload) else {
        return;
    };
    if let Err(error) = std::fs::write(path, json) {
        tracing::warn!(%error, "[ModelCatalog] failed to persist catalog");
    }
}

pub fn update_from_payload(payload: &serde_json::Value) -> bool {
    let Some(complete) = super::model_catalog_payload::layer_from_payload(payload) else {
        return false;
    };
    if complete.ids.is_empty() {
        return false;
    }
    super::model_gateway::catalog_refreshed();
    let changed = {
        let mut current = catalog().write().expect("catalog poisoned");
        let changed = current.complete != complete;
        current.complete = complete;
        changed
    };
    if changed {
        let snapshot = catalog().read().expect("catalog poisoned").clone();
        tracing::info!(
            model_count = snapshot.complete.ids.len(),
            "[ModelCatalog] complete catalog updated"
        );
        persist(&snapshot);
    }
    changed
}

/// Replace only one Agent Platform scoped layer. Empty `data` is authoritative.
pub fn replace_scoped_from_payload(
    agent: AgentType,
    platform_id: &str,
    payload: &serde_json::Value,
) -> bool {
    let Some(layer) = super::model_catalog_payload::layer_from_payload(payload) else {
        return false;
    };
    let platform_id = platform_id.trim();
    if platform_id.is_empty() {
        return false;
    }
    super::model_gateway::catalog_refreshed();
    let registry_id = registry::registry_id_for(agent).to_string();
    let changed = {
        let mut current = catalog().write().expect("catalog poisoned");
        let changed = current.scoped.get(platform_id) != Some(&layer)
            || current
                .agent_platform_ids
                .get(&registry_id)
                .map(String::as_str)
                != Some(platform_id);
        current.scoped.insert(platform_id.to_string(), layer);
        current
            .agent_platform_ids
            .insert(registry_id, platform_id.to_string());
        changed
    };
    if changed {
        let snapshot = catalog().read().expect("catalog poisoned").clone();
        let model_count = snapshot
            .scoped
            .get(platform_id)
            .map_or(0, |layer| layer.ids.len());
        tracing::info!(
            agent = %agent,
            platform_id,
            model_count,
            authoritative_empty = model_count == 0,
            "[ModelCatalog] Agent-scoped catalog updated"
        );
        persist(&snapshot);
    }
    changed
}

fn active_layer(agent: AgentType) -> Option<ModelCatalogLayer> {
    let current = catalog().read().expect("catalog poisoned");
    let registry_id = registry::registry_id_for(agent);
    current
        .agent_platform_ids
        .get(registry_id)
        .and_then(|platform_id| current.scoped.get(platform_id))
        .cloned()
}

pub fn has_authoritative_empty_catalog(agent: AgentType) -> bool {
    active_layer(agent).is_some_and(|layer| layer.ids.is_empty())
}

pub fn all_model_ids() -> Vec<&'static str> {
    catalog()
        .read()
        .expect("catalog poisoned")
        .complete
        .ids
        .clone()
}

pub fn model_capabilities(model: &str) -> Option<ModelCapabilitySnapshot> {
    let normalized = model.trim();
    let current = catalog().read().expect("catalog poisoned");
    current
        .complete
        .capabilities
        .iter()
        .find_map(|(id, value)| id.eq_ignore_ascii_case(normalized).then_some(*value))
        .or_else(|| {
            current.scoped.values().find_map(|layer| {
                layer
                    .capabilities
                    .iter()
                    .find_map(|(id, value)| id.eq_ignore_ascii_case(normalized).then_some(*value))
            })
        })
}

pub fn model_ids_for(agent: AgentType) -> Vec<&'static str> {
    active_layer(agent)
        .map(|layer| layer.ids)
        .unwrap_or_else(all_model_ids)
}

/// 预热与正式连接共用会话偏好，不改 SDK 的原生默认模型。目录未就绪时由草稿稍后确认。
pub(crate) fn apply_new_chat_default(
    agent: AgentType,
    preferences: &mut std::collections::BTreeMap<String, String>,
) {
    use super::model_availability::{self, ModelKind};

    if preferences.contains_key("model") || !super::provider_overlay::uses_managed_gateway(agent) {
        return;
    }
    let settings = model_availability::current();
    let preferred = settings.effective_default(ModelKind::Chat);
    if preferred.is_none() && !settings.has_disabled(ModelKind::Chat) {
        return;
    }
    let Some(models) = active_layer(agent).map(|layer| layer.ids) else {
        return;
    };
    let configured = preferred.as_deref().and_then(|id| {
        models
            .iter()
            .copied()
            .find(|item| item.eq_ignore_ascii_case(id))
    });
    let selected = configured.or_else(|| {
        models
            .into_iter()
            .find(|id| !settings.is_disabled(ModelKind::Chat, id))
    });
    if let Some(model) = selected {
        preferences.insert("model".into(), model.to_owned());
        tracing::info!(agent = %agent, configured = configured.is_some(), "[ACP] resolved new chat model");
    }
}

/// 与模型列表使用同一个 Agent 目录；权威空目录也不得退回全局。
pub fn model_capabilities_for(agent: AgentType, model: &str) -> Option<ModelCapabilitySnapshot> {
    let current = catalog().read().expect("catalog poisoned");
    let layer = current.agent_platform_ids.get(registry::registry_id_for(agent))
        .and_then(|id| current.scoped.get(id)).unwrap_or(&current.complete);
    layer.capabilities.iter().find_map(|(id, value)| {
        id.eq_ignore_ascii_case(model.trim()).then_some(*value)
    })
}

pub fn snapshot_for(agent: AgentType) -> String {
    frozen_for(agent).0
}

pub(crate) fn context_window_tiers_for(agent: AgentType, model: &str) -> Vec<u64> {
    let current = catalog().read().expect("catalog poisoned");
    let layer = current.agent_platform_ids.get(registry::registry_id_for(agent))
        .and_then(|id| current.scoped.get(id)).unwrap_or(&current.complete);
    layer.context_window_tiers.iter().find_map(|(id, tiers)|
        id.eq_ignore_ascii_case(model.trim()).then(|| tiers.clone())).unwrap_or_default()
}

pub(crate) fn compaction_threshold_percents_for(agent: AgentType, model: &str) -> Vec<u64> {
    let current = catalog().read().expect("catalog poisoned");
    let layer = current.agent_platform_ids.get(registry::registry_id_for(agent))
        .and_then(|id| current.scoped.get(id)).unwrap_or(&current.complete);
    layer.compaction_threshold_percents.iter().find_map(|(id, values)|
        id.eq_ignore_ascii_case(model.trim()).then(|| values.clone())).unwrap_or_default()
}

pub fn frozen_for(agent: AgentType) -> (String, Vec<(&'static str, ModelCapabilitySnapshot)>) {
    use sha2::{Digest, Sha256};
    let current = catalog().read().expect("catalog poisoned");
    let layer = current.agent_platform_ids.get(registry::registry_id_for(agent))
        .and_then(|id| current.scoped.get(id)).unwrap_or(&current.complete);
    let raw = serde_json::to_vec(&persisted_models(layer)).expect("model catalog is serializable");
    let models = layer.ids.iter().map(|id| (*id, layer.capabilities.get(id).copied().unwrap_or_default())).collect();
    (format!("{:x}", Sha256::digest(&raw)), models)
}

pub fn default_model_for(agent: AgentType) -> &'static str {
    model_ids_for(agent)
        .into_iter()
        .next()
        .unwrap_or(MANAGED_MODEL_IDS[0])
}

pub fn budget_snapshot_for(agent: AgentType) -> (String, std::collections::BTreeMap<String, u64>) {
    let (revision, models) = frozen_for(agent);
    let budgets = models.into_iter().filter_map(|(id, snapshot)| {
        super::model_budget::threshold_for_limits(super::model_budget::resolve_limits(snapshot.limits, Some(id), 0))
            .map(|threshold| (id.to_string(), threshold))
    }).collect();
    (revision, budgets)
}

pub fn compaction_threshold(model: Option<&str>, context_window: u64) -> Option<u64> {
    super::model_budget::compaction_threshold(model, context_window)
}

pub fn all_model_options() -> Vec<ModelOption> {
    let current = catalog().read().expect("catalog poisoned");
    current
        .complete
        .ids
        .iter()
        .filter_map(|id| {
            current
                .complete
                .display_names
                .get(id)
                .map(|display_name| ModelOption {
                    id: (*id).to_string(),
                    display_name: (*display_name).to_string(),
                })
        })
        .collect()
}
