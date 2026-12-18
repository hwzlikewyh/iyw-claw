use std::collections::BTreeMap;

use super::error::AcpError;
use super::types::{
    SessionConfigKindInfo, SessionConfigOptionInfo, SessionConfigSelectInfo,
    SessionConfigSelectOptionInfo,
};
use crate::models::AgentType;

pub(crate) const CONFIG_ID: &str = "context_window";
const TOKENS_PER_K: f64 = 1_000.0;
const TOKENS_PER_M: f64 = 1_000_000.0;

pub(crate) struct ContextBudget {
    pub agent: AgentType,
    pub model: String,
    pub maximum: u64,
    pub window: u64,
    pub input: u64,
    pub compact: u64,
    pub value: String,
}

pub(crate) fn apply(
    environment: &mut BTreeMap<String, String>,
    agent: AgentType,
    preferences: &BTreeMap<String, String>,
) -> Result<Option<Vec<SessionConfigOptionInfo>>, AcpError> {
    let Some((budget, options)) = policy(agent, preferences)? else {
        return Ok(None);
    };
    super::context_window_runtime::apply(environment, &budget)?;
    tracing::info!(agent = %agent, model = %budget.model, selected = budget.value,
        maximum = budget.maximum, window = budget.window, compact = budget.compact,
        compaction_selected = preferences.get(super::compaction_threshold_config::CONFIG_ID)
            .map(String::as_str).unwrap_or("auto"),
        "[ACP] applied native SDK context window policy");
    Ok(Some(options))
}

pub(super) fn policy(
    agent: AgentType,
    preferences: &BTreeMap<String, String>,
) -> Result<Option<(ContextBudget, Vec<SessionConfigOptionInfo>)>, AcpError> {
    if !super::context_window_runtime::supports(agent) {
        return Ok(None);
    }
    let model = preferences
        .get("model")
        .cloned()
        .unwrap_or_else(|| super::model_catalog::default_model_for(agent).into());
    let Some(snapshot) = super::model_catalog::model_capabilities_for(agent, &model) else {
        return Ok(None);
    };
    let limits = snapshot.limits;
    let Some(maximum) = limits.context_window.filter(|value| *value > 0) else {
        return Ok(None);
    };
    let mut tiers = super::model_catalog::context_window_tiers_for(agent, &model);
    tiers.retain(|value| *value > 0 && *value <= maximum);
    tiers.sort_unstable();
    tiers.dedup();
    let automatic = automatic_window(limits, maximum);
    let value = preferences
        .get(CONFIG_ID)
        .map(String::as_str)
        .unwrap_or("auto");
    let window = selected_window(value, automatic, &tiers)?;
    let compact_value = preferences.get(super::compaction_threshold_config::CONFIG_ID)
        .map(String::as_str).unwrap_or("auto");
    let percent = super::compaction_threshold_config::selected_percent(agent, &model, compact_value)?;
    let compact = compaction_threshold(limits, window, percent)?;
    let budget = ContextBudget {
        agent,
        model,
        maximum,
        window,
        input: limits.max_input_tokens.unwrap_or(window).min(window),
        compact,
        value: value.into(),
    };
    let options = vec![context_option(&budget, &tiers, automatic),
        super::compaction_threshold_config::option(agent, &budget.model, compact_value)];
    Ok(Some((budget, options)))
}

fn automatic_window(limits: super::model_catalog::ModelLimits, maximum: u64) -> u64 {
    limits
        .default_context_window
        .filter(|value| *value > 0)
        .unwrap_or(maximum)
        .min(maximum)
}

fn compaction_threshold(
    limits: super::model_catalog::ModelLimits,
    window: u64,
    percent: Option<u64>,
) -> Result<u64, AcpError> {
    let limits = super::model_budget::limits_for_window(limits, window)
        .ok_or_else(|| AcpError::protocol("Selected context window exceeds the model limit"))?;
    super::model_budget::threshold_for_limits(super::model_catalog::ModelLimits {
        compaction_at_tokens: if let Some(percent) = percent {
            Some(window.saturating_mul(percent) / 100)
        } else {
            limits.compaction_at_tokens.filter(|value| *value > 0)
        },
        ..limits
    })
    .filter(|threshold| *threshold > 1)
    .ok_or_else(|| AcpError::protocol("Selected context window has no usable input budget"))
}

fn selected_window(value: &str, automatic: u64, tiers: &[u64]) -> Result<u64, AcpError> {
    if value == "auto" {
        return Ok(automatic);
    }
    value
        .parse::<u64>()
        .ok()
        .filter(|tokens| tiers.contains(tokens))
        .ok_or_else(|| AcpError::protocol("Selected context window is not an enabled backend tier"))
}

fn context_option(
    budget: &ContextBudget,
    tiers: &[u64],
    automatic: u64,
) -> SessionConfigOptionInfo {
    let mut options = vec![SessionConfigSelectOptionInfo {
        value: "auto".into(),
        name: format!("Auto · {}", window_label(automatic)),
        description: Some(budget.model.clone()),
    }];
    options.extend(tiers.iter().map(|tokens| SessionConfigSelectOptionInfo {
        value: tokens.to_string(),
        name: window_label(*tokens),
        description: None,
    }));
    SessionConfigOptionInfo {
        id: CONFIG_ID.into(),
        name: "Context window".into(),
        description: None,
        category: Some("model_config".into()),
        kind: SessionConfigKindInfo::Select(SessionConfigSelectInfo {
            current_value: budget.value.clone(),
            options,
            groups: Vec::new(),
        }),
    }
}

fn window_label(tokens: u64) -> String {
    if tokens as f64 >= TOKENS_PER_M {
        format!("{}M", tokens as f64 / TOKENS_PER_M)
    } else {
        format!("{}K", tokens as f64 / TOKENS_PER_K)
    }
}
